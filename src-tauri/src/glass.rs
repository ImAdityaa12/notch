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
    core::{PCWSTR, PWSTR},
    Win32::{
        System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED},
        UI::Shell::{DesktopWallpaper, IDesktopWallpaper, DWPOS_CENTER, DWPOS_FIT, DWPOS_STRETCH, DWPOS_TILE},
    },
};

use crate::{bus, island::LABEL};

/// How often to look for a new wallpaper (slideshows, Spotlight) when
/// nothing nudges sooner.
const POLL: Duration = Duration::from_secs(4);
/// Larger pictures are skipped: the island falls back to the desktop colour.
const MAX_BYTES: u64 = 16 << 20;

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
    /// The picture as a data URL, or none for a solid colour desktop.
    src: Option<String>,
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
                    let src = path.as_deref().and_then(data_url);
                    let color = format!("#{:02x}{:02x}{:02x}", color & 0xff, (color >> 8) & 0xff, (color >> 16) & 0xff);
                    bus::publish(&app, "glass://wallpaper", &Wallpaper { src, fit, color });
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

fn data_url(path: &Path) -> Option<String> {
    if path.metadata().ok()?.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    // The webview decodes by content; this only names the common cases.
    let mime = match bytes.get(..4)? {
        [0x89, b'P', b'N', b'G'] => "image/png",
        [b'B', b'M', ..] => "image/bmp",
        [b'R', b'I', b'F', b'F'] => "image/webp",
        _ => "image/jpeg",
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(&bytes)))
}
