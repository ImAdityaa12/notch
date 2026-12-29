//! Who is in a call, from Windows' list of audio sessions: every app that has
//! the microphone open or plays sound has one, with its process. The registry
//! entries behind Windows' own "microphone in use" sign would be simpler, but
//! newer versions of Windows no longer keep them up to date (PLAN.md 16e).
//!
//! An app is often several processes, and the one that has the sound is seldom
//! the one with the window. So processes that belong together are one app here.

use std::{collections::HashMap, path::Path};

use serde::Serialize;
use windows::{
    core::Interface,
    Win32::{
        Foundation::{CloseHandle, S_OK},
        Media::Audio::{
            eCapture, eRender, AudioSessionStateActive, AudioSessionStateExpired, EDataFlow, IAudioSessionControl2,
            IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
        },
        System::{
            Com::{CoCreateInstance, CLSCTX_ALL},
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
            },
        },
    },
};

use crate::{dictation::mic, running::exe_path, sources};

/// Apps made for calls, by a part of the program's name, the likeliest first:
/// people stay in Slack or Discord all day, also while they are in a meeting.
const MEETINGS: [&str; 4] = ["zoom", "teams", "webex", "gotomeeting"];
/// A chat app whose calls are meetings. It records voice messages as well.
const HUDDLES: [&str; 1] = ["slack"];
/// Work or friends: only the person knows.
const CHATS: [&str; 5] = ["discord", "skype", "whatsapp", "telegram", "signal"];
const BROWSERS: [&str; 8] = ["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "zen"];
/// Draws web pages for other apps, which start it from its own folder.
const WEBVIEW: &str = "msedgewebview2.exe";

/// One app using one microphone or loudspeaker.
#[derive(Clone, Debug)]
pub struct Session {
    /// The process, its parent and so on, as far as they are the same app.
    chain: Vec<u32>,
    /// The microphone's Windows device id. None: it plays sound.
    mic: Option<String>,
    active: bool,
}

impl Session {
    fn app(&self) -> u32 {
        self.chain[self.chain.len() - 1]
    }

    /// Windows records a process together with the ones it started itself, but
    /// not with the ones those started.
    fn is_heard_from(&self, target: u32) -> bool {
        self.chain.iter().take(2).any(|&pid| pid == target)
    }
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct App {
    /// The process that started all its others.
    pub pid: u32,
    pub name: String,
    /// It has the microphone open: probably a call.
    pub call: bool,
    #[serde(skip)]
    exe: String,
    #[serde(skip)]
    sound: bool,
}

/// What an app is made for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Meeting,
    Huddle,
    Chat,
    Browser,
    Other,
}

impl App {
    pub fn kind(&self) -> Kind {
        [Kind::Meeting, Kind::Huddle, Kind::Chat, Kind::Browser, Kind::Other][rank(&self.exe)]
    }

    /// It plays sound now.
    pub fn has_sound(&self) -> bool {
        self.sound
    }
}

/// All of it, at one moment.
pub struct Audio {
    sessions: Vec<Session>,
    /// Program file names, in lower case.
    programs: HashMap<u32, String>,
    apps: Vec<App>,
}

/// Takes 10 to 30 ms. Call it where that does not matter.
pub fn read() -> Audio {
    let processes = processes();
    let me = std::process::id();
    let mut paths = HashMap::new();
    let mut path = |pid: u32| paths.entry(pid).or_insert_with(|| exe_path(pid)).clone();
    let mut sessions = Vec::new();
    for (pid, mic, active) in open_sessions(&[eCapture, eRender]).unwrap_or_default() {
        let chain = chain(pid, |pid| processes.get(&pid).map(|p| p.parent), &mut path);
        let session = Session { chain, mic, active };
        // Notch itself, and the page it draws the island with.
        if session.app() != me {
            sessions.push(session);
        }
    }
    let programs: HashMap<u32, String> = processes.into_iter().map(|(pid, p)| (pid, p.exe)).collect();
    let apps = apps(&sessions, &programs, |pid| path(pid));
    Audio { sessions, programs, apps }
}

impl Audio {
    /// The apps that use the microphone or make sound now, calls first.
    pub fn apps(&self) -> &[App] {
        &self.apps
    }

    /// The apps someone is in a call with, the likeliest first. An app that is
    /// not known for calls has to be heard too: dictation programs use the
    /// microphone as well.
    pub fn calls(&self) -> impl Iterator<Item = &App> {
        self.apps.iter().filter(|a| a.call && (rank(&a.exe) < UNKNOWN || a.sound))
    }

    pub fn app(&self, pid: u32) -> Option<&App> {
        self.apps.iter().find(|a| a.pid == pid)
    }

    pub fn is_running(&self, app: &App) -> bool {
        self.programs.get(&app.pid) == Some(&app.exe)
    }

    /// The microphone this app listens to. `now`: the one recorded so far, kept
    /// when it is still one of them.
    pub fn microphone(&self, app: u32, now: Option<&str>) -> Option<String> {
        let used = || self.sessions.iter().filter(|s| s.active && s.app() == app).filter_map(|s| s.mic.as_deref());
        used().find(|m| Some(*m) == now).or_else(|| used().next()).map(str::to_string)
    }

    /// The process to record, so that all of this app is heard, or as much of
    /// it as one recording can hold.
    pub fn target(&self, app: u32, now: Option<u32>) -> u32 {
        target(&self.sessions, app, now)
    }
}

fn target(sessions: &[Session], app: u32, now: Option<u32>) -> u32 {
    let ours: Vec<&Session> = sessions.iter().filter(|s| s.app() == app).collect();
    let score = |pid: u32| {
        let count = |which: fn(&Session) -> bool| ours.iter().filter(|s| which(s) && s.is_heard_from(pid)).count();
        // What plays now counts most. Before anyone has spoken, the voices are
        // most likely to come from the process that has the microphone.
        (count(|s| s.active && s.mic.is_none()), count(|s| s.active && s.mic.is_some()), now == Some(pid), count(|s| s.mic.is_none()))
    };
    let all = ours.iter().flat_map(|s| s.chain.iter().take(2).copied());
    // The first of the best, so that the same sessions give the same answer.
    all.fold(app, |best, pid| if score(pid) > score(best) { pid } else { best })
}

fn apps(sessions: &[Session], programs: &HashMap<u32, String>, mut path: impl FnMut(u32) -> Option<String>) -> Vec<App> {
    let mut all: Vec<App> = Vec::new();
    for s in sessions.iter().filter(|s| s.active) {
        let pid = s.app();
        let at = all.iter().position(|a| a.pid == pid).unwrap_or_else(|| {
            let exe = programs.get(&pid).cloned().unwrap_or_default();
            let name = called(&path(pid).unwrap_or_else(|| exe.clone()));
            all.push(App { pid, name, call: false, exe, sound: false });
            all.len() - 1
        });
        match s.mic {
            Some(_) => all[at].call = true,
            None => all[at].sound = true,
        }
    }
    all.sort_by_key(|a| (!a.call, rank(&a.exe), a.name.to_lowercase()));
    all
}

const UNKNOWN: usize = 4;

fn rank(exe: &str) -> usize {
    let groups: [&[&str]; UNKNOWN] = [&MEETINGS, &HUDDLES, &CHATS, &BROWSERS];
    groups.iter().position(|names| names.iter().any(|n| exe.contains(n))).unwrap_or(UNKNOWN)
}

/// "Zoom", from its path.
fn called(path: &str) -> String {
    let file = sources::media::app_name(path);
    // Not one of the names Notch knows: what the program calls itself.
    if path.ends_with(&format!("{file}.exe")) {
        return sources::stats::describe(path).unwrap_or(file);
    }
    file
}

/// From this process up to the one that started the app.
fn chain(pid: u32, parent: impl Fn(u32) -> Option<u32>, mut path: impl FnMut(u32) -> Option<String>) -> Vec<u32> {
    let mut chain = vec![pid];
    while let Some(up) = parent(chain[chain.len() - 1]).filter(|up| *up != 0 && !chain.contains(up)) {
        let (Some(child), Some(parent)) = (path(chain[chain.len() - 1]), path(up)) else { break };
        if !belongs(&child, &parent) {
            break;
        }
        chain.push(up);
    }
    chain
}

/// Whether a program is a part of the one that started it: they are in the same
/// folder, or in one inside the other's. Both paths in lower case.
fn belongs(child: &str, parent: &str) -> bool {
    // Explorer and Windows' services start everything.
    if parent.get(1..).is_some_and(|p| p.starts_with(":\\windows\\")) {
        return false;
    }
    let (child, parent) = (Path::new(child), Path::new(parent));
    if child.file_name().is_some_and(|f| f == WEBVIEW) {
        return true;
    }
    let (Some(a), Some(b)) = (child.parent(), parent.parent()) else { return false };
    // "c:\program files" holds half the PC. The drive counts for two.
    let own = |folder: &Path| folder.components().count() >= 4;
    (own(b) && a.starts_with(b)) || (own(a) && b.starts_with(a))
}

struct Process {
    parent: u32,
    exe: String,
}

fn processes() -> HashMap<u32, Process> {
    let mut all = HashMap::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut e).is_ok();
        while more {
            let end = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let exe = String::from_utf16_lossy(&e.szExeFile[..end]).to_lowercase();
            all.insert(e.th32ProcessID, Process { parent: e.th32ParentProcessID, exe });
            more = Process32NextW(snapshot, &mut e).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    all
}

/// Whether any app uses a microphone now. Much quicker than `read`.
pub fn is_listening() -> bool {
    let me = std::process::id();
    open_sessions(&[eCapture]).unwrap_or_default().iter().any(|(pid, _, active)| *active && *pid != me)
}

/// Every session: its process, the microphone if it is one, and whether it is
/// in use at the moment.
fn open_sessions(flows: &[EDataFlow]) -> windows::core::Result<Vec<(u32, Option<String>, bool)>> {
    let mut all = Vec::new();
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        for &flow in flows {
            let found = devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
            for i in 0..found.GetCount()? {
                // One broken device must not hide the others.
                let Ok(device) = found.Item(i) else { continue };
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
                let mic = if flow == eCapture { mic::id(&device) } else { None };
                for j in 0..sessions.GetCount().unwrap_or(0) {
                    let Ok(session) = sessions.GetSession(j).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                    let state = session.GetState().unwrap_or(AudioSessionStateExpired);
                    if state == AudioSessionStateExpired || session.IsSystemSoundsSession() == S_OK {
                        continue;
                    }
                    if let Some(pid) = session.GetProcessId().ok().filter(|p| *p != 0) {
                        all.push((pid, mic.clone(), state == AudioSessionStateActive));
                    }
                }
            }
        }
    }
    Ok(all)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn session(chain: &[u32], mic: Option<&str>, active: bool) -> Session {
        Session { chain: chain.to_vec(), mic: mic.map(str::to_string), active }
    }

    pub fn audio(sessions: Vec<Session>, programs: &[(u32, &str)]) -> Audio {
        let programs: HashMap<u32, String> = programs.iter().map(|(p, n)| (*p, n.to_string())).collect();
        let apps = apps(&sessions, &programs, |_| None);
        Audio { sessions, programs, apps }
    }

    #[test]
    fn processes_of_one_app_belong_together() {
        let chrome = r"c:\program files\google\chrome\application\chrome.exe";
        let explorer = r"c:\windows\explorer.exe";
        let teams = r"c:\program files\windowsapps\msteams_1_x64__8wekyb3d8bbwe\ms-teams.exe";
        let webview = r"c:\program files (x86)\microsoft\edgewebview\application\143.0\msedgewebview2.exe";
        assert!(belongs(chrome, chrome));
        assert!(belongs(webview, teams) && belongs(webview, webview));
        assert!(belongs(r"c:\users\me\appdata\roaming\zoom\bin\sub\aomhost64.exe", r"c:\users\me\appdata\roaming\zoom\bin\zoom.exe"));
        // Who only opened the other one.
        assert!(!belongs(chrome, explorer) && !belongs(webview, explorer));
        assert!(!belongs(chrome, r"c:\users\me\appdata\local\discord\app-1.0.9261\discord.exe"));
        assert!(!belongs(chrome, r"c:\program files\launcher.exe"));

        let paths = HashMap::from([(1, explorer), (2, teams), (3, webview), (4, webview)]);
        let parents = HashMap::from([(4, 3), (3, 2), (2, 1)]);
        let up = |pid| chain(pid, |p| parents.get(&p).copied(), |p| paths.get(&p).map(|s| s.to_string()));
        assert_eq!(up(4), [4, 3, 2]);
        assert_eq!(up(2), [2]);
        // Gone, or not Notch's to look at.
        assert_eq!(up(9), [9]);
    }

    #[test]
    fn a_process_number_used_again_makes_no_circle() {
        let path = r"c:\apps\some app\a.exe";
        assert_eq!(chain(1, |p| Some(3 - p), |_| Some(path.into())), [1, 2]);
    }

    #[test]
    fn the_recording_follows_the_process_with_the_sound() {
        // A browser: one process of its own for all sound.
        let browser = [session(&[20, 10], Some("mic"), true), session(&[20, 10], None, true)];
        assert!([10, 20].contains(&target(&browser, 10, None)));
        // Sound two steps below: from the top it would not be heard.
        let deep = [session(&[30, 20, 10], None, true)];
        assert_ne!(target(&deep, 10, None), 10);
        // Voices in one process, sound effects in the other: the parent has both.
        let two = [session(&[21, 10], None, true), session(&[22, 10], None, true)];
        assert_eq!(target(&two, 10, Some(21)), 10);
        // Both cannot be had: the one with the microphone is the call.
        let apart = [
            session(&[30, 20, 10], None, true),
            session(&[40, 10], None, true),
            session(&[40, 10], Some("mic"), true),
        ];
        assert!([40, 10].contains(&target(&apart, 10, None)));
        // Nobody has spoken yet.
        let quiet = [session(&[30, 20, 10], None, false), session(&[40, 10], Some("mic"), true)];
        assert!([40, 10].contains(&target(&quiet, 10, None)));
        assert_eq!(target(&[], 10, None), 10);
    }

    #[test]
    fn it_does_not_jump_between_equals() {
        let browser = [session(&[20, 10], None, true)];
        assert_eq!(target(&browser, 10, Some(20)), 20);
        assert_eq!(target(&browser, 10, Some(10)), 10);
        // Silence is no reason to go elsewhere.
        let quiet = [session(&[20, 10], None, false)];
        assert_eq!(target(&quiet, 10, Some(20)), 20);
    }

    #[test]
    fn calls_come_first() {
        let programs = [(1, "spotify.exe"), (2, "chrome.exe"), (3, "zoom.exe"), (4, "wispr flow.exe"), (5, "discord.exe")];
        let sessions = vec![
            session(&[1], None, true),
            session(&[4], Some("mic"), true),
            session(&[2], Some("mic"), true),
            session(&[2], None, true),
            session(&[5], Some("mic"), true),
            session(&[3], Some("mic"), true),
        ];
        let a = audio(sessions, &programs);
        assert_eq!(a.apps().iter().map(|a| a.pid).collect::<Vec<_>>(), [3, 5, 2, 4, 1]);
        assert_eq!(a.calls().next().unwrap().name, "Zoom");

        // Music is no call, and neither is a program that only listens.
        let a = audio(vec![session(&[1], None, true), session(&[4], Some("mic"), true)], &programs);
        assert_eq!(a.calls().next(), None);
        // One that is left open but not in use.
        let a = audio(vec![session(&[5], Some("mic"), false)], &programs);
        assert!(a.apps().is_empty());
        // Unknown, but it listens and talks.
        let a = audio(vec![session(&[4], Some("mic"), true), session(&[4], None, true)], &programs);
        assert_eq!(a.calls().next().unwrap().pid, 4);
    }

    #[test]
    fn the_microphone_of_the_call_is_used() {
        let a = audio(vec![session(&[2], Some("a"), true), session(&[2], Some("b"), true)], &[(2, "chrome.exe")]);
        assert_eq!(a.microphone(2, None).as_deref(), Some("a"));
        assert_eq!(a.microphone(2, Some("b")).as_deref(), Some("b"));
        assert_eq!(a.microphone(2, Some("gone")).as_deref(), Some("a"));
        assert_eq!(a.microphone(3, None), None);
    }

    /// By hand: what Notch sees on this PC now.
    /// `cargo test the_calls -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_calls() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let start = std::time::Instant::now();
        let audio = read();
        println!("took {:?}\n{:#?}\n{:#?}\ncall: {:?}", start.elapsed(), audio.sessions, audio.apps, audio.calls().next());
        for app in audio.apps() {
            println!("{}: record process {}, microphone {:?}", app.name, audio.target(app.pid, None), audio.microphone(app.pid, None));
            let titles = crate::running::titles(app.pid);
            println!("  {:?}, on {:?}, windows {titles:?}", app.kind(), crate::meeting::sites::find(&titles));
        }
    }
}
