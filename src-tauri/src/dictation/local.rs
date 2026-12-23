//! Speech to text on this PC: whisper.cpp's own server (MIT), a separate
//! program that is started for a dictation and closed when it has not been
//! needed for a while, which gives its graphics memory back.
//!
//! It speaks HTTP, so what it hears is kept private like this:
//! - It listens on 127.0.0.1 only, on a port Windows picks.
//! - Its address holds a random secret, so neither a web page nor another
//!   program can use it by trying ports.
//! - Before any sound is sent, Windows is asked which program owns that
//!   port, so another one cannot take the engine's place.
//! - It writes nothing to disk, and what it prints is thrown away.
//!
//! It belongs to a job that Windows ends together with Notch, however Notch
//! ends, so it is never left behind.

use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;
use tauri::{AppHandle, Manager};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER},
    System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
        Threading::CREATE_NO_WINDOW,
    },
};

use super::{
    mic,
    provider::{self, Fault, Provider},
};

/// Not needed for this long, the engine is closed.
const IDLE: Duration = Duration::from_secs(3 * 60);
/// Loading takes under 2 s on the dev laptop; a cold disk takes longer.
const START: Duration = Duration::from_secs(40);
/// Longer recordings are cut here, at a pause. Whisper hears 30 s at a time and
/// would cut through words by itself; and the fuller a piece is, the more often
/// a model skips a whole sentence of it (measured in PLAN.md section 14).
const WINDOW: usize = 15 * mic::RATE;
/// `AF_INET`, without a dependency on the whole socket API.
const IPV4: u32 = 2;

struct Engine {
    child: Child,
    /// Closing it ends the engine.
    job: HANDLE,
    port: u16,
    secret: String,
    model: PathBuf,
    used: Instant,
}

// The job handle is only ever closed, once.
unsafe impl Send for Engine {}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        unsafe {
            let _ = CloseHandle(self.job);
        }
    }
}

/// The running engine. Held while it works, so there is only ever one.
static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

fn engine() -> MutexGuard<'static, Option<Engine>> {
    ENGINE.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone)]
pub struct Local {
    program: PathBuf,
    model: PathBuf,
    language: String,
}

impl Local {
    pub fn new(app: &AppHandle) -> Self {
        let settings = crate::settings::get(app).dictation;
        let folder = app.path().app_local_data_dir().unwrap_or_default().join("dictation");
        // A file name only, never a path to somewhere else.
        let model = Path::new(&settings.model).file_name().unwrap_or_default().to_owned();
        Self {
            program: folder.join("engine").join("whisper-server.exe"),
            model: folder.join("models").join(model),
            language: settings.language,
        }
    }

    pub fn installed(&self) -> bool {
        self.program.is_file() && self.model.is_file()
    }

