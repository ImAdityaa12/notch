//! Notices a call by itself: starts to record when one begins and stops when it
//! is over, or asks first. Which of the two is the person's choice, made once.
//!
//! Only apps that are known for calls count, and only when they really are in
//! one. What is surely a meeting (Zoom, Teams, a Slack huddle, Google Meet) can
//! begin by itself. Any other call may be friends, as in Discord, so that is
//! always a question. A call the person stopped or did not want is left alone
//! until it is over, and an app can be left out for good.

use std::{
    collections::HashMap,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use super::{
    begin,
    calls::{self, App, Audio, Kind},
    current, get,
    sites::{self, Site},
};
use crate::{bus::publish, dictation, island, running, settings};

const LOOK: Duration = Duration::from_secs(4);
/// More often while one is recorded, so that it ends soon after the call.
const LOOK_CLOSELY: Duration = Duration::from_secs(2);
/// All in ms. An app for calls opens the microphone for its settings too.
const SURE: u64 = 4_000;
/// A browser or a chat app records voice messages and plays videos as well.
const SURE_ELSEWHERE: u64 = 10_000;
/// Nothing from the app any more: neither the microphone nor sound. Changing a
/// headset takes a few seconds, and if it was not the end after all, the call
/// is recorded again.
const GONE: u64 = 8_000;
/// A browser that goes on playing something else after the call.
const ALONE: u64 = 30_000;
/// So long after a call that was left alone, the next one is another.
const QUIET: u64 = 20_000;
/// Nobody has spoken for so long: ask, and stop when there is no answer. For
/// calls that were left open.
const HUSH: u64 = 120_000;
const HUSH_END: u64 = 150_000;

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Call {
    pub pid: u32,
    pub name: String,
    /// What the call is on, when the app is a browser: "Google Meet".
    pub site: Option<&'static str>,
}

#[derive(Default)]
struct Watch {
    /// The call there is, and since when.
    seen: Option<(Call, u64)>,
    /// Calls that are not to be recorded, by app, and since when the app is
    /// not in one any more.
    left: HashMap<String, Option<u64>>,
    /// Calls the person was asked about, kept in the same way: once is enough.
    asked: HashMap<String, Option<u64>>,
    /// What the calls in browsers are on, by process. Kept for the whole call:
    /// the person goes to other pages during it.
    sites: HashMap<u32, Site>,
    /// Since when the recorded app gives nothing, and has no microphone.
    quiet: Option<u64>,
    alone: Option<u64>,
}

/// Drop the apps that are not in their call any more.
fn while_in_call(apps: &mut HashMap<String, Option<u64>>, now: u64, audio: &Audio) {
    apps.retain(|name, over| {
        if audio.apps().iter().any(|a| a.call && a.name == *name) {
            *over = None;
            return true;
        }
        now - *over.get_or_insert(now) < QUIET
    });
}

impl Watch {
    /// The call the person is in, once it surely is one, and whether it is a
    /// meeting. `titles`: of the windows of a process.
    fn look(&mut self, now: u64, audio: &Audio, never: &[String], titles: impl Fn(u32) -> Vec<String>) -> Option<(Call, bool)> {
        while_in_call(&mut self.left, now, audio);
        while_in_call(&mut self.asked, now, audio);
        self.sites.retain(|&pid, _| audio.calls().any(|a| a.pid == pid));
        for a in audio.calls().filter(|a| a.kind() == Kind::Browser) {
            if let Some(site) = sites::find(&titles(a.pid)) {
                // A chat that is looked at does not make a meeting one.
                if site.meeting || !self.sites.contains_key(&a.pid) {
                    self.sites.insert(a.pid, site);
                }
            }
        }
        let is_meeting = |a: &App| match a.kind() {
            Kind::Meeting | Kind::Huddle => true,
            Kind::Browser => self.sites.get(&a.pid).is_some_and(|s| s.meeting),
            Kind::Chat | Kind::Other => false,
        };
        let there = audio.calls().filter(|a| {
            let is_call = match a.kind() {
                Kind::Meeting => true,
                Kind::Huddle | Kind::Chat | Kind::Browser => a.has_sound(),
                Kind::Other => false,
            };
            is_call && !never.contains(&a.name) && !self.left.contains_key(&a.name)
        });
        // Friends may be in Discord all the while: a meeting counts first, then a
        // call nobody was asked about, then the one from before.
        let before = self.seen.as_ref().map(|(c, _)| c.pid);
        let found = there.min_by_key(|a| (!is_meeting(a), self.asked.contains_key(&a.name), before != Some(a.pid)));
        let Some(app) = found else {
            self.seen = None;
            return None;
        };
        let meeting = is_meeting(app);
        if before != Some(app.pid) {
            self.seen = Some((Call { pid: app.pid, name: app.name.clone(), site: None }, now));
        }
        let site = self.sites.get(&app.pid);
        let (call, since) = self.seen.as_mut()?;
        call.site = site.map(|s| s.name);
        let wait = if app.kind() == Kind::Meeting { SURE } else { SURE_ELSEWHERE };
        (now - *since >= wait).then(|| (call.clone(), meeting))
    }

    /// Whether the recorded call is over.
    fn is_over(&mut self, now: u64, audio: &Audio, name: &str) -> bool {
        let app = audio.apps().iter().find(|a| a.name == name);
        let (mic, sound) = app.map_or((false, false), |a| (a.call, a.has_sound()));
        if mic {
            (self.quiet, self.alone) = (None, None);
            return false;
        }
        // Counted through short silences: a video has them too.
        let alone = now - *self.alone.get_or_insert(now);
        if sound {
            self.quiet = None;
            // Listening without a microphone is still a call, in an app for
            // calls.
            return alone >= ALONE && app.is_some_and(|a| a.kind() == Kind::Browser);
        }
        now - *self.quiet.get_or_insert(now) >= GONE
    }

    fn leave(&mut self, name: String) {
        self.left.insert(name, None);
        self.seen = None;
    }
}

/// Notices that nobody speaks any more, on either side.
#[derive(Default)]
pub struct Hush {
    /// When somebody last did, in ms. None: the others were never heard, so
    /// the person is still waiting for them.
    spoke: Option<u64>,
    /// How much sound the microphone had lately. A key or a door is short.
    loud: u32,
    asked: bool,
}

#[derive(PartialEq, Debug)]
pub enum Heard {
    Nobody,
    Again,
    End,
}

impl Hush {
    /// How loud "You" and "Others" are, several times a second.
    pub fn hear(&mut self, now: u64, [you, others]: [f32; 2]) -> Option<Heard> {
        self.loud = if you > 0.012 { (self.loud + 1).min(12) } else { self.loud.saturating_sub(1) };
        if others > 0.002 || (self.loud >= 8 && self.spoke.is_some()) {
            self.spoke = Some(now);
            return std::mem::take(&mut self.asked).then_some(Heard::Again);
        }
        let silent = now.saturating_sub(self.spoke?);
        if silent >= HUSH_END {
            return Some(Heard::End);
        }
        (silent >= HUSH && !std::mem::replace(&mut self.asked, true)).then_some(Heard::Nobody)
    }
}

/// The call that could be recorded, as the island shows it.
static OFFERED: Mutex<Option<Call>> = Mutex::new(None);
/// Calls the person does not want, on their way to the watch.
static IGNORED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The app of the call that Notch noticed, if it is this process or any.
pub fn noticed(pick: Option<u32>) -> Option<Call> {
    get(&OFFERED).clone().filter(|c| pick.is_none_or(|p| p == c.pid))
}

fn offer(app: &AppHandle, call: Option<Call>) {
    let mut now = get(&OFFERED);
    if *now != call {
        publish(app, "meeting://call", &call);
        *now = call;
    }
}

pub fn start(app: &AppHandle) {
    publish(app, "meeting://call", &None::<Call>);
    let app = app.clone();
    crate::spawn("meeting-watch", move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        run(&app);
    });
}

