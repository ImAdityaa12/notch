//! Meeting notes (PLAN.md section 16). So far the recording: a call becomes
//! two WAV files, "You" from the microphone and "Others" from the call app's
//! own sound, in a folder on this PC.
//!
//! It starts only with a click, and the island shows it until it is over, also
//! above a fullscreen app. What is said is never logged.

mod calls;
mod loopback;
mod track;

use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::System::{
    Com::{CoInitializeEx, COINIT_MULTITHREADED},
    SystemInformation::GetLocalTime,
};

use self::track::{Side, Source, Timeline, Wav};
use crate::{bus::publish, dictation::mic, island, settings, sources::clipboard};

const TICK: Duration = Duration::from_millis(50);
/// Levels go to the island at every third tick, about 7 times a second: it
/// draws a frame for each, all through the call.
const LEVELS: u32 = 3;
/// How often to look who is in a call, and with which microphone.
const LOOK: Duration = Duration::from_secs(2);
/// A tick that comes this late, in 100 ns units: the PC was asleep.
const ASLEEP: u64 = 5 * SECOND;
const SECOND: u64 = 10_000_000;
/// A recording ends by itself here: it was forgotten.
const LONGEST: u64 = 4 * 60 * 60 * SECOND;
/// Closing the files takes a few milliseconds, unless a driver hangs. They are
/// complete up to the last second in any case.
const CLOSING: Duration = Duration::from_secs(3);

const YOU: &str = "you.wav";
const OTHERS: &str = "others.wav";
const ABOUT: &str = "meeting.json";

/* ---------- What the island shows ---------- */

#[derive(Serialize, Clone, PartialEq, Default, Debug)]
#[serde(rename_all = "camelCase")]
struct View {
    /// "off", "recording" or "paused".
    phase: &'static str,
    /// While recording: when it would have begun without the pauses, in ms
    /// since the epoch. So the island can count by itself.
    since_ms: u64,
    /// While paused: how long it is.
    length_ms: u64,
    you: SideView,
    others: SideView,
    /// The app picked for "Others": its process, 0 for all PC sound, or null
    /// for the call Notch finds.
    pick: Option<u32>,
    /// The app being recorded.
    app: Option<u32>,
}

#[derive(Serialize, Clone, PartialEq, Default, Debug)]
struct SideView {
    /// The microphone, or the app. None: all PC sound.
    name: Option<String>,
    /// Why there is no sound from it now.
    trouble: Option<&'static str>,
    heard: bool,
}

/// One recording on the disk.
#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
struct Saved {
    /// The name of its folder.
    id: String,
    path: PathBuf,
    app: Option<String>,
    at_ms: u64,
    length_ms: u64,
    bytes: u64,
}

/// Kept next to the sound.
#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct About {
    app: Option<String>,
    at_ms: u64,
}

/// How it ended, told once.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Done {
    /// "stopped", "limit", "disk", or "folder" when it could not begin.
    end: &'static str,
    path: Option<PathBuf>,
    length_ms: u64,
    /// A side that was silent all the time is worth a word.
    you: bool,
    others: bool,
    app: Option<String>,
}

/* ---------- A recording ---------- */

struct Meeting {
    folder: PathBuf,
    at_ms: u64,
    line: Mutex<Timeline>,
    you: Side,
    others: Side,
    pick: Mutex<Option<u32>>,
    /// Look who is in a call now, not only at the next turn.
    look: AtomicBool,
    /// Why it should end.
    end: Mutex<Option<&'static str>>,
    /// The threads of the two sides should close their files.
    over: AtomicBool,
    /// All is written.
    closed: AtomicBool,
}

static NOW: Mutex<Option<Arc<Meeting>>> = Mutex::new(None);

fn get<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn current() -> Option<Arc<Meeting>> {
    get(&NOW).clone()
}

impl Meeting {
    fn pause(&self, on: bool) {
        let now = track::now();
        if on {
            get(&self.line).pause(now);
        } else {
            get(&self.line).resume(now);
            // Calls change during a pause.
            self.look.store(true, Ordering::Relaxed);
        }
    }

    /// The first reason counts. Nothing more is recorded from here on.
    fn stop(&self, why: &'static str) {
        self.pause(true);
        get(&self.end).get_or_insert(why);
    }
}