    /// Make sure the engine runs with the right model.
    fn ready<'a>(&self, slot: &'a mut Option<Engine>) -> Result<&'a mut Engine, Fault> {
        let alive = slot
            .as_mut()
            .is_some_and(|e| e.model == self.model && matches!(e.child.try_wait(), Ok(None)));
        if !alive {
            *slot = None;
            *slot = Some(self.start()?);
            close_when_idle();
        }
        let engine = slot.as_mut().ok_or(Fault::Stopped)?;
        engine.used = Instant::now();
        Ok(engine)
    }

    fn start(&self) -> Result<Engine, Fault> {
        if !self.installed() {
            return Err(Fault::Missing);
        }
        let secret = crate::sources::gmail::random().ok_or(Fault::Stopped)?;
        let folder = self.program.parent().ok_or(Fault::Missing)?;
        // Relative to its own folder: the program cannot read a path with
        // letters outside the PC's code page, such as in a user name.
        let model = Path::new("..").join("models").join(self.model.file_name().unwrap_or_default());
        let job = job().map_err(|_| Fault::Stopped)?;
        let child = Command::new(&self.program)
            .current_dir(folder)
            .arg("-m")
            .arg(model)
            .args(["--host", "127.0.0.1", "--port", "0", "--request-path"])
            .arg(format!("/{secret}"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn();
        let child = match child {
            Ok(child) => child,
            Err(_) => {
                unsafe {
                    let _ = CloseHandle(job);
                }
                return Err(Fault::Stopped);
            }
        };
        // From here on, leaving early drops the engine and so ends it.
        let mut engine = Engine { child, job, port: 0, secret, model: self.model.clone(), used: Instant::now() };
        unsafe { AssignProcessToJobObject(job, HANDLE(engine.child.as_raw_handle())) }.map_err(|_| Fault::Stopped)?;
        // It opens its port once the model is loaded.
        let start = Instant::now();
        while start.elapsed() < START {
            if let Some(port) = port_of(engine.child.id()) {
                engine.port = port;
                return Ok(engine);
            }
            if !matches!(engine.child.try_wait(), Ok(None)) {
                return Err(Fault::Stopped);
            }
            thread::sleep(Duration::from_millis(25));
        }
        Err(Fault::Slow)
    }
}

impl Provider for Local {
    fn warm(&self) {
        let me = self.clone();
        crate::spawn("speech-start", move || {
            let _ = me.ready(&mut engine());
        });
    }

    fn transcribe(&self, samples: &[i16]) -> Result<String, Fault> {
        let mut text = String::new();
        for piece in mic::pieces(samples, WINDOW) {
            let raw = self.piece(piece)?;
            // Each on its own, or a pause in a long one adds "nan" or "you".
            if let Some(words) = provider::words(&raw, mic::loudest(piece)) {
                text.push_str(&words);
                text.push(' ');
            }
        }
        Ok(text)
    }
}

impl Local {
    /// One piece, short enough for the model to hear at once.
    fn piece(&self, samples: &[i16]) -> Result<String, Fault> {
        let wav = &mic::wav(samples);
        let mut slot = engine();
        let limit = Duration::from_secs(30 + 3 * mic::length(samples).as_secs());
        let mut again = true;
        loop {
            let engine = self.ready(&mut slot)?;
            let answer = if port_of(engine.child.id()) == Some(engine.port) {
                ask(engine, wav, &self.language, limit)
            } else {
                Err(Fault::Stopped)
            };
            engine.used = Instant::now();
            match answer {
                Ok(text) => return Ok(text),
                Err(fault) => {
                    // Whatever is wrong with it, the next one starts fresh.
                    *slot = None;
                    // It can stop working while the PC sleeps: once more.
                    if fault != Fault::Stopped || !std::mem::take(&mut again) {
                        return Err(fault);
                    }
                }
            }
        }
    }
}

/// Close the engine now, or as soon as it is done. Does not wait for that.
pub fn stop() {
    crate::spawn("speech-stop", || {
        engine().take();
    });
}

/// Watches the engine just started, and ends with it.
fn close_when_idle() {
    crate::spawn("speech-idle", || loop {
        thread::sleep(Duration::from_secs(5));
        // Busy: look again later.
        let Ok(mut slot) = ENGINE.try_lock() else { continue };
        match slot.as_ref() {
            Some(e) if e.used.elapsed() < IDLE => {}
            _ => {
                slot.take();
                return;
            }
        }
    });
}

/// A job that ends its processes when its last handle closes, which Windows
/// also does when Notch quits or crashes.
fn job() -> windows::core::Result<HANDLE> {
    unsafe {
        let job = CreateJobObjectW(None, None)?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const info).cast(),
            size_of_val(&info) as u32,
        )
        .inspect_err(|_| {
            let _ = CloseHandle(job);
        })?;
        Ok(job)
    }
}