fn run(app: &AppHandle) {
    let clock = Instant::now();
    let mut watch = Watch::default();
    // The app being recorded, unless its call is over.
    let mut recorded: Option<String> = None;
    loop {
        thread::sleep(if current().is_some() { LOOK_CLOSELY } else { LOOK });
        let now = clock.elapsed().as_millis() as u64;
        let ignored: Vec<String> = std::mem::take(&mut *get(&IGNORED));
        ignored.into_iter().for_each(|name| watch.leave(name));

        if let Some(m) = current() {
            offer(app, None);
            // The next call may be on another one.
            watch.sites.clear();
            recorded = get(&m.following).clone();
            if let Some(name) = &recorded {
                watch.asked.remove(name);
            }
            let audio = calls::read();
            // Begun by hand, it ends with its call all the same.
            let call = {
                let mut call = get(&m.call);
                if call.is_none() {
                    *call = recorded.clone().filter(|name| audio.apps().iter().any(|a| a.call && a.name == *name));
                }
                call.clone()
            };
            if call.is_some_and(|name| watch.is_over(now, &audio, &name)) {
                m.stop("over");
                recorded = None;
                // Until it has ended, which takes a moment.
                while current().is_some_and(|c| std::sync::Arc::ptr_eq(&c, &m)) {
                    thread::sleep(Duration::from_millis(200));
                }
            }
            continue;
        }
        (watch.quiet, watch.alone) = (None, None);
        // Stopped by the person, or left open: this one is not begun again. One
        // that seemed to be over is, should it go on.
        if let Some(name) = recorded.take() {
            watch.leave(name);
        }

        let s = settings::get(app);
        let wanted = s.modules.dictation && s.meeting.auto != "off" && !island::is_paused(app);
        // Most of the time nobody uses the microphone, and that is quick to see.
        if !wanted || (watch.left.is_empty() && watch.asked.is_empty() && !calls::is_listening()) {
            watch.seen = None;
            watch.sites.clear();
            watch.asked.clear();
            offer(app, None);
            continue;
        }
        let Some((call, meeting)) = watch.look(now, &calls::read(), &s.meeting.never, running::titles) else {
            offer(app, None);
            continue;
        };
        // Without the engine there is no transcript, only large files.
        if dictation::Speech::new(app).lacks().is_some() {
            continue;
        }
        if meeting && s.meeting.auto == "on" && s.meeting.told {
            if begin(app, Some(call.pid), Some(call.name.clone())) {
                let _ = app.emit("meeting://begun", call);
            }
            continue;
        }
        offer(app, Some(call.clone()));
        // Not above a game, where friends talk.
        if !island::is_hidden(app) && watch.asked.insert(call.name.clone(), None).is_none() {
            let _ = app.emit("meeting://ask", call);
        }
    }
}

