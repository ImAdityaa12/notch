//! The transcript: a Markdown file in the meeting's folder, one paragraph for
//! each line that was said, in the order they were said.
//!
//! The file itself is all there is. It is read again for every addition, so
//! what the person changes in it stays, and a line can still find its place
//! when it comes late.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

use super::speech::Span;
use crate::dictation::mic::RATE;

pub const FILE: &str = "transcript.md";
/// Stands where a line could not be transcribed.
pub const MISSING: &str = "*(not transcribed yet)*";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Who {
    You,
    Others,
    /// Nobody: the person marked this moment.
    Mark,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    /// From the start of the recording, in seconds.
    pub at: u64,
    pub who: Who,
    pub text: String,
}

impl Entry {
    fn line(&self) -> String {
        let time = format!("{}:{:02}:{:02}", self.at / 3600, self.at / 60 % 60, self.at % 60);
        match self.who {
            Who::You => format!("**{time} You:** {}", self.text),
            Who::Others => format!("**{time} Others:** {}", self.text),
            Who::Mark => format!("**{time} Marked as important**"),
        }
    }

    /// None for anything else in the file.
    pub fn read(line: &str) -> Option<Self> {
        let (head, text) = line.trim().strip_prefix("**")?.split_once("**")?;
        let (time, who) = head.split_once(' ')?;
        let mut at = 0;
        for part in time.splitn(3, ':') {
            at = at * 60 + part.parse::<u32>().ok()? as u64;
        }
        let who = match who {
            "You:" => Who::You,
            "Others:" => Who::Others,
            "Marked as important" => Who::Mark,
            _ => return None,
        };
        Some(Self { at, who, text: text.trim().to_string() })
    }
}

/// The text with these entries in their places. One without words takes the
/// place of a missing one, which had none.
fn put(text: &str, new: &[Entry]) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for entry in new {
        let there = || lines.iter().enumerate().filter_map(|(i, l)| Some((i, Entry::read(l)?)));
        let same = there().find(|(_, e)| {
            e.at == entry.at && e.who == entry.who && (e.text == entry.text || e.text == MISSING)
        });
        if let Some((i, _)) = same {
            // Written already, before a crash, or missing until now.
            if entry.text.is_empty() && entry.who != Who::Mark {
                lines.drain(i..(i + 2).min(lines.len()));
            } else {
                lines[i] = entry.line();
            }
            continue;
        }
        let later = there().find(|(_, e)| e.at > entry.at).map(|(i, _)| i);
        match later {
            Some(i) => {
                lines.splice(i..i, [entry.line(), String::new()]);
            }
            None => {
                if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push(entry.line());
            }
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// Whether anything that was said is in it.
pub fn has_words(folder: &Path) -> bool {
    let text = fs::read_to_string(folder.join(FILE)).unwrap_or_default();
    text.lines().filter_map(Entry::read).any(|e| e.who != Who::Mark && e.text != MISSING)
}

/// Add entries to the transcript in this folder, or begin it with this title.
pub fn add(folder: &Path, title: &str, entries: &[Entry]) -> io::Result<()> {
    // A mark can come while lines are being added.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let path = folder.join(FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => format!("# {title}\n"),
        // Never over something that cannot be read.
        Err(e) => return Err(e),
    };
    write(&path, put(&text, entries).as_bytes())
}

/// What a file is called until it is complete.
pub fn unfinished(path: &Path) -> PathBuf {
    path.with_extension("new")
}

/// Whole or not at all, also when the PC stops in the middle.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = unfinished(path);
    let mut file = fs::File::create(&new)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&new, path)
}

/* ---------- Echo ---------- */

/// What "Others" said, to compare with.
pub struct Heard {
    pub span: Span,
    pub text: String,
}

/// So many words in a row are never the same by chance, in the same moment.
const RUN: usize = 4;
/// And so many that are not in it are no mishearing.
const OWN: usize = 3;
/// Sound from the loudspeakers reaches the microphone a little later.
const LATE: u64 = RATE as u64 / 2;

