//! Now Playing, from the Windows media session API (SMTC). Any app that shows
//! up in the Windows media flyout works here: Spotify, browsers, Media Player.

use std::{
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use windows::{
    core::{Interface, Result},
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as SessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::{DataReader, IInputStream, IRandomAccessStreamReference},
    Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
};

use crate::bus::publish;

pub enum Msg {
    Refresh,
    /// The player changed the title, artist or artwork.
    Props,
    Toggle,
    Next,
    Prev,
    Seek(f64),
}

/// How long to wait for an event before looking again.
const POLL: Duration = Duration::from_millis(2000);

/// How long after a track change the artwork is read again on every look.
/// Browsers publish the new title first and the new picture a moment later,
/// so the first read can return the previous track's picture.
const ART_SETTLE: Duration = Duration::from_secs(8);

pub struct MediaTx(Mutex<mpsc::Sender<Msg>>);

impl MediaTx {
    fn send(&self, msg: Msg) {
        if let Ok(tx) = self.0.lock() {
            let _ = tx.send(msg);
        }
    }
}

#[tauri::command]
pub fn media_command(tx: State<MediaTx>, action: String) {
    match action.as_str() {
        "toggle" => tx.send(Msg::Toggle),
        "next" => tx.send(Msg::Next),
        "prev" => tx.send(Msg::Prev),
        _ => {}
    }
}

#[tauri::command]
pub fn media_seek(tx: State<MediaTx>, ms: f64) {
    tx.send(Msg::Seek(ms));
}

#[derive(Serialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MediaState {
    has_session: bool,
    app: String,
    title: String,
    artist: String,
    album: String,
    playing: bool,
    position_ms: f64,
    duration_ms: f64,
    /// Unix time in ms when `position_ms` was true. The UI moves the
    /// position forward from here while playing.
    updated_at_ms: f64,
    can_prev: bool,
    can_next: bool,
    can_seek: bool,
}

/// The artwork of the current track. It is read again when the player
/// reports new properties and for a short while after the track changes,
/// because some players publish the title before the picture; a missing
/// picture is also retried a few times.
struct ArtCache {
    key: String,
    art: Option<String>,
    tries: u8,
    since: Instant,
}

impl Default for ArtCache {
    fn default() -> Self {
        Self { key: String::new(), art: None, tries: 0, since: Instant::now() }
    }
}

/// Event subscriptions on the session being shown.
struct Watched {
    id: String,
    session: Session,
    tokens: [i64; 3],
}

impl Drop for Watched {
    fn drop(&mut self) {
        let s = &self.session;
        let _ = s.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = s.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = s.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

pub fn start(app: &AppHandle) {
    let (tx, rx) = mpsc::channel();
    app.manage(MediaTx(Mutex::new(tx.clone())));
    let app = app.clone();
    crate::spawn("media", move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if let Err(e) = run(&app, tx, rx) {
            eprintln!("media source stopped: {e}");
        }
    });
}

fn run(app: &AppHandle, tx: mpsc::Sender<Msg>, rx: mpsc::Receiver<Msg>) -> Result<()> {
    let manager = SessionManager::RequestAsync()?.join()?;

    let t = tx.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Refresh);
        Ok(())
    }))?;
    let t = tx.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Refresh);
        Ok(())
    }))?;

    let mut watched: Option<Watched> = None;
    let mut cache = ArtCache::default();
    let mut last = MediaState::default();
    let mut first = true;
    // The artwork goes to the UI on its own, only when it changes: it is a
    // data URL of up to several MB, and the state changes every time the
    // player reports its position.
    let mut last_art: Option<Option<String>> = None;

    loop {
        // Wake on any event, or now and then to stay in sync with players
        // that report little.
        let mut msgs = Vec::new();
        if let Ok(m) = rx.recv_timeout(POLL) {
            msgs.push(m);
        }
        msgs.extend(rx.try_iter());

        let current = pick(&manager, watched.as_ref().map(|w| w.id.as_str()));
        let props_changed = msgs.iter().any(|m| matches!(m, Msg::Props));

        for msg in msgs {
            let Some(s) = current.as_ref() else { break };
            let _ = match msg {
                Msg::Refresh | Msg::Props => Ok(()),
                Msg::Toggle => s.TryTogglePlayPauseAsync().map(|_| ()),
                Msg::Next => s.TrySkipNextAsync().map(|_| ()),
                Msg::Prev => s.TrySkipPreviousAsync().map(|_| ()),
                Msg::Seek(ms) => s
                    .TryChangePlaybackPositionAsync((ms * 10_000.0) as i64)
                    .map(|_| ()),
            };
        }

        // Watch the shown session for changes.
        let id = current
            .as_ref()
            .and_then(|s| s.SourceAppUserModelId().ok())
            .map(|h| h.to_string());
        if watched.as_ref().map(|w| &w.id) != id.as_ref() {
            watched = match (&current, id) {
                (Some(s), Some(id)) => watch(s, id, &tx).ok(),
                _ => None,
            };
        }

        let state = match &current {
            Some(s) => read(s, &mut cache, props_changed).unwrap_or_default(),
            None => MediaState::default(),
        };
        let art = if state.has_session { cache.art.as_deref() } else { None };
        if last_art.as_ref().map(|a| a.as_deref()) != Some(art) {
            publish(app, "media://art", &art);
            last_art = Some(art.map(str::to_owned));
        }
        if first || state != last {
            publish(app, "media://state", &state);
            last = state;
            first = false;
        }
    }
}

