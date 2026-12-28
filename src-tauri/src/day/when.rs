//! Until when: turns the words of a mail or a call ("by Thursday", "kal tak",
//! "before 14 March") into a day. The words are said on some day, and "tomorrow"
//! is the day after that one, not after today.
//!
//! What it does not understand stays without a day. The words are shown to the
//! person in any case.

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        Globalization::{GetLocaleInfoEx, LOCALE_SSHORTDATE},
        System::{
            SystemInformation::GetLocalTime,
            Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
        },
    },
};

/// A day, counted from 1 January 1970.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Day(pub i64);

/// A day, and a time of it when one was named, in minutes after midnight.
pub type When = (Day, Option<u32>);

impl Day {
    pub fn of(year: i64, month: i64, day: i64) -> Option<Self> {
        if !(1..=12).contains(&month) || day < 1 || day > days_in(year, month) {
            return None;
        }
        // Howard Hinnant's days_from_civil, with the year beginning in March.
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        Some(Self(era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468))
    }

    /// Year, month and day.
    pub fn parts(self) -> (i64, i64, i64) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = (mp + 2) % 12 + 1;
        (yoe + era * 400 + (month <= 2) as i64, month, doy - (153 * mp + 2) / 5 + 1)
    }

    /// 0 is Monday.
    pub fn weekday(self) -> i64 {
        (self.0 + 3).rem_euclid(7)
    }

    pub fn text(self) -> String {
        let (y, m, d) = self.parts();
        format!("{y:04}-{m:02}-{d:02}")
    }

    /// The day it was at this moment, here.
    pub fn at(ms: f64) -> Self {
        let ticks = (ms.max(0.0) as u64 + 11_644_473_600_000) * 10_000;
        let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        let found = unsafe {
            FileTimeToSystemTime(&file, &mut utc).and_then(|_| SystemTimeToTzSpecificLocalTime(None, &utc, &mut local))
        };
        found.ok().and_then(|_| Self::from(&local)).unwrap_or(Self((ms / 86_400_000.0) as i64))
    }

    pub fn today() -> Self {
        Self::from(&unsafe { GetLocalTime() }).unwrap_or(Self(0))
    }

    fn from(t: &SYSTEMTIME) -> Option<Self> {
        Self::of(t.wYear as i64, t.wMonth as i64, t.wDay as i64)
    }
}

fn days_in(year: i64, month: i64) -> i64 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

/// Whether Windows writes 4 January as 1/4.
pub fn month_first() -> bool {
    let mut buf = [0u16; 80];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SSHORTDATE, Some(&mut buf)) };
    String::from_utf16_lossy(&buf[..(n.max(0) as usize).min(80)]).trim_start().starts_with('M')
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const LONG_MONTHS: [&str; 12] =
    ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const WEEKDAYS: [&[&str]; 7] = [
    &["monday", "mon", "somvar", "somwar"],
    &["tuesday", "tue", "tues", "mangalvar", "mangalwar"],
    &["wednesday", "wed", "budhvar", "budhwar"],
    &["thursday", "thu", "thur", "thurs", "guruvar", "guruwar"],
    &["friday", "fri", "shukravar", "shukrawar"],
    &["saturday", "sat", "shanivar", "shaniwar"],
    &["sunday", "sun", "ravivar", "raviwar", "itvar", "itwar"],
];
const NUMBERS: [&str; 12] =
    ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

fn month(word: &str) -> Option<i64> {
    let at = LONG_MONTHS.iter().position(|m| *m == word).or_else(|| MONTHS.iter().position(|m| *m == word));
    at.or((word == "sept").then_some(8)).map(|i| i as i64 + 1)
}

/// "9", "9th" or "nine".
fn number(word: &str) -> Option<i64> {
    let bare = ["st", "nd", "rd", "th"].iter().find_map(|e| word.strip_suffix(e)).unwrap_or(word);
    if bare.len() <= 4 && !bare.is_empty() && bare.bytes().all(|b| b.is_ascii_digit()) {
        return bare.parse().ok();
    }
    NUMBERS.iter().position(|n| *n == word).map(|i| i as i64 + 1)
}

/// What these words mean, said on `anchor`.
pub fn read(words: &str, anchor: Day, month_first: bool) -> Option<When> {
    let text: String = words.to_lowercase().chars().map(|c| if matches!(c, ',' | '(' | ')' | '?' | '!' | '@' | '–') { ' ' } else { c }).collect();
    let all: Vec<&str> = text.split_whitespace().map(|w| w.trim_end_matches(['.', ':', ';'])).filter(|w| !w.is_empty()).collect();
    let time = time(&all);
    let day = date(&all, anchor, month_first).or_else(|| near(&all, anchor));
    // Only a time: that day.
    day.or(time.map(|_| anchor)).map(|d| (d, time))
}

