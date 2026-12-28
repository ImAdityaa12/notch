//! Dictation (PLAN.md section 14): hold a shortcut in any app, talk, let go,
//! and the words are pasted at the cursor, cleaned up. With a second shortcut,
//! what is said changes the selected text.
//!
//! One dictation runs at a time, on a thread of its own that ends with it.
//! The sound stays in memory and is dropped once it is text, or when a failed
//! one is dismissed. Neither the sound nor the text is ever logged.

mod clean;
mod dictionary;
mod edit;
pub mod hold;
mod learn;
mod local;
pub mod mic;
mod paste;
mod provider;
pub mod recent;
mod server;
pub mod snippets;
mod tone;
mod writer;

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
    mic::Listener,
    paste::{Kept, Target},
    provider::{Fault, Provider},
    tone::Tone,
    writer::Writer,
};
use crate::{bus::publish, island, settings, sources::clipboard};

/// A press shorter than this was not meant.
const TAP: Duration = Duration::from_millis(300);
/// A recording ends by itself here.
const LONGEST: usize = 5 * 60 * mic::RATE;
/// The cleanup and the tone together get this long. Then the text is pasted as
/// far as it is.
const POLISH: Duration = Duration::from_secs(3);

/// What the island shows.
#[derive(Serialize, Clone, Default, PartialEq, Debug)]
struct View {
    /// "off", "starting", "listening", "working", "done", "silent", "kept"
    /// (not pasted, with the text), "edited" (a changed text, to look at
    /// before it replaces the old one) or "failed".
    phase: &'static str,
    /// Only while "kept" or "edited": the words, to copy.
    text: Option<String>,
    /// The shortcut was the one for edits.
    edit: bool,
    /// What was asked for, once it is known.
    request: Option<String>,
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

/// What a shortcut is for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Purpose {
    Dictate,
    Edit,
}

/// A recording on its way to becoming text, kept for Retry when that fails.
struct Work {
    samples: Vec<i16>,
    target: Target,
    combo: Combo,
    /// The text to change, for an edit.
    selected: Option<String>,
}

/// A changed text that waits to replace the old one.
struct Edited {
    request: String,
    old: String,
    new: String,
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
static EDITED: Mutex<Option<Edited>> = Mutex::new(None);
/// The text model is on this PC. The shortcut for edits is held only then.
static WRITER: AtomicBool = AtomicBool::new(false);

pub fn setup(app: &AppHandle) {
    show(app, View::phase("off"));
    tell_installed(app);
    dictionary::tell(app);
    snippets::tell(app);
    recent::clear(app);
}

/// Turned on or off in settings.
pub fn switched(app: &AppHandle, on: bool) {
    if on {
        tell_installed(app);
    } else {
        rest();
        close(app);
        WATCH.fetch_add(1, Ordering::Relaxed);
        offer(app, Vec::new());
        recent::clear(app);
    }
}

/// Settings says so when there is no engine or no text model to use.
fn tell_installed(app: &AppHandle) {
    publish(app, "dictation://installed", &Local::new(app).installed());
    let writer = Writer::new(app).installed();
    publish(app, "dictation://writer", &writer);
    if WRITER.swap(writer, Ordering::Relaxed) != writer {
        crate::hotkey::refresh();
    }
}

pub fn can_edit() -> bool {
    WRITER.load(Ordering::Relaxed)
}

/// Look again: the person may have just put the files there.
#[tauri::command]
pub fn dictation_check(app: AppHandle) {
    tell_installed(&app);
}

/* ---------- For meeting notes ---------- */

/// The same engine and model, for the lines of a call (meeting/scribe.rs).
/// There is only ever one engine, so they take turns with a dictation.
pub struct Speech(Local);

impl Speech {
    pub fn new(app: &AppHandle) -> Self {
        Self(Local::new(app))
    }

    #[cfg(test)]
    pub fn at(folder: &std::path::Path, model: &str) -> Self {
        Self(Local::at(folder, model, "en"))
    }

    /// Why it cannot run, if so.
    pub fn lacks(&self) -> Option<&'static str> {
        self.0.lacks().map(reason)
    }

