//! A model that runs on this PC: an official program with an HTTP server,
//! started when it is needed and closed when it has not been for a while,
//! which gives its graphics memory back. Two of them are used: whisper.cpp for
//! speech (`local.rs`) and llama.cpp for text (`writer.rs`).
//!
//! What is sent to them stays private like this:
//! - They listen on 127.0.0.1 only, on a port Windows picks.
//! - Each start gets a random secret, without which they answer nothing, so
//!   neither a web page nor another program can use them by trying ports.
//! - Before anything is sent, Windows is asked which program owns that port,
//!   so another one cannot take their place.
//! - They write nothing to disk, and what they print is thrown away.
//!
//! They belong to a job that Windows ends together with Notch, however Notch
//! ends, so they are never left behind.

use std::{
    io::{ErrorKind, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;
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

use super::provider::Fault;

/// Loading takes 2 to 9 s on the dev laptop, and up to 40 s for the larger text
/// model; a slow disk takes longer.
const START: Duration = Duration::from_secs(90);
/// `AF_INET`, without a dependency on the whole socket API.
const IPV4: u32 = 2;

/// How to start one.
#[derive(Clone)]
pub struct Launch {
    pub program: PathBuf,
    pub model: PathBuf,
    /// The rest of the command line, given the secret.
    pub args: fn(&str) -> Vec<String>,
    /// The environment variable that carries the secret, if any.
    pub key: Option<&'static str>,
    /// A request that succeeds once the model is loaded, for one that opens
    /// its port before that.
    pub ready: Option<fn(&str) -> Vec<u8>>,
}

impl Launch {
    pub fn installed(&self) -> bool {
        self.program.is_file() && self.model.is_file()
    }
}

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

pub struct Server {
    /// Not needed for this long, it is closed.
    idle: Duration,
    /// Held while it works, so there is only ever one of each.
    engine: Mutex<Option<Engine>>,
    /// Counts requests to stop, so that a start under way gives up.
    stops: AtomicU32,
}

impl Server {
    pub const fn new(idle: Duration) -> Self {
        Self { idle, engine: Mutex::new(None), stops: AtomicU32::new(0) }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Engine>> {
        self.engine.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Make sure it runs with the right model.
    pub fn start(&'static self, how: &Launch) -> Result<(), Fault> {
        self.ready(&mut self.lock(), how).map(|_| ())
    }

    fn ready<'a>(&'static self, slot: &'a mut Option<Engine>, how: &Launch) -> Result<&'a mut Engine, Fault> {
        let alive =
            slot.as_mut().is_some_and(|e| e.model == how.model && matches!(e.child.try_wait(), Ok(None)));
        if !alive {
            *slot = None;
            *slot = Some(self.launch(how)?);
            self.close_when_idle();
        }
        let engine = slot.as_mut().ok_or(Fault::Stopped)?;
        engine.used = Instant::now();
        Ok(engine)
    }

    fn launch(&self, how: &Launch) -> Result<Engine, Fault> {
        if !how.installed() {
            return Err(Fault::Missing);
        }
        let stops = self.stops.load(Ordering::Relaxed);
        let secret = crate::sources::gmail::random().ok_or(Fault::Stopped)?;
        let folder = how.program.parent().ok_or(Fault::Missing)?;
        // Relative to its own folder: the program may not read a path with
        // letters outside the PC's code page, such as in a user name.
        let model = PathBuf::from("..").join("models").join(how.model.file_name().unwrap_or_default());
        let job = job().map_err(|_| Fault::Stopped)?;
        let mut command = Command::new(&how.program);
        // llama.cpp takes any of its options from there too, such as where to
        // write a log.
        for (name, _) in std::env::vars_os().filter(|(n, _)| n.to_string_lossy().starts_with("LLAMA_")) {
            command.env_remove(name);
        }
        if let Some(name) = how.key {
            command.env(name, &secret);
        }
        let child = command
            .current_dir(folder)
            .arg("-m")
            .arg(model)
            .args(["--host", "127.0.0.1", "--port", "0"])
            .args((how.args)(&secret))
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
        let mut engine = Engine { child, job, port: 0, secret, model: how.model.clone(), used: Instant::now() };
        unsafe { AssignProcessToJobObject(job, HANDLE(engine.child.as_raw_handle())) }.map_err(|_| Fault::Stopped)?;
        let start = Instant::now();
        while start.elapsed() < START && self.stops.load(Ordering::Relaxed) == stops {
            if let Some(port) = port_of(engine.child.id()) {
                engine.port = port;
                let loaded = how.ready.is_none_or(|request| {
                    send(port, &request(&engine.secret), Duration::from_secs(5)).is_ok_and(|a| status(&a) == Some(200))
                });
                if loaded {
                    return Ok(engine);
                }
            }
            if !matches!(engine.child.try_wait(), Ok(None)) {
                return Err(Fault::Stopped);
            }
            thread::sleep(Duration::from_millis(25));
        }
        Err(Fault::Slow)
    }

    /// Send a request, made with the secret, and wait for the JSON answer.
    pub fn ask(
        &'static self,
        how: &Launch,
        request: impl Fn(&str) -> Vec<u8>,
        limit: Duration,
    ) -> Result<Value, Fault> {
        let start = Instant::now();
        let mut slot = self.lock();
        let mut again = true;
        loop {
            let engine = self.ready(&mut slot, how)?;
            // Waiting for its turn or for the model counts too.
            let left = limit.checked_sub(start.elapsed()).filter(|l| !l.is_zero()).ok_or(Fault::Slow)?;
            let answer = if port_of(engine.child.id()) == Some(engine.port) {
                send(engine.port, &request(&engine.secret), left).and_then(|a| body(&a))
            } else {
                Err(Fault::Stopped)
            };
            engine.used = Instant::now();
            match answer {
                Ok(answer) => return Ok(answer),
                // Hanging up is enough to make it stop working on it.
                Err(Fault::Slow) if how.ready.is_some() => return Err(Fault::Slow),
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

    /// Close it now, or as soon as it is done. Does not wait for that.
    pub fn stop(&'static self) {
        self.stops.fetch_add(1, Ordering::Relaxed);
        crate::spawn("model-stop", || {
            self.lock().take();
        });
    }

    /// Watches the engine just started, and ends with it.
    fn close_when_idle(&'static self) {
        crate::spawn("model-idle", || loop {
            thread::sleep(Duration::from_secs(5));
            // Busy: look again later.
            let Ok(mut slot) = self.engine.try_lock() else { continue };
            match slot.as_ref() {
                Some(e) if e.used.elapsed() < self.idle => {}
                _ => {
                    slot.take();
                    return;
                }
            }
        });
    }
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

/// Send a request and wait for the whole answer. The request must ask for the
/// connection to be closed after it.
fn send(port: u16, request: &[u8], limit: Duration) -> Result<Vec<u8>, Fault> {
    let gone = |e: std::io::Error| match e.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => Fault::Slow,
        _ => Fault::Stopped,
    };
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2)).map_err(|_| Fault::Stopped)?;
    stream.set_read_timeout(Some(limit)).map_err(gone)?;
    stream.set_write_timeout(Some(Duration::from_secs(10))).map_err(gone)?;
    stream.write_all(request).map_err(gone)?;
    let mut answer = Vec::new();
    stream.take(4 * 1024 * 1024).read_to_end(&mut answer).map_err(gone)?;
    Ok(answer)
}

fn split(answer: &[u8]) -> Option<(&[u8], &[u8])> {
    let at = answer.windows(4).position(|w| w == b"\r\n\r\n")?;
    Some((&answer[..at], &answer[at + 4..]))
}

fn status(answer: &[u8]) -> Option<u16> {
    std::str::from_utf8(split(answer)?.0).ok()?.split(' ').nth(1)?.parse().ok()
}

/// The JSON in an answer.
pub fn body(answer: &[u8]) -> Result<Value, Fault> {
    // Cut off: it stopped while answering.
    let (_, body) = split(answer).ok_or(Fault::Stopped)?;
    if status(answer) != Some(200) {
        return Err(Fault::Refused);
    }
    serde_json::from_slice(body).map_err(|_| Fault::Refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_answer() {
        let ok = b"HTTP/1.1 200 OK\r\nServer: x\r\n\r\n{\"text\":\" Hello \\u0915\\n\"}";
        assert_eq!(body(ok).unwrap()["text"], " Hello क\n");
        assert_eq!(body(b"HTTP/1.1 404 Not Found\r\n\r\nno"), Err(Fault::Refused));
        assert_eq!(body(b"HTTP/1.1 200 OK\r\n\r\nno"), Err(Fault::Refused));
        assert_eq!(body(b"HTTP/1.1 200"), Err(Fault::Stopped));
        // Still loading.
        assert_eq!(status(b"HTTP/1.1 503 Service Unavailable\r\n\r\n{}"), Some(503));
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
        static NOWHERE: Server = Server::new(Duration::from_secs(1));
        let how =
            Launch { program: "nowhere.exe".into(), model: "none.bin".into(), args: |_| Vec::new(), key: None, ready: None };
        assert_eq!(NOWHERE.ask(&how, |_| Vec::new(), Duration::from_secs(1)), Err(Fault::Missing));
    }
}
