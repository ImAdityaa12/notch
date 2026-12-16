//! The island window: placement at the top center of the primary display,
//! and click-through everywhere except over the pill.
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

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewWindow};

pub const LABEL: &str = "island";
/// Logical size of the window, matching tauri.conf.json.
const WIN_W: f64 = 480.0;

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
    monitor: (i32, i32, u32, u32),
}

pub struct IslandState {
    rect: Mutex<Rect>,
    placement: Mutex<Option<Placement>>,
    hidden: AtomicBool,
    /// Paused from the tray menu.
    paused: AtomicBool,
    /// A fullscreen game, video or presentation is running.
    fullscreen: AtomicBool,
}

pub enum Hide {
    Paused,
    Fullscreen,
}

/// Hide or show the island. It is shown only when neither reason applies.
pub fn set_hidden(app: &AppHandle, why: Hide, on: bool) {
    let state = app.state::<IslandState>();
    match why {
        Hide::Paused => state.paused.store(on, Ordering::Relaxed),
        Hide::Fullscreen => state.fullscreen.store(on, Ordering::Relaxed),
    }
    let hidden = state.paused.load(Ordering::Relaxed) || state.fullscreen.load(Ordering::Relaxed);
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
}

pub fn is_paused(app: &AppHandle) -> bool {
    app.state::<IslandState>().paused.load(Ordering::Relaxed)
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
        rect: Mutex::new(Rect { x: 192.0, y: 8.0, w: 96.0, h: 32.0 }),
        placement: Mutex::new(None),
        hidden: AtomicBool::new(false),
        paused: AtomicBool::new(false),
        fullscreen: AtomicBool::new(false),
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

/// Center the window on the top edge of the primary display. Does nothing if
/// the display has not changed since the last call.
fn place(app: &AppHandle, win: &WebviewWindow) {
    let Ok(Some(m)) = win.primary_monitor() else {
        return;
    };
    let (mp, ms) = (m.position(), m.size());
    let key = (mp.x, mp.y, ms.width, ms.height);
    let state = app.state::<IslandState>();
    let mut placement = state.placement.lock().unwrap();
    if matches!(*placement, Some(p) if p.monitor == key && p.scale == m.scale_factor()) {
        return;
    }
    let scale = m.scale_factor();
    let w = (WIN_W * scale).round() as i32;
    let origin = (mp.x + (ms.width as i32 - w) / 2, mp.y);
    let _ = win.set_position(PhysicalPosition::new(origin.0, origin.1));
    *placement = Some(Placement { origin, scale, monitor: key });
}

fn spawn_cursor_watch(app: AppHandle) {
    thread::spawn(move || {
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
            let now = !state.hidden.load(Ordering::Relaxed) && cursor_over_pill(&state);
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