pub fn setup(app: &AppHandle) {
    show(app, &View { phase: "off", ..View::default() });
    tell_saved(app);
}

/// A recording is going on, or paused. The island stays in view then.
pub fn is_on() -> bool {
    get(&NOW).is_some()
}

/// The island is being hidden from the tray: nothing is recorded unseen.
pub fn hide() {
    if let Some(m) = current() {
        m.pause(true);
    }
}

/// Notch is closing: end the recording and wait for its files.
pub fn close() {
    let Some(m) = current() else { return };
    m.stop("stopped");
    let start = Instant::now();
    while !m.closed.load(Ordering::Acquire) && start.elapsed() < CLOSING {
        thread::sleep(TICK);
    }
}

fn show(app: &AppHandle, view: &View) {
    publish(app, "meeting://state", view);
}

/// The apps "Others" can be, calls first.
#[tauri::command(async)]
pub fn meeting_apps() -> Vec<calls::App> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    calls::read().apps().to_vec()
}

/// Start recording. `pick`: a process from `meeting_apps`, 0 for all PC sound,
/// or none for the call Notch finds. `told`: the person has just read that
/// the others have to agree. Without that, now or before, nothing starts.
#[tauri::command]
pub fn meeting_start(app: AppHandle, pick: Option<u32>, told: bool) {
    if told {
        settings::update(&app, |s| s.meeting.told = true);
    }
    if !settings::get(&app).meeting.told {
        return;
    }
    let mut now = get(&NOW);
    if now.is_some() || island::is_hidden(&app) {
        return;
    }
    let at_ms = epoch_ms();
    let made = folder(&app).and_then(|folder| {
        fs::create_dir_all(&folder).ok()?;
        let files = (Wav::create(&folder.join(YOU)).ok()?, Wav::create(&folder.join(OTHERS)).ok()?);
        Some((folder, files))
    });
    let Some((folder, files)) = made else {
        let _ = app.emit("meeting://done", Done { end: "folder", path: None, length_ms: 0, you: true, others: true, app: None });
        return;
    };
    let meeting = Arc::new(Meeting {
        folder,
        at_ms,
        line: Mutex::default(),
        you: Side::default(),
        others: Side::default(),
        pick: Mutex::new(pick),
        look: AtomicBool::new(false),
        end: Mutex::default(),
        over: AtomicBool::new(false),
        closed: AtomicBool::new(false),
    });
    meeting.pause(false);
    *now = Some(meeting.clone());
    drop(now);
    crate::spawn("meeting", move || run(&app, &meeting, files));
}

#[tauri::command]
pub fn meeting_pause(on: bool) {
    // Once it is ending there is nothing to go on with.
    if let Some(m) = current().filter(|m| get(&m.end).is_none()) {
        m.pause(on);
    }
}

#[tauri::command]
pub fn meeting_stop() {
    if let Some(m) = current() {
        m.stop("stopped");
    }
}

/// Record another app as "Others", from now on. As in `meeting_start`.
#[tauri::command]
pub fn meeting_pick(pick: Option<u32>) {
    if let Some(m) = current() {
        *get(&m.pick) = pick;
        m.look.store(true, Ordering::Relaxed);
    }
}

/// Copy the words that ask the others in the call.
#[tauri::command]
pub fn meeting_copy(text: String) {
    clipboard::copy_text(text);
}

