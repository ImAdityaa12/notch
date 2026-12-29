//! User settings, kept as JSON in the app's config folder. Sources read them
//! through `enabled`, so a module that is switched off stops collecting data
//! (clipboard history most of all), not just stops showing it.

use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{Mutex, RwLock},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, State};

use crate::bus::publish;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Modules {
    pub media: bool,
    pub timer: bool,
    pub shelf: bool,
    pub clipboard: bool,
    pub downloads: bool,
    pub notifications: bool,
    pub devices: bool,
    pub privacy: bool,
    /// Storage cleanup: the System tab row, the low-space alert and the
    /// weekly clean.
    pub storage: bool,
    /// Gmail accounts: the Mail tab and new mail alerts.
    pub mail: bool,
    /// Hold to talk. Off until the user turns it on: it uses the microphone.
    pub dictation: bool,
}

impl Default for Modules {
    fn default() -> Self {
        Self {
            media: true,
            timer: true,
            shelf: true,
            clipboard: true,
            downloads: true,
            notifications: true,
            devices: true,
            privacy: true,
            storage: true,
            mail: true,
            dictation: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// "hover" or "click".
    pub open_on: String,
    pub idle_animation: bool,
    /// What the idle pill says: "time", "text" (idle_custom) or "none".
    pub idle_text: String,
    /// The user's own words for the idle pill.
    pub idle_custom: String,
    /// "glass" (lit by the wallpaper) or "classic" (solid black).
    pub theme: String,
    /// Not stored: read from and written to the Windows Run key.
    #[serde(skip_deserializing)]
    pub autostart: bool,
    pub modules: Modules,
    /// App ids (shell:AppsFolder parsing names) on the home panel, in order.
    /// None until the user picks, so the UI can choose sensible defaults.
    pub pinned_apps: Option<Vec<String>>,
    /// The shortcut that opens app search from anywhere, like "Ctrl+K".
    /// Empty turns it off.
    pub palette_hotkey: String,
    /// Where the user dragged the island. None: top center of the primary
    /// display.
    pub position: Option<Position>,
    /// Storage cleanup choices (PLAN.md section 13d).
    pub cleanup: Cleanup,
    /// Gmail accounts and their choices (PLAN.md section 17).
    pub mail: Mail,
    /// Appointments from Google Calendar (PLAN.md section 19).
    pub calendar: Calendar,
    /// Dictation choices (PLAN.md section 14).
    pub dictation: Dictation,
    /// Meeting notes (PLAN.md section 16).
    pub meeting: Meeting,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Meeting {
    /// The person has read that everyone in a call has to agree to being
    /// recorded. Until then nothing is.
    pub told: bool,
    /// Keep the sound of a call once it is transcribed.
    pub keep_sound: bool,
    /// Marks an important moment, only while a call is recorded. Empty turns
    /// it off.
    pub mark_hotkey: String,
    /// What to do when a call begins: "ask", "on" (record what is surely a
    /// meeting, and ask about other calls) or "off".
    pub auto: String,
    /// Apps whose calls are never recorded by themselves, by name.
    pub never: Vec<String>,
    /// Write down what came out of a call, once it is transcribed.
    pub summary: bool,
}

impl Default for Meeting {
    fn default() -> Self {
        // Not one that a call app uses: Ctrl+Shift+M mutes in Teams and Discord.
        Self { told: false, keep_sound: false, mark_hotkey: "Ctrl+Alt+M".into(), auto: "ask".into(), never: Vec::new(), summary: true }
    }
}

/// Dictation settings. All are in the settings view except the text model.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Dictation {
    /// Held while talking, like "Ctrl+Shift+Space". Empty turns it off.
    pub hotkey: String,
    /// A Windows device id. None: the default microphone, which is also used
    /// while the picked one is not plugged in.
    pub microphone: Option<String>,
    /// The speech model's file name, in the app's `dictation/models` folder.
    pub model: String,
    /// "auto", "en" or "hi", as Whisper names them. Hinglish and English models
    /// are told "en" whatever this says.
    pub language: String,
    /// Notice corrected words after a dictation. Reads the text box, so it is
    /// off until asked for.
    pub learn: bool,
    /// Take out "um", put self-corrections right and add punctuation.
    pub cleanup: bool,
    /// The text model's file name, in the same folder. Without that file, only
    /// the rules of the cleanup run.
    pub text_model: String,
    /// How texts should sound in an app, by its program ("slack.exe"). An app
    /// that is not here gets them as they were said.
    pub tones: BTreeMap<String, AppTone>,
    /// Paste a snippet when its name is all that was said.
    pub snippets: bool,
    /// Held to change the selected text by voice. Empty turns it off.
    pub edit_hotkey: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct AppTone {
    /// The app's name, to show while it is not running.
    pub name: String,
    /// "casual" or "formal".
    pub tone: String,
}

impl Default for Dictation {
    fn default() -> Self {
        Self {
            hotkey: "Ctrl+Shift+Space".into(),
            microphone: None,
            // Understands English as well as plain Whisper does, and Hinglish
            // far better, in Latin letters. It wants to be told "en" for both.
            model: "ggml-hindi2hinglish-apex-q5_0.bin".into(),
            language: "en".into(),
            learn: false,
            cleanup: true,
            text_model: "Qwen3.5-2B-Q4_K_M.gguf".into(),
            tones: BTreeMap::new(),
            snippets: true,
            edit_hotkey: "Alt+Win".into(),
        }
    }
}

/// What the person chose for each cleanup rule, and the weekly schedule.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Cleanup {
    /// Rule id to "always", "ask" or "never". A rule with no entry follows
    /// its tier; Notch never writes an entry the person did not pick.
    pub choices: BTreeMap<String, String>,
    /// Clean the "always" items once a week, in the background.
    pub weekly: bool,
    /// When the last automatic clean ran, in ms since the epoch.
    pub last_auto: Option<u64>,
}

/// Mail settings. Sign-ins are not here: they are in Windows Credential
/// Manager, and this struct is sent to the UI.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Mail {
    /// The user's own Google client ID. Empty: the built-in one, if any.
    pub client_id: String,
    pub accounts: Vec<MailAccount>,
    pub quiet: Quiet,
    /// The text model on this PC reads new mails and lists what there is to do.
    /// Off until asked for.
    pub plan: bool,
    /// Load the pictures a mail has on the internet. The sender can see that.
    pub pictures: bool,
}

impl Default for Mail {
    fn default() -> Self {
        Mail { client_id: String::new(), accounts: Vec::new(), quiet: Quiet::default(), plan: false, pictures: true }
    }
}

/// It needs a permission of its own at Google, so being on alone reads nothing.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Calendar {
    pub on: bool,
    /// How many minutes ahead to remind of an appointment. It is said again when
    /// it begins. 0: only then.
    pub remind: u32,
    /// With the sound Windows has for reminders.
    pub sound: bool,
}

