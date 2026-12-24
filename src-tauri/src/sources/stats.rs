//! PC stats for the Stats tab: CPU, memory, GPUs, disks, network,
//! temperatures and the apps using the most.
//!
//! Everything comes from sources a normal user can read, no driver or admin
//! rights: performance counters (PDH, by their English names so it works on
//! any Windows language), DXGI and D3DKMT for the GPUs (the same data Task
//! Manager shows, temperature included), and the ACPI thermal zone for the
//! CPU temperature, which is the closest thing to a core temperature Windows
//! offers without a kernel driver.
//!
//! It runs only while the tab is open: the UI turns it on and off with
//! `set_stats`, and the counters are dropped when it is off.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU32, Ordering},
        Condvar, Mutex, OnceLock,
    },
    thread,
    time::Duration,
};

use serde::Serialize;
use tauri::AppHandle;
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Wdk::Graphics::Direct3D::{
        D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo,
        D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID,
        D3DKMT_QUERYADAPTERINFO, KMTQAITYPE_ADAPTERPERFDATA,
    },
    Win32::{
        Foundation::{CloseHandle, LUID},
        Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE},
        Storage::FileSystem::{
            GetDiskFreeSpaceExW, GetDriveTypeW, GetFileVersionInfoSizeW, GetFileVersionInfoW,
            GetLogicalDriveStringsW, VerQueryValueW,
        },
        System::{
            Performance::{
                PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
                PdhGetFormattedCounterArrayW, PdhOpenQueryW, PDH_FMT, PDH_FMT_COUNTERVALUE_ITEM_W,
                PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
            },
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
    },
};

use crate::bus::publish;

const INTERVAL: Duration = Duration::from_millis(1500);
const TOP: usize = 6;
/// DRIVE_FIXED from GetDriveTypeW.
const DRIVE_FIXED: u32 = 3;
/// Doubles, without capping percentages at 100 (CPU utility can pass it).
const FMT: PDH_FMT = PDH_FMT(0x0000_0200 | 0x0000_8000);

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Stats {
    cpu: f64,
    cpu_mhz: Option<f64>,
    cpu_temp: Option<f64>,
    cores: usize,
    ram_used: u64,
    ram_total: u64,
    gpus: Vec<Gpu>,
    /// Busy time of all physical disks, 0 to 100.
    disk_active: f64,
    disks: Vec<Disk>,
    net_down: f64,
    net_up: f64,
    top: Vec<Proc>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Gpu {
    name: String,
    usage: f64,
    temp: Option<f64>,
    mem_used: u64,
    mem_total: u64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Disk {
    name: String,
    used: u64,
    total: u64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Proc {
    /// The executable's description ("Google Chrome"), else its file name.
    name: String,
    /// Full path of the executable, for its icon. None when Windows will not
    /// say (system processes).
    path: Option<String>,
    count: u32,
    cpu: f64,
    ram: u64,
    gpu: f64,
}

/// How many open Stats tabs want data. The thread sleeps while it is 0.
static WANTED: AtomicU32 = AtomicU32::new(0);

fn wake() -> &'static (Mutex<()>, Condvar) {
    static WAKE: OnceLock<(Mutex<()>, Condvar)> = OnceLock::new();
    WAKE.get_or_init(Default::default)
}

#[tauri::command]
pub fn set_stats(on: bool) {
    if on {
        WANTED.fetch_add(1, Ordering::Relaxed);
        wake().1.notify_all();
    } else {
        let _ = WANTED.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1));
    }
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    crate::spawn("stats", move || {
        let mut names = Names::default();
        loop {
            {
                let (lock, cv) = wake();
                let mut guard = lock.lock().unwrap();
                while WANTED.load(Ordering::Relaxed) == 0 {
                    guard = cv.wait(guard).unwrap();
                }
            }
            let Some(mut c) = Counters::open() else {
                eprintln!("stats: performance counters unavailable");
                thread::sleep(Duration::from_secs(10));
                continue;
            };
            let adapters = adapters();
            // Rates need two samples.
            c.collect();
            while WANTED.load(Ordering::Relaxed) > 0 {
                thread::sleep(INTERVAL);
                c.collect();
                let stats = read(&mut c, &adapters, &mut names);
                publish(&app, "stats://snapshot", &stats);
            }
        }
    });
}

/* ---------- Performance counters ---------- */

