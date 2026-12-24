//! Turning speech into text, whoever does it (PLAN.md section 14c). Only the
//! engine on this PC so far; an online one would sit beside `local.rs`.

/// Why there is no text. Each has its own message for the person.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fault {
    /// The engine is not on this PC. For the text model: that, or its file.
    Missing,
    /// The engine is there, but not the model that was picked.
    NoModel,
    /// The engine did not start, or stopped.
    Stopped,
    /// No answer in time.
    Slow,
    /// It answered, but not with a transcript.
    Refused,
}

pub trait Provider {
    /// The person has started talking: get ready in the background.
    fn warm(&self);
    /// What was said in this recording, 16 kHz mono. May be empty.
    fn transcribe(&self, samples: &[i16]) -> Result<String, Fault>;
}

/// Speech models write their guesses about sounds in brackets, and sometimes
/// open a quote they never close. Keep the words, as one line. None when there
/// are none.
fn tidy(raw: &str) -> Option<String> {
    let mut text = String::new();
    let mut depth = 0usize;
    let mut note = String::new();
    for c in raw.chars() {
        match c {
            '[' => {
                depth += 1;
                note.clear();
            }
            ']' if depth > 0 => {
                depth -= 1;
                // [BLANK_AUDIO], [MUSIC PLAYING]: a note, not words.
                if !note.chars().all(|c| c.is_uppercase() || c.is_whitespace() || c == '_') {
                    text.push('[');
                    text.push_str(&note);
                    text.push(']');
                }
            }
            _ if depth > 0 => note.push(c),
            c if c.is_control() => text.push(' '),
            c => text.push(c),
        }
    }
    if depth > 0 {
        text.push('[');
        text.push_str(&note);
    }
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.starts_with('"') {
        match text.matches('"').count() {
            1 => text = text[1..].trim_start().to_string(),
            // All of it in quotes: nobody says those.
            2 if text.len() > 1 && text.ends_with('"') => text = text[1..text.len() - 1].trim().to_string(),
            _ => {}
        }
    }
    // "(music)", "(sighs)": the whole answer is a note. The Hinglish model
    // says "nan" when it hears no words.
    let note = (text.starts_with('(') && text.find(')') == Some(text.len() - 1))
        || text.trim_end_matches('.').eq_ignore_ascii_case("nan");
    (!note && text.chars().any(char::is_alphanumeric)).then_some(text)
}

/// The words in an answer about a recording this loud, or None.
pub fn words(raw: &str, loudest: f32) -> Option<String> {
    tidy(raw).filter(|t| !(loudest < FAINT && is_guess(t)))
}

/// Below this, speech models tend to make up a polite word or two.
const FAINT: f32 = 0.0050;

/// What speech models "hear" in near silence.
fn is_guess(text: &str) -> bool {
    let words: String = text.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect();
    matches!(words.trim(), "you" | "thank you" | "thanks" | "thanks for watching" | "thank you for watching" | "bye")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_without_notes() {
        assert_eq!(tidy(" Hello there.\n How are you?\n").as_deref(), Some("Hello there. How are you?"));
        assert_eq!(tidy(" [BLANK_AUDIO]\n"), None);
        assert_eq!(tidy(" (music)\n"), None);
        assert_eq!(tidy(" .\n"), None);
        assert_eq!(tidy("nan"), None);
        assert_eq!(tidy(""), None);
        assert_eq!(tidy("[MUSIC PLAYING] So, hello").as_deref(), Some("So, hello"));
    }

    #[test]
    fn quotes_nobody_said() {
        assert_eq!(tidy("\"Hey, make it four.").as_deref(), Some("Hey, make it four."));
        assert_eq!(tidy("\"Move it to 4:00?\"").as_deref(), Some("Move it to 4:00?"));
        assert_eq!(tidy("\"Yes\" and \"no\"").as_deref(), Some("\"Yes\" and \"no\""));
        assert_eq!(tidy("He said \"no\"").as_deref(), Some("He said \"no\""));
        assert_eq!(tidy("\""), None);
    }

    #[test]
    fn what_was_said_stays() {
        assert_eq!(tidy("(a) first, (b) second").as_deref(), Some("(a) first, (b) second"));
        assert_eq!(tidy("items[0] is null").as_deref(), Some("items[0] is null"));
        assert_eq!(tidy("an open [ bracket").as_deref(), Some("an open [ bracket"));
        assert_eq!(tidy("कल मिलते हैं").as_deref(), Some("कल मिलते हैं"));
        // Control characters could act as keys in a terminal.
        assert_eq!(tidy("rm\u{1b}[31m x\r\n").as_deref(), Some("rm [31m x"));
    }

    #[test]
    fn guesses_about_silence() {
        assert!(is_guess("Thank you."));
        assert!(is_guess("you"));
        assert!(!is_guess("Thank you for the report."));
        assert_eq!(words(" Thank you.", 0.001), None);
        assert_eq!(words(" Thank you.", 0.05).as_deref(), Some("Thank you."));
    }
}
