//! Writes a call down, while it runs or afterwards: reads the two sound files
//! as they grow, sends the speech in them to the engine on this PC, adds the
//! lines to the transcript and deletes the sound they came from.
//!
//! Everything it knows is on the disk, in `meeting.json` next to the sound. If
//! Notch or the PC stops, it goes on from there. Sound goes only once its
//! lines are safely written, and one that could not be transcribed is kept.

use std::{
    cell::Cell,
    collections::HashMap,
    ffi::c_void,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use windows::Win32::{
    Foundation::HANDLE,
    System::{
        Ioctl::{FILE_ZERO_DATA_INFORMATION, FSCTL_SET_SPARSE, FSCTL_SET_ZERO_DATA},
        IO::DeviceIoControl,
    },
};

use super::{
    change_about, get, speech, track,
    transcript::{self, Entry, Heard, Who},
    OTHERS, YOU,
};
use crate::{
    dictation::{self, mic::RATE},
    island,
};

/// During a call there is something to do every minute.
const PIECE: u64 = 60 * RATE as u64;
/// And this much is looked at in one go, when there is more.
const WINDOW: u64 = 2 * PIECE;
/// A line that fails this often is left out. The person can try it again.
const TRIES: u32 = 3;
/// How long to wait after the engine failed: twice as long each time.
const AGAIN: Duration = Duration::from_secs(30);
const LONGEST_WAIT: Duration = Duration::from_secs(8 * 60);

/// What is done of a recording, and what is not.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Notes {
    /// The sound stays when it is transcribed.
    pub keep: bool,
    /// How far "You" and "Others" are, in samples.
    pub done: [u64; 2],
    /// Lines that failed. Their sound is still there.
    pub gaps: Vec<Gap>,
    pub finished: bool,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Gap {
    /// 0 for "You", 1 for "Others".
    side: usize,
    from: u64,
    to: u64,
}

const FILES: [&str; 2] = [YOU, OTHERS];
const WHO: [Who; 2] = [Who::You, Who::Others];

impl Notes {
    /// How much is not transcribed, in samples, of a recording this long.
    pub fn left(&self, length: u64) -> u64 {
        if self.finished {
            return 0;
        }
        let gaps: u64 = self.gaps.iter().map(|g| g.to - g.from).sum();
        length.saturating_sub(self.done[0].min(self.done[1])) + gaps
    }
}

/* ---------- One recording ---------- */

/// The engine: the words in this sound, none, or why it failed.
type Listen<'a> = &'a mut dyn FnMut(&[i16]) -> Result<Option<String>, &'static str>;

#[derive(PartialEq, Debug)]
enum Step {
    /// There is not enough new sound yet.
    Wait,
    /// Something was done, and there may be more.
    More,
    /// Everything is transcribed, or left out.
    End,
    Failed(&'static str),
}

struct Job {
    folder: PathBuf,
    notes: Notes,
    /// What "Others" said lately, to know an echo by.
    heard: Vec<Heard>,
    /// How often the line it is at has failed.
    tries: u32,
    /// The last line was left out. If the next one fails too, it is not the
    /// line but the engine, and there is no use in going on.
    left_out: bool,
}

impl Job {
    fn new(folder: PathBuf, notes: Notes) -> Self {
        Self { folder, notes, heard: Vec::new(), tries: 0, left_out: false }
    }

    fn up_to(&self) -> u64 {
        self.notes.done[0].min(self.notes.done[1])
    }

    fn length(&self, side: usize) -> u64 {
        fs::metadata(self.folder.join(FILES[side])).map_or(0, |m| track::length_in_samples(m.len()))
    }

    /// Transcribe the next minute or two. `over`: the files are complete.
    fn step(&mut self, over: bool, listen: Listen) -> io::Result<Step> {
        let length = [self.length(0), self.length(1)];
        let done = self.notes.done;
        let from = done[0].min(done[1]);
        if over && (0..2).all(|s| done[s] >= length[s]) {
            return Ok(Step::End);
        }
        if !over && length[0].min(length[1]).saturating_sub(from) < PIECE {
            return Ok(Step::Wait);
        }
        let mut found = [speech::Found::default(), speech::Found::default()];
        let mut last = [false; 2];
        for s in 0..2 {
            let end = length[s].min(from + WINDOW).max(done[s]);
            last[s] = over && end >= length[s];
            let sound = if end > done[s] { read(&self.folder.join(FILES[s]), done[s]..end)? } else { Vec::new() };
            found[s] = speech::find(&sound, done[s], last[s]);
        }
        let [mut you, mut others] = found;
        let lines = speech::lines(std::mem::take(&mut others.speech), &you.speech);
        let mut mine = speech::lines(std::mem::take(&mut you.speech), &lines);

        // The others first: what they said is needed to know an echo by.
        let mut entries = Vec::new();
        let mut failed = None;
        for span in lines {
            match self.line(1, &span, &mut entries, listen)? {
                Ok(Some(text)) => self.heard.push(Heard { span, text }),
                Ok(None) => {}
                Err(why) => {
                    failed = Some(why);
                    others.until = span.start;
                    break;
                }
            }
        }
        if failed.is_some() || !last[1] {
            // The rest of mine waits until the others are there.
            if let Some(i) = mine.iter().position(|m| m.end > others.until) {
                you.until = you.until.min(mine[i].start);
                mine.truncate(i);
            }
        }
        for span in mine {
            if let Err(why) = self.line(0, &span, &mut entries, listen)? {
                you.until = span.start;
                failed = failed.or(Some(why));
                break;
            }
        }

        entries.sort_by_key(|e| e.at);
        self.notes.done = [you.until.max(done[0]), others.until.max(done[1])];
        self.save(&entries)?;
        let from = self.up_to();
        self.heard.retain(|h| h.span.end + WINDOW > from);
        Ok(failed.map_or(Step::More, Step::Failed))
    }

    /// One line. The inner error: it failed, and should be tried again.
    fn line(
        &mut self,
        side: usize,
        span: &speech::Span,
        entries: &mut Vec<Entry>,
        listen: Listen,
    ) -> io::Result<Result<Option<String>, &'static str>> {
        let sound = read(&self.folder.join(FILES[side]), span.clone())?;
        let at = span.start / RATE as u64;
        let text = match listen(&sound) {
            Ok(text) => text,
            Err(why) => {
                self.tries += 1;
                if self.tries < TRIES || self.left_out {
                    return Ok(Err(why));
                }
                (self.tries, self.left_out) = (0, true);
                self.notes.gaps.push(Gap { side, from: span.start, to: span.end });
                entries.push(Entry { at, who: WHO[side], text: transcript::MISSING.into() });
                return Ok(Ok(None));
            }
        };
        (self.tries, self.left_out) = (0, false);
        let text = match text {
            Some(text) if side == 0 => transcript::without_echo(span, &text, &self.heard),
            text => text,
        };
        if let Some(text) = &text {
            entries.push(Entry { at, who: WHO[side], text: text.clone() });
        }
        Ok(Ok(text))
    }

    /// Try the lines that were left out once more.
    fn fill_gaps(&mut self, listen: Listen) -> io::Result<Option<&'static str>> {
        let mut failed = None;
        for gap in self.notes.gaps.clone() {
            match listen(&read(&self.folder.join(FILES[gap.side]), gap.from..gap.to)?) {
                Ok(text) => {
                    let at = gap.from / RATE as u64;
                    let entry = Entry { at, who: WHO[gap.side], text: text.unwrap_or_default() };
                    self.notes.gaps.retain(|g| *g != gap);
                    self.save(&[entry])?;
                }
                Err(why) => failed = Some(why),
            }
        }
        Ok(failed)
    }

    /// First the words, then how far they are, and only then the sound goes.
    fn save(&self, entries: &[Entry]) -> io::Result<()> {
        // The meeting may have been deleted meanwhile, and must not come back.
        let jobs = jobs();
        if !jobs.contains_key(&self.folder) {
            return Err(io::ErrorKind::NotFound.into());
        }
        if !entries.is_empty() {
            transcript::add(&self.folder, &title(&self.folder), entries)?;
        }
        change_about(&self.folder, |a| a.notes = Some(self.notes.clone()))?;
        // A recording in which nothing was understood is kept whole.
        if !self.notes.keep && transcript::has_words(&self.folder) {
            for (side, name) in FILES.iter().enumerate() {
                // Where the disk cannot do this, the sound goes at the end.
                let _ = clear(&self.folder.join(name), &self.gone(side));
            }
        }
        Ok(())
    }

    /// The parts of a side that are done with.
    fn gone(&self, side: usize) -> Vec<speech::Span> {
        let mut from = 0;
        let mut out = Vec::new();
        let mut gaps: Vec<&Gap> = self.notes.gaps.iter().filter(|g| g.side == side).collect();
        gaps.sort_by_key(|g| g.from);
        for gap in gaps {
            out.push(from..gap.from);
            from = gap.to;
        }
        out.push(from..self.notes.done[side]);
        out.retain(|r| r.start < r.end);
        out
    }

    /// Nothing is left to do: note it, and delete the sound.
    fn finish(&mut self) -> io::Result<()> {
        self.notes.finished = true;
        let length = self.length(0).max(self.length(1));
        let jobs = jobs();
        if !jobs.contains_key(&self.folder) {
            return Ok(());
        }
        change_about(&self.folder, |a| {
            a.notes = Some(self.notes.clone());
            a.length_ms = a.length_ms.max(track::ms(length));
        })?;
        if !self.notes.keep && transcript::has_words(&self.folder) {
            for name in FILES {
                let _ = fs::remove_file(self.folder.join(name));
            }
        }
        Ok(())
    }
}