/// A date with a month in it.
fn date(all: &[&str], anchor: Day, month_first: bool) -> Option<Day> {
    for w in all {
        let parts: Vec<i64> = w.split(['/', '-', '.']).map(|p| if p.len() <= 4 { p.parse().unwrap_or(-1) } else { -1 }).collect();
        if parts.contains(&-1) {
            continue;
        }
        let year = |y: i64| if y < 100 { y + 2000 } else { y };
        let day = match parts[..] {
            [y, m, d] if y > 31 => Day::of(y, m, d),
            [a, b, y] if b > 12 || (month_first && a <= 12) => Day::of(year(y), a, b),
            [a, b, y] => Day::of(year(y), b, a),
            // "4/1". With another mark in between it is a price or a version.
            [a, b] if w.contains('/') && (b > 12 || (month_first && a <= 12)) => coming(anchor, a, b),
            [a, b] if w.contains('/') => coming(anchor, b, a),
            _ => None,
        };
        if day.is_some() {
            return day;
        }
    }
    let at = all.iter().position(|w| month(w).is_some())?;
    let m = month(all[at])?;
    let near = |i: Option<usize>| i.and_then(|i| all.get(i)).and_then(|w| number(w)).filter(|n| (1..=31).contains(n));
    let before = at.checked_sub(1).map(|i| if all[i] == "of" { i.wrapping_sub(1) } else { i });
    // "5 January 2027", "January 5, 2027".
    let (day, next) = match near(before) {
        Some(d) => (d, at + 1),
        None => (near(Some(at + 1))?, at + 2),
    };
    match all.get(next).and_then(|w| w.parse::<i64>().ok()).filter(|y| (2000..2100).contains(y)) {
        Some(year) => Day::of(year, m, day),
        None => coming(anchor, m, day),
    }
}

/// This day of the year, the one nearest to come. A little while ago is meant
/// as it is: "was due on 20 December".
fn coming(anchor: Day, month: i64, day: i64) -> Option<Day> {
    let (year, ..) = anchor.parts();
    let this = Day::of(year, month, day)?;
    if this.0 < anchor.0 - 60 { Day::of(year + 1, month, day) } else { Some(this) }
}

/// A day counted from the one it was said on.
fn near(all: &[&str], anchor: Day) -> Option<Day> {
    let has = |w: &str| all.contains(&w);
    let after = |a: &str, b: &str| all.windows(2).any(|p| p == [a, b]);
    let (year, m, today) = anchor.parts();
    let week = anchor.0 - anchor.weekday();

    if has("parso") || has("parson") || (has("tomorrow") && after("day", "after")) {
        return Some(Day(anchor.0 + 2));
    }
    if ["tomorrow", "tmrw", "tomorrow's", "kal"].iter().any(|w| has(w)) {
        return Some(Day(anchor.0 + 1));
    }
    if ["today", "tonight", "aaj", "eod", "cob", "asap", "immediately", "now"].iter().any(|w| has(w)) || (has("end") && has("day")) {
        return Some(anchor);
    }
    // "within 7 days", "in two weeks", "3 din mein".
    for pair in all.windows(2) {
        let Some(n) = number(pair[0]).filter(|n| (0..=366).contains(n)) else { continue };
        match pair[1] {
            "day" | "days" | "din" => return Some(Day(anchor.0 + n)),
            "week" | "weeks" | "hafte" => return Some(Day(anchor.0 + 7 * n)),
            "hour" | "hours" | "hrs" | "ghante" => return Some(Day(anchor.0 + n / 24)),
            _ => {}
        }
    }
    let weekday = |w: &str| WEEKDAYS.iter().position(|names| names.contains(&w)).map(|i| i as i64);
    if let Some(d) = all.iter().find_map(|w| weekday(w)) {
        let on = Day(anchor.0 + (d - anchor.weekday()).rem_euclid(7));
        // Said on a Friday, "next Friday" is not today.
        return Some(if on == anchor && has("next") { Day(on.0 + 7) } else { on });
    }
    if after("next", "week") {
        return Some(Day(week + 7));
    }
    if has("weekend") {
        return Some(Day((week + 5).max(anchor.0)));
    }
    if after("this", "week") || after("of", "week") || has("eow") {
        return Some(Day((week + 4).max(anchor.0)));
    }
    if has("month") && !has("next") {
        return Day::of(year, m, days_in(year, m));
    }
    // "before the 9th", "5 tarikh".
    let ordinal = |w: &&str| w.ends_with(['t', 'd', 'h']) && w.starts_with(|c: char| c.is_ascii_digit());
    let named = all.iter().position(|w| *w == "tarikh").and_then(|i| i.checked_sub(1)).map(|i| all[i]);
    let d = number(named.or_else(|| all.iter().copied().find(|w| ordinal(&w)))?)?;
    if d >= today {
        if let Some(day) = Day::of(year, m, d) {
            return Some(day);
        }
    }
    let (y, m) = if m == 12 { (year + 1, 1) } else { (year, m + 1) };
    Day::of(y, m, d)
}

