//! Shortcuts that work from anywhere: app search (Ctrl+K), hold to talk
//! (Ctrl+Shift+Space), hold to edit (Alt+Win), and marking a moment of a call
//! (Ctrl+Alt+M), unless the user picks others in settings, or none.
//!
//! A hotkey registered with Windows belongs to the thread that registered
//! it, and arrives there as a message. One thread owns them all, waits for
//! their messages, and registers them again when a setting changes or the
//! island is hidden or shown. While the island is hidden (paused, or a
//! fullscreen app runs) they are let go, so the app in front gets the keys.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
            MOD_SHIFT, MOD_WIN, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
        },
        WindowsAndMessaging::{
            GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY,
        },
    },
};

use crate::{bus::publish, dictation, meeting, settings::Settings};

/// The thread that owns the hotkeys; 0 until it has started.
static THREAD: AtomicU32 = AtomicU32::new(0);
/// Settings is recording a new shortcut: let go of them all, so the page
/// sees every key.
static RECORDING: AtomicBool = AtomicBool::new(false);
/// Asks that thread to register the shortcuts again.
const WM_REFRESH: u32 = WM_APP + 1;
/// Asks it to remove the key guard (dictation/hold.rs) numbered in `wParam`.
const WM_UNGUARD: u32 = WM_APP + 2;

/// The shortcut in settings, and whether Windows let Notch have it. Another
/// app may hold it already.
#[derive(Serialize, Clone, PartialEq)]
struct Status {
    key: String,
    ok: bool,
}

/// One shortcut: where it is set, and what became of it.
struct Slot {
    id: i32,
    key: fn(&Settings) -> &str,
    event: &'static str,
    pressed: fn(&AppHandle, &MSG),
    /// May be Ctrl+Win and the like, with no other key.
    alone: bool,
    held: Option<String>,
    status: Option<Status>,
}

impl Slot {
    fn new(id: i32, key: fn(&Settings) -> &str, event: &'static str, pressed: fn(&AppHandle, &MSG)) -> Self {
        Self { id, key, event, pressed, alone: false, held: None, status: None }
    }

    /// The numbers this slot registers with Windows: one for each key that can
    /// complete the shortcut.
    fn ids(&self) -> std::ops::Range<i32> {
        self.id * 10..(self.id + 1) * 10
    }

    /// All of them or none. False when Windows does not give it out.
    fn register(&self, combo: &str) -> bool {
        let Some((mods, keys)) = parse(combo, self.alone) else { return false };
        let ok = self
            .ids()
            .zip(&keys)
            .all(|(id, vk)| unsafe { RegisterHotKey(None, id, mods | MOD_NOREPEAT, *vk) }.is_ok());
        if !ok {
            self.unregister();
        }
        ok
    }

    fn unregister(&self) {
        for id in self.ids() {
            unsafe {
                let _ = UnregisterHotKey(None, id);
            }
        }
    }
}

fn slots() -> [Slot; 4] {
    [
        Slot::new(1, |s| &s.palette_hotkey, "palette://hotkey-status", |app, _| {
            crate::island::take_keyboard(app);
            let _ = app.emit("palette://hotkey", ());
        }),
        Slot { alone: true, ..Slot::new(
            2,
            |s| if s.modules.dictation { &s.dictation.hotkey } else { "" },
            "dictation://hotkey-status",
            |app, msg| dictation::press(app, combo(msg), dictation::Purpose::Dictate),
        ) },
        Slot { alone: true, ..Slot::new(
            3,
            // Without the text model there is nothing to edit with, and the
            // keys stay with the other apps.
            |s| if s.modules.dictation && dictation::can_edit() { &s.dictation.edit_hotkey } else { "" },
            "dictation://edit-hotkey-status",
            |app, msg| dictation::press(app, combo(msg), dictation::Purpose::Edit),
        ) },
        // Only during a call: the rest of the time other apps can use the keys.
        Slot::new(
            4,
            |s| if meeting::is_on() { &s.meeting.mark_hotkey } else { "" },
            "meeting://mark-hotkey-status",
            |_, _| meeting::meeting_mark(),
        ),
    ]
}

/// The message carries the modifiers and the key themselves.
fn combo(msg: &MSG) -> dictation::hold::Combo {
    let (mods, vk) = (msg.lParam.0 as u32 & 0xFFFF, msg.lParam.0 as u32 >> 16);
    dictation::hold::Combo { mods: HOT_KEY_MODIFIERS(mods), vk }
}

pub fn setup(app: &AppHandle) {
    let app = app.clone();
    crate::spawn("hotkey", move || unsafe {
        let mut msg = MSG::default();
        // Make the thread's message queue before anyone posts to it.
        let _ = PeekMessageW(&mut msg, None, WM_APP, WM_APP, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Ordering::Release);

        let mut slots = slots();
        apply(&app, &mut slots);
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            match msg.message {
                WM_HOTKEY => {
                    if let Some(slot) = slots.iter().find(|s| s.ids().contains(&(msg.wParam.0 as i32))) {
                        (slot.pressed)(&app, &msg);
                    }
                }
                WM_REFRESH => apply(&app, &mut slots),
                WM_UNGUARD => dictation::hold::unguard(msg.wParam.0 as u32),
                _ => {}
            }
        }
    });
}

/// Read the settings and the island's visibility again. Cheap; call it after
/// either changes.
pub fn refresh() {
    post(WM_REFRESH, 0);
}

/// Remove the key guard, on the thread it belongs to.
pub fn unguard(number: u32) {
    post(WM_UNGUARD, number as usize);
}

