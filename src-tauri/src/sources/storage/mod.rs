//! Storage cleanup (PLAN.md section 13): find the caches and build folders
//! on this device, show their sizes and clear them.
//!
//! One scan or clean runs at a time. A scan publishes `storage://state`
//! (every item with its size); a clean publishes `storage://progress` as
//! it goes and sends `storage://done` at the end. Everything happens on
//! this PC: no path or size is sent anywhere.

mod catalog;
mod elevated;
mod fsops;
mod growth;
mod projects;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex, MutexGuard, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::{bus::publish, settings};
use catalog::{closed_block, command_allowed, command_size, detected, locate, rules, run, run_or_stop, Procs, Rule};
use fsops::{allowed, delete, disk_space, key, log, measure, system_drive, Kind};
pub use growth::Growth;

pub use elevated::main as elevated_main;

/// One line in the cleanup list.
#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    id: String,
    name: String,
    /// "dev", "docker", "temp", "gpu", "browser", "editor", "system" or
    /// "project".
    group: String,
    tier: String,
    /// None when it cannot be measured right now (Docker not running).
    size: Option<u64>,
    path: Option<String>,
    /// How many folders the item covers (browser profiles, monorepos).
    count: usize,
    note: Option<String>,
    /// Why it cannot be cleaned right now ("Close Chrome first").
    blocked: Option<String>,
    warn: Option<String>,
    admin: bool,
    manual: bool,
    age_days: Option<u64>,
    /// What the tool's own clean keeps because it is still in use (pnpm
    /// keeps the packages projects use). Left out of `size`.
    kept: Option<u64>,
}