/// "5 pm", "17:30", "11.30am", "5 baje", "noon".
fn time(all: &[&str]) -> Option<u32> {
    for (i, w) in all.iter().enumerate() {
        if *w == "noon" {
            return Some(12 * 60);
        }
        if *w == "midnight" {
            return Some(23 * 60 + 59);
        }
        let (digits, mut end) = match w.find(|c: char| c.is_alphabetic()) {
            Some(at) => w.split_at(at),
            None => (*w, ""),
        };
        if end.is_empty() {
            end = all.get(i + 1).copied().unwrap_or_default();
        }
        let end = end.replace('.', "");
        let pm = match end.as_str() {
            "pm" => Some(true),
            "am" => Some(false),
            _ => None,
        };
        let (h, m) = match digits.split_once([':', '.']) {
            Some((h, m)) if m.len() == 2 && (digits.contains(':') || pm.is_some()) => (h, m),
            None if pm.is_some() || end == "baje" => (digits, "0"),
            _ => continue,
        };
        let (Ok(h), Ok(m)) = (h.parse::<u32>(), m.parse::<u32>()) else { continue };
        let h = match pm {
            Some(true) if h < 12 => h + 12,
            Some(false) if h == 12 => 0,
            // Nobody asks for something at five in the morning.
            None if end == "baje" && h < 8 => h + 12,
            _ => h,
        };
        if h < 24 && m < 60 {
            return Some(h * 60 + m);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Monday.
    fn monday() -> Day {
        Day::of(2026, 12, 28).unwrap()
    }

    fn day(words: &str) -> Option<String> {
        read(words, monday(), false).map(|(d, _)| d.text())
    }

    fn at(words: &str) -> Option<u32> {
        read(words, monday(), false).and_then(|(_, t)| t)
    }

    #[test]
    fn days_and_dates() {
        assert_eq!(Day::of(1970, 1, 1), Some(Day(0)));
        for n in (-1000..60_000).step_by(17) {
            let (y, m, d) = Day(n).parts();
            assert_eq!(Day::of(y, m, d), Some(Day(n)));
        }
        assert_eq!(monday().weekday(), 0);
        assert_eq!((Day::of(2027, 2, 29), Day::of(2026, 13, 1)), (None, None));
        assert!((Day::at(crate::day::now_ms()).0 - Day::today().0).abs() <= 1);
        let _ = month_first();
    }

    #[test]
    fn counted_from_the_day_it_was_said() {
        for (words, is) in [
            ("today", "2026-12-28"),
            ("by the end of the day", "2026-12-28"),
            ("by tomorrow 5 pm", "2026-12-29"),
            ("kal tak", "2026-12-29"),
            ("parso tak", "2026-12-30"),
            ("the day after tomorrow", "2026-12-30"),
            ("by Thursday", "2026-12-31"),
            ("before our board meets on Monday", "2026-12-28"),
            ("next Monday", "2027-01-04"),
            ("Wednesday at 11:30 am IST", "2026-12-30"),
            ("within 7 days", "2027-01-04"),
            ("in two weeks", "2027-01-11"),
            ("within 24 hours", "2026-12-29"),
            ("this week", "2027-01-01"),
            ("next week", "2027-01-04"),
            ("by the end of the month", "2026-12-31"),
            ("before the 9th", "2027-01-09"),
            ("on the 30th", "2026-12-30"),
            ("5 tarikh", "2027-01-05"),
            ("Sunday ko", "2027-01-03"),
            ("aaj raat", "2026-12-28"),
        ] {
            assert_eq!(day(words).as_deref(), Some(is), "{words}");
        }
    }

    #[test]
    fn with_a_month() {
        for (words, is) in [
            ("before 14 March", "2027-03-14"),
            ("no later than 5 January", "2027-01-05"),
            ("five January ko", "2027-01-05"),
            ("on January 4, 2027", "2027-01-04"),
            ("by Dec 30", "2026-12-30"),
            ("the 5th of January", "2027-01-05"),
            ("Tue 29 Dec 2026 3pm – 4pm", "2026-12-29"),
            ("04 Jan 2027.", "2027-01-04"),
            ("02/01/2027 at 10:15", "2027-01-02"),
            ("2027-02-01", "2027-02-01"),
            ("was due on 20 December", "2026-12-20"),
            ("4/1", "2027-01-04"),
            ("12/25/2026", "2026-12-25"),
        ] {
            assert_eq!(day(words).as_deref(), Some(is), "{words}");
        }
        assert_eq!(read("02/01/2027", monday(), true).unwrap().0.text(), "2027-02-01");
    }

    #[test]
    fn times() {
        for (words, is) in [
            ("tomorrow 5 pm", 1020),
            ("Wednesday at 11:30 am", 690),
            ("Tue 29 Dec 2026 3pm - 4pm", 900),
            ("at 17:30", 1050),
            ("kal 5 baje", 1020),
            ("by 9 a.m.", 540),
            ("by noon", 720),
        ] {
            assert_eq!(at(words), Some(is), "{words}");
        }
        assert_eq!(at("within 7 days"), None);
        assert_eq!(day("at 17:30").as_deref(), Some("2026-12-28"));
    }

    #[test]
    fn what_is_not_a_date_stays_without_one() {
        for words in ["", "soon", "when you can", "version 1.2.3.4", "Rs 45,000", "99/99/9999", "before the men come", "the 45th", "1234567890/1"] {
            assert_eq!(day(words), None, "{words}");
        }
    }
}