impl Default for Calendar {
    fn default() -> Self {
        Self { on: true, remind: 10, sound: true }
    }
}

impl Calendar {
    pub fn lead_ms(&self) -> f64 {
        self.remind.min(120) as f64 * 60_000.0
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MailAccount {
    pub email: String,
    /// A short name for alerts and the list ("Work").
    pub name: String,
    /// One of `sources::gmail::COLORS`.
    pub color: String,
    /// Which new mail to announce: "all", "primary", "important" or "none".
    pub announce: String,
}

/// Hours without mail alerts, as local "HH:MM". May run past midnight.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Quiet {
    pub on: bool,
    pub from: String,
    pub to: String,
}

impl Default for Quiet {
    fn default() -> Self {
        Self { on: false, from: "22:00".into(), to: "07:00".into() }
    }
}

/// The island's place on a display, kept relative to that display so it
/// survives resolution and scale changes.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Position {
    /// The display's name, as Windows reports it (\\.\DISPLAY1).
    pub monitor: String,
    /// The pill's center, as a fraction of the display's width.
    pub x: f64,
    /// Distance from the display's top edge, in logical pixels.
    pub y: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            open_on: "hover".into(),
            idle_animation: true,
            idle_text: "time".into(),
            idle_custom: String::new(),
            theme: "glass".into(),
            autostart: false,
            modules: Modules::default(),
            pinned_apps: None,
            palette_hotkey: "Ctrl+K".into(),
            position: None,
            cleanup: Cleanup::default(),
            mail: Mail::default(),
            calendar: Calendar::default(),
            dictation: Dictation::default(),
            meeting: Meeting::default(),
        }
    }
}

pub struct SettingsState(RwLock<Settings>);

/// Held from reading to saving, so two changes at once (a mail account
/// signing in while a switch is flipped) do not undo each other.
static CHANGING: Mutex<()> = Mutex::new(());

fn path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("settings.json"))
}

