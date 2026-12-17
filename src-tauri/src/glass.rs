//! What the glass island is lit by: the wallpaper behind it.
//!
//! A web page cannot see what is behind its window, so CSS backdrop-filter
//! has nothing to blur. Windows' own acrylic blur only fills whole window
//! rectangles (it ignores window regions), which would put a frosted square
//! slab around the pill. So, like the macOS menu bar, the island takes its
//! colour from the desktop picture: this sends the wallpaper of the island's
//! monitor and where the window sits on that monitor, and the UI blurs it
//! and lines it up under the pill.

use std::{
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Sender},
        Mutex, OnceLock,
    },
    thread,
    time::{Duration, SystemTime},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat24bppRGB, IWICImagingFactory, IWICPalette,
            WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
            WICDecodeMetadataCacheOnDemand,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::Shell::{DesktopWallpaper, IDesktopWallpaper, DWPOS_CENTER, DWPOS_FIT, DWPOS_STRETCH, DWPOS_TILE},
    },
};

use crate::{bus, island::LABEL};

/// How often to look for a new wallpaper (slideshows, Spotlight) when
/// nothing nudges sooner.
const POLL: Duration = Duration::from_secs(4);
/// Larger pictures are skipped: the island falls back to the desktop colour.
const MAX_BYTES: u64 = 64 << 20;
/// Longest side of the picture sent to the UI. It is drawn into a texture a
/// quarter of the monitor's size and blurred, so a 4K original would only
/// cost memory: tens of MB as a data URL and again decoded in the webview.
const SEND_MAX: u32 = 768;

/// Where the window sits on its monitor, in CSS pixels.
#[derive(Serialize, PartialEq, Clone, Copy)]
struct Frame {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Serialize)]
struct Wallpaper {
    /// The picture as a small PNG data URL, or none for a solid colour
    /// desktop.
    src: Option<String>,
    /// The original picture's pixel size, for center and tile, which show
    /// it at that size.
    w: u32,
    h: u32,
    /// cover, contain, stretch, center or tile.
    fit: &'static str,
    /// The desktop colour, shown around a fitted or centred picture.
    color: String,
}

type Key = (Option<PathBuf>, Option<SystemTime>, &'static str, u32);

static NUDGE: OnceLock<Mutex<Sender<()>>> = OnceLock::new();

/// Look again now, for example after the island moved.
pub fn nudge() {
    if let Some(tx) = NUDGE.get() {
        let _ = tx.lock().map(|tx| tx.send(()));
    }
}

pub fn start(app: &AppHandle) {
    let (tx, rx) = mpsc::channel();
    let _ = NUDGE.set(Mutex::new(tx));
    let app = app.clone();
    thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let desktop: Option<IDesktopWallpaper> =
            unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).ok() };
        let mut last_frame: Option<Frame> = None;
        let mut last_key: Option<Key> = None;
        loop {
            if let Some((frame, rect)) = frame(&app) {
                if last_frame != Some(frame) {
                    last_frame = Some(frame);
                    bus::publish(&app, "glass://frame", &frame);
                }
                let (path, fit, color) = lookup(desktop.as_ref(), rect);
                let modified = path.as_ref().and_then(|p| p.metadata().ok()?.modified().ok());
                let key = (path.clone(), modified, fit, color);
                if last_key.as_ref() != Some(&key) {
                    last_key = Some(key);
                    let pic = path.as_deref().and_then(picture);
                    let (w, h) = pic.as_ref().map_or((0, 0), |p| (p.w, p.h));
                    let src = pic.map(|p| p.src);
                    let color = format!("#{:02x}{:02x}{:02x}", color & 0xff, (color >> 8) & 0xff, (color >> 16) & 0xff);
                    bus::publish(&app, "glass://wallpaper", &Wallpaper { src, w, h, fit, color });
                }
            }
            match rx.recv_timeout(POLL) {
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                _ => while rx.try_recv().is_ok() {},
            }
        }
    });
}

