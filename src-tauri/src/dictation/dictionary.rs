//! The words Notch remembers (PLAN.md section 14d): what the speech model
//! writes, and what the person wants instead. Kept in `dictionary.json` in the
//! app's config folder, and never sent anywhere.
//!
//! A remembered word is an exact, whole-word replacement. Handing the words to
//! the speech model as hints was measured, and did not help the Hinglish model.

use std::{
    fs,
    path::PathBuf,
    sync::{Mutex, MutexGuard},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::bus::publish;

/// Plenty for a person, and still quick to go through.
const MOST: usize = 1000;
/// A phrase the model breaks a word into: "use effect" for "useEffect".
pub const LONGEST: usize = 3;
/// In letters. The same as for a correction (learn.rs).
const LONGEST_WORD: usize = 60;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub word: String,
    /// What the model writes for it, in lower case.
    #[serde(default)]
    pub sounds_like: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Dictionary {
    pub words: Vec<Entry>,
    /// Suggestions the person turned down, as heard and written.
    pub ignored: Vec<(String, String)>,
}

/// A word as it stands in a text: the word itself, and what is around it.
struct Token<'a> {
    before: &'a str,
    core: &'a str,
    after: &'a str,
}

/// Take a word apart: `("Claude's,` is `("`, `Claude` and `'s,`.
fn token(word: &str) -> Token<'_> {
    let start = word.find(char::is_alphanumeric).unwrap_or(word.len());
    // Vowel signs of Devanagari are not alphanumeric, and belong to the word.
    let end = word
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_alphanumeric() || ('\u{900}'..='\u{963}').contains(c))
        .map_or(start, |(i, c)| i + c.len_utf8())
        .max(start);
    let core = &word[start..end];
    let cut = ["'s", "\u{2019}s"].iter().find_map(|s| core.strip_suffix(s)).map_or(core.len(), str::len);
    Token { before: &word[..start], core: &core[..cut], after: &word[start + cut..] }
}

/// The word without the marks around it.
pub fn core(word: &str) -> &str {
    token(word).core
}

/// `word` as the first of a sentence, unless its letters are its own.
fn capital(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(c) if !word.chars().any(char::is_uppercase) => c.to_uppercase().chain(chars).collect(),
        _ => word.to_string(),
    }
}

