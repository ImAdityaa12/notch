//! The mail window (PLAN.md section 17c, step G6): folders, search, reading a
//! conversation, archive, trash, stars and saving attachments. Everything is
//! asked of Gmail when it is needed and none of it is kept here.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{window::Color, AppHandle, Emitter, Manager, Theme, WebviewUrl, WebviewWindowBuilder};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use super::{
    api::Api,
    body::{self, Message},
    client,
    compose::file_name,
    http::{Http, WebHttp},
    oauth,
    sync::{self, id_of, is_id, Change, Mail},
    vault::{Credentials, Vault},
    Fail, Hub, Msg, VAULT,
};

pub const LABEL: &str = "desk";

pub type Real = Api<WebHttp, Credentials>;

/// Do something with one account, on this thread. Its calls take turns.
pub fn with<T>(app: &AppHandle, email: &str, f: impl FnOnce(&mut Real) -> Result<T, Fail>) -> Result<T, Fail> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let api = {
        let hub = app.state::<Hub>();
        let mut inner = hub.lock();
        if !inner.workers.contains_key(email) {
            return Err(Fail::SignIn);
        }
        match inner.apis.get(email) {
            Some(api) => api.clone(),
            None => {
                let api = Arc::new(Mutex::new(own(app, email)?));
                inner.apis.insert(email.into(), api.clone());
                api
            }
        }
    };
    let mut api = api.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut api)
}

/// A line to Gmail of its own, for what takes long (a mail with files), so that
/// reading does not wait for it.
pub fn own(app: &AppHandle, email: &str) -> Result<Real, Fail> {
    let http = WebHttp::new().map_err(|_| Fail::Busy)?;
    Ok(Api::new(email, client(app), http, VAULT))
}

/* ---------- Lists ---------- */

/// How many mails come at a time, from each account.
const PAGE: usize = 25;

#[derive(Serialize, Default)]
pub struct Page {
    mails: Vec<Mail>,
    /// The accounts that have older ones.
    more: Vec<String>,
    /// The accounts that did not answer, and why.
    failed: HashMap<String, &'static str>,
}

/// A folder, or what a search finds, newest first. `older`: only mails from
/// before this time, by account, and only of these accounts.
#[tauri::command(async)]
pub fn mail_list(app: AppHandle, folder: String, email: Option<String>, search: String, older: Option<HashMap<String, f64>>) -> Page {
    let mut accounts: Vec<String> = app.state::<Hub>().lock().workers.keys().cloned().collect();
    accounts.retain(|a| email.as_ref().is_none_or(|e| e == a) && older.as_ref().is_none_or(|o| o.contains_key(a)));
    let mut page = Page::default();
    thread::scope(|s| {
        let asked: Vec<_> = accounts
            .iter()
            .map(|email| {
                let before = older.as_ref().and_then(|o| o.get(email)).copied();
                let path = list_path(&folder, &search, before);
                let app = &app;
                s.spawn(move || (email, with(app, email, |api| list(api, &path))))
            })
            .collect();
        for (email, found) in asked.into_iter().filter_map(|a| a.join().ok()) {
            match found {
                Ok((mails, more)) => {
                    page.mails.extend(mails);
                    page.more.extend(more.then(|| email.clone()));
                }
                Err(fail) => {
                    page.failed.insert(email.clone(), fail.name());
                }
            }
        }
    });
    page.mails.sort_by(|a, b| b.at_ms.total_cmp(&a.at_ms));
    page
}

fn list_path(folder: &str, search: &str, before: Option<f64>) -> String {
    let mut path = format!("/messages?maxResults={PAGE}");
    path.push_str(match folder {
        "inbox" => "&labelIds=INBOX",
        "starred" => "&labelIds=STARRED",
        "sent" => "&labelIds=SENT",
        "trash" => "&labelIds=TRASH&includeSpamTrash=true",
        // Everything but spam and trash.
        _ => "",
    });
    let mut words = search.trim().to_string();
    if let Some(ms) = before {
        // The same second counts too. The page knows which mails it has.
        words = format!("{words} before:{}", (ms / 1000.0) as u64 + 1).trim_start().into();
    }
    if !words.is_empty() {
        path.push_str(&format!("&q={}", oauth::encode(&words)));
    }
    path
}

