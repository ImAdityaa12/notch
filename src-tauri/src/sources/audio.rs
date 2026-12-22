//! Output volume, mute and the live peak level that drives the waveform.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Mutex,
    },
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use windows::{
    core::Result,
    Win32::{
        Media::Audio::{
            eMultimedia, eRender,
            Endpoints::{IAudioEndpointVolume, IAudioMeterInformation},
            IMMDeviceEnumerator, MMDeviceEnumerator,
        },
        System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED},
    },
};

use crate::bus::publish;

/// The peak meter runs only while the UI shows a waveform.
static METER: AtomicBool = AtomicBool::new(false);

pub enum Cmd {
    Volume(f32),
    ToggleMute,
}

pub struct AudioTx(Mutex<mpsc::Sender<Cmd>>);

#[tauri::command]
pub fn set_volume(tx: State<AudioTx>, level: f32) {
    if let Ok(tx) = tx.0.lock() {
        let _ = tx.send(Cmd::Volume(level.clamp(0.0, 1.0)));
    }
}

#[tauri::command]
pub fn toggle_mute(tx: State<AudioTx>) {
    if let Ok(tx) = tx.0.lock() {
        let _ = tx.send(Cmd::ToggleMute);
    }
}

#[tauri::command]
pub fn set_meter(on: bool) {
    METER.store(on, Ordering::Relaxed);
}

#[derive(Serialize, Clone, Copy, PartialEq)]
struct Volume {
    level: f32,
    muted: bool,
}

struct Endpoint {
    volume: IAudioEndpointVolume,
    meter: IAudioMeterInformation,
}

pub fn start(app: &AppHandle) {
    let (tx, rx) = mpsc::channel();
    app.manage(AudioTx(Mutex::new(tx)));
    let app = app.clone();
    crate::spawn("audio", move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if let Err(e) = run(&app, rx) {
            eprintln!("audio source stopped: {e}");
        }
    });
}

fn run(app: &AppHandle, rx: mpsc::Receiver<Cmd>) -> Result<()> {
    let devices: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let mut endpoint: Option<Endpoint> = None;
    let mut refreshed = Instant::now() - Duration::from_secs(10);
    let mut last: Option<Volume> = None;

    loop {
        let meter_on = METER.load(Ordering::Relaxed);
        // The meter only drives four small bars: 15 readings a second is
        // smooth enough, and each reading is a frame the webview draws.
        let wait = Duration::from_millis(if meter_on { 66 } else { 100 });
        let cmd = rx.recv_timeout(wait).ok();

        // Follow the default output device as it changes (headphones in, out).
        if endpoint.is_none() || refreshed.elapsed() > Duration::from_secs(2) {
            endpoint = open(&devices).ok();
            refreshed = Instant::now();
        }
        let Some(ep) = endpoint.as_ref() else { continue };

        unsafe {
            match cmd {
                Some(Cmd::Volume(level)) => {
                    let _ = ep.volume.SetMasterVolumeLevelScalar(level, std::ptr::null());
                }
                Some(Cmd::ToggleMute) => {
                    if let Ok(m) = ep.volume.GetMute() {
                        let _ = ep.volume.SetMute(!m.as_bool(), std::ptr::null());
                    }
                }
                None => {}
            }

            let now = Volume {
                level: ep.volume.GetMasterVolumeLevelScalar().unwrap_or(0.0),
                muted: ep.volume.GetMute().map(|m| m.as_bool()).unwrap_or(false),
            };
            if last != Some(now) {
                publish(app, "audio://volume", &now);
                last = Some(now);
            }

            if meter_on {
                let peak = ep.meter.GetPeakValue().unwrap_or(0.0);
                let _ = app.emit("audio://peak", peak);
            }
        }
    }
}

fn open(devices: &IMMDeviceEnumerator) -> Result<Endpoint> {
    unsafe {
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        Ok(Endpoint {
            volume: device.Activate(CLSCTX_ALL, None)?,
            meter: device.Activate(CLSCTX_ALL, None)?,
        })
    }
}
