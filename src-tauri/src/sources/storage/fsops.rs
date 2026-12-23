//! Measuring and deleting, with the safety rules of PLAN.md section 13f.
//! These live in code, not in the catalog, so no rule can override them:
//! stay inside the folder a rule names, never follow links or junctions,
//! skip what is in use, and never touch anything on the never list.

use std::{
    env, fs,
    io::Write,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    time::{Duration, SystemTime},
};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const FILE_ATTRIBUTE_OFFLINE: u32 = 0x1000;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x40000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x400000;

/// Links, junctions and cloud placeholders (OneDrive files that are not on
/// this PC). Never followed, never measured, never deleted.
pub fn is_link(meta: &fs::Metadata) -> bool {
    meta.file_attributes()
        & (FILE_ATTRIBUTE_REPARSE_POINT
            | FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
        != 0
}

/// "%LOCALAPPDATA%\npm-cache" and "~\.cargo" with this user's folders.
/// None when a variable is not set, so a rule never falls back to a
/// relative path.
pub fn expand(raw: &str) -> Option<PathBuf> {
    let mut out = String::new();
    let mut rest = raw.trim();
    if let Some(tail) = rest.strip_prefix('~') {
        out.push_str(&env::var("USERPROFILE").ok()?);
        rest = tail;
    }
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find('%')?;
        out.push_str(&env::var(&after[..end]).ok()?);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    let p = PathBuf::from(out);
    p.is_absolute().then_some(p)
}

/// Lowercase, backslashes, no trailing separator: for comparing paths.
pub fn key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
    s.trim_end_matches('\\').to_string()
}

/// `inner` is `outer` or inside it.
pub fn within(inner: &str, outer: &str) -> bool {
    inner == outer || (inner.starts_with(outer) && inner[outer.len()..].starts_with('\\'))
}

/// Folders that are never deleted, and never contain what is deleted
/// (a target may not be an ancestor of one of them either).
fn guarded() -> &'static Vec<String> {
    static G: OnceLock<Vec<String>> = OnceLock::new();
    G.get_or_init(|| {
        let mut out = Vec::new();
        for var in [
            "USERPROFILE",
            "WINDIR",
            "SYSTEMROOT",
            "PROGRAMFILES",
            "PROGRAMFILES(X86)",
            "PROGRAMW6432",
            "PROGRAMDATA",
            "APPDATA",
            "LOCALAPPDATA",
            "ONEDRIVE",
            "ONEDRIVECONSUMER",
            "ONEDRIVECOMMERCIAL",
            "PUBLIC",
        ] {
            if let Ok(v) = env::var(var) {
                out.push(key(Path::new(&v)));
            }
        }
        if let Ok(w) = env::var("WINDIR") {
            out.push(key(&Path::new(&w).join("System32")));
            out.push(key(&Path::new(&w).join("SysWOW64")));
        }
        out.extend(personal().iter().cloned());
        out
    })
}

/// Documents, Desktop, Pictures, Downloads, Music and Videos. Nothing a
/// catalog rule names may be inside them; only project build folders,
/// which the project scan found by their marker files, may be.
fn personal() -> &'static Vec<String> {
    static P: OnceLock<Vec<String>> = OnceLock::new();
    P.get_or_init(|| {
        use windows::Win32::{
            System::Com::CoTaskMemFree,
            UI::Shell::{
                FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music,
                FOLDERID_Pictures, FOLDERID_Videos, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
            },
        };
        let mut out = Vec::new();
        for id in [
            FOLDERID_Desktop,
            FOLDERID_Documents,
            FOLDERID_Downloads,
            FOLDERID_Music,
            FOLDERID_Pictures,
            FOLDERID_Videos,
        ] {
            unsafe {
                if let Ok(p) = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None) {
                    if let Ok(s) = p.to_string() {
                        out.push(key(Path::new(&s)));
                    }
                    CoTaskMemFree(Some(p.0 as _));
                }
            }
        }
        out
    })
}

/// Cache folder names that may sit inside a browser profile.
const PROFILE_CACHES: [&str; 5] = ["cache", "code cache", "gpucache", "cache2", "startupcache"];

