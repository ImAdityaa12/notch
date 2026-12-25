//! One side of a call, "You" or "Others", from the sound to a WAV file.
//!
//! Each side has a thread of its own, so one that hangs does not stop the
//! other. The file grows while the recording runs: an hour would not fit well
//! in memory, and a crash loses about a second. Both files run on the same
//! clock. Where one side has no sound (its device is being changed, the app is
//! gone), its file gets silence, so the same second is at the same place in
//! both.

use std::{
    fs::File,
    io::{self, BufWriter, Seek, SeekFrom, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

use super::loopback;
use crate::dictation::mic::{self, MicFault, Stream, RATE};

/// How long to wait for sound before looking at what else there is to do.
const WAIT_MS: u32 = 50;
/// The last sound of a recording is still on its way for this long.
const TAIL: Duration = Duration::from_millis(40);
/// The file on the disk is complete this often.
const SAVE: Duration = Duration::from_secs(1);
/// And this often it is written so that it also survives a power cut.
const SYNC: Duration = Duration::from_secs(10);
/// A device that did not open is tried again after this.
const AGAIN: Duration = Duration::from_secs(1);
/// The clocks of two devices never run exactly the same. While one keeps
/// running, its track may be this many samples off before it is put right.
const SLACK: u64 = RATE as u64 / 10;
/// Louder than this is sound, and not a muted microphone.
const SOUND: f32 = 0.0003;

/* ---------- The clock ---------- */

/// The clock Windows stamps sound with, in 100 ns units.
pub fn now() -> u64 {
    let (mut count, mut each) = (0, 1);
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut each);
    }
    (count as u128 * 10_000_000 / each.max(1) as u128) as u64
}

/// The stretches of time that are recorded: everything but the pauses.
#[derive(Default)]
pub struct Timeline {
    /// From and to.
    done: Vec<(u64, u64)>,
    since: Option<u64>,
}

impl Timeline {
    pub fn runs(&self) -> bool {
        self.since.is_some()
    }

    pub fn resume(&mut self, now: u64) {
        self.since.get_or_insert(now);
    }

    pub fn pause(&mut self, now: u64) {
        if let Some(since) = self.since.take() {
            self.done.push((since, now.max(since)));
        }
    }

    /// How long the recording is, in 100 ns units.
    pub fn length(&self, now: u64) -> u64 {
        let done: u64 = self.done.iter().map(|(from, to)| to - from).sum();
        done + self.since.map_or(0, |since| now.saturating_sub(since))
    }

    /// Where sound from this moment belongs: in which stretch, and where in the
    /// file, in samples. None: nowhere, it was a pause.
    fn place(&self, taken: u64) -> Option<(usize, u64)> {
        let mut before = 0;
        let all = self.done.iter().copied().chain(self.since.map(|since| (since, u64::MAX)));
        for (stretch, (from, to)) in all.enumerate() {
            if (from..to).contains(&taken) {
                return Some((stretch, samples(before + taken - from)));
            }
            before += to - from;
        }
        None
    }
}

fn samples(time: u64) -> u64 {
    time * RATE as u64 / 10_000_000
}

/* ---------- The file ---------- */

/// A WAV file that is complete at every `save`.
pub struct Wav {
    out: BufWriter<File>,
    /// In samples.
    len: u64,
}

impl Wav {
    pub fn create(path: &Path) -> io::Result<Self> {
        let mut out = BufWriter::new(File::create_new(path)?);
        out.write_all(&mic::wav(&[]))?;
        Ok(Self { out, len: 0 })
    }

    /// Add the first sound of a device, or after a pause, exactly where it
    /// belongs. What follows is only as right as this: a tenth of a second here
    /// would stay, and answers would come before their questions.
    fn begin(&mut self, at: u64, sound: &[i16]) -> io::Result<()> {
        self.fill(at)?;
        let there = (self.len - at).min(sound.len() as u64);
        self.put(self.len, &sound[there as usize..])
    }

    /// Add the sound that follows, from this place.
    fn put(&mut self, at: u64, sound: &[i16]) -> io::Result<()> {
        if self.len > at + SLACK {
            // Ahead by a tenth of a second: leave a packet out.
            return Ok(());
        }
        if at > self.len + SLACK {
            self.fill(at)?;
        }
        for s in sound {
            self.out.write_all(&s.to_le_bytes())?;
        }
        self.len += sound.len() as u64;
        Ok(())
    }