    /// The words in this sound. None when there are none.
    pub fn words(&self, samples: &[i16]) -> Result<Option<String>, &'static str> {
        let raw = self.0.transcribe(samples).map_err(reason)?;
        Ok(provider::words(&raw, mic::loudest(samples)))
    }
}

pub use writer::Form;

/// The larger text model, which makes better notes of calls. Used when its file
/// is there. It is too slow, and too large next to the speech model, for
/// dictation.
pub const THOROUGH: &str = "Qwen3.5-4B-Q4_K_M.gguf";

/// Notes are being made, so the text model is taken for some minutes.
static NOTES: AtomicBool = AtomicBool::new(false);

/// The text model, for finding what to do in mails and calls (day/,
/// meeting/notes.rs). It runs on this PC and nothing it reads leaves it.
pub struct Reader {
    writer: Writer,
    thorough: bool,
    /// It has taken the text model for itself.
    began: std::cell::Cell<bool>,
}

/// Done with the larger one: its memory is given back at once.
impl Drop for Reader {
    fn drop(&mut self) {
        if self.began.get() {
            NOTES.store(false, Ordering::Release);
            writer::stop();
        }
    }
}

impl Reader {
    pub fn new(app: &AppHandle) -> Self {
        Self { writer: Writer::new(app), thorough: false, began: Default::default() }
    }

    /// The larger model if there is one, else the one for dictation.
    pub fn for_calls(app: &AppHandle) -> Self {
        let folder = tauri::Manager::path(app).app_local_data_dir().unwrap_or_default().join("dictation");
        let large = Writer::at(&folder, THOROUGH);
        if large.installed() {
            Self { writer: large, thorough: true, began: Default::default() }
        } else {
            Self::new(app)
        }
    }

    #[cfg(test)]
    pub fn at(folder: &std::path::Path, model: &str) -> Self {
        Self { writer: Writer::at(folder, model), thorough: model == THOROUGH, began: Default::default() }
    }

    pub fn installed(&self) -> bool {
        self.writer.installed()
    }


    /// The form, filled in about this text. Waits for a dictation to be over,
    /// and for a game or a video to give the graphics card back.
    pub fn fill(&self, app: &AppHandle, form: &Form, text: &str) -> Result<serde_json::Value, &'static str> {
        while is_busy() || crate::island::is_hidden(app) || (!self.thorough && NOTES.load(Ordering::Acquire)) {
            std::thread::sleep(Duration::from_millis(250));
        }
        if self.thorough && !self.began.replace(true) {
            NOTES.store(true, Ordering::Release);
            // It needs the graphics memory of the speech model.
            local::stop();
        }
        self.fill_now(form, text)
    }

    pub fn fill_now(&self, form: &Form, text: &str) -> Result<serde_json::Value, &'static str> {
        let limit = if self.thorough { 3 * FORM_LIMIT } else { FORM_LIMIT };
        self.writer.fill(form, text, limit).map_err(reason)
    }
}

/// Nobody waits for a form, and on a processor alone one takes a while.
const FORM_LIMIT: Duration = Duration::from_secs(180);

/// The text with the remembered words put right.
pub fn put_right(app: &AppHandle, text: &str) -> String {
    dictionary::read(app, |d| d.fix(text))
}

/// A dictation is under way. It goes first: someone is waiting for it.
pub fn is_busy() -> bool {
    BUSY.load(Ordering::Acquire)
}