#[derive(Serialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
struct State {
    scanning: bool,
    scanned_at: Option<u64>,
    items: Vec<Item>,
    growth: Vec<Growth>,
    /// Free and total bytes on the system drive.
    free: u64,
    total: u64,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Progress {
    active: bool,
    label: String,
    freed: u64,
    total: u64,
    done: usize,
    count: usize,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Skip {
    name: String,
    reason: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Done {
    freed: u64,
    skipped: Vec<Skip>,
    /// The weekly clean, not a button.
    auto: bool,
    cancelled: bool,
}

/// What the last scan found, kept for cleaning.
#[derive(Clone)]
enum Target {
    Rule { rule: &'static Rule, paths: Vec<PathBuf> },
    Project { dir: PathBuf, folders: Vec<PathBuf> },
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static TARGETS: Mutex<Option<HashMap<String, (Target, Item)>>> = Mutex::new(None);
/// Held by the scan or clean that is running.
static WORK: Mutex<()> = Mutex::new(());
static SCAN_QUEUED: AtomicBool = AtomicBool::new(false);
static GROWTH_RUNNING: AtomicBool = AtomicBool::new(false);
/// Stop button: ends the clean at the next file.
static STOP: AtomicBool = AtomicBool::new(false);
static NEVER: AtomicBool = AtomicBool::new(false);
/// A clean is waiting: the scan stops and keeps the results it had.
static YIELD: AtomicBool = AtomicBool::new(false);
/// Cleans waiting for WORK. YIELD stays set until the last one has it.
static WAITING: AtomicUsize = AtomicUsize::new(0);

/// Take WORK for a clean: any scan gives way at once, and no scan that
/// starts meanwhile can run first.
fn claim_for_clean() -> Option<MutexGuard<'static, ()>> {
    WAITING.fetch_add(1, Ordering::SeqCst);
    YIELD.store(true, Ordering::SeqCst);
    let guard = WORK.lock().ok();
    if WAITING.fetch_sub(1, Ordering::SeqCst) == 1 {
        YIELD.store(false, Ordering::SeqCst);
    }
    guard
}
static LAST_SCAN: Mutex<Option<Instant>> = Mutex::new(None);
static APP: OnceLock<AppHandle> = OnceLock::new();
/// Rule id to the bytes its tool left after its last clean, so the list
/// shows what can still be freed, not what the tool will keep.
static FLOORS: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);

fn floors_file() -> Option<PathBuf> {
    fsops::data_dir().map(|d| d.join("cleanup-floors.json"))
}

fn floor(id: &str) -> Option<u64> {
    let mut g = FLOORS.lock().ok()?;
    let map = g.get_or_insert_with(|| {
        floors_file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    });
    map.get(id).copied()
}

fn set_floor(id: &str, bytes: u64) {
    let _ = floor(id);
    let Ok(mut g) = FLOORS.lock() else { return };
    let map = g.get_or_insert_with(HashMap::new);
    map.insert(id.to_string(), bytes);
    if let Some(p) = floors_file() {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, serde_json::to_string(map).unwrap_or_default());
    }
}

/// (what can be freed, what the tool keeps) for a rule cleaned by its own
/// command, from its measured size.
fn split(rule: &Rule, size: Option<u64>) -> (Option<u64>, Option<u64>) {
    match (size, rule.clean.run.is_some().then(|| floor(&rule.id)).flatten()) {
        (Some(s), Some(f)) => {
            let kept = f.min(s);
            (Some(s - kept), (kept > 0).then_some(kept))
        }
        (s, _) => (s, None),
    }
}

const LOW: f64 = 10.0;
const REARM: f64 = 12.0;
const WEEK_MS: u64 = 7 * 86_400_000;
const RESCAN: Duration = Duration::from_secs(6 * 3600);
/// Docker Desktop wakes its engine on the first command after Resource
/// Saver paused it, which can take well over ten seconds.
const SERVICE_WAIT: Duration = Duration::from_secs(30);

pub fn start(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let app = app.clone();
    crate::spawn("storage-watch", move || {
        thread::sleep(Duration::from_secs(20));
        let mut armed = true;
        loop {
            if settings::enabled(&app, |m| m.storage) {
                let stale = LAST_SCAN.lock().ok().and_then(|l| *l).is_none_or(|t| t.elapsed() > RESCAN);
                if stale {
                    scan(&app);
                }
                low_space(&app, &mut armed);
                weekly(&app);
                if growth::due() {
                    growth_pass(&app);
                }
            }
            thread::sleep(Duration::from_secs(300));
        }
    });
}

/// "Storage low · 8% free" once each time free space falls below 10%.
fn low_space(app: &AppHandle, armed: &mut bool) {
    let Some((free, total)) = disk_space(&system_drive()) else { return };
    if total == 0 {
        return;
    }
    let percent = free as f64 / total as f64 * 100.0;
    if percent < LOW && *armed {
        *armed = false;
        #[derive(Serialize, Clone)]
        struct Low {
            percent: f64,
            free: u64,
        }
        let _ = app.emit("storage://low", Low { percent, free });
    } else if percent >= REARM {
        *armed = true;
    }
}

/// The weekly clean of everything the person set to "always".
fn weekly(app: &AppHandle) {
    let s = settings::get(app);
    if !s.cleanup.weekly || growth::now_ms().saturating_sub(s.cleanup.last_auto.unwrap_or(0)) < WEEK_MS {
        return;
    }
    let app = app.clone();
    crate::spawn("storage-weekly", move || {
        let Ok(_work) = WORK.lock() else { return };
        do_scan(&app);
        let s = settings::get(&app);
        let ids: Vec<String> = items()
            .into_iter()
            .filter(|i| {
                !i.admin && !i.manual && i.blocked.is_none() && choice(&s.cleanup, &i.id, &i.tier) == "always"
            })
            .map(|i| i.id)
            .collect();
        settings::set_last_auto(&app, growth::now_ms());
        if !ids.is_empty() {
            do_clean(&app, &ids, true);
            do_scan(&app);
        }
    });
}

/// The person's choice for a rule, or its tier's default (section 13d).
fn choice<'a>(c: &'a settings::Cleanup, id: &str, tier: &str) -> &'a str {
    if let Some(v) = c.choices.get(id) {
        return v.as_str();
    }
    match tier {
        "safe" => "always",
        "never" => "never",
        _ => "ask",
    }
}

