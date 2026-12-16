//! Each source runs on its own thread and publishes typed events to the UI.
//! Commands from the UI reach a source through a channel, so blocking WinRT
//! and COM calls never run on the main thread.

pub mod audio;
pub mod media;
pub mod system;

use tauri::AppHandle;

pub fn start(app: &AppHandle) {
    media::start(app);
    audio::start(app);
    system::start(app);
}