/// Without headphones the microphone hears the others too. What is left of a
/// line from it without what the others said in that same moment: None when
/// that was all.
///
/// Saying a word again is no echo. An echo comes while the other one speaks.
pub fn without_echo(span: &Span, text: &str, others: &[Heard]) -> Option<String> {
    let near: Vec<&Heard> =
        others.iter().filter(|h| h.span.start < span.end && h.span.end + LATE > span.start).collect();
    let together: u64 =
        near.iter().map(|h| (h.span.end + LATE).min(span.end).saturating_sub(h.span.start.max(span.start))).sum();
    if together * 5 < span.end - span.start {
        return Some(text.to_string());
    }
    let theirs: Vec<String> = near.iter().flat_map(|h| h.text.split_whitespace()).map(plain).filter(|w| !w.is_empty()).collect();
    // A dash on its own is no word, but stays with the one before.
    let words: Vec<&str> = text.split_whitespace().collect();
    let mine: Vec<String> = words.iter().map(|w| plain(w)).collect();
    let real = mine.iter().filter(|w| !w.is_empty()).count();

    // How long the longest row of words is that each word is in, and that is
    // in both.
    let mut echo = vec![0usize; mine.len()];
    for i in 0..mine.len() {
        for j in 0..theirs.len() {
            let n = mine[i..].iter().zip(&theirs[j..]).take_while(|(a, b)| a == b).count();
            echo[i..i + n].iter_mut().for_each(|e| *e = n.max(*e));
        }
    }
    // Through the room some words are heard wrong, so not all have to match.
    // Two in a row can be "of the"; most of a line cannot.
    let odd = |n: &&usize| **n < 2.min(real);
    let same = echo.len() - echo.iter().filter(odd).count();
    let own = echo.split(|n| !odd(&n)).map(<[usize]>::len).max().unwrap_or(0);
    if together * 5 >= (span.end - span.start) * 3 && same * 10 >= real * 6 && own < OWN {
        // It went on when the other one was done: "Yes."
        let done = near.iter().map(|h| h.span.end).max().unwrap_or(0);
        let tail = echo.iter().rev().take_while(odd).count();
        let went_on = tail > 0 && span.end > done + LATE;
        return went_on.then(|| words[words.len() - tail..].join(" "));
    }
    // My own words before or after an echo stay.
    let rest: Vec<&str> = words.iter().zip(&echo).filter(|(_, &n)| n < RUN).map(|(w, _)| *w).collect();
    let words_left = rest.iter().any(|w| !plain(w).is_empty());
    words_left.then(|| rest.join(" "))
}

