//! The rule catalog (PLAN.md section 13a): `cleanup-rules.json`, built
//! into the app. Supporting a new app means adding a rule there.

use std::{
    collections::HashSet,
    env,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;

use super::fsops::{expand, glob, is_link};

#[derive(Deserialize)]
struct Catalog {
    rules: Vec<Rule>,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub group: String,
    /// "safe", "ask" or "never": the default until the person chooses.
    pub tier: String,
    #[serde(default)]
    pub detect: Detect,
    #[serde(default)]
    pub location: Location,
    #[serde(default)]
    pub clean: Clean,
    #[serde(default)]
    pub when: When,
    pub note: Option<String>,
    /// A check that lives in code: "yarn-berry".
    pub check: Option<String>,
}

#[derive(Deserialize, Clone)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    pub fn list(&self) -> Vec<&str> {
        match self {
            Self::One(s) => vec![s.as_str()],
            Self::Many(v) => v.iter().map(String::as_str).collect(),
        }
    }
}

/// Whether this device has the item. Any one that matches is enough; a
/// rule with nothing to detect always matches.
#[derive(Deserialize, Default, Clone)]
pub struct Detect {
    pub command: Option<OneOrMany>,
    pub folder: Option<OneOrMany>,
    pub registry: Option<String>,
    pub process: Option<String>,
}

#[derive(Deserialize, Default, Clone)]
pub struct Location {
    /// Ask the tool where its cache is ("npm config get cache").
    pub ask: Option<String>,
    pub fallback: Option<String>,
    pub glob: Option<String>,
    pub paths: Option<Vec<String>>,
    /// The size comes from a command, not a folder (Docker).
    pub size: Option<SizeCommand>,
}

#[derive(Deserialize, Clone)]
pub struct SizeCommand {
    pub run: String,
    /// The output line, "Type|Reclaimable", whose type is this.
    pub row: String,
}

#[derive(Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Clean {
    /// The tool's own clean command.
    pub run: Option<String>,
    /// "contents": the files inside the location.
    pub delete: Option<String>,
    pub older_than_days: Option<u64>,
    /// Cache folders inside the location that the tool's own command
    /// leaves behind (npm's `_npx`, the `http-v2` cache an older pip does
    /// not know). Emptied after the command, with the same safety rules.
    #[serde(default)]
    pub also_delete: Vec<String>,
    /// Compact a virtual disk (Docker). Deletes nothing.
    #[serde(default)]
    pub compact: bool,
}

#[derive(Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct When {
    /// These programs must not be running.
    pub app_closed: Option<Vec<String>>,
    /// This command must succeed (the Docker engine answers).
    pub service_running: Option<String>,
    /// The app that runs the service. Open but not answering means it is
    /// starting or waking (Docker Desktop's Resource Saver).
    pub service_app: Option<String>,
    #[serde(default)]
    pub admin: bool,
    /// Only from its own button, never in Free all or a background clean.
    #[serde(default)]
    pub manual: bool,
}

impl Rule {
    pub fn older(&self) -> Option<Duration> {
        self.clean.older_than_days.map(|d| Duration::from_secs(d * 86400))
    }
}

pub fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        serde_json::from_str::<Catalog>(include_str!("../../../cleanup-rules.json"))
            .map(|c| c.rules)
            .unwrap_or_default()
    })
}

pub fn rule(id: &str) -> Option<&'static Rule> {
    rules().iter().find(|r| r.id == id)
}

/// Does this device have what the rule describes?
pub fn detected(rule: &Rule, procs: &Procs) -> bool {
    let d = &rule.detect;
    let mut any = false;
    let mut hit = false;
    if let Some(c) = &d.command {
        any = true;
        hit |= c.list().iter().any(|c| on_path(c));
    }
    if let Some(f) = &d.folder {
        any = true;
        hit |= f.list().iter().any(|f| expand(f).is_some_and(|p| p.is_dir()));
    }
    if let Some(r) = &d.registry {
        any = true;
        hit |= registry_key(r);
    }
    if let Some(p) = &d.process {
        any = true;
        hit |= procs.running(p);
    }
    !any || hit
}

/// The folders the rule names on this device, existing ones only. `stop`
/// ends a tool that is still answering (a clean is waiting).
pub fn locate(rule: &Rule, stop: &AtomicBool) -> Vec<PathBuf> {
    let l = &rule.location;
    let mut out = Vec::new();
    if let Some(cmd) = &l.ask {
        let asked = run_or_stop(cmd, Duration::from_secs(20), stop)
            .filter(|(ok, _)| *ok)
            .and_then(|(_, text)| {
                text.lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .map(PathBuf::from)
            })
            .filter(|p| p.is_absolute() && p.exists());
        match asked {
            Some(p) => out.push(p),
            None => out.extend(l.fallback.as_deref().and_then(expand).filter(|p| p.exists())),
        }
    }
    if let Some(g) = &l.glob {
        out.extend(glob(g));
    }
    for p in l.paths.iter().flatten() {
        out.extend(expand(p).filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| !is_link(&m))));
    }
    out.sort();
    out.dedup();
    out
}

