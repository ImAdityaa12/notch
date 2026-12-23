//! Dictation (PLAN.md section 14): hold a shortcut in any app, talk, let go,
//! and the words are pasted at the cursor.
//!
//! One dictation runs at a time, on a thread of its own that ends with it.
//! The sound stays in memory and is dropped once it is text, or when a failed
//! one is dismissed. Neither the sound nor the text is ever logged.

mod dictionary;
pub mod hold;
mod learn;
mod local;
mod mic;
mod paste;
mod provider;

use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use self::{
    hold::Combo,
    local::Local,
    mic::{Listener, MicFault},
    paste::{Kept, Target},
    provider::{Fault, Provider},
};
use crate::{bus::publish, island, settings, sources::clipboard};

/// A press shorter than this was not meant.
const TAP: Duration = Duration::from_millis(300);
/// A recording ends by itself here.
const LONGEST: usize = 5 * 60 * mic::RATE;
/// Nothing in the recording is louder than this: nobody spoke, or the
/// microphone is muted.
const SILENT: f32 = 0.0003;

/// What the island shows.
#[derive(Serialize, Clone, Default, PartialEq, Debug)]
struct View {
    /// "off", "starting", "listening", "working", "done", "silent", "kept"
    /// (not pasted, with the text) or "failed".
    phase: &'static str,
    /// Only while "kept": the words, to copy.
    text: Option<String>,
    /// Why it was kept, failed or silent.
    reason: Option<&'static str>,
    /// The microphone nothing was heard from.
    device: Option<String>,
    /// Failed with the recording at hand.
    retry: bool,
}

impl View {
    fn phase(phase: &'static str) -> Self {
        Self { phase, ..Default::default() }
    }

    fn reason(phase: &'static str, reason: &'static str) -> Self {
        Self { phase, reason: Some(reason), ..Default::default() }
    }
}

/// A recording on its way to becoming text, kept for Retry when that fails.
struct Work {
    samples: Vec<i16>,
    target: Target,
    combo: Combo,
}

static BUSY: AtomicBool = AtomicBool::new(false);
/// Counts what was shown, so a view that times out does not take away the
/// next one.
static SHOWN: AtomicU32 = AtomicU32::new(0);
static FAILED: Mutex<Option<Work>> = Mutex::new(None);
/// The words that could not be pasted.
static KEPT: Mutex<Option<String>> = Mutex::new(None);

pub fn setup(app: &AppHandle) {
    show(app, View::phase("off"));
    tell_installed(app);
    dictionary::tell(app);
}

/// Turned on or off in settings.
pub fn switched(app: &AppHandle, on: bool) {
    if on {
        tell_installed(app);
    } else {
        local::stop();
        close(app);
        WATCH.fetch_add(1, Ordering::Relaxed);
        offer(app, Vec::new());
    }
}

/// Settings says so when there is no engine to use.
fn tell_installed(app: &AppHandle) {
    publish(app, "dictation://installed", &Local::new(app).installed());
}

/// Give the graphics memory back at once, for a game or a video.
pub fn rest() {
    local::stop();
}

fn show(app: &AppHandle, view: View) -> u32 {
    #[cfg(debug_assertions)]
    eprintln!("[dictation] {} {}", view.phase, view.reason.unwrap_or_default());
    let number = SHOWN.fetch_add(1, Ordering::Relaxed) + 1;
    publish(app, "dictation://state", &view);
    number
}

/// Show something that goes away by itself.
fn flash(app: &AppHandle, view: View, ms: u64) {
    let number = show(app, view);
    let app = app.clone();
    crate::spawn("dictation-flash", move || {
        thread::sleep(Duration::from_millis(ms));
        if SHOWN.load(Ordering::Relaxed) == number {
            show(&app, View::phase("off"));
        }
    });
}

fn forget() {
    if let Ok(mut f) = FAILED.lock() {
        f.take();
    }
    if let Ok(mut k) = KEPT.lock() {
        k.take();
    }
}

/// Run on a thread of its own, unless a dictation is already going.
fn run(app: &AppHandle, work: impl FnOnce(&AppHandle) + Send + 'static) -> bool {
    /// Clears the flag even if the work panics.
    struct Free;
    impl Drop for Free {
        fn drop(&mut self) {
            BUSY.store(false, Ordering::Release);
        }
    }
    if BUSY.swap(true, Ordering::AcqRel) {
        return false;
    }
    let app = app.clone();
    crate::spawn("dictation", move || {
        let _free = Free;
        work(&app);
    });
    true
}

