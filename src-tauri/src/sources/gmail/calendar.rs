//! The Google Calendar of each account (PLAN.md section 19): what is on today
//! and tomorrow, a reminder before it begins and when it does, and the way into
//! its call.
//!
//! It is only read, with a permission of its own. Everything stays in memory.
//! An invitation comes from anybody: its text is only text, and of the links in
//! it only those to known services for calls can be opened, by the event's id
//! and not by an address from the page.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use windows::{
    core::w,
    Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT},
};

use super::{desk, Fail, Hub};
use crate::{bus::publish, day::when::Day, island, meeting, settings, sources::system};

/// Starting the PC goes first.
const SETTLE: Duration = Duration::from_secs(6);
const TICK: Duration = Duration::from_secs(2);
/// How often each calendar is read while the PC is in use, and while it is not.
const POLL: Duration = Duration::from_secs(60);
const QUIET_POLL: Duration = Duration::from_secs(5 * 60);
const QUIET_AFTER_MS: u32 = 5 * 60_000;

const MINUTE: f64 = 60_000.0;
const DAY_MS: f64 = 86_400_000.0;
/// "It begins now" is said this early, and up to this late.
const EARLY: f64 = 15_000.0;
const LATE: f64 = 5.0 * MINUTE;
/// So long after its beginning it is still in the pill, for who is late.
const STILL: f64 = 10.0 * MINUTE;
/// How long a reminder is above a video or a game that fills the screen.
const SHOWN: f64 = 30_000.0;

const EVENTS: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
const FIELDS: &str = "items(iCalUID,status,eventType,summary,location,description,start,end,hangoutLink,conferenceData/entryPoints(entryPointType,uri),attendees(self,resource,responseStatus))";

#[derive(Serialize, Clone, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// The event and when it begins: moved to another time, it is a new one.
    id: String,
    account: String,
    title: String,
    start_ms: f64,
    end_ms: f64,
    place: String,
    /// Where its call is: "Google Meet", "Zoom". None: there is no link.
    call: Option<String>,
    #[serde(skip)]
    link: Option<String>,
    /// How many are invited, with the person.
    people: usize,
    /// An invitation the person has not answered.
    open: bool,
}

#[derive(Serialize, PartialEq, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct View {
    /// By account: "loading", "ok", "signin" (this permission is missing), or
    /// why it cannot be read now.
    status: HashMap<String, &'static str>,
    /// Today's and tomorrow's that are not over, the first one first.
    events: Vec<Event>,
    /// The one that begins soon, or just did.
    soon: Option<String>,
}

#[derive(Default)]
struct Board {
    status: HashMap<String, &'static str>,
    events: HashMap<String, Vec<Event>>,
    told: Told,
    /// Joined, or taken out of the pill.
    closed: HashSet<String>,
}

static BOARD: Mutex<Option<Board>> = Mutex::new(None);
/// What the page has.
static LAST: Mutex<Option<View>> = Mutex::new(None);
/// Read the calendars now, also those that did not let us.
static AGAIN: AtomicBool = AtomicBool::new(false);
/// A reminder is up until then, in ms since the epoch.
static REMINDING: AtomicU64 = AtomicU64::new(0);

fn board() -> MutexGuard<'static, Option<Board>> {
    BOARD.lock().unwrap_or_else(|e| e.into_inner())
}

/// The sign-ins changed.
pub fn look_again() {
    AGAIN.store(true, Ordering::Relaxed);
}

/// A reminder is up, so the island is shown above what fills the screen.
pub fn is_reminding() -> bool {
    REMINDING.load(Ordering::Relaxed) as f64 > crate::day::now_ms()
}

/* ---------- The work ---------- */

pub fn start(app: &AppHandle) {
    show(app);
    let app = app.clone();
    crate::spawn("calendar", move || {
        thread::sleep(SETTLE);
        work(&app);
    });
}