/// Reclaimable bytes from a command, for rules sized by their tool. Docker
/// prints "Build Cache|1.2GB (50%)" with decimal units.
pub fn command_size(size: &SizeCommand, stop: &AtomicBool) -> Option<u64> {
    let (ok, text) = run_or_stop(&size.run, Duration::from_secs(20), stop)?;
    if !ok {
        return None;
    }
    let line = text
        .lines()
        .find(|l| l.split('|').next().is_some_and(|t| t.trim().eq_ignore_ascii_case(&size.row)))?;
    parse_size(line.split('|').nth(1)?)
}

fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim();
    let s = s.split_whitespace().next()?;
    let split = s.find(|c: char| c.is_ascii_alphabetic())?;
    let (num, unit) = s.split_at(split);
    let n: f64 = num.parse().ok()?;
    let mult = match unit.to_ascii_lowercase().as_str() {
        "b" => 1.0,
        "kb" => 1e3,
        "mb" => 1e6,
        "gb" => 1e9,
        "tb" => 1e12,
        _ => return None,
    };
    Some((n * mult) as u64)
}

/// Clean commands are the tool's own clean, prune or purge, and nothing
/// that removes containers or volumes, whatever the catalog says.
pub fn command_allowed(cmd: &str) -> bool {
    let c = cmd.to_lowercase();
    let forbidden = [
        "volume", "container", "system prune", "&", "|", ">", "<", ";", " rm ", " rmi", "del ",
        "rmdir", "format", "remove-item",
    ];
    !forbidden.iter().any(|f| c.contains(f)) && ["clean", "prune", "purge"].iter().any(|w| c.contains(w))
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Run a command line through cmd without a window, with a time limit.
/// Some(success, stdout), None when it could not start or ran too long.
pub fn run(cmd: &str, limit: Duration) -> Option<(bool, String)> {
    static NO: AtomicBool = AtomicBool::new(false);
    run_or_stop(cmd, limit, &NO)
}

/// `run`, ended early when `stop` is set.
pub fn run_or_stop(cmd: &str, limit: Duration, stop: &AtomicBool) -> Option<(bool, String)> {
    let mut child = Command::new("cmd")
        .raw_arg(format!("/D /S /C \"{cmd}\""))
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < limit && !stop.load(Ordering::Relaxed) => {
                thread::sleep(Duration::from_millis(50))
            }
            _ => {
                // The tool runs under cmd: end the whole tree.
                let _ = Command::new("taskkill")
                    .args(["/T", "/F", "/PID", &child.id().to_string()])
                    .creation_flags(CREATE_NO_WINDOW)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let text = reader.join().ok()?;
    Some((status.success(), text))
}

/// A program on PATH, with any of PATHEXT's extensions.
pub fn on_path(name: &str) -> bool {
    let Some(path) = env::var_os("PATH") else { return false };
    let exts = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    let exts: Vec<&str> = exts.split(';').filter(|e| !e.is_empty()).collect();
    env::split_paths(&path).any(|dir| {
        // The Store's "python" stand-ins open the Store instead of running.
        if dir.to_string_lossy().to_lowercase().ends_with("microsoft\\windowsapps") {
            return false;
        }
        exts.iter().any(|e| dir.join(format!("{name}{e}")).is_file())
    })
}

/// "HKCU\Software\Foo" exists.
fn registry_key(path: &str) -> bool {
    use windows::{
        core::HSTRING,
        Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ},
    };
    let (root, sub) = match path.split_once('\\') {
        Some(("HKCU" | "HKEY_CURRENT_USER", s)) => (HKEY_CURRENT_USER, s),
        Some(("HKLM" | "HKEY_LOCAL_MACHINE", s)) => (HKEY_LOCAL_MACHINE, s),
        _ => return false,
    };
    let mut key = HKEY::default();
    unsafe {
        let ok = RegOpenKeyExW(root, &HSTRING::from(sub), None, KEY_READ, &mut key).is_ok();
        if ok {
            let _ = RegCloseKey(key);
        }
        ok
    }
}

/// The programs running right now: names for "app must be closed", and
/// full paths for "a project's app runs from this folder".
pub struct Procs {
    names: HashSet<String>,
    paths: Vec<String>,
    /// Process id to lowercase executable name.
    pids: std::collections::HashMap<u32, String>,
}

impl Procs {
    /// Names and full paths (the scan and the clean).
    pub fn read() -> Self {
        Self::collect(true)
    }

    /// Names only: cheap enough to run every few seconds.
    pub fn names() -> Self {
        Self::collect(false)
    }

    fn collect(with_paths: bool) -> Self {
        use windows::Win32::{
            Foundation::CloseHandle,
            System::{
                Diagnostics::ToolHelp::{
                    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                    TH32CS_SNAPPROCESS,
                },
                Threading::{
                    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                    PROCESS_QUERY_LIMITED_INFORMATION,
                },
            },
        };
        use windows::core::PWSTR;
        let mut names = HashSet::new();
        let mut paths = Vec::new();
        let mut pids = std::collections::HashMap::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return Self { names, paths, pids };
            };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snap, &mut e).is_ok();
            while more {
                let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                let name = String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase();
                names.insert(name.clone());
                pids.insert(e.th32ProcessID, name);
                if !with_paths {
                    more = Process32NextW(snap, &mut e).is_ok();
                    continue;
                }
                if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                    let mut buf = [0u16; 1024];
                    let mut n = buf.len() as u32;
                    if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok() {
                        paths.push(String::from_utf16_lossy(&buf[..n as usize]).to_lowercase());
                    }
                    let _ = CloseHandle(h);
                }
                more = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        Self { names, paths, pids }
    }

    /// The program has a window on screen. Chrome and Edge can keep running
    /// with none, from their tray icon, after the last window is closed.
    pub fn has_window(&self, exe: &str) -> bool {
        use windows::Win32::{
            Foundation::{HWND, LPARAM},
            UI::WindowsAndMessaging::{
                EnumWindows, GetWindow, GetWindowThreadProcessId, IsWindowVisible, GW_OWNER,
            },
        };
        use windows::core::BOOL;
        unsafe extern "system" fn collect(h: HWND, out: LPARAM) -> BOOL {
            let list = &mut *(out.0 as *mut Vec<u32>);
            let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            if IsWindowVisible(h).as_bool() && !owned {
                let mut pid = 0u32;
                GetWindowThreadProcessId(h, Some(&mut pid));
                list.push(pid);
            }
            BOOL(1)
        }
        let mut pids: Vec<u32> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut pids as *mut _ as isize));
        }
        let exe = exe.to_lowercase();
        pids.iter().any(|p| self.pids.get(p).is_some_and(|n| *n == exe))
    }

    pub fn running(&self, exe: &str) -> bool {
        self.names.contains(&exe.to_lowercase())
    }

    /// A running program's executable is inside `dir`.
    pub fn runs_from(&self, dir: &Path) -> bool {
        let d = super::fsops::key(dir);
        self.paths.iter().any(|p| super::fsops::within(p, &d))
    }
}

