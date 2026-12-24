//! Noticing that the person corrected a word after a dictation (PLAN.md
//! section 14d), to offer to remember it.
//!
//! For a short while after a paste, the text box it went into is read through
//! UI Automation, the interface screen readers use. Only the dictated part is
//! kept, in memory, and it is gone when the watch ends. Password fields are
//! never read. A thread of its own does this, since a frozen app can block it.

use std::{
    thread,
    time::{Duration, Instant},
};

use tauri::AppHandle;
use windows::{
    core::{w, Interface, HSTRING},
    Win32::{
        Globalization::{ISpellChecker, ISpellCheckerFactory, SpellCheckerFactory},
        System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
        UI::Accessibility::{
            CUIAutomation8, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationValuePattern,
            UIA_TextPatternId, UIA_ValuePatternId,
        },
    },
};

use super::{
    dictionary::{self, core, LONGEST},
    paste::Target,
};

/// How long after a paste corrections are noticed.
const WATCH: Duration = Duration::from_secs(90);
/// An app that builds its text for screen readers only when asked needs this.
const APPEAR: Duration = Duration::from_secs(5);
const LOOK: Duration = Duration::from_millis(400);
/// The text has not changed for this long: the person is done with the word.
const SETTLED: Duration = Duration::from_millis(1800);
/// How long an app may take to answer.
const ANSWER_MS: u32 = 2000;
/// Longer texts are not read: it would be slow, in the app too.
const MOST_TEXT: i32 = 200_000;
/// How much text around the dictation is used to find it again.
const AROUND: usize = 40;

/// A word the person put right.
#[derive(Clone, PartialEq, Debug)]
pub struct Correction {
    pub heard: String,
    pub word: String,
    /// What was heard is a normal word too, so replacing it everywhere can be
    /// wrong. The person is told.
    pub common: bool,
}

/* ---------- Watching ---------- */

/// Watch the box the text was pasted into. `go_on` ends it early; `found` gets
/// all corrections so far, each time they change.
pub fn watch(app: &AppHandle, text: &str, target: Target, go_on: impl Fn() -> bool, mut found: impl FnMut(Vec<Correction>)) {
    let Some(reader) = Reader::new() else { return };
    let start = Instant::now();
    let (field, place) = loop {
        thread::sleep(LOOK);
        if !go_on() || !target.is_front() || start.elapsed() > APPEAR {
            return;
        }
        let Some(field) = reader.focused() else { continue };
        if let Some(place) = reader.read(&field).and_then(|all| Place::find(&all, &clean(text))) {
            break (field, place);
        }
    };

    let speller = Speller::new();
    let mut last = place.text.clone();
    let mut changed = Instant::now();
    let mut judged = last.clone();
    let mut told = Vec::new();
    loop {
        thread::sleep(LOOK);
        // Another window or box, or the text was sent: what was there last
        // is what the person meant.
        let now = (go_on() && start.elapsed() < WATCH && target.is_front() && reader.is_focused(&field))
            .then(|| reader.read(&field))
            .flatten()
            .and_then(|all| place.again(&all));
        let over = now.is_none();
        if let Some(now) = now.filter(|n| *n != last) {
            last = now;
            changed = Instant::now();
        }
        if last != judged && (over || changed.elapsed() >= SETTLED) {
            judged = last.clone();
            let list = judge(app, &place.text, &last, &speller);
            if list != told {
                told = list.clone();
                found(list);
            }
        }
        if over {
            return;
        }
    }
}

/// The corrections in a dictation that was edited in the island.
pub fn compare(app: &AppHandle, was: &str, is: &str) -> Vec<Correction> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    judge(app, &clean(was), &clean(is), &Speller::new())
}

/// The corrections worth asking about. One that undoes a remembered word
/// removes it at once.
fn judge(app: &AppHandle, was: &str, is: &str, speller: &Speller) -> Vec<Correction> {
    let mut out: Vec<Correction> = Vec::new();
    for change in changes(was, is) {
        let back = |d: &mut dictionary::Dictionary| d.take_back(&change.0, &change.1);
        if dictionary::read(app, |d| d.clone().take_back(&change.0, &change.1)) {
            dictionary::change(app, back);
            continue;
        }
        let Some(c) = correction(&change, |w| speller.knows(w)) else { continue };
        if !out.contains(&c) && !dictionary::read(app, |d| d.settled(&c.heard, &c.word)) {
            out.push(c);
        }
    }
    out
}