    /// Silence, up to here.
    fn fill(&mut self, to: u64) -> io::Result<()> {
        let missing = to.saturating_sub(self.len);
        io::copy(&mut io::Read::take(io::repeat(0), missing * 2), &mut self.out)?;
        self.len += missing;
        Ok(())
    }

    /// Write the length into the header, so that the file can be played even
    /// if nothing comes after this.
    fn save(&mut self) -> io::Result<()> {
        // The header counts in 32 bits: 37 hours.
        let bytes = u32::try_from(self.len * 2).unwrap_or(u32::MAX - 36);
        self.out.seek(SeekFrom::Start(4))?;
        self.out.write_all(&(36 + bytes).to_le_bytes())?;
        self.out.seek(SeekFrom::Start(40))?;
        self.out.write_all(&bytes.to_le_bytes())?;
        self.out.seek(SeekFrom::End(0))?;
        Ok(())
    }

    fn sync(&mut self) -> io::Result<()> {
        self.save()?;
        self.out.get_ref().sync_data()
    }
}

/// How long a file from `Wav` is, from its size.
pub fn length(bytes: u64) -> Duration {
    Duration::from_millis(bytes.saturating_sub(44) / 2 * 1000 / RATE as u64)
}

/* ---------- One side ---------- */

/// What to listen to.
#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    /// A Windows device id, or the default microphone.
    Mic(Option<String>),
    /// This process and the ones it started.
    App(u32),
    /// All the PC plays, except Notch.
    Everything,
    /// The same on a Windows that cannot leave anything out.
    Speakers(Option<String>),
}

impl Source {
    /// The microphone is opened the normal way only. Without the driver's
    /// filters, as at the start of a dictation, it would hear the others from
    /// the loudspeakers: one of the filters takes out what the PC plays.
    fn open(&self) -> Result<Stream, &'static str> {
        let stream = match self {
            Self::Mic(device) => {
                let mic = mic::pick(device.as_deref()).and_then(|d| unsafe { Stream::open(&d, false) });
                return mic.map_err(|e| MicFault::from(e).reason());
            }
            Self::App(pid) => loopback::app(*pid),
            Self::Everything => loopback::everything(),
            Self::Speakers(device) => loopback::speakers(device.as_deref()),
        };
        #[cfg(debug_assertions)]
        if let Err(e) = &stream {
            eprintln!("[meeting] {self:?}: {e}");
        }
        stream.map_err(|_| "sound")
    }
}

/// What the thread of one side and the rest of the recording tell each other.
#[derive(Default)]
pub struct Side {
    /// What to record. None: there is nothing now, but there may be later.
    want: Mutex<Option<Source>>,
    trouble: Mutex<Option<&'static str>>,
    /// The loudest moment since the last look. A positive f32: its bits have
    /// the same order as its value.
    level: AtomicU32,
    heard: AtomicBool,
    /// Its file could not be written.
    pub broken: AtomicBool,
}

fn get<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Side {
    pub fn want(&self, source: Option<Source>) {
        *get(&self.want) = source;
    }

    pub fn wanted(&self) -> Option<Source> {
        get(&self.want).clone()
    }

    pub fn say(&self, trouble: Option<&'static str>) {
        *get(&self.trouble) = trouble;
    }

    pub fn trouble(&self) -> Option<&'static str> {
        *get(&self.trouble)
    }

    /// There has been sound, at least once.
    pub fn was_heard(&self) -> bool {
        self.heard.load(Ordering::Relaxed)
    }

    /// How loud it was since the last time this was asked, 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.swap(0, Ordering::Relaxed))
    }

    fn hear(&self, sound: &[i16]) {
        let level = mic::rms(sound);
        self.level.fetch_max(level.to_bits(), Ordering::Relaxed);
        if level > SOUND {
            self.heard.store(true, Ordering::Relaxed);
        }
    }
}