fn items() -> Vec<Item> {
    STATE.lock().ok().and_then(|s| s.as_ref().map(|s| s.items.clone())).unwrap_or_default()
}

fn update(app: &AppHandle, f: impl FnOnce(&mut State)) {
    let Ok(mut guard) = STATE.lock() else { return };
    let state = guard.get_or_insert_with(State::default);
    f(state);
    publish(app, "storage://state", state);
}

/// Lower this thread's CPU and disk priority (the scan reads a lot).
fn background(on: bool) {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END,
    };
    unsafe {
        let _ = SetThreadPriority(
            GetCurrentThread(),
            if on { THREAD_MODE_BACKGROUND_BEGIN } else { THREAD_MODE_BACKGROUND_END },
        );
    }
}

/// Start a scan unless one is already waiting.
fn scan(app: &AppHandle) {
    if SCAN_QUEUED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    crate::spawn("storage-scan", move || {
        let Ok(_work) = WORK.lock() else { return };
        SCAN_QUEUED.store(false, Ordering::SeqCst);
        do_scan(&app);
    });
}

/// Detect, locate and measure every rule, then the projects. Runs with
/// WORK held.
fn do_scan(app: &AppHandle) {
    background(true);
    let (free, total) = disk_space(&system_drive()).unwrap_or((0, 0));
    update(app, |s| {
        s.scanning = true;
        if total > 0 {
            s.free = free;
            s.total = total;
        }
    });
    let gave_way = |app: &AppHandle| {
        if !YIELD.load(Ordering::SeqCst) {
            return false;
        }
        update(app, |s| s.scanning = false);
        background(false);
        true
    };
    let procs = Procs::read();
    let mut list: Vec<(Target, Item)> = Vec::new();
    let mut service: HashMap<String, bool> = HashMap::new();

    for rule in rules() {
        if YIELD.load(Ordering::SeqCst) {
            break;
        }
        if !detected(rule, &procs) {
            continue;
        }
        let paths = locate(rule, &YIELD);
        let mut blocked = closed_block(rule, &procs);
        if let Some(cmd) = &rule.when.service_running {
            let ok = *service
                .entry(cmd.clone())
                .or_insert_with(|| run_or_stop(cmd, SERVICE_WAIT, &YIELD).is_some_and(|(ok, _)| ok));
            if !ok && blocked.is_none() {
                let open = rule.when.service_app.as_deref().is_some_and(|a| procs.running(a));
                blocked = Some(if open {
                    "Docker is not answering yet. Measure again in a moment".into()
                } else {
                    "Start Docker to measure and clean".into()
                });
            }
        }
        let size = match &rule.location.size {
            Some(cmd) => {
                if blocked.is_some() {
                    None
                } else {
                    command_size(cmd, &YIELD)
                }
            }
            None => {
                if paths.is_empty() {
                    continue;
                }
                Some(paths.iter().map(|p| measure(p, rule.older(), &YIELD)).sum())
            }
        };
        let (size, kept) = split(rule, size);
        let item = Item {
            id: rule.id.clone(),
            name: rule.name.clone(),
            group: rule.group.clone(),
            tier: rule.tier.clone(),
            size,
            kept,
            path: paths.first().map(|p| p.display().to_string()),
            count: paths.len(),
            note: rule.note.clone(),
            blocked,
            warn: None,
            admin: rule.when.admin,
            manual: rule.when.manual,
            age_days: None,
        };
        list.push((Target::Rule { rule, paths }, item));
    }

    if gave_way(app) {
        return;
    }
    // The caches are ready: show them while the slower project walk runs,
    // and let a clean use them (projects keep the last scan's targets).
    if let Ok(mut t) = TARGETS.lock() {
        let map = t.get_or_insert_with(HashMap::new);
        for (target, item) in &list {
            map.insert(item.id.clone(), (target.clone(), item.clone()));
        }
    }
    let first: Vec<Item> = list.iter().map(|(_, i)| i.clone()).collect();
    update(app, |s| {
        if s.items.is_empty() {
            s.items = first;
        }
    });

    let found = projects::scan(&YIELD);
    if gave_way(app) {
        return;
    }
    if found.yarn_berry > 0 {
        let n = found.yarn_berry;
        let warn = format!(
            "{n} {} from this cache and will need yarn install",
            if n == 1 { "project runs" } else { "projects run" }
        );
        for (t, i) in &mut list {
            if matches!(t, Target::Rule { rule, .. } if rule.check.as_deref() == Some("yarn-berry")) {
                i.warn = Some(warn.clone());
            }
        }
    }

    for p in found.projects {
        let size: u64 = p.folders.iter().map(|f| f.1).sum();
        let mut names: Vec<String> = p
            .folders
            .iter()
            .filter_map(|(f, _)| f.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        names.sort();
        names.dedup();
        let item = Item {
            id: format!("project:{}", key(&p.dir)),
            name: p.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            group: "project".into(),
            tier: "ask".into(),
            size: Some(size),
            path: Some(p.dir.display().to_string()),
            count: p.folders.len(),
            note: Some(names.join(", ")),
            blocked: p.in_use.then(|| "Its app is running".into()),
            warn: None,
            admin: false,
            manual: false,
            age_days: Some(p.age_days),
            kept: None,
        };
        list.push((
            Target::Project { dir: p.dir, folders: p.folders.into_iter().map(|f| f.0).collect() },
            item,
        ));
    }

    list.sort_by(|a, b| b.1.size.unwrap_or(0).cmp(&a.1.size.unwrap_or(0)));
    let named = named_paths(&list);
    let items: Vec<Item> = list.iter().map(|(_, i)| i.clone()).collect();
    if let Ok(mut t) = TARGETS.lock() {
        *t = Some(list.into_iter().map(|(t, i)| (i.id.clone(), (t, i))).collect());
    }
    let (free, total) = disk_space(&system_drive()).unwrap_or((0, 0));
    let growth = growth::known(&named);
    update(app, |s| {
        s.scanning = false;
        s.scanned_at = Some(growth::now_ms());
        s.items = items;
        s.growth = growth;
        s.free = free;
        s.total = total;
    });
    if let Ok(mut l) = LAST_SCAN.lock() {
        *l = Some(Instant::now());
    }
    background(false);
}

/// Every folder a rule or project names, for the growth watch to leave out.
fn named_paths(list: &[(Target, Item)]) -> Vec<String> {
    let mut out = Vec::new();
    for (t, _) in list {
        match t {
            Target::Rule { paths, .. } => out.extend(paths.iter().map(|p| key(p))),
            Target::Project { folders, .. } => out.extend(folders.iter().map(|p| key(p))),
        }
    }
    out
}

/// The daily growth pass, on its own thread: it only reads.
fn growth_pass(app: &AppHandle) {
    if GROWTH_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    crate::spawn("storage-growth", move || {
        background(true);
        let named: Vec<String> = TARGETS
            .lock()
            .ok()
            .and_then(|t| t.as_ref().map(|t| named_paths(&t.values().cloned().collect::<Vec<_>>())))
            .unwrap_or_default();
        let growth = growth::pass(&named, &NEVER);
        update(&app, |s| s.growth = growth);
        GROWTH_RUNNING.store(false, Ordering::SeqCst);
    });
}

/// Progress for the bar, sent at most ten times a second.
struct Meter<'a> {
    app: &'a AppHandle,
    p: Progress,
    sent: Instant,
}

