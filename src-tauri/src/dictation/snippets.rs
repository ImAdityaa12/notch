//! Snippets (PLAN.md section 15): say a name, such as "my address", and the
//! text behind it is pasted exactly as it was written. No model is asked.
//! Kept in `snippets.json` in the app's config folder, and never sent anywhere.

use std::{
    fs,
    path::PathBuf,
    sync::{Mutex, MutexGuard},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::bus::publish;

const MOST: usize = 200;
const LONGEST_NAME: usize = 60;
const LONGEST_TEXT: usize = 10_000;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Snippet {
    pub name: String,
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Snippets {
    pub all: Vec<Snippet>,
}

/// What two names are compared by. The speech model may write "e-mail",
/// "Email." or "e mail" for the same word.
fn sound(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric() || ('\u{900}'..='\u{963}').contains(c))
        .flat_map(char::to_lowercase)
        .collect()
}

impl Snippets {
    /// The snippet with this name, when nothing else was said.
    pub fn find(&self, said: &str) -> Option<&str> {
        let said = sound(said);
        self.all.iter().find(|s| !said.is_empty() && sound(&s.name) == said).map(|s| s.text.as_str())
    }

    /// Add one, or change the one called `old`. The error is for the person.
    pub fn save(&mut self, old: Option<&str>, name: &str, text: &str) -> Result<(), &'static str> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if sound(&name).is_empty() || text.trim().is_empty() {
            return Err("empty");
        }
        if name.chars().count() > LONGEST_NAME || text.chars().count() > LONGEST_TEXT {
            return Err("long");
        }
        let at = old.and_then(|old| self.all.iter().position(|s| s.name == old));
        if self.all.iter().enumerate().any(|(i, s)| Some(i) != at && sound(&s.name) == sound(&name)) {
            return Err("taken");
        }
        let snippet = Snippet { name, text: text.to_string() };
        match at {
            Some(i) => self.all[i] = snippet,
            None if self.all.len() >= MOST => return Err("many"),
            None => self.all.insert(0, snippet),
        }
        Ok(())
    }
}

/* ---------- On disk ---------- */

static SNIPPETS: Mutex<Option<Snippets>> = Mutex::new(None);

fn path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("snippets.json"))
}

fn snippets(app: &AppHandle) -> MutexGuard<'static, Option<Snippets>> {
    let mut snippets = SNIPPETS.lock().unwrap_or_else(|e| e.into_inner());
    if snippets.is_none() {
        let text = path(app).and_then(|p| fs::read_to_string(p).ok());
        *snippets = Some(match text.as_deref().map(serde_json::from_str) {
            Some(Ok(s)) => s,
            Some(Err(_)) => {
                // Damaged: start over, but do not write over what is there.
                if let Some(p) = path(app) {
                    let _ = fs::rename(&p, p.with_extension("damaged.json"));
                }
                Snippets::default()
            }
            None => Snippets::default(),
        });
    }
    snippets
}

pub fn read<T>(app: &AppHandle, look: impl FnOnce(&Snippets) -> T) -> T {
    look(snippets(app).get_or_insert_default())
}

pub fn tell(app: &AppHandle) {
    read(app, |s| publish(app, "dictation://snippets", &s.all));
}

/// Change them, save them and show them in settings.
fn change<T>(app: &AppHandle, edit: impl FnOnce(&mut Snippets) -> T) -> T {
    let mut snippets = snippets(app);
    let all = snippets.get_or_insert_default();
    let result = edit(all);
    if let (Some(p), Ok(text)) = (path(app), serde_json::to_string_pretty(all)) {
        // Whole or not at all, should the PC stop in the middle.
        let new = p.with_extension("new.json");
        if let Some(folder) = p.parent() {
            let _ = fs::create_dir_all(folder);
        }
        if fs::write(&new, text).is_ok() {
            let _ = fs::rename(&new, &p);
        }
    }
    publish(app, "dictation://snippets", &all.all);
    result
}

/// Add a snippet, or change the one called `old`. Gives back what is wrong
/// with it: "empty", "long", "taken" or "many".
#[tauri::command]
pub fn snippet_save(app: AppHandle, old: Option<String>, name: String, text: String) -> Option<&'static str> {
    change(&app, |s| s.save(old.as_deref(), &name, &text)).err()
}

#[tauri::command]
pub fn snippet_delete(app: AppHandle, name: String) {
    change(&app, |s| s.all.retain(|x| x.name != name));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_name_alone_finds_it() {
        let mut s = Snippets::default();
        s.save(None, "my address", "221B Baker Street\nLondon").unwrap();
        s.save(None, " E-mail  sign off", "Best,\nMira").unwrap();
        for said in ["My address.", "my address", "MY ADDRESS!", "Myaddress"] {
            assert_eq!(s.find(said), Some("221B Baker Street\nLondon"), "{said}");
        }
        assert_eq!(s.find("Email sign-off."), Some("Best,\nMira"));
        assert_eq!(s.find("Send it to my address."), None);
        assert_eq!(s.find("..."), None);
        assert_eq!(s.all[0].name, "E-mail sign off");
    }

    #[test]
    fn names_are_unique_and_texts_stay_as_written() {
        let mut s = Snippets::default();
        assert_eq!(s.save(None, "one", "  1\n"), Ok(()));
        assert_eq!(s.save(None, "One!", "2"), Err("taken"));
        assert_eq!(s.save(None, "?", "2"), Err("empty"));
        assert_eq!(s.save(None, "two", " \n"), Err("empty"));
        assert_eq!(s.save(None, &"x".repeat(61), "2"), Err("long"));
        // Renamed, and its own name does not count as taken.
        assert_eq!(s.save(Some("one"), "One", "  1\n"), Ok(()));
        assert_eq!(s.all, [Snippet { name: "One".into(), text: "  1\n".into() }]);
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Snippets>(&text).unwrap(), s);
    }
}
