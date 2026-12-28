//! The island window: placement (top center of the primary display, or
//! wherever the user dragged it), and click-through everywhere except over
//! the pill.
//!
//! The OS window has a fixed size and never resizes; the pill animates inside
//! it. The window ignores the mouse by default. A light thread watches the
//! cursor and turns mouse input on only while the cursor is over the pill's
//! rectangle, which the UI reports through `set_hit_rect`. Hover is sent to
//! the UI as an event, because the page cannot see the mouse while the window
//! ignores it.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    thread,
    time::Duration,
};

use tauri::{AppHandle, Emitter, Manager, Monitor, PhysicalPosition, State, WebviewWindow};

use crate::settings::{self, Position};

pub const LABEL: &str = "island";
/// Logical size of the window, matching tauri.conf.json.
const WIN_W: f64 = 480.0;
const WIN_H: f64 = 520.0;
/// Dropped this close to the top center (logical px), the island snaps back
/// to its home there.
const SNAP_TOP: f64 = 24.0;
const SNAP_CENTER: f64 = 64.0;

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Clone, Copy)]
struct Placement {
    origin: (i32, i32),
    scale: f64,
}

pub struct IslandState {
    rect: Mutex<Rect>,
    placement: Mutex<Option<Placement>>,
    hidden: AtomicBool,
    /// Paused from the tray menu.
    paused: AtomicBool,
    /// A fullscreen game, video or presentation is running.
    fullscreen: AtomicBool,
    /// The user is dragging the island to a new place.
    dragging: AtomicBool,
    /// The window that was in front before a text field took the keyboard,
    /// to give focus back to.
    before_typing: Mutex<Option<isize>>,
}

pub enum Hide {
    Paused,
    Fullscreen,
}

/// Hide or show the island. It is shown only when neither reason applies, or
/// above a fullscreen app while a meeting is recorded: calls often fill the
/// screen, and a recording must be seen and can be stopped at any moment. A
/// reminder of an appointment is shown there too, for a moment.
pub fn set_hidden(app: &AppHandle, why: Hide, on: bool) {
    let state = app.state::<IslandState>();
    match why {
        Hide::Paused => state.paused.store(on, Ordering::Relaxed),
        Hide::Fullscreen => state.fullscreen.store(on, Ordering::Relaxed),
    }
    refresh_hidden(app);
}

/// The same, after a meeting recording began or ended.
pub fn refresh_hidden(app: &AppHandle) {
    let state = app.state::<IslandState>();
    let fullscreen = state.fullscreen.load(Ordering::Relaxed)
        && !crate::meeting::is_on()
        && !crate::sources::gmail::calendar::is_reminding();
    let hidden = state.paused.load(Ordering::Relaxed) || fullscreen;
    if state.hidden.swap(hidden, Ordering::Relaxed) == hidden {
        return;
    }
    if let Some(win) = app.get_webview_window(LABEL) {
        if hidden {
            let _ = win.set_ignore_cursor_events(true);
            let _ = win.hide();
        } else {
            let _ = win.show();
        }
    }
    // The shortcuts are let go while the island is hidden, and the speech
    // engine leaves the graphics card to the game or video.
    crate::hotkey::refresh();
    if hidden {
        crate::dictation::rest();
    }
}

pub fn is_paused(app: &AppHandle) -> bool {
    app.state::<IslandState>().paused.load(Ordering::Relaxed)
}

pub fn is_hidden(app: &AppHandle) -> bool {
    app.try_state::<IslandState>().is_some_and(|s| s.hidden.load(Ordering::Relaxed))
}

/// The UI reports where the pill is, in CSS pixels relative to the window.
#[tauri::command]
pub fn set_hit_rect(state: State<IslandState>, x: f64, y: f64, w: f64, h: f64) {
    if let Ok(mut r) = state.rect.lock() {
        *r = Rect { x, y, w, h };
    }
}

