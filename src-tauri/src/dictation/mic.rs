//! The microphone, as 16 kHz mono, which is what speech models take. Windows
//! does the converting. The sound stays in memory.

use std::time::Duration;

use serde::Serialize;
use windows::{
    core::{Error, HSTRING},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::{CloseHandle, E_ACCESSDENIED, ERROR_NOT_FOUND, HANDLE, WAIT_OBJECT_0},
        Media::Audio::{
            eCapture, eConsole, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_IN_USE, AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE, WAVEFORMATEX, WAVE_FORMAT_PCM,
        },
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ},
            Threading::{CreateEventW, WaitForSingleObject},
        },
    },
};

pub const RATE: usize = 16_000;
/// The buffer Windows keeps for us, in 100 ns units: ample, since it is
/// emptied every few milliseconds.
const BUFFER: i64 = 2_000_000;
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
            let Ok(raw) = device.GetId() else { continue };
            let id = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            if let (Ok(id), Some(name)) = (id, name(&device)) {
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
    /// What Windows calls the microphone.
    pub device: String,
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

/// Stops the stream however the recording ends, so the microphone never
/// stays open.
struct Stream {
    client: IAudioClient,
    ready: HANDLE,
}

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.ready);
        }
    }
}

/// Record until the listener says stop. `device` is a Windows device id. The
/// default microphone is used without one, and while that one is not plugged in.
pub fn record(device: Option<&str>, listener: &mut dyn Listener) -> Result<Recording, MicFault> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let picked = device
            .and_then(|id| devices.GetDevice(&HSTRING::from(id)).ok())
            .filter(|d| d.GetState().is_ok_and(|s| s == DEVICE_STATE_ACTIVE));
        let device = match picked {
            Some(device) => device,
            None => devices.GetDefaultAudioEndpoint(eCapture, eConsole)?,
        };
        let stream = Stream { client: device.Activate(CLSCTX_ALL, None)?, ready: CreateEventW(None, false, false, None)? };
        let client = &stream.client;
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
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            BUFFER,
            0,
            &format,
            None,
        )?;
        client.SetEventHandle(stream.ready)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;

        let mut samples: Vec<i16> = Vec::with_capacity(RATE * 15);
        let mut told = 0;
        while listener.go_on(samples.len()) {
            if WaitForSingleObject(stream.ready, POLL_MS) != WAIT_OBJECT_0 {
                continue;
            }
            let before = samples.len();
            if drain(&capture, &mut samples).is_err() {
                // Unplugged in the middle: use what was said so far.
                if samples.is_empty() {
                    return Err(MicFault::Other);
                }
                break;
            }
            if before == 0 && !samples.is_empty() {
                listener.started();
            }
            if samples.len() - told >= LEVEL {
                listener.level(rms(&samples[samples.len() - LEVEL..]));
                told = samples.len();
            }
        }
        // The end of the last word may still be waiting.
        let _ = drain(&capture, &mut samples);
        drop(stream);
        Ok(Recording { samples, device: name(&device).unwrap_or_default() })
    }
}

/// Move everything that has arrived into `samples`.
unsafe fn drain(capture: &IAudioCaptureClient, samples: &mut Vec<i16>) -> windows::core::Result<()> {
    unsafe {
        while capture.GetNextPacketSize()? > 0 {
            let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
            capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                samples.resize(samples.len() + frames as usize, 0);
            } else {
                samples.extend_from_slice(std::slice::from_raw_parts(data.cast::<i16>(), frames as usize));
            }
            capture.ReleaseBuffer(frames)?;
        }
        Ok(())
    }
}

fn name(device: &IMMDevice) -> Option<String> {
    let value = unsafe { device.OpenPropertyStore(STGM_READ).ok()?.GetValue(&PKEY_Device_FriendlyName).ok()? };
    Some(value.to_string()).filter(|n| !n.is_empty())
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
    fn lengths() {
        assert_eq!(length(&tone(0.5)), Duration::from_secs(1));
        assert_eq!(length(&[]), Duration::ZERO);
        assert_eq!(rms(&[]), 0.0);
    }

    /// By hand, with the real microphone: how loud is this room?
    /// `cargo test the_room -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_room() {
        struct ThreeSeconds;
        impl Listener for ThreeSeconds {
            fn started(&mut self) {}
            fn level(&mut self, _: f32) {}
            fn go_on(&mut self, samples: usize) -> bool {
                samples < RATE * 3
            }
        }
        let start = std::time::Instant::now();
        let r = record(None, &mut ThreeSeconds).unwrap();
        println!("{}: loudest {:.5}, overall {:.5}, took {:?}", r.device, loudest(&r.samples), rms(&r.samples), start.elapsed());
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
