//! The shortcut that opens app search from anywhere: Ctrl+K unless the user
//! picks another in settings, or none.
//!
//! A hotkey registered with Windows belongs to the thread that registered
//! it, and arrives there as a message. One thread owns it, waits for its
//! messages, and registers it again when the setting changes or the island
//! is hidden or shown. While the island is hidden (paused, or a fullscreen
//! app runs) the shortcut is let go, so the app in front gets the keys.

use std::{
    sync::atomic::{AtomicU32, Ordering},
    thread,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
            MOD_SHIFT, MOD_WIN,
        },
        WindowsAndMessaging::{
            GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY,
        },
    },
};

use crate::bus::publish;

/// The thread that owns the hotkey; 0 until it has started.
static THREAD: AtomicU32 = AtomicU32::new(0);
/// Asks that thread to register the shortcut again.
const WM_REFRESH: u32 = WM_APP + 1;
const ID: i32 = 1;

/// The shortcut in settings, and whether Windows let Notch have it. Another
/// app may hold it already.
#[derive(Serialize, Clone, PartialEq)]
struct Status {
    key: String,
    ok: bool,
}

pub fn setup(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || unsafe {
        let mut msg = MSG::default();
        // Make the thread's message queue before anyone posts to it.
        let _ = PeekMessageW(&mut msg, None, WM_APP, WM_APP, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Ordering::Release);

        let mut held: Option<String> = None;
        let mut status: Option<Status> = None;
        apply(&app, &mut held, &mut status);
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            match msg.message {
                WM_HOTKEY => {
                    crate::island::take_keyboard(&app);
                    let _ = app.emit("palette://hotkey", ());
                }
                WM_REFRESH => apply(&app, &mut held, &mut status),
                _ => {}
            }
        }
    });
}

/// Read the setting and the island's visibility again. Cheap; call it after
/// either changes.
pub fn refresh() {
    let id = THREAD.load(Ordering::Acquire);
    if id != 0 {
        unsafe {
            let _ = PostThreadMessageW(id, WM_REFRESH, WPARAM(0), LPARAM(0));
        }
    }
}

/// Hold the shortcut the settings name, or none while the island is hidden.
/// Runs on the hotkey thread.
fn apply(app: &AppHandle, held: &mut Option<String>, status: &mut Option<Status>) {
    let key = crate::settings::get(app).palette_hotkey.trim().to_string();
    let want = (!key.is_empty() && !crate::island::is_hidden(app)).then(|| key.clone());
    if *held == want {
        return;
    }
    if held.take().is_some() {
        unsafe {
            let _ = UnregisterHotKey(None, ID);
        }
    }
    let ok = match want.as_deref().map(parse) {
        None => status.as_ref().filter(|s| s.key == key).is_none_or(|s| s.ok),
        Some(None) => false,
        Some(Some((mods, vk))) => {
            let ok = unsafe { RegisterHotKey(None, ID, mods | MOD_NOREPEAT, vk) }.is_ok();
            if ok {
                *held = want;
            }
            ok
        }
    };
    let next = Status { key, ok };
    if status.as_ref() != Some(&next) {
        publish(app, "palette://hotkey-status", &next);
        *status = Some(next);
    }
}

/// "Ctrl+Shift+K" to modifiers and a virtual-key code. The key names are the
/// ones the settings recorder writes.
fn parse(combo: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = HOT_KEY_MODIFIERS(0);
    let mut vk = None;
    for part in combo.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" => mods |= MOD_WIN,
            _ if vk.is_none() => vk = Some(key_code(part)?),
            _ => return None,
        }
    }
    let vk = vk?;
    // A bare letter would take that key from every app. Function keys may
    // stand alone.
    let function_key = (0x70..=0x87).contains(&vk);
    (mods.0 != 0 || function_key).then_some((mods, vk))
}

fn key_code(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    let b = upper.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) {
        return Some(b[0] as u32);
    }
    if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then_some(0x6F + n);
    }
    Some(match upper.as_str() {
        "SPACE" => 0x20,
        "ENTER" => 0x0D,
        "TAB" => 0x09,
        ";" => 0xBA,
        "=" => 0xBB,
        "," => 0xBC,
        "-" => 0xBD,
        "." => 0xBE,
        "/" => 0xBF,
        "`" => 0xC0,
        "[" => 0xDB,
        "\\" => 0xDC,
        "]" => 0xDD,
        "'" => 0xDE,
        _ => return None,
    })
}
