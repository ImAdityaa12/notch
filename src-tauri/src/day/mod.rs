//! The plan for the day (PLAN.md section 18): what there is to do because of
//! mails and calls, in one list.
//!
//! The text model on this PC reads the mails of the last days that need the
//! person, once the person has switched that on. What it finds stays in memory;
//! the disk only knows which points are done or put off, by their ids. Nothing
//! here answers a mail or changes one.

pub mod read;
pub mod when;

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::System::SystemInformation::GetLocalTime;

use self::when::Day;
use crate::{
    bus::publish,
    dictation::Reader,
    island, meeting, settings,
    sources::{
        gmail::{self, Mail, Message},
        system,
    },
};

/// Starting the PC goes first.
const SETTLE: Duration = Duration::from_secs(20);
const LOOK: Duration = Duration::from_secs(5);
/// After the network or the model failed.
const AGAIN: Duration = Duration::from_secs(60);
/// How often to see whether something was answered elsewhere, on a phone.
const ANSWERED: Duration = Duration::from_secs(10 * 60);
const DAY_MS: f64 = 86_400_000.0;
/// Mails older than this were seen, or do not matter any more.
const MAIL_DAYS: f64 = 7.0;
const CALL_DAYS: f64 = 14.0;
/// The most mails to read, the newest first.
const MOST: usize = 40;
/// What should have been done longer ago than this is not for today.
const LATE_DAYS: i64 = 2;
/// How long the disk remembers what was done.
const FORGET_DAYS: f64 = 60.0;
/// The first look at the day is not in the middle of the night.
const MORNING: u16 = 5;

/// One thing to do.
#[derive(Serialize, Clone, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    id: String,
    /// "mail", "star" (a starred mail) or "call".
    source: &'static str,
    /// "reply", "do", "pay" or "attend".
    kind: &'static str,
    title: String,
    /// Until when, in the words it was said.
    due: String,
    /// The day those words mean, "2026-12-31", and the minute of it.
    day: Option<String>,
    minute: Option<u32>,
    /// Who it is from: the sender, or what the call was about.
    from: String,
    at_ms: f64,
    account: String,
    thread: String,
    mail: String,
    subject: String,
    /// The recording, and the second in it.
    call: String,
    second: u64,
    done: bool,
}

#[derive(Serialize, PartialEq, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct View {
    /// Mails are read for it.
    on: bool,
    /// How many are not read yet.
    left: usize,
    /// "model" when the text model is not there, or why mails could not be read.
    trouble: Option<&'static str>,
    items: Vec<Item>,
}

/// On the disk: ids, and what became of them.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Kept {
    marks: HashMap<String, Mark>,
    /// The last day the plan was announced.
    told: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Mark {
    /// "done", "dropped" or "later".
    what: String,
    at: f64,
    /// Put off until then.
    #[serde(default)]
    until: f64,
}

#[derive(Default)]
struct Board {
    /// What each mail asks for, by its id. None: nothing.
    mails: HashMap<String, Option<Item>>,
    stars: Vec<Item>,
    calls: Vec<Item>,
    kept: Kept,
    left: usize,
    trouble: Option<&'static str>,
    shown: View,
}

static BOARD: Mutex<Option<Board>> = Mutex::new(None);
/// There are new notes of a call.
static CALLS: AtomicBool = AtomicBool::new(true);

fn board() -> MutexGuard<'static, Option<Board>> {
    BOARD.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn now_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
}

/// Change the board, and show it if that changed something.
fn change<T>(app: &AppHandle, f: impl FnOnce(&mut Board) -> T) -> T {
    let on = is_on(app);
    let mut board = board();
    let board = board.get_or_insert_default();
    let result = f(board);
    let view = View { on, left: board.left, trouble: board.trouble, items: list(board, now_ms(), Day::today()) };
    if view != board.shown {
        publish(app, "day://state", &view);
        board.shown = view;
    }
    result
}

fn is_on(app: &AppHandle) -> bool {
    let s = settings::get(app);
    s.modules.mail && s.mail.plan
}