/// The window's place on its monitor, and that monitor's rectangle in
/// physical pixels (left, top, right, bottom).
fn frame(app: &AppHandle) -> Option<(Frame, (i32, i32, i32, i32))> {
    let win = app.get_webview_window(LABEL)?;
    let m = win.current_monitor().ok().flatten()?;
    let pos = win.outer_position().ok()?;
    let (mp, ms, scale) = (m.position(), m.size(), m.scale_factor());
    let frame = Frame {
        x: (pos.x - mp.x) as f64 / scale,
        y: (pos.y - mp.y) as f64 / scale,
        w: ms.width as f64 / scale,
        h: ms.height as f64 / scale,
    };
    Some((frame, (mp.x, mp.y, mp.x + ms.width as i32, mp.y + ms.height as i32)))
}

/// The wallpaper file shown on the monitor at `rect`, how it is fitted, and
/// the desktop colour (COLORREF).
fn lookup(desktop: Option<&IDesktopWallpaper>, rect: (i32, i32, i32, i32)) -> (Option<PathBuf>, &'static str, u32) {
    let mut path = None;
    let mut fit = "cover";
    let mut color = 0;
    if let Some(d) = desktop {
        unsafe {
            fit = match d.GetPosition() {
                Ok(DWPOS_FIT) => "contain",
                Ok(DWPOS_STRETCH) => "stretch",
                Ok(DWPOS_CENTER) => "center",
                Ok(DWPOS_TILE) => "tile",
                _ => "cover",
            };
            color = d.GetBackgroundColor().map(|c| c.0).unwrap_or(0);
            let count = d.GetMonitorDevicePathCount().unwrap_or(0);
            for i in 0..count {
                let Ok(id) = d.GetMonitorDevicePathAt(i) else { continue };
                let here = d
                    .GetMonitorRECT(PCWSTR(id.0))
                    .is_ok_and(|r| (r.left, r.top, r.right, r.bottom) == rect);
                if here {
                    if let Ok(file) = d.GetWallpaper(PCWSTR(id.0)) {
                        path = take(file).filter(|p| !p.is_empty()).map(PathBuf::from);
                    }
                }
                CoTaskMemFree(Some(id.0 as _));
                if here {
                    break;
                }
            }
        }
    }
    // Slideshows and Spotlight report no file, or one that has moved on:
    // the picture on screen now is always kept here.
    let path = path.filter(|p| p.is_file()).or_else(|| {
        let p = PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
        p.is_file().then_some(p)
    });
    (path, fit, color)
}

/// Read and free a string the shell allocated.
fn take(s: PWSTR) -> Option<String> {
    if s.is_null() {
        return None;
    }
    unsafe {
        let out = s.to_string().ok();
        CoTaskMemFree(Some(s.0 as _));
        out
    }
}

struct Picture {
    src: String,
    w: u32,
    h: u32,
}

/// The wallpaper scaled down to SEND_MAX on its longest side, as a PNG data
/// URL, with its original size. Windows' own decoders read it, so any
/// format the desktop can show works (JPEG, PNG, BMP, WebP, HEIF...).
fn picture(path: &Path) -> Option<Picture> {
    if path.metadata().ok()?.len() > MAX_BYTES {
        return None;
    }
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let decoder = wic
            .CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let s = (SEND_MAX as f64 / w.max(h) as f64).min(1.0);
        let tw = ((w as f64 * s).round() as u32).max(1);
        let th = ((h as f64 * s).round() as u32).max(1);
        let scaler = wic.CreateBitmapScaler().ok()?;
        scaler.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant).ok()?;
        let rgb = wic.CreateFormatConverter().ok()?;
        rgb.Initialize(
            &scaler,
            &GUID_WICPixelFormat24bppRGB,
            WICBitmapDitherTypeNone,
            None::<&IWICPalette>,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let stride = tw * 3;
        let mut px = vec![0u8; (stride * th) as usize];
        rgb.CopyPixels(std::ptr::null(), stride, &mut px).ok()?;

        let mut buf = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut buf, tw, th);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::Fast);
            let mut writer = enc.write_header().ok()?;
            writer.write_image_data(&px).ok()?;
        }
        Some(Picture { src: format!("data:image/png;base64,{}", STANDARD.encode(&buf)), w, h })
    }
}