fn work(app: &AppHandle) {
    let mut read: Option<Instant> = None;
    let mut reminding = false;
    loop {
        let s = settings::get(app);
        if s.modules.mail && s.calendar.on {
            let forced = AGAIN.swap(false, Ordering::Relaxed);
            let away = island::is_hidden(app) || system::idle_ms() > QUIET_AFTER_MS;
            let every = if away { QUIET_POLL } else { POLL };
            if forced || read.is_none_or(|r| r.elapsed() >= every) {
                look(app, forced);
                read = Some(Instant::now());
            }
            remind(app, &s.calendar);
        } else if read.take().is_some() {
            // Off means that nothing of it stays.
            *board() = None;
        }
        if reminding != is_reminding() {
            reminding = !reminding;
            island::refresh_hidden(app);
        }
        show(app);
        thread::sleep(TICK);
    }
}

/// Read every calendar. One that does not let us is asked again only when
/// something was done about it.
fn look(app: &AppHandle, forced: bool) {
    let accounts: Vec<String> = app.state::<Hub>().lock().workers.keys().cloned().collect();
    {
        let mut board = board();
        let b = board.get_or_insert_default();
        b.status.retain(|a, _| accounts.contains(a));
        b.events.retain(|a, _| accounts.contains(a));
        for a in &accounts {
            b.status.entry(a.clone()).or_insert("loading");
        }
    }
    show(app);
    for account in accounts {
        let before = board().as_ref().and_then(|b| b.status.get(&account).copied());
        if !forced && matches!(before, Some("signin" | "client" | "blocked")) {
            continue;
        }
        let now = crate::day::now_ms();
        let found = desk::with(app, &account, |api| api.get_at(&address(now))?.ok_or(Fail::Busy));
        let mut board = board();
        let b = board.get_or_insert_default();
        match found {
            Ok(answer) => {
                b.status.insert(account.clone(), "ok");
                b.events.insert(account.clone(), events(&answer, &account));
            }
            Err(fail) => {
                b.status.insert(account.clone(), fail.name());
                // Without a connection, what was there is still true.
                if fail.stops() {
                    b.events.remove(&account);
                }
            }
        }
    }
}

/// What is not over yet, until the end of tomorrow wherever the PC is.
fn address(now: f64) -> String {
    let (from, to) = (utc(now), utc(now + 2.0 * DAY_MS));
    format!("{EVENTS}?singleEvents=true&orderBy=startTime&maxResults=60&timeZone=UTC&timeMin={from}&timeMax={to}&fields={FIELDS}")
}

fn show(app: &AppHandle) {
    let now = crate::day::now_ms();
    let lead = settings::get(app).calendar.lead_ms();
    let board = board();
    let view = board.as_ref().map_or_else(View::default, |b| {
        let events = agenda(b, now);
        View { status: b.status.clone(), soon: soon(&events, &b.closed, now, lead).map(|e| e.id.clone()), events }
    });
    let mut shown = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if shown.as_ref() != Some(&view) {
        publish(app, "calendar://state", &view);
        *shown = Some(view);
    }
}

/// Every account's, each event once, today's and tomorrow's.
fn agenda(b: &Board, now: f64) -> Vec<Event> {
    let last = Day(Day::at(now).0 + 1);
    let mut all: Vec<Event> =
        b.events.values().flatten().filter(|e| e.end_ms > now && Day::at(e.start_ms) <= last).cloned().collect();
    all.sort_by(|a, b| a.start_ms.total_cmp(&b.start_ms).then_with(|| (&a.id, &a.account).cmp(&(&b.id, &b.account))));
    let mut seen = HashSet::new();
    all.retain(|e| seen.insert(e.id.clone()));
    all
}

fn soon<'a>(events: &'a [Event], closed: &HashSet<String>, now: f64, lead: f64) -> Option<&'a Event> {
    events.iter().find(|e| !closed.contains(&e.id) && now >= e.start_ms - lead.max(EARLY) && now < e.end_ms.min(e.start_ms + STILL))
}

/* ---------- Reminders ---------- */

/// What was said already, by the event's id.
#[derive(Default)]
struct Told {
    ahead: HashSet<String>,
    begun: HashSet<String>,
}