fn list<H: Http, V: Vault>(api: &mut Api<H, V>, path: &str) -> Result<(Vec<Mail>, bool), Fail> {
    let found = api.get(path)?.ok_or(Fail::Busy)?;
    let ids: Vec<String> = found["messages"].as_array().into_iter().flatten().filter_map(id_of).collect();
    let mut mails = sync::fetch(api, &ids)?;
    // Drafts are Gmail's to finish.
    mails.retain(|m| !m.has("DRAFT"));
    Ok((mails, found["nextPageToken"].is_string()))
}

/* ---------- Reading ---------- */

/// All mails of a conversation, oldest first.
#[tauri::command(async)]
pub fn mail_thread(app: AppHandle, email: String, thread: String) -> Result<Vec<Message>, &'static str> {
    with(&app, &email, |api| conversation(api, &thread)).map_err(Fail::name)
}

pub fn conversation<H: Http, V: Vault>(api: &mut Api<H, V>, thread: &str) -> Result<Vec<Message>, Fail> {
    if !is_id(thread) {
        return Err(Fail::Refused);
    }
    let found = api.get(&format!("/threads/{thread}?format=full"))?.ok_or(Fail::Refused)?;
    let mut all: Vec<Message> = found["messages"].as_array().into_iter().flatten().filter_map(body::read).collect();
    all.retain(|m| !m.draft);
    // What was thrown away shows only when all of it was.
    if all.iter().any(|m| !m.trashed) {
        all.retain(|m| !m.trashed);
    }
    all.sort_by(|a, b| a.at_ms.total_cmp(&b.at_ms));
    Ok(all)
}

/// The conversations in which the person wrote last.
pub fn answered<H: Http, V: Vault>(api: &mut Api<H, V>, threads: &[String]) -> Result<Vec<String>, Fail> {
    let paths: Vec<String> = threads
        .iter()
        .filter(|t| is_id(t))
        .map(|t| format!("/threads/{t}?format=minimal&fields=id,messages(id,labelIds)"))
        .collect();
    let found = api.get_many(&paths)?;
    Ok(found
        .iter()
        .flatten()
        .filter(|t| {
            let labels = t["messages"].as_array().into_iter().flatten().map(|m| sync::strings(&m["labelIds"]));
            let last = labels.filter(|l| !l.iter().any(|l| l == "DRAFT" || l == "TRASH")).last();
            last.is_some_and(|l| l.iter().any(|l| l == "SENT"))
        })
        .filter_map(id_of)
        .collect())
}

/// Open a web address from a mail in the browser.
#[tauri::command]
pub fn mail_link(url: String) {
    if let Some(url) = body::web_address(&url) {
        crate::shelf::open_path(url);
    }
}

/// Save an attachment to Downloads. It is never opened. Gives back where it is.
#[tauri::command(async)]
pub fn mail_save(app: AppHandle, email: String, id: String, part: String) -> Result<PathBuf, &'static str> {
    let (name, bytes) = with(&app, &email, |api| attachment(api, &id, &part)).map_err(Fail::name)?;
    let folder = app.path().download_dir().map_err(|_| "disk")?;
    save(&folder, &name, &bytes).map_err(|_| "disk")
}

/// Pictures that came with a mail, by their part, ready to be shown. What is no
/// picture is left out, whatever the mail calls it.
#[tauri::command(async)]
pub fn mail_pictures(app: AppHandle, email: String, id: String, parts: Vec<String>) -> Result<HashMap<String, String>, &'static str> {
    with(&app, &email, |api| pictures(api, &id, &parts)).map_err(Fail::name)
}