struct Reader(IUIAutomation2);

impl Reader {
    fn new() -> Option<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let it: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
            let _ = it.SetConnectionTimeout(ANSWER_MS);
            let _ = it.SetTransactionTimeout(ANSWER_MS);
            // Looking must not move the focus.
            let _ = it.SetAutoSetFocus(false);
            Some(Self(it))
        }
    }

    fn focused(&self) -> Option<IUIAutomationElement> {
        unsafe { self.0.GetFocusedElement().ok() }
    }

    fn is_focused(&self, field: &IUIAutomationElement) -> bool {
        self.focused().is_some_and(|f| unsafe { self.0.CompareElements(&f, field) }.is_ok_and(|same| same.as_bool()))
    }

    /// All the text of a box. None for a password, or when the app says
    /// nothing or too much.
    fn read(&self, field: &IUIAutomationElement) -> Option<String> {
        unsafe {
            // Not saying counts as a password.
            if field.CurrentIsPassword().map_or(true, |p| p.as_bool()) {
                return None;
            }
            let pattern = field.GetCurrentPattern(UIA_TextPatternId).and_then(|p| p.cast::<IUIAutomationTextPattern>());
            let text = match pattern {
                Ok(p) => p.DocumentRange().and_then(|r| r.GetText(MOST_TEXT)),
                Err(_) => field
                    .GetCurrentPattern(UIA_ValuePatternId)
                    .and_then(|p| p.cast::<IUIAutomationValuePattern>())
                    .and_then(|p| p.CurrentValue()),
            };
            let text = text.ok()?;
            (text.len() < MOST_TEXT as usize).then(|| clean(&text.to_string()))
        }
    }
}

/// The same text whatever the app puts between words.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\u{feff}' | '\u{200b}' | '\u{200d}' | '\u{fffc}'))
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect()
}

/// Where the dictated text stands among the rest.
#[derive(Debug)]
struct Place {
    before: String,
    text: String,
    after: String,
    at: usize,
}

impl Place {
    fn find(all: &str, text: &str) -> Option<Self> {
        if text.is_empty() {
            return None;
        }
        // The last one: it was pasted just now, most likely at the end.
        let at = all.rfind(text)?;
        let before = all[..at].char_indices().rev().take(AROUND).last().map_or("", |(i, _)| &all[i..at]);
        let after = &all[at + text.len()..];
        let after = after.char_indices().nth(AROUND).map_or(after, |(i, _)| &after[..i]);
        // An empty line at the end is there in some apps and comes and goes.
        let after = if after.trim().is_empty() { "" } else { after };
        Some(Self { before: before.into(), text: text.into(), after: after.into(), at })
    }

    /// The same place in the text as it is now. None when it is gone.
    fn again(&self, all: &str) -> Option<String> {
        let start = if self.before.is_empty() {
            0
        } else {
            // The nearest one, when the words before it are there twice.
            all.match_indices(&self.before).map(|(i, b)| i + b.len()).min_by_key(|i| i.abs_diff(self.at))?
        };
        let rest = &all[start..];
        let end = if self.after.is_empty() { rest.len() } else { rest.find(&self.after)? };
        let now = &rest[..end];
        // What is typed after it is not part of it.
        let most = self.text.chars().count() * 2 + 200;
        let now = now.char_indices().nth(most).map_or(now, |(i, _)| &now[..i]);
        (!now.trim().is_empty()).then(|| now.to_string())
    }
}

/* ---------- Telling a correction from a rewrite ---------- */