struct Counters {
    query: PDH_HQUERY,
    cpu: Option<PDH_HCOUNTER>,
    cpu_freq: Option<PDH_HCOUNTER>,
    cpu_perf: Option<PDH_HCOUNTER>,
    thermal: Option<PDH_HCOUNTER>,
    disk_idle: Option<PDH_HCOUNTER>,
    gpu_engine: Option<PDH_HCOUNTER>,
    gpu_mem: Option<PDH_HCOUNTER>,
    net_down: Option<PDH_HCOUNTER>,
    net_up: Option<PDH_HCOUNTER>,
    /// "Process V2" names instances "chrome:1234", so values for one process
    /// can be matched by pid.
    proc_cpu: Option<PDH_HCOUNTER>,
    proc_ram: Option<PDH_HCOUNTER>,
}

// The handles are only used from the stats thread.
unsafe impl Send for Counters {}

impl Counters {
    fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: &str| {
            let mut c = PDH_HCOUNTER::default();
            (unsafe { PdhAddEnglishCounterW(query, &HSTRING::from(path), 0, &mut c) } == 0).then_some(c)
        };
        let cpu = add(r"\Processor Information(_Total)\% Processor Utility")
            .or_else(|| add(r"\Processor(_Total)\% Processor Time"));
        Some(Self {
            query,
            cpu,
            cpu_freq: add(r"\Processor Information(_Total)\Processor Frequency"),
            cpu_perf: add(r"\Processor Information(_Total)\% Processor Performance"),
            thermal: add(r"\Thermal Zone Information(*)\High Precision Temperature"),
            disk_idle: add(r"\PhysicalDisk(_Total)\% Idle Time"),
            gpu_engine: add(r"\GPU Engine(*)\Utilization Percentage"),
            gpu_mem: add(r"\GPU Adapter Memory(*)\Dedicated Usage"),
            net_down: add(r"\Network Interface(*)\Bytes Received/sec"),
            net_up: add(r"\Network Interface(*)\Bytes Sent/sec"),
            proc_cpu: add(r"\Process V2(*)\% Processor Time"),
            proc_ram: add(r"\Process V2(*)\Working Set - Private"),
        })
    }

    fn collect(&mut self) {
        unsafe {
            PdhCollectQueryData(self.query);
        }
    }
}

impl Drop for Counters {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

/// Every instance of a counter: (instance name, value).
fn array(counter: Option<PDH_HCOUNTER>) -> Vec<(String, f64)> {
    let Some(c) = counter else { return Vec::new() };
    unsafe {
        let (mut size, mut count) = (0u32, 0u32);
        let r = PdhGetFormattedCounterArrayW(c, FMT, &mut size, &mut count, None);
        if r != PDH_MORE_DATA || size == 0 {
            return Vec::new();
        }
        // The buffer holds the items followed by their name strings; u64
        // keeps it aligned for the f64 values.
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(c, FMT, &mut size, &mut count, Some(items)) != 0 {
            return Vec::new();
        }
        std::slice::from_raw_parts(items, count as usize)
            .iter()
            .filter(|i| i.FmtValue.CStatus == 0 || i.FmtValue.CStatus == 1)
            .map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue))
            .collect()
    }
}

fn single(counter: Option<PDH_HCOUNTER>) -> Option<f64> {
    let values = array(counter);
    values.iter().find(|(n, _)| n == "_Total").or(values.first()).map(|(_, v)| *v)
}

/* ---------- GPUs ---------- */

struct Adapter {
    name: String,
    luid: LUID,
    mem_total: u64,
}

fn adapters() -> Vec<Adapter> {
    let mut out = Vec::new();
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return out };
    for i in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        let Ok(d) = (unsafe { adapter.GetDesc1() }) else { continue };
        // Skip the software renderer.
        if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || d.VendorId == 0x1414 {
            continue;
        }
        let len = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
        out.push(Adapter {
            name: tidy_gpu_name(&String::from_utf16_lossy(&d.Description[..len])),
            luid: d.AdapterLuid,
            mem_total: d.DedicatedVideoMemory as u64,
        });
    }
    out
}

/// "NVIDIA GeForce RTX 3050 Laptop GPU" to "RTX 3050 Laptop GPU",
/// "AMD Radeon(TM) 660M" to "Radeon 660M".
fn tidy_gpu_name(name: &str) -> String {
    // Drop trademark signs in any form: (TM), (R), ™, ®.
    // Some drivers turn ™ into a plain T glued to the brand ("RadeonT").
    let n: String = name
        .replace("(TM)", "")
        .replace("(R)", "")
        .replace("RadeonT ", "Radeon ")
        .replace("GeForceT ", "GeForce ")
        .chars()
        .filter(|c| c.is_ascii())
        .collect();
    let n = n.trim_start_matches("NVIDIA ").trim_start_matches("GeForce ");
    let n = n.trim_start_matches("AMD ").trim_start_matches("Intel ");
    n.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Temperature in °C from the driver, the way Task Manager reads it. None
/// when the driver does not report one (common for integrated GPUs).
fn gpu_temp(luid: LUID) -> Option<f64> {
    unsafe {
        let mut open = D3DKMT_OPENADAPTERFROMLUID { AdapterLuid: luid, hAdapter: 0 };
        if D3DKMTOpenAdapterFromLuid(&mut open).is_err() {
            return None;
        }
        let mut perf = D3DKMT_ADAPTER_PERFDATA::default();
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: open.hAdapter,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: (&mut perf as *mut D3DKMT_ADAPTER_PERFDATA).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        let ok = D3DKMTQueryAdapterInfo(&mut q).is_ok();
        let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: open.hAdapter });
        // Tenths of a degree Celsius.
        (ok && perf.Temperature > 0 && perf.Temperature < 1500).then(|| perf.Temperature as f64 / 10.0)
    }
}

