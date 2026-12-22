//! Downloads in progress, from the partial files browsers write into the
//! Downloads folder (`.crdownload` for Chrome and Edge, `.part` for Firefox).
//! Browsers do not say how big the file will be, so the island shows bytes
//! received and speed, not a percentage. When a partial file turns into the
//! finished one, a `downloads://done` event carries its path.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::{bus::publish, settings};

const PARTIAL: [&str; 5] = ["crdownload", "part", "partial", "download", "opdownload"];
/// A partial file nobody has written to for this long is a leftover.
const STALE: Duration = Duration::from_secs(60);

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Download {
    id: String,
    name: String,
    bytes: u64,
    /// Bytes per second, averaged over the last few seconds.
    speed: f64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Done {
    name: String,
    path: String,
    bytes: u64,
}

struct Tracked {
    bytes: u64,
    speed: f64,
    seen: Instant,
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    crate::spawn("downloads", move || {
        let Some(dir) = downloads_dir() else { return };
        let mut tracked: HashMap<PathBuf, Tracked> = HashMap::new();
        let mut last: Vec<Download> = Vec::new();
        let mut first = true;
        loop {
            let on = settings::enabled(&app, |m| m.downloads);
            let now = scan(&dir, on);

            // Partial files that went away: finished if the real file is there.
            let gone: Vec<PathBuf> =
                tracked.keys().filter(|p| !now.contains_key(*p)).cloned().collect();
            for p in gone {
                let t = tracked.remove(&p).unwrap();
                if let Some(done) = finished(&dir, &p, t.seen) {
                    let _ = app.emit("downloads://done", &done);
                }
            }

            for (path, bytes) in &now {
                let t = tracked.entry(path.clone()).or_insert(Tracked {
                    bytes: *bytes,
                    speed: 0.0,
                    seen: Instant::now(),
                });
                let elapsed = t.seen.elapsed().as_secs_f64().max(0.001);
                let instant = bytes.saturating_sub(t.bytes) as f64 / elapsed;
                t.speed = if t.speed == 0.0 { instant } else { t.speed * 0.6 + instant * 0.4 };
                t.bytes = *bytes;
                t.seen = Instant::now();
            }

            let mut list: Vec<Download> = tracked
                .iter()
                .map(|(p, t)| Download {
                    id: p.to_string_lossy().into_owned(),
                    name: display_name(p),
                    bytes: t.bytes,
                    speed: t.speed.round(),
                })
                .collect();
            list.sort_by(|a, b| a.id.cmp(&b.id));
            if first || list != last {
                publish(&app, "downloads://state", &list);
                last = list;
                first = false;
            }

            let wait = if tracked.is_empty() { 2000 } else { 1000 };
            thread::sleep(Duration::from_millis(wait));
        }
    });
}

fn is_partial(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| PARTIAL.contains(&e.to_ascii_lowercase().as_str()))
}

/// Partial files being written right now, with their sizes.
fn scan(dir: &Path, on: bool) -> HashMap<PathBuf, u64> {
    let mut out = HashMap::new();
    if !on {
        return out;
    }
    let Ok(entries) = fs::read_dir(dir) else { return out };
    for e in entries.flatten() {
        let path = e.path();
        if !is_partial(&path) {
            continue;
        }
        // Not `e.metadata()`: on Windows that is the directory listing's
        // copy, which keeps the old size while a browser has the file open.
        let Ok(meta) = fs::metadata(&path) else { continue };
        let fresh = meta
            .modified()
            .ok()
            .and_then(|m| SystemTime::now().duration_since(m).ok())
            .is_none_or(|age| age < STALE);
        if meta.is_file() && fresh {
            out.insert(path, meta.len());
        }
    }
    out
}

/// "report.pdf" from "report.pdf.crdownload". Chrome names a download
/// "Unconfirmed 123456.crdownload" before it knows the real name.
fn display_name(p: &Path) -> String {
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if stem.starts_with("Unconfirmed ") || stem.starts_with(".com.google.Chrome") {
        "Download".into()
    } else {
        stem
    }
}

/// The finished file for a partial one that went away, if there is one.
fn finished(dir: &Path, partial: &Path, last_seen: Instant) -> Option<Done> {
    let direct = partial.with_extension("");
    let path = if direct.is_file() && !is_partial(&direct) {
        direct
    } else {
        // The name was not known while downloading: take the newest file
        // written since the partial was last seen.
        let since = SystemTime::now().checked_sub(last_seen.elapsed() + Duration::from_secs(3))?;
        fs::read_dir(dir)
            .ok()?
            .flatten()
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                let t = m.modified().ok()?;
                (m.is_file() && t >= since && !is_partial(&e.path())).then(|| (t, e.path()))
            })
            .max_by_key(|(t, _)| *t)?
            .1
    };
    let bytes = fs::metadata(&path).ok()?.len();
    if bytes == 0 {
        return None;
    }
    Some(Done {
        name: path.file_name()?.to_string_lossy().into_owned(),
        path: path.to_string_lossy().into_owned(),
        bytes,
    })
}

fn downloads_dir() -> Option<PathBuf> {
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT},
    };
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}
