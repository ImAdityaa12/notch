//! Sending (PLAN.md section 17e). Only the Send button and Ctrl+Enter lead
//! here. A mail waits five seconds in which it can be taken back, then goes out
//! once: if the connection drops on the way, Notch looks in Sent before it lets
//! anyone try again.
//!
//! It runs here and not in the page, so closing the window does not lose a mail
//! that was sent.

use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED},
    UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH},
};

use super::{
    api::Api,
    body,
    compose::{address, File, Letter, MARK},
    desk,
    http::Http,
    oauth,
    sync::{header, id_of, is_id},
    vault::Vault,
    Fail, Hub, Msg,
};
use crate::bus::publish;

/// How long a mail can be taken back.
const UNDO: Duration = Duration::from_secs(5);
/// How long "Sent" stays.
const SAID: Duration = Duration::from_secs(4);
/// Notch is quitting: a mail on its way gets this long.
const CLOSING: Duration = Duration::from_secs(20);
/// Gmail's own limit for the files of one mail.
const LARGEST: u64 = 25 * 1024 * 1024;
const MOST_PEOPLE: usize = 100;
/// The mail that is answered is repeated below up to here.
const QUOTE: usize = 30_000;

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Draft {
    pub account: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub text: String,
    pub files: Vec<Picked>,
    /// The mail this answers.
    pub answers: Option<String>,
    /// The line above the mail that is answered, "On Monday, Priya wrote:".
    /// None: it is not repeated.
    pub quote: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Picked {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
}

#[derive(Clone)]
struct Entry {
    id: u32,
    draft: Draft,
    /// "waiting", "sending", "sent" or "failed".
    state: &'static str,
    ends_ms: u64,
    reason: Option<&'static str>,
    /// Finds it in Sent.
    mark: String,
    /// It may have gone out already.
    tried: bool,
}

/// What the pill shows. The text of the mail stays here.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct View<'a> {
    id: u32,
    account: &'a str,
    to: &'a [String],
    subject: &'a str,
    state: &'static str,
    ends_ms: u64,
    reason: Option<&'static str>,
}

static ENTRIES: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static NEXT: AtomicU32 = AtomicU32::new(1);
/// Notch is closing: do not wait any longer.
static NOW: AtomicBool = AtomicBool::new(false);
/// Files the person picked. The page cannot send any other.
static PICKED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
/// The mail being written, so that closing the window does not lose it.
static KEPT: Mutex<Option<Value>> = Mutex::new(None);

fn get<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Change the list, and show it.
fn change<T>(app: &AppHandle, f: impl FnOnce(&mut Vec<Entry>) -> T) -> T {
    let mut entries = get(&ENTRIES);
    let result = f(&mut entries);
    let views: Vec<View> = entries
        .iter()
        .map(|e| View {
            id: e.id,
            account: &e.draft.account,
            to: &e.draft.to,
            subject: &e.draft.subject,
            state: e.state,
            ends_ms: e.ends_ms,
            reason: e.reason,
        })
        .collect();
    publish(app, "mail://outbox", &views);
    result
}

fn set(app: &AppHandle, id: u32, state: &'static str, reason: Option<&'static str>) {
    change(app, |all| {
        if let Some(e) = all.iter_mut().find(|e| e.id == id) {
            (e.state, e.reason) = (state, reason);
        }
    });
}

/// What is wrong with a draft, before anything is sent.
fn check(draft: &Draft, picked: &HashSet<PathBuf>) -> Result<(), &'static str> {
    let people: Vec<&String> = draft.to.iter().chain(&draft.cc).chain(&draft.bcc).collect();
    if people.is_empty() {
        return Err("nobody");
    }
    if people.len() > MOST_PEOPLE || people.iter().any(|p| address(p).is_none()) {
        return Err("address");
    }
    if draft.answers.as_ref().is_some_and(|id| !is_id(id)) || draft.files.iter().any(|f| !picked.contains(&f.path)) {
        return Err("refused");
    }
    let mut size = 0;
    for f in &draft.files {
        size += fs::metadata(&f.path).map_err(|_| "file")?.len();
    }
    if size > LARGEST { Err("size") } else { Ok(()) }
}