impl Dictionary {
    /// The text with every remembered word put right.
    pub fn fix(&self, text: &str) -> String {
        if self.words.is_empty() {
            return text.to_string();
        }
        let words: Vec<&str> = text.split(' ').collect();
        let mut out: Vec<String> = Vec::with_capacity(words.len());
        let mut at = 0;
        'next: while at < words.len() {
            // The longest phrase first.
            for n in (1..=LONGEST.min(words.len() - at)).rev() {
                let tokens: Vec<Token> = words[at..at + n].iter().map(|w| token(w)).collect();
                // A comma or a full stop inside ends the phrase.
                let whole = tokens.iter().enumerate().all(|(i, t)| {
                    !t.core.is_empty() && (i == 0 || t.before.is_empty()) && (i + 1 == n || t.after.is_empty())
                });
                if !whole {
                    continue;
                }
                let heard = tokens.iter().map(|t| t.core).collect::<Vec<_>>().join(" ");
                let Some(word) = self.meant(&heard) else { continue };
                let word = if heard.starts_with(char::is_uppercase) { capital(word) } else { word.to_string() };
                out.push(format!("{}{word}{}", tokens[0].before, tokens[n - 1].after));
                at += n;
                continue 'next;
            }
            out.push(words[at].to_string());
            at += 1;
        }
        out.join(" ")
    }

    /// The remembered word for what the model wrote.
    fn meant(&self, heard: &str) -> Option<&str> {
        let heard = heard.to_lowercase();
        self.words.iter().find(|e| e.sounds_like.contains(&heard)).map(|e| e.word.as_str())
    }

    pub fn remember(&mut self, heard: &str, word: &str) {
        let heard = heard.to_lowercase();
        // One meaning each: the newest wins.
        for e in &mut self.words {
            e.sounds_like.retain(|s| *s != heard);
        }
        // Correcting a remembered word moves what it stood for along.
        let mut sounds = vec![heard.clone()];
        self.words.retain_mut(|e| {
            let corrected = e.word.to_lowercase() == heard && e.word != word;
            if corrected {
                sounds.append(&mut e.sounds_like);
            }
            !corrected && !e.sounds_like.is_empty()
        });
        self.ignored.retain(|(h, w)| !(*h == heard && w == word));
        match self.words.iter_mut().find(|e| e.word == word) {
            Some(e) => e.sounds_like.append(&mut sounds),
            None => self.words.insert(0, Entry { word: word.to_string(), sounds_like: sounds }),
        }
        self.words.truncate(MOST);
    }

    /// Add a word by hand, or change the one written `old`. With no `sounds`,
    /// the word itself in lower case stands for it, which puts its capitals
    /// right. The error is for the person.
    pub fn save(&mut self, old: Option<&str>, word: &str, sounds: &[String]) -> Result<(), &'static str> {
        let line = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
        // What `fix` can find: a few words with no marks around them.
        let can_be_heard = |s: &str| s.split(' ').count() <= LONGEST && s.split(' ').all(|w| !w.is_empty() && core(w) == w);
        let word = line(word);
        if word.is_empty() {
            return Err("empty");
        }
        if word.chars().count() > LONGEST_WORD {
            return Err("long");
        }
        let mut heard: Vec<String> = Vec::new();
        for sound in sounds.iter().map(|s| line(s).to_lowercase()).filter(|s| !s.is_empty() && *s != word) {
            if !can_be_heard(&sound) || sound.chars().count() > LONGEST_WORD {
                return Err("sound");
            }
            if !heard.contains(&sound) {
                heard.push(sound);
            }
        }
        if heard.is_empty() {
            let lower = word.to_lowercase();
            if lower == word || !can_be_heard(&lower) {
                return Err("silent");
            }
            heard.push(lower);
        }
        let at = old.and_then(|old| self.words.iter().position(|e| e.word == old));
        let taken = |e: &Entry| e.word == word || e.sounds_like.iter().any(|s| heard.contains(s));
        if self.words.iter().enumerate().any(|(i, e)| Some(i) != at && taken(e)) {
            return Err("taken");
        }
        if at.is_none() && self.words.len() >= MOST {
            return Err("many");
        }
        self.ignored.retain(|(h, w)| !(*w == word && heard.contains(h)));
        let entry = Entry { word, sounds_like: heard };
        match at {
            Some(i) => self.words[i] = entry,
            None => self.words.insert(0, entry),
        }
        Ok(())
    }

    pub fn ignore(&mut self, heard: &str, word: &str) {
        let pair = (heard.to_lowercase(), word.to_string());
        if !self.ignored.contains(&pair) {
            self.ignored.insert(0, pair);
            self.ignored.truncate(MOST);
        }
    }

    /// The person changed a remembered word back to what was heard: it was
    /// right this time, so the rule goes. False when there is no such rule.
    pub fn take_back(&mut self, written: &str, back: &str) -> bool {
        let back = back.to_lowercase();
        let Some(e) = self.words.iter_mut().find(|e| e.word.eq_ignore_ascii_case(written)) else { return false };
        let before = e.sounds_like.len();
        e.sounds_like.retain(|s| *s != back);
        let gone = e.sounds_like.len() < before;
        self.words.retain(|e| !e.sounds_like.is_empty());
        gone
    }

    /// Nothing to ask about: already so, or turned down.
    pub fn settled(&self, heard: &str, word: &str) -> bool {
        self.meant(heard) == Some(word) || self.ignored.iter().any(|(h, w)| *h == heard.to_lowercase() && w == word)
    }
}

/* ---------- On disk ---------- */

static WORDS: Mutex<Option<Dictionary>> = Mutex::new(None);

fn path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("dictionary.json"))
}

fn words(app: &AppHandle) -> MutexGuard<'static, Option<Dictionary>> {
    let mut words = WORDS.lock().unwrap_or_else(|e| e.into_inner());
    if words.is_none() {
        let text = path(app).and_then(|p| fs::read_to_string(p).ok());
        *words = Some(match text.as_deref().map(serde_json::from_str) {
            Some(Ok(d)) => d,
            Some(Err(_)) => {
                // Damaged: start over, but do not write over what is there.
                if let Some(p) = path(app) {
                    let _ = fs::rename(&p, p.with_extension("damaged.json"));
                }
                Dictionary::default()
            }
            None => Dictionary::default(),
        });
    }
    words
}

pub fn read<T>(app: &AppHandle, look: impl FnOnce(&Dictionary) -> T) -> T {
    look(words(app).get_or_insert_default())
}

/// Change the dictionary, save it and show it in settings.
pub fn change<T>(app: &AppHandle, edit: impl FnOnce(&mut Dictionary) -> T) -> T {
    let mut words = words(app);
    let dictionary = words.get_or_insert_default();
    let result = edit(dictionary);
    if let (Some(p), Ok(text)) = (path(app), serde_json::to_string_pretty(dictionary)) {
        // Whole or not at all, should the PC stop in the middle.
        let new = p.with_extension("new.json");
        if let Some(folder) = p.parent() {
            let _ = fs::create_dir_all(folder);
        }
        if fs::write(&new, text).is_ok() {
            let _ = fs::rename(&new, &p);
        }
    }
    publish(app, "dictation://words", &dictionary.words);
    result
}

