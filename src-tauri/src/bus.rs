//! Events from Rust to the UI.
//!
//! Every state event is also kept in a snapshot, so the UI can ask for the
//! latest value of everything once its listeners are attached. That way no
//! event sent before the page loaded is lost.

use std::{collections::HashMap, sync::Mutex};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Snapshot(Mutex<HashMap<&'static str, Value>>);

/// Store the latest value for `event` and send it to the UI.
pub fn publish<T: Serialize>(app: &AppHandle, event: &'static str, payload: &T) {
    let Ok(value) = serde_json::to_value(payload) else {
        return;
    };
    if let Ok(mut map) = app.state::<Snapshot>().0.lock() {
        map.insert(event, value.clone());
    }
    let _ = app.emit(event, value);
}

#[tauri::command]
pub fn snapshot(state: State<Snapshot>) -> HashMap<String, Value> {
    state
        .0
        .lock()
        .map(|m| m.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
        .unwrap_or_default()
}