/// Record until `over`, then close the file.
pub fn record(side: &Side, line: &Mutex<Timeline>, over: &AtomicBool, mut file: Wav) -> io::Result<()> {
    let mut open: Option<(Source, Stream)> = None;
    let mut stretch = None;
    let mut again = Instant::now();
    let (mut saved, mut synced) = (Instant::now(), Instant::now());
    loop {
        let last = over.load(Ordering::Acquire);
        if let Some((_, stream)) = &mut open {
            if last {
                std::thread::sleep(TAIL);
            } else {
                stream.wait(WAIT_MS);
            }
            if take(side, stream, line, &mut stretch, &mut file)? {
                // Unplugged, most likely. Windows needs a moment to settle.
                open = None;
                again = Instant::now() + AGAIN / 4;
            }
        } else if !last {
            std::thread::sleep(Duration::from_millis(WAIT_MS as u64));
        }
        if last {
            break;
        }

        // Nothing is open during a pause, the microphone least of all.
        let want = side.wanted().filter(|_| get(line).runs());
        if open.as_ref().map(|(source, _)| source) != want.as_ref() {
            open = None;
            if let Some(source) = want.filter(|_| Instant::now() >= again) {
                match source.open() {
                    Ok(stream) => {
                        side.say(None);
                        stretch = None;
                        open = Some((source, stream));
                    }
                    Err(why) => {
                        side.say(Some(why));
                        again = Instant::now() + AGAIN;
                    }
                }
            }
        }

        if synced.elapsed() >= SYNC {
            file.sync()?;
            (saved, synced) = (Instant::now(), Instant::now());
        } else if saved.elapsed() >= SAVE {
            file.save()?;
            saved = Instant::now();
        }
    }
    drop(open);
    // Both files end at the same moment.
    let end = samples(get(line).length(now()));
    file.fill(end)?;
    file.sync()
}