/// Build folder names the project scan may delete.
pub const BUILD_NAMES: [&str; 11] = [
    "node_modules", ".next", ".turbo", "dist", "build", "target", ".gradle", "venv", ".venv",
    "__pycache__", ".nuxt",
];

/// What a target is, for the safety check.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// A folder a catalog rule names.
    Rule,
    /// A build folder the project scan found next to its marker file.
    Project,
}

/// The never list (PLAN.md section 13f). Err says why a path is refused.
pub fn allowed(path: &Path, kind: Kind) -> Result<(), &'static str> {
    if !path.is_absolute() {
        return Err("not an absolute path");
    }
    let mut normal = 0;
    for c in path.components() {
        match c {
            Component::Normal(_) => normal += 1,
            Component::ParentDir | Component::CurDir => return Err("relative parts in path"),
            _ => {}
        }
    }
    if normal < 2 {
        return Err("too close to the drive root");
    }
    let k = key(path);
    for g in guarded() {
        if within(g, &k) {
            return Err("a protected folder");
        }
    }
    if kind == Kind::Rule && personal().iter().any(|p| within(&k, p)) {
        return Err("inside a personal folder");
    }

    let segs: Vec<&str> = k.split('\\').collect();
    let last = *segs.last().unwrap_or(&"");
    // Editor settings and chat history, Windows Prefetch, git data.
    if segs.iter().any(|s| matches!(*s, "user" | "globalstorage" | "prefetch" | ".git")) {
        return Err("on the never list");
    }
    // Browser profiles (logins and cookies): only their cache folders.
    if segs.iter().any(|s| matches!(*s, "user data" | "profiles")) && !PROFILE_CACHES.contains(&last) {
        return Err("a browser profile");
    }
    // Docker's disk, containers and volumes are never deleted, only
    // compacted (which deletes nothing).
    if segs.windows(2).any(|w| w == ["docker", "wsl"]) || segs.contains(&"volumes") {
        return Err("Docker data");
    }
    if matches!(last, "pagefile.sys" | "hiberfil.sys" | "swapfile.sys") {
        return Err("a Windows system file");
    }
    if kind == Kind::Project && !BUILD_NAMES.contains(&last) {
        return Err("not a build folder");
    }
    Ok(())
}

/// Bytes under `path`, without following links. `older` counts only files
/// that have not changed for that long (what a clean with that filter
/// would remove).
pub fn measure(path: &Path, older: Option<Duration>, stop: &AtomicBool) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if is_link(&meta) {
        return 0;
    }
    if meta.is_file() {
        return if old_enough(&meta, older) { meta.len() } else { 0 };
    }
    let cutoff = older.and_then(|d| SystemTime::now().checked_sub(d));
    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            // On Windows this is the directory listing's copy: no extra
            // system call, and it describes the link, not its target.
            let Ok(m) = e.metadata() else { continue };
            if is_link(&m) {
                continue;
            }
            if m.is_dir() {
                stack.push(e.path());
            } else if cutoff.is_none_or(|c| m.modified().is_ok_and(|t| t < c)) {
                total += m.len();
            }
        }
    }
    total
}

fn old_enough(meta: &fs::Metadata, older: Option<Duration>) -> bool {
    let Some(d) = older else { return true };
    let Some(cutoff) = SystemTime::now().checked_sub(d) else { return true };
    meta.modified().is_ok_and(|t| t < cutoff)
}

/// What one delete did.
#[derive(Default)]
pub struct Removed {
    pub bytes: u64,
    /// Files skipped because they were in use or could not be removed.
    pub skipped: u64,
}

