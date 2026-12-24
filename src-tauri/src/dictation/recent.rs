//! The last dictations (PLAN.md section 14d), to copy again, put right or
//! remove in the island. In memory only: they are gone when Notch closes or
//! dictation is turned off, and never logged.

use std::{
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use tauri::AppHandle;

use crate::{bus::publish, settings, sources::clipboard};

const MOST: usize = 20;
/// Five minutes of speech are about 5,000 letters.
const LONGEST: usize = 10_000;

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: u32,
    text: String,
    at_ms: u64,
}

struct Recent {
    /// Newest first.
    all: Vec<Entry>,
    /// The number of the newest one.
    last: u32,
}

impl Recent {
    const fn new() -> Self {
        Self { all: Vec::new(), last: 0 }
    }

    fn add(&mut self, text: &str, at_ms: u64) {
        self.last += 1;
        self.all.insert(0, Entry { id: self.last, text: text.to_string(), at_ms });
        self.all.truncate(MOST);
    }

    /// Change one, and give back what it was. None when nothing changed.
    fn edit(&mut self, id: u32, text: &str) -> Option<String> {
        if text.is_empty() || text.chars().count() > LONGEST {
            return None;
        }
        let entry = self.all.iter_mut().find(|e| e.id == id && e.text != text)?;
        Some(std::mem::replace(&mut entry.text, text.to_string()))
    }
}

static RECENT: Mutex<Recent> = Mutex::new(Recent::new());

fn recent() -> MutexGuard<'static, Recent> {
    RECENT.lock().unwrap_or_else(|e| e.into_inner())
}

fn tell(app: &AppHandle, recent: &Recent) {
    publish(app, "dictation://recent", &recent.all);
}

pub fn add(app: &AppHandle, text: &str) {
    let mut recent = recent();
    // Asked while holding the lock, so that turning dictation off in this
    // moment still forgets everything.
    if !settings::enabled(app, |m| m.dictation) {
        return;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    recent.add(text, now);
    tell(app, &recent);
}

pub fn clear(app: &AppHandle) {
    let mut recent = recent();
    recent.all.clear();
    tell(app, &recent);
}

/// Change one, and give back what it was.
pub fn edit(app: &AppHandle, id: u32, text: &str) -> Option<String> {
    let mut recent = recent();
    let old = recent.edit(id, text)?;
    tell(app, &recent);
    Some(old)
}

#[tauri::command]
pub fn recent_copy(id: u32) {
    let text = recent().all.iter().find(|e| e.id == id).map(|e| e.text.clone());
    if let Some(text) = text {
        clipboard::copy_text(text);
    }
}

#[tauri::command]
pub fn recent_delete(app: AppHandle, id: u32) {
    let mut recent = recent();
    recent.all.retain(|e| e.id != id);
    tell(&app, &recent);
}

#[tauri::command]
pub fn recent_clear(app: AppHandle) {
    clear(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_twenty() {
        let mut r = Recent::new();
        for i in 0..25 {
            r.add(&format!("number {i}"), i);
        }
        assert_eq!(r.all.len(), MOST);
        assert_eq!((r.all[0].text.as_str(), r.all[19].text.as_str()), ("number 24", "number 5"));
        // A number is never used twice, also after a clear.
        let newest = r.all[0].id;
        r.all.clear();
        r.add("again", 0);
        assert!(r.all[0].id > newest);
    }

    #[test]
    fn an_edit_gives_back_what_it_was() {
        let mut r = Recent::new();
        r.add("Ask clothe.", 1);
        r.add("Another one.", 2);
        let id = r.all[1].id;
        assert_eq!(r.edit(id, "Ask Claude.").as_deref(), Some("Ask clothe."));
        assert_eq!((r.all[1].text.as_str(), r.all[1].at_ms), ("Ask Claude.", 1));
        assert_eq!(r.edit(id, "Ask Claude."), None);
        assert_eq!(r.edit(id, ""), None);
        assert_eq!(r.edit(id, &"x".repeat(LONGEST + 1)), None);
        assert_eq!(r.edit(99, "Gone"), None);
        assert_eq!(r.all[0].text, "Another one.");
    }
}