fn post(message: u32, value: usize) {
    let id = THREAD.load(Ordering::Acquire);
    if id != 0 {
        unsafe {
            let _ = PostThreadMessageW(id, message, WPARAM(value), LPARAM(0));
        }
    }
}

/// Settings starts or stops recording a new shortcut.
#[tauri::command]
pub fn hotkey_record(on: bool) {
    RECORDING.store(on, Ordering::Relaxed);
    refresh();
}

/// Hold the shortcuts the settings name, or none while the island is hidden.
/// Runs on the hotkey thread.
fn apply(app: &AppHandle, slots: &mut [Slot]) {
    let settings = crate::settings::get(app);
    let off = crate::island::is_hidden(app) || RECORDING.load(Ordering::Relaxed);
    let wanted = |slot: &Slot| {
        let key = (slot.key)(&settings).trim().to_string();
        let want = (!key.is_empty() && !off).then(|| key.clone());
        (key, want)
    };
    // Let go of every changed one first: one may take over another's keys.
    for slot in slots.iter_mut() {
        if slot.held.is_some() && slot.held != wanted(slot).1 {
            slot.held = None;
            slot.unregister();
        }
    }
    for slot in slots.iter_mut() {
        let (key, want) = wanted(slot);
        let ok = if slot.held == want {
            // Nothing to do, or nothing to hold right now: what was last
            // known about this shortcut still stands.
            slot.held.is_some() || slot.status.as_ref().filter(|s| s.key == key).is_none_or(|s| s.ok)
        } else {
            let ok = want.as_deref().is_some_and(|combo| slot.register(combo));
            if ok {
                slot.held = want;
            }
            ok
        };
        let next = Status { key, ok };
        if slot.status.as_ref() != Some(&next) {
            publish(app, slot.event, &next);
            slot.status = Some(next);
        }
    }
}

/// "Ctrl+Shift+K" to modifiers and a virtual-key code. The key names are the
/// ones the settings recorder writes.
///
/// `alone` allows Ctrl+Win and the like with no other key. Windows reports
/// such a shortcut for the modifier that goes down last, so there is a code
/// for each. Win has to be one of them: Ctrl+Shift alone is the start of too
/// many shortcuts in every app.
fn parse(combo: &str, alone: bool) -> Option<(HOT_KEY_MODIFIERS, Vec<u32>)> {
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
    let Some(vk) = vk else {
        let keys = [(MOD_CONTROL, VK_CONTROL), (MOD_ALT, VK_MENU), (MOD_SHIFT, VK_SHIFT), (MOD_WIN, VK_LWIN), (MOD_WIN, VK_RWIN)];
        let fine = alone && mods.contains(MOD_WIN) && mods != MOD_WIN;
        return fine.then(|| (mods, keys.iter().filter(|(m, _)| mods.contains(*m)).map(|(_, vk)| vk.0 as u32).collect()));
    };
    // A bare letter would take that key from every app. Function keys may
    // stand alone.
    let function_key = (0x70..=0x87).contains(&vk);
    (mods.0 != 0 || function_key).then(|| (mods, vec![vk]))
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
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        "END" => 0x23,
        "HOME" => 0x24,
        "LEFT" => 0x25,
        "UP" => 0x26,
        "RIGHT" => 0x27,
        "DOWN" => 0x28,
        "INSERT" => 0x2D,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_shortcuts() {
        let parse = |combo| parse(combo, false).map(|(mods, keys)| (mods, keys[0]));
        assert_eq!(parse("Ctrl+K"), Some((MOD_CONTROL, 0x4B)));
        assert_eq!(parse("Ctrl+Shift+Space"), Some((MOD_CONTROL | MOD_SHIFT, 0x20)));
        assert_eq!(parse("F9"), Some((HOT_KEY_MODIFIERS(0), 0x78)));
        assert_eq!(parse("Ctrl+Insert"), Some((MOD_CONTROL, 0x2D)));
        // A bare key would take it from every app; two keys are no shortcut.
        assert_eq!(parse("K"), None);
        assert_eq!(parse("Ctrl+K+J"), None);
        assert_eq!(parse("Ctrl"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn modifiers_alone() {
        let keys = |combo, alone| parse(combo, alone).map(|(_, keys)| keys);
        assert_eq!(keys("Ctrl+Win", true), Some(vec![0x11, 0x5B, 0x5C]));
        assert_eq!(keys("Ctrl+Win", false), None);
        // The start of other shortcuts, or of the Start menu.
        assert_eq!(keys("Ctrl+Shift", true), None);
        assert_eq!(keys("Win", true), None);
        assert_eq!(keys("Ctrl+Win+D", true), Some(vec![0x44]));
    }

    #[test]
    fn each_shortcut_has_its_own_number_and_event() {
        let all = slots();
        for (i, x) in all.iter().enumerate() {
            for y in &all[i + 1..] {
                assert!(x.ids().all(|id| !y.ids().contains(&id)));
                assert_ne!(x.event, y.event);
            }
        }
        let [a, b, c, d] = all;
        // Dictation is off until the user turns it on, and holds no keys.
        let mut s = Settings::default();
        assert_eq!((b.key)(&s), "");
        s.modules.dictation = true;
        assert_eq!((b.key)(&s), "Ctrl+Shift+Space");
        // No text model here.
        assert_eq!((c.key)(&s), "");
        assert!(parse(&s.dictation.edit_hotkey, true).is_some());
        assert_eq!((a.key)(&s), "Ctrl+K");
        // No call is being recorded.
        assert_eq!((d.key)(&s), "");
        assert!(parse(&s.meeting.mark_hotkey, false).is_some());
    }
}
