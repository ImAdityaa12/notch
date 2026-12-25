//! The microphone, as 16 kHz mono, which is what speech models take. Windows
//! does the converting. The sound stays in memory.
//!
//! Laptop microphones run through the driver's own noise and echo filters, and
//! those can give pure silence while they start: half a second on the laptop
//! this was measured on. Someone who talks as soon as they see the wave would
//! lose a word. So the microphone is opened twice, first without the filters
//! ("raw") for that opening, and then the normal way for everything after it.

use std::time::Duration;

use serde::Serialize;
use windows::{
    core::{Error, Interface, HSTRING},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::{CloseHandle, E_ACCESSDENIED, ERROR_NOT_FOUND, HANDLE},
        Media::Audio::{
            eCapture, eConsole, AudioCategory_Other, AudioClientProperties, IAudioCaptureClient, IAudioClient,
            IAudioClient2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
            AUDCLNT_E_DEVICE_IN_USE, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDCLNT_STREAMOPTIONS_RAW,
            DEVICE_STATE_ACTIVE, WAVEFORMATEX, WAVE_FORMAT_PCM,
        },
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ},
            Threading::{CreateEventW, WaitForSingleObject},
        },
    },
};

pub const RATE: usize = 16_000;
/// The buffer Windows keeps for us, in 100 ns units. A second, because opening
/// the normal stream holds up emptying the raw one for a moment.
const BUFFER: i64 = 10_000_000;
/// The raw stream gets this long, in milliseconds, for its first sound before
/// the normal one is opened too.
const FIRST_MS: u32 = 50;
/// The normal stream takes over after this many samples, even if it is still
/// silent: then the room is.
const OPENING: usize = RATE;
/// Muted samples are not all 0: Windows' converter turns some into 1 or -1.
const MUTED: u16 = 2;
/// Nothing in the normal sound is louder than this: nobody spoke, or the
/// microphone is muted.
const SILENT: f32 = 0.0003;
/// The same for raw sound, which has the noise of the room in it: up to 0.002
/// in a quiet one.
const ROOM: f32 = 0.005;
/// How often to look at the keys, at least.
const POLL_MS: u32 = 10;
/// One level reading covers this many samples: 20 a second.
const LEVEL: usize = RATE / 20;

#[derive(Debug, PartialEq)]
pub enum MicFault {
    /// No microphone at all.
    None,
    /// Windows' privacy settings keep apps from it.
    Blocked,
    /// Another app holds it for itself alone.
    Busy,
    Other,
}

impl MicFault {
    /// As the UI knows it.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::None => "no-mic",
            Self::Blocked => "mic-blocked",
            Self::Busy => "mic-busy",
            Self::Other => "mic",
        }
    }
}

impl From<Error> for MicFault {
    fn from(e: Error) -> Self {
        match e.code() {
            E_ACCESSDENIED => Self::Blocked,
            AUDCLNT_E_DEVICE_IN_USE => Self::Busy,
            c if c == ERROR_NOT_FOUND.to_hresult() => Self::None,
            _ => Self::Other,
        }
    }
}

/// One to pick in settings.
#[derive(Serialize, Debug)]
pub struct Microphone {
    /// Windows' own name for it, which stays the same.
    pub id: String,
    pub name: String,
}

/// The microphones that are plugged in and turned on.
pub fn list() -> Vec<Microphone> {
    let all = || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let mut out = Vec::new();
        for i in 0..devices.GetCount()? {
            let Ok(device) = devices.Item(i) else { continue };
            if let (Some(id), Some(name)) = (id(&device), name(&device)) {
                out.push(Microphone { id, name });
            }
        }
        out.sort_by_key(|m| m.name.to_lowercase());
        windows::core::Result::Ok(out)
    };
    all().unwrap_or_default()
}

pub struct Recording {
    pub samples: Vec<i16>,
    /// How many of them, at the start, are raw.
    opening: usize,
    /// What Windows calls the microphone.
    pub device: String,
}

impl Recording {
    /// Nobody spoke, or the microphone heard nothing.
    pub fn is_silent(&self) -> bool {
        let (raw, normal) = self.samples.split_at(self.opening);
        loudest(raw) < ROOM && loudest(normal) < SILENT
    }
}

