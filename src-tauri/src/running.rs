//! Which quick apps have a window open, and bringing one to the front the
//! way the taskbar does: start it when nothing is open, restore and focus
//! its window, or minimize it when it is already in front.
//!
//! A window counts when the taskbar would show it: visible, not owned, not a
//! tool window, not cloaked. It belongs to an app when its AppUserModelID
//! (the window's own, else its packaged process's) is the app's id, or when
//! its process runs the executable the app's shortcut starts.

use std::{mem::size_of, path::Path};

use windows::{
    core::{BOOL, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT},
        Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
        Storage::{EnhancedStorage::PKEY_AppUserModel_ID, Packaging::Appx::GetApplicationUserModelId},
        System::{
            Com::{CoTaskMemFree, StructuredStorage::PropVariantToStringAlloc},
            Threading::{
                AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
                PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Input::KeyboardAndMouse::{
                SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
                KEYEVENTF_KEYUP, VK_MENU,
            },
            Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
            WindowsAndMessaging::{
                BringWindowToTop, EnumChildWindows, EnumWindows, GetClassNameW,
                GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
                GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
                SetForegroundWindow, ShowWindow, ShowWindowAsync, GWL_EXSTYLE, GW_OWNER,
                SW_MINIMIZE, SW_RESTORE, SW_SHOW, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW,
            },
        },
    },
};

use crate::apps::{app_launch, on_sta, targets, Target};

/// A taskbar window and what it can be matched by, lowercase.
struct Win {
    hwnd: isize,
    aumids: Vec<String>,
    exe: Option<String>,
}

impl Win {
    fn is(&self, t: &Target) -> bool {
        self.aumids.iter().any(|a| *a == t.id)
            || exe_matches(self.exe.as_deref(), t.exe.as_deref(), &t.id)
    }
}

fn exe_matches(win_exe: Option<&str>, target_exe: Option<&str>, target_id: &str) -> bool {
    let (Some(w), Some(t)) = (win_exe, target_exe) else {
        return false;
    };
    if w == t {
        return true;
    }
    // Squirrel apps (like Discord) put a stub or Update.exe in the app root
    // while the running process runs inside `app-<version>\`.
    let wp = Path::new(w);
    let tp = Path::new(t);
    let (Some(w_dir), Some(t_dir), Some(w_file), Some(t_file)) = (
        wp.parent(),
        tp.parent(),
        wp.file_name().and_then(|s| s.to_str()),
        tp.file_name().and_then(|s| s.to_str()),
    ) else {
        return false;
    };
    let Some(w_parent) = w_dir.parent() else {
        return false;
    };
    let w_folder = w_dir.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if w_parent == t_dir && w_folder.starts_with("app-") {
        return w_file == t_file
            || (t_file == "update.exe" && target_id.starts_with("com.squirrel."));
    }
    false
}

/// The ids among `ids` that have a window open.
#[tauri::command(async)]
pub fn apps_running(ids: Vec<String>) -> Vec<String> {
    let wins = on_sta(windows).unwrap_or_default();
    let targets = targets().lock().unwrap();
    ids.into_iter()
        .filter(|id| targets.get(id).is_some_and(|t| wins.iter().any(|w| w.is(t))))
        .collect()
}

/// A program with a window open: its file name in lower case, and what it
/// calls itself.
#[derive(serde::Serialize)]
pub struct Program {
    exe: String,
    name: String,
}

/// The open apps a tone can be picked for. Apps from the Store are left out:
/// their windows all belong to one Windows program.
#[tauri::command(async)]
pub fn dictation_apps() -> Vec<Program> {
    let mut all: Vec<Program> = Vec::new();
    for path in on_sta(windows).unwrap_or_default().into_iter().filter_map(|w| w.exe) {
        let Some(exe) = Path::new(&path).file_name().and_then(|f| f.to_str()).map(String::from) else { continue };
        if all.iter().any(|p| p.exe == exe) {
            continue;
        }
        let name = crate::sources::stats::describe(&path)
            .unwrap_or_else(|| exe.trim_end_matches(".exe").to_string());
        all.push(Program { exe, name });
    }
    all.sort_by_key(|p| p.name.to_lowercase());
    all
}

