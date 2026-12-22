//! Windows notifications, from `UserNotificationListener`.
//!
//! Windows lets only apps with package identity (MSIX or a sparse package)
//! read notifications. Run as a plain .exe, access is refused; the source
//! then publishes `notifications://access` as "unavailable" and stops, and
//! the settings view says why.

use std::{
    collections::{HashMap, HashSet},
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::{
    core::{Result, HSTRING},
    Foundation::Size,
    UI::Notifications::{
        KnownNotificationBindings, Management::UserNotificationListener,
        Management::UserNotificationListenerAccessStatus as Access, NotificationKinds,
        UserNotification,
    },
    Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
};

use crate::{bus::publish, settings, sources::media::read_art};

/// How many notifications the panel lists, newest first.
const KEEP: usize = 40;
/// How often to look for new notifications while the PC is in use.
const POLL: Duration = Duration::from_secs(3);
/// ...and while nobody has touched it for a minute, or the island is hidden.
const QUIET_POLL: Duration = Duration::from_secs(15);
const QUIET_AFTER_MS: u32 = 60_000;

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Notice {
    id: u32,
    app: String,
    /// The sending app's AppUserModelID, to match it to a quick app.
    app_id: Option<String>,
    title: String,
    body: String,
    at_ms: f64,
    icon: Option<String>,
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    crate::spawn("notifications", move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let status = access().unwrap_or("unavailable");
        publish(&app, "notifications://access", &status);
        if status != "allowed" {
            return;
        }
        if let Err(e) = run(&app) {
            eprintln!("notifications source stopped: {e}");
        }
    });
}

fn access() -> Result<&'static str> {
    let listener = UserNotificationListener::Current()?;
    let status = match listener.RequestAccessAsync().and_then(|op| op.join()) {
        Ok(s) => s,
        Err(_) => listener.GetAccessStatus()?,
    };
    Ok(match status {
        Access::Allowed => "allowed",
        Access::Denied => "denied",
        _ => "unspecified",
    })
}

fn run(app: &AppHandle) -> Result<()> {
    let listener = UserNotificationListener::Current()?;
    let generic = KnownNotificationBindings::ToastGeneric()?;
    let mut seen: Option<HashSet<u32>> = None;
    let mut known: HashMap<u32, Notice> = HashMap::new();
    let mut logos: HashMap<String, Option<String>> = HashMap::new();
    let mut last: Option<Vec<Notice>> = None;
    loop {
        if settings::enabled(app, |m| m.notifications) {
            let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
            let mut ids = HashSet::new();
            let mut current = Vec::new();
            for n in list {
                let Ok(id) = n.Id() else { continue };
                ids.insert(id);
                let notice = match known.get(&id) {
                    Some(k) => k.clone(),
                    None => match read(&n, id, &generic, &mut logos) {
                        Some(k) => {
                            if k.icon.is_some() || crate::apps::is_ready() {
                                known.insert(id, k.clone());
                            }
                            k
                        }
                        None => continue,
                    },
                };
                // The first pass only learns what is already there.
                if seen.as_ref().is_some_and(|s| !s.contains(&id)) {
                    let _ = app.emit("notifications://new", notice.clone());
                }
                current.push(notice);
            }
            known.retain(|id, _| ids.contains(id));
            current.sort_by(|a, b| b.at_ms.total_cmp(&a.at_ms));
            current.truncate(KEEP);
            if last.as_ref() != Some(&current) {
                publish(app, "notifications://list", &current);
                last = Some(current);
            }
            seen = Some(ids);
        } else {
            if last.as_ref().is_some_and(|l| !l.is_empty()) {
                publish(app, "notifications://list", &Vec::<Notice>::new());
            }
            last = None;
            seen = None;
        }
        wait(app);
    }
}

/// Windows has no working change event for an unpackaged listener, so the
/// list is polled. Each fetch costs about 40 ms of CPU here (and more in the
/// notification service) with a few dozen notifications in the center, so
/// it runs every few seconds while someone is using the PC and rarely while
/// they are away or the island is hidden. Checked often, so coming back
/// catches up within a second.
fn wait(app: &AppHandle) {
    let start = Instant::now();
    loop {
        thread::sleep(Duration::from_millis(500));
        let quiet = crate::island::is_hidden(app) || crate::sources::system::idle_ms() > QUIET_AFTER_MS;
        if start.elapsed() >= if quiet { QUIET_POLL } else { POLL } {
            return;
        }
    }
}

fn read(
    n: &UserNotification,
    id: u32,
    generic: &HSTRING,
    logos: &mut HashMap<String, Option<String>>,
) -> Option<Notice> {
    let info = n.AppInfo().ok()?;
    let display = info.DisplayInfo().ok()?;
    let app = display.DisplayName().ok()?.to_string();
    let app_id = info.AppUserModelId().ok().map(|s| s.to_string()).filter(|s| !s.is_empty());
    let key = app_id.clone().unwrap_or_else(|| app.clone());
    let icon = match logos.get(&key) {
        Some(cached) => cached.clone(),
        None => {
            let logo = display
                .GetLogo(Size { Width: 64.0, Height: 64.0 })
                .ok()
                .and_then(|r| read_art(&r.into()).ok())
                .or_else(|| crate::apps::icon_for_notice(app_id.as_deref(), &app));
            if logo.is_some() || crate::apps::is_ready() {
                logos.insert(key, logo.clone());
            }
            logo
        }
    };
    let binding = n.Notification().ok()?.Visual().ok()?.GetBinding(generic).ok()?;
    let texts: Vec<String> = binding
        .GetTextElements()
        .ok()?
        .into_iter()
        .filter_map(|t| t.Text().ok().map(|s| s.to_string()))
        .collect();
    let title = texts.first().cloned().unwrap_or_default();
    let body = texts
        .get(1..)
        .map(|r| {
            r.iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    // DateTime ticks are 100 ns since 1601; the UI wants Unix milliseconds.
    let at_ms = n
        .CreationTime()
        .map(|t| (t.UniversalTime - 116_444_736_000_000_000) as f64 / 10_000.0)
        .unwrap_or(0.0);
    Some(Notice { id, app, app_id, title, body, at_ms, icon })
}

/// Remove one notification from the Windows notification center too.
#[tauri::command(async)]
pub fn notification_dismiss(id: u32) -> std::result::Result<(), String> {
    UserNotificationListener::Current()
        .and_then(|l| l.RemoveNotification(id))
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn notifications_clear() -> std::result::Result<(), String> {
    UserNotificationListener::Current()
        .and_then(|l| l.ClearNotifications())
        .map_err(|e| e.to_string())
}