/// What happens while recording, told to the caller.
pub trait Listener {
    /// Sound is really arriving.
    fn started(&mut self);
    /// How loud the last 50 ms were, 0 to 1.
    fn level(&mut self, level: f32);
    /// Asked every few milliseconds, with the samples so far.
    fn go_on(&mut self, samples: usize) -> bool;
}

/// One way of listening to the microphone, or to what the PC plays
/// (meeting/track.rs). Stops however the recording ends, so the microphone
/// never stays open.
pub struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    ready: HANDLE,
    samples: Vec<i16>,
    /// When the first sample was taken, on Windows' clock, in 100 ns units.
    since: u64,
    /// Only for the raw one.
    rumble: Option<Rumble>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.ready);
        }
    }
}

impl Stream {
    /// Open the microphone and start listening. `raw`: without the driver's
    /// filters, which not every microphone allows.
    pub unsafe fn open(device: &IMMDevice, raw: bool) -> windows::core::Result<Self> {
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            if raw {
                client.cast::<IAudioClient2>()?.SetClientProperties(&AudioClientProperties {
                    cbSize: size_of::<AudioClientProperties>() as u32,
                    bIsOffload: false.into(),
                    eCategory: AudioCategory_Other,
                    Options: AUDCLNT_STREAMOPTIONS_RAW,
                })?;
            }
            let mut stream = Self::start(client, 0)?;
            stream.rumble = raw.then(Rumble::default);
            Ok(stream)
        }
    }

    /// Start listening. `flags`: Windows' options, on top of the usual ones.
    pub unsafe fn start(client: IAudioClient, flags: u32) -> windows::core::Result<Self> {
        unsafe {
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: 1,
                nSamplesPerSec: RATE as u32,
                nAvgBytesPerSec: RATE as u32 * 2,
                nBlockAlign: 2,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
                    | flags,
                BUFFER,
                0,
                &format,
                None,
            )?;
            let stream = Self {
                capture: client.GetService()?,
                client,
                ready: CreateEventW(None, false, false, None)?,
                samples: Vec::new(),
                since: 0,
                rumble: None,
            };
            stream.client.SetEventHandle(stream.ready)?;
            stream.client.Start()?;
            Ok(stream)
        }
    }

    /// Until there is new sound, or this many milliseconds.
    pub fn wait(&self, ms: u32) {
        unsafe {
            WaitForSingleObject(self.ready, ms);
        }
    }

    /// Hand over everything that has arrived, packet by packet, each with when
    /// its first sample was taken: on Windows' clock, in 100 ns units.
    pub fn packets(&mut self, mut each: impl FnMut(u64, &[i16])) -> windows::core::Result<()> {
        let mut silence = Vec::new();
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags, mut taken) = (std::ptr::null_mut(), 0, 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut taken))?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    silence.resize(frames as usize, 0);
                    each(taken, &silence);
                } else {
                    each(taken, std::slice::from_raw_parts(data.cast::<i16>(), frames as usize));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }

    /// Move everything that has arrived into `samples`.
    fn drain(&mut self) -> windows::core::Result<()> {
        let mut samples = std::mem::take(&mut self.samples);
        let mut since = self.since;
        let before = samples.len();
        let done = self.packets(|taken, sound| {
            if samples.is_empty() {
                since = taken;
            }
            samples.extend_from_slice(sound);
        });
        if let Some(rumble) = &mut self.rumble {
            rumble.remove(&mut samples[before..]);
        }
        (self.samples, self.since) = (samples, since);
        done
    }
}

/// The microphone with this Windows device id. The default one is used without
/// an id, and while that one is not plugged in.
pub fn pick(device: Option<&str>) -> windows::core::Result<IMMDevice> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let picked = device
            .and_then(|id| devices.GetDevice(&HSTRING::from(id)).ok())
            .filter(|d| d.GetState().is_ok_and(|s| s == DEVICE_STATE_ACTIVE));
        match picked {
            Some(device) => Ok(device),
            None => devices.GetDefaultAudioEndpoint(eCapture, eConsole),
        }
    }
}

