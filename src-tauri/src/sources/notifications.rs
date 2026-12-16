//! Windows notifications, from `UserNotificationListener`.
//!
//! Windows lets only apps with package identity (MSIX or a sparse package)
//! read notifications. Run as a plain .exe, access is refused; the source
//! then publishes `notifications://access` as "unavailable" and stops, and
//! the settings view says why.

use std::{collections::HashSet, thread, time::Duration};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::{
    core::{Result, HSTRING},
    UI::Notifications::{
        KnownNotificationBindings, Management::UserNotificationListener,
        Management::UserNotificationListenerAccessStatus as Access, NotificationKinds,
        UserNotification,
    },
    Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
};

use crate::{bus::publish, settings};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Notice {
    id: u32,
    app: String,
    title: String,
    body: String,
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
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
    loop {
        if settings::enabled(app, |m| m.notifications) {
            let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
            let mut ids = HashSet::new();
            for n in list {
                let Ok(id) = n.Id() else { continue };
                ids.insert(id);
                // The first pass only learns what is already there.
                if seen.as_ref().is_some_and(|s| !s.contains(&id)) {
                    if let Some(notice) = read(&n, id, &generic) {
                        let _ = app.emit("notifications://new", notice);
                    }
                }
            }
            seen = Some(ids);
        } else {
            seen = None;
        }
        thread::sleep(Duration::from_millis(1500));
    }
}

fn read(n: &UserNotification, id: u32, generic: &HSTRING) -> Option<Notice> {
    let app = n.AppInfo().ok()?.DisplayInfo().ok()?.DisplayName().ok()?.to_string();
    let binding = n.Notification().ok()?.Visual().ok()?.GetBinding(generic).ok()?;
    let texts: Vec<String> = binding
        .GetTextElements()
        .ok()?
        .into_iter()
        .filter_map(|t| t.Text().ok().map(|s| s.to_string()))
        .collect();
    let title = texts.first().cloned().unwrap_or_default();
    let body = texts.get(1..).map(|r| r.join(" ")).unwrap_or_default();
    Some(Notice { id, app, title, body })
}