/// "Zoom, 2026-12-25 14:30", from the folder's name.
pub fn title(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let when = match name.split_once(' ') {
        Some((day, time)) if time.len() == 8 => format!("{day} {}", time[..5].replace('-', ":")),
        _ => name.to_string(),
    };
    match super::about(folder).app {
        Some(app) => format!("{app}, {when}"),
        None => format!("Call, {when}"),
    }
}

fn read(path: &Path, span: speech::Span) -> io::Result<Vec<i16>> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(44 + span.start * 2))?;
    let mut bytes = Vec::new();
    file.take((span.end - span.start) * 2).read_to_end(&mut bytes)?;
    Ok(bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())
}

/// Take sound out of a file that may still be growing. Its place becomes
/// silence that needs no room on the disk, so everything else stays where it
/// was, and the file can still be played.
fn clear(path: &Path, parts: &[speech::Span]) -> io::Result<()> {
    let file = OpenOptions::new().write(true).open(path)?;
    let tell = |code: u32, data: Option<*const c_void>, size: usize| unsafe {
        DeviceIoControl(HANDLE(file.as_raw_handle()), code, data, size as u32, None, 0, Some(&mut 0), None)
    };
    tell(FSCTL_SET_SPARSE, None, 0)?;
    for part in parts {
        let zero = FILE_ZERO_DATA_INFORMATION {
            FileOffset: 44 + part.start as i64 * 2,
            BeyondFinalZero: 44 + part.end as i64 * 2,
        };
        tell(FSCTL_SET_ZERO_DATA, Some((&raw const zero).cast()), size_of_val(&zero))?;
    }
    Ok(())
}

