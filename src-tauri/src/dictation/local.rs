//! Speech to text on this PC, with whisper.cpp's own server (MIT). How it is
//! started and kept private is in `server.rs`.

use std::{fs, path::Path, time::Duration};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::{
    mic,
    provider::{self, Fault, Provider},
    server::{Launch, Server},
};

/// Longer recordings are cut here, at a pause. Whisper hears 30 s at a time and
/// would cut through words by itself; and the fuller a piece is, the more often
/// a model skips a whole sentence of it (measured in PLAN.md section 14).
const WINDOW: usize = 15 * mic::RATE;

static SERVER: Server = Server::new(Duration::from_secs(3 * 60));

#[derive(Clone)]
pub struct Local {
    how: Launch,
    language: String,
}

/// What is on this PC, for settings.
#[derive(Serialize)]
pub struct Installed {
    pub engine: bool,
    /// The speech models, by file name.
    pub models: Vec<String>,
}

impl Local {
    pub fn new(app: &AppHandle) -> Self {
        let settings = crate::settings::get(app).dictation;
        let folder = app.path().app_local_data_dir().unwrap_or_default().join("dictation");
        Self::at(&folder, &settings.model, &settings.language)
    }

    pub fn at(folder: &Path, model: &str, picked: &str) -> Self {
        Self {
            how: Launch {
                program: folder.join("engine").join("whisper-server.exe"),
                // A file name only, never a path to somewhere else.
                model: folder.join("models").join(Path::new(model).file_name().unwrap_or_default()),
                args: |secret| vec!["--request-path".into(), format!("/{secret}")],
                key: None,
                // It opens its port once the model is loaded.
                ready: None,
            },
            language: language(model, picked).to_string(),
        }
    }

    pub fn installed(&self) -> Installed {
        let files = self.how.model.parent().and_then(|p| fs::read_dir(p).ok()).into_iter().flatten().flatten();
        let mut models: Vec<String> =
            files.filter_map(|f| f.file_name().into_string().ok()).filter(|n| is_speech(n)).collect();
        models.sort();
        Installed { engine: self.how.program.is_file(), models }
    }

    /// Why it cannot run, if so.
    pub fn lacks(&self) -> Option<Fault> {
        if !self.how.program.is_file() {
            Some(Fault::Missing)
        } else {
            (!self.how.model.is_file()).then_some(Fault::NoModel)
        }
    }

    /// One piece, short enough for the model to hear at once.
    fn piece(&self, samples: &[i16]) -> Result<String, Fault> {
        let wav = mic::wav(samples);
        let limit = Duration::from_secs(30 + 3 * mic::length(samples).as_secs());
        let answer = SERVER.ask(&self.how, |secret| request(secret, &wav, &self.language), limit)?;
        answer["text"].as_str().map(str::to_string).ok_or(Fault::Refused)
    }
}

impl Provider for Local {
    fn warm(&self) {
        let how = self.how.clone();
        crate::spawn("speech-start", move || {
            let _ = SERVER.start(&how);
        });
    }

    fn transcribe(&self, samples: &[i16]) -> Result<String, Fault> {
        let mut text = String::new();
        for piece in mic::pieces(samples, WINDOW) {
            let raw = self.piece(piece)?;
            // Each on its own, or a pause in a long one adds "nan" or "you".
            if let Some(words) = provider::words(&raw, mic::loudest(piece)) {
                text.push_str(&words);
                text.push(' ');
            }
        }
        Ok(text)
    }
}

/// Whether a file is a speech model, by the names whisper.cpp gives them. The
/// folder also holds the text model, and "silero" ones only find pauses.
fn is_speech(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with("ggml-") && name.ends_with(".bin") && !name.contains("silero")
}

/// The language to tell the model. The Hinglish ones want "en" for everything
/// and write nonsense otherwise; the ones for English know nothing else.
fn language<'a>(model: &str, picked: &'a str) -> &'a str {
    let model = model.to_lowercase();
    if model.contains("hindi2hinglish") || model.contains(".en") {
        "en"
    } else {
        picked
    }
}

/// Close the engine now, or as soon as it is done. Does not wait for that.
pub fn stop() {
    SERVER.stop();
}

/// The form whisper.cpp's server expects.
fn request(secret: &str, wav: &[u8], language: &str) -> Vec<u8> {
    // The secret cannot turn up in the sound, so it also marks the parts.
    let mut body = Vec::with_capacity(wav.len() + 1024);
    // With timestamps, the Hinglish model breaks words apart and adds "nan".
    for (name, value) in [("response_format", "json"), ("language", language), ("no_timestamps", "true")] {
        body.extend_from_slice(
            format!("--{secret}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{secret}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{secret}--\r\n").as_bytes());
    let mut out = format!(
        "POST /{secret}/inference HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Type: multipart/form-data; boundary={secret}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.append(&mut body);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_its_models() {
        for name in ["ggml-hindi2hinglish-apex-q5_0.bin", "ggml-base.en-q5_1.bin", "GGML-Small.bin"] {
            assert!(is_speech(name), "{name}");
        }
        for name in ["Qwen3.5-2B-Q4_K_M.gguf", "ggml-silero-v5.1.2.bin", "ggml-base.bin.part", "notes.bin"] {
            assert!(!is_speech(name), "{name}");
        }
        assert_eq!(language("ggml-hindi2hinglish-swift-q5_1.bin", "hi"), "en");
        assert_eq!(language("ggml-base.en-q5_1.bin", "auto"), "en");
        assert_eq!(language("ggml-large-v3-turbo-q5_0.bin", "hi"), "hi");
    }

    #[test]
    fn the_request_is_what_the_server_reads() {
        let r = request("k3y", b"RIFFdata", "auto");
        let text = String::from_utf8(r).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("POST /k3y/inference HTTP/1.1\r\n"));
        assert!(head.contains(&format!("Content-Length: {}", body.len())));
        assert!(body.contains("name=\"language\"\r\n\r\nauto\r\n"));
        assert!(body.contains("\r\n\r\nRIFFdata\r\n--k3y--\r\n"));
    }
}