impl Told {
    /// The events to speak of now, and whether they begin now. Each is said
    /// twice: ahead, and at its beginning, which comes first.
    fn due<'a>(&mut self, events: &'a [Event], now: f64, lead: f64) -> Option<(bool, Vec<&'a Event>)> {
        let begins: Vec<&Event> = events
            .iter()
            .filter(|e| now >= e.start_ms - EARLY && now < e.start_ms + LATE && !self.begun.contains(&e.id))
            .collect();
        if !begins.is_empty() {
            self.begun.extend(begins.iter().map(|e| e.id.clone()));
            self.ahead.extend(begins.iter().map(|e| e.id.clone()));
            return Some((true, begins));
        }
        let ahead: Vec<&Event> = events
            .iter()
            .filter(|e| now >= e.start_ms - lead && now < e.start_ms - EARLY && !self.ahead.contains(&e.id))
            .collect();
        self.ahead.extend(ahead.iter().map(|e| e.id.clone()));
        (!ahead.is_empty()).then_some((false, ahead))
    }
}

#[derive(Serialize, Clone)]
struct Reminder {
    /// It begins now.
    now: bool,
    /// The first one, and how many begin with it.
    event: Event,
    more: usize,
}

fn remind(app: &AppHandle, choice: &settings::Calendar) {
    let now = crate::day::now_ms();
    let reminder = {
        let mut board = board();
        let Some(b) = board.as_mut() else { return };
        let mut events = agenda(b, now);
        // Joined early, or not wanted.
        events.retain(|e| !b.closed.contains(&e.id));
        b.told.due(&events, now, choice.lead_ms()).map(|(begins, all)| Reminder {
            now: begins,
            event: all[0].clone(),
            more: all.len() - 1,
        })
    };
    let Some(reminder) = reminder else { return };
    if island::is_paused(app) {
        return;
    }
    REMINDING.store((now + SHOWN) as u64, Ordering::Relaxed);
    island::refresh_hidden(app);
    let _ = app.emit("calendar://remind", reminder);
    // Not into a call that is being recorded.
    if choice.sound && !meeting::is_on() {
        // The sound Windows uses for reminders, or none if it was taken out.
        let _ = unsafe { PlaySoundW(w!("Notification.Reminder"), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT) };
    }
}

/// The name of the meeting that is on now, for the notes of its call. None when
/// there are two, since it could be either.
pub fn running() -> Option<String> {
    let now = crate::day::now_ms();
    let board = board();
    let events = agenda(board.as_ref()?, now);
    let mut on = events.into_iter().filter(|e| (e.call.is_some() || e.people > 1) && e.start_ms - STILL <= now);
    on.next().filter(|_| on.next().is_none()).map(|e| e.title)
}

/* ---------- The person ---------- */

/// Open the call of an event, in its app or the browser.
#[tauri::command(async)]
pub fn calendar_join(app: AppHandle, id: String) {
    let link = {
        let mut board = board();
        let Some(b) = board.as_mut() else { return };
        let link = b.events.values().flatten().find(|e| e.id == id).and_then(|e| e.link.clone());
        b.closed.insert(id);
        link
    };
    if let Some(link) = link {
        crate::shelf::open_path(link);
    }
    show(&app);
}

/// Take an event out of the pill. It stays on the list.
#[tauri::command(async)]
pub fn calendar_close(app: AppHandle, id: String) {
    board().get_or_insert_default().closed.insert(id);
    show(&app);
}

/// Read the calendars now (the Today tab was opened).
#[tauri::command]
pub fn calendar_check() {
    look_again();
}

/* ---------- Google's answer ---------- */

fn events(answer: &Value, account: &str) -> Vec<Event> {
    answer["items"].as_array().into_iter().flatten().filter_map(|v| event(v, account)).collect()
}