/// Why a rule whose app must be closed cannot run now, if it cannot.
pub fn closed_block(rule: &Rule, procs: &Procs) -> Option<String> {
    let exe = rule.when.app_closed.iter().flatten().find(|a| procs.running(a))?;
    let name = app_label(exe);
    Some(if procs.has_window(exe) {
        format!("Close {name} first")
    } else {
        format!("{name} still runs in the background. Quit it from its tray icon")
    })
}

/// "Chrome", "Code" from "chrome.exe", for "Close Chrome first".
pub fn app_label(exe: &str) -> String {
    let stem = exe.trim_end_matches(".exe").trim_end_matches(".EXE");
    match stem.to_lowercase().as_str() {
        "chrome" => "Chrome".into(),
        "msedge" => "Edge".into(),
        "brave" => "Brave".into(),
        "firefox" => "Firefox".into(),
        "code" => "VS Code".into(),
        "java" | "javaw" => "Java apps".into(),
        _ => {
            let mut c = stem.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_loads() {
        assert!(rules().len() >= 20);
        assert!(rules().iter().all(|r| matches!(r.tier.as_str(), "safe" | "ask" | "never")));
        for r in rules() {
            if let Some(cmd) = &r.clean.run {
                assert!(command_allowed(cmd), "{cmd}");
            }
        }
    }

    #[test]
    fn leftovers_stay_inside() {
        for r in rules() {
            for name in &r.clean.also_delete {
                assert!(!name.contains(['\\', '/', '.', ':']), "{}: {name}", r.id);
            }
        }
    }

    #[test]
    fn docker_sizes() {
        assert_eq!(parse_size("1.5GB (50%)"), Some(1_500_000_000));
        assert_eq!(parse_size("0B"), Some(0));
        assert_eq!(parse_size("523.4kB"), Some(523_400));
    }

    #[test]
    fn dangerous_commands() {
        assert!(!command_allowed("docker volume prune -f"));
        assert!(!command_allowed("docker container prune -f"));
        assert!(!command_allowed("docker system prune -a"));
        assert!(!command_allowed("npm cache clean --force & del C:\\x"));
        assert!(command_allowed("docker builder prune -a -f"));
    }
}
