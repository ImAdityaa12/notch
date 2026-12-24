//! Clipboard history: the last 20 text and image items, in memory only.
//!
//! A message-only window registered with `AddClipboardFormatListener` hears
//! every change, so nothing polls. Content that password managers mark as
//! private (the formats Windows' own clipboard history respects) is skipped.
//! Copying an item again happens on the same thread, because the clipboard
//! must be opened by a window to be written.
//!
//! Dictation pastes through the same window (`lend`): it puts the text there
//! for a moment and brings back what was there before. Edit by voice reads the
//! selected text with it (`selection`), and brings that back too.

use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering},
        mpsc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use tauri::AppHandle;
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, EmptyClipboard, EnumClipboardFormats,
                GetClipboardData, GetClipboardOwner, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
                OpenClipboard,
                RegisterClipboardFormatW, SetClipboardData,
            },
            LibraryLoader::GetModuleHandleW,
            Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT},
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, KillTimer, PostMessageW,
            RegisterClassW, SetTimer, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP,
            WM_CLIPBOARDUPDATE, WM_TIMER, WNDCLASSW,
        },
    },
};

use crate::{bus::publish, settings};

const MAX_ITEMS: usize = 20;
const MAX_IMAGES: usize = 5;
const MAX_TEXT: usize = 200_000;
const MAX_DIB: usize = 48 * 1024 * 1024;
const PREVIEW_CHARS: usize = 400;

const WM_COPY_ITEM: u32 = WM_APP + 1;
const WM_LEND: u32 = WM_APP + 2;
const WM_GIVE_BACK: u32 = WM_APP + 3;
const WM_COPY_TEXT: u32 = WM_APP + 4;
const WM_BORROW: u32 = WM_APP + 5;
const WM_RETURN: u32 = WM_APP + 6;
/// Fires when an app has had time to take the pasted text.
const GIVE_BACK_TIMER: usize = 1;
/// Fires when an app that did not copy its selection in time will not any more.
const LATE_TIMER: usize = 2;

enum Data {
    Text(String),
    Image { dib: Vec<u8>, width: u32, height: u32, thumb: String },
}

struct Clip {
    id: u64,
    data: Data,
    at_ms: f64,
}

#[derive(Default)]
struct History {
    items: VecDeque<Clip>,
    next_id: u64,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static HISTORY: Mutex<History> = Mutex::new(History { items: VecDeque::new(), next_id: 1 });
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// Sequence number of our own last write, so it is not recorded again.
static OWN_SEQ: AtomicU32 = AtomicU32::new(0);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClipView {
    id: u64,
    kind: &'static str,
    text: Option<String>,
    thumb: Option<String>,
    width: u32,
    height: u32,
    at_ms: f64,
}

#[tauri::command]
pub fn clipboard_copy(id: u64) {
    let hwnd = WINDOW.load(Ordering::Relaxed);
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as _)), WM_COPY_ITEM, WPARAM(id as usize), LPARAM(0));
        }
    }
}

#[tauri::command]
pub fn clipboard_remove(id: u64) {
    if let Ok(mut h) = HISTORY.lock() {
        h.items.retain(|c| c.id != id);
    }
    send();
}

#[tauri::command]
pub fn clipboard_clear() {
    clear();
}

/// Forget everything, for example when the module is switched off.
pub fn clear() {
    if let Ok(mut h) = HISTORY.lock() {
        h.items.clear();
    }
    send();
}