fn pictures<H: Http, V: Vault>(api: &mut Api<H, V>, id: &str, parts: &[String]) -> Result<HashMap<String, String>, Fail> {
    let mail = whole(api, id)?;
    let mut all = HashMap::new();
    for part in parts.iter().take(MOST_PICTURES) {
        let Some(found) = find_part(&mail["payload"], part) else { continue };
        if found["body"]["size"].as_u64().unwrap_or(0) > LARGEST_PICTURE {
            continue;
        }
        let bytes = match content(api, id, found) {
            Ok(bytes) => bytes,
            // One that is broken does not take the others along.
            Err(Fail::Refused) => continue,
            Err(fail) => return Err(fail),
        };
        if let Some(kind) = picture_kind(&bytes) {
            all.insert(part.clone(), format!("data:image/{kind};base64,{}", STANDARD.encode(&bytes)));
        }
    }
    Ok(all)
}

const MOST_PICTURES: usize = 40;
const LARGEST_PICTURE: u64 = 15 * 1024 * 1024;

/// By how the file begins.
fn picture_kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', b'f', ..] => Some("avif"),
        [b'B', b'M', ..] => Some("bmp"),
        _ => None,
    }
}

fn whole<H: Http, V: Vault>(api: &mut Api<H, V>, id: &str) -> Result<Value, Fail> {
    if !is_id(id) {
        return Err(Fail::Refused);
    }
    api.get(&format!("/messages/{id}?format=full"))?.ok_or(Fail::Refused)
}

fn attachment<H: Http, V: Vault>(api: &mut Api<H, V>, id: &str, part: &str) -> Result<(String, Vec<u8>), Fail> {
    let mail = whole(api, id)?;
    let found = find_part(&mail["payload"], part).ok_or(Fail::Refused)?;
    let name = file_name(found["filename"].as_str().unwrap_or_default());
    Ok((name, content(api, id, found)?))
}

/// What is in this part of a mail.
fn content<H: Http, V: Vault>(api: &mut Api<H, V>, id: &str, found: &Value) -> Result<Vec<u8>, Fail> {
    let body = &found["body"];
    let data = match body["attachmentId"].as_str() {
        Some(at) if at.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') => {
            api.get(&format!("/messages/{id}/attachments/{at}"))?.ok_or(Fail::Refused)?["data"].clone()
        }
        // A small one comes with the mail.
        _ => body["data"].clone(),
    };
    data.as_str().and_then(body::decode).ok_or(Fail::Refused)
}

fn find_part<'a>(part: &'a Value, id: &str) -> Option<&'a Value> {
    if part["partId"].as_str() == Some(id) && !id.is_empty() {
        return Some(part);
    }
    part["parts"].as_array()?.iter().find_map(|p| find_part(p, id))
}

/// Never over another file.
fn save(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let (stem, end) = match name.rsplit_once('.') {
        Some((stem, end)) if !stem.is_empty() => (stem, format!(".{end}")),
        _ => (name, String::new()),
    };
    let mut n = 0;
    let (path, mut file) = loop {
        let path = folder.join(if n == 0 { name.to_string() } else { format!("{stem} ({n}){end}") });
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => break (path, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 999 => n += 1,
            Err(e) => return Err(e),
        }
    };
    file.write_all(bytes)?;
    drop(file);
    // Windows then warns before it runs a program from a mail, as it does for a
    // download.
    let _ = fs::write(format!("{}:Zone.Identifier", path.display()), "[ZoneTransfer]\r\nZoneId=3\r\n");
    Ok(path)
}

/* ---------- Changing ---------- */

/// A row in the list: a conversation, and its newest mail.
#[derive(Deserialize, Clone)]
pub struct Row {
    pub thread: String,
    pub id: String,
}

