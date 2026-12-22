//! Quick apps: the apps in the Start menu's "All apps" list (the shell's
//! AppsFolder), with their icons, launched by their AppsFolder id. That one
//! id works for packaged apps (Calculator, WhatsApp) and desktop apps
//! (Chrome, VS Code) alike.

use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
    thread,
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use tauri::AppHandle;
use windows::{
    core::{Interface, Result, GUID, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::{
            DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
            BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
        },
        Storage::EnhancedStorage::PKEY_Link_TargetParsingPath,
        System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED},
        UI::{
            Shell::{
                BHID_EnumItems, IEnumShellItems, IShellItem, IShellItem2, IShellItemImageFactory,
                SHCreateItemFromParsingName, SHGetKnownFolderPath, ShellExecuteW, KF_FLAG_DEFAULT,
                SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, SIIGBF_BIGGERSIZEOK,
                SIIGBF_ICONONLY,
            },
            WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY, SW_SHOWNORMAL},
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

/// What a running window is matched against: the app's id (an AppUserModelID
/// for packaged apps and for desktop apps whose shortcut sets one), its
/// lowercase display name, and, for desktop apps, the executable its shortcut
/// starts. All lowercase.
#[derive(Clone)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub exe: Option<String>,
}

static READY: AtomicBool = AtomicBool::new(false);

pub fn is_ready() -> bool {
    READY.load(Ordering::Acquire)
}

pub fn targets() -> &'static Mutex<HashMap<String, Target>> {
    static TARGETS: OnceLock<Mutex<HashMap<String, Target>>> = OnceLock::new();
    TARGETS.get_or_init(Default::default)
}

/// Run `f` on a fresh single-threaded COM apartment, which some shell icon
/// handlers need.
pub fn on_sta<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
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
    crate::spawn("apps", move || {
        let list = on_sta(|| list().unwrap_or_default()).unwrap_or_default();
        publish(&app, "apps://list", &list);
    });
}

/// The executable a desktop app's shortcut starts, lowercase. Packaged apps
/// have none.
fn exe(item: &IShellItem, id: &str) -> Option<String> {
    let linked = item.cast::<IShellItem2>().ok().and_then(|item| unsafe {
        let p = item.GetString(&PKEY_Link_TargetParsingPath).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    });
    let path = linked.or_else(|| known_folder_path(id))?;
    let path = path.to_lowercase();
    path.ends_with(".exe").then_some(path)
}

/// Desktop apps without a shortcut AUMID get ids like
/// `{6D809377-6AF0-444B-8957-A3773F02200E}\App\app.exe`: a known folder,
/// then a path in it.
fn known_folder_path(id: &str) -> Option<String> {
    if id.len() > 2 && id.as_bytes()[1] == b':' {
        return Some(id.to_string());
    }
    let rest = id.strip_prefix('{')?;
    let (guid, path) = rest.split_once("}\\")?;
    let guid = GUID::try_from(guid).ok()?;
    unsafe {
        let p = SHGetKnownFolderPath(&guid, KF_FLAG_DEFAULT, None).ok()?;
        let base = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        Some(format!("{}\\{path}", base?))
    }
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
    let mut found = HashMap::new();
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
                let target = Target {
                    id: id.to_lowercase(),
                    name: name.to_lowercase(),
                    exe: exe(item, &id),
                };
                found.insert(id.clone(), target);
                out.push(App { id, name });
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| a.id == b.id);
    *targets().lock().unwrap() = found;
    READY.store(true, Ordering::Release);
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

/// Resolve an icon for a notification from its AppUserModelID or app name.
/// Desktop apps (Chrome, Discord, etc.) often have no Toast logo in
/// `UserNotificationListener`, so fall back to their Start menu / exe icon.
pub fn icon_for_notice(app_id: Option<&str>, app_name: &str) -> Option<String> {
    let app_id_lower = app_id.map(str::to_lowercase);
    let app_name_lower = app_name.trim().to_lowercase();

    let matched_id = {
        let map = targets().lock().unwrap();
        let by_exact_id = app_id_lower
            .as_deref()
            .and_then(|id| map.iter().find(|(_, t)| t.id == id).map(|(k, _)| k.clone()));
        let by_prefix_id = by_exact_id.or_else(|| {
            let id = app_id_lower.as_deref()?;
            map.iter()
                .filter(|(_, t)| {
                    !t.id.is_empty()
                        && (id.starts_with(&format!("{}.", t.id))
                            || id.starts_with(&format!("{}_", t.id))
                            || id.starts_with(&format!("{}!", t.id)))
                })
                .max_by_key(|(_, t)| t.id.len())
                .map(|(k, _)| k.clone())
        });
        let by_name = by_prefix_id.or_else(|| {
            if app_name_lower.is_empty() {
                return None;
            }
            map.iter()
                .find(|(_, t)| t.name == app_name_lower)
                .map(|(k, _)| k.clone())
        });
        by_name.or_else(|| {
            let id = app_id_lower.as_deref()?;
            if !id.ends_with(".exe") {
                return None;
            }
            let file = Path::new(id).file_name()?;
            map.iter()
                .find(|(_, t)| {
                    t.exe.as_deref() == Some(id)
                        || t.exe.as_deref().and_then(|p| Path::new(p).file_name()) == Some(file)
                })
                .map(|(k, _)| k.clone())
        })
    };

    if let Some(id) = matched_id {
        return cached_icons(vec![id.clone()], |k| format!("shell:AppsFolder\\{k}"))
            .into_values()
            .next();
    }

    if let Some(id) = app_id {
        if let Some(path) = known_folder_path(id).filter(|p| Path::new(p).exists()) {
            return cached_icons(vec![path], |p| p.to_string()).into_values().next();
        }
        // Only cache a direct AppsFolder hit if it succeeds, so profile AUMIDs
        // don't poison the cache before `targets` finishes loading.
        if let Some(png) = on_sta({
            let parsing = format!("shell:AppsFolder\\{id}");
            move || icon(&parsing).ok()
        })
        .flatten()
        {
            icons().lock().unwrap().insert(id.to_string(), Some(png.clone()));
            return Some(png);
        }
    }

    None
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
        let _ = AllowSetForegroundWindow(ASFW_ANY);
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
