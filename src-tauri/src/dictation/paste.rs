//! Putting the text where the cursor is: through the clipboard and Ctrl+V,
//! the one way nearly every app takes text. The rules are in PLAN.md
//! section 14g.

use std::{path::Path, time::Duration};

use windows::{
    core::PWSTR,
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND},
        Security::{
            GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
            TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
        },
        System::Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::{
            Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_C, VK_CONTROL, VK_INSERT, VK_SHIFT, VK_V},
            WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId},
        },
    },
};

use super::hold;
use crate::sources::clipboard;

/// How long an app gets to read the clipboard before the old content is put
/// back. A busy app that reads later would paste the old content instead.
const READ_TIME: Duration = Duration::from_millis(1000);
/// How long to wait for the person to let go of all keys.
const KEYS_TIME: Duration = Duration::from_secs(10);

/// Why the text was not pasted. The island then shows it with a Copy button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kept {
    /// Another window is in front now, or none was at the start.
    Moved,
    /// The app runs as administrator; Windows would drop the keys unsaid.
    Admin,
    /// A key is still held.
    Keys,
    Clipboard,
    /// For an edit: a terminal, where Ctrl+C stops the program.
    Terminal,
    /// Nothing is selected.
    Nothing,
    /// Something else is selected than before.
    Changed,
}

/// The window that was in front when the shortcut was pressed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Target {
    window: isize,
    process: u32,
}

impl Target {
    pub fn front() -> Self {
        unsafe {
            let window = GetForegroundWindow();
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            Self { window: window.0 as isize, process }
        }
    }

    pub fn is_front(&self) -> bool {
        self.window != 0 && *self == Self::front()
    }

    /// Runs with more rights than Notch, as administrator for example. True
    /// when Windows does not say.
    pub fn is_above(&self) -> bool {
        // No window at all, as for a moment between two apps.
        if self.process == 0 {
            return false;
        }
        match (level(Some(self.process)), level(None)) {
            (Some(theirs), Some(ours)) => theirs > ours,
            _ => true,
        }
    }

    fn class(&self) -> String {
        let mut name = [0u16; 128];
        let n = unsafe { GetClassNameW(HWND(self.window as _), &mut name) };
        String::from_utf16_lossy(&name[..n as usize])
    }

    /// The program's file name, in lower case.
    pub fn program(&self) -> String {
        let path = unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, self.process).ok().and_then(|process| {
                let mut path = [0u16; 1024];
                let mut n = path.len() as u32;
                let r = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n);
                let _ = CloseHandle(process);
                r.ok().map(|()| String::from_utf16_lossy(&path[..n as usize]))
            })
        };
        path.as_deref()
            .and_then(|p| Path::new(p).file_name())
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    }
}

/// Apps whose text is not read for corrections. A terminal's text is not the
/// person's, and code editors change how they work, and ask about it, when
/// something reads them the way a screen reader does.
const UNREAD: [&str; 8] = [
    "code.exe",
    "code - insiders.exe",
    "vscodium.exe",
    "cursor.exe",
    "windsurf.exe",
    "devenv.exe",
    "keepassxc.exe",
    "1password.exe",
];

impl Target {
    /// Whether corrections can be looked for there.
    pub fn is_readable(&self) -> bool {
        let program = self.program();
        kind(&self.class(), &program) == Kind::Normal && !UNREAD.contains(&program.as_str())
    }
}

/// How an app wants its text.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Normal,
    /// A new line here could run a command.
    Terminal,
    /// A terminal where Ctrl+V does not paste.
    OldTerminal,
}

fn kind(class: &str, program: &str) -> Kind {
    match (class, program) {
        ("mintty" | "PuTTY", _) | (_, "mintty.exe" | "putty.exe" | "kitty.exe") => Kind::OldTerminal,
        ("CASCADIA_HOSTING_WINDOW_CLASS" | "ConsoleWindowClass" | "VirtualConsoleClass", _)
        | (
            _,
            "windowsterminal.exe" | "alacritty.exe" | "wezterm-gui.exe" | "hyper.exe" | "tabby.exe" | "warp.exe"
            | "rio.exe",
        ) => Kind::Terminal,
        _ => Kind::Normal,
    }
}

/// The text as this kind of app should get it: never ending in a new line,
/// and in a terminal on one line.
fn fit(text: &str, kind: Kind) -> String {
    match kind {
        Kind::Normal => text.trim().to_string(),
        _ => text.split_whitespace().collect::<Vec<_>>().join(" "),
    }
}

/// Text the person wrote or saw: every space of it, with the new lines of
/// Windows. A terminal still gets one line.
fn exact(text: &str, kind: Kind) -> String {
    match kind {
        Kind::Normal => text.replace("\r\n", "\n").replace('\n', "\r\n"),
        _ => fit(text, kind),
    }
}