pub fn setup(app: &mut tauri::App) -> tauri::Result<()> {
    app.manage(IslandState {
        rect: Mutex::new(Rect { x: 180.0, y: 8.0, w: 120.0, h: 32.0 }),
        placement: Mutex::new(None),
        hidden: AtomicBool::new(false),
        paused: AtomicBool::new(false),
        fullscreen: AtomicBool::new(false),
        dragging: AtomicBool::new(false),
        before_typing: Mutex::new(None),
    });
    let win = app
        .get_webview_window(LABEL)
        .expect("the island window is declared in tauri.conf.json");
    place(&app.handle(), &win);
    win.set_ignore_cursor_events(true)?;
    win.show()?;
    spawn_cursor_watch(app.handle().clone());
    Ok(())
}

/// The display a saved position names, or the primary display.
fn monitor_for(win: &WebviewWindow, pos: Option<&Position>) -> Option<Monitor> {
    let named = pos.and_then(|p| {
        win.available_monitors()
            .ok()?
            .into_iter()
            .find(|m| m.name().is_some_and(|n| *n == p.monitor))
    });
    named.or_else(|| win.primary_monitor().ok().flatten())
}

/// Put the window where the settings say: the saved position, or the top
/// center of the primary display. Does nothing if it is already there, so
/// it is cheap to call on a timer to follow display changes.
fn place(app: &AppHandle, win: &WebviewWindow) {
    place_win(app, win, false);
}

fn place_win(app: &AppHandle, win: &WebviewWindow, force: bool) {
    let state = app.state::<IslandState>();
    if !force && state.dragging.load(Ordering::Relaxed) {
        return;
    }
    let pos = settings::get(app).position;
    let Some(m) = monitor_for(win, pos.as_ref()) else {
        return;
    };
    let (mp, ms, scale) = (m.position(), m.size(), m.scale_factor());
    let (fx, top) = pos.as_ref().map_or((0.5, 0.0), |p| (p.x, p.y));
    let (w, h) = (WIN_W * scale, WIN_H * scale);
    // Keep the whole window on the display.
    let x = (mp.x as f64 + fx * ms.width as f64 - w / 2.0)
        .clamp(mp.x as f64, (mp.x as f64 + ms.width as f64 - w).max(mp.x as f64))
        .round() as i32;
    let y = (mp.y as f64 + top * scale)
        .clamp(mp.y as f64, (mp.y as f64 + ms.height as f64 - h).max(mp.y as f64))
        .round() as i32;

    let mut placement = state.placement.lock().unwrap();
    // Compare with where the window really is: Windows can move it on its
    // own, for example when it applies display scaling after startup.
    let actual = win.outer_position().ok().map(|p| (p.x, p.y));
    if actual == Some((x, y)) && matches!(*placement, Some(p) if p.origin == (x, y) && p.scale == scale) {
        return;
    }
    let _ = win.set_position(PhysicalPosition::new(x, y));
    *placement = Some(Placement { origin: (x, y), scale });
    crate::glass::nudge();
}

/// Apply a changed saved position at once.
pub fn reposition(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(LABEL) {
        place(app, &win);
    }
}

/// Start moving the island with the mouse. The UI calls this once the
/// pressed cursor has moved a few pixels, so a plain click still opens it.
/// Tracks the cursor directly until the button comes up, then snaps and
/// saves the new place.
#[tauri::command]
pub fn island_drag(app: AppHandle) {
    let state = app.state::<IslandState>();
    if state.dragging.swap(true, Ordering::Relaxed) {
        return;
    }
    let Some(win) = app.get_webview_window(LABEL) else {
        state.dragging.store(false, Ordering::Relaxed);
        return;
    };
    let (Some(start_cursor), Ok(start_pos)) = (cursor(), win.outer_position()) else {
        state.dragging.store(false, Ordering::Relaxed);
        return;
    };
    if !mouse_down() {
        state.dragging.store(false, Ordering::Relaxed);
        return;
    }
    let _ = app.emit("island://dragging", true);
    let app = app.clone();
    crate::spawn("drag", move || {
        let mut last = (start_pos.x, start_pos.y);
        let mut last_glass = std::time::Instant::now();
        while mouse_down() {
            if let Some((cx, cy)) = cursor() {
                let nx = start_pos.x + (cx - start_cursor.0);
                let ny = start_pos.y + (cy - start_cursor.1);
                if (nx, ny) != last {
                    last = (nx, ny);
                    move_window(&win, nx, ny);
                    if last_glass.elapsed() >= Duration::from_millis(33) {
                        last_glass = std::time::Instant::now();
                        crate::glass::nudge();
                    }
                }
            }
            thread::sleep(Duration::from_millis(8));
        }
        finish_drag(&app, &win, last);
    });
}