/// The shortcut went down. Called on the hotkey thread, which must stay free.
pub fn press(app: &AppHandle, combo: Combo) {
    let pressed = Instant::now();
    let target = Target::front();
    if BUSY.load(Ordering::Acquire) {
        hold::mask();
        return;
    }
    // Windows keeps the keys of such an app from Notch: it could not paste
    // there, and would not even see the shortcut let go. Say so right away.
    if target.is_above() {
        hold::mask();
        flash(app, View::reason("failed", "admin"), 4000);
        return;
    }
    // Before anything slow, so the first repeat of the key is caught.
    let guard = hold::guard(combo);
    if !run(app, move |app| listen(app, pressed, target, combo, guard)) {
        hold::release(guard, combo);
    }
}

/// How listening ended.
#[derive(Clone, Copy, PartialEq, Debug)]
enum End {
    Released,
    Cancelled,
}

/// Whether to stop listening, given what is held and how long it has run.
fn ending(held: bool, escaped: bool, hidden: bool, samples: usize) -> Option<End> {
    if escaped || hidden {
        Some(End::Cancelled)
    } else if !held || samples >= LONGEST {
        Some(End::Released)
    } else {
        None
    }
}

struct Session<'a> {
    app: &'a AppHandle,
    pressed: Instant,
    combo: Combo,
    end: End,
}

impl Listener for Session<'_> {
    fn started(&mut self) {
        #[cfg(debug_assertions)]
        eprintln!("[dictation] first sound after {:?}", self.pressed.elapsed());
        show(self.app, View::phase("listening"));
    }

    fn level(&mut self, level: f32) {
        let _ = self.app.emit("dictation://level", level);
    }

    fn go_on(&mut self, samples: usize) -> bool {
        match ending(self.combo.is_held(), hold::escaped(), island::is_hidden(self.app), samples) {
            Some(end) => {
                self.end = end;
                false
            }
            None => true,
        }
    }
}

fn listen(app: &AppHandle, pressed: Instant, target: Target, combo: Combo, guard: u32) {
    forget();
    // The last dictation is over, and so is looking for corrections in it.
    WATCH.fetch_add(1, Ordering::Relaxed);
    show(app, View::phase("starting"));
    let engine = Local::new(app);
    if !engine.installed() {
        hold::release(guard, combo);
        return flash(app, View::reason("failed", reason(Fault::Missing)), 4000);
    }
    // Loading the model can take longer than a short sentence: start now.
    engine.warm();

    let mut session = Session { app, pressed, combo, end: End::Released };
    let microphone = settings::get(app).dictation.microphone;
    let recording = mic::record(microphone.as_deref(), &mut session);
    let held = session.pressed.elapsed();
    let end = session.end;
    hold::release(guard, combo);

    if end == End::Cancelled || (recording.is_ok() && held < TAP) {
        show(app, View::phase("off"));
        return;
    }
    let recording = match recording {
        Ok(r) => r,
        Err(fault) => {
            let reason = match fault {
                MicFault::None => "no-mic",
                MicFault::Blocked => "mic-blocked",
                MicFault::Busy => "mic-busy",
                MicFault::Other => "mic",
            };
            return flash(app, View::reason("failed", reason), 5000);
        }
    };
    if mic::loudest(&recording.samples) < SILENT {
        let device = Some(recording.device).filter(|d| !d.is_empty());
        return flash(app, View { device, ..View::reason("silent", "silent") }, 3000);
    }
    finish(app, &engine, Work { samples: recording.samples, target, combo });
}

/// From a recording to pasted text.
fn finish(app: &AppHandle, engine: &dyn Provider, work: Work) {
    show(app, View::phase("working"));
    let raw = match engine.transcribe(&work.samples) {
        Ok(raw) => raw,
        Err(fault) => {
            if let Ok(mut f) = FAILED.lock() {
                *f = Some(work);
            }
            show(app, View { retry: true, ..View::reason("failed", reason(fault)) });
            return;
        }
    };
    let Some(text) = provider::words(&raw, mic::loudest(&work.samples)) else {
        return flash(app, View::reason("silent", "no-words"), 2000);
    };
    let text = dictionary::read(app, |d| d.fix(&text));
    match paste::paste(&text, work.target, work.combo) {
        Ok(()) => {
            flash(app, View::phase("done"), 900);
            learn(app, text, work.target);
        }
        Err(why) => {
            let reason = match why {
                Kept::Moved => "moved",
                Kept::Admin => "admin",
                Kept::Keys => "keys",
                Kept::Clipboard => "clipboard",
            };
            if let Ok(mut k) = KEPT.lock() {
                *k = Some(text.clone());
            }
            show(app, View { text: Some(text), ..View::reason("kept", reason) });
        }
    }
}

/* ---------- Words to remember ---------- */

/// Counts dictations, to end the watch over the one before.
static WATCH: AtomicU32 = AtomicU32::new(0);
/// Corrections to ask about, one after the other.
static OFFERS: Mutex<Vec<Offer>> = Mutex::new(Vec::new());
static OFFERED: AtomicU32 = AtomicU32::new(0);
/// A question nobody answers goes away. It can come again another time.
const ASK: Duration = Duration::from_secs(15);