fn run(app: &AppHandle, m: &Arc<Meeting>, files: (Wav, Wav)) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let side = |name: &'static str, side: fn(&Meeting) -> &Side, file: Wav| {
        let m = m.clone();
        thread::Builder::new().name(format!("notch-{name}")).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            if track::record(side(&m), &m.line, &m.over, file).is_err() {
                side(&m).broken.store(true, Ordering::Release);
            }
        })
    };
    write_about(m, None);
    let threads = [side("meeting-you", |m| &m.you, files.0), side("meeting-others", |m| &m.others, files.1)];

    let mut follower = Follower::default();
    let mut shown = View::default();
    let mut looked: Option<Instant> = None;
    let mut last = track::now();
    let mut levels = [u8::MAX; 2];
    let mut tick = 0u32;
    let end = loop {
        let now = track::now();
        if now - last > ASLEEP {
            // It may be hours later, and somewhere else. The person says when
            // to go on.
            get(&m.line).pause(last);
        }
        last = now;
        if [&m.you, &m.others].iter().any(|s| s.broken.load(Ordering::Acquire)) {
            m.stop("disk");
        }
        let (runs, length) = {
            let line = get(&m.line);
            (line.runs(), line.length(now))
        };
        if length >= LONGEST {
            m.stop("limit");
        }
        if let Some(end) = *get(&m.end) {
            break end;
        }

        if runs && (m.look.swap(false, Ordering::Relaxed) || looked.is_none_or(|l| l.elapsed() >= LOOK)) {
            let before = follower.name.clone();
            follower.look(app, m);
            looked = Some(Instant::now());
            if before != follower.name {
                write_about(m, follower.name.clone());
            }
        }

        let view = view(m, &follower, runs, length / (SECOND / 1000), &shown);
        if view != shown {
            #[cfg(debug_assertions)]
            eprintln!("[meeting] {} you {:?} others {:?}", view.phase, view.you, view.others);
            let new = shown.phase != view.phase;
            show(app, &view);
            shown = view;
            if new {
                // A fullscreen app may have hidden the island a moment ago.
                island::refresh_hidden(app);
            }
        }
        if runs && tick % LEVELS == 0 {
            // In the steps the island can show. No news, no new frame.
            let next = [&m.you, &m.others].map(|s| (s.level().sqrt() * 2.2 * 24.0).min(24.0) as u8);
            if next != levels {
                levels = next;
                let _ = app.emit("meeting://levels", levels.map(|l| l as f32 / 24.0));
            }
        }
        tick = tick.wrapping_add(1);
        thread::sleep(TICK);
    };

    m.over.store(true, Ordering::Release);
    let start = Instant::now();
    while threads.iter().flatten().any(|t| !t.is_finished()) && start.elapsed() < CLOSING {
        thread::sleep(Duration::from_millis(10));
    }
    let length_ms = get(&m.line).length(track::now()) / (SECOND / 1000);
    #[cfg(debug_assertions)]
    eprintln!("[meeting] {end} after {length_ms} ms, files closed in {:?}", start.elapsed());
    get(&NOW).take();
    m.closed.store(true, Ordering::Release);
    show(app, &View { phase: "off", ..View::default() });
    island::refresh_hidden(app);
    tell_saved(app);
    let _ = app.emit(
        "meeting://done",
        Done {
            end,
            path: Some(m.folder.clone()),
            length_ms,
            you: m.you.was_heard(),
            others: m.others.was_heard(),
            app: follower.name,
        },
    );
}

fn view(m: &Meeting, follower: &Follower, runs: bool, length_ms: u64, shown: &View) -> View {
    let phase = if runs { "recording" } else { "paused" };
    // The two clocks differ by a millisecond now and then: only a new stretch
    // gets a new start.
    let (since_ms, length_ms) = match phase {
        _ if shown.phase == phase => (shown.since_ms, shown.length_ms),
        "recording" => (epoch_ms().saturating_sub(length_ms), 0),
        _ => (0, length_ms),
    };
    let side = |s: &Side, name: Option<String>| SideView { name, trouble: s.trouble(), heard: s.was_heard() };
    View {
        phase,
        since_ms,
        length_ms,
        you: side(&m.you, follower.microphone.clone()),
        others: side(&m.others, follower.name.clone()),
        pick: *get(&m.pick),
        app: follower.app.as_ref().map(|a| a.pid),
    }
}

/* ---------- Who to record ---------- */

/// Finds the call and stays with it.
#[derive(Default)]
struct Follower {
    /// None: all PC sound.
    app: Option<calls::App>,
    /// Its name, also after it is gone.
    name: Option<String>,
    microphone: Option<String>,
    /// The microphone's id, as long as it is the one of the call.
    from_call: Option<String>,
    /// This Windows cannot record one app by itself.
    old: bool,
}