/// The places where a few words were replaced by a few others, as before and
/// after. Words added or taken out are no corrections.
fn changes(was: &str, is: &str) -> Vec<(String, String)> {
    let split = |t: &str| t.split_whitespace().map(core).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    let (a, b) = (split(was), split(is));
    // The longest list of words that stayed, as a table from the end.
    let mut same = vec![vec![0u16; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            same[i][j] = if a[i] == b[j] { same[i + 1][j + 1] + 1 } else { same[i + 1][j].max(same[i][j + 1]) };
        }
    }
    // Nothing left of it: something else was written.
    if a.len() > 3 && usize::from(same[0][0]) * 3 < a.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        let (from_a, from_b) = (i, j);
        while i < a.len() && j < b.len() && a[i] != b[j] || (i < a.len()) != (j < b.len()) {
            if j >= b.len() || (i < a.len() && same[i + 1][j] >= same[i][j + 1]) {
                i += 1;
            } else {
                j += 1;
            }
        }
        let (old, mut new) = (&a[from_a..i], &b[from_b..j]);
        // The last word was corrected, and the person went on writing.
        if i == a.len() && j == b.len() && new.len() > old.len() {
            new = &new[..old.len()];
        }
        if old.len() == new.len() {
            out.extend(old.iter().cloned().zip(new.iter().cloned()));
        } else if (1..=LONGEST).contains(&old.len()) && (1..=LONGEST).contains(&new.len()) {
            out.push((old.join(" "), new.join(" ")));
        }
        i += 1;
        j += 1;
    }
    out
}

/// Small words of spoken Hindi. Changing one of them for another is grammar,
/// and replacing one everywhere would break most sentences.
const SMALL_WORDS: &[&str] = &[
    "hai", "hain", "ho", "hoon", "hun", "hu", "hi", "bhi", "ka", "ki", "ke", "ko", "kya", "kyu", "kyun", "ki", "main",
    "mein", "me", "mai", "se", "ne", "na", "to", "toh", "tha", "thi", "the", "raha", "rahi", "rahe", "kar", "karo",
    "karna", "karta", "karti", "karte", "gaya", "gayi", "gaye", "jana", "jaana", "aana", "aa", "ja", "jo", "wo", "woh",
    "voh", "vo", "ye", "yeh", "yah", "vah", "yahan", "wahan", "ab", "jab", "tab", "kab", "aur", "par", "pe", "ek",
    "koi", "kuch", "mera", "meri", "mere", "tera", "teri", "tere", "uska", "uski", "uske", "unka", "unki", "unke",
    "iska", "iski", "iske", "hum", "ham", "tum", "aap", "mujhe", "tujhe", "tumhe", "diya", "diye", "di", "liya", "liye",
    "li", "wala", "wali", "wale", "sab", "bas", "haan", "hoga", "hogi", "hoge",
];

/// Is this change worth asking about? `knows` says whether a word, in lower
/// case, is a normal English one.
fn correction((heard, word): &(String, String), knows: impl Fn(&str) -> bool) -> Option<Correction> {
    let (from, to) = (heard.to_lowercase(), word.to_lowercase());
    let small = |t: &str| t.split(' ').all(|w| SMALL_WORDS.contains(&w));
    let normal = |t: &str| t.split(' ').all(|w| SMALL_WORDS.contains(&w) || knows(w));
    let letters = from.chars().filter(|c| c.is_alphabetic()).count();
    if letters < 3 || heard == word || word.chars().count() > 60 || !(2..).contains(&to.chars().count()) {
        return None;
    }
    if !to.chars().any(char::is_alphabetic) || small(&from) || small(&to) {
        return None;
    }
    let common = normal(&from);
    // "good" to "great" is another choice of words. "there" to "their" is a
    // correction, but as a rule it would break other sentences.
    if (common && normal(&to)) || !alike(&from, &to) {
        return None;
    }
    // At the start of a sentence, a capital says nothing about the word.
    // Names are only known with theirs.
    let first_only = word.chars().skip(1).all(|c| !c.is_uppercase());
    let word = if first_only && heard.starts_with(char::is_uppercase) && from != to && !knows(word) && knows(&to) {
        to
    } else {
        word.clone()
    };
    Some(Correction { heard: from, word, common })
}