/* ---------- The work ---------- */

/// How it goes, for the island.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Status {
    /// Transcribed up to here, in ms.
    pub up_to_ms: u64,
    /// Why it does not go on right now.
    pub trouble: Option<&'static str>,
}

/// The recordings being transcribed, by folder.
static JOBS: Mutex<Option<HashMap<PathBuf, Status>>> = Mutex::new(None);

/// Also held while files are written or deleted.
struct Jobs(MutexGuard<'static, Option<HashMap<PathBuf, Status>>>);

impl std::ops::Deref for Jobs {
    type Target = HashMap<PathBuf, Status>;
    fn deref(&self) -> &Self::Target {
        self.0.as_ref().unwrap()
    }
}

impl std::ops::DerefMut for Jobs {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_mut().unwrap()
    }
}

fn jobs() -> Jobs {
    let mut jobs = get(&JOBS);
    jobs.get_or_insert_default();
    Jobs(jobs)
}

pub fn status(folder: &Path) -> Option<Status> {
    jobs().get(folder).cloned()
}

/// End the work on this recording, and do this before anything else is
/// written for it.
pub fn forget(folder: &Path, then: impl FnOnce()) {
    let mut jobs = jobs();
    jobs.remove(folder);
    then();
}

/// Transcribe a recording, on this thread. `over` says when its files are
/// complete; until then it follows them. `told` is called when there is news.
pub fn work(app: &AppHandle, folder: PathBuf, notes: Notes, over: impl Fn() -> bool, told: impl Fn()) {
    /// Takes it off the list even if the work panics.
    struct Leave(PathBuf);
    impl Drop for Leave {
        fn drop(&mut self) {
            jobs().remove(&self.0);
        }
    }
    if jobs().insert(folder.clone(), Status::default()).is_some() {
        return;
    }
    let _leave = Leave(folder.clone());
    let mut job = Job::new(folder, notes);
    let say = |job: &Job, trouble| {
        let done = job.up_to();
        if let Some(s) = jobs().get_mut(&job.folder) {
            *s = Status { up_to_ms: track::ms(done), trouble };
        }
        told();
    };
    say(&job, None);

    let spent = Cell::new(Duration::ZERO);
    let mut listen = |sound: &[i16]| {
        // A dictation goes first, and a game or a video gets the graphics card
        // to itself, as it does otherwise.
        while dictation::is_busy() || island::is_hidden(app) {
            thread::sleep(Duration::from_millis(100));
        }
        let speech = dictation::Speech::new(app);
        if let Some(why) = speech.lacks() {
            return Err(why);
        }
        let start = Instant::now();
        let words = speech.words(sound);
        spent.set(spent.get() + start.elapsed());
        words.map(|w| w.map(|w| dictation::put_right(app, &w)))
    };
    // Also ends when the meeting is deleted.
    let pause = |job: &Job, time: Duration, enough: &dyn Fn() -> bool| {
        let start = Instant::now();
        while start.elapsed() < time && !enough() && jobs().contains_key(&job.folder) {
            thread::sleep(Duration::from_millis(250));
        }
    };

    let mut speed = Speed::default();
    let mut failures = 0;
    while jobs().contains_key(&job.folder) {
        let ended = over();
        if !ended && speed.is_low() {
            // It would slow the call down, and not keep up with it either.
            say(&job, Some("later"));
            pause(&job, Duration::MAX, &over);
            continue;
        }
        let before = job.up_to();
        let step = job.step(ended, &mut listen);
        let sound = Duration::from_millis(track::ms(job.up_to() - before));
        let spent = spent.take();
        #[cfg(debug_assertions)]
        if !matches!(step, Ok(Step::Wait)) {
            eprintln!("[meeting] transcript: {step:?} up to {} s, {sound:?} of sound in {spent:?}", job.up_to() / RATE as u64);
        }
        if !sound.is_zero() {
            failures = 0;
        }
        match step {
            Ok(Step::Wait) => pause(&job, Duration::from_secs(1), &over),
            Ok(Step::More) => {
                speed.note(spent, sound);
                say(&job, None);
            }
            Ok(Step::Failed(why)) => {
                failures += 1;
                say(&job, Some(why));
                if !ended {
                    pause(&job, (AGAIN * 2u32.pow(failures.min(5) - 1)).min(LONGEST_WAIT), &over);
                } else if failures > TRIES {
                    // It stays as it is, and the person can try again.
                    return;
                } else {
                    pause(&job, Duration::from_secs(1), &|| false);
                }
            }
            Ok(Step::End) => {
                if job.fill_gaps(&mut listen).is_ok() && job.notes.gaps.is_empty() {
                    let _ = job.finish();
                }
                return;
            }
            Err(_e) => {
                #[cfg(debug_assertions)]
                eprintln!("[meeting] transcript: {_e}");
                if ended {
                    return;
                }
                say(&job, Some("disk"));
                pause(&job, AGAIN, &over);
            }
        }
    }
}