pub fn start(app: &AppHandle) {
    let read = |p: PathBuf| serde_json::from_str::<Kept>(&fs::read_to_string(p).ok()?).ok();
    let mut kept = path(app).and_then(read).unwrap_or_default();
    kept.marks.retain(|_, m| m.at > now_ms() - FORGET_DAYS * DAY_MS);
    publish(app, "day://state", &View::default());
    change(app, |b| b.kept = kept);
    let app = app.clone();
    crate::spawn("day", move || {
        thread::sleep(SETTLE);
        work(&app);
    });
}

fn path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok().map(|d| d.join("day.json"))
}

fn save(app: &AppHandle, kept: &Kept) {
    if let (Some(path), Ok(text)) = (path(app), serde_json::to_string(kept)) {
        let _ = fs::write(path, text);
    }
}

/// The notes of a call are there, or a call was deleted.
pub fn calls_changed() {
    CALLS.store(true, Ordering::Relaxed);
}

/* ---------- The work ---------- */

fn work(app: &AppHandle) {
    let mut wait_until = Instant::now();
    let mut checked = Instant::now();
    loop {
        if CALLS.swap(false, Ordering::Relaxed) {
            let calls = from_calls(meeting::tasks(app, now_ms() - CALL_DAYS * DAY_MS));
            change(app, |b| b.calls = calls);
        }
        if !is_on(app) {
            // Off means that nothing of a mail stays.
            change(app, |b| (b.mails, b.stars, b.left, b.trouble) = Default::default());
        } else if gmail::is_loaded(app) {
            let inbox = gmail::inbox(app);
            let next = change(app, |b| {
                forget_gone(&mut b.mails, &inbox);
                let found = |m: &Mail| b.mails.get(&m.id).is_some_and(Option::is_some);
                b.stars = inbox.iter().filter(|m| m.starred && !found(m)).map(star).collect();
                let left = to_read(&inbox, &b.mails, now_ms());
                b.left = left.len();
                left.into_iter().next()
            });
            match next {
                Some(mail) if Instant::now() >= wait_until => {
                    let found = read_mail(app, &mail);
                    let failed = found.is_err();
                    change(app, |b| {
                        b.trouble = found.as_ref().err().copied();
                        if let Ok(item) = found {
                            b.mails.insert(mail.id.clone(), item);
                        }
                    });
                    if !failed {
                        // Straight on to the next one.
                        continue;
                    }
                    wait_until = Instant::now() + AGAIN;
                }
                Some(_) => {}
                None => {
                    if checked.elapsed() >= ANSWERED {
                        checked = Instant::now();
                        check_answered(app);
                    }
                    tell(app);
                }
            }
        }
        // A day begins at midnight, and what was put off comes back.
        change(app, |_| ());
        thread::sleep(LOOK);
    }
}

/// The mails that are not read yet: the newest of each conversation.
fn to_read(inbox: &[Mail], known: &HashMap<String, Option<Item>>, now: f64) -> Vec<Mail> {
    newest(inbox)
        .into_iter()
        .filter(|m| m.is_personal() && now - m.at_ms < MAIL_DAYS * DAY_MS)
        .take(MOST)
        .filter(|m| !known.contains_key(&m.id))
        .cloned()
        .collect()
}

fn newest(inbox: &[Mail]) -> Vec<&Mail> {
    let mut all: Vec<&Mail> = inbox.iter().collect();
    all.sort_by(|a, b| b.at_ms.total_cmp(&a.at_ms));
    let mut seen = HashSet::new();
    all.retain(|m| seen.insert((&m.account, &m.thread)));
    all
}

/// A mail that was archived or deleted is dealt with, and one with a newer mail
/// after it is read again as a whole. Only the last mails of the inbox are known
/// here, so one that is older than all of them may still be there.
fn forget_gone(mails: &mut HashMap<String, Option<Item>>, inbox: &[Mail]) {
    let newest: HashSet<&str> = newest(inbox).into_iter().map(|m| m.id.as_str()).collect();
    let is_older = |item: &Item| {
        let mut same = inbox.iter().filter(|m| m.account == item.account).peekable();
        same.peek().is_some() && same.all(|m| m.at_ms > item.at_ms && m.thread != item.thread)
    };
    mails.retain(|id, item| newest.contains(id.as_str()) || item.as_ref().is_some_and(is_older));
}