pub fn start(app: &AppHandle) {
    let _ = APP.set(app.clone());
    send();
    crate::spawn("clipboard", || unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: module.into(),
            lpszClassName: w!("NotchClipboard"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("NotchClipboard"),
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(module.into()),
            None,
        ) else {
            return;
        };
        WINDOW.store(hwnd.0 as isize, Ordering::Relaxed);
        if AddClipboardFormatListener(hwnd).is_err() {
            eprintln!("clipboard listener failed");
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            on_change(hwnd);
            LRESULT(0)
        }
        WM_COPY_ITEM => {
            copy_back(hwnd, wp.0 as u64);
            LRESULT(0)
        }
        WM_LEND => {
            lend_now(hwnd);
            LRESULT(0)
        }
        WM_GIVE_BACK if wp.0 > 0 => {
            unsafe { SetTimer(Some(hwnd), GIVE_BACK_TIMER, wp.0 as u32, None) };
            LRESULT(0)
        }
        WM_GIVE_BACK => {
            give_back_now(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wp.0 == GIVE_BACK_TIMER => {
            give_back_now(hwnd);
            LRESULT(0)
        }
        WM_BORROW => {
            borrow_now(hwnd);
            LRESULT(0)
        }
        WM_RETURN => {
            return_now(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wp.0 == LATE_TIMER => {
            end_late(hwnd);
            LRESULT(0)
        }
        WM_COPY_TEXT => {
            copy_text_now(hwnd);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn now_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

/// Another app may hold the clipboard for a moment; try a few times.
fn open(hwnd: HWND) -> bool {
    for _ in 0..8 {
        if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(15));
    }
    false
}

fn format(name: PCWSTR) -> u32 {
    unsafe { RegisterClipboardFormatW(name) }
}

fn on_change(hwnd: HWND) {
    // The selected text, copied for an edit: not something the person copied.
    if BORROWED.lock().is_ok_and(|b| b.is_some()) {
        if LATE.load(Ordering::Relaxed) {
            restore(hwnd);
        }
        return;
    }
    let Some(app) = APP.get() else { return };
    if !settings::enabled(app, |m| m.clipboard) {
        return;
    }
    if unsafe { GetClipboardSequenceNumber() } == OWN_SEQ.load(Ordering::Relaxed) {
        return;
    }
    if !open(hwnd) {
        return;
    }
    let data = unsafe { read() };
    unsafe {
        let _ = CloseClipboard();
    }
    if let Some(data) = data {
        add(data);
        send();
    }
}

unsafe fn read() -> Option<Data> {
    unsafe {
        // Formats set by password managers and other apps asking not to be
        // recorded.
        for name in [
            w!("ExcludeClipboardContentFromMonitorProcessing"),
            w!("Clipboard Viewer Ignore"),
        ] {
            if IsClipboardFormatAvailable(format(name)).is_ok() {
                return None;
            }
        }
        let history = format(w!("CanIncludeInClipboardHistory"));
        if IsClipboardFormatAvailable(history).is_ok() {
            if let Some(bytes) = global_bytes(GetClipboardData(history).ok()?) {
                if bytes.len() >= 4 && u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) == 0 {
                    return None;
                }
            }
        }

        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
            let bytes = global_bytes(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?)?;
            let wide: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&c| c != 0)
                .take(MAX_TEXT)
                .collect();
            let text = String::from_utf16_lossy(&wide);
            if text.trim().is_empty() {
                return None;
            }
            return Some(Data::Text(text));
        }

        if IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok() {
            let dib = global_bytes(GetClipboardData(CF_DIB.0 as u32).ok()?)?;
            if dib.len() > MAX_DIB {
                return None;
            }
            let (width, height, thumb) = thumbnail(&dib)?;
            return Some(Data::Image { dib, width, height, thumb });
        }
        None
    }
}

unsafe fn global_bytes(h: HANDLE) -> Option<Vec<u8>> {
    let g = HGLOBAL(h.0);
    unsafe {
        let size = GlobalSize(g);
        let ptr = GlobalLock(g) as *const u8;
        if ptr.is_null() || size == 0 {
            return None;
        }
        let out = std::slice::from_raw_parts(ptr, size).to_vec();
        let _ = GlobalUnlock(g);
        Some(out)
    }
}

fn add(data: Data) {
    let Ok(mut h) = HISTORY.lock() else { return };
    // The same content again moves the old entry to the top. Apps often
    // announce one copy several times, once per format they add.
    match &data {
        Data::Text(t) => h.items.retain(|c| !matches!(&c.data, Data::Text(x) if x == t)),
        Data::Image { dib, .. } => {
            h.items.retain(|c| !matches!(&c.data, Data::Image { dib: x, .. } if x == dib))
        }
    }
    let id = h.next_id;
    h.next_id += 1;
    h.items.push_front(Clip { id, data, at_ms: now_ms() });

    // Images are large: keep only the latest few.
    let mut images = 0;
    h.items.retain(|c| {
        if matches!(c.data, Data::Image { .. }) {
            images += 1;
            images <= MAX_IMAGES
        } else {
            true
        }
    });
    h.items.truncate(MAX_ITEMS);
}

fn send() {
    let Some(app) = APP.get() else { return };
    let views: Vec<ClipView> = HISTORY
        .lock()
        .map(|h| {
            h.items
                .iter()
                .map(|c| match &c.data {
                    Data::Text(t) => ClipView {
                        id: c.id,
                        kind: "text",
                        text: Some(t.chars().take(PREVIEW_CHARS).collect()),
                        thumb: None,
                        width: 0,
                        height: 0,
                        at_ms: c.at_ms,
                    },
                    Data::Image { width, height, thumb, .. } => ClipView {
                        id: c.id,
                        kind: "image",
                        text: None,
                        thumb: Some(thumb.clone()),
                        width: *width,
                        height: *height,
                        at_ms: c.at_ms,
                    },
                })
                .collect()
        })
        .unwrap_or_default();
    publish(app, "clipboard://items", &views);
}

/// Put an item back on the clipboard and move it to the top.
fn copy_back(hwnd: HWND, id: u64) {
    let payload = {
        let Ok(mut h) = HISTORY.lock() else { return };
        let Some(i) = h.items.iter().position(|c| c.id == id) else { return };
        let mut clip = h.items.remove(i).unwrap();
        clip.at_ms = now_ms();
        let payload = match &clip.data {
            Data::Text(t) => (CF_UNICODETEXT.0 as u32, wide(t)),
            Data::Image { dib, .. } => (CF_DIB.0 as u32, dib.clone()),
        };
        h.items.push_front(clip);
        payload
    };
    if !open(hwnd) {
        return;
    }
    unsafe {
        let _ = EmptyClipboard();
        put(payload.0, &payload.1);
        let _ = CloseClipboard();
        OWN_SEQ.store(GetClipboardSequenceNumber(), Ordering::Relaxed);
    }
    send();
}

/// Text as the clipboard keeps it.
fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain(Some(0)).flat_map(|c| c.to_le_bytes()).collect()
}

/// Add one format to the open clipboard.
unsafe fn put(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else { return false };
        let ptr = GlobalLock(g) as *mut u8;
        if !ptr.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
            let _ = GlobalUnlock(g);
            if SetClipboardData(format, Some(HANDLE(g.0))).is_ok() {
                return true;
            }
        }
        let _ = GlobalFree(Some(g));
        false
    }
}