/// Like clicking the app on the taskbar. With `toggle` off (opening it from
/// a notification), an app already in front stays there.
#[tauri::command(async)]
pub fn app_activate(id: String, toggle: bool) -> Result<(), String> {
    let target = targets().lock().unwrap().get(&id).cloned();
    let wins: Vec<isize> = match target.clone() {
        Some(t) => on_sta(move || windows().into_iter().filter(|w| w.is(&t)).map(|w| w.hwnd).collect())
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let Some(&top) = wins.first() else {
        // Apps closed to the system tray (like Discord) keep a hidden main
        // window. Showing it from here leaves an Electron app frozen on its
        // last frame, since the app never learns it is visible; starting the
        // app again makes the running copy show the window itself, as the
        // Start menu does. Windows may not let it take the focus, so bring
        // the window to the front once it shows.
        let in_tray = target.as_ref().is_some_and(|t| {
            let t = t.clone();
            on_sta(move || hidden_windows().iter().any(|w| w.is(&t))).unwrap_or(false)
        });
        app_launch(id)?;
        if let (true, Some(t)) = (in_tray, target) {
            crate::spawn("activate", move || focus_when_shown(t));
        }
        return Ok(());
    };
    let fg = unsafe { GetForegroundWindow() }.0 as isize;
    if wins.contains(&fg) {
        if wins.len() > 1 {
            // Several windows: step to the one used longest ago, so repeated
            // clicks go through them all.
            focus(*wins.last().unwrap());
        } else if toggle {
            unsafe {
                let _ = ShowWindowAsync(hwnd(fg), SW_MINIMIZE);
            }
        }
        return Ok(());
    }
    focus(top);
    Ok(())
}

/// Wait a few seconds for the app's window to show, then bring it to front.
fn focus_when_shown(t: Target) {
    for _ in 0..25 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let t = t.clone();
        let found = on_sta(move || windows().into_iter().find(|w| w.is(&t)).map(|w| w.hwnd)).flatten();
        if let Some(h) = found {
            if unsafe { GetForegroundWindow() }.0 as isize != h {
                focus(h);
            }
            return;
        }
    }
}

fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}

fn focus(h: isize) {
    let w = hwnd(h);
    unsafe {
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        } else if !IsWindowVisible(w).as_bool() {
            let _ = ShowWindow(w, SW_SHOW);
        }
        if SetForegroundWindow(w).as_bool() && GetForegroundWindow() == w {
            return;
        }
        // Attach to the current foreground thread to gain foreground permission.
        let fg = GetForegroundWindow();
        let fg_tid = if !fg.is_invalid() { GetWindowThreadProcessId(fg, None) } else { 0 };
        let cur_tid = GetCurrentThreadId();
        let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
        let _ = BringWindowToTop(w);
        let _ = SetForegroundWindow(w);
        if attached {
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        }
        if GetForegroundWindow() == w {
            return;
        }
        // The click went to the non-focusable webview (or an elevated app blocks
        // AttachThreadInput): a synthetic Alt key-up lifts the foreground lock
        // without opening a menu bar.
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_MENU,
                    dwFlags: KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        };
        SendInput(&[input], size_of::<INPUT>() as i32);
        let _ = BringWindowToTop(w);
        let _ = SetForegroundWindow(w);
    }
}

/// What the windows of this process are called, front to back. For a browser
/// that is the page in front in each of them.
pub fn titles(process: u32) -> Vec<String> {
    let mut handles: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut handles as *mut Vec<HWND> as isize));
    }
    let ours = handles.into_iter().filter(|&h| pid(h) == process && unsafe { IsWindowVisible(h) }.as_bool());
    ours.map(title).filter(|t| !t.is_empty()).collect()
}