/// Send this in five seconds.
#[tauri::command(async)]
pub fn mail_send(app: AppHandle, draft: Draft) -> Result<u32, &'static str> {
    if !app.state::<Hub>().lock().workers.contains_key(&draft.account) {
        return Err("signin");
    }
    check(&draft, get(&PICKED).get_or_insert_default())?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let mark = oauth::random().ok_or("busy")?;
    let ends_ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) + UNDO.as_millis() as u64;
    change(&app, |all| all.push(Entry { id, draft, state: "waiting", ends_ms, reason: None, mark, tried: false }));
    crate::spawn("mail-send", move || {
        let start = Instant::now();
        while start.elapsed() < UNDO && !NOW.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(50));
        }
        go(&app, id);
    });
    Ok(id)
}

/// Send what is waiting or has failed.
fn go(app: &AppHandle, id: u32) {
    let entry = change(app, |all| {
        let e = all.iter_mut().find(|e| e.id == id && matches!(e.state, "waiting" | "failed"))?;
        (e.state, e.reason) = ("sending", None);
        let now = e.clone();
        e.tried = true;
        Some(now)
    });
    // Taken back in the last moment.
    let Some(entry) = entry else { return };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let sent = desk::own(app, &entry.draft.account)
        .map_err(Fail::name)
        .and_then(|mut api| send(&mut api, &entry.draft, &entry.mark, entry.tried, || thread::sleep(Duration::from_secs(2))));
    match sent {
        Ok(thread) => {
            set(app, id, "sent", None);
            if let Some(w) = app.state::<Hub>().lock().workers.get(&entry.draft.account) {
                let _ = w.tx.send(Msg::Check);
            }
            if let Some(thread) = thread {
                crate::day::answered(app, &entry.draft.account, &thread);
            }
            thread::sleep(SAID);
            change(app, |all| all.retain(|e| e.id != id));
        }
        Err(reason) => set(app, id, "failed", Some(reason)),
    }
}

/// Send one mail. Gives back the conversation it answers in.
fn send<H: Http, V: Vault>(
    api: &mut Api<H, V>,
    draft: &Draft,
    mark: &str,
    tried: bool,
    wait: impl Fn(),
) -> Result<Option<String>, &'static str> {
    let mut letter = Letter {
        from: draft.account.clone(),
        to: draft.to.clone(),
        cc: draft.cc.clone(),
        bcc: draft.bcc.clone(),
        subject: draft.subject.clone(),
        text: draft.text.trim_end().into(),
        mark: mark.into(),
        ..Letter::default()
    };
    for f in &draft.files {
        letter.files.push(File { name: f.name.clone(), bytes: fs::read(&f.path).map_err(|_| "file")? });
    }
    let mut thread = None;
    if let Some(id) = &draft.answers {
        let mail = api.get(&format!("/messages/{id}?format=full")).map_err(Fail::name)?.ok_or("gone")?;
        thread = mail["threadId"].as_str().filter(|t| is_id(t)).map(String::from);
        let mail = body::read(&mail).ok_or("gone")?;
        if let Some(intro) = &draft.quote {
            letter.text.push_str(&quote(intro, &mail.text()));
        }
        (letter.answers, letter.references) = (mail.message_id, mail.references);
    }
    // It can have arrived the last time, without Notch hearing of it.
    if tried && is_sent(api, mark).map_err(|_| "unsure")? {
        return Ok(thread);
    }
    letter.name = name(api).map_err(Fail::name)?;
    let boundary = oauth::random().ok_or("busy")?;
    match api.deliver(&letter.write(&boundary), thread.as_deref()) {
        Ok(()) => Ok(thread),
        Err(fail @ (Fail::Offline | Fail::Busy)) => {
            // Gmail needs a moment to list it.
            for _ in 0..3 {
                wait();
                match is_sent(api, mark) {
                    Ok(true) => return Ok(thread),
                    Ok(false) => {}
                    Err(_) => return Err("unsure"),
                }
            }
            Err(fail.name())
        }
        Err(fail) => Err(fail.name()),
    }
}