/// Keys can be sent to the window the person was in. Says what kind it is, or
/// why not.
fn reach(target: Target, combo: hold::Combo) -> Result<Kind, Kept> {
    if !target.is_front() {
        return Err(Kept::Moved);
    }
    // Windows does not say when it drops keys for such an app, so check.
    if target.is_above() {
        return Err(Kept::Admin);
    }
    // Ctrl+V with Shift still down is another shortcut.
    if !combo.wait_clear(KEYS_TIME) {
        return Err(Kept::Keys);
    }
    Ok(kind(&target.class(), &target.program()))
}

/// Paste what was dictated into the window the person was in, or say why not.
pub fn paste(text: &str, target: Target, combo: hold::Combo) -> Result<(), Kept> {
    let kind = reach(target, combo)?;
    put(&fit(text, kind), kind, target)
}

/// Paste a text exactly as it is written.
pub fn paste_exact(text: &str, target: Target, combo: hold::Combo) -> Result<(), Kept> {
    let kind = reach(target, combo)?;
    put(&exact(text, kind), kind, target)
}

/// The text selected in the window the person is in.
pub fn selection(target: Target, combo: hold::Combo) -> Result<String, Kept> {
    if reach(target, combo)? != Kind::Normal {
        return Err(Kept::Terminal);
    }
    let copy = || target.is_front() && !hold::modifiers_down() && hold::send(&[VK_CONTROL, VK_C]);
    match clipboard::selection(copy) {
        Ok(Some(text)) => Ok(text),
        Ok(None) => Err(if target.is_front() { Kept::Nothing } else { Kept::Moved }),
        Err(()) => Err(Kept::Clipboard),
    }
}

/// Put `new` in the place of `old`, if that is what is still selected.
pub fn replace(old: &str, new: &str, target: Target, combo: hold::Combo) -> Result<(), Kept> {
    match selection(target, combo) {
        Ok(now) if now == old => paste_exact(new, target, combo),
        Ok(_) | Err(Kept::Nothing) => Err(Kept::Changed),
        Err(why) => Err(why),
    }
}

fn put(text: &str, kind: Kind, target: Target) -> Result<(), Kept> {
    if !clipboard::lend(text) {
        return Err(Kept::Clipboard);
    }
    // Both can have changed in the meantime.
    let kept = if !target.is_front() {
        Some(Kept::Moved)
    } else if hold::modifiers_down() {
        Some(Kept::Keys)
    } else {
        let keys: [VIRTUAL_KEY; 2] = if kind == Kind::OldTerminal { [VK_SHIFT, VK_INSERT] } else { [VK_CONTROL, VK_V] };
        (!hold::send(&keys)).then_some(Kept::Admin)
    };
    clipboard::give_back(if kept.is_some() { Duration::ZERO } else { READ_TIME });
    kept.map_or(Ok(()), Err)
}

/// A process's integrity level (this one's for None): higher for apps that run
/// as administrator.
fn level(process: Option<u32>) -> Option<u32> {
    unsafe {
        let handle = match process {
            Some(id) => OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?,
            None => GetCurrentProcess(),
        };
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(handle, TOKEN_QUERY, &mut token);
        if process.is_some() {
            let _ = CloseHandle(handle);
        }
        opened.ok()?;
        // A label and the short SID behind it; aligned for the pointer in it.
        let mut buf = [0u64; 16];
        let mut size = 0;
        let read = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buf.as_mut_ptr().cast()),
            size_of_val(&buf) as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        read.ok()?;
        let sid = (*buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let last = (*GetSidSubAuthorityCount(sid)).checked_sub(1)?;
        Some(*GetSidSubAuthority(sid, last as u32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminals_get_one_line() {
        assert_eq!(kind("CASCADIA_HOSTING_WINDOW_CLASS", "windowsterminal.exe"), Kind::Terminal);
        assert_eq!(kind("mintty", "mintty.exe"), Kind::OldTerminal);
        assert_eq!(kind("Chrome_WidgetWin_1", "chrome.exe"), Kind::Normal);
        assert_eq!(fit("git status\nrm -rf x\n", Kind::Terminal), "git status rm -rf x");
        assert_eq!(fit("one\r\ntwo\r\n", Kind::OldTerminal), "one two");
    }

    #[test]
    fn nothing_ends_in_a_new_line() {
        assert_eq!(fit("Dear Mira,\n\nThanks.\n", Kind::Normal), "Dear Mira,\n\nThanks.");
    }

    #[test]
    fn a_snippet_stays_as_written() {
        assert_eq!(exact("  Best,\nMira\r\n", Kind::Normal), "  Best,\r\nMira\r\n");
        assert_eq!(exact("cd x\nls\n", Kind::Terminal), "cd x ls");
    }

    #[test]
    fn this_process_is_not_above_itself() {
        let me = Target { window: 1, process: std::process::id() };
        assert!(!me.is_above());
        // Not the window in front, so nothing would be pasted.
        assert!(!me.is_front());
        assert!(!Target { window: 0, process: 0 }.is_above());
        // Windows itself (process 4) is above everyone, or does not say.
        assert!(Target { window: 1, process: 4 }.is_above());
    }
}