/// Close in letters, or in sound.
fn alike(a: &str, b: &str) -> bool {
    let letters = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).collect::<Vec<_>>();
    let (x, y) = (letters(a), letters(b));
    let longest = x.len().max(y.len()).max(1);
    let (p, q) = (sound(a), sound(b));
    distance(&x, &y) * 100 <= longest * 60 || (p.len() >= 2 && p == q)
}

fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (row[j + 1] + 1).min(row[j] + 1).min(corner + usize::from(x != y));
            corner = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
}

/// The consonants, with those that sound alike as one, as Soundex does.
fn sound(word: &str) -> Vec<u8> {
    let mut out: Vec<u8> = word
        .chars()
        .filter_map(|c| {
            Some(match c {
                'b' | 'f' | 'p' | 'v' => 1,
                'c' | 'g' | 'j' | 'k' | 'q' | 's' | 'x' | 'z' => 2,
                'd' | 't' => 3,
                'l' => 4,
                'm' | 'n' => 5,
                'r' => 6,
                _ => return None,
            })
        })
        .collect();
    out.dedup();
    out
}

/// Windows' own spell checker, to tell normal words from names and terms.
struct Speller(Option<ISpellChecker>);

impl Speller {
    fn new() -> Self {
        Self(unsafe {
            CoCreateInstance::<_, ISpellCheckerFactory>(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)
                .and_then(|f| f.CreateSpellChecker(w!("en-US")))
                .ok()
        })
    }

    fn knows(&self, word: &str) -> bool {
        let Some(checker) = &self.0 else {
            // Cannot say: only what looks like a name or a term is not normal.
            return word.chars().all(|c| c.is_ascii_lowercase());
        };
        unsafe {
            let Ok(errors) = checker.Check(&HSTRING::from(word)) else { return true };
            // It gives S_FALSE and nothing when there are no errors.
            let mut error = None;
            let _ = errors.Next(&mut error);
            error.is_none()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(was: &str, is: &str) -> Vec<(String, String)> {
        changes(was, is)
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.into(), b.into())
    }

    #[test]
    fn finds_what_was_replaced() {
        assert_eq!(pairs("Ask clothe to write it.", "Ask Claude to write it."), [pair("clothe", "Claude")]);
        assert_eq!(pairs("the use effect hook", "the useEffect hook"), [pair("use effect", "useEffect")]);
        assert_eq!(
            pairs("clothe calls the toriy backend", "Claude calls the Tauri backend"),
            [pair("clothe", "Claude"), pair("toriy", "Tauri")]
        );
        // The last word, and then more was written.
        assert_eq!(pairs("I asked clothe", "I asked Claude and then went home"), [pair("clothe", "Claude")]);
    }

    #[test]
    fn additions_and_rewrites_are_no_corrections() {
        assert!(pairs("See you at four", "See you at four.").is_empty());
        assert!(pairs("See you at four", "See you all at four sharp").is_empty());
        assert!(pairs("See you there at four", "See you at four").is_empty());
        assert!(pairs("Can you send me the report today", "Never mind, I found it myself").is_empty());
        assert!(pairs("", "hello").is_empty() && pairs("hello", "").is_empty());
    }

    /// Stands in for the spell checker.
    fn english(w: &str) -> bool {
        ["good", "great", "there", "their", "clothe", "cloud", "use", "effect", "react", "story", "Claude"].contains(&w)
    }

    fn ask(heard: &str, word: &str) -> Option<(String, bool)> {
        correction(&pair(heard, word), english).map(|c| (c.word, c.common))
    }

    #[test]
    fn asks_about_names_and_terms() {
        assert_eq!(ask("clothe", "Claude"), Some(("Claude".into(), true)));
        assert_eq!(ask("toriy", "Tauri"), Some(("Tauri".into(), false)));
        assert_eq!(ask("petma", "Paytm"), Some(("Paytm".into(), false)));
        assert_eq!(ask("use effect", "useEffect"), Some(("useEffect".into(), true)));
        assert_eq!(ask("guvaahaati", "Guwahati"), Some(("Guwahati".into(), false)));
        assert_eq!(ask("bengaluru", "Bengaluru"), Some(("Bengaluru".into(), false)));
        assert_eq!(ask("nahin", "nahi"), Some(("nahi".into(), false)));
        assert_eq!(ask("Clothe", "Claude"), Some(("Claude".into(), true)));
        assert_eq!(ask("Storiy", "Story"), Some(("story".into(), false)));
    }

    #[test]
    fn does_not_ask_about_the_rest() {
        assert_eq!(ask("good", "great"), None);
        assert_eq!(ask("there", "their"), None);
        assert_eq!(ask("react", "React"), None);
        // Grammar, not a word that was misheard.
        assert_eq!(ask("hai", "hain"), None);
        assert_eq!(ask("raha", "rahe"), None);
        // Nothing alike, or hardly anything there.
        assert_eq!(ask("toriy", "Kubernetes"), None);
        assert_eq!(ask("to", "Tauri"), None);
        assert_eq!(ask("toriy", "42"), None);
    }

    #[test]
    fn finds_its_place_again() {
        let p = Place::find("Hi Mira, ask clothe now. Bye", "ask clothe now.").unwrap();
        assert_eq!(p.again("Hi Mira, ask Claude now. Bye").as_deref(), Some("ask Claude now."));
        // Text before it can change length, as long as the last part is there.
        assert_eq!(p.again("Well, Hi Mira, ask Claude. Bye").as_deref(), Some("ask Claude."));
        // Sent, or taken out.
        assert_eq!(p.again(""), None);
        assert_eq!(p.again("Hi Mira,  Bye"), None);
        assert!(Place::find("nothing here", "ask").is_none());

        let end = Place::find("ask clothe\n", &clean("ask clothe")).unwrap();
        assert_eq!(end.again("ask Claude").as_deref(), Some("ask Claude"));
        assert_eq!(end.again(" "), None);
    }

    #[test]
    fn invisible_marks_do_not_matter() {
        assert_eq!(clean("\u{feff}ask\u{a0}clothe\r\n"), "ask clothe  ");
        // Letters of more than one byte around it.
        let p = Place::find("नमस्ते ask clothe — ठीक", "ask clothe").unwrap();
        assert_eq!(p.again("नमस्ते ask Claude — ठीक").as_deref(), Some("ask Claude"));
    }

    #[test]
    fn windows_knows_normal_words() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let s = Speller::new();
        if s.0.is_none() {
            return; // Not on every PC.
        }
        assert!(s.knows("there") && s.knows("cloud") && s.knows("effect"));
        assert!(!s.knows("toriy") && !s.knows("claude") && !s.knows("nahin"));
    }