/// None for what is no appointment: cancelled, declined, all day long, or a note
/// about where somebody works.
fn event(v: &Value, account: &str) -> Option<Event> {
    let text = |name: &str| v[name].as_str().unwrap_or_default().trim();
    if text("status") == "cancelled" || !matches!(text("eventType"), "" | "default" | "fromGmail") {
        return None;
    }
    let start_ms = moment(v["start"]["dateTime"].as_str()?)?;
    let end_ms = moment(v["end"]["dateTime"].as_str()?)?.max(start_ms + MINUTE);
    let guests: Vec<&Value> =
        v["attendees"].as_array().into_iter().flatten().filter(|a| a["resource"] != Value::Bool(true)).collect();
    let mine = guests.iter().find(|a| a["self"] == Value::Bool(true)).and_then(|a| a["responseStatus"].as_str());
    if mine == Some("declined") {
        return None;
    }
    let link = link(v);
    let place = text("location").lines().next().unwrap_or_default();
    Some(Event {
        id: format!("{}/{start_ms}", text("iCalUID")),
        account: account.into(),
        title: Some(text("summary")).filter(|t| !t.is_empty()).unwrap_or("No title").chars().take(200).collect(),
        start_ms,
        end_ms,
        // The link of the call is a button already.
        place: if place.contains("://") { String::new() } else { place.chars().take(120).collect() },
        call: link.as_deref().and_then(service),
        link,
        people: guests.len(),
        open: mine == Some("needsAction"),
    })
}

/// The way into its call: Google's own, the one it was made with, or one in the
/// text of the invitation.
fn link(v: &Value) -> Option<String> {
    let made = v["conferenceData"]["entryPoints"].as_array().into_iter().flatten();
    let made = made.filter(|e| e["entryPointType"] == "video").filter_map(|e| e["uri"].as_str());
    v["hangoutLink"]
        .as_str()
        .into_iter()
        .chain(made)
        .find(|l| host(l).is_some())
        .map(String::from)
        .or_else(|| ["location", "description"].iter().find_map(|name| find(v[name].as_str()?)))
}

/// Services for calls: the host, what the address of a call has in it, and the
/// name.
const SERVICES: [(&str, &str, &str); 11] = [
    ("meet.google.com", "/", "Google Meet"),
    ("zoom.us", "/j/", "Zoom"),
    ("zoom.us", "/my/", "Zoom"),
    ("zoomgov.com", "/j/", "Zoom"),
    ("teams.microsoft.com", "/meet", "Teams"),
    ("teams.microsoft.com", "/l/meetup-join", "Teams"),
    ("teams.live.com", "/meet", "Teams"),
    ("webex.com", "/j.php", "Webex"),
    ("webex.com", "/meet", "Webex"),
    ("whereby.com", "/", "Whereby"),
    ("meet.jit.si", "/", "Jitsi"),
];

fn known(link: &str) -> Option<&'static str> {
    let at = host(link)?;
    let fits = |h: &str| at == h || at.strip_suffix(h).is_some_and(|rest| rest.ends_with('.'));
    SERVICES.iter().find(|(h, path, _)| fits(h) && link.contains(path)).map(|(_, _, name)| *name)
}

/// What to call the place a link leads to.
fn service(link: &str) -> Option<String> {
    known(link).map(String::from).or_else(|| host(link))
}

/// The first link to a known service in a text, or in a piece of a page.
fn find(text: &str) -> Option<String> {
    text.match_indices("https://").find_map(|(at, _)| {
        let end = |c: char| c.is_whitespace() || c.is_control() || "\"'<>()[]{}\\^`|".contains(c);
        let link = text[at..].split(end).next()?.trim_end_matches(['.', ',', ';']).replace("&amp;", "&");
        known(&link).map(|_| link)
    })
}

/// The host of an address that can be opened. None for anything but plain
/// https, and for one that hides where it leads ("https://zoom.us@elsewhere").
fn host(link: &str) -> Option<String> {
    let rest = link.strip_prefix("https://")?;
    let name = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let fine = name.contains('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    (fine && !link.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"')).then_some(name)
}