fn quote(intro: &str, text: &str) -> String {
    let text: String = text.chars().take(QUOTE).collect();
    let lines: Vec<String> = text.lines().map(|l| if l.is_empty() { ">".into() } else { format!("> {l}") }).collect();
    format!("\n\n{}\n{}\n", intro.trim(), lines.join("\n"))
}

/// Whether the mail with this mark is among the last ones sent.
fn is_sent<H: Http, V: Vault>(api: &mut Api<H, V>, mark: &str) -> Result<bool, Fail> {
    let list = api.get("/messages?labelIds=SENT&maxResults=15")?.ok_or(Fail::Busy)?;
    let paths: Vec<String> = list["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(id_of)
        .map(|id| format!("/messages/{id}?format=metadata&metadataHeaders={MARK}"))
        .collect();
    Ok(api.get_many(&paths)?.iter().flatten().any(|m| header(&m["payload"], MARK).trim() == mark))
}

/// The name Gmail shows for this account.
fn name<H: Http, V: Vault>(api: &mut Api<H, V>) -> Result<String, Fail> {
    let email = api.email.clone();
    let found = match api.get("/settings/sendAs") {
        Ok(found) => found.unwrap_or_default(),
        Err(Fail::Offline) => return Err(Fail::Offline),
        // The address alone does as well.
        Err(_) => Value::Null,
    };
    let mine = found["sendAs"].as_array().into_iter().flatten().find(|s| s["sendAsEmail"].as_str().is_some_and(|e| e.eq_ignore_ascii_case(&email)));
    Ok(mine.and_then(|s| s["displayName"].as_str()).unwrap_or_default().to_string())
}

/// Take back a mail that has not gone out, to go on writing.
#[tauri::command]
pub fn mail_unsend(app: AppHandle, id: u32) -> Option<Draft> {
    change(&app, |all| {
        let i = all.iter().position(|e| e.id == id && matches!(e.state, "waiting" | "failed"))?;
        Some(all.remove(i).draft)
    })
}

#[tauri::command]
pub fn mail_send_again(app: AppHandle, id: u32) {
    crate::spawn("mail-send", move || go(&app, id));
}

/// Notch is quitting. What was sent goes out now, not in five seconds.
pub fn close() {
    NOW.store(true, Ordering::Relaxed);
    let start = Instant::now();
    while start.elapsed() < CLOSING && get(&ENTRIES).iter().any(|e| matches!(e.state, "waiting" | "sending")) {
        thread::sleep(Duration::from_millis(50));
    }
}

/// Remember the mail being written, or forget it. In memory only.
#[tauri::command]
pub fn mail_draft_keep(draft: Option<Value>) {
    *get(&KEPT) = draft;
}

#[tauri::command]
pub fn mail_draft_kept() -> Option<Value> {
    get(&KEPT).clone()
}

/// Let the person pick files to send along.
#[tauri::command(async)]
pub fn mail_pick(app: AppHandle) -> Vec<Picked> {
    let owner = app.get_webview_window(desk::LABEL).and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize);
    // The dialog wants a thread of its own kind.
    let paths = thread::spawn(move || pick(owner).unwrap_or_default()).join().unwrap_or_default();
    let mut picked = get(&PICKED);
    paths
        .into_iter()
        .filter_map(|path| {
            let about = fs::metadata(&path).ok().filter(|m| m.is_file())?;
            let name = path.file_name()?.to_string_lossy().into_owned();
            picked.get_or_insert_default().insert(path.clone());
            Some(Picked { path, name, size: about.len() })
        })
        .collect()
}

