//! Where somebody speaks. In a call one side is silent most of the time, and
//! speech models invent words for silence, so only the places with a voice in
//! them go to the model. They also say when each line begins: the Hinglish
//! model cannot (PLAN.md section 14c).

use std::ops::Range;

use crate::dictation::mic::{self, RATE};

/// The sound is looked at in steps of 20 ms.
const FRAME: usize = RATE / 50;
/// Louder than the room by this much is something.
const ABOVE: f32 = 3.0;
/// The quietest and the loudest a room is taken for, so that a muted
/// microphone does not make everything speech, nor a loud room nothing.
const QUIET: f32 = 0.0005;
const NOISY: f32 = 0.007;
/// Shorter than this is a breath between two words.
const GAP: usize = RATE * 6 / 10;
/// "Yes" is longer than this.
const SHORTEST: usize = RATE * 14 / 100;
/// How much of it has to be a voice, in steps. The rest can be an "s".
const VOICED: usize = 4;
/// Words begin and end more quietly than they are.
const BEFORE: usize = RATE / 5;
const AFTER: usize = RATE * 3 / 10;
/// Speech with a pause this short in it is still one line.
const PAUSE: usize = RATE * 2;
/// And no line is longer: the model does best with up to 15 seconds.
pub const LONGEST: usize = 15 * RATE;

/// Someone speaking, in samples from the start of the recording.
pub type Span = Range<u64>;

/// What is in a stretch of sound.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    pub speech: Vec<Span>,
    /// Up to here it is known. What comes after may be the beginning of a
    /// word, or go on.
    pub until: u64,
}

/// Find the speech in this sound, which begins at `at` in the recording.
/// `last`: nothing comes after it.
pub fn find(sound: &[i16], at: u64, last: bool) -> Found {
    let levels: Vec<f32> = sound.chunks_exact(FRAME).map(mic::rms).collect();
    let limit = room(&levels) * ABOVE;
    // From the first loud step to the last one, over the gaps between words.
    let mut loud: Vec<Range<usize>> = Vec::new();
    for (i, _) in levels.iter().enumerate().filter(|(_, &l)| l > limit) {
        let here = i * FRAME;
        match loud.last_mut() {
            Some(l) if here - l.end < GAP => l.end = here + FRAME,
            _ => loud.push(here..here + FRAME),
        }
    }
    let mut pieces: Vec<Range<usize>> = loud.into_iter().flat_map(|l| cut(sound, l)).collect();
    let mut until = sound.len();
    if !last {
        // It may go on, or be joined to what comes next. A long one is cut,
        // and only its last piece has to wait.
        until = until.saturating_sub(PAUSE);
        if let Some(p) = pieces.pop_if(|p| p.end > until) {
            let touches = pieces.last().is_some_and(|before| before.end == p.start);
            until = until.min(if touches { p.start } else { p.start.saturating_sub(BEFORE) });
        }
    }
    let mut speech: Vec<Span> = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        if piece.len() < SHORTEST || !is_voice(&sound[piece.clone()], limit) {
            continue;
        }
        // Room around it, but not into the next one or the one before.
        let end = pieces.get(i + 1).map_or(if last { sound.len() } else { until }, |next| next.start);
        let start = if i > 0 { pieces[i - 1].end } else { 0 };
        let from = piece.start.saturating_sub(BEFORE).max(start);
        speech.push(from as u64 + at..(piece.end + AFTER).min(end.max(piece.end)) as u64 + at);
    }
    Found { speech, until: until as u64 + at }
}

/// How loud the room is: the level that one step in ten stays below. Also in
/// a minute of talking that many are between words.
fn room(levels: &[f32]) -> f32 {
    let mut sorted = levels.to_vec();
    let tenth = sorted.len() / 10;
    let level = if sorted.is_empty() { 0.0 } else { *sorted.select_nth_unstable_by(tenth, f32::total_cmp).1 };
    level.clamp(QUIET, NOISY)
}