impl Follower {
    fn look(&mut self, app: &AppHandle, m: &Meeting) {
        let audio = calls::read();
        let pick = *get(&m.pick);
        let trouble = self.choose(&audio, pick);

        let others = m.others.wanted();
        if m.others.trouble() == Some("sound") && matches!(others, Some(Source::App(_) | Source::Everything)) {
            self.old = true;
        }
        if trouble.is_some() {
            m.others.want(None);
            m.others.say(trouble);
        } else {
            if others.is_none() {
                m.others.say(None);
            }
            if self.old {
                (self.app, self.name) = (None, None);
            }
            m.others.want(Some(match &self.app {
                _ if self.old => Source::Speakers(loopback::speaker(None).ok().and_then(|d| mic::id(&d))),
                Some(app) => {
                    let now = match others {
                        Some(Source::App(pid)) => Some(pid),
                        _ => None,
                    };
                    Source::App(audio.target(app.pid, now))
                }
                None => Source::Everything,
            }));
        }

        // The microphone the others hear. One that Notch or Windows uses for
        // everything else is only the second best.
        if let Some(used) = self.app.as_ref().and_then(|a| audio.microphone(a.pid, self.from_call.as_deref())) {
            self.from_call = Some(used);
        }
        let wish = self.from_call.clone().or_else(|| settings::get(app).dictation.microphone);
        // Looked up here, so that a new default microphone is noticed.
        let device = mic::pick(wish.as_deref()).ok();
        let id = device.as_ref().and_then(mic::id);
        if self.from_call.is_some() && id != self.from_call {
            self.from_call = None;
        }
        self.microphone = device.as_ref().and_then(mic::name);
        m.you.want(Some(Source::Mic(id)));
    }

    /// Which app "Others" is now. Gives back why it is none at all.
    fn choose(&mut self, audio: &calls::Audio, pick: Option<u32>) -> Option<&'static str> {
        if pick == Some(0) {
            (self.app, self.name) = (None, None);
            return None;
        }
        // A silent app is not in the list, but it is still running.
        let picked = pick.and_then(|pid| match &self.app {
            Some(app) if app.pid == pid => Some(app.clone()),
            _ => audio.app(pid).cloned(),
        });
        let stay = picked.or_else(|| self.app.clone()).filter(|app| audio.is_running(app));
        // Once an app is recorded or picked, only that one is, also after it
        // was closed and started again. A recording someone forgot must not go
        // on with the next call: other people are in that one.
        let found = || match &self.name {
            Some(name) => audio.calls().find(|a| a.name == *name),
            None if pick.is_some() => None,
            None => audio.calls().next(),
        };
        match stay.or_else(|| found().cloned()) {
            Some(app) => {
                self.name = Some(app.name.clone());
                self.app = Some(app);
                None
            }
            // The call has closed. All PC sound would be something else than
            // what was asked for, so the track stays silent.
            None if self.name.is_some() || pick.is_some() => {
                self.app = None;
                Some("gone")
            }
            None => None,
        }
    }
}

/* ---------- On the disk ---------- */

fn epoch_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn home(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok().map(|d| d.join("meetings"))
}

/// A new folder for a recording that starts now, "2026-12-25 14-30-05".
fn folder(app: &AppHandle) -> Option<PathBuf> {
    let t = unsafe { GetLocalTime() };
    let name = format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    home(app).map(|h| h.join(name))
}

fn write_about(m: &Meeting, app: Option<String>) {
    let about = About { app, at_ms: m.at_ms };
    let _ = fs::write(m.folder.join(ABOUT), serde_json::to_string_pretty(&about).unwrap_or_default());
}

/// The recordings in this folder, newest first. Folders without sound are not
/// Notch's.
fn saved(home: &std::path::Path) -> Vec<Saved> {
    let mut all: Vec<Saved> = fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let size = |name| fs::metadata(path.join(name)).map(|m| m.len()).ok();
            let (you, others) = (size(YOU), size(OTHERS));
            let longest = you.max(others)?;
            let about: About = fs::read_to_string(path.join(ABOUT))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
            Some(Saved {
                id: entry.file_name().into_string().ok()?,
                app: about.app,
                at_ms: about.at_ms,
                length_ms: track::length(longest).as_millis() as u64,
                bytes: you.unwrap_or(0) + others.unwrap_or(0),
                path,
            })
        })
        .collect();
    all.sort_by(|a, b| b.id.cmp(&a.id));
    all
}

fn tell_saved(app: &AppHandle) {
    let mut all = home(app).map(|h| saved(&h)).unwrap_or_default();
    if let Some(m) = current() {
        all.retain(|s| s.path != m.folder);
    }
    publish(app, "meeting://saved", &all);
}

