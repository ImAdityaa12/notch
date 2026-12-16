//! The file shelf: files dropped on the island stay there until removed,
//! and can be dragged out into any app. The shelf keeps paths, not copies,
//! and is saved so it survives a restart. Files that no longer exist are
//! dropped when it loads.

use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent};

use crate::{bus::publish, island::LABEL, settings};

const MAX_ITEMS: usize = 24;
/// Shown under the cursor while dragging files out.
const DRAG_IMAGE: &[u8] = include_bytes!("../icons/64x64.png");

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    path: String,
    name: String,
    dir: bool,
    size: u64,
    ext: String,
}

pub struct Shelf(Mutex<Vec<Item>>);

fn store(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("shelf.json"))
}

fn item(path: &Path) -> Option<Item> {
    let meta = fs::metadata(path).ok()?;
    Some(Item {
        path: path.to_string_lossy().into_owned(),
        name: path.file_name()?.to_string_lossy().into_owned(),
        dir: meta.is_dir(),
        size: if meta.is_dir() { 0 } else { meta.len() },
        ext: path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default(),
    })
}

pub fn setup(app: &AppHandle) {
    let saved: Vec<String> = store(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let items: Vec<Item> = saved.iter().filter_map(|p| item(Path::new(p))).collect();
    app.manage(Shelf(Mutex::new(items)));
    send(app);

    // Files dragged onto the island from Explorer or a browser.
    if let Some(win) = app.get_webview_window(LABEL) {
        let app = app.clone();
        win.on_window_event(move |e| {
            let WindowEvent::DragDrop(e) = e else { return };
            if !settings::enabled(&app, |m| m.shelf) {
                return;
            }
            match e {
                DragDropEvent::Enter { .. } | DragDropEvent::Over { .. } => {
                    let _ = app.emit("shelf://drag", true);
                }
                DragDropEvent::Drop { paths, .. } => {
                    let _ = app.emit("shelf://drag", false);
                    add(&app, paths);
                }
                DragDropEvent::Leave => {
                    let _ = app.emit("shelf://drag", false);
                }
                _ => {}
            }
        });
    }
}

fn save(app: &AppHandle, items: &[Item]) {
    let Some(p) = store(app) else { return };
    if let Some(dir) = p.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let paths: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
    let _ = fs::write(p, serde_json::to_string(&paths).unwrap_or_default());
}

fn send(app: &AppHandle) {
    let items = app.state::<Shelf>().0.lock().map(|v| v.clone()).unwrap_or_default();
    publish(app, "shelf://items", &items);
}

fn update(app: &AppHandle, f: impl FnOnce(&mut Vec<Item>)) {
    {
        let state = app.state::<Shelf>();
        let Ok(mut items) = state.0.lock() else { return };
        f(&mut items);
        save(app, &items);
    }
    send(app);
}

pub fn add(app: &AppHandle, paths: &[PathBuf]) {
    let new: Vec<Item> = paths.iter().filter_map(|p| item(p)).collect();
    if new.is_empty() {
        return;
    }
    update(app, |items| {
        items.retain(|i| !new.iter().any(|n| n.path == i.path));
        let mut next = new;
        next.append(items);
        next.truncate(MAX_ITEMS);
        *items = next;
    });
}

#[tauri::command]
pub fn shelf_add(app: AppHandle, paths: Vec<String>) {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    add(&app, &paths);
}

#[tauri::command]
pub fn shelf_remove(app: AppHandle, path: String) {
    update(&app, |items| items.retain(|i| i.path != path));
}

#[tauri::command]
pub fn shelf_clear(app: AppHandle) {
    update(&app, |items| items.clear());
}

/// Open a file with its default app.
#[tauri::command]
pub fn open_path(path: String) {
    use windows::{
        core::{w, HSTRING},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    std::thread::spawn(move || unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL);
    });
}

/// Show a file selected in Explorer.
#[tauri::command]
pub fn reveal_path(path: String) {
    let _ = Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
}

/// Start a native drag of shelf files out of the island. Runs on the main
/// thread, which owns the window and has OLE set up.
#[tauri::command]
pub fn shelf_drag(app: AppHandle, state: State<Shelf>, paths: Vec<String>) {
    // Only files that are on the shelf, so the page cannot drag arbitrary paths.
    let allowed: Vec<PathBuf> = {
        let items = state.0.lock().map(|v| v.clone()).unwrap_or_default();
        paths
            .into_iter()
            .filter(|p| items.iter().any(|i| &i.path == p) && Path::new(p).exists())
            .map(PathBuf::from)
            .collect()
    };
    if allowed.is_empty() {
        return;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(win) = handle.get_webview_window(LABEL) else { return };
        let _ = drag::start_drag(
            &win,
            drag::DragItem::Files(allowed),
            drag::Image::Raw(DRAG_IMAGE.to_vec()),
            |_, _| {},
            drag::Options::default(),
        );
    });
}