/* ---------- Pasting for dictation (PLAN.md section 14g) ---------- */

/// The clipboard as it was before the dictated text took its place.
struct Before {
    formats: Vec<(u32, Vec<u8>)>,
    /// The clipboard's sequence number with the dictated text on it. Another
    /// number means something else was copied since, which then stays.
    seq: u32,
}

static BEFORE: Mutex<Option<Before>> = Mutex::new(None);
static LEND: Mutex<Option<(String, mpsc::Sender<bool>)>> = Mutex::new(None);
static COPY: Mutex<Option<String>> = Mutex::new(None);

fn post(message: u32, value: usize) -> bool {
    let hwnd = WINDOW.load(Ordering::Relaxed);
    hwnd != 0 && unsafe { PostMessageW(Some(HWND(hwnd as _)), message, WPARAM(value), LPARAM(0)) }.is_ok()
}

/// Put text on the clipboard for a paste, keeping what was there. Clipboard
/// histories are told to skip it. False when the clipboard is not to be had.
pub fn lend(text: &str) -> bool {
    let (tx, rx) = mpsc::channel();
    if let Ok(mut l) = LEND.lock() {
        *l = Some((text.to_string(), tx));
    }
    let done = post(WM_LEND, 0) && rx.recv_timeout(Duration::from_secs(3)).unwrap_or(false);
    if !done {
        // Not taken up yet: it must not arrive later. If it was taken up just
        // now, the clipboard's thread sees nobody waiting and undoes it.
        if let Ok(mut l) = LEND.lock() {
            l.take();
        }
        give_back(Duration::ZERO);
    }
    done
}

/// Bring the clipboard back as it was, after giving the app this long to read
/// the text.
pub fn give_back(after: Duration) {
    post(WM_GIVE_BACK, after.as_millis() as usize);
}

/// Copy text for the person, like any other copy.
pub fn copy_text(text: String) {
    if let Ok(mut c) = COPY.lock() {
        *c = Some(text);
    }
    post(WM_COPY_TEXT, 0);
}