/// Whether this PC can transcribe a call while it runs.
#[derive(Default)]
struct Speed {
    slow: u32,
}

impl Speed {
    /// Half the time leaves room for the call, and for a dictation. Once does
    /// not count: the engine had to be started.
    fn note(&mut self, spent: Duration, sound: Duration) {
        self.slow = if spent * 2 > sound { self.slow + 1 } else { 0 };
    }

    fn is_low(&self) -> bool {
        self.slow >= 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dictation::mic, meeting::speech::tests::voice};

    const SECOND: usize = RATE;

    /// A folder with a voice at these seconds, for 2 seconds each: "You" and
    /// "Others".
    fn meeting(name: &str, length: usize, at: [&[usize]; 2]) -> Job {
        let folder = std::env::temp_dir().join(format!("notch-test-{}-{name}", std::process::id())).join("2026-12-25 14-30-05");
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let word = voice(2.0, 0.1);
        for (name, at) in FILES.iter().zip(at) {
            let mut sound = vec![0i16; length * SECOND];
            for &at in at {
                sound[at * SECOND..at * SECOND + word.len()].copy_from_slice(&word);
            }
            fs::write(folder.join(name), mic::wav(&sound)).unwrap();
        }
        jobs().insert(folder.clone(), Status::default());
        Job::new(folder, Notes::default())
    }