/// "luid_0x00000000_0x00014cb3" as written in GPU counter instance names.
fn luid_key(l: LUID) -> String {
    format!("luid_0x{:08x}_0x{:08x}", l.HighPart as u32, l.LowPart)
}

/// Field after `key_` in a GPU engine instance name.
fn field<'a>(name: &'a str, key: &str) -> Option<&'a str> {
    let at = name.find(key)? + key.len();
    name[at..].split('_').next()
}

/* ---------- Reading it all ---------- */

#[derive(Default)]
struct Names {
    /// pid to (exe path, display name), for processes seen before.
    by_pid: HashMap<u32, (Option<String>, String)>,
    /// exe path to its description.
    describe: HashMap<String, Option<String>>,
}

fn read(c: &mut Counters, adapters: &[Adapter], names: &mut Names) -> Stats {
    let cores = thread::available_parallelism().map(|n| n.get()).unwrap_or(1);

    let cpu = single(c.cpu).unwrap_or(0.0).clamp(0.0, 100.0);
    let cpu_mhz = match (single(c.cpu_freq), single(c.cpu_perf)) {
        (Some(f), Some(p)) if f > 0.0 => Some(f * p / 100.0),
        (Some(f), _) if f > 0.0 => Some(f),
        _ => None,
    };
    // Tenths of a kelvin; the warmest zone is the one near the CPU.
    let cpu_temp = array(c.thermal)
        .into_iter()
        .map(|(_, v)| v / 10.0 - 273.15)
        .filter(|t| *t > 0.0 && *t < 125.0)
        .fold(None, |m: Option<f64>, t| Some(m.map_or(t, |m| m.max(t))));

    let mut mem = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut mem) };

    // GPU engines: per adapter, the busiest engine type (3D, video decode…),
    // as Task Manager does; per process, the same across its engines.
    let mut by_adapter: HashMap<String, HashMap<String, f64>> = HashMap::new();
    let mut by_pid: HashMap<u32, HashMap<String, f64>> = HashMap::new();
    for (name, v) in array(c.gpu_engine) {
        let n = name.to_lowercase();
        let (Some(pid), Some(engine)) = (field(&n, "pid_"), field(&n, "engtype_")) else { continue };
        if let Some(at) = n.find("luid_") {
            let luid: String = n[at..].splitn(4, '_').take(3).collect::<Vec<_>>().join("_");
            *by_adapter.entry(luid).or_default().entry(engine.to_string()).or_default() += v;
        }
        if let Ok(pid) = pid.parse::<u32>() {
            *by_pid.entry(pid).or_default().entry(engine.to_string()).or_default() += v;
        }
    }
    let busiest = |m: &HashMap<String, f64>| m.values().cloned().fold(0.0, f64::max).min(100.0);
    let gpu_mem: HashMap<String, f64> = array(c.gpu_mem)
        .into_iter()
        .filter_map(|(n, v)| {
            let n = n.to_lowercase();
            let at = n.find("luid_")?;
            Some((n[at..].splitn(4, '_').take(3).collect::<Vec<_>>().join("_"), v))
        })
        .fold(HashMap::new(), |mut m, (k, v)| {
            *m.entry(k).or_insert(0.0) += v;
            m
        });
    let gpus = adapters
        .iter()
        .map(|a| {
            let key = luid_key(a.luid);
            Gpu {
                name: a.name.clone(),
                usage: by_adapter.get(&key).map(busiest).unwrap_or(0.0),
                temp: gpu_temp(a.luid),
                mem_used: gpu_mem.get(&key).copied().unwrap_or(0.0) as u64,
                mem_total: a.mem_total,
            }
        })
        .collect();

    let disk_active = (100.0 - single(c.disk_idle).unwrap_or(100.0)).clamp(0.0, 100.0);
    let net_down = array(c.net_down).iter().map(|(_, v)| v).sum();
    let net_up = array(c.net_up).iter().map(|(_, v)| v).sum();

    Stats {
        cpu,
        cpu_mhz,
        cpu_temp,
        cores,
        ram_used: mem.ullTotalPhys - mem.ullAvailPhys,
        ram_total: mem.ullTotalPhys,
        gpus,
        disk_active,
        disks: disks(),
        net_down,
        net_up,
        top: top_apps(c, cores, &by_pid, busiest, names),
    }
}