/// The port this process listens on, on this PC only.
fn port_of(pid: u32) -> Option<u16> {
    // The table can grow between asking for its size and reading it.
    let mut size = 16 * 1024u32;
    for _ in 0..4 {
        let mut table = vec![0u32; (size as usize).div_ceil(4)];
        let result = unsafe {
            GetExtendedTcpTable(
                Some(table.as_mut_ptr().cast()),
                &mut size,
                false,
                IPV4,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if result != 0 {
            continue;
        }
        let rows = unsafe {
            std::slice::from_raw_parts(table.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(), table[0] as usize)
        };
        let local = u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets());
        return rows
            .iter()
            .find(|r| r.dwOwningPid == pid && r.dwLocalAddr == local)
            .map(|r| u16::from_be(r.dwLocalPort as u16));
    }
    None
}

/// Send the recording and wait for the words.
fn ask(engine: &Engine, wav: &[u8], language: &str, limit: Duration) -> Result<String, Fault> {
    let gone = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => Fault::Slow,
        _ => Fault::Stopped,
    };
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, engine.port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2)).map_err(|_| Fault::Stopped)?;
    stream.set_read_timeout(Some(limit)).map_err(gone)?;
    stream.set_write_timeout(Some(Duration::from_secs(10))).map_err(gone)?;
    stream.write_all(&request(&engine.secret, wav, language)).map_err(gone)?;
    let mut answer = Vec::new();
    stream.take(4 * 1024 * 1024).read_to_end(&mut answer).map_err(gone)?;
    transcript(&answer)
}

/// The form whisper.cpp's server expects.
fn request(secret: &str, wav: &[u8], language: &str) -> Vec<u8> {
    // The secret cannot turn up in the sound, so it also marks the parts.
    let mut body = Vec::with_capacity(wav.len() + 1024);
    // With timestamps, the Hinglish model breaks words apart and adds "nan".
    for (name, value) in [("response_format", "json"), ("language", language), ("no_timestamps", "true")] {
        body.extend_from_slice(
            format!("--{secret}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{secret}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{secret}--\r\n").as_bytes());
    let mut out = format!(
        "POST /{secret}/inference HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Type: multipart/form-data; boundary={secret}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.append(&mut body);
    out
}

/// The text in the server's answer.
fn transcript(answer: &[u8]) -> Result<String, Fault> {
    let split = answer.windows(4).position(|w| w == b"\r\n\r\n").ok_or(Fault::Stopped)?;
    let status = std::str::from_utf8(&answer[..split]).ok().and_then(|h| h.split(' ').nth(1));
    if status != Some("200") {
        return Err(Fault::Refused);
    }
    let body: Value = serde_json::from_slice(&answer[split + 4..]).map_err(|_| Fault::Refused)?;
    body["text"].as_str().map(str::to_string).ok_or(Fault::Refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_is_what_the_server_reads() {
        let r = request("k3y", b"RIFFdata", "auto");
        let text = String::from_utf8(r).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("POST /k3y/inference HTTP/1.1\r\n"));
        assert!(head.contains(&format!("Content-Length: {}", body.len())));
        assert!(body.contains("name=\"language\"\r\n\r\nauto\r\n"));
        assert!(body.contains("\r\n\r\nRIFFdata\r\n--k3y--\r\n"));
    }

    #[test]
    fn reads_the_answer() {
        let ok = b"HTTP/1.1 200 OK\r\nServer: whisper.cpp\r\n\r\n{\"text\":\" Hello \\u0915\\n\"}";
        assert_eq!(transcript(ok).as_deref(), Ok(" Hello क\n"));
        assert_eq!(transcript(b"HTTP/1.1 404 Not Found\r\n\r\nno"), Err(Fault::Refused));
        assert_eq!(transcript(b"HTTP/1.1 200 OK\r\n\r\n{\"error\":\"x\"}"), Err(Fault::Refused));
        // Cut off: it stopped while answering.
        assert_eq!(transcript(b"HTTP/1.1 200"), Err(Fault::Stopped));
    }

    #[test]
    fn finds_the_port_a_process_listens_on() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        // Other tests listen too, so only ask that there is one, on this PC.
        assert!(port_of(std::process::id()).is_some());
        drop(listener);
        assert_eq!(port_of(u32::MAX), None);
    }

    #[test]
    fn a_missing_engine_says_so() {
        let local = Local { program: "nowhere.exe".into(), model: "none.bin".into(), language: "auto".into() };
        assert_eq!(local.transcribe(&[0; 100]), Err(Fault::Missing));
    }
}
