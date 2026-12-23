//! Each source runs on its own thread and publishes typed events to the UI.
//! Commands from the UI reach a source through a channel, so blocking WinRT
//! and COM calls never run on the main thread.

pub mod audio;
pub mod brightness;
pub mod clipboard;
pub mod devices;
pub mod downloads;
pub mod gmail;
pub mod media;
pub mod notifications;
pub mod stats;
pub mod storage;
pub mod system;

use tauri::AppHandle;

pub fn start(app: &AppHandle) {
    media::start(app);
    audio::start(app);
    brightness::start(app);
    system::start(app);
    clipboard::start(app);
    downloads::start(app);
    devices::start(app);
    notifications::start(app);
    stats::start(app);
    storage::start(app);
    gmail::start(app);
}