/// Record until the listener says stop. `device` is a Windows device id, as in
/// `pick`.
pub fn record(device: Option<&str>, listener: &mut dyn Listener) -> Result<Recording, MicFault> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let device = pick(device)?;
        let mut started = false;
        // Without it the start may be silent, but the recording still works.
        let mut opening = Stream::open(&device, true).ok();
        if let Some(raw) = &mut opening {
            raw.wait(FIRST_MS);
            if raw.drain().is_ok() && !raw.samples.is_empty() {
                started = true;
                listener.started();
            }
        }
        let mut stream = Stream::open(&device, false)?;
        stream.samples.reserve(RATE * 15);
        let mut joined = 0;
        let mut told = 0;
        loop {
            let so_far = &opening.as_ref().unwrap_or(&stream).samples;
            if !listener.go_on(so_far.len()) {
                break;
            }
            stream.wait(POLL_MS);
            let gone = stream.drain().is_err() | opening.as_mut().is_some_and(|raw| raw.drain().is_err());
            if let Some(raw) = &opening {
                if let Some(at) = awake(&stream.samples) {
                    joined = until(raw, &stream, at);
                    stream.samples.splice(..at, raw.samples[..joined].iter().copied());
                    opening = None;
                }
            }
            let so_far = &opening.as_ref().unwrap_or(&stream).samples;
            if gone {
                // Unplugged in the middle: use what was said so far.
                if so_far.is_empty() {
                    return Err(MicFault::Other);
                }
                break;
            }
            if !started && !so_far.is_empty() {
                started = true;
                listener.started();
            }
            if so_far.len().saturating_sub(told) >= LEVEL {
                listener.level(rms(&so_far[so_far.len() - LEVEL..]));
                told = so_far.len();
            }
        }
        // The end of the last word may still be waiting.
        let mut last = opening.filter(|raw| !raw.samples.is_empty()).unwrap_or(stream);
        let _ = last.drain();
        let samples = std::mem::take(&mut last.samples);
        let opening = if last.rumble.is_some() { samples.len() } else { joined };
        drop(last);
        Ok(Recording { samples, opening, device: name(&device).unwrap_or_default() })
    }
}

/// Where the normal stream has really begun to hear: at its first sound, or
/// here, when it was silent for longer than any filter takes to start.
fn awake(samples: &[i16]) -> Option<usize> {
    let sound = samples.iter().position(|s| s.unsigned_abs() > MUTED);
    sound.or((samples.len() >= OPENING).then_some(samples.len()))
}

/// How much of the raw sound comes before the normal stream's sample `at`.
fn until(raw: &Stream, normal: &Stream, at: usize) -> usize {
    before(normal.since as i64 - raw.since as i64, at).min(raw.samples.len())
}

/// `later`: how much later the normal sound begins, in 100 ns units.
fn before(later: i64, at: usize) -> usize {
    usize::try_from(later * RATE as i64 / 10_000_000 + at as i64).unwrap_or(0)
}

/// Takes out what is too low for a voice, below about 80 Hz: fans, the desk,
/// and the jolt of a microphone switching on. In raw sound it can be louder
/// than the rest of a quiet room. A first-order high-pass filter.
#[derive(Default)]
struct Rumble {
    last: Option<f32>,
    out: f32,
}

impl Rumble {
    fn remove(&mut self, samples: &mut [i16]) {
        const KEEP: f32 = 0.969;
        for s in samples {
            let new = *s as f32;
            self.out = KEEP * (self.out + new - self.last.unwrap_or(new));
            self.last = Some(new);
            *s = self.out as i16;
        }
    }
}

pub fn name(device: &IMMDevice) -> Option<String> {
    let value = unsafe { device.OpenPropertyStore(STGM_READ).ok()?.GetValue(&PKEY_Device_FriendlyName).ok()? };
    Some(value.to_string()).filter(|n| !n.is_empty())
}

pub fn id(device: &IMMDevice) -> Option<String> {
    unsafe {
        let raw = device.GetId().ok()?;
        let id = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0.cast()));
        id
    }
}

/* ---------- About the sound ---------- */

/// Loudness of a stretch of sound, 0 to 1.
pub fn rms(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|&s| (s as f64 / 32768.0).powi(2)).sum();
    (sum / samples.len() as f64).sqrt() as f32
}