#[cfg(windows)]
fn move_window(win: &WebviewWindow, x: i32, y: i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    };
    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                x,
                y,
                0,
                0,
                SWP_ASYNCWINDOWPOS | SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(not(windows))]
fn move_window(win: &WebviewWindow, x: i32, y: i32) {
    let _ = win.set_position(PhysicalPosition::new(x, y));
}

fn finish_drag(app: &AppHandle, win: &WebviewWindow, at: (i32, i32)) {
    let state = app.state::<IslandState>();
    let saved = (|| {
        // The display under the pill's center, else the primary.
        let probe_scale = win.scale_factor().unwrap_or(1.0);
        let cx = at.0 as f64 + WIN_W * probe_scale / 2.0;
        let cy = at.1 as f64 + 24.0 * probe_scale;
        let m = win
            .available_monitors()
            .ok()?
            .into_iter()
            .find(|m| {
                let (p, s) = (m.position(), m.size());
                cx >= p.x as f64
                    && cx < p.x as f64 + s.width as f64
                    && cy >= p.y as f64
                    && cy < p.y as f64 + s.height as f64
            })
            .or_else(|| win.primary_monitor().ok().flatten())?;
        let (mp, ms, scale) = (m.position(), m.size(), m.scale_factor());
        let half = WIN_W * scale / 2.0 / ms.width as f64;
        let mut fx = ((at.0 as f64 + WIN_W * scale / 2.0 - mp.x as f64) / ms.width as f64)
            .clamp(half, 1.0 - half);
        let mut top = ((at.1 - mp.y) as f64 / scale).clamp(0.0, (ms.height as f64 / scale - WIN_H).max(0.0));
        if top < SNAP_TOP {
            top = 0.0;
        }
        let from_center = (fx - 0.5).abs() * ms.width as f64 / scale;
        let primary = win.primary_monitor().ok().flatten().and_then(|p| p.name().cloned());
        if top == 0.0 && from_center < SNAP_CENTER {
            fx = 0.5;
            // Home on the primary display is the default: store nothing.
            if m.name().cloned() == primary {
                return Some(None);
            }
        }
        Some(Some(Position { monitor: m.name().cloned().unwrap_or_default(), x: fx, y: top }))
    })();
    if let Some(pos) = saved {
        settings::set_position(app, pos);
    }
    // Forget where the window was, so placing it moves it to the snapped spot.
    *state.placement.lock().unwrap() = None;
    place_win(app, win, true);
    state.dragging.store(false, Ordering::Relaxed);
    let _ = app.emit("island://dragging", false);
}

/// Back to the top center of the primary display.
pub fn reset_position(app: &AppHandle) {
    settings::set_position(app, None);
    reposition(app);
}

/// Ask WebView2 to trim its memory while the island is closed (caches,
/// compressed or swapped-out pages), and to work normally while it is open.
/// The closed island draws little, so the cost of low mode goes unseen.
#[tauri::command]
pub fn island_memory(app: AppHandle, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows::core::Interface;
    let Some(win) = app.get_webview_window(LABEL) else {
        return;
    };
    let level = if low {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    let _ = win.with_webview(move |w| unsafe {
        // Older WebView2 runtimes lack the setting; nothing to do there.
        if let Ok(core) = w.controller().CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_19>()) {
            let _ = core.SetMemoryUsageTargetLevel(level);
        }
    });
}