    fn clean_up(job: &Job) {
        jobs().remove(&job.folder);
        fs::remove_dir_all(job.folder.parent().unwrap()).unwrap();
    }

    fn said(job: &Job) -> Vec<(u64, Who, String)> {
        let text = fs::read_to_string(job.folder.join(transcript::FILE)).unwrap_or_default();
        text.lines().filter_map(Entry::read).map(|e| (e.at, e.who, e.text)).collect()
    }

    fn loud(job: &Job, side: usize) -> Vec<bool> {
        let all = read(&job.folder.join(FILES[side]), 0..job.length(side)).unwrap();
        all.chunks(SECOND).map(|c| mic::rms(c) > 0.01).collect()
    }

    /// Step until there is nothing to do, with an engine that says "Line 1."
    /// and so on.
    fn run(job: &mut Job, over: bool, mut fails: impl FnMut(u32) -> bool) -> Step {
        let mut count = 0;
        loop {
            let step = job
                .step(over, &mut |sound| {
                    assert!(!sound.is_empty() && sound.len() <= speech::LONGEST);
                    count += 1;
                    if fails(count) { Err("engine") } else { Ok(Some(format!("Line number {count} here."))) }
                })
                .unwrap();
            if step != Step::More {
                return step;
            }
        }
    }

    #[test]
    fn a_call_is_written_down_and_its_sound_goes() {
        let mut job = meeting("whole", 200, [&[10, 70, 150], &[20, 130, 197]]);
        assert_eq!(run(&mut job, true, |_| false), Step::End);
        let order: Vec<_> = said(&job).into_iter().map(|(at, who, _)| (at, who)).collect();
        use Who::*;
        assert_eq!(order, [(9, You), (19, Others), (69, You), (129, Others), (149, You), (196, Others)]);
        assert!(!loud(&job, 0).contains(&true) && !loud(&job, 1).contains(&true));
        job.finish().unwrap();
        assert!(!job.folder.join(YOU).exists() && !job.folder.join(OTHERS).exists());
        let about = super::super::about(&job.folder);
        assert_eq!((about.length_ms, about.notes.unwrap().left(0)), (200_000, 0));
        clean_up(&job);
    }

    #[test]
    fn it_follows_a_call_that_goes_on() {
        let mut job = meeting("live", 50, [&[10], &[20]]);
        assert_eq!(run(&mut job, false, |_| panic!()), Step::Wait);
        // More came in; the last words may not be over yet.
        job = meeting("live", 70, [&[10, 68], &[20]]);
        assert_eq!(run(&mut job, false, |_| false), Step::Wait);
        assert_eq!(said(&job).len(), 2);
        assert!((60 * SECOND as u64..68 * SECOND as u64).contains(&job.up_to()), "{:?}", job.notes);
        // What is not done is still there, and only that.
        assert_eq!(loud(&job, 0).iter().filter(|l| **l).count(), 2);

        // Notch stopped, and goes on from the disk.
        let notes = super::super::about(&job.folder).notes.unwrap();
        let mut job = Job::new(job.folder.clone(), notes);
        assert_eq!(run(&mut job, true, |_| false), Step::End);
        assert_eq!(said(&job).iter().map(|s| s.0).collect::<Vec<_>>(), [9, 19, 67]);
        clean_up(&job);
    }

    #[test]
    fn a_line_that_fails_is_kept_for_later() {
        let mut job = meeting("gap", 100, [&[30], &[10, 50, 80]]);
        // The second line fails, however often it is tried: the quiet one.
        let path = job.folder.join(OTHERS);
        let mut sound = read(&path, 0..job.length(1)).unwrap();
        sound[45 * SECOND..60 * SECOND].iter_mut().for_each(|s| *s /= 4);
        fs::write(&path, mic::wav(&sound)).unwrap();
        let mut tries = 0;
        while job
            .step(true, &mut |sound| {
                tries += 1;
                if mic::loudest(sound) < 0.03 { Err("refused") } else { Ok(Some(format!("Line {tries}."))) }
            })
            .unwrap()
            != Step::End
        {}
        assert_eq!(job.notes.gaps.len(), 1);
        assert_eq!(said(&job).iter().filter(|s| s.2 == transcript::MISSING).map(|s| s.0).collect::<Vec<_>>(), [49]);
        // Its sound is the only one left.
        assert_eq!(loud(&job, 1).iter().enumerate().filter(|(_, l)| **l).map(|(i, _)| i).collect::<Vec<_>>(), [50, 51]);
        assert_eq!(job.notes.left(100 * SECOND as u64), job.notes.gaps[0].to - job.notes.gaps[0].from);

        assert_eq!(job.fill_gaps(&mut |_| Err("engine")).unwrap(), Some("engine"));
        assert_eq!(job.fill_gaps(&mut |_| Ok(Some("At last.".into()))).unwrap(), None);
        assert!(job.notes.gaps.is_empty() && said(&job).contains(&(49, Who::Others, "At last.".into())));
        clean_up(&job);
    }