/// Delete what is inside `dir` (the folder itself stays), or the whole
/// folder when `whole`. Never follows links: a link inside is left alone.
/// A file that is in use is skipped, never forced. `on_bytes` hears every
/// removed file's size, for the progress bar.
pub fn delete(
    dir: &Path,
    whole: bool,
    older: Option<Duration>,
    stop: &AtomicBool,
    on_bytes: &mut dyn FnMut(u64),
) -> Removed {
    let mut out = Removed::default();
    let Ok(meta) = fs::symlink_metadata(dir) else { return out };
    if is_link(&meta) || !meta.is_dir() {
        return out;
    }
    let cutoff = older.and_then(|d| SystemTime::now().checked_sub(d));
    // Depth-first: files as they are met, folders once emptied.
    let mut stack: Vec<(PathBuf, bool)> = vec![(dir.to_path_buf(), false)];
    while let Some((path, visited)) = stack.pop() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if visited {
            // Fails, as it should, while anything was left inside.
            if path != dir || whole {
                let _ = fs::remove_dir(&path);
            }
            continue;
        }
        stack.push((path.clone(), true));
        let Ok(entries) = fs::read_dir(&path) else { continue };
        for e in entries.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if is_link(&m) {
                continue;
            }
            let p = e.path();
            if m.is_dir() {
                stack.push((p, false));
                continue;
            }
            if cutoff.is_some_and(|c| !m.modified().is_ok_and(|t| t < c)) {
                continue;
            }
            if remove_file(&p, &m) {
                out.bytes += m.len();
                on_bytes(m.len());
            } else {
                out.skipped += 1;
            }
        }
    }
    out
}

/// Remove one file. A read-only one has the flag cleared first (package
/// caches keep their files read-only); one in use stays.
fn remove_file(p: &Path, m: &fs::Metadata) -> bool {
    if fs::remove_file(p).is_ok() {
        return true;
    }
    if m.permissions().readonly() {
        let mut perm = m.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        if fs::set_permissions(p, perm).is_ok() {
            return fs::remove_file(p).is_ok();
        }
    }
    false
}

/// Expand "{a,b}" alternatives, then "*" path segments, to the folders
/// that exist. Never descends through a link.
pub fn glob(pattern: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in braces(pattern) {
        let Some(path) = expand(&p) else { continue };
        let s = path.to_string_lossy().into_owned();
        let mut parts = s.split('\\');
        let Some(root) = parts.next() else { continue };
        let mut current = vec![PathBuf::from(format!("{root}\\"))];
        for seg in parts.filter(|s| !s.is_empty()) {
            let mut next = Vec::new();
            for dir in &current {
                if seg.contains('*') || seg.contains('?') {
                    let Ok(entries) = fs::read_dir(dir) else { continue };
                    for e in entries.flatten() {
                        let Ok(m) = e.metadata() else { continue };
                        if m.is_dir() && !is_link(&m) && wildmatch(seg, &e.file_name().to_string_lossy()) {
                            next.push(e.path());
                        }
                    }
                } else {
                    next.push(dir.join(seg));
                }
            }
            current = next;
        }
        out.extend(current.into_iter().filter(|p| {
            fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !is_link(&m))
        }));
    }
    out.sort();
    out.dedup();
    out
}

fn braces(p: &str) -> Vec<String> {
    let (Some(open), Some(close)) = (p.find('{'), p.find('}')) else {
        return vec![p.to_string()];
    };
    if close < open {
        return vec![p.to_string()];
    }
    let (head, alts, tail) = (&p[..open], &p[open + 1..close], &p[close + 1..]);
    alts.split(',')
        .flat_map(|a| braces(&format!("{head}{a}{tail}")))
        .collect()
}

/// "*" and "?" against one name, case-insensitive.
fn wildmatch(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    let (mut pi, mut ni, mut star, mut mark) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// Free and total bytes on the drive that holds `path`.
pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};
    let root = HSTRING::from(path.as_os_str());
    let (mut free, mut total) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None) }.ok()?;
    Some((free, total))
}

/// The drive Windows runs from, "C:\".
pub fn system_drive() -> PathBuf {
    PathBuf::from(format!("{}\\", env::var("SYSTEMDRIVE").unwrap_or_else(|_| "C:".into())))
}

/// Notch's data folder, the same one Tauri's app_data_dir gives, so the
/// elevated helper (which runs without Tauri) logs to the same file.
pub fn data_dir() -> Option<PathBuf> {
    expand("%APPDATA%\\dev.imadityaa12.notch")
}

/// Append to the cleanup log: every deletion with its path, size and time.
pub fn log(line: &str) {
    let Some(dir) = data_dir() else { return };
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("cleanup.log");
    // Keep the log from growing without end: start over past 2 MB.
    if fs::metadata(&path).is_ok_and(|m| m.len() > 2 * 1024 * 1024) {
        let _ = fs::rename(&path, dir.join("cleanup.old.log"));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {line}", stamp());
    }
}