fn read_mail(app: &AppHandle, mail: &Mail) -> Result<Option<Item>, &'static str> {
    let reader = Reader::new(app);
    if !reader.installed() {
        return Err("model");
    }
    let all = match gmail::desk::with(app, &mail.account, |api| gmail::desk::conversation(api, &mail.thread)) {
        Ok(all) => all,
        // Gone, or not to be had. The others can still be read.
        Err(gmail::Fail::Refused) => return Ok(None),
        Err(fail) => return Err(fail.name()),
    };
    let Some(last) = waits_for_me(&all) else { return Ok(None) };
    let page = read::page(&last.from.name, &last.subject, &last.text());
    let answer = reader.fill(app, &read::form(), &page)?;
    Ok(read::check(&answer, &mail.subject, &page, mail.bulk).map(|t| from_mail(mail, t, when::month_first())))
}

/// The last mail of a conversation, unless the person wrote it.
fn waits_for_me(all: &[Message]) -> Option<&Message> {
    all.last().filter(|m| !m.sent)
}

fn from_mail(mail: &Mail, task: read::Task, month_first: bool) -> Item {
    let anchor = Day::at(mail.at_ms);
    // An invitation has its day in the subject.
    let when = when::read(&task.due, anchor, month_first)
        .or_else(|| (task.kind == "attend").then(|| when::read(&mail.subject, anchor, month_first)).flatten());
    Item {
        source: "mail",
        kind: task.kind,
        title: task.text,
        due: task.due,
        day: when.map(|(d, _)| d.text()),
        minute: when.and_then(|(_, t)| t),
        ..star(mail)
    }
}

/// A star says "I still have to", also without the model.
fn star(mail: &Mail) -> Item {
    Item {
        id: mail.id.clone(),
        source: "star",
        kind: "do",
        title: if mail.subject.is_empty() { mail.from.clone() } else { mail.subject.clone() },
        from: mail.from.clone(),
        at_ms: mail.at_ms,
        account: mail.account.clone(),
        thread: mail.thread.clone(),
        mail: mail.id.clone(),
        subject: mail.subject.clone(),
        ..Item::default()
    }
}

fn from_calls(tasks: Vec<meeting::Task>) -> Vec<Item> {
    let month_first = when::month_first();
    tasks
        .into_iter()
        .map(|t| {
            let when = when::read(&t.due, Day::at(t.at_ms), month_first);
            Item {
                id: format!("{}/{}/{:x}", t.call, t.second, hash(&t.text)),
                source: "call",
                kind: "do",
                title: t.text,
                due: t.due,
                day: when.map(|(d, _)| d.text()),
                minute: when.and_then(|(_, m)| m),
                from: t.from,
                at_ms: t.at_ms,
                call: t.call,
                second: t.second,
                ..Item::default()
            }
        })
        .collect()
}

/// FNV-1a: the same on every PC and in every version.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// What to show, in the order to do it.
fn list(b: &Board, now: f64, today: Day) -> Vec<Item> {
    let late = Day(today.0 - LATE_DAYS).text();
    let start = today.text();
    let is_over = |i: &Item| {
        // An appointment that is over is over. The rest may still be done.
        let first = if i.kind == "attend" { &start } else { &late };
        i.day.as_ref().is_some_and(|d| d < first)
    };
    let mut all: Vec<Item> = b
        .mails
        .values()
        .flatten()
        .chain(&b.stars)
        .chain(&b.calls)
        .filter(|i| !is_over(i))
        .filter_map(|i| match b.kept.marks.get(&i.id) {
            Some(m) if m.what == "done" => (Day::at(m.at) == today).then(|| Item { done: true, ..i.clone() }),
            Some(m) if m.what == "dropped" || m.until > now => None,
            _ => Some(i.clone()),
        })
        .collect();
    let key = |i: &Item| (i.done, i.day.is_none(), i.day.clone(), i.minute.unwrap_or(u32::MAX));
    all.sort_by(|a, b| key(a).cmp(&key(b)).then(b.at_ms.total_cmp(&a.at_ms)).then(a.id.cmp(&b.id)));
    all
}

/* ---------- Answered ---------- */