/// Choose the session to show: one that is playing, else the one already
/// shown, else the one Windows calls current.
fn pick(manager: &SessionManager, shown: Option<&str>) -> Option<Session> {
    let sessions = manager.GetSessions().ok()?;
    let mut kept = None;
    for s in sessions {
        let playing = s
            .GetPlaybackInfo()
            .and_then(|i| i.PlaybackStatus())
            .map(|st| st == Status::Playing)
            .unwrap_or(false);
        if playing {
            return Some(s);
        }
        if let (Some(shown), Ok(id)) = (shown, s.SourceAppUserModelId()) {
            if id.to_string() == shown {
                kept = Some(s);
            }
        }
    }
    kept.or_else(|| manager.GetCurrentSession().ok())
}

fn watch(s: &Session, id: String, tx: &mpsc::Sender<Msg>) -> Result<Watched> {
    let t = tx.clone();
    let a = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Props);
        Ok(())
    }))?;
    let t = tx.clone();
    let b = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Refresh);
        Ok(())
    }))?;
    let t = tx.clone();
    let c = s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Refresh);
        Ok(())
    }))?;
    Ok(Watched { id, session: s.clone(), tokens: [a, b, c] })
}

fn read(s: &Session, cache: &mut ArtCache, props_changed: bool) -> Result<MediaState> {
    let props = s.TryGetMediaPropertiesAsync()?.join()?;
    let info = s.GetPlaybackInfo()?;
    let controls = info.Controls()?;
    let timeline = s.GetTimelineProperties()?;

    let app = app_name(&s.SourceAppUserModelId()?.to_string());
    let title = props.Title()?.to_string();
    let artist = props.Artist()?.to_string();

    let key = format!("{app}\u{1}{title}\u{1}{artist}");
    if key != cache.key {
        *cache = ArtCache { key, ..Default::default() };
    }
    let retry = cache.art.is_none() && cache.tries < 5;
    if retry || props_changed || cache.since.elapsed() < ART_SETTLE {
        cache.tries = cache.tries.saturating_add(1);
        // Keep the picture we have if this read fails.
        if let Some(art) = props.Thumbnail().ok().and_then(|r| read_art(&r).ok()) {
            cache.art = Some(art);
        }
    }

    let ticks_to_ms = |t: i64| t as f64 / 10_000.0;
    let start = timeline.StartTime()?.Duration;
    let end = timeline.EndTime()?.Duration;
    // DateTime counts 100 ns ticks from 1601; convert to Unix ms.
    let updated = timeline.LastUpdatedTime()?.UniversalTime;
    let updated_at_ms = (updated - 116_444_736_000_000_000) as f64 / 10_000.0;

    Ok(MediaState {
        has_session: true,
        app,
        title,
        artist,
        album: props.AlbumTitle()?.to_string(),
        playing: info.PlaybackStatus()? == Status::Playing,
        position_ms: ticks_to_ms(timeline.Position()?.Duration - start).max(0.0),
        duration_ms: ticks_to_ms(end - start).max(0.0),
        updated_at_ms,
        can_prev: controls.IsPreviousEnabled()?,
        can_next: controls.IsNextEnabled()?,
        can_seek: controls.IsPlaybackPositionEnabled()? && end > start,
    })
}

pub(crate) fn read_art(r: &IRandomAccessStreamReference) -> Result<String> {
    let stream = r.OpenReadAsync()?.join()?;
    let size = stream.Size()? as u32;
    if size == 0 || size > 8 * 1024 * 1024 {
        return Err(windows::core::Error::empty());
    }
    let reader = DataReader::CreateDataReader(&stream.cast::<IInputStream>()?)?;
    reader.LoadAsync(size)?.join()?;
    let mut buf = vec![0u8; size as usize];
    reader.ReadBytes(&mut buf)?;
    let mut mime = stream.ContentType()?.to_string();
    if !mime.starts_with("image/") {
        mime = "image/png".into();
    }
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(&buf)))
}

/// Turn an app id such as `Spotify.exe` or `MSEdge` into a readable name.
pub(crate) fn app_name(id: &str) -> String {
    let base = id.rsplit(['\\', '!']).next().unwrap_or(id);
    let base = base.trim_end_matches(".exe").trim_end_matches(".EXE");
    let lower = base.to_lowercase();
    let known = [
        ("spotify", "Spotify"),
        ("msedge", "Edge"),
        ("chrome", "Chrome"),
        ("firefox", "Firefox"),
        ("brave", "Brave"),
        ("opera", "Opera"),
        ("zunemusic", "Media Player"),
        ("vlc", "VLC"),
        ("applemusic", "Apple Music"),
        ("zoom", "Zoom"),
        ("teams", "Teams"),
        ("discord", "Discord"),
        ("slack", "Slack"),
        ("obs64", "OBS"),
        ("skype", "Skype"),
        ("windowscamera", "Camera"),
        ("soundrecorder", "Sound Recorder"),
    ];
    for (needle, name) in known {
        if lower.contains(needle) {
            return name.into();
        }
    }
    base.to_string()
}