pub fn tell(app: &AppHandle) {
    read(app, |d| publish(app, "dictation://words", &d.words));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dictionary(pairs: &[(&str, &str)]) -> Dictionary {
        let mut d = Dictionary::default();
        for (heard, word) in pairs {
            d.remember(heard, word);
        }
        d
    }

    #[test]
    fn puts_remembered_words_right() {
        let d = dictionary(&[("clothe", "Claude"), ("use effect", "useEffect"), ("post-grace", "Postgres"), ("nahin", "nahi")]);
        assert_eq!(d.fix("Ask clothe to write it."), "Ask Claude to write it.");
        assert_eq!(d.fix("(Clothe's idea, clothe!)"), "(Claude's idea, Claude!)");
        assert_eq!(d.fix("The use effect hook on post-grace."), "The useEffect hook on Postgres.");
        // A lower case word still starts a sentence with a capital.
        assert_eq!(d.fix("Nahin, abhi nahin."), "Nahi, abhi nahi.");
    }

    #[test]
    fn leaves_the_rest_alone() {
        let d = dictionary(&[("clothe", "Claude"), ("use effect", "useEffect"), ("there", "their")]);
        for text in ["Clothes and clothed", "of use. Effect", "use the effect", "theremin", "", "  two  spaces "] {
            assert_eq!(d.fix(text), text);
        }
        assert_eq!(dictionary(&[("कल", "Kal")]).fix("कल, मिलते हैं"), "Kal, मिलते हैं");
    }

    #[test]
    fn one_meaning_each() {
        let mut d = dictionary(&[("cloud", "Claude"), ("clothe", "Claude"), ("cloud", "Cloud9")]);
        assert_eq!(d.fix("cloud clothe"), "Cloud9 Claude");
        // Correcting the remembered word itself takes its sounds along.
        d.remember("Claude", "Klaud");
        assert_eq!(d.fix("clothe Claude"), "Klaud Klaud");
        assert_eq!(d.words.len(), 2);
    }

    #[test]
    fn a_rule_can_be_taken_back() {
        let mut d = dictionary(&[("cloud", "Claude"), ("clothe", "Claude")]);
        assert!(!d.take_back("Claude", "Klaus"));
        assert!(d.take_back("Claude", "cloud"));
        assert_eq!(d.fix("cloud clothe"), "cloud Claude");
        assert!(d.take_back("Claude", "clothe"));
        assert!(d.words.is_empty());
    }

    #[test]
    fn does_not_ask_twice() {
        let mut d = dictionary(&[("clothe", "Claude")]);
        d.ignore("Jivan", "JSON");
        assert!(d.settled("Clothe", "Claude") && d.settled("jivan", "JSON"));
        assert!(!d.settled("jivan", "Jeevan"));
        d.remember("jivan", "JSON");
        assert!(d.ignored.is_empty());
    }

    #[test]
    fn words_added_by_hand() {
        let mut d = Dictionary::default();
        let list = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(d.save(None, " Claude ", &list(&["Clothe", " clod ", "", "clothe"])), Ok(()));
        assert_eq!(d.words, [Entry { word: "Claude".into(), sounds_like: list(&["clothe", "clod"]) }]);
        // Only its capitals.
        assert_eq!(d.save(None, "TypeScript", &[]), Ok(()));
        assert_eq!(d.fix("typescript, and Clod."), "TypeScript, and Claude.");
        // A mark in the word is fine, as long as something can stand for it.
        assert_eq!(d.save(None, "C++", &list(&["see plus plus"])), Ok(()));
        assert_eq!(d.fix("I like see plus plus."), "I like C++.");

        assert_eq!(d.save(None, "  ", &list(&["x"])), Err("empty"));
        assert_eq!(d.save(None, &"x".repeat(61), &[]), Err("long"));
        assert_eq!(d.save(None, "nahi", &[]), Err("silent"));
        assert_eq!(d.save(None, "nahi", &list(&["nahi"])), Err("silent"));
        assert_eq!(d.save(None, "C#", &[]), Err("silent"));
        assert_eq!(d.save(None, "C", &list(&["c++"])), Err("sound"));
        assert_eq!(d.save(None, "Long", &list(&["one two three four"])), Err("sound"));
        assert_eq!(d.save(None, "Claude", &list(&["klod"])), Err("taken"));
        assert_eq!(d.save(None, "Klaus", &list(&["clod"])), Err("taken"));
        assert_eq!(d.words.len(), 3);
    }

    #[test]
    fn a_word_can_be_changed() {
        let mut d = dictionary(&[("toriy", "Tauri"), ("clothe", "Clawd")]);
        d.ignore("clod", "Claude");
        assert_eq!(d.save(Some("Clawd"), "Claude", &["clothe".into(), "clod".into()]), Ok(()));
        assert_eq!(d.fix("clothe clod toriy"), "Claude Claude Tauri");
        assert!(d.ignored.is_empty());
        assert_eq!(d.words.iter().map(|e| e.word.as_str()).collect::<Vec<_>>(), ["Claude", "Tauri"]);
    }

    #[test]
    fn the_file_can_be_read_back() {
        let d = dictionary(&[("clothe", "Claude")]);
        let text = serde_json::to_string(&d).unwrap();
        assert!(text.contains("\"soundsLike\":[\"clothe\"]"));
        assert_eq!(serde_json::from_str::<Dictionary>(&text).unwrap(), d);
        assert_eq!(serde_json::from_str::<Dictionary>("{}").unwrap(), Dictionary::default());
    }
}