fn copy_text_now(hwnd: HWND) {
    let Some(text) = COPY.lock().ok().and_then(|mut t| t.take()) else { return };
    if open(hwnd) {
        unsafe {
            let _ = EmptyClipboard();
            put(CF_UNICODETEXT.0 as u32, &wide(&text));
            let _ = CloseClipboard();
        }
    }
}

/// Formats that ask clipboard histories to skip what is there. They are kept
/// too, so a copied password stays private when it comes back.
fn private_formats() -> [u32; 4] {
    [
        w!("ExcludeClipboardContentFromMonitorProcessing"),
        w!("CanIncludeInClipboardHistory"),
        w!("CanUploadToCloudClipboard"),
        w!("Clipboard Viewer Ignore"),
    ]
    .map(format)
}

/// What is worth bringing back: text, rich text, images and files. Asking for
/// every format would make some apps (Excel) produce dozens.
unsafe fn save() -> Vec<(u32, Vec<u8>)> {
    let mut wanted = vec![
        CF_UNICODETEXT.0 as u32,
        CF_HDROP.0 as u32,
        format(w!("HTML Format")),
        format(w!("Rich Text Format")),
        format(w!("PNG")),
        // Whether files were cut or copied.
        format(w!("Preferred DropEffect")),
    ];
    wanted.extend(private_formats());
    // Windows makes each of these two from the other; take the original,
    // which it lists first.
    let (dib, v5) = (CF_DIB.0 as u32, CF_DIBV5.0 as u32);
    let mut f = 0;
    loop {
        f = unsafe { EnumClipboardFormats(f) };
        if f == dib || f == v5 {
            wanted.push(f);
        }
        if f == 0 || f == dib || f == v5 {
            break;
        }
    }
    wanted
        .into_iter()
        .filter(|f| unsafe { IsClipboardFormatAvailable(*f) }.is_ok())
        .filter_map(|f| unsafe { Some((f, global_bytes(GetClipboardData(f).ok()?)?)) })
        .collect()
}

/// The dictated text is still what the clipboard holds.
fn still_lent(hwnd: HWND, before: &Before) -> bool {
    unsafe { GetClipboardSequenceNumber() == before.seq && GetClipboardOwner().is_ok_and(|o| o == hwnd) }
}

fn lend_now(hwnd: HWND) {
    let Some((text, tx)) = LEND.lock().ok().and_then(|mut l| l.take()) else { return };
    unsafe {
        let _ = KillTimer(Some(hwnd), GIVE_BACK_TIMER);
    }
    // Two pastes in a row: what is there now is the last dictation, not the
    // person's own.
    let kept = take_before().filter(|b| still_lent(hwnd, b));
    if !open(hwnd) {
        set_before(kept);
        let _ = tx.send(false);
        return;
    }
    let ok = unsafe {
        let formats = kept.map_or_else(|| save(), |b| b.formats);
        let _ = EmptyClipboard();
        let ok = put(CF_UNICODETEXT.0 as u32, &wide(&text));
        for f in private_formats() {
            put(f, &0u32.to_le_bytes());
        }
        let _ = CloseClipboard();
        let seq = GetClipboardSequenceNumber();
        OWN_SEQ.store(seq, Ordering::Relaxed);
        set_before(Some(Before { formats, seq }));
        ok
    };
    // The one who asked has given up waiting: undo it.
    if tx.send(ok).is_err() {
        give_back_now(hwnd);
    }
}

fn give_back_now(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), GIVE_BACK_TIMER);
    }
    let Some(before) = take_before() else { return };
    // Something was copied in the meantime: that is what the person wants.
    if !still_lent(hwnd, &before) || !open(hwnd) {
        return;
    }
    put_back(&before.formats);
}

/// Put these on the open clipboard, and close it.
fn put_back(formats: &[(u32, Vec<u8>)]) {
    unsafe {
        let _ = EmptyClipboard();
        for (f, bytes) in formats {
            put(*f, bytes);
        }
        // Windows' own history has this item from when it was copied.
        let history = format(w!("CanIncludeInClipboardHistory"));
        if !formats.is_empty() && !formats.iter().any(|(f, _)| *f == history) {
            put(history, &0u32.to_le_bytes());
        }
        let _ = CloseClipboard();
        OWN_SEQ.store(GetClipboardSequenceNumber(), Ordering::Relaxed);
    }
}

fn take_before() -> Option<Before> {
    BEFORE.lock().ok().and_then(|mut b| b.take())
}

