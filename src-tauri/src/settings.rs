//! User settings, kept as JSON in the app's config folder. Sources read them
//! through `enabled`, so a module that is switched off stops collecting data
//! (clipboard history most of all), not just stops showing it.

use std::{collections::BTreeMap, fs, path::PathBuf, sync::RwLock};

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
        }
    }
}

pub struct SettingsState(RwLock<Settings>);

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
    let current = get(&app);
    let mut merged = serde_json::to_value(&current).map_err(|e| e.to_string())?;
    merge(&mut merged, patch);
    let mut next: Settings = serde_json::from_value(merged.clone()).map_err(|e| e.to_string())?;
    // `autostart` is skipped when reading, so take it from the merged value.
    next.autostart = merged["autostart"].as_bool().unwrap_or(current.autostart);

    if next.autostart != current.autostart {
        autostart::set(next.autostart).map_err(|e| e.to_string())?;
        next.autostart = autostart::enabled();
    }
    store(&app, &state, &next);
    // Turning clipboard history off also forgets what it had recorded.
    if current.modules.clipboard && !next.modules.clipboard {
        crate::sources::clipboard::clear();
    }
    if current.position != next.position {
        crate::island::reposition(&app);
    }
    if current.palette_hotkey != next.palette_hotkey {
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

/// Note when the automatic clean last ran.
pub fn set_last_auto(app: &AppHandle, at: u64) {
    let mut next = get(app);
    next.cleanup.last_auto = Some(at);
    store(app, &app.state::<SettingsState>(), &next);
}

/// Remember where the island was dropped, or forget it (None).
pub fn set_position(app: &AppHandle, position: Option<Position>) {
    let mut next = get(app);
    if next.position == position {
        return;
    }
    next.position = position;
    store(app, &app.state::<SettingsState>(), &next);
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