/// Pieces short enough for a line, cut at the quietest moments.
fn cut(sound: &[i16], whole: Range<usize>) -> Vec<Range<usize>> {
    // The room around a piece belongs to the line too.
    let mut from = whole.start;
    mic::pieces(&sound[whole], LONGEST - BEFORE - AFTER)
        .into_iter()
        .map(|p| {
            from += p.len();
            from - p.len()..from
        })
        .collect()
}

/// Whether there is a voice in it, and not only keys, a chair or a fan: a
/// voice repeats itself 80 to 400 times a second.
fn is_voice(sound: &[i16], limit: f32) -> bool {
    /// Long enough for two rounds of the lowest voice, at half the rate.
    const LOOK: usize = 200;
    let voiced = |frame: &[i16]| {
        let half: Vec<f32> = frame.chunks_exact(2).map(|s| (s[0] as f32 + s[1] as f32) / 2.0).collect();
        let mean = half.iter().sum::<f32>() / half.len() as f32;
        let half: Vec<f32> = half.iter().map(|s| s - mean).collect();
        (RATE / 2 / 400..=RATE / 2 / 80).any(|lag| {
            let (a, b) = (&half[..LOOK - lag], &half[lag..]);
            let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(x, y)| x * y).sum::<f32>();
            let both = (dot(a, a) * dot(b, b)).sqrt();
            both > 0.0 && dot(a, b) / both > 0.6
        })
    };
    let frames = sound.windows(LOOK * 2).step_by(FRAME);
    frames.filter(|f| mic::rms(f) > limit && voiced(f)).take(VOICED).count() == VOICED
}