fn pick(owner: Option<isize>) -> windows::core::Result<Vec<PathBuf>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
        // Closed without picking anything comes back as an error.
        dialog.Show(owner.map(|h| HWND(h as *mut _)))?;
        let found = dialog.GetResults()?;
        let mut paths = Vec::new();
        for i in 0..found.GetCount()? {
            let name = found.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            paths.extend(name.to_string().ok().map(PathBuf::from));
            CoTaskMemFree(Some(name.0 as *const _));
        }
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use serde_json::json;

    use super::{
        super::{
            http::{Offline, Response},
            oauth::Client,
            vault::Grant,
        },
        *,
    };

    /// A pretend Gmail that only sends.
    #[derive(Default)]
    struct Gmail {
        sent: Vec<String>,
        /// The mail arrives, but the answer does not.
        lose_answer: bool,
        /// Nothing arrives.
        lose_mail: bool,
        /// And then the connection is gone.
        gone: bool,
    }

    #[derive(Clone, Default)]
    struct Net(Rc<RefCell<Gmail>>);

    fn ok(body: Value) -> Result<Response, Offline> {
        Ok(Response { status: 200, body: body.to_string() })
    }

    impl Http for Net {
        fn get(&self, url: &str, _: &str) -> Result<Response, Offline> {
            let g = self.0.borrow();
            if g.gone {
                return Err(Offline);
            }
            if url.contains("/settings/sendAs") {
                return ok(json!({ "sendAs": [{ "sendAsEmail": "Me@x.com", "displayName": "Sam Reyes" }] }));
            }
            if url.contains("labelIds=SENT") {
                let ids: Vec<Value> = (0..g.sent.len()).map(|i| json!({ "id": format!("c{i}") })).collect();
                return ok(json!({ "messages": ids }));
            }
            if let Some(i) = url.split("/messages/c").nth(1).and_then(|r| r[..1].parse::<usize>().ok()) {
                let mark = g.sent[i].split("X-Notch-Id: ").nth(1).unwrap().split("\r\n").next().unwrap();
                return ok(json!({ "id": "c0", "payload": { "headers": [{ "name": MARK, "value": mark }] } }));
            }
            assert!(url.contains("/messages/a1"));
            ok(json!({ "id": "a1", "threadId": "a0", "payload": {
                "mimeType": "text/plain",
                "headers": [{ "name": "Message-ID", "value": "<2@y>" }, { "name": "References", "value": "<1@y>" }],
                "body": { "data": URL_SAFE_NO_PAD.encode("Friday?\n\nPriya") },
            } }))
        }
        fn post(&self, _: &str, _: &str) -> Result<Response, Offline> {
            ok(json!({ "access_token": "t", "expires_in": 3600 }))
        }
        fn post_as(&self, url: &str, _: &str, kind: &str, body: &str, _: Duration) -> Result<Response, Offline> {
            assert!(url.contains("/upload/") && kind.starts_with("multipart/related; boundary=\""));
            let mut g = self.0.borrow_mut();
            if !g.lose_mail {
                g.sent.push(body.into());
            }
            if g.lose_answer || g.lose_mail {
                return Err(Offline);
            }
            ok(json!({ "id": "c0" }))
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

    fn account() -> (Api<Net, Safe>, Net) {
        let net = Net::default();
        (Api::new("me@x.com", Client { id: "c".into(), secret: None }, net.clone(), Safe), net)
    }

    fn draft() -> Draft {
        Draft { account: "me@x.com".into(), to: vec!["p@y.com".into()], subject: "Re: Call".into(), text: "Yes\n".into(), ..Draft::default() }
    }

    fn text(mail: &str) -> String {
        let data = mail.split("Content-Transfer-Encoding: base64\r\n\r\n").nth(1).unwrap().split("\r\n--").next().unwrap();
        String::from_utf8(base64::engine::general_purpose::STANDARD.decode(data.replace("\r\n", "")).unwrap()).unwrap()
    }

    #[test]
    fn a_new_mail_and_an_answer() {
        let (mut api, net) = account();
        assert_eq!(send(&mut api, &draft(), "m1", false, || ()), Ok(None));
        let answer = Draft { answers: Some("a1".into()), quote: Some("On Monday, Priya wrote:".into()), ..draft() };
        assert_eq!(send(&mut api, &answer, "m2", false, || ()), Ok(Some("a0".into())));
        let sent = &net.0.borrow().sent;
        assert!(sent[0].contains("From: Sam Reyes\r\n <me@x.com>\r\n") && !sent[0].contains("threadId"));
        assert_eq!(text(&sent[0]), "Yes");
        assert!(sent[1].contains(r#"{"threadId":"a0"}"#));
        assert!(sent[1].contains("In-Reply-To: <2@y>\r\nReferences: <1@y>\r\n <2@y>\r\n"));
        assert_eq!(text(&sent[1]), "Yes\r\n\r\nOn Monday, Priya wrote:\r\n> Friday?\r\n>\r\n> Priya\r\n");
    }

    #[test]
    fn a_dropped_connection_never_sends_twice() {
        let (mut api, net) = account();
        // It arrived, only the answer was lost.
        net.0.borrow_mut().lose_answer = true;
        assert_eq!(send(&mut api, &draft(), "m1", false, || ()), Ok(None));
        // The same, and nothing can be asked either.
        let dead = net.clone();
        let result = send(&mut api, &draft(), "m2", false, || dead.0.borrow_mut().gone = true);
        assert_eq!(result, Err("unsure"));
        assert_eq!(send(&mut api, &draft(), "m2", true, || ()), Err("unsure"));
        // Back again: it was there all the time.
        net.0.borrow_mut().gone = false;
        assert_eq!(send(&mut api, &draft(), "m2", true, || ()), Ok(None));
        assert_eq!(net.0.borrow().sent.len(), 2);
    }

    #[test]
    fn one_that_did_not_arrive_can_be_sent_again() {
        let (mut api, net) = account();
        net.0.borrow_mut().lose_mail = true;
        assert_eq!(send(&mut api, &draft(), "m1", false, || ()), Err("offline"));
        net.0.borrow_mut().lose_mail = false;
        assert_eq!(send(&mut api, &draft(), "m1", true, || ()), Ok(None));
        assert_eq!(net.0.borrow().sent.len(), 1);
    }

    #[test]
    fn drafts_are_checked_first() {
        let file = std::env::temp_dir().join(format!("notch-test-{}-attach.txt", std::process::id()));
        fs::write(&file, "x").unwrap();
        let picked = HashSet::from([file.clone(), PathBuf::from("C:\\gone.txt")]);
        let with = |path: &str| Draft { files: vec![Picked { path: path.into(), name: "x".into(), size: 1 }], ..draft() };
        assert_eq!(check(&draft(), &picked), Ok(()));
        assert_eq!(check(&with(file.to_str().unwrap()), &picked), Ok(()));
        assert_eq!(check(&with("C:\\gone.txt"), &picked), Err("file"));
        // The page made this one up.
        assert_eq!(check(&with("C:\\Users\\me\\.ssh\\id_rsa"), &picked), Err("refused"));
        assert_eq!(check(&Draft { to: vec![], ..draft() }, &picked), Err("nobody"));
        assert_eq!(check(&Draft { cc: vec!["nope".into()], ..draft() }, &picked), Err("address"));
        assert_eq!(check(&Draft { answers: Some("../x".into()), ..draft() }, &picked), Err("refused"));
        fs::remove_file(&file).unwrap();
    }
}