pub fn setup(app: &AppHandle) {
    let mut s: Settings = path(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    s.autostart = autostart::enabled();
    app.manage(SettingsState(RwLock::new(s.clone())));
    publish(app, "settings://state", &s);
}

pub fn get(app: &AppHandle) -> Settings {
    app.state::<SettingsState>().0.read().map(|s| s.clone()).unwrap_or_default()
}

/// Whether a module is on. Cheap enough to call from a polling loop.
pub fn enabled(app: &AppHandle, pick: fn(&Modules) -> bool) -> bool {
    app.try_state::<SettingsState>()
        .and_then(|s| s.0.read().ok().map(|s| pick(&s.modules)))
        .unwrap_or(true)
}

/// Merge a partial settings object from the UI, save and publish the result.
#[tauri::command]
pub fn set_settings(app: AppHandle, state: State<SettingsState>, patch: Value) -> Result<(), String> {
    let changing = CHANGING.lock();
    let current = get(&app);
    let mut merged = serde_json::to_value(&current).map_err(|e| e.to_string())?;
    merge(&mut merged, patch);
    let mut next: Settings = serde_json::from_value(merged.clone()).map_err(|e| e.to_string())?;
    // Accounts come and go only through signing in and removing.
    next.mail.accounts = current.mail.accounts.clone();
    next.mail.client_id = current.mail.client_id.clone();
    // The UI cannot take an entry out of a map; it asks for "neutral".
    next.dictation.tones.retain(|_, t| matches!(t.tone.as_str(), "casual" | "formal"));
    // `autostart` is skipped when reading, so take it from the merged value.
    next.autostart = merged["autostart"].as_bool().unwrap_or(current.autostart);

    if next.autostart != current.autostart {
        autostart::set(next.autostart).map_err(|e| e.to_string())?;
        next.autostart = autostart::enabled();
    }
    store(&app, &state, &next);
    drop(changing);
    // Turning clipboard history off also forgets what it had recorded.
    if current.modules.clipboard && !next.modules.clipboard {
        crate::sources::clipboard::clear();
    }
    if current.position != next.position {
        crate::island::reposition(&app);
    }
    if current.modules.dictation != next.modules.dictation {
        crate::dictation::switched(&app, next.modules.dictation);
        // Transcripts of calls wait while it is off.
        if next.modules.dictation {
            let app = app.clone();
            crate::spawn("meeting-left", move || crate::meeting::finish_left(&app));
        }
    }
    if current.palette_hotkey != next.palette_hotkey
        || current.dictation != next.dictation
        || current.meeting != next.meeting
        || current.modules.dictation != next.modules.dictation
    {
        crate::hotkey::refresh();
    }
    Ok(())
}

/// Save, keep and publish a full settings value.
fn store(app: &AppHandle, state: &SettingsState, next: &Settings) {
    if let Some(p) = path(app) {
        if let Some(dir) = p.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(p, serde_json::to_string_pretty(next).unwrap_or_default());
    }
    if let Ok(mut s) = state.0.write() {
        *s = next.clone();
    }
    publish(app, "settings://state", next);
}

/// Change settings from Rust, then save and publish them if they differ.
pub fn update(app: &AppHandle, change: impl FnOnce(&mut Settings)) {
    let _changing = CHANGING.lock();
    let current = get(app);
    let mut next = current.clone();
    change(&mut next);
    if next != current {
        store(app, &app.state::<SettingsState>(), &next);
    }
}

/// Note when the automatic clean last ran.
pub fn set_last_auto(app: &AppHandle, at: u64) {
    update(app, |s| s.cleanup.last_auto = Some(at));
}

/// Remember where the island was dropped, or forget it (None).
pub fn set_position(app: &AppHandle, position: Option<Position>) {
    update(app, |s| s.position = position);
}

fn merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                merge(b.entry(k).or_insert(Value::Null), v);
            }
        }
        (b, p) => *b = p,
    }
}

/// Start with Windows, through the current user's Run key. No installer
/// step or admin rights needed.
mod autostart {
    use windows::{
        core::{w, PCWSTR},
        Win32::System::Registry::{
            RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
            HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ,
        },
    };

    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const NAME: PCWSTR = w!("Notch");

    /// The command line this copy of Notch registers.
    fn command() -> std::io::Result<String> {
        Ok(format!("\"{}\"", std::env::current_exe()?.display()))
    }

    fn read() -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
            .ok()
            .ok()?;
        }
        let len = (size as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    /// On only when the Run entry starts this executable, so another
    /// program's entry of the same name is never reported or removed.
    pub fn enabled() -> bool {
        match (read(), command()) {
            (Some(v), Ok(c)) => v.eq_ignore_ascii_case(&c),
            _ => false,
        }
    }

    pub fn set(on: bool) -> std::io::Result<()> {
        let mut key = HKEY::default();
        unsafe {
            RegOpenKeyExW(HKEY_CURRENT_USER, RUN, None, KEY_SET_VALUE, &mut key)
                .ok()
                .map_err(std::io::Error::other)?;
            let result = if on {
                let value = command()?;
                let wide: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
                let bytes = std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2);
                RegSetValueExW(key, NAME, None, REG_SZ, Some(bytes))
            } else if enabled() {
                RegDeleteValueW(key, NAME)
            } else {
                windows::Win32::Foundation::ERROR_SUCCESS
            };
            let _ = RegCloseKey(key);
            result.ok().map_err(std::io::Error::other)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A settings file from before dictation leaves it off, and keeps the rest.
    #[test]
    fn dictation_is_off_until_asked_for() {
        let old = r#"{ "paletteHotkey": "Alt+K", "modules": { "timer": false } }"#;
        let s: Settings = serde_json::from_str(old).unwrap();
        assert!(!s.modules.dictation && !s.dictation.learn && !s.meeting.told);
        assert_eq!(s.dictation.hotkey, "Ctrl+Shift+Space");
        assert!(!s.meeting.keep_sound && s.meeting.mark_hotkey == "Ctrl+Alt+M");
        // Nothing is recorded, and no mail is read, without having been asked.
        assert!(s.meeting.auto == "ask" && s.meeting.never.is_empty() && !s.mail.plan && s.mail.pictures);
        assert!(s.calendar.on && s.calendar.remind == 10);
        assert!(s.dictation.cleanup && s.dictation.snippets && s.dictation.tones.is_empty());
        assert_eq!(s.palette_hotkey, "Alt+K");
        assert!(!s.modules.timer && s.modules.mail);
    }
}