/// "Remember this word?"
#[derive(Serialize, Clone, PartialEq, Debug)]
struct Offer {
    heard: String,
    word: String,
    common: bool,
}

/// Look for corrections in what was just pasted.
fn learn(app: &AppHandle, text: String, target: Target) {
    if !settings::get(app).dictation.learn || !target.is_readable() {
        return;
    }
    let watch = WATCH.fetch_add(1, Ordering::Relaxed) + 1;
    let app = app.clone();
    crate::spawn("dictation-learn", move || {
        let go_on = || {
            let s = settings::get(&app);
            WATCH.load(Ordering::Relaxed) == watch && s.modules.dictation && s.dictation.learn
        };
        learn::watch(&app, &text, target, go_on, |found| {
            #[cfg(debug_assertions)]
            eprintln!("[dictation] corrections: {}", found.len());
            offer(&app, found.into_iter().map(|c| Offer { heard: c.heard, word: c.word, common: c.common }).collect());
        });
    });
}

/// Ask about these, instead of what was asked before.
fn offer(app: &AppHandle, offers: Vec<Offer>) {
    if let Ok(mut o) = OFFERS.lock() {
        *o = offers;
    }
    ask_next(app);
}

fn ask_next(app: &AppHandle) {
    let first = OFFERS.lock().ok().and_then(|o| o.first().cloned());
    publish(app, "dictation://learn", &first);
    let number = OFFERED.fetch_add(1, Ordering::Relaxed) + 1;
    if first.is_none() {
        return;
    }
    let app = app.clone();
    crate::spawn("dictation-ask", move || {
        thread::sleep(ASK);
        if OFFERED.load(Ordering::Relaxed) == number {
            offer(&app, Vec::new());
        }
    });
}

/// The answer to "Remember this word?". No means: do not ask again.
#[tauri::command]
pub fn dictation_remember(app: AppHandle, heard: String, word: String, yes: bool) {
    // Only what was really asked.
    let asked = OFFERS.lock().ok().is_some_and(|mut o| {
        let before = o.len();
        o.retain(|x| !(x.heard == heard && x.word == word));
        o.len() < before
    });
    if asked {
        dictionary::change(&app, |d| if yes { d.remember(&heard, &word) } else { d.ignore(&heard, &word) });
        if yes && !BUSY.load(Ordering::Acquire) {
            flash(&app, View::reason("done", "learned"), 1100);
        }
    }
    ask_next(&app);
}

/// Take a word off the list in settings.
#[tauri::command]
pub fn dictation_forget(app: AppHandle, word: String) {
    dictionary::change(&app, |d| d.words.retain(|e| e.word != word));
}

fn reason(fault: Fault) -> &'static str {
    match fault {
        Fault::Missing => "no-engine",
        Fault::Stopped => "engine",
        Fault::Slow => "slow",
        Fault::Refused => "refused",
    }
}

/// Copy the words that could not be pasted, and close the view.
#[tauri::command]
pub fn dictation_copy(app: AppHandle) {
    if let Some(text) = KEPT.lock().ok().and_then(|mut k| k.take()) {
        clipboard::copy_text(text);
    }
    close(&app);
}

/// Try the failed recording again.
#[tauri::command]
pub fn dictation_retry(app: AppHandle) {
    run(&app, |app| {
        if let Some(work) = FAILED.lock().ok().and_then(|mut f| f.take()) {
            finish(app, &Local::new(app), work);
        }
    });
}

#[tauri::command]
pub fn dictation_dismiss(app: AppHandle) {
    close(&app);
}

/// Forget the words or the recording, unless a new dictation has begun.
fn close(app: &AppHandle) {
    if !BUSY.load(Ordering::Acquire) {
        forget();
        show(app, View::phase("off"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listening_ends_for_the_right_reason() {
        assert_eq!(ending(true, false, false, 0), None);
        assert_eq!(ending(false, false, false, 100), Some(End::Released));
        // Esc wins over letting go in the same moment.
        assert_eq!(ending(false, true, false, 100), Some(End::Cancelled));
        // A fullscreen app hides the island: nobody could see it listening.
        assert_eq!(ending(true, false, true, 100), Some(End::Cancelled));
        // Five minutes: what was said is kept.
        assert_eq!(ending(true, false, false, LONGEST), Some(End::Released));
    }

    #[test]
    fn a_view_without_words_holds_none() {
        let v = serde_json::to_value(View::reason("failed", reason(Fault::Slow))).unwrap();
        assert_eq!(v["reason"], "slow");
        assert!(v["text"].is_null() && v["retry"] == false);
    }
}