/// Not this call, or (`never`) no call in this app.
#[tauri::command]
pub fn meeting_ignore(app: AppHandle, name: String, never: bool) {
    if never {
        settings::update(&app, |s| {
            if !s.meeting.never.contains(&name) {
                s.meeting.never.push(name.clone());
            }
        });
    }
    get(&IGNORED).push(name.clone());
    // It may be the one that is being recorded.
    if let Some(m) = current().filter(|m| never && get(&m.following).as_ref() == Some(&name)) {
        m.stop("stopped");
    }
    offer(&app, None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meeting::calls::tests::{audio, session};

    const PROGRAMS: [(u32, &str); 6] =
        [(1, "spotify.exe"), (2, "chrome.exe"), (3, "zoom.exe"), (4, "discord.exe"), (5, "slack.exe"), (6, "whatsapp.exe")];

    fn untitled(_: u32) -> Vec<String> {
        Vec::new()
    }

    /// These apps: process, microphone, sound.
    fn with(apps: &[(u32, bool, bool)]) -> Audio {
        let sessions = apps.iter().flat_map(|&(pid, mic, sound)| {
            [mic.then(|| session(&[pid], Some("mic"), true)), sound.then(|| session(&[pid], None, true))].into_iter().flatten()
        });
        audio(sessions.collect(), &PROGRAMS)
    }

    fn name(audio: &Audio, pid: u32) -> String {
        audio.app(pid).unwrap().name.clone()
    }

    #[test]
    fn a_call_is_noticed_once_it_is_sure() {
        let mut w = Watch::default();
        let pid = |found: Option<(Call, bool)>| found.map(|(c, _)| c.pid);
        let zoom = with(&[(1, false, true), (3, true, false)]);
        assert_eq!(pid(w.look(0, &zoom, &[], untitled)), None);
        assert_eq!(pid(w.look(SURE, &zoom, &[], untitled)), Some(3));
        // Music, or a voice message in a browser.
        for other in [with(&[(1, false, true)]), with(&[(2, true, false)])] {
            assert_eq!(pid(w.look(50_000, &other, &[], untitled)), None);
            assert_eq!(pid(w.look(90_000, &other, &[], untitled)), None);
        }
        // A meeting in the browser takes a little longer.
        let meet = with(&[(2, true, true)]);
        assert_eq!(pid(w.look(100_000, &meet, &[], untitled)), None);
        assert_eq!(pid(w.look(100_000 + SURE, &meet, &[], untitled)), None);
        assert_eq!(pid(w.look(100_000 + SURE_ELSEWHERE, &meet, &[], untitled)), Some(2));
        // An app that is left out.
        assert_eq!(pid(w.look(200_000, &meet, &[name(&meet, 2)], untitled)), None);
    }

    #[test]
    fn only_a_sure_meeting_begins_by_itself() {
        // Which call there is after a while, what it is on, and whether it is a
        // meeting.
        let after = |w: &mut Watch, from: u64, pid: u32, title: &str| {
            let audio = with(&[(pid, true, true)]);
            let titles = |_| vec![title.to_string()];
            w.look(from, &audio, &[], titles);
            w.look(from + SURE_ELSEWHERE, &audio, &[], titles).map(|(c, meeting)| (c.pid, c.site, meeting))
        };
        let fresh = |pid, title| after(&mut Watch::default(), 0, pid, title);
        let meet = "Meet - abc-defg-hij - Google Chrome";
        let discord = "Discord | Friends - Google Chrome";
        assert_eq!(fresh(3, ""), Some((3, None, true)));
        assert_eq!(fresh(5, ""), Some((5, None, true)));
        assert_eq!(fresh(2, meet), Some((2, Some("Google Meet"), true)));
        // It could be anything: ask.
        assert_eq!(fresh(6, ""), Some((6, None, false)));
        assert_eq!(fresh(2, "Some page"), Some((2, None, false)));
        assert_eq!(fresh(4, ""), Some((4, None, false)));
        assert_eq!(fresh(2, discord), Some((2, Some("Discord"), false)));

        // Another page in front does not change what the call is on.
        for (title, there) in [(meet, Some((2, Some("Google Meet"), true))), (discord, Some((2, Some("Discord"), false)))] {
            let mut w = Watch::default();
            after(&mut w, 0, 2, title);
            assert_eq!(after(&mut w, 20_000, 2, "Some page"), there);
            // The next call does.
            w.look(50_000, &with(&[]), &[], untitled);
            assert_eq!(after(&mut w, 60_000, 2, "Some page"), Some((2, None, false)));
        }
        let mut w = Watch::default();
        after(&mut w, 0, 2, meet);
        assert_eq!(after(&mut w, 20_000, 2, discord), Some((2, Some("Google Meet"), true)));

        // A meeting while friends talk in Discord, which was asked about.
        let both = with(&[(4, true, true), (2, true, true)]);
        let mut w = Watch::default();
        w.look(0, &both, &[], |_| vec![meet.into()]);
        assert_eq!(w.look(SURE_ELSEWHERE, &both, &[], |_| vec![meet.into()]).map(|(c, _)| c.pid), Some(2));
    }

    #[test]
    fn each_call_is_asked_about_once() {
        let pid = |found: Option<(Call, bool)>| found.map(|(c, _)| c.pid);
        let discord = with(&[(4, true, true)]);
        let both = with(&[(4, true, true), (6, true, true)]);
        let mut w = Watch::default();
        w.look(0, &discord, &[], untitled);
        assert_eq!(pid(w.look(10_000, &discord, &[], untitled)), Some(4));
        w.asked.insert(name(&discord, 4), None);
        // Another call comes: it may be the one that matters.
        assert_eq!(w.look(14_000, &both, &[], untitled), None);
        assert_eq!(pid(w.look(24_000, &both, &[], untitled)), Some(6));
        w.asked.insert(name(&both, 6), None);
        // Then it stays with that one, and does not go to and fro.
        assert_eq!(pid(w.look(28_000, &both, &[], untitled)), Some(6));
        // Muted for a moment is the same call, later is another.
        w.look(32_000, &with(&[]), &[], untitled);
        w.look(40_000, &discord, &[], untitled);
        assert!(w.asked.contains_key(&name(&discord, 4)));
        w.look(50_000, &with(&[]), &[], untitled);
        w.look(50_000 + QUIET, &with(&[]), &[], untitled);
        assert!(w.asked.is_empty());
    }

    /// By hand: the call Notch notices on this PC now, and whether it takes it
    /// for a meeting.
    /// `cargo test the_call_now -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_call_now() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut w = Watch::default();
        w.look(0, &calls::read(), &[], running::titles);
        println!("noticed: {:?}", w.look(SURE_ELSEWHERE, &calls::read(), &[], running::titles));
    }

    #[test]
    fn a_call_that_was_stopped_is_left_alone() {
        let mut w = Watch::default();
        let zoom = with(&[(3, true, true)]);
        w.leave(name(&zoom, 3));
        for t in (0..60_000).step_by(4000) {
            assert_eq!(w.look(t, &zoom, &[], untitled), None);
        }
        // Muted for a moment is not over.
        assert_eq!(w.look(60_000, &with(&[]), &[], untitled), None);
        assert_eq!(w.look(70_000, &zoom, &[], untitled), None);
        assert_eq!(w.look(80_000, &zoom, &[], untitled), None);
        // The next one is another call.
        w.look(100_000, &with(&[]), &[], untitled);
        w.look(100_000 + QUIET, &with(&[]), &[], untitled);
        assert_eq!(w.look(130_000, &zoom, &[], untitled), None);
        assert!(w.look(140_000, &zoom, &[], untitled).is_some());
    }

    #[test]
    fn it_ends_when_the_call_does() {
        let zoom = with(&[(3, true, true)]);
        let zoom_name = name(&zoom, 3);
        let mut w = Watch::default();
        assert!(!w.is_over(0, &zoom, &zoom_name));
        // Only listening, for as long as it takes.
        assert!(!w.is_over(5_000, &with(&[(3, false, true)]), &zoom_name));
        assert!(!w.is_over(500_000, &with(&[(3, false, true)]), &zoom_name));
        // Silent for a moment, back, and gone.
        assert!(!w.is_over(501_000, &with(&[(1, false, true)]), &zoom_name));
        assert!(!w.is_over(505_000, &zoom, &zoom_name));
        assert!(!w.is_over(530_000, &with(&[]), &zoom_name));
        assert!(w.is_over(530_000 + GONE, &with(&[]), &zoom_name));

        // A browser plays a video after the call.
        let video = with(&[(2, false, true)]);
        let browser = name(&video, 2);
        let mut w = Watch::default();
        assert!(!w.is_over(0, &video, &browser));
        assert!(!w.is_over(20_000, &with(&[(2, true, true)]), &browser));
        assert!(!w.is_over(50_000, &video, &browser));
        // It stops for a moment now and then.
        assert!(!w.is_over(60_000, &with(&[]), &browser));
        assert!(!w.is_over(64_000, &video, &browser));
        assert!(w.is_over(50_000 + ALONE, &video, &browser));
    }

    #[test]
    fn a_call_left_open_ends_when_nobody_speaks() {
        const STEP: u64 = 150;
        // What is noticed between two times, and when.
        let hear = |h: &mut Hush, from: u64, to: u64, level: &dyn Fn(u64) -> [f32; 2]| {
            (from..to).step_by(STEP as usize).filter_map(|t| h.hear(t, level(t)).map(|x| (t / 1000, x))).next()
        };
        let silence = |_: u64| [0.004, 0.0];
        // Alone, waiting for the others.
        let mut h = Hush::default();
        assert_eq!(hear(&mut h, 0, 900_000, &|_| [0.05, 0.0]), None);
        assert_eq!(hear(&mut h, 900_000, 901_000, &|_| [0.0, 0.1]), None);
        // The person talks for a long time, and nobody answers.
        assert_eq!(hear(&mut h, 901_000, 1_500_000, &|t| [if t / 1000 % 60 < 5 { 0.05 } else { 0.0 }, 0.0]), None);
        // Silence, apart from a key now and then.
        let keys = |t: u64| [if t / STEP % 10 == 0 { 0.1 } else { 0.004 }, 0.0];
        assert!(matches!(hear(&mut h, 1_500_000, 1_620_000, &keys), Some((_, Heard::Nobody))));
        // Somebody speaks again.
        assert!(matches!(hear(&mut h, 1_620_000, 1_621_000, &|_| [0.0, 0.1]), Some((_, Heard::Again))));
        assert!(matches!(hear(&mut h, 1_621_000, 1_745_000, &silence), Some((_, Heard::Nobody))));
        assert!(matches!(hear(&mut h, 1_745_000, 1_800_000, &silence), Some((_, Heard::End))));
    }
}
