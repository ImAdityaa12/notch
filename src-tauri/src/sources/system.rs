//! Battery, Caps Lock, fullscreen apps and time away. All of these are cheap
//! reads, so one thread polls them: Caps Lock every 100 ms, the rest every 2 s.

use std::{thread, time::Duration};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    System::{Power::GetSystemPowerStatus, Power::SYSTEM_POWER_STATUS, SystemInformation::GetTickCount},
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, GetLastInputInfo, LASTINPUTINFO, VK_CAPITAL},
        Shell::{SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN},
        WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect, IsZoomed},
    },
};

use crate::{
    bus::publish,
    settings,
    island::{set_hidden, Hide},
};

/// No input for this long pauses the idle animation.
const AWAY_AFTER_MS: u32 = 10 * 60 * 1000;

#[derive(Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Power {
    has_battery: bool,
    percent: u8,
    charging: bool,
    /// Seconds of battery left, when Windows knows.
    seconds_left: Option<u32>,
    saver: bool,
}

/// Apps using the microphone or camera right now.
#[derive(Serialize, Clone, Default, PartialEq)]
struct Privacy {
    mic: Vec<String>,
    camera: Vec<String>,
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    crate::spawn("system", move || {
        let mut caps: Option<bool> = None;
        let mut power: Option<Power> = None;
        let mut fullscreen: Option<bool> = None;
        let mut away: Option<bool> = None;
        let mut privacy: Option<Privacy> = None;
        let mut tick: u32 = 0;
        loop {
            let c = caps_lock();
            if caps != Some(c) {
                publish(&app, "keys://caps", &c);
                caps = Some(c);
            }

            if tick % 20 == 0 {
                if let Some(p) = read_power() {
                    if power != Some(p) {
                        publish(&app, "power://status", &p);
                        power = Some(p);
                    }
                }

                let island = app
                    .get_webview_window(crate::island::LABEL)
                    .and_then(|w| w.hwnd().ok())
                    .map(|h| HWND(h.0 as _));
                let f = fullscreen_app_running(island);
                if fullscreen != Some(f) {
                    set_hidden(&app, Hide::Fullscreen, f);
                    publish(&app, "system://fullscreen", &f);
                    fullscreen = Some(f);
                }

                let p = if settings::enabled(&app, |m| m.privacy) {
                    Privacy { mic: in_use("microphone"), camera: in_use("webcam") }
                } else {
                    Privacy::default()
                };
                if privacy.as_ref() != Some(&p) {
                    publish(&app, "privacy://state", &p);
                    privacy = Some(p);
                }

                let a = idle_ms() > AWAY_AFTER_MS;
                if away != Some(a) {
                    publish(&app, "system://away", &a);
                    away = Some(a);
                }
            }

            tick = tick.wrapping_add(1);
            thread::sleep(Duration::from_millis(100));
        }
    });
}

fn caps_lock() -> bool {
    unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0 }
}

fn read_power() -> Option<Power> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    let has_battery = s.BatteryFlag != 128 && s.BatteryFlag != 255;
    Some(Power {
        has_battery,
        percent: if s.BatteryLifePercent > 100 { 100 } else { s.BatteryLifePercent },
        charging: s.ACLineStatus == 1,
        seconds_left: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime),
        saver: s.SystemStatusFlag == 1,
    })
}

/// A game, video or presentation fills the display the island is on.
///
/// Windows' own answer (`SHQueryUserNotificationState` returning QUNS_BUSY)
/// also comes back for some plain maximized windows, so only its exclusive
/// fullscreen and presentation states are taken from it; the rest is the
/// foreground window covering the island's whole display (taskbar area too),
/// without being merely maximized.
fn fullscreen_app_running(island: Option<HWND>) -> bool {
    if let Ok(s) = unsafe { SHQueryUserNotificationState() } {
        if s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE {
            return true;
        }
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() || Some(fg) == island || IsZoomed(fg).as_bool() {
            return false;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(fg, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        // The desktop and the taskbar are not apps.
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return false;
        }
        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if let Some(island) = island {
            if MonitorFromWindow(island, MONITOR_DEFAULTTONEAREST) != monitor {
                return false;
            }
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        if !GetMonitorInfoW(monitor, &mut info).as_bool() || GetWindowRect(fg, &mut r).is_err() {
            return false;
        }
        let m = info.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// Milliseconds since the last keyboard or mouse input.
pub(crate) fn idle_ms() -> u32 {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        unsafe { GetTickCount() }.wrapping_sub(info.dwTime)
    } else {
        0
    }
}

/// Apps using a device, from the privacy store Windows keeps for the
/// microphone and camera indicators: an app is using it while its
/// `LastUsedTimeStop` is 0. Desktop apps sit under `NonPackaged`. Notch itself
/// is left out: while it listens, the island already shows that.
fn in_use(device: &str) -> Vec<String> {
    let own = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    let base = format!(
        "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{device}"
    );
    let mut names = Vec::new();
    for (path, packaged) in [(base.clone(), true), (format!("{base}\\NonPackaged"), false)] {
        for key in registry::subkeys(&path) {
            if key == "NonPackaged" {
                continue;
            }
            let full = format!("{path}\\{key}");
            let start = registry::qword(&full, "LastUsedTimeStart").unwrap_or(0);
            let stop = registry::qword(&full, "LastUsedTimeStop").unwrap_or(1);
            if start != 0 && stop == 0 {
                let name = if packaged {
                    // Microsoft.WindowsCamera_8wekyb3d8bbwe
                    let family = key.split('_').next().unwrap_or(&key);
                    family.rsplit('.').next().unwrap_or(family).to_string()
                } else {
                    // C:#Program Files#Zoom#bin#Zoom.exe
                    key.replace('#', "\\")
                };
                if name.eq_ignore_ascii_case(&own) {
                    continue;
                }
                let name = crate::sources::media::app_name(&name);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    names
}

mod registry {
    use windows::{
        core::{HSTRING, PWSTR},
        Win32::{
            Foundation::ERROR_SUCCESS,
            System::Registry::{
                RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER,
                KEY_READ, RRF_RT_REG_QWORD,
            },
        },
    };

    pub fn subkeys(path: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut key = HKEY::default();
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut key)
                != ERROR_SUCCESS
            {
                return out;
            }
            let mut buf = [0u16; 512];
            let mut i = 0;
            loop {
                let mut len = buf.len() as u32;
                let r = RegEnumKeyExW(key, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None);
                if r != ERROR_SUCCESS {
                    break;
                }
                out.push(String::from_utf16_lossy(&buf[..len as usize]));
                i += 1;
            }
            let _ = RegCloseKey(key);
        }
        out
    }

    pub fn qword(path: &str, name: &str) -> Option<u64> {
        let mut value = 0u64;
        let mut size = 8u32;
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(path),
                &HSTRING::from(name),
                RRF_RT_REG_QWORD,
                None,
                Some((&mut value as *mut u64).cast()),
                Some(&mut size),
            )
            .ok()
            .ok()?;
        }
        Some(value)
    }
}
