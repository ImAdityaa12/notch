//! System files that need admin (PLAN.md section 13f: one admin prompt).
//! Notch starts a second copy of itself through the UAC prompt with the ids
//! of the rules to clean. That copy takes rule ids, never paths: it reads
//! the built-in catalog itself and applies the same safety rules, so no
//! other program can hand it something to delete. It reports the bytes it
//! freed through its exit code, in MiB.

use std::{
    fs,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::atomic::AtomicBool,
};

use super::{
    catalog::{locate, rule},
    fsops::{allowed, delete, log, Kind},
};

const FLAG: &str = "--notch-clean-system";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// When this process is the elevated helper: do the work and return the
/// exit code. None for a normal start.
pub fn main() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(FLAG) {
        return None;
    }
    let ids = args.next().unwrap_or_default();
    let stop = AtomicBool::new(false);
    let mut freed = 0u64;
    for id in ids.split(',') {
        let Some(r) = rule(id) else { continue };
        if !r.when.admin {
            continue;
        }
        if r.clean.compact {
            freed += compact(&locate(r, &stop));
            continue;
        }
        if r.clean.delete.as_deref() != Some("contents") {
            continue;
        }
        for path in locate(r, &stop) {
            if let Err(why) = allowed(&path, Kind::Rule) {
                log(&format!("refused {} ({why})", path.display()));
                continue;
            }
            let done = delete(&path, false, r.older(), &stop, &mut |_| {});
            freed += done.bytes;
            log(&format!(
                "deleted inside {} {} bytes, {} files in use skipped (admin)",
                path.display(),
                done.bytes,
                done.skipped
            ));
        }
    }
    Some((freed / (1 << 20)).min(i32::MAX as u64) as i32)
}

/// Docker's virtual disk never shrinks by itself: shut WSL down and
/// compact the file with diskpart. Deletes nothing.
fn compact(disks: &[std::path::PathBuf]) -> u64 {
    let quiet = |cmd: &mut Command| {
        cmd.creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    if !quiet(Command::new("wsl").arg("--shutdown")) {
        log("docker disk: wsl --shutdown failed, not compacted");
        return 0;
    }
    let mut freed = 0;
    for disk in disks.iter().filter(|d| d.extension().is_some_and(|e| e.eq_ignore_ascii_case("vhdx"))) {
        let before = fs::metadata(disk).map(|m| m.len()).unwrap_or(0);
        let script = std::env::temp_dir().join("notch-compact.txt");
        let text = format!(
            "select vdisk file=\"{}\"\r\nattach vdisk readonly\r\ncompact vdisk\r\ndetach vdisk\r\n",
            disk.display()
        );
        if fs::write(&script, text).is_err() {
            continue;
        }
        let ok = quiet(Command::new("diskpart").arg("/s").arg(&script));
        let _ = fs::remove_file(&script);
        let after = fs::metadata(disk).map(|m| m.len()).unwrap_or(before);
        freed += before.saturating_sub(after);
        log(&format!(
            "compacted {} from {before} to {after} bytes{}",
            disk.display(),
            if ok { "" } else { " (diskpart reported an error)" }
        ));
    }
    freed
}

/// Run the helper through the UAC prompt and wait for it. Ok(bytes freed),
/// or Err when the prompt was declined or the helper could not start.
pub fn launch(ids: &[String]) -> Result<u64, String> {
    use windows::{
        core::{w, HSTRING, PCWSTR},
        Win32::{
            Foundation::CloseHandle,
            System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
            UI::{
                Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
                WindowsAndMessaging::SW_HIDE,
            },
        },
    };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let file = HSTRING::from(exe.as_os_str());
    let params = HSTRING::from(format!("{FLAG} {}", ids.join(",")));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|_| "The admin prompt was declined".to_string())?;
        if info.hProcess.is_invalid() {
            return Err("The cleaner did not start".into());
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 0u32;
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        Ok(u64::from(code) << 20)
    }
}

/// Ask Docker Desktop to stop before its disk is compacted. True when the
/// engine no longer answers.
pub fn stop_docker() -> bool {
    use std::time::Duration;
    let answers = || {
        super::catalog::run("docker info --format \"{{.ServerVersion}}\"", Duration::from_secs(10))
            .is_some_and(|(ok, _)| ok)
    };
    if !answers() {
        return true;
    }
    let _ = super::catalog::run("docker desktop stop", Duration::from_secs(90));
    !answers()
}