fn set_before(before: Option<Before>) {
    if let Ok(mut b) = BEFORE.lock() {
        *b = before;
    }
}

/* ---------- The selected text, for edit by voice (PLAN.md section 14g) ---------- */

/// The clipboard as it was before an app was asked to copy its selection.
static BORROWED: Mutex<Option<Before>> = Mutex::new(None);
/// Nobody waits for that copy any more. Should it still come, it is undone.
static LATE: AtomicBool = AtomicBool::new(false);
static BORROW: Mutex<Option<mpsc::Sender<bool>>> = Mutex::new(None);
static RETURN: Mutex<Option<mpsc::Sender<Option<String>>>> = Mutex::new(None);
/// How long an app gets to copy what is selected.
const COPY_TIME: Duration = Duration::from_millis(800);
const LATE_MS: u32 = 1500;

/// Ask the clipboard's thread, and wait for its answer.
fn ask<T>(slot: &Mutex<Option<mpsc::Sender<T>>>, message: u32) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    *slot.lock().ok()? = Some(tx);
    let answer = post(message, 0).then(|| rx.recv_timeout(Duration::from_secs(3)).ok()).flatten();
    if let Ok(mut s) = slot.lock() {
        s.take();
    }
    answer
}

/// What is selected in the app in front, which `copy` tells to copy it. The
/// clipboard is as it was afterwards. Err when the clipboard is not to be had,
/// None when nothing is selected or it is marked as private.
pub fn selection(copy: impl FnOnce() -> bool) -> Result<Option<String>, ()> {
    if ask(&BORROW, WM_BORROW) != Some(true) {
        return Err(());
    }
    let before = unsafe { GetClipboardSequenceNumber() };
    let start = Instant::now();
    if copy() {
        while unsafe { GetClipboardSequenceNumber() } == before && start.elapsed() < COPY_TIME {
            thread::sleep(Duration::from_millis(10));
        }
        // Some apps open the clipboard once for each format.
        thread::sleep(Duration::from_millis(40));
    }
    ask(&RETURN, WM_RETURN).ok_or(())
}

fn borrow_now(hwnd: HWND) {
    let Some(tx) = BORROW.lock().ok().and_then(|mut b| b.take()) else { return };
    // A dictation just before may still have its text there.
    give_back_now(hwnd);
    end_late(hwnd);
    if !open(hwnd) {
        let _ = tx.send(false);
        return;
    }
    let formats = unsafe { save() };
    unsafe {
        let _ = CloseClipboard();
    }
    let seq = unsafe { GetClipboardSequenceNumber() };
    if let Ok(mut b) = BORROWED.lock() {
        *b = Some(Before { formats, seq });
    }
    if tx.send(true).is_err() {
        end_late(hwnd);
    }
}

fn return_now(hwnd: HWND) {
    let Some(tx) = RETURN.lock().ok().and_then(|mut r| r.take()) else { return };
    let now = unsafe { GetClipboardSequenceNumber() };
    if BORROWED.lock().is_ok_and(|b| b.as_ref().is_some_and(|b| b.seq == now)) {
        LATE.store(true, Ordering::Relaxed);
        unsafe { SetTimer(Some(hwnd), LATE_TIMER, LATE_MS, None) };
        let _ = tx.send(None);
        return;
    }
    let mut text = None;
    if open(hwnd) {
        text = match unsafe { read() } {
            Some(Data::Text(t)) if !unsafe { is_whole_line() } => Some(t),
            _ => None,
        };
        unsafe {
            let _ = CloseClipboard();
        }
    }
    restore(hwnd);
    let _ = tx.send(text);
}

/// Code editors copy the whole line when nothing is selected, and say so.
unsafe fn is_whole_line() -> bool {
    unsafe {
        if IsClipboardFormatAvailable(format(w!("VisualStudioEditorOperationsLineCutCopyClipboardTag"))).is_ok() {
            return true;
        }
        let web = format(w!("Chromium Web Custom MIME Data Format"));
        if IsClipboardFormatAvailable(web).is_err() {
            return false;
        }
        GetClipboardData(web).ok().and_then(|h| global_bytes(h)).is_some_and(|b| says_whole_line(&b))
    }
}