/// Mark as read or unread, star, archive, trash, or take that back. Nothing is
/// ever deleted for good.
#[tauri::command(async)]
pub fn mail_change(app: AppHandle, email: String, what: String, rows: Vec<Row>) -> Result<(), &'static str> {
    let mut done = Change::default();
    let result = with(&app, &email, |api| change(api, &what, &rows, &mut done));
    // Also what was done before it failed.
    if let Some(w) = app.state::<Hub>().lock().workers.get(&email) {
        let _ = w.tx.send(Msg::Changed(done));
        if what == "restore-inbox" || what == "inbox" {
            let _ = w.tx.send(Msg::Check);
        }
    }
    result.map_err(Fail::name)
}

fn change<H: Http, V: Vault>(api: &mut Api<H, V>, what: &str, rows: &[Row], done: &mut Change) -> Result<(), Fail> {
    // Whether it is for all of the conversation, and the label that goes on or off.
    let (whole, label, on) = match what {
        "read" => (true, "UNREAD", false),
        "unread" => (false, "UNREAD", true),
        "star" => (false, "STARRED", true),
        "unstar" => (true, "STARRED", false),
        "archive" | "trash" => (true, "INBOX", false),
        "inbox" | "restore-inbox" => (true, "INBOX", true),
        "restore" => (true, "TRASH", false),
        _ => return Err(Fail::Refused),
    };
    done.labels = vec![(label, on)];
    for row in rows {
        if !is_id(&row.thread) || !is_id(&row.id) {
            return Err(Fail::Refused);
        }
        let at = if whole { format!("/threads/{}", row.thread) } else { format!("/messages/{}", row.id) };
        match what {
            "trash" => api.post(&format!("{at}/trash"), &json!({}))?,
            "restore" | "restore-inbox" => api.post(&format!("{at}/untrash"), &json!({}))?,
            _ => true,
        };
        if !matches!(what, "trash" | "restore") {
            let key = if on { "addLabelIds" } else { "removeLabelIds" };
            // One that is gone in the meantime is nothing to worry about.
            api.post(&format!("{at}/modify"), &json!({ key: [label] }))?;
        }
        if whole {
            done.threads.push(row.thread.clone());
        } else {
            done.ids.push(row.id.clone());
        }
    }
    Ok(())
}

/* ---------- The window ---------- */

/// Where to go once the page is there.
static GO: Mutex<Option<Value>> = Mutex::new(None);

/// Open the window, or bring it to the front, at this place: a folder, a mail,
/// a call or a new mail.
#[tauri::command(async)]
pub fn desk_open(app: AppHandle, at: Option<Value>) {
    if let Some(win) = app.get_webview_window(LABEL) {
        if let Some(at) = at {
            let _ = app.emit_to(LABEL, "desk://go", at);
        }
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }
    *GO.lock().unwrap_or_else(|e| e.into_inner()) = at;
    let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::default())
        .title("Notch")
        .inner_size(1180.0, 780.0)
        .min_inner_size(860.0, 560.0)
        .center()
        .theme(Some(Theme::Dark))
        // The page draws its own bar, in the look of the island.
        .decorations(false)
        // The page's own color, so that nothing flashes while it loads.
        .background_color(Color(0, 0, 0, 255))
        .build();
    if let Ok(win) = built {
        let _ = win.set_focus();
    }
}