/// A mail was sent in this conversation. What it asked for is done.
pub fn answered(app: &AppHandle, account: &str, thread: &str) {
    change(app, |b| {
        let ids: Vec<String> = b
            .mails
            .values()
            .flatten()
            .chain(&b.stars)
            .filter(|i| i.account == account && i.thread == thread && !matches!(i.kind, "pay" | "attend"))
            .map(|i| i.id.clone())
            .collect();
        for id in &ids {
            b.kept.marks.entry(id.clone()).or_insert(Mark { what: "done".into(), at: now_ms(), until: 0.0 });
        }
        if !ids.is_empty() {
            save(app, &b.kept);
        }
    });
}

/// Look whether something was answered on a phone or in the browser.
fn check_answered(app: &AppHandle) {
    let mut open: HashMap<String, Vec<String>> = HashMap::new();
    if let Some(b) = board().as_ref() {
        for i in b.shown.items.iter().filter(|i| !i.done && !i.thread.is_empty()) {
            open.entry(i.account.clone()).or_default().push(i.thread.clone());
        }
    }
    for (account, threads) in open {
        let found = gmail::desk::with(app, &account, |api| gmail::desk::answered(api, &threads));
        for thread in found.unwrap_or_default() {
            answered(app, &account, &thread);
        }
    }
}

/* ---------- The person ---------- */

#[derive(Serialize, Clone)]
struct Ready {
    /// How many are for today, or late.
    today: usize,
    all: usize,
}

/// Once a day, when the person is there: what there is to do.
fn tell(app: &AppHandle) {
    let hour = unsafe { GetLocalTime() }.wHour;
    if hour < MORNING || system::idle_ms() > 60_000 || island::is_hidden(app) {
        return;
    }
    let today = Day::today().text();
    let ready = change(app, |b| {
        let open: Vec<&Item> = b.shown.items.iter().filter(|i| !i.done).collect();
        if b.kept.told == today || open.is_empty() {
            return None;
        }
        let due = open.iter().filter(|i| i.day.as_ref().is_some_and(|d| *d <= today)).count();
        let ready = Ready { today: due, all: open.len() };
        b.kept.told = today.clone();
        save(app, &b.kept);
        Some(ready)
    });
    if let Some(ready) = ready {
        let _ = app.emit("day://ready", ready);
    }
}