impl Meter<'_> {
    fn add(&mut self, bytes: u64) {
        self.p.freed += bytes;
        if self.sent.elapsed() > Duration::from_millis(100) {
            self.send();
        }
    }
    fn send(&mut self) {
        self.sent = Instant::now();
        publish(self.app, "storage://progress", &self.p);
    }
}

/// Clean these items. Runs with WORK held. Admin and manual items are not
/// cleaned here: they go through `do_clean_system`.
fn do_clean(app: &AppHandle, ids: &[String], auto: bool) -> Done {
    STOP.store(false, Ordering::SeqCst);
    let targets = TARGETS.lock().ok().and_then(|t| t.clone()).unwrap_or_default();
    let plan: Vec<(Target, Item)> = ids
        .iter()
        .filter_map(|id| targets.get(id).cloned())
        .filter(|(_, i)| !i.admin && !i.manual)
        .collect();
    let mut meter = Meter {
        app,
        p: Progress {
            active: true,
            label: String::new(),
            freed: 0,
            total: plan.iter().map(|(_, i)| i.size.unwrap_or(0)).sum(),
            done: 0,
            count: plan.len(),
        },
        sent: Instant::now(),
    };
    meter.send();
    let procs = Procs::read();
    let mut skipped = Vec::new();
    let skip = |skipped: &mut Vec<Skip>, item: &Item, reason: &str| {
        skipped.push(Skip { name: item.name.clone(), reason: reason.into() })
    };

    for (target, item) in &plan {
        if STOP.load(Ordering::SeqCst) {
            break;
        }
        meter.p.label = item.name.clone();
        meter.send();
        match target {
            Target::Rule { rule, paths } => {
                // Conditions are checked again: the scan may be old.
                if let Some(why) = closed_block(rule, &procs) {
                    skip(&mut skipped, item, &why);
                } else if rule
                    .when
                    .service_running
                    .as_ref()
                    .is_some_and(|c| !run(c, SERVICE_WAIT).is_some_and(|(ok, _)| ok))
                {
                    skip(&mut skipped, item, "Docker was not running");
                } else if let Some(cmd) = &rule.clean.run {
                    if !command_allowed(cmd) {
                        log(&format!("refused command for {}: {cmd}", rule.id));
                        skip(&mut skipped, item, "Refused by the safety rules");
                    } else {
                        let before = size_of(rule, paths);
                        let ok = run(cmd, Duration::from_secs(600)).is_some_and(|(ok, _)| ok);
                        for path in paths {
                            for name in &rule.clean.also_delete {
                                let left = path.join(name);
                                if !left.is_dir() {
                                    continue;
                                }
                                if let Err(why) = allowed(&left, Kind::Rule) {
                                    log(&format!("refused {} ({why})", left.display()));
                                    continue;
                                }
                                let done = delete(&left, false, None, &STOP, &mut |_| {});
                                log(&format!(
                                    "deleted inside {} {} bytes, {} files in use skipped",
                                    left.display(),
                                    done.bytes,
                                    done.skipped
                                ));
                            }
                        }
                        let after = size_of(rule, paths);
                        // What is left is what the tool keeps on purpose.
                        if ok {
                            set_floor(&rule.id, after);
                        }
                        let freed = before.saturating_sub(after);
                        meter.add(freed);
                        log(&format!("ran \"{cmd}\" for {}, freed {freed} bytes{}", rule.id, if ok { "" } else { " (it reported an error)" }));
                        if !ok && freed == 0 {
                            skip(&mut skipped, item, "Its clean command failed");
                        }
                    }
                } else if rule.clean.delete.as_deref() == Some("contents") {
                    for path in paths {
                        if let Err(why) = allowed(path, Kind::Rule) {
                            log(&format!("refused {} ({why})", path.display()));
                            continue;
                        }
                        let done = delete(path, false, rule.older(), &STOP, &mut |b| meter.add(b));
                        log(&format!(
                            "deleted inside {} {} bytes, {} files in use skipped",
                            path.display(),
                            done.bytes,
                            done.skipped
                        ));
                    }
                }
            }
            Target::Project { dir, folders } => {
                if procs.runs_from(dir) {
                    skip(&mut skipped, item, "Its app was running");
                } else {
                    let root = key(dir);
                    for folder in folders {
                        // Still a build folder inside this project.
                        if !fsops::within(&key(folder), &root) || !folder.is_dir() {
                            continue;
                        }
                        if let Err(why) = allowed(folder, Kind::Project) {
                            log(&format!("refused {} ({why})", folder.display()));
                            continue;
                        }
                        let done = delete(folder, true, None, &STOP, &mut |b| meter.add(b));
                        log(&format!("deleted {} {} bytes, {} files in use skipped", folder.display(), done.bytes, done.skipped));
                    }
                }
            }
        }
        meter.p.done += 1;
        meter.send();
    }

    let cancelled = STOP.swap(false, Ordering::SeqCst);
    remeasure(app, &plan);
    meter.p.active = false;
    meter.send();
    let done = Done { freed: meter.p.freed, skipped, auto, cancelled };
    let _ = app.emit("storage://done", &done);
    done
}

