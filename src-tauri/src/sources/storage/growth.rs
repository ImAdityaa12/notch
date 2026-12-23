//! Growth watch (PLAN.md section 13e): the size of each large folder is
//! saved at every daily pass. A folder no rule names that grows fast is
//! reported with its path, and never deleted.

use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::fsops::{data_dir, is_link, key, measure, within};

/// Folders smaller than this are not kept in the history.
const LARGE: u64 = 1 << 30;
/// Report growth past this within the window.
const FAST: u64 = 10 * (1 << 30);
const WINDOW_MS: u64 = 7 * 86_400_000;
/// Samples kept per folder.
const KEEP: usize = 10;

#[derive(Serialize, Deserialize, Default)]
struct History {
    /// Folder path to (time in ms, bytes), oldest first.
    folders: BTreeMap<String, Vec<(u64, u64)>>,
    last_ms: u64,
}

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Growth {
    pub path: String,
    pub size: u64,
    pub grew: u64,
    pub days: u64,
}

fn file() -> Option<PathBuf> {
    data_dir().map(|d| d.join("storage-history.json"))
}

fn load() -> History {
    file()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Whether a day has passed since the last pass.
pub fn due() -> bool {
    now_ms().saturating_sub(load().last_ms) > 86_400_000
}

/// The folders watched: everything one level inside the app data folders
/// and the user folder. Cleanup targets (`named`) and folders that hold
/// one are left out: their growth is a cache's, which a rule handles.
fn candidates(named: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for var in ["LOCALAPPDATA", "APPDATA", "PROGRAMDATA", "USERPROFILE"] {
        let Ok(root) = env::var(var) else { continue };
        let Ok(entries) = fs::read_dir(&root) else { continue };
        for e in entries.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if !m.is_dir() || is_link(&m) {
                continue;
            }
            let p = e.path();
            let k = key(&p);
            let name = e.file_name().to_string_lossy().to_lowercase();
            if var == "USERPROFILE" && name == "appdata" {
                continue;
            }
            if named.iter().any(|n| within(n, &k) || within(&k, n)) {
                continue;
            }
            out.push(p);
        }
    }
    out
}

/// Measure, save and report. Slow (it reads every file under the app data
/// folders), so it runs once a day on a background thread.
pub fn pass(named: &[String], stop: &AtomicBool) -> Vec<Growth> {
    let mut h = load();
    let now = now_ms();
    for dir in candidates(named) {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return report(&h, named);
        }
        let size = measure(&dir, None, stop);
        let k = dir.to_string_lossy().into_owned();
        if size < LARGE && !h.folders.contains_key(&k) {
            continue;
        }
        let samples = h.folders.entry(k).or_default();
        samples.push((now, size));
        if samples.len() > KEEP {
            samples.remove(0);
        }
    }
    h.folders.retain(|_, s| s.last().is_some_and(|(t, _)| now.saturating_sub(*t) < 4 * WINDOW_MS));
    h.last_ms = now;
    if let Some(p) = file() {
        if let Some(d) = p.parent() {
            let _ = fs::create_dir_all(d);
        }
        let _ = fs::write(p, serde_json::to_string(&h).unwrap_or_default());
    }
    report(&h, named)
}

/// Fast growers from the saved history, without measuring.
pub fn known(named: &[String]) -> Vec<Growth> {
    report(&load(), named)
}

fn report(h: &History, named: &[String]) -> Vec<Growth> {
    let now = now_ms();
    let mut out: Vec<Growth> = h
        .folders
        .iter()
        .filter(|(path, _)| {
            let k = key(Path::new(path));
            !named.iter().any(|n| within(n, &k) || within(&k, n))
        })
        .filter_map(|(path, s)| {
            let &(t_last, last) = s.last()?;
            // The oldest sample still inside the window, at least half a
            // day before the newest.
            let &(t0, first) = s
                .iter()
                .find(|(t, _)| t_last.saturating_sub(*t) <= WINDOW_MS && t_last.saturating_sub(*t) >= 43_200_000)?;
            let grew = last.saturating_sub(first);
            (grew >= FAST && now.saturating_sub(t_last) < WINDOW_MS).then(|| Growth {
                path: path.clone(),
                size: last,
                grew,
                days: (t_last - t0).div_ceil(86_400_000).max(1),
            })
        })
        .collect();
    out.sort_by(|a, b| b.grew.cmp(&a.grew));
    out
}
