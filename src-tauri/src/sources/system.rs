//! Battery, Caps Lock, fullscreen apps and time away. All of these are cheap
//! reads, so one thread polls them: Caps Lock every 100 ms, the rest every 2 s.

use std::{sync::atomic::Ordering, thread, time::Duration};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use windows::Win32::{
    System::{Power::GetSystemPowerStatus, Power::SYSTEM_POWER_STATUS, SystemInformation::GetTickCount},
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, GetLastInputInfo, LASTINPUTINFO, VK_CAPITAL},
        Shell::{
            SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE,
            QUNS_RUNNING_D3D_FULL_SCREEN,
        },
    },
};

use crate::{
    bus::publish,
    island::{IslandState, LABEL},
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

pub fn start(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let mut caps: Option<bool> = None;
        let mut power: Option<Power> = None;
        let mut fullscreen: Option<bool> = None;
        let mut away: Option<bool> = None;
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

                let f = fullscreen_app_running();
                if fullscreen != Some(f) {
                    set_hidden(&app, f);
                    publish(&app, "system://fullscreen", &f);
                    fullscreen = Some(f);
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

fn fullscreen_app_running() -> bool {
    match unsafe { SHQueryUserNotificationState() } {
        Ok(state) => {
            state == QUNS_BUSY
                || state == QUNS_RUNNING_D3D_FULL_SCREEN
                || state == QUNS_PRESENTATION_MODE
        }
        Err(_) => false,
    }
}

fn idle_ms() -> u32 {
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

/// Hide the island while a fullscreen game, video or presentation runs.
fn set_hidden(app: &AppHandle, hidden: bool) {
    app.state::<IslandState>().hidden.store(hidden, Ordering::Relaxed);
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = if hidden { win.hide() } else { win.show() };
        if hidden {
            let _ = win.set_ignore_cursor_events(true);
        }
    }
}
