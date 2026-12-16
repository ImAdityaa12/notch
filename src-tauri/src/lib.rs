mod bus;
mod island;
mod sources;

use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
};

pub fn run() {
    tauri::Builder::default()
        // A second launch exits quietly instead of drawing a second island.
        .plugin(tauri_plugin_single_instance::init(|_app, _args, _cwd| {}))
        .manage(bus::Snapshot::default())
        .invoke_handler(tauri::generate_handler![
            bus::snapshot,
            island::set_hit_rect,
            sources::media::media_command,
            sources::media::media_seek,
            sources::audio::set_volume,
            sources::audio::toggle_mute,
            sources::audio::set_meter,
        ])
        .setup(|app| {
            island::setup(app)?;
            setup_tray(app)?;
            sources::start(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Notch");
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let quit = MenuItem::with_id(app, "quit", "Quit Notch", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&quit])?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Notch")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            if event.id.as_ref() == "quit" {
                app.exit(0);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