/// VS Code's note about a copy, as UTF-16 among other data.
fn says_whole_line(bytes: &[u8]) -> bool {
    let mark: Vec<u8> = "\"isFromEmptySelection\":true".encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.windows(mark.len()).any(|w| w == mark)
}

/// Put the clipboard back as it was before the selection was copied.
fn restore(hwnd: HWND) {
    let before = BORROWED.lock().ok().and_then(|mut b| b.take());
    end_late(hwnd);
    let Some(before) = before else { return };
    if open(hwnd) {
        put_back(&before.formats);
    }
}

fn end_late(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), LATE_TIMER);
    }
    LATE.store(false, Ordering::Relaxed);
    if let Ok(mut b) = BORROWED.lock() {
        b.take();
    }
}

/// A small preview of a device-independent bitmap, as a 24-bit BMP data URL.
/// Handles the 24 and 32 bit layouts that screenshots and browsers produce.
fn thumbnail(dib: &[u8]) -> Option<(u32, u32, String)> {
    let u32_at = |o: usize| dib.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let i32_at = |o: usize| u32_at(o).map(|v| v as i32);
    let header = u32_at(0)? as usize;
    let width = i32_at(4)?;
    let height = i32_at(8)?;
    let bpp = dib.get(14..16).map(|b| u16::from_le_bytes([b[0], b[1]]))? as usize;
    let compression = u32_at(16)?;
    let colors = u32_at(32)? as usize;
    if width <= 0 || height == 0 || !(bpp == 24 || bpp == 32) || !(compression == 0 || compression == 3) {
        return None;
    }
    let (w, h) = (width as usize, height.unsigned_abs() as usize);
    let mut offset = header + colors * 4;
    if compression == 3 && header == 40 {
        offset += 12;
    }
    let stride = (w * bpp).div_ceil(32) * 4;
    if dib.len() < offset + stride * h {
        return None;
    }
    let top_down = height < 0;

    let scale = (160.0 / w as f64).min(96.0 / h as f64).min(1.0);
    let tw = ((w as f64 * scale).round() as usize).max(1);
    let th = ((h as f64 * scale).round() as usize).max(1);
    let tstride = (tw * 3).div_ceil(4) * 4;
    let mut pixels = vec![0u8; tstride * th];

    for ty in 0..th {
        let y0 = ty * h / th;
        let y1 = ((ty + 1) * h / th).max(y0 + 1);
        for tx in 0..tw {
            let x0 = tx * w / tw;
            let x1 = ((tx + 1) * w / tw).max(x0 + 1);
            // Average a sparse grid inside the box: smooth enough, and cheap
            // even for a 4K screenshot.
            let (sy, sx) = (((y1 - y0) / 4).max(1), ((x1 - x0) / 4).max(1));
            let mut sum = [0u32; 3];
            let mut n = 0u32;
            for y in (y0..y1).step_by(sy) {
                let row = if top_down { y } else { h - 1 - y };
                for x in (x0..x1).step_by(sx) {
                    let p = offset + row * stride + x * bpp / 8;
                    sum[0] += dib[p] as u32;
                    sum[1] += dib[p + 1] as u32;
                    sum[2] += dib[p + 2] as u32;
                    n += 1;
                }
            }
            // BMP rows are stored bottom-up.
            let o = (th - 1 - ty) * tstride + tx * 3;
            for c in 0..3 {
                pixels[o + c] = (sum[c] / n.max(1)) as u8;
            }
        }
    }

    let mut bmp = Vec::with_capacity(54 + pixels.len());
    let file_size = (54 + pixels.len()) as u32;
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&54u32.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&(tw as i32).to_le_bytes());
    bmp.extend_from_slice(&(th as i32).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&24u16.to_le_bytes());
    bmp.extend_from_slice(&[0u8; 24]);
    bmp.extend_from_slice(&pixels);
    Some((w as u32, h as u32, format!("data:image/bmp;base64,{}", STANDARD.encode(&bmp))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_copied_without_a_selection() {
        let data = |on: bool| {
            let json = format!("{{\"version\":1,\"isFromEmptySelection\":{on},\"mode\":\"rust\"}}");
            let mut bytes = vec![7u8, 0, 0, 0];
            bytes.extend(json.encode_utf16().flat_map(u16::to_le_bytes));
            bytes
        };
        assert!(says_whole_line(&data(true)));
        assert!(!says_whole_line(&data(false)));
        assert!(!says_whole_line(&[]));
    }
}
