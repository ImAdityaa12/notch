//! Project build folders (PLAN.md section 13e). Rules cannot list
//! everyone's projects, so this walks the user's folders for build output,
//! recognised by a marker file next to it.

use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::SystemTime,
};

use super::{
    catalog::Procs,
    fsops::{allowed, is_link, measure, Kind},
};

pub struct Project {
    pub dir: PathBuf,
    /// Build folders inside it, with their sizes.
    pub folders: Vec<(PathBuf, u64)>,
    /// Days since anything else in the project changed.
    pub age_days: u64,
    /// A program is running from inside the project.
    pub in_use: bool,
}

pub struct Found {
    pub projects: Vec<Project>,
    /// Yarn 2+ projects that run from the global cache.
    pub yarn_berry: usize,
}

/// Do not go deeper than this below a starting folder.
const MAX_DEPTH: usize = 7;
/// Stop after this many folders, so a huge drive cannot stall the scan.
const MAX_DIRS: usize = 120_000;

/// Folders never walked into: system folders, app data, and build output
/// itself.
const SKIP: [&str; 14] = [
    "appdata", "windows", "program files", "program files (x86)", "programdata", "$recycle.bin",
    "system volume information", "recovery", "node_modules", ".git", "msocache", "perflogs",
    "$windows.~bt", "$windows.~ws",
];