/// Show the cleaned items' new sizes and the free space at once, instead
/// of after the full scan that follows a clean (a minute or two).
fn remeasure(app: &AppHandle, plan: &[(Target, Item)]) {
    let fresh: Vec<Item> = plan
        .iter()
        .map(|(target, item)| {
            let mut item = item.clone();
            match target {
                Target::Rule { rule, paths } => {
                    let (size, kept) = split(rule, Some(size_of(rule, paths)));
                    item.size = size;
                    item.kept = kept;
                }
                Target::Project { folders, .. } => {
                    item.size = Some(folders.iter().map(|f| measure(f, None, &NEVER)).sum());
                }
            }
            item
        })
        .collect();
    if let Ok(mut t) = TARGETS.lock() {
        if let Some(map) = t.as_mut() {
            for i in &fresh {
                if let Some(entry) = map.get_mut(&i.id) {
                    entry.1 = i.clone();
                }
            }
        }
    }
    let (free, total) = disk_space(&system_drive()).unwrap_or((0, 0));
    update(app, |s| {
        for i in &fresh {
            if let Some(old) = s.items.iter_mut().find(|o| o.id == i.id) {
                *old = i.clone();
            }
        }
        if total > 0 {
            s.free = free;
            s.total = total;
        }
    });
}

fn size_of(rule: &Rule, paths: &[PathBuf]) -> u64 {
    match &rule.location.size {
        Some(cmd) => command_size(cmd, &NEVER).unwrap_or(0),
        None => paths.iter().map(|p| measure(p, rule.older(), &NEVER)).sum(),
    }
}

