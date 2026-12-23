// Release builds run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The cleanup helper started through the admin prompt does its one job
    // and exits, before the single-instance check and the island.
    if let Some(code) = notch_lib::elevated() {
        std::process::exit(code);
    }
    notch_lib::run()
}
