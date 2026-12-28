mod apps;
mod bus;
mod day;
mod dictation;
mod glass;
mod hotkey;
mod island;
mod meeting;
mod running;
mod settings;
mod shelf;
mod sources;

use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter,
};

/// Start a long-lived background thread with a name, so a profiler or Task
/// Manager's details can tell which source is busy.
pub(crate) fn spawn<F: FnOnce() + Send + 'static>(name: &str, f: F) {
    let _ = std::thread::Builder::new().name(format!("notch-{name}")).spawn(f);
}

/// When this process was started as the elevated cleanup helper (system
/// files, PLAN.md section 13f): its exit code. None for a normal start.
pub fn elevated() -> Option<i32> {
    sources::storage::elevated_main()
}

pub fn run() {
    tauri::Builder::default()
        // A second launch opens the settings of the running copy instead of
        // drawing a second island.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = app.emit("island://settings", ());
        }))
        .manage(bus::Snapshot::default())
        .manage(sources::gmail::Hub::default())
        .invoke_handler(tauri::generate_handler![
            bus::snapshot,
            island::set_hit_rect,
            island::island_drag,
            island::island_keyboard,
            island::island_memory,
            settings::set_settings,
            hotkey::hotkey_record,
            dictation::dictation_copy,
            dictation::dictation_retry,
            dictation::dictation_dismiss,
            dictation::dictation_remember,
            dictation::dictation_forget,
            dictation::dictation_replace,
            dictation::dictation_check,
            dictation::dictation_word_save,
            dictation::dictation_microphones,
            dictation::recent_edit,
            dictation::recent::recent_copy,
            dictation::recent::recent_delete,
            dictation::recent::recent_clear,
            dictation::snippets::snippet_save,
            dictation::snippets::snippet_delete,
            running::dictation_apps,
            meeting::meeting_apps,
            meeting::meeting_start,
            meeting::meeting_pause,
            meeting::meeting_stop,
            meeting::meeting_go_on,
            meeting::meeting_pick,
            meeting::meeting_copy,
            meeting::meeting_delete,
            meeting::meeting_mark,
            meeting::meeting_open,
            meeting::meeting_transcribe,
            meeting::meeting_notes,
            meeting::meeting_read,
            meeting::watch::meeting_ignore,
            day::day_mark,
            shelf::shelf_add,
            shelf::shelf_remove,
            shelf::shelf_clear,
            shelf::shelf_drag,
            shelf::open_path,
            shelf::reveal_path,
            sources::media::media_command,
            sources::media::media_seek,
            sources::audio::set_volume,
            sources::audio::toggle_mute,
            sources::audio::set_meter,
            sources::brightness::set_brightness,
            sources::clipboard::clipboard_copy,
            sources::clipboard::clipboard_remove,
            sources::clipboard::clipboard_clear,
            sources::notifications::notification_dismiss,
            sources::notifications::notifications_clear,
            apps::app_icons,
            apps::exe_icons,
            sources::stats::set_stats,
            apps::app_launch,
            running::apps_running,
            running::app_activate,
            apps::apps_refresh,
            sources::storage::storage_scan,
            sources::storage::storage_clean,
            sources::storage::storage_clean_system,
            sources::storage::storage_stop,
            sources::storage::storage_recheck,
            sources::gmail::mail_set_client,
            sources::gmail::mail_sign_in,
            sources::gmail::mail_sign_in_cancel,
            sources::gmail::mail_account_set,
            sources::gmail::mail_remove,
            sources::gmail::mail_check,
            sources::gmail::mail_open,
            sources::gmail::mail_help,
            sources::gmail::calendar::calendar_join,
            sources::gmail::calendar::calendar_close,
            sources::gmail::calendar::calendar_check,
            sources::gmail::desk::mail_list,
            sources::gmail::desk::mail_thread,
            sources::gmail::desk::mail_link,
            sources::gmail::desk::mail_save,
            sources::gmail::desk::mail_pictures,
            sources::gmail::desk::mail_change,
            sources::gmail::desk::desk_open,
            sources::gmail::desk::desk_place,
            sources::gmail::outbox::mail_send,
            sources::gmail::outbox::mail_unsend,
            sources::gmail::outbox::mail_send_again,
            sources::gmail::outbox::mail_draft_keep,
            sources::gmail::outbox::mail_draft_kept,
            sources::gmail::outbox::mail_pick,
        ])
        .setup(|app| {
            settings::setup(app.handle());
            island::setup(app)?;
            shelf::setup(app.handle());
            apps::setup(app.handle());
            setup_tray(app)?;
            dictation::setup(app.handle());
            meeting::setup(app.handle());
            hotkey::setup(app.handle());
            sources::start(app.handle());
            day::start(app.handle());
            sources::gmail::calendar::start(app.handle());
            glass::start(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Notch");
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause", true, None::<&str>)?;
    let reset = MenuItem::with_id(app, "reset-position", "Move to top center", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Notch", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings, &pause, &reset, &quit])?;
    let pause_item = pause.clone();
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Notch")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(move |app: &AppHandle, event| match event.id.as_ref() {
            "settings" => {
                island::set_hidden(app, island::Hide::Paused, false);
                let _ = pause_item.set_text("Pause");
                let _ = app.emit("island://settings", ());
            }
            "pause" => {
                let paused = !island::is_paused(app);
                if paused {
                    meeting::hide();
                }
                island::set_hidden(app, island::Hide::Paused, paused);
                let _ = pause_item.set_text(if paused { "Resume" } else { "Pause" });
            }
            "reset-position" => island::reset_position(app),
            "quit" => {
                meeting::close();
                sources::gmail::outbox::close();
                app.exit(0);
            }
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