/// Delete one recording: the files Notch wrote, and the folder if nothing else
/// is in it.
#[tauri::command(async)]
pub fn meeting_delete(app: AppHandle, id: String) {
    let recording = current().map(|m| m.folder.clone());
    // Only one that is really there, never a path from the page.
    if let Some(s) = home(&app).and_then(|h| saved(&h).into_iter().find(|s| s.id == id && Some(&s.path) != recording.as_ref())) {
        for name in [YOU, OTHERS, ABOUT] {
            let _ = fs::remove_file(s.path.join(name));
        }
        let _ = fs::remove_dir(&s.path);
    }
    tell_saved(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_recordings_are_listed() {
        let home = std::env::temp_dir().join(format!("notch-test-{}-meetings", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert!(saved(&home).is_empty());
        for (name, you, others) in [("2026-12-24 09-00-00", 0, 32_000), ("2026-12-25 14-30-05", 64_000, 64_000)] {
            fs::create_dir_all(home.join(name)).unwrap();
            fs::write(home.join(name).join(YOU), vec![0; 44 + you]).unwrap();
            fs::write(home.join(name).join(OTHERS), vec![0; 44 + others]).unwrap();
        }
        fs::write(home.join("2026-12-25 14-30-05").join(ABOUT), r#"{ "app": "Zoom", "atMs": 5 }"#).unwrap();
        fs::create_dir_all(home.join("something else")).unwrap();
        fs::write(home.join("a file"), "x").unwrap();

        let all = saved(&home);
        assert_eq!(all.iter().map(|s| (s.id.as_str(), s.length_ms)).collect::<Vec<_>>(), [
            ("2026-12-25 14-30-05", 2000),
            ("2026-12-24 09-00-00", 1000),
        ]);
        assert_eq!((all[0].app.as_deref(), all[0].at_ms, all[1].app.as_deref()), (Some("Zoom"), 5, None));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_recording_stays_with_its_call() {
        use calls::tests::{audio, session};
        let programs = [(1, "spotify.exe"), (2, "chrome.exe"), (3, "zoom.exe")];
        let music = || session(&[1], None, true);
        let call = |pid| session(&[pid], Some("mic"), true);
        let pid = |f: &Follower| f.app.as_ref().map(|a| a.pid);

        // Begun before the call: all PC sound, until there is one.
        let mut f = Follower::default();
        assert_eq!((f.choose(&audio(vec![music()], &programs), None), pid(&f)), (None, None));
        assert_eq!((f.choose(&audio(vec![music(), call(3)], &programs), None), pid(&f)), (None, Some(3)));
        // Muted, and nobody speaks.
        assert_eq!((f.choose(&audio(vec![call(2)], &programs), None), pid(&f)), (None, Some(3)));
        // Closed: another call is other people.
        assert_eq!((f.choose(&audio(vec![music(), call(2)], &programs[..2]), None), pid(&f)), (Some("gone"), None));
        assert_eq!(f.choose(&audio(vec![music()], &programs[..2]), None), Some("gone"));
        // The same app again.
        let again = [(2, "chrome.exe"), (9, "zoom.exe")];
        assert_eq!((f.choose(&audio(vec![call(2), call(9)], &again), None), pid(&f)), (None, Some(9)));
        // Asked for.
        assert_eq!((f.choose(&audio(vec![call(2)], &again), Some(2)), pid(&f)), (None, Some(2)));
        assert_eq!((f.choose(&audio(vec![call(2)], &again), Some(0)), pid(&f)), (None, None));
        assert_eq!(f.name, None);

        // Picked, but closed before it began.
        let mut f = Follower::default();
        assert_eq!((f.choose(&audio(vec![call(2)], &programs[..2]), Some(3)), pid(&f)), (Some("gone"), None));
    }

    #[test]
    fn the_first_reason_to_stop_counts() {
        let m = Meeting {
            folder: PathBuf::new(),
            at_ms: 0,
            line: Mutex::default(),
            you: Side::default(),
            others: Side::default(),
            pick: Mutex::default(),
            look: AtomicBool::new(false),
            end: Mutex::default(),
            over: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        };
        m.pause(false);
        assert!(get(&m.line).runs() && m.look.load(Ordering::Relaxed));
        m.stop("disk");
        m.stop("stopped");
        assert_eq!(*get(&m.end), Some("disk"));
        assert!(!get(&m.line).runs());
    }
}