/// Give the graphics memory back at once, for a game or a video.
pub fn rest() {
    local::stop();
    writer::stop();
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
    if let Ok(mut e) = EDITED.lock() {
        e.take();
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

/// A shortcut went down. Called on the hotkey thread, which must stay free.
pub fn press(app: &AppHandle, combo: Combo, purpose: Purpose) {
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
    if !run(app, move |app| listen(app, pressed, target, combo, guard, purpose)) {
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
    edit: bool,
    pressed: Instant,
    combo: Combo,
    end: End,
}

impl Listener for Session<'_> {
    fn started(&mut self) {
        #[cfg(debug_assertions)]
        eprintln!("[dictation] first sound after {:?}", self.pressed.elapsed());
        show(self.app, View { edit: self.edit, ..View::phase("listening") });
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

fn listen(app: &AppHandle, pressed: Instant, target: Target, combo: Combo, guard: u32, purpose: Purpose) {
    forget();
    // The last dictation is over, and so is looking for corrections in it.
    WATCH.fetch_add(1, Ordering::Relaxed);
    let edit = purpose == Purpose::Edit;
    show(app, View { edit, ..View::phase("starting") });
    let engine = Local::new(app);
    if let Some(fault) = engine.lacks() {
        hold::release(guard, combo);
        return flash(app, View::reason("failed", reason(fault)), 4000);
    }
    // Loading the model can take longer than a short sentence: start now.
    engine.warm();
    let settings = settings::get(app).dictation;
    if edit || settings.cleanup || settings.tones.contains_key(&target.program()) {
        Writer::new(app).warm(edit);
    }

    let mut session = Session { app, edit, pressed, combo, end: End::Released };
    let microphone = settings.microphone;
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
        Err(fault) => return flash(app, View::reason("failed", fault.reason()), 5000),
    };
    if recording.is_silent() {
        let device = Some(recording.device).filter(|d| !d.is_empty());
        return flash(app, View { device, ..View::reason("silent", "silent") }, 3000);
    }
    // Before anything slow, while the app is still as it was.
    let selected = if edit {
        show(app, View { edit, ..View::phase("working") });
        match paste::selection(target, combo) {
            Ok(text) if text.chars().count() > edit::MOST_CHARS => {
                return flash(app, View { edit, ..View::reason("failed", "long") }, 4000);
            }
            Ok(text) => Some(text),
            Err(why) => return flash(app, View { edit, ..View::reason("failed", kept(why)) }, 4000),
        }
    } else {
        None
    };
    finish(app, &engine, Work { samples: recording.samples, target, combo, selected });
}

/// From a recording to pasted text, or to a changed one.
fn finish(app: &AppHandle, engine: &dyn Provider, work: Work) {
    let edit = work.selected.is_some();
    show(app, View { edit, ..View::phase("working") });
    let raw = match engine.transcribe(&work.samples) {
        Ok(raw) => raw,
        Err(fault) => {
            if let Ok(mut f) = FAILED.lock() {
                *f = Some(work);
            }
            show(app, View { edit, retry: true, ..View::reason("failed", reason(fault)) });
            return;
        }
    };
    let Some(text) = provider::words(&raw, mic::loudest(&work.samples)) else {
        return flash(app, View::reason("silent", "no-words"), 2000);
    };
    let fixed = dictionary::read(app, |d| d.fix(&text));
    if edit {
        return rewrite(app, work, &fixed);
    }
    let settings = settings::get(app).dictation;
    let snippet = settings
        .snippets
        .then(|| snippets::read(app, |s| s.find(&text).or_else(|| s.find(&fixed)).map(str::to_string)))
        .flatten();
    let said = snippet.is_none();
    let text = snippet.unwrap_or_else(|| polish(app, &settings, fixed, work.target));
    // A snippet is pasted as it was written, down to its last space.
    let paste = if said { paste::paste } else { paste::paste_exact };
    if said {
        recent::add(app, &text);
    }
    match paste(&text, work.target, work.combo) {
        Ok(()) => {
            flash(app, View::phase("done"), 900);
            if said {
                learn(app, text, work.target);
            }
        }
        Err(why) => {
            if let Ok(mut k) = KEPT.lock() {
                *k = Some(text.clone());
            }
            show(app, View { text: Some(text), ..View::reason("kept", kept(why)) });
        }
    }
}

/// Clean the text up and give it the tone of the app, as far as the settings,
/// the model and the time allow.
fn polish(app: &AppHandle, settings: &settings::Dictation, mut text: String, target: Target) -> String {
    let start = Instant::now();
    let writer = Writer::new(app);
    let left = || POLISH.checked_sub(start.elapsed()).filter(|l| !l.is_zero());
    if settings.cleanup {
        text = clean::clean(&text, |prompt, part, before| writer.write(prompt, part, before, left()?).ok());
        text = dictionary::read(app, |d| d.fix(&text));
    }
    if let Some(tone) = settings.tones.get(&target.program()).and_then(|t| Tone::named(&t.tone)) {
        let words: Vec<String> = dictionary::read(app, |d| d.words.iter().map(|e| e.word.clone()).collect());
        let new = tone::put(&text, tone, &words, |prompt, text| writer.write(prompt, text, 0, left()?).ok());
        text = new.unwrap_or(text);
    }
    #[cfg(debug_assertions)]
    eprintln!("[dictation] cleaned up in {:?}", start.elapsed());
    text
}

/// Change the selected text the way the person asked, and show the result.
fn rewrite(app: &AppHandle, work: Work, request: &str) {
    // The rules are enough here: the model understands a request with a
    // correction in it.
    let request = clean::clean(request, |_, _, _| None);
    show(app, View { edit: true, request: Some(request.clone()), ..View::phase("working") });
    let old = work.selected.clone().unwrap_or_default();
    match edit::change(&Writer::new(app), &request, &old) {
        Ok(new) => show_edited(app, Edited { request, old, new, target: work.target, combo: work.combo }, None),
        Err(fault) => {
            if let Ok(mut f) = FAILED.lock() {
                *f = Some(work);
            }
            let reason = match fault {
                Fault::Missing | Fault::NoModel => "no-writer",
                Fault::Slow => "slow",
                Fault::Stopped | Fault::Refused => "writer",
            };
            show(app, View { edit: true, retry: true, ..View::reason("failed", reason) });
        }
    }
}

/// Show a changed text, and why it could not replace the old one.
fn show_edited(app: &AppHandle, edited: Edited, why: Option<&'static str>) {
    let same = edited.new.trim() == edited.old.replace("\r\n", "\n").trim();
    let text = edited.new.trim().to_string();
    let view = View {
        text: Some(text.clone()),
        edit: true,
        request: Some(edited.request.clone()),
        reason: why.or(same.then_some("same")),
        ..View::phase("edited")
    };
    if let Ok(mut k) = KEPT.lock() {
        *k = Some(text);
    }
    if let Ok(mut e) = EDITED.lock() {
        *e = Some(edited);
    }
    show(app, view);
}

/// The person looked at the changed text and wants it.
#[tauri::command]
pub fn dictation_replace(app: AppHandle) {
    run(&app, |app| {
        let Some(edited) = EDITED.lock().ok().and_then(|mut e| e.take()) else { return };
        match paste::replace(&edited.old, &edited.new, edited.target, edited.combo) {
            Ok(()) => {
                forget();
                flash(app, View::reason("done", "replaced"), 900);
            }
            Err(why) => show_edited(app, edited, Some(kept(why))),
        }
    });
}

fn kept(why: Kept) -> &'static str {
    match why {
        Kept::Moved => "moved",
        Kept::Admin => "admin",
        Kept::Keys => "keys",
        Kept::Clipboard => "clipboard",
        Kept::Terminal => "terminal",
        Kept::Nothing => "nothing",
        Kept::Changed => "changed",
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
            ask(&app, found);
        });
    });
}