/// "2026-12-23 14:05:09" in UTC, without a date crate.
fn stamp() -> String {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (days, rem) = (secs / 86400, secs % 86400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards() {
        assert!(wildmatch("*", "Default"));
        assert!(wildmatch("Profile *", "Profile 2"));
        assert!(!wildmatch("Profile *", "Default"));
        assert!(wildmatch("*.default-release", "abcd.default-release"));
    }

    #[test]
    fn brace_alternatives() {
        assert_eq!(braces("a\\{x,y}\\b"), vec!["a\\x\\b", "a\\y\\b"]);
    }

    /// Deletes inside a sandbox: files go, a read-only file goes, a
    /// junction to a folder outside is left alone and its target survives.
    #[test]
    fn delete_stays_inside() {
        let base = env::temp_dir().join(format!("notch-test-{}", std::process::id()));
        let inside = base.join("cache");
        let outside = base.join("keep");
        fs::create_dir_all(inside.join("deep").join("er")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(inside.join("a.bin"), vec![0u8; 1000]).unwrap();
        fs::write(inside.join("deep").join("er").join("b.bin"), vec![0u8; 500]).unwrap();
        let ro = inside.join("readonly.bin");
        fs::write(&ro, vec![0u8; 24]).unwrap();
        let mut perm = fs::metadata(&ro).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&ro, perm).unwrap();
        fs::write(outside.join("precious.txt"), b"keep me").unwrap();
        let link = inside.join("link");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .output()
            .is_ok_and(|o| o.status.success());

        let stop = AtomicBool::new(false);
        assert_eq!(measure(&inside, None, &stop), 1524);
        let mut seen = 0;
        let done = delete(&inside, false, None, &stop, &mut |b| seen += b);
        assert_eq!(done.bytes, 1524);
        assert_eq!(seen, 1524);
        assert!(inside.is_dir(), "the folder itself stays");
        assert!(!inside.join("deep").exists(), "emptied folders go");
        assert!(outside.join("precious.txt").is_file(), "never follows a junction");
        if made {
            assert!(fs::symlink_metadata(&link).is_ok(), "the junction is left alone");
            let _ = fs::remove_dir(&link);
        }
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn never_list() {
        let home = env::var("USERPROFILE").unwrap();
        let local = env::var("LOCALAPPDATA").unwrap();
        let p = |s: &str| PathBuf::from(s);
        assert!(allowed(&p(&home), Kind::Rule).is_err());
        assert!(allowed(&p("C:\\"), Kind::Rule).is_err());
        assert!(allowed(&p("C:\\Windows"), Kind::Rule).is_err());
        assert!(allowed(&p("C:\\Windows\\Prefetch"), Kind::Rule).is_err());
        assert!(allowed(&p(&format!("{local}\\Google\\Chrome\\User Data\\Default")), Kind::Rule).is_err());
        assert!(allowed(&p(&format!("{local}\\Google\\Chrome\\User Data\\Default\\Cache")), Kind::Rule).is_ok());
        assert!(allowed(&p(&format!("{local}\\Docker\\wsl\\disk")), Kind::Rule).is_err());
        let appdata = env::var("APPDATA").unwrap();
        assert!(allowed(&p(&format!("{appdata}\\Code\\User")), Kind::Rule).is_err());
        assert!(allowed(&p(&format!("{appdata}\\Code\\User\\globalStorage")), Kind::Rule).is_err());
        assert!(allowed(&p(&format!("{appdata}\\Code\\Cache")), Kind::Rule).is_ok());
        assert!(allowed(&p(&format!("{local}\\npm-cache\\_npx")), Kind::Rule).is_ok());
        assert!(allowed(&p(&format!("{local}\\pip\\cache\\http-v2")), Kind::Rule).is_ok());
        assert!(allowed(&p(&local), Kind::Rule).is_err());
        assert!(allowed(&p(&format!("{home}\\Desktop\\app\\node_modules")), Kind::Project).is_ok());
        assert!(allowed(&p(&format!("{home}\\Desktop\\app\\src")), Kind::Project).is_err());
        assert!(allowed(&p(&format!("{home}\\Desktop\\app\\..\\x\\node_modules")), Kind::Project).is_err());
    }
}
