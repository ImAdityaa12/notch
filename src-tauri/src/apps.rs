//! Quick apps: the apps in the Start menu's "All apps" list (the shell's
//! AppsFolder), with their icons, launched by their AppsFolder id. That one
//! id works for packaged apps (Calculator, WhatsApp) and desktop apps
//! (Chrome, VS Code) alike.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    thread,
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use tauri::AppHandle;
use windows::{
    core::{Result, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::{
            DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
            BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
        },
        System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED},
        UI::{
            Shell::{
                BHID_EnumItems, IEnumShellItems, IShellItem, IShellItemImageFactory,
                SHCreateItemFromParsingName, ShellExecuteW, SIGDN, SIGDN_NORMALDISPLAY,
                SIGDN_PARENTRELATIVEPARSING, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
};

use crate::bus::publish;

#[derive(Serialize, Clone)]
pub struct App {
    id: String,
    name: String,
}

const ICON_PX: i32 = 64;

fn icons() -> &'static Mutex<HashMap<String, Option<String>>> {
    static ICONS: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    ICONS.get_or_init(Default::default)
}

/// Run `f` on a fresh single-threaded COM apartment, which some shell icon
/// handlers need.
fn on_sta<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let out = f();
        CoUninitialize();
        out
    })
    .join()
    .ok()
}

pub fn setup(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let list = on_sta(|| list().unwrap_or_default()).unwrap_or_default();
        publish(&app, "apps://list", &list);
    });
}

fn name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    unsafe {
        let p: PWSTR = item.GetDisplayName(kind).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

fn list() -> Result<Vec<App>> {
    let folder: IShellItem =
        unsafe { SHCreateItemFromParsingName(&HSTRING::from("shell:AppsFolder"), None)? };
    let items: IEnumShellItems = unsafe { folder.BindToHandler(None, &BHID_EnumItems)? };
    let mut out = Vec::new();
    loop {
        let mut batch: [Option<IShellItem>; 32] = Default::default();
        let mut got = 0u32;
        let _ = unsafe { items.Next(&mut batch, Some(&mut got)) };
        if got == 0 {
            break;
        }
        for item in batch.iter().take(got as usize).flatten() {
            let (Some(id), Some(name)) =
                (name(item, SIGDN_PARENTRELATIVEPARSING), name(item, SIGDN_NORMALDISPLAY))
            else {
                continue;
            };
            if keep(&id, &name) {
                out.push(App { id, name });
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| a.id == b.id);
    Ok(out)
}

/// Leave out uninstallers, web links and documentation that installers put
/// in the Start menu.
fn keep(id: &str, name: &str) -> bool {
    let n = name.to_lowercase();
    let i = id.to_lowercase();
    let junk = ["uninstall", "readme", "release notes", "documentation", "license", "website"];
    !(i.starts_with("http") || i.ends_with(".url") || i.ends_with(".txt") || i.ends_with(".chm")
        || i.ends_with(".pdf") || i.ends_with(".html") || junk.iter().any(|j| n.contains(j)))
}

/// Icons as PNG data URLs, keyed by app id. Cached, since the shell can take
/// a few milliseconds per icon.
#[tauri::command(async)]
pub fn app_icons(ids: Vec<String>) -> HashMap<String, String> {
    cached_icons(ids, |id| format!("shell:AppsFolder\\{id}"))
}

/// Icons of executables by full path, for the Stats tab's top apps.
#[tauri::command(async)]
pub fn exe_icons(paths: Vec<String>) -> HashMap<String, String> {
    let paths = paths.into_iter().filter(|p| p.to_lowercase().ends_with(".exe")).collect();
    cached_icons(paths, |p| p.to_string())
}

fn cached_icons(keys: Vec<String>, parsing: fn(&str) -> String) -> HashMap<String, String> {
    let missing: Vec<String> = {
        let cache = icons().lock().unwrap();
        keys.iter().filter(|k| !cache.contains_key(*k)).cloned().collect()
    };
    if !missing.is_empty() {
        let found = on_sta(move || {
            missing
                .into_iter()
                .map(|k| {
                    let png = icon(&parsing(&k)).ok();
                    (k, png)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
        icons().lock().unwrap().extend(found);
    }
    let cache = icons().lock().unwrap();
    keys.into_iter()
        .filter_map(|k| cache.get(&k).cloned().flatten().map(|png| (k, png)))
        .collect()
}

/// An icon for a shell parsing name: a path, or shell:AppsFolder\<id>.
fn icon(parsing: &str) -> Result<String> {
    let path = HSTRING::from(parsing);
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(&path, None)? };
    let size = SIZE { cx: ICON_PX, cy: ICON_PX };
    let bmp = unsafe { factory.GetImage(size, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)? };
    let out = encode(bmp);
    unsafe {
        let _ = DeleteObject(HGDIOBJ(bmp.0));
    }
    out.ok_or_else(windows::core::Error::empty)
}

/// HBITMAP (32-bit, premultiplied alpha) to a PNG data URL.
fn encode(bmp: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<String> {
    unsafe {
        let mut info = BITMAP::default();
        if GetObjectW(HGDIOBJ(bmp.0), size_of::<BITMAP>() as i32, Some((&mut info as *mut BITMAP).cast())) == 0 {
            return None;
        }
        let (w, h) = (info.bmWidth, info.bmHeight.abs());
        if w <= 0 || h <= 0 || w > 512 || h > 512 {
            return None;
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if lines == 0 {
            return None;
        }
        let any_alpha = px.chunks_exact(4).any(|p| p[3] != 0);
        // Premultiplied when no color channel exceeds its alpha.
        let premultiplied = any_alpha && px.chunks_exact(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
        for p in px.chunks_exact_mut(4) {
            p.swap(0, 2); // BGRA to RGBA
            if !any_alpha {
                p[3] = 255;
            } else if premultiplied && p[3] > 0 && p[3] < 255 {
                let a = p[3] as u32;
                for c in &mut p[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        let mut buf = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut buf, w as u32, h as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().ok()?;
            writer.write_image_data(&px).ok()?;
        }
        Some(format!("data:image/png;base64,{}", STANDARD.encode(&buf)))
    }
}

/// Start an app by its AppsFolder id.
#[tauri::command]
pub fn app_launch(id: String) -> std::result::Result<(), String> {
    if id.is_empty() || id.contains('"') {
        return Err("bad app id".into());
    }
    let target = HSTRING::from(format!("shell:AppsFolder\\{id}"));
    let r = unsafe {
        ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from("explorer.exe"), &target, PCWSTR::null(), SW_SHOWNORMAL)
    };
    if r.0 as isize <= 32 {
        return Err(format!("could not start {id}"));
    }
    Ok(())
}

/// Read the list again, for example after installing an app.
#[tauri::command(async)]
pub fn apps_refresh(app: AppHandle) {
    let list = on_sta(|| list().unwrap_or_default()).unwrap_or_default();
    publish(&app, "apps://list", &list);
}