/// A word to compare: no capitals, no marks.
fn plain(word: &str) -> String {
    word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(at: u64, who: Who, text: &str) -> Entry {
        Entry { at, who, text: text.into() }
    }

    #[test]
    fn an_entry_is_read_as_it_was_written() {
        for e in [
            entry(5, Who::You, "Hello: **there** 5:30?"),
            entry(3725, Who::Others, "कल मिलते हैं"),
            entry(60, Who::Mark, ""),
            entry(7, Who::You, MISSING),
        ] {
            assert_eq!(Entry::read(&e.line()), Some(e));
        }
        assert_eq!(entry(3725, Who::You, "Hi.").line(), "**1:02:05 You:** Hi.");
        for other in ["# Zoom", "", "**Important** note", "**12 You:**x", "a **0:00:01 You:** b", "**0:00:01 Mira:** b"] {
            assert!(Entry::read(other).is_none_or(|e| e.at == 12), "{other}");
        }
    }

    #[test]
    fn everything_finds_its_place() {
        let text = put("# Zoom, 2026-12-25 14:30\n", &[entry(2, Who::You, "One."), entry(9, Who::Others, "Three.")]);
        assert_eq!(text, "# Zoom, 2026-12-25 14:30\n\n**0:00:02 You:** One.\n\n**0:00:09 Others:** Three.\n");
        // A mark, and a line that needed a second try.
        let text = put(&text, &[entry(5, Who::Mark, ""), entry(12, Who::You, MISSING)]);
        let text = put(&text, &[entry(12, Who::You, "Four."), entry(9, Who::You, "Me too.")]);
        let said: Vec<_> = text.lines().filter_map(Entry::read).map(|e| (e.at, e.text)).collect();
        assert_eq!(said, [(2, "One.".into()), (5, "".into()), (9, "Three.".into()), (9, "Me too.".into()), (12, "Four.".to_string())]);
        // After a crash the same lines come again.
        assert_eq!(put(&text, &[entry(9, Who::Others, "Three.")]), text);
        // Nothing was said there after all.
        let missing = put(&text, &[entry(10, Who::You, MISSING)]);
        assert_eq!(put(&missing, &[entry(10, Who::You, "")]), text);
    }

    #[test]
    fn what_the_person_wrote_stays() {
        let text = "# My title\n\nMira was late.\n\n**0:00:02 You:** One, corrected.\n\nA note.\n";
        let new = put(text, &[entry(1, Who::Others, "Zero."), entry(8, Who::Others, "Two.")]);
        assert_eq!(new, "# My title\n\nMira was late.\n\n**0:00:01 Others:** Zero.\n\n**0:00:02 You:** One, corrected.\n\nA note.\n\n**0:00:08 Others:** Two.\n");
    }

    #[test]
    fn a_file_is_begun_and_continued() {
        let folder = std::env::temp_dir().join(format!("notch-test-{}-transcript", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        assert!(add(&folder, "T", &[]).is_err(), "a deleted meeting does not come back");
        fs::create_dir_all(&folder).unwrap();
        add(&folder, "Zoom", &[entry(1, Who::Mark, ""), entry(2, Who::You, MISSING)]).unwrap();
        assert!(!has_words(&folder));
        add(&folder, "not used", &[entry(2, Who::You, "Hi.")]).unwrap();
        assert!(has_words(&folder));
        assert_eq!(fs::read_to_string(folder.join(FILE)).unwrap(), "# Zoom\n\n**0:00:01 Marked as important**\n\n**0:00:02 You:** Hi.\n");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn an_echo_goes_and_an_answer_stays() {
        let s = |from: f32, to: f32| (from * RATE as f32) as u64..(to * RATE as f32) as u64;
        let others = [Heard {
            span: s(10.0, 18.0),
            text: "So the plan is to move the whole release to Thursday evening. Does that work for you?".into(),
        }];
        let mine = |from, to, text: &str| without_echo(&s(from, to), text, &others);
        assert_eq!(mine(10.1, 18.1, "so the plan is to move the whole release to Thursday evening, does that work for you"), None);
        // Some of it heard wrong, or only a part.
        assert_eq!(mine(10.1, 18.1, "So the plan is to move a hole release to Thursday evening, does it work for you?"), None);
        assert_eq!(mine(15.0, 16.0, "evening."), None);
        // An answer in the same breath.
        assert_eq!(mine(14.0, 21.0, "to Thursday evening. Does that work for you? Yes, Thursday is fine.").as_deref(), Some("Yes, Thursday is fine."));
        assert_eq!(mine(15.0, 19.0, "does that work for you? Yes.").as_deref(), Some("Yes."));
        // Speaking over the other one.
        assert_eq!(mine(12.0, 14.0, "Wait, the release is mine.").as_deref(), Some("Wait, the release is mine."));
        // Repeated once the other one is done.
        assert_eq!(mine(18.2, 20.0, "Thursday evening.").as_deref(), Some("Thursday evening."));
        assert_eq!(mine(30.0, 32.0, "to move the whole release").as_deref(), Some("to move the whole release"));
        assert_eq!(without_echo(&s(1.0, 2.0), "Hello.", &[]).as_deref(), Some("Hello."));
    }
}