/// System files and the Docker disk, behind one admin prompt.
fn do_clean_system(app: &AppHandle, ids: &[String]) {
    let targets = TARGETS.lock().ok().and_then(|t| t.clone()).unwrap_or_default();
    let mut chosen: Vec<&Item> = ids
        .iter()
        .filter_map(|id| targets.get(id).map(|(_, i)| i))
        .filter(|i| i.admin)
        .collect();
    let mut skipped = Vec::new();
    let mut p = Progress {
        active: true,
        label: "System files".into(),
        freed: 0,
        total: chosen.iter().map(|i| i.size.unwrap_or(0)).sum(),
        done: 0,
        count: chosen.len(),
    };
    publish(app, "storage://progress", &p);
    if chosen.iter().any(|i| i.id == "docker-disk") {
        p.label = "Stopping Docker".into();
        publish(app, "storage://progress", &p);
        if !elevated::stop_docker() {
            skipped.push(Skip { name: "Docker disk".into(), reason: "Quit Docker Desktop first".into() });
            chosen.retain(|i| i.id != "docker-disk");
        }
    }
    let mut freed = 0;
    if !chosen.is_empty() {
        p.label = "Waiting for the admin prompt".into();
        publish(app, "storage://progress", &p);
        let ids: Vec<String> = chosen.iter().map(|i| i.id.clone()).collect();
        match elevated::launch(&ids) {
            Ok(bytes) => freed = bytes,
            Err(reason) => skipped.push(Skip { name: "System files".into(), reason }),
        }
    }
    p.active = false;
    p.freed = freed;
    p.done = p.count;
    publish(app, "storage://progress", &p);
    let _ = app.emit("storage://done", &Done { freed, skipped, auto: false, cancelled: false });
}