/// Tick something off ("done"), take it off the list ("dropped"), put it off
/// ("later", with a time), or take that back ("open").
#[tauri::command(async)]
pub fn day_mark(app: AppHandle, id: String, what: String, until: Option<f64>) {
    change(&app, |b| {
        if what == "open" {
            b.kept.marks.remove(&id);
        } else if matches!(what.as_str(), "done" | "dropped" | "later") {
            b.kept.marks.insert(id, Mark { what, at: now_ms(), until: until.unwrap_or(0.0) });
        }
        save(&app, &b.kept);
    });
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    const NOW: f64 = 1_798_437_600_000.0; // 28 December 2026, 06:00 UTC

    fn mail(id: &str, thread: &str, days_ago: f64) -> Mail {
        Mail {
            account: "me@x.com".into(),
            id: id.into(),
            thread: thread.into(),
            from: "Ana".into(),
            address: "ana@y.com".into(),
            to: String::new(),
            subject: "Quote".into(),
            snippet: String::new(),
            at_ms: NOW - days_ago * DAY_MS,
            unread: true,
            starred: false,
            files: false,
            bulk: false,
            labels: BTreeSet::from(["INBOX".to_string()]),
        }
    }

    fn task(due: &str) -> read::Task {
        read::Task { kind: "do", text: "Send Ana the quote".into(), due: due.into() }
    }

    fn item(id: &str, day: Option<&str>) -> Item {
        Item { id: id.into(), kind: "do", day: day.map(Into::into), ..Item::default() }
    }

    #[test]
    fn which_mails_are_read() {
        let mut advert = mail("a5", "a5", 0.1);
        advert.labels.insert("CATEGORY_PROMOTIONS".into());
        let inbox = [mail("a1", "t1", 3.0), mail("a2", "t1", 1.0), mail("a3", "t3", 9.0), mail("a4", "t4", 2.0), advert];
        let known = HashMap::from([("a4".to_string(), None)]);
        let wanted = to_read(&inbox, &known, NOW);
        assert_eq!(wanted.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a2"]);
    }

    #[test]
    fn what_is_dealt_with_goes() {
        let read = |m: Mail| (m.id.clone(), Some(from_mail(&m, task(""), false)));
        let mut mails = HashMap::from([
            // Has a newer one, archived, pushed out of the last ones, there.
            read(mail("a1", "t1", 3.0)),
            read(mail("a2", "t2", 2.0)),
            read(mail("a3", "t3", 6.0)),
            read(mail("a4", "t4", 1.0)),
        ]);
        forget_gone(&mut mails, &[mail("a4", "t4", 1.0), mail("a9", "t1", 0.5), mail("a8", "t8", 5.0)]);
        let mut left: Vec<_> = mails.keys().map(String::as_str).collect();
        left.sort();
        assert_eq!(left, ["a3", "a4"]);
        forget_gone(&mut mails, &[]);
        assert!(mails.is_empty());
    }

    #[test]
    fn a_day_is_counted_from_the_mail() {
        let i = from_mail(&mail("a1", "t1", 1.0), task("by tomorrow 5 pm"), false);
        assert_eq!((i.day.as_deref(), i.minute), (Some("2026-12-28"), Some(1020)));
        let mut invite = mail("a1", "t1", 0.0);
        invite.subject = "Invitation: Design review @ Tue 29 Dec 2026 3pm - 4pm".into();
        let i = from_mail(&invite, read::Task { kind: "attend", text: "Join".into(), due: String::new() }, false);
        assert_eq!((i.day.as_deref(), i.minute), (Some("2026-12-29"), Some(900)));
    }

    #[test]
    fn the_list_is_in_order_and_without_what_is_over() {
        let mark = |what: &str, at: f64, until: f64| Mark { what: what.into(), at, until };
        let mut b = Board {
            calls: vec![
                item("open", None),
                item("soon", Some("2026-12-30")),
                item("today", Some("2026-12-28")),
                item("late", Some("2026-12-26")),
                item("past", Some("2026-12-25")),
                item("done", Some("2026-12-28")),
                item("done before", None),
                item("dropped", None),
                item("later", None),
                item("now", Some("2026-12-31")),
                Item { kind: "attend", ..item("over", Some("2026-12-27")) },
            ],
            ..Board::default()
        };
        b.kept.marks = HashMap::from([
            ("done".into(), mark("done", NOW, 0.0)),
            ("done before".into(), mark("done", NOW - 2.0 * DAY_MS, 0.0)),
            ("dropped".into(), mark("dropped", NOW, 0.0)),
            ("later".into(), mark("later", NOW, NOW + 1.0)),
            ("now".into(), mark("later", NOW, NOW - 1.0)),
        ]);
        let all = list(&b, NOW, Day::at(NOW));
        let ids: Vec<&str> = all.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["late", "today", "soon", "now", "open", "done"]);
        assert!(all[5].done && !all[0].done);
    }

    #[test]
    fn calls_give_their_own_tasks() {
        let t = meeting::Task {
            call: "2026-12-25 14-30-05".into(),
            from: "Zoom".into(),
            at_ms: NOW,
            second: 22,
            text: "Fix the login".into(),
            due: "by Wednesday".into(),
        };
        let i = from_calls(vec![t]).remove(0);
        assert_eq!((i.day.as_deref(), i.source, i.second), (Some("2026-12-30"), "call", 22));
        assert_eq!(i.id, format!("2026-12-25 14-30-05/22/{:x}", hash("Fix the login")));
        assert_eq!(hash(""), 0xcbf2_9ce4_8422_2325);
    }

    /// What is written on the disk says nothing about a mail.
    #[test]
    fn only_ids_are_kept() {
        let mut kept = Kept::default();
        kept.marks.insert("18f".into(), Mark { what: "done".into(), at: 1.0, until: 0.0 });
        let text = serde_json::to_string(&kept).unwrap();
        assert_eq!(text, r#"{"marks":{"18f":{"what":"done","at":1.0,"until":0.0}},"told":""}"#);
        let back: Kept = serde_json::from_str(&text).unwrap();
        assert_eq!(back.marks, kept.marks);
    }
}