    #[test]
    fn a_broken_engine_loses_nothing() {
        let mut job = meeting("broken", 100, [&[30, 60], &[10, 50, 80]]);
        for _ in 0..20 {
            assert_eq!(run(&mut job, true, |_| true), Step::Failed("engine"));
        }
        // One line was given up. After that it is clear what is wrong.
        assert_eq!(job.notes.gaps.len(), 1);
        assert!(job.up_to() < 30 * SECOND as u64);
        assert_eq!([loud(&job, 0), loud(&job, 1)].concat().iter().filter(|l| **l).count(), 10);
        clean_up(&job);
    }

    #[test]
    fn sound_stays_when_it_should() {
        // Asked for.
        let mut job = meeting("keep", 70, [&[10], &[20]]);
        job.notes.keep = true;
        assert_eq!(run(&mut job, true, |_| false), Step::End);
        job.finish().unwrap();
        assert_eq!(loud(&job, 0).iter().filter(|l| **l).count(), 2);
        // Nothing was understood.
        let mut job = meeting("keep", 70, [&[10], &[20]]);
        while job.step(true, &mut |_| Ok(None)).unwrap() != Step::End {}
        job.finish().unwrap();
        assert_eq!(loud(&job, 1).iter().filter(|l| **l).count(), 2);
        assert!(!job.folder.join(transcript::FILE).exists());
        // Deleted while it was being transcribed.
        forget(&job.folder, || ());
        job.notes = Notes::default();
        assert!(job.step(true, &mut |_| Ok(Some("Hi.".into()))).is_err());
        assert!(!job.folder.join(transcript::FILE).exists());
        clean_up(&job);
    }

    #[test]
    fn the_title_says_what_and_when() {
        assert_eq!(title(Path::new("nowhere/2026-12-25 14-30-05")), "Call, 2026-12-25 14:30");
        assert_eq!(title(Path::new("nowhere/Kickoff")), "Call, Kickoff");
    }

    #[test]
    fn a_slow_pc_waits_for_the_end_of_the_call() {
        let s = Duration::from_secs;
        let mut speed = Speed::default();
        speed.note(s(50), s(60));
        speed.note(s(4), s(60));
        speed.note(s(50), s(60));
        assert!(!speed.is_low());
        speed.note(s(90), s(60));
        assert!(speed.is_low());
    }

    /// By hand, with the real engine: transcribe a copy of the recording in the
    /// folder `NOTCH_CALL`, `you.wav` and `others.wav`, into `NOTCH_OUT`.
    /// `cargo test a_recorded_call -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_recorded_call() {
        let ask = |name: &str| std::env::var(name).unwrap_or_default();
        let out = PathBuf::from(ask("NOTCH_OUT"));
        fs::create_dir_all(&out).unwrap();
        for name in FILES {
            fs::copy(Path::new(&ask("NOTCH_CALL")).join(name), out.join(name)).unwrap();
        }
        let _ = fs::remove_file(out.join(transcript::FILE));
        let home = PathBuf::from(ask("LOCALAPPDATA")).join("dev.imadityaa12.notch").join("dictation");
        let model = std::env::var("NOTCH_MODEL").unwrap_or("ggml-hindi2hinglish-apex-q5_0.bin".into());
        let speech = dictation::Speech::at(&home, &model);
        jobs().insert(out.clone(), Status::default());
        let mut job = Job::new(out, Notes::default());
        let (mut lines, mut none, mut sent, start) = (0, 0, 0, Instant::now());
        while job
            .step(true, &mut |sound| {
                lines += 1;
                sent += sound.len();
                let words = speech.words(sound);
                none += matches!(words, Ok(None)) as u32;
                words
            })
            .unwrap()
            != Step::End
        {}
        println!("{lines} lines, {none} without words, {} s of sound sent, in {:?}", sent / RATE, start.elapsed());
        println!("gaps {:?}, left {}", job.notes.gaps, job.notes.left(job.length(0)));
    }
}