/* ---------- Commands from the UI ---------- */

/// Measure again (opening the cleanup list, or the refresh button).
#[tauri::command]
pub fn storage_scan(app: AppHandle) {
    scan(&app);
}

/// Clean these items now. The UI has already shown the dry run (the list
/// with sizes) and the undo pill.
#[tauri::command]
pub fn storage_clean(app: AppHandle, ids: Vec<String>) {
    crate::spawn("storage-clean", move || {
        let Some(_work) = claim_for_clean() else { return };
        do_clean(&app, &ids, false);
        do_scan(&app);
    });
}

/// The "Clean system files" button: one admin prompt for all of them.
#[tauri::command]
pub fn storage_clean_system(app: AppHandle, ids: Vec<String>) {
    crate::spawn("storage-system", move || {
        let Some(_work) = claim_for_clean() else { return };
        do_clean_system(&app, &ids);
        do_scan(&app);
    });
}

/// Look again at which apps are open, while the cleanup list shows, so a
/// cache whose app was just closed can be cleaned without measuring again.
#[tauri::command]
pub fn storage_recheck(app: AppHandle) {
    crate::spawn("storage-recheck", move || {
        let procs = Procs::names();
        let mut changed: Vec<Item> = Vec::new();
        if let Ok(mut t) = TARGETS.lock() {
            for (target, item) in t.iter_mut().flat_map(|m| m.values_mut()) {
                let Target::Rule { rule, .. } = target else { continue };
                if rule.when.app_closed.is_none() {
                    continue;
                }
                let blocked = closed_block(rule, &procs);
                if blocked != item.blocked {
                    item.blocked = blocked;
                    changed.push(item.clone());
                }
            }
        }
        if changed.is_empty() {
            return;
        }
        update(&app, |s| {
            for i in &changed {
                if let Some(old) = s.items.iter_mut().find(|o| o.id == i.id) {
                    old.blocked = i.blocked.clone();
                }
            }
        });
    });
}

/// Stop the clean that is running, at the next file.
#[tauri::command]
pub fn storage_stop() {
    STOP.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Measures this PC without deleting anything:
    /// `cargo test --lib dry_run -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn dry_run() {
        let t = Instant::now();
        let procs = Procs::read();
        for rule in rules() {
            if !detected(rule, &procs) {
                continue;
            }
            let paths = locate(rule, &NEVER);
            let size: u64 = match &rule.location.size {
                Some(c) => command_size(c, &NEVER).unwrap_or(0),
                None => paths.iter().map(|p| measure(p, rule.older(), &NEVER)).sum(),
            };
            let refused: Vec<_> = paths.iter().filter_map(|p| allowed(p, Kind::Rule).err()).collect();
            println!("{:<26} {:>8} MB  {} folders {:?}", rule.id, size >> 20, paths.len(), refused);
        }
        let found = projects::scan(&NEVER);
        for p in &found.projects {
            let size: u64 = p.folders.iter().map(|f| f.1).sum();
            println!("project {:<50} {:>8} MB  {} d  in use {}", p.dir.display(), size >> 20, p.age_days, p.in_use);
        }
        println!("yarn berry projects: {}; took {:?}", found.yarn_berry, t.elapsed());
    }
}
