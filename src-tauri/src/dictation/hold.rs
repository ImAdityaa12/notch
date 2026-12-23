//! Knowing when the shortcut is let go.
//!
//! Windows reports only the press of a hotkey, so the release is found by
//! asking for the key states every few milliseconds, only while it is held.
//!
//! A keyboard hook also runs for that short time, never otherwise. It hides
//! two things from the app in front: Esc (with Ctrl and Shift down, Windows
//! would open Task Manager instead of cancelling) and the main key's repeats,
//! which would type spaces when Ctrl comes up a moment before Space. For a
//! shortcut like Ctrl+Win it also notices another key, which makes it a
//! different shortcut (Ctrl+Win+Left), and lets that one through.

use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, SendInput, HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
            KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LWIN,
            VK_MENU, VK_RWIN, VK_SHIFT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT,
            WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
        },
    },
};

/// Unassigned, so no app does anything with it.
const NO_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

#[derive(Clone, Copy)]
pub struct Combo {
    pub mods: HOT_KEY_MODIFIERS,
    pub vk: u32,
}

impl Combo {
    /// Ctrl+Win and the like: no key of its own.
    fn is_alone(&self) -> bool {
        is_modifier(self.vk)
    }

    /// Every key of the shortcut is still down.
    pub fn is_held(&self) -> bool {
        down(VIRTUAL_KEY(self.vk as u16))
            && [(MOD_CONTROL, VK_CONTROL), (MOD_SHIFT, VK_SHIFT), (MOD_ALT, VK_MENU)]
                .iter()
                .all(|(m, vk)| !self.mods.contains(*m) || down(*vk))
            && (!self.mods.contains(MOD_WIN) || down(VK_LWIN) || down(VK_RWIN))
    }

    /// Wait until nothing is held that would turn a pasted Ctrl+V into some
    /// other shortcut. False when that does not happen in time.
    pub fn wait_clear(&self, limit: Duration) -> bool {
        let start = Instant::now();
        while modifiers_down() || down(VIRTUAL_KEY(self.vk as u16)) {
            if start.elapsed() > limit {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
        true
    }
}

fn is_modifier(vk: u32) -> bool {
    // Shift, Ctrl and Alt, and each of them left and right; and Win.
    matches!(vk, 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C)
}

fn down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000 != 0 }
}

pub fn modifiers_down() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(down)
}

/// Press and release keys, the modifier first. False when Windows took fewer.
pub fn send(keys: &[VIRTUAL_KEY]) -> bool {
    let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                ..Default::default()
            },
        },
    };
    let inputs: Vec<INPUT> =
        keys.iter().map(|k| key(*k, false)).chain(keys.iter().rev().map(|k| key(*k, true))).collect();
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) as usize == inputs.len() }
}

/* ---------- The guard ---------- */

/// Counts guards, so a late request to remove one leaves the next alone.
static NUMBER: AtomicU32 = AtomicU32::new(0);
/// The key whose repeats are hidden.
static KEY: AtomicU32 = AtomicU32::new(0);
/// Esc cancels, and is hidden, only while this is on.
static LISTENING: AtomicBool = AtomicBool::new(false);
static ESCAPED: AtomicBool = AtomicBool::new(false);
/// The shortcut has no key of its own, so any other key cancels too.
static ALONE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
}

/// Start hiding those keys. Call on the hotkey thread, which has the message
/// loop a hook needs. Without the hook, holding and letting go still work.
pub fn guard(combo: Combo) -> u32 {
    let number = NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
    KEY.store(combo.vk, Ordering::Relaxed);
    ESCAPED.store(false, Ordering::Relaxed);
    ALONE.store(combo.is_alone(), Ordering::Relaxed);
    LISTENING.store(true, Ordering::Relaxed);
    if HOOK.get().is_none() {
        unsafe {
            if let Ok(module) = GetModuleHandleW(None) {
                HOOK.set(SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(module.into()), 0).ok());
            }
        }
    }
    // Windows keeps the shortcut's main key from the app, which then sees
    // Ctrl and Shift (or Alt) alone. Alone they open menus and switch the
    // keyboard language when let go; a key in between prevents that.
    mask();
    number
}

/// Keeps the modifiers from doing something of their own when let go, such as
/// Win opening the Start menu.
pub fn mask() {
    send(&[NO_KEY]);
}

/// Esc was pressed since the guard went up, or a key that makes this another
/// shortcut.
pub fn escaped() -> bool {
    ESCAPED.load(Ordering::Relaxed)
}

/// Listening is over: Esc belongs to the app again. The hook goes once the
/// main key is up, so its last repeats stay hidden too.
pub fn release(number: u32, combo: Combo) {
    LISTENING.store(false, Ordering::Relaxed);
    crate::spawn("keys", move || {
        let start = Instant::now();
        while down(VIRTUAL_KEY(combo.vk as u16)) && start.elapsed() < Duration::from_secs(60) {
            thread::sleep(Duration::from_millis(10));
        }
        crate::hotkey::unguard(number);
    });
}

/// Remove the hook. Runs on the hotkey thread.
pub fn unguard(number: u32) {
    if number != NUMBER.load(Ordering::Relaxed) {
        return;
    }
    if let Some(h) = HOOK.take() {
        unsafe {
            let _ = UnhookWindowsHookEx(h);
        }
    }
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let vk = unsafe { (*(lp.0 as *const KBDLLHOOKSTRUCT)).vkCode };
        let pressed = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if vk == VK_ESCAPE.0 as u32 && pressed && LISTENING.load(Ordering::Relaxed) {
            ESCAPED.store(true, Ordering::Relaxed);
            return LRESULT(1);
        }
        if pressed
            && ALONE.load(Ordering::Relaxed)
            && LISTENING.load(Ordering::Relaxed)
            && !is_modifier(vk)
            && vk != NO_KEY.0 as u32
        {
            ESCAPED.store(true, Ordering::Relaxed);
        }
        if vk == KEY.load(Ordering::Relaxed) && pressed {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}