/// Asked by the page when it is ready.
#[tauri::command]
pub fn desk_place() -> Option<Value> {
    GO.lock().unwrap_or_else(|e| e.into_inner()).take()
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc, time::Duration};

    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    use super::{
        super::{
            api::API,
            http::{Offline, Response},
            oauth::Client,
            vault::Grant,
        },
        *,
    };

    /// Answers with what it was given, and notes what it was asked.
    #[derive(Clone, Default)]
    struct Net {
        answers: Rc<RefCell<Vec<(&'static str, u16, Value)>>>,
        asked: Rc<RefCell<Vec<String>>>,
    }

    impl Net {
        fn answer(&self, line: String) -> Result<Response, Offline> {
            let answers = self.answers.borrow();
            let found = answers.iter().find(|(path, ..)| line.contains(path));
            self.asked.borrow_mut().push(line);
            let (_, status, body) = found.cloned().unwrap_or(("", 200, json!({})));
            Ok(Response { status, body: body.to_string() })
        }
    }

    impl Http for Net {
        fn get(&self, url: &str, _: &str) -> Result<Response, Offline> {
            self.answer(format!("GET {}", url.strip_prefix(API).unwrap()))
        }
        fn post(&self, _: &str, _: &str) -> Result<Response, Offline> {
            Ok(Response { status: 200, body: json!({ "access_token": "t", "expires_in": 3600 }).to_string() })
        }
        fn post_as(&self, url: &str, _: &str, _: &str, body: &str, _: Duration) -> Result<Response, Offline> {
            self.answer(format!("POST {} {body}", url.strip_prefix(API).unwrap()))
        }
    }

    struct Safe;
    impl Vault for Safe {
        fn get(&self, _: &str) -> Result<Option<String>, ()> {
            Ok(Some(serde_json::to_string(&Grant { refresh: "r".into(), client: "c".into() }).unwrap()))
        }
        fn put(&self, _: &str, _: &str) -> Result<(), ()> {
            Ok(())
        }
        fn delete(&self, _: &str) -> Result<(), ()> {
            Ok(())
        }
    }

    fn api(answers: &[(&'static str, u16, Value)]) -> (Api<Net, Safe>, Net) {
        let net = Net { answers: Rc::new(RefCell::new(answers.to_vec())), ..Net::default() };
        (Api::new("me@x.com", Client { id: "c".into(), secret: None }, net.clone(), Safe), net)
    }

    fn rows(ids: &[&str]) -> Vec<Row> {
        ids.iter().map(|id| Row { thread: format!("{id}0"), id: id.to_string() }).collect()
    }

    #[test]
    fn what_is_asked_for_a_list() {
        assert_eq!(list_path("inbox", "", None), "/messages?maxResults=25&labelIds=INBOX");
        assert_eq!(list_path("all", " from:priya & me ", None), "/messages?maxResults=25&q=from%3Apriya%20%26%20me");
        assert_eq!(list_path("sent", "", Some(5_500.0)), "/messages?maxResults=25&labelIds=SENT&q=before%3A6");
    }

    #[test]
    fn changes_go_to_the_right_place() {
        let run = |what: &str| {
            let (mut api, net) = api(&[]);
            let mut done = Change::default();
            change(&mut api, what, &rows(&["a1"]), &mut done).unwrap();
            let asked = net.asked.borrow().join("\n");
            (asked, done)
        };
        assert_eq!(run("read").0, r#"POST /threads/a10/modify {"removeLabelIds":["UNREAD"]}"#);
        assert_eq!(run("unread").0, r#"POST /messages/a1/modify {"addLabelIds":["UNREAD"]}"#);
        assert_eq!(run("star").1.ids, ["a1"]);
        assert_eq!(run("trash").0, "POST /threads/a10/trash {}");
        assert_eq!(run("trash").1.labels, [("INBOX", false)]);
        assert_eq!(run("restore").0, "POST /threads/a10/untrash {}");
        assert_eq!(run("restore-inbox").0.lines().count(), 2);
    }

    #[test]
    fn a_change_that_fails_halfway_says_what_was_done() {
        let (mut api, _) = api(&[("/threads/b20", 500, json!({}))]);
        let mut done = Change::default();
        assert_eq!(change(&mut api, "archive", &rows(&["b1", "b2", "b3"]), &mut done), Err(Fail::Busy));
        assert_eq!(done.threads, ["b10"]);
        // Nothing but the changes above, and nothing but ids.
        assert_eq!(change(&mut api, "delete", &rows(&["b1"]), &mut done), Err(Fail::Refused));
        let evil = [Row { thread: "../x".into(), id: "b1".into() }];
        assert_eq!(change(&mut api, "read", &evil, &mut done), Err(Fail::Refused));
    }

    #[test]
    fn a_conversation_leaves_out_drafts_and_trash() {
        let mail = |id: &str, at: &str, label: &str| json!({ "id": id, "internalDate": at, "labelIds": [label], "payload": {} });
        let answer = json!({ "messages": [mail("a3", "3", "INBOX"), mail("a1", "1", "SENT"), mail("a2", "2", "DRAFT"), mail("a4", "4", "TRASH")] });
        let (mut api, _) = api(&[("/threads/a1", 200, answer), ("/threads/b1", 200, json!({ "messages": [mail("b1", "1", "TRASH")] }))]);
        let ids = |all: Vec<Message>| all.into_iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(ids(conversation(&mut api, "a1").unwrap()), ["a1", "a3"]);
        assert_eq!(ids(conversation(&mut api, "b1").unwrap()), ["b1"]);
        assert!(conversation(&mut api, "a1/../x").is_err());
    }

    #[test]
    fn who_wrote_last() {
        let thread = |id: &str, labels: &[&str]| {
            let all: Vec<Value> = labels.iter().map(|l| json!({ "id": "a", "labelIds": [l] })).collect();
            json!({ "id": id, "messages": all })
        };
        let (mut api, _) = api(&[
            ("/threads/a1", 200, thread("a1", &["INBOX", "SENT", "DRAFT"])),
            ("/threads/a2", 200, thread("a2", &["SENT", "INBOX"])),
            ("/threads/a3", 404, json!({})),
        ]);
        let ids = ["a1", "a2", "a3", "../x"].map(String::from);
        assert_eq!(answered(&mut api, &ids).unwrap(), ["a1"]);
    }

    #[test]
    fn attachments_are_saved_and_never_over_another_file() {
        let part = |id: &str, name: &str, body: Value| json!({ "partId": id, "filename": name, "body": body });
        let mail = json!({ "id": "a1", "payload": { "partId": "", "parts": [
            { "partId": "0", "parts": [part("0.1", "../a.txt", json!({ "data": URL_SAFE_NO_PAD.encode("small") }))] },
            part("1", "b.pdf", json!({ "attachmentId": "Xy_-1" })),
            part("2", "c.pdf", json!({ "attachmentId": "../x" })),
        ] } });
        let (mut api, _) = api(&[("/attachments/Xy_-1", 200, json!({ "data": URL_SAFE_NO_PAD.encode("large") })), ("/messages/a1", 200, mail)]);
        assert_eq!(attachment(&mut api, "a1", "0.1").unwrap(), ("a.txt".into(), b"small".to_vec()));
        assert_eq!(attachment(&mut api, "a1", "1").unwrap(), ("b.pdf".into(), b"large".to_vec()));
        assert!(attachment(&mut api, "a1", "2").is_err() && attachment(&mut api, "a1", "").is_err());

        // The large one is no picture, whatever it is called.
        assert!(pictures(&mut api, "a1", &["1".into(), "2".into(), "9".into()]).unwrap().is_empty());
        let mail = json!({ "id": "a1", "payload": { "parts": [part("1", "x.txt", json!({ "data": URL_SAFE_NO_PAD.encode(b"\x89PNG1") }))] } });
        let (mut api, _) = super::tests::api(&[("/messages/a1", 200, mail)]);
        assert_eq!(pictures(&mut api, "a1", &["1".into()]).unwrap()["1"], "data:image/png;base64,iVBORzE=");

        let folder = std::env::temp_dir().join(format!("notch-test-{}-save", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let names: Vec<String> = (0..3)
            .map(|_| save(&folder, "a.tar.gz", b"x").unwrap().file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.tar.gz", "a.tar (1).gz", "a.tar (2).gz"]);
        fs::remove_dir_all(&folder).unwrap();
    }
}