/// Join what one side says into lines, unless the other side spoke in between.
pub fn lines(mine: Vec<Span>, theirs: &[Span]) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    for s in mine {
        match out.last_mut() {
            Some(l)
                if s.start.saturating_sub(l.end) < PAUSE as u64
                    && s.end - l.start <= LONGEST as u64
                    && !theirs.iter().any(|t| t.start < s.start && t.end > l.end) =>
            {
                l.end = s.end
            }
            _ => out.push(s),
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const SECOND: u64 = RATE as u64;

    /// Something like a voice: a low tone with others on top.
    pub fn voice(seconds: f32, strength: f32) -> Vec<i16> {
        let one = |i: usize, hz: f32| (i as f32 * hz * std::f32::consts::TAU / RATE as f32).sin();
        (0..(seconds * RATE as f32) as usize)
            .map(|i| ((one(i, 140.0) + 0.6 * one(i, 280.0) + 0.4 * one(i, 1400.0)) * strength * 16000.0) as i16)
            .collect()
    }

    /// Noise without a pitch, the same every time.
    fn noise(seconds: f32, strength: f32) -> Vec<i16> {
        let mut x = 1u32;
        (0..(seconds * RATE as f32) as usize)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (((x >> 16) as f32 / 32768.0 - 1.0) * strength * 32767.0) as i16
            })
            .collect()
    }

    fn add(sound: &mut [i16], at: f32, what: &[i16]) {
        let at = (at * RATE as f32) as usize;
        sound[at..at + what.len()].iter_mut().zip(what).for_each(|(s, w)| *s += w);
    }

    /// In seconds.
    fn near(found: &Span, from: f32, to: f32) -> bool {
        let s = |x: u64| x as f32 / RATE as f32;
        (s(found.start) - from).abs() < 0.35 && (s(found.end) - to).abs() < 0.45
    }

    #[test]
    fn a_voice_is_found_and_the_room_is_not() {
        let mut sound = noise(30.0, 0.002);
        assert_eq!(find(&sound, 0, true), Found { speech: vec![], until: 30 * SECOND });
        add(&mut sound, 5.0, &voice(2.0, 0.1));
        // A gap between two words, then a long pause.
        add(&mut sound, 7.4, &voice(1.0, 0.1));
        add(&mut sound, 20.0, &voice(0.3, 0.05));
        let found = find(&sound, 0, true).speech;
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(near(&found[0], 5.0, 8.4) && near(&found[1], 20.0, 20.3), "{found:?}");
        // The same place in the recording, wherever the piece begins.
        let later = find(&sound, 100 * SECOND, true).speech;
        assert_eq!(later[1].start, found[1].start + 100 * SECOND);
    }

    #[test]
    fn keys_and_clicks_are_no_voice() {
        let mut sound = noise(20.0, 0.001);
        for i in 0..40 {
            add(&mut sound, 5.0 + i as f32 * 0.15, &noise(0.03, 0.3));
        }
        assert!(find(&sound, 0, true).speech.is_empty());
    }

    #[test]
    fn a_loud_room_hides_nothing_louder() {
        let mut sound = noise(20.0, 0.03);
        add(&mut sound, 10.0, &voice(1.0, 0.2));
        let found = find(&sound, 0, true).speech;
        assert!(found.iter().any(|s| s.contains(&(10 * SECOND + SECOND / 2))), "{found:?}");
    }

    #[test]
    fn what_goes_on_waits_for_the_rest() {
        let mut sound = vec![0; 20 * RATE];
        add(&mut sound, 3.0, &voice(1.0, 0.1));
        // Silence at the end: a word could have just begun.
        assert_eq!(find(&sound, 0, false).until, 18 * SECOND);
        add(&mut sound, 15.0, &voice(4.9, 0.1));
        let found = find(&sound, 0, false);
        assert_eq!(found.speech.len(), 1);
        assert!((14 * SECOND..15 * SECOND).contains(&found.until), "{found:?}");
        assert_eq!(find(&sound, 0, true).speech.len(), 2);
    }

    /// Someone who never stops must not hold up the transcript.
    #[test]
    fn long_speech_is_cut_and_nothing_is_lost() {
        let sound = voice(60.0, 0.1);
        let whole = find(&sound, 0, true).speech;
        assert!(whole.iter().all(|s| s.end - s.start <= LONGEST as u64), "{whole:?}");
        assert!(whole.windows(2).all(|w| w[1].start <= w[0].end));
        assert_eq!((whole[0].start, whole[whole.len() - 1].end), (0, 60 * SECOND));

        let first = find(&sound, 0, false);
        assert!(first.until >= 40 * SECOND, "{first:?}");
        // The next look begins exactly there: no word twice, and none lost.
        assert_eq!(first.speech[first.speech.len() - 1].end, first.until);
    }

    #[test]
    fn nothing_is_nothing() {
        assert_eq!(find(&[], 7, true), Found { speech: vec![], until: 7 });
        assert_eq!(find(&[0; 100], 0, false), Found { speech: vec![], until: 0 });
    }

    #[test]
    fn a_line_ends_when_the_other_side_speaks() {
        let s = |from: u64, to: u64| from * SECOND..to * SECOND;
        let mine = vec![s(1, 3), s(4, 6), s(7, 8), s(20, 22)];
        assert_eq!(lines(mine.clone(), &[]), [s(1, 8), s(20, 22)]);
        assert_eq!(lines(mine.clone(), &[SECOND * 6 + 100..SECOND * 6 + 9000]), [s(1, 6), s(7, 8), s(20, 22)]);
        // A "yes" while I speak does not cut me off.
        assert_eq!(lines(mine, &[s(2, 3)]), [s(1, 8), s(20, 22)]);
        assert_eq!(lines(vec![s(0, 10), s(11, 20)], &[]), [s(0, 10), s(11, 20)]);
    }

    /// By hand: what is found in a WAV file, `NOTCH_WAV`.
    /// `cargo test the_speech -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_speech() {
        let bytes = std::fs::read(std::env::var("NOTCH_WAV").unwrap()).unwrap();
        let sound: Vec<i16> = bytes[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let start = std::time::Instant::now();
        let mut at = 0;
        while at < sound.len() {
            let end = (at + 60 * RATE).min(sound.len());
            let found = find(&sound[at..end], at as u64, end == sound.len());
            for s in &found.speech {
                println!("{:.2} {:.2}", s.start as f32 / RATE as f32, s.end as f32 / RATE as f32);
            }
            if end == sound.len() {
                break;
            }
            at = found.until as usize;
        }
        eprintln!("{:?} for {:?}", start.elapsed(), mic::length(&sound));
    }
}