/// Windows keeps it: a program that hangs does not hold this up.
fn title(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// Taskbar windows, front to back.
fn windows() -> Vec<Win> {
    enum_windows(on_taskbar)
}

/// Hidden main windows of apps minimized to the system tray.
fn hidden_windows() -> Vec<Win> {
    enum_windows(is_tray_window)
}

fn enum_windows(keep: fn(HWND) -> bool) -> Vec<Win> {
    let mut handles: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut handles as *mut Vec<HWND> as isize));
    }
    let me = std::process::id();
    handles.into_iter().filter(|&h| keep(h)).filter_map(|h| describe(h, me)).collect()
}

fn is_tray_window(h: HWND) -> bool {
    unsafe {
        if IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 {
            return false;
        }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let app_window = ex & WS_EX_APPWINDOW.0 != 0;
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if !app_window && (owned || ex & WS_EX_TOOLWINDOW.0 != 0) {
            return false;
        }
        if ex & WS_EX_NOACTIVATE.0 != 0 {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
        if cloaked != 0 {
            return false;
        }
        if matches!(
            class(h).as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "CabinetWClass"
                | "MS_WebcheckMonitor"
        ) {
            return false;
        }
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        (r.right - r.left) >= 200 && (r.bottom - r.top) >= 150
    }
}

unsafe extern "system" fn collect(h: HWND, out: LPARAM) -> BOOL {
    unsafe { (*(out.0 as *mut Vec<HWND>)).push(h) };
    true.into()
}

fn on_taskbar(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 {
            return false;
        }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let app_window = ex & WS_EX_APPWINDOW.0 != 0;
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if !app_window && (owned || ex & WS_EX_TOOLWINDOW.0 != 0) {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
        if cloaked != 0 {
            return false;
        }
        !matches!(
            class(h).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        )
    }
}

fn describe(h: HWND, me: u32) -> Option<Win> {
    let pid = pid(h);
    if pid == me {
        return None;
    }
    let mut aumids = Vec::new();
    if let Some(a) = window_aumid(h) {
        aumids.push(a);
    }
    let mut exe = exe_path(pid);
    // Store apps draw inside a frame owned by ApplicationFrameHost; the app's
    // own process owns a child window.
    if exe.as_deref().is_some_and(|e| e.ends_with("\\applicationframehost.exe")) {
        exe = None;
        if let Some(child) = frame_child_pid(h, pid) {
            if let Some(a) = process_aumid(child) {
                aumids.push(a);
            }
        }
    } else if let Some(a) = process_aumid(pid) {
        aumids.push(a);
    }
    // Explorer's folder windows carry no id of their own.
    if class(h) == "CabinetWClass" {
        aumids.push("microsoft.windows.explorer".into());
    }
    Some(Win { hwnd: h.0 as isize, aumids, exe })
}

fn pid(h: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

fn class(h: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn window_aumid(h: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let p = PropVariantToStringAlloc(&value).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.filter(|s| !s.is_empty()).map(|s| s.to_lowercase())
    }
}

fn frame_child_pid(frame: HWND, frame_pid: u32) -> Option<u32> {
    let mut found = (frame_pid, 0u32);
    unsafe extern "system" fn child(h: HWND, out: LPARAM) -> BOOL {
        let found = unsafe { &mut *(out.0 as *mut (u32, u32)) };
        let p = pid(h);
        if p != found.0 {
            found.1 = p;
            return false.into();
        }
        true.into()
    }
    unsafe {
        let _ = EnumChildWindows(Some(frame), Some(child), LPARAM(&mut found as *mut (u32, u32) as isize));
    }
    (found.1 != 0).then_some(found.1)
}

fn with_process<T>(pid: u32, f: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let out = f(h);
        let _ = CloseHandle(h);
        out
    }
}

pub fn exe_path(pid: u32) -> Option<String> {
    with_process(pid, |h| unsafe {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]).to_lowercase())
    })
}

/// A packaged process's AppUserModelID; desktop processes have none.
fn process_aumid(pid: u32) -> Option<String> {
    with_process(pid, |h| unsafe {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        if GetApplicationUserModelId(h, &mut len, Some(PWSTR(buf.as_mut_ptr()))).0 != 0 {
            return None;
        }
        let n = (len as usize).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..n]).to_lowercase())
    })
}