/// "2026-12-28T15:00:00+05:30" in ms since the epoch.
fn moment(text: &str) -> Option<f64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let day = Day::of(number(0, 4)?, number(5, 7)?, number(8, 10)?)?;
    let seconds = number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?;
    let zone = text.get(19..)?.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let ahead = match zone.as_bytes().first()? {
        b'Z' | b'z' => 0,
        sign @ (b'+' | b'-') => {
            let minutes = zone.get(1..3)?.parse::<i64>().ok()? * 60 + zone.get(4..6)?.parse::<i64>().ok()?;
            if *sign == b'+' { minutes } else { -minutes }
        }
        _ => return None,
    };
    Some(((day.0 * 86_400 + seconds - ahead * 60) * 1000) as f64)
}

/// The other way round, in UTC and whole minutes.
fn utc(ms: f64) -> String {
    let minutes = (ms / MINUTE) as i64;
    let (day, rest) = (Day(minutes.div_euclid(1440)), minutes.rem_euclid(1440));
    format!("{}T{:02}:{:02}:00Z", day.text(), rest / 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NOW: f64 = 1_798_437_600_000.0; // 28 December 2026, 06:00 UTC

    fn at(id: &str, minutes: f64) -> Event {
        let start_ms = NOW + minutes * MINUTE;
        Event { id: id.into(), title: id.into(), start_ms, end_ms: start_ms + 30.0 * MINUTE, ..Event::default() }
    }

    #[test]
    fn moments() {
        assert_eq!(moment("2026-12-28T06:00:00Z"), Some(NOW));
        assert_eq!(moment("2026-12-28T11:30:00+05:30"), Some(NOW));
        assert_eq!(moment("2026-12-28T01:00:00.000-05:00"), Some(NOW));
        assert_eq!((moment("2026-12-28"), moment("2026-13-01T00:00:00Z"), moment("")), (None, None, None));
        assert_eq!(utc(NOW + 90_000.0), "2026-12-28T06:01:00Z");
        assert_eq!(moment(&utc(NOW)), Some(NOW));
    }

    #[test]
    fn what_is_an_appointment() {
        let base = |more: Value| {
            let mut v = json!({
                "iCalUID": "a@google.com", "status": "confirmed", "eventType": "default", "summary": " Design review ",
                "start": { "dateTime": "2026-12-28T06:30:00Z" }, "end": { "dateTime": "2026-12-28T07:00:00Z" }
            });
            v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            event(&v, "me@x.com")
        };
        let me = |answer: &str| json!({ "attendees": [{ "self": true, "responseStatus": answer }, { "responseStatus": "accepted" }, { "resource": true }] });
        let e = base(me("needsAction")).unwrap();
        assert_eq!((e.title.as_str(), e.people, e.open, e.call), ("Design review", 2, true, None));
        assert_eq!(e.start_ms, NOW + 30.0 * MINUTE);
        assert!(!base(me("accepted")).unwrap().open);
        assert!(base(me("declined")).is_none());
        assert!(base(json!({ "status": "cancelled" })).is_none());
        assert!(base(json!({ "eventType": "workingLocation" })).is_none());
        assert!(base(json!({ "start": { "date": "2026-12-28" } })).is_none());
        assert_eq!(base(json!({ "summary": "" })).unwrap().title, "No title");
        assert_eq!(base(json!({ "location": "Room 4\nSecond floor" })).unwrap().place, "Room 4");
        assert_eq!(base(json!({ "location": "https://zoom.us/j/1" })).unwrap().place, "");
    }

    #[test]
    fn the_way_into_a_call() {
        let of = |v: Value| link(&v);
        assert_eq!(of(json!({ "hangoutLink": "https://meet.google.com/abc" })).unwrap(), "https://meet.google.com/abc");
        let made = json!({ "conferenceData": { "entryPoints": [
            { "entryPointType": "phone", "uri": "tel:+1" }, { "entryPointType": "video", "uri": "https://acme.zoom.us/j/9?pwd=x" }
        ] } });
        assert_eq!(of(made).unwrap(), "https://acme.zoom.us/j/9?pwd=x");
        let page = r#"<p>Join: <a href="https://teams.microsoft.com/l/meetup-join/19?a=1&amp;b=2">here</a>. See https://acme.example/agenda</p>"#;
        assert_eq!(of(json!({ "description": page })).unwrap(), "https://teams.microsoft.com/l/meetup-join/19?a=1&b=2");
        // Not every link is a call, and none hides where it leads.
        for text in [
            "https://acme.example/j/1",
            "https://support.zoom.us/hc",
            "https://zoom.us@evil.example/j/1",
            "https://evilzoom.us/j/1",
            "https://zoom.us.evil.example/j/1",
            "http://zoom.us/j/1",
        ] {
            assert_eq!(of(json!({ "description": text })), None, "{text}");
        }
        for uri in ["file:///c:/x.exe", "zoommtg://zoom.us/join", "https://zoom.us\" /j/1"] {
            assert_eq!(of(json!({ "hangoutLink": uri })), None, "{uri}");
        }
        assert_eq!(service("https://acme.zoom.us/j/9").unwrap(), "Zoom");
        assert_eq!(service("https://meet.acme.example/x").unwrap(), "meet.acme.example");
    }

    #[test]
    fn each_is_said_twice() {
        let events = [at("a", 30.0), at("b", 30.0), at("c", 38.0)];
        let mut told = Told::default();
        let mut said = Vec::new();
        for s in (0..45 * 60).step_by(2) {
            if let Some((begins, all)) = told.due(&events, NOW + s as f64 * 1000.0, 10.0 * MINUTE) {
                said.push((s as f64 / 60.0, begins, all.iter().map(|e| e.id.as_str()).collect::<String>()));
            }
        }
        let said: Vec<_> = said.iter().map(|(m, b, who)| (m.ceil() as i64, *b, who.as_str())).collect();
        assert_eq!(said, [(20, false, "ab"), (28, false, "c"), (30, true, "ab"), (38, true, "c")]);
    }

    #[test]
    fn a_late_start_says_what_still_helps() {
        let due = |minutes: f64, lead: f64| Told::default().due(&[at("a", minutes)], NOW, lead * MINUTE).map(|(b, _)| b);
        // Notch started three minutes before it, or two after, or far too late.
        assert_eq!((due(3.0, 10.0), due(-2.0, 10.0), due(-6.0, 10.0)), (Some(false), Some(true), None));
        // Only at the beginning.
        assert_eq!((due(3.0, 0.0), due(0.0, 0.0)), (None, Some(true)));
    }

    #[test]
    fn the_one_in_the_pill() {
        let events = [at("over", -11.0), at("on", -5.0), at("next", 4.0)];
        let mut closed = HashSet::new();
        let name = |closed: &HashSet<String>, lead: f64| soon(&events, closed, NOW, lead * MINUTE).map(|e| e.id.clone());
        assert_eq!(name(&closed, 10.0).as_deref(), Some("on"));
        closed.insert("on".into());
        assert_eq!(name(&closed, 10.0).as_deref(), Some("next"));
        assert_eq!(name(&closed, 0.0), None);
    }

    #[test]
    fn the_same_event_in_two_accounts_is_one() {
        let mut b = Board::default();
        let mine = |account: &str| Event { account: account.into(), ..at("x", 60.0) };
        b.events.insert("a".into(), vec![mine("a"), at("over", -40.0), at("far", 3.0 * 1440.0)]);
        b.events.insert("b".into(), vec![mine("b"), at("first", 5.0)]);
        let all = agenda(&b, NOW);
        let ids: Vec<(&str, &str)> = all.iter().map(|e| (e.id.as_str(), e.account.as_str())).collect();
        assert_eq!(ids, [("first", ""), ("x", "a")]);
        // The page is never given an address to open.
        let e = Event { link: Some("https://zoom.us/j/1".into()), ..at("x", 1.0) };
        assert!(!serde_json::to_string(&e).unwrap().contains("zoom.us/j"));
    }
}