/// Everything that has arrived, into the file. `stretch`: the one this device
/// already has sound in. True when the device is gone.
fn take(
    side: &Side,
    stream: &mut Stream,
    line: &Mutex<Timeline>,
    stretch: &mut Option<usize>,
    file: &mut Wav,
) -> io::Result<bool> {
    let mut written = Ok(());
    let gone = stream.packets(|taken, sound| {
        let Some((now, at)) = get(line).place(taken) else { return };
        side.hear(sound);
        if written.is_ok() {
            let goes_on = stretch.replace(now) == Some(now);
            written = if goes_on { file.put(at, sound) } else { file.begin(at, sound) };
        }
    });
    written.map(|()| gone.is_err())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: u64 = 10_000_000;

    #[test]
    fn a_pause_takes_no_time() {
        let mut line = Timeline::default();
        assert!(!line.runs());
        line.resume(100 * SECOND);
        // Twice is the same as once.
        line.resume(101 * SECOND);
        assert_eq!(line.length(103 * SECOND), 3 * SECOND);
        line.pause(104 * SECOND);
        line.pause(105 * SECOND);
        assert_eq!(line.length(900 * SECOND), 4 * SECOND);
        line.resume(200 * SECOND);
        assert_eq!(line.length(201 * SECOND), 5 * SECOND);

        assert_eq!(line.place(99 * SECOND), None);
        assert_eq!(line.place(100 * SECOND), Some((0, 0)));
        assert_eq!(line.place(102 * SECOND), Some((0, 2 * RATE as u64)));
        // Said during the pause.
        assert_eq!(line.place(104 * SECOND), None);
        assert_eq!(line.place(150 * SECOND), None);
        assert_eq!(line.place(201 * SECOND), Some((1, 5 * RATE as u64)));
    }

    /// A clock set back never makes a length below zero.
    #[test]
    fn a_pause_before_the_start_is_empty() {
        let mut line = Timeline::default();
        line.resume(5 * SECOND);
        line.pause(4 * SECOND);
        assert_eq!(line.length(9 * SECOND), 0);
    }

    fn file(name: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("notch-test-{}-{name}.wav", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    /// The samples in a file, after checking its header against its size.
    fn read(path: &Path) -> Vec<i16> {
        let bytes = std::fs::read(path).unwrap();
        let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()) as usize;
        assert_eq!((u32_at(4), u32_at(40)), (bytes.len() - 8, bytes.len() - 44));
        assert_eq!(length(bytes.len() as u64).as_millis() as usize, (bytes.len() - 44) / 2 * 1000 / RATE);
        bytes[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect()
    }

    #[test]
    fn missing_sound_becomes_silence() {
        let path = file("gap");
        let mut wav = Wav::create(&path).unwrap();
        wav.put(0, &[7; 160]).unwrap();
        // A little early or late is only the clocks: nothing is cut or added.
        wav.put(150, &[8; 160]).unwrap();
        wav.put(330, &[9; 160]).unwrap();
        wav.save().unwrap();
        assert_eq!(read(&path).len(), 480);
        // The other device took a second to open.
        wav.put(16_000, &[5; 160]).unwrap();
        wav.fill(16_200).unwrap();
        wav.sync().unwrap();
        let all = read(&path);
        assert_eq!(all.len(), 16_200);
        assert_eq!((all[0], all[479], all[480], all[15_999], all[16_000], all[16_159], all[16_160]), (7, 9, 0, 0, 5, 5, 0));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn after_a_pause_the_sound_is_exactly_in_place() {
        let path = file("begin");
        let mut wav = Wav::create(&path).unwrap();
        wav.begin(40, &[1; 160]).unwrap();
        assert_eq!(wav.len, 200);
        // The device needed 50 ms to open.
        wav.begin(1000, &[2; 160]).unwrap();
        // The last packet before the pause reached a little into it.
        wav.begin(1100, &[3; 160]).unwrap();
        wav.begin(1200, &[4; 10]).unwrap();
        wav.sync().unwrap();
        let all = read(&path);
        assert_eq!(all.len(), 1260);
        assert_eq!((all[39], all[40], all[199], all[200], all[999], all[1000]), (0, 1, 1, 0, 0, 2));
        assert_eq!((all[1159], all[1160], all[1259]), (2, 3, 3));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_fast_clock_does_not_run_away() {
        let path = file("fast");
        let mut wav = Wav::create(&path).unwrap();
        // 1% too fast, for a minute: far worse than a real device.
        for i in 0..6000u64 {
            wav.put(i * 160 * 99 / 100, &[1; 160]).unwrap();
        }
        let right = 6000 * 160 * 99 / 100;
        assert!(wav.len.abs_diff(right) <= SLACK + 160, "{} for {right}", wav.len);
        drop(wav);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_recording_is_never_written_over() {
        let path = file("twice");
        Wav::create(&path).unwrap();
        assert!(Wav::create(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_side_reports_its_loudest_moment_once() {
        let side = Side::default();
        side.hear(&[0; 160]);
        assert!(!side.was_heard() && side.level() == 0.0);
        side.hear(&[8000; 160]);
        side.hear(&[100; 160]);
        assert!(side.was_heard());
        assert!((side.level() - 8000.0 / 32768.0).abs() < 1e-4);
        assert_eq!(side.level(), 0.0);
    }

    /// By hand, a side by itself: `NOTCH_SIDE` is "mic:CABLE Output",
    /// "app:1234", "everything" or "speakers:" and a device id, `NOTCH_OUT` the file
    /// and `NOTCH_SECONDS` how long.
    /// `cargo test one_side -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn one_side() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let ask = |name: &str| std::env::var(name).unwrap_or_default();
        let what = ask("NOTCH_SIDE");
        let source = match what.split_once(':') {
            Some(("mic", part)) => {
                // Never another one instead: that may be in a real call.
                Source::Mic(Some(mic::list().into_iter().find(|m| m.name.contains(part)).expect("no such microphone").id))
            },
            Some(("app", pid)) => Source::App(pid.parse().unwrap()),
            Some(("speakers", id)) => Source::Speakers(Some(id.into())),
            _ if what == "everything" => Source::Everything,
            _ => panic!("say which side"),
        };
        let (side, line, over) = (Side::default(), Mutex::new(Timeline::default()), AtomicBool::new(false));
        side.want(Some(source));
        get(&line).resume(now());
        std::thread::scope(|s| {
            s.spawn(|| record(&side, &line, &over, Wav::create(Path::new(&ask("NOTCH_OUT"))).unwrap()).unwrap());
            std::thread::sleep(Duration::from_secs(ask("NOTCH_SECONDS").parse().unwrap_or(5)));
            get(&line).pause(now());
            over.store(true, Ordering::Release);
        });
        println!("{what}: heard {}, trouble {:?}, {} s", side.was_heard(), side.trouble(), get(&line).length(0) / SECOND);
    }
}