fn ask(app: &AppHandle, found: Vec<learn::Correction>) {
    offer(app, found.into_iter().map(|c| Offer { heard: c.heard, word: c.word, common: c.common }).collect());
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

/// Add a word by hand, or change the one written `old`. Gives back what is
/// wrong with it: "empty", "long", "sound", "silent", "taken" or "many".
#[tauri::command]
pub fn dictation_word_save(app: AppHandle, old: Option<String>, word: String, sounds: Vec<String>) -> Option<&'static str> {
    dictionary::change(&app, |d| d.save(old.as_deref(), &word, &sounds)).err()
}

/// A recent dictation was put right in the island: a corrected word can be
/// remembered, as after a correction in another app.
#[tauri::command]
pub fn recent_edit(app: AppHandle, id: u32, text: String) {
    let text = text.trim().to_string();
    let Some(old) = recent::edit(&app, id, &text) else { return };
    // The person is here now, and not in the box they dictated into.
    WATCH.fetch_add(1, Ordering::Relaxed);
    crate::spawn("dictation-learn", move || {
        ask(&app, learn::compare(&app, &old, &text));
    });
}

/// The microphones to pick from.
#[tauri::command(async)]
pub fn dictation_microphones() -> Vec<mic::Microphone> {
    mic::list()
}

fn reason(fault: Fault) -> &'static str {
    match fault {
        Fault::Missing => "no-engine",
        Fault::NoModel => "no-model",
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