    /// By hand: the text of every box in the window with this title, twice a
    /// second for `SECONDS`. Works in the background and takes no focus.
    /// `TITLE=... cargo test what_a_window_says -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn what_a_window_says() {
        use windows::Win32::UI::{
            Accessibility::{TreeScope_Descendants, UIA_IsKeyboardFocusablePropertyId},
            WindowsAndMessaging::FindWindowW,
        };
        let title = std::env::var("TITLE").unwrap();
        let seconds: u64 = std::env::var("SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
        let reader = Reader::new().unwrap();
        let start = Instant::now();
        let mut said = Vec::new();
        while start.elapsed() < Duration::from_secs(seconds) {
            thread::sleep(LOOK);
            let now = unsafe {
                let window = FindWindowW(None, &HSTRING::from(title.as_str())).unwrap();
                let root = reader.0.ElementFromHandle(window).unwrap();
                let can = reader.0.CreatePropertyCondition(UIA_IsKeyboardFocusablePropertyId, &true.into()).unwrap();
                let all = root.FindAll(TreeScope_Descendants, &can).unwrap();
                (0..all.Length().unwrap())
                    .filter_map(|i| {
                        let e = all.GetElement(i).ok()?;
                        let kind = e.CurrentLocalizedControlType().ok()?.to_string();
                        ["edit", "document", "group"].contains(&kind.as_str()).then(|| (kind, reader.read(&e)))
                    })
                    .collect::<Vec<_>>()
            };
            if now != said {
                println!("{:?} {now:?}", start.elapsed());
                said = now;
            }
        }
    }
}
