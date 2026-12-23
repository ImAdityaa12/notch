use std::{fs, io::ErrorKind, path::Path};

fn main() {
    tauri_build::build();
    // Last: when a build script fails, Cargo shows all it printed so far.
    google_client();
}

/// Build in the Google client from `.env` in the repo root, for
/// `option_env!` in sources/gmail/mod.rs. Both values or neither: an ID works
/// only with its own secret. Never print a value in a warning.
///
/// Only for `pnpm app`. Release builds are the ones people share, so they
/// never get it, and everyone enters a client of their own in Notch.
fn google_client() {
    if std::env::var("PROFILE").as_deref() != Ok("debug") {
        return;
    }
    const NAMES: [&str; 2] = ["NOTCH_GOOGLE_CLIENT_ID", "NOTCH_GOOGLE_CLIENT_SECRET"];
    let path = Path::new("../.env");
    println!("cargo:rerun-if-changed={}", path.display());
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            // Cargo compares dates, so it would miss an older `.env` put here
            // later. A path that never exists makes it look every time.
            println!("cargo:rerun-if-changed=../.env/none");
            return;
        }
        Err(_) => {
            println!("cargo:warning=.env could not be read (is it saved as UTF-8?). Building without a Google client");
            return;
        }
    };
    let value = |name: &str| {
        text.trim_start_matches('\u{feff}')
            .lines()
            .filter_map(|line| line.split_once('='))
            .find(|(key, _)| key.trim() == name)
            .map(|(_, v)| v.trim().trim_matches(['"', '\'']))
            .filter(|v| !v.is_empty())
    };
    match NAMES.map(value) {
        [Some(id), Some(secret)] => {
            println!("cargo:rustc-env={}={id}", NAMES[0]);
            println!("cargo:rustc-env={}={secret}", NAMES[1]);
        }
        [None, None] => {}
        _ => println!("cargo:warning=.env needs both {} and {}. Building without a Google client", NAMES[0], NAMES[1]),
    }
}