pub fn scan(stop: &AtomicBool) -> Found {
    let procs = Procs::read();
    let mut roots: Vec<(PathBuf, usize)> = Vec::new();
    if let Ok(home) = env::var("USERPROFILE") {
        roots.push((PathBuf::from(home), MAX_DEPTH));
    }
    // Projects kept on other drives (D:\code). The system drive's own root
    // holds Windows and Program Files; only the user folder is walked there.
    let system = env::var("SYSTEMDRIVE").unwrap_or_else(|_| "C:".into()).to_lowercase();
    for d in fixed_drives() {
        if !d.to_lowercase().starts_with(&system) {
            roots.push((PathBuf::from(d), 5));
        }
    }

    let mut projects: Vec<Project> = Vec::new();
    let mut yarn_berry = 0;
    let mut seen = 0usize;
    for (root, depth) in roots {
        let mut stack = vec![(root, 0usize)];
        while let Some((dir, level)) = stack.pop() {
            if seen >= MAX_DIRS || stop.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            seen += 1;
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            let mut files = HashSet::new();
            let mut dirs = Vec::new();
            let mut py = false;
            for e in entries.flatten() {
                let Ok(m) = e.metadata() else { continue };
                if is_link(&m) {
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_lowercase();
                if m.is_dir() {
                    dirs.push((name, e.path()));
                } else {
                    py |= name.ends_with(".py");
                    files.insert(name);
                }
            }

            let gitignore = fs::read_to_string(dir.join(".gitignore")).unwrap_or_default();
            let ignored = |name: &str| {
                gitignore.lines().map(str::trim).any(|l| {
                    let l = l.trim_start_matches('/').trim_end_matches('/');
                    l.eq_ignore_ascii_case(name)
                })
            };
            let node = files.contains("package.json");
            let cargo = files.contains("cargo.toml");
            let gradle = ["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts"]
                .iter()
                .any(|f| files.contains(*f));
            let python = py || files.contains("pyproject.toml") || files.contains("requirements.txt");
            if files.contains(".yarnrc.yml") {
                let rc = fs::read_to_string(dir.join(".yarnrc.yml")).unwrap_or_default();
                if !rc.replace(' ', "").to_lowercase().contains("enableglobalcache:false") {
                    yarn_berry += 1;
                }
            }

            let mut builds = Vec::new();
            for (name, path) in &dirs {
                let is_build = match name.as_str() {
                    "node_modules" | ".next" | ".turbo" | ".nuxt" => node,
                    // A folder named dist or build may hold sources; only
                    // when the project's .gitignore says it is output.
                    "dist" => node && ignored(name),
                    "build" => (node && ignored(name)) || gradle,
                    "target" => cargo,
                    ".gradle" => gradle,
                    "venv" | ".venv" => python && path.join("pyvenv.cfg").is_file(),
                    "__pycache__" => python,
                    _ => false,
                };
                if is_build && allowed(path, Kind::Project).is_ok() {
                    builds.push(path.clone());
                }
            }

            if !builds.is_empty() {
                let folders: Vec<(PathBuf, u64)> =
                    builds.iter().map(|p| (p.clone(), measure(p, None, stop))).collect();
                projects.push(Project {
                    age_days: age_days(&dir, &builds),
                    in_use: procs.runs_from(&dir),
                    dir: dir.clone(),
                    folders,
                });
            }

            if level + 1 > depth {
                continue;
            }
            for (name, path) in dirs {
                if SKIP.contains(&name.as_str()) || builds.contains(&path) {
                    continue;
                }
                // Hidden folders (.cache, .vscode) hold tools, not projects,
                // and a virtualenv of any name holds installed packages.
                if name.starts_with('.') || path.join("pyvenv.cfg").is_file() {
                    continue;
                }
                stack.push((path, level + 1));
            }
        }
    }

    Found { projects: merge(projects), yarn_berry }
}

/// Projects smaller than this are not listed.
const MIN_SIZE: u64 = 1 << 20;

/// A monorepo's packages (or a Django project's apps) each have their own
/// build folders: show them as one project, under the git repository they
/// belong to, or the outermost folder.
fn merge(mut list: Vec<Project>) -> Vec<Project> {
    for p in &mut list {
        if let Some(root) = repo_root(&p.dir) {
            p.dir = root;
        }
    }
    list.sort_by_key(|p| super::fsops::key(&p.dir));
    let mut out: Vec<Project> = Vec::new();
    for p in list {
        let k = super::fsops::key(&p.dir);
        if let Some(outer) = out.iter_mut().find(|o| super::fsops::within(&k, &super::fsops::key(&o.dir))) {
            outer.folders.extend(p.folders);
            outer.age_days = outer.age_days.min(p.age_days);
            outer.in_use |= p.in_use;
        } else {
            out.push(p);
        }
    }
    out.retain(|p| p.folders.iter().map(|f| f.1).sum::<u64>() >= MIN_SIZE);
    out
}

/// The nearest folder at or above `dir` with a `.git`, below the user
/// folder or a drive root.
fn repo_root(dir: &Path) -> Option<PathBuf> {
    let home = env::var("USERPROFILE").map(|h| super::fsops::key(Path::new(&h))).unwrap_or_default();
    let mut cur = Some(dir);
    for _ in 0..8 {
        let d = cur?;
        if super::fsops::key(d) == home || d.parent().is_none() {
            return None;
        }
        if d.join(".git").exists() {
            return Some(d.to_path_buf());
        }
        cur = d.parent();
    }
    None
}

/// Days since the newest change in the project, build folders aside: its
/// direct children and the git index (written by every commit and
/// checkout).
fn age_days(dir: &Path, builds: &[PathBuf]) -> u64 {
    let mut newest: Option<SystemTime> = None;
    let mut see = |t: SystemTime| newest = Some(newest.map_or(t, |n| n.max(t)));
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if builds.contains(&e.path()) {
                continue;
            }
            if let Ok(t) = e.metadata().and_then(|m| m.modified()) {
                see(t);
            }
        }
    }
    if let Ok(t) = fs::metadata(dir.join(".git").join("index")).and_then(|m| m.modified()) {
        see(t);
    }
    newest
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .map(|d| d.as_secs() / 86400)
        .unwrap_or(0)
}

/// "D:\" and other fixed drives.
fn fixed_drives() -> Vec<String> {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives}};
    const DRIVE_FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|d| unsafe { GetDriveTypeW(&HSTRING::from(d.as_str())) } == DRIVE_FIXED)
        .collect()
}