/// The loudest tenth of a second. A single click is averaged away; a word is
/// not.
pub fn loudest(samples: &[i16]) -> f32 {
    samples.chunks(RATE / 10).map(rms).fold(0.0, f32::max)
}

pub fn length(samples: &[i16]) -> Duration {
    Duration::from_millis((samples.len() * 1000 / RATE) as u64)
}

/// Cut a recording into pieces of at most `longest` samples, each cut in the
/// middle of the quietest moment of the piece's second half, so that no word
/// is lost.
pub fn pieces(mut samples: &[i16], longest: usize) -> Vec<&[i16]> {
    /// Long enough to be a pause and not a closed lip inside a word.
    const PAUSE: usize = RATE * 3 / 10;
    let mut out = Vec::new();
    while samples.len() > longest {
        let quietest = (longest / 2..longest - PAUSE)
            .step_by(RATE / 20)
            .min_by(|&a, &b| rms(&samples[a..a + PAUSE]).total_cmp(&rms(&samples[b..b + PAUSE])));
        let (piece, rest) = samples.split_at(quietest.map_or(longest, |at| at + PAUSE / 2));
        out.push(piece);
        samples = rest;
    }
    if !samples.is_empty() {
        out.push(samples);
    }
    out
}

/// The recording as a WAV file, in memory.
pub fn wav(samples: &[i16]) -> Vec<u8> {
    let bytes = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&(RATE as u32).to_le_bytes());
    out.extend_from_slice(&(RATE as u32 * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&bytes.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One second of a tone at this strength, 0 to 1.
    fn tone(strength: f32) -> Vec<i16> {
        (0..RATE).map(|i| ((i as f32 * 0.2).sin() * strength * 32767.0) as i16).collect()
    }

    #[test]
    fn a_wav_says_what_it_holds() {
        let w = wav(&[1, -2, 3]);
        assert_eq!(w.len(), 44 + 6);
        assert_eq!((&w[..4], &w[8..16]), (&b"RIFF"[..], &b"WAVEfmt "[..]));
        let u32_at = |o: usize| u32::from_le_bytes(w[o..o + 4].try_into().unwrap());
        assert_eq!(u32_at(4) as usize, w.len() - 8);
        assert_eq!(u32_at(24), 16_000);
        assert_eq!(u32_at(28), 32_000);
        assert_eq!(u32_at(40), 6);
        assert_eq!(&w[44..], &[1, 0, 0xFE, 0xFF, 3, 0]);
    }

    #[test]
    fn a_word_is_heard_in_a_quiet_recording() {
        let mut samples = vec![0i16; RATE * 5];
        assert_eq!(loudest(&samples), 0.0);
        samples[RATE..RATE + RATE / 5].copy_from_slice(&tone(0.1)[..RATE / 5]);
        assert!(loudest(&samples) > 0.05);
        // One click is not speech.
        let mut click = vec![0i16; RATE];
        click[100] = 3000;
        assert!(loudest(&click) < 0.003);
    }

    #[test]
    fn long_recordings_are_cut_in_a_pause() {
        let long: Vec<i16> = (0..70).flat_map(|_| tone(0.3)).collect();
        let longest = RATE * 29;
        assert_eq!(pieces(&long[..longest], longest).len(), 1);
        assert!(pieces(&[], longest).is_empty());

        let mut paused = long.clone();
        paused[RATE * 20..RATE * 20 + RATE / 2].fill(0);
        let cut = pieces(&paused, longest);
        assert!((RATE * 20..RATE * 20 + RATE / 2).contains(&cut[0].len()));
        // Nothing is lost, with or without a pause.
        for sound in [&long, &paused] {
            let cut = pieces(sound, longest);
            assert!(cut.iter().all(|p| p.len() <= longest));
            assert_eq!(&cut.concat(), sound);
        }
    }

    #[test]
    fn the_normal_sound_takes_over_where_it_begins() {
        let mut normal = vec![1i16; RATE / 2];
        assert_eq!(awake(&normal), None);
        normal.extend([900, -900]);
        assert_eq!(awake(&normal), Some(RATE / 2));
        assert_eq!(awake(&vec![0; OPENING]), Some(OPENING));
        assert_eq!(awake(&[]), None);
    }

    #[test]
    fn the_opening_ends_where_the_rest_begins() {
        // The normal sound begins 1 ms (16 samples) after the raw one, and is
        // muted for 4 samples.
        assert_eq!(before(10_000, 4), 20);
        assert_eq!(before(0, 0), 0);
        // Raw sound that began later has nothing to add.
        assert_eq!(before(-1_000_000, 4), 0);
    }

    #[test]
    fn room_noise_is_not_speech() {
        let recording = |raw: f32, normal: f32| {
            let mut samples = tone(raw);
            samples.extend(tone(normal));
            Recording { samples, opening: RATE, device: String::new() }
        };
        assert!(recording(0.003, 0.0).is_silent());
        // One word at the very start, or later.
        assert!(!recording(0.03, 0.0).is_silent());
        assert!(!recording(0.003, 0.01).is_silent());
        // A microphone without the raw kind is judged as before.
        let quiet = Recording { samples: tone(0.003), opening: 0, device: String::new() };
        assert!(!quiet.is_silent());
        assert!(Recording { samples: Vec::new(), opening: 0, device: String::new() }.is_silent());
    }

    #[test]
    fn rumble_goes_and_a_voice_stays() {
        let wave = |hz: f32| -> Vec<i16> {
            let step = hz * std::f32::consts::TAU / RATE as f32;
            (0..RATE).map(|i| ((i as f32 * step).sin() * 3000.0) as i16 + 500).collect()
        };
        let kept = |hz| {
            let mut sound = wave(hz);
            // As it arrives, in packets.
            let mut rumble = Rumble::default();
            sound.chunks_mut(160).for_each(|c| rumble.remove(c));
            assert!(sound[0].abs() < 10, "no jolt at the start");
            rms(&sound[RATE / 2..]) / (3000.0 / 32768.0 / 2f32.sqrt())
        };
        assert!(kept(10.0) < 0.2, "{}", kept(10.0));
        assert!(kept(300.0) > 0.9, "{}", kept(300.0));
    }

    #[test]
    fn lengths() {
        assert_eq!(length(&tone(0.5)), Duration::from_secs(1));
        assert_eq!(length(&[]), Duration::ZERO);
        assert_eq!(rms(&[]), 0.0);
    }

    /// By hand, with the real microphone: how loud is this room, how soon does
    /// the sound come, and is any of it silent? Do not talk.
    /// `cargo test the_room -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_room() {
        struct ThreeSeconds(std::time::Instant, Option<Duration>);
        impl Listener for ThreeSeconds {
            fn started(&mut self) {
                self.1 = Some(self.0.elapsed());
            }
            fn level(&mut self, _: f32) {}
            fn go_on(&mut self, samples: usize) -> bool {
                samples < RATE * 3
            }
        }
        let mut listener = ThreeSeconds(std::time::Instant::now(), None);
        let r = record(None, &mut listener).unwrap();
        let muted = r.samples.iter().take_while(|s| s.unsigned_abs() <= MUTED).count();
        println!("{}: first sound after {:?}, silent for {} ms", r.device, listener.1.unwrap(), muted * 1000 / RATE);
        println!("loudest {:.5}, raw for {} ms, silent {}, took {:?}", loudest(&r.samples), r.opening * 1000 / RATE, r.is_silent(), listener.0.elapsed());
        let parts: Vec<String> = r.samples.chunks(RATE / 10).map(|c| format!("{:.4}", rms(c))).collect();
        println!("each 100 ms: {}", parts.join(" "));
    }

    /// By hand: what settings would offer.
    /// `cargo test the_microphones -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_microphones() {
        println!("{:#?}", list());
    }

    #[test]
    fn windows_errors_have_reasons() {
        assert_eq!(MicFault::from(Error::from(E_ACCESSDENIED)), MicFault::Blocked);
        assert_eq!(MicFault::from(Error::from(ERROR_NOT_FOUND.to_hresult())), MicFault::None);
        assert_eq!(MicFault::from(Error::from(AUDCLNT_E_DEVICE_IN_USE)), MicFault::Busy);
    }
}