fn top_apps(
    c: &Counters,
    cores: usize,
    gpu_by_pid: &HashMap<u32, HashMap<String, f64>>,
    busiest: impl Fn(&HashMap<String, f64>) -> f64,
    names: &mut Names,
) -> Vec<Proc> {
    // "chrome:1234" to pid, name.
    let split = |inst: &str| {
        let (name, pid) = inst.rsplit_once(':')?;
        Some((pid.parse::<u32>().ok()?, name.to_string()))
    };
    let mut per_pid: HashMap<u32, (String, f64, u64)> = HashMap::new();
    for (inst, v) in array(c.proc_cpu) {
        if let Some((pid, name)) = split(&inst) {
            per_pid.entry(pid).or_insert((name, 0.0, 0)).1 = v / cores as f64;
        }
    }
    for (inst, v) in array(c.proc_ram) {
        if let Some((pid, name)) = split(&inst) {
            per_pid.entry(pid).or_insert((name, 0.0, 0)).2 = v as u64;
        }
    }
    names.by_pid.retain(|pid, _| per_pid.contains_key(pid));

    // Group the processes of one app (Chrome's many) under its name.
    let mut groups: HashMap<String, Proc> = HashMap::new();
    for (pid, (raw, cpu, ram)) in per_pid {
        if pid == 0 || raw == "_Total" || raw == "Idle" {
            continue;
        }
        let (path, display) = names
            .by_pid
            .entry(pid)
            .or_insert_with(|| {
                let path = exe_path(pid);
                let display = path
                    .as_ref()
                    .and_then(|p| names.describe.entry(p.clone()).or_insert_with(|| describe(p)).clone())
                    .unwrap_or_else(|| raw.clone());
                (path, display)
            })
            .clone();
        let gpu = gpu_by_pid.get(&pid).map(&busiest).unwrap_or(0.0);
        let g = groups.entry(display.clone()).or_insert(Proc {
            name: display,
            path: None,
            count: 0,
            cpu: 0.0,
            ram: 0,
            gpu: 0.0,
        });
        g.count += 1;
        g.cpu += cpu;
        g.ram += ram;
        g.gpu = (g.gpu + gpu).min(100.0);
        if g.path.is_none() {
            g.path = path;
        }
    }
    let mut list: Vec<Proc> = groups.into_values().collect();
    // Keep the top few by each measure, so the UI can sort without asking.
    let mut keep = Vec::new();
    for key in [0, 1, 2] {
        list.sort_by(|a, b| match key {
            0 => b.cpu.total_cmp(&a.cpu),
            1 => b.ram.cmp(&a.ram),
            _ => b.gpu.total_cmp(&a.gpu),
        });
        for p in list.iter().take(TOP) {
            if !keep.iter().any(|k: &Proc| k.name == p.name) {
                keep.push(p.clone());
            }
        }
    }
    keep
}

fn exe_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// The FileDescription from an executable's version info.
pub fn describe(path: &str) -> Option<String> {
    unsafe {
        let wide = HSTRING::from(path);
        let size = GetFileVersionInfoSizeW(&wide, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&wide, None, size, data.as_mut_ptr().cast()).ok()?;
        // First language and code page listed.
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(data.as_ptr().cast(), &HSTRING::from(r"\VarFileInfo\Translation"), &mut ptr, &mut len).as_bool()
            || len < 4
        {
            return None;
        }
        let pair = *(ptr as *const [u16; 2]);
        let key = format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", pair[0], pair[1]);
        if !VerQueryValueW(data.as_ptr().cast(), &HSTRING::from(key), &mut ptr, &mut len).as_bool() || len == 0 {
            return None;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr as *const u16, len as usize));
        let text = text.trim_end_matches('\0').trim().to_string();
        (!text.is_empty() && text.len() < 60).then_some(text)
    }
}

fn disks() -> Vec<Disk> {
    let mut buf = [0u16; 256];
    let n = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
        .split('\0')
        .filter(|d| !d.is_empty())
        .filter_map(|d| {
            let root = HSTRING::from(d);
            if unsafe { GetDriveTypeW(&root) } != DRIVE_FIXED {
                return None;
            }
            let (mut free, mut total) = (0u64, 0u64);
            unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut total), Some(&mut free)) }.ok()?;
            Some(Disk { name: d.trim_end_matches('\\').to_string(), used: total - free, total })
        })
        .collect()
}