/// The island never takes focus, so it cannot steal it from the app in use.
/// A text field in it needs the keyboard, though: while one is focused the
/// window becomes focusable and takes focus, and afterwards it gives focus
/// back to the window that had it. With `restore` off (an app was just
/// started or brought up from the island) focus is left to that app.
#[tauri::command]
pub fn island_keyboard(app: AppHandle, on: bool, restore: Option<bool>) {
    if on {
        take_keyboard(&app);
    } else {
        release_keyboard(&app, restore.unwrap_or(true));
    }
}

/// Make the island the window in front, remembering which one was. Also
/// called for the search shortcut, which lets this process take focus.
pub fn take_keyboard(app: &AppHandle) {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let Some(win) = app.get_webview_window(LABEL) else {
        return;
    };
    let state = app.state::<IslandState>();
    let mine = win.hwnd().ok().map(|h| h.0 as isize);
    let fg = unsafe { GetForegroundWindow() }.0 as isize;
    if Some(fg) != mine {
        *state.before_typing.lock().unwrap() = (fg != 0).then_some(fg);
    }
    let _ = win.set_focusable(true);
    let _ = win.set_focus();
}

fn release_keyboard(app: &AppHandle, restore: bool) {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow},
    };
    let Some(win) = app.get_webview_window(LABEL) else {
        return;
    };
    let state = app.state::<IslandState>();
    let mine = win.hwnd().ok().map(|h| h.0 as isize);
    let fg = unsafe { GetForegroundWindow() }.0 as isize;
    let _ = win.set_focusable(false);
    // Only when the island still has focus: a click into another app
    // already moved it there.
    let prev = state.before_typing.lock().unwrap().take();
    if let Some(prev) = prev.filter(|_| restore && Some(fg) == mine) {
        unsafe {
            let _ = SetForegroundWindow(HWND(prev as _));
        }
    }
}

#[cfg(windows)]
fn mouse_down() -> bool {
    use windows::Win32::UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
        WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON},
    };
    unsafe {
        // GetAsyncKeyState reads physical buttons: with buttons swapped the
        // primary one is the right.
        let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(key.0 as i32) as u16 & 0x8000 != 0
    }
}

#[cfg(not(windows))]
fn mouse_down() -> bool {
    false
}

fn spawn_cursor_watch(app: AppHandle) {
    crate::spawn("cursor", move || {
        let Some(win) = app.get_webview_window(LABEL) else {
            return;
        };
        let mut inside = false;
        let mut tick: u32 = 0;
        loop {
            thread::sleep(Duration::from_millis(33));
            tick = tick.wrapping_add(1);
            // Follow resolution, scale and display changes every 2 s.
            if tick % 60 == 0 {
                place(&app, &win);
            }

            let state = app.state::<IslandState>();
            // While dragging the window follows the cursor; leave the mouse
            // with the window until the drop.
            if state.dragging.load(Ordering::Relaxed) {
                continue;
            }
            let now = !state.hidden.load(Ordering::Relaxed)
                && (cursor_over_pill(&state) || (inside && mouse_down()));
            if now != inside {
                inside = now;
                #[cfg(debug_assertions)]
                eprintln!("[island] hover {now}");
                let _ = win.set_ignore_cursor_events(!now);
                let _ = app.emit("island://hover", now);
            }
        }
    });
}

fn cursor_over_pill(state: &IslandState) -> bool {
    let Some(p) = *state.placement.lock().unwrap() else {
        return false;
    };
    let Some((cx, cy)) = cursor() else {
        return false;
    };
    let r = *state.rect.lock().unwrap();
    let x = (cx - p.origin.0) as f64 / p.scale;
    let y = (cy - p.origin.1) as f64 / p.scale;
    // The band above the pill counts too, so pushing the cursor against the
    // top edge of the screen opens it.
    x >= r.x && x <= r.x + r.w && y >= 0.0 && y <= r.y + r.h
}

#[cfg(windows)]
fn cursor() -> Option<(i32, i32)> {
    use windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok().map(|_| (p.x, p.y))
}

#[cfg(not(windows))]
fn cursor() -> Option<(i32, i32)> {
    None
}
