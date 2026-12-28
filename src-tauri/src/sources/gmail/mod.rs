//! Gmail accounts (PLAN.md section 17): sign-in, recent inbox mail and new
//! mail alerts, straight from Gmail with every browser closed.
//!
//! Each account has a thread, a sign-in and a position of its own, so one
//! that fails does not hold up the others. Mail stays in memory. Nothing
//! here writes mail, addresses or tokens to a log, and tokens never go
//! through the event bus.

mod api;
mod body;
pub mod calendar;
mod compose;
pub mod desk;
mod http;
mod oauth;
pub mod outbox;
mod sync;
mod vault;

pub(crate) use body::Message;
pub(crate) use oauth::random;
pub(crate) use sync::Mail;

use std::{
    collections::HashMap,
    net::TcpListener,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::System::{
    Com::{CoInitializeEx, COINIT_MULTITHREADED},
    SystemInformation::GetLocalTime,
};

use self::{
    api::Api,
    http::WebHttp,
    oauth::Client,
    sync::{Change, Sync},
    vault::{Credentials, Grant, Vault, CLIENT_SECRET},
};
use crate::{
    bus::publish,
    settings::{self, MailAccount, Quiet},
};

const VAULT: Credentials = Credentials::new();

/// How often each account is checked while the PC is in use.
const POLL_MS: u64 = 30_000;
/// ...and while nobody has touched it for a while, or the island is hidden.
const QUIET_POLL_MS: u64 = 120_000;
const QUIET_AFTER_MS: u32 = 5 * 60_000;
/// After Gmail asks to slow down, the wait doubles up to this.
const MAX_WAIT_MS: u64 = 10 * 60_000;
/// Accounts take turns: each one's checks are shifted by this much.
const SPREAD_MS: u64 = 7_000;
/// New mail for several accounts within this time is one alert.
const GATHER: Duration = Duration::from_millis(1500);
/// How long a sign-in may stay open in the browser.
const SIGN_IN_LIMIT: Duration = Duration::from_secs(10 * 60);

/// Account colors, by the names the UI knows them as.
pub const COLORS: [&str; 6] = ["sky", "amber", "violet", "teal", "rose", "lime"];
const ANNOUNCE: [&str; 4] = ["all", "primary", "important", "none"];

/// Why an account could not be checked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fail {
    /// No connection. Tried again at the next check.
    Offline,
    /// The sign-in ended (removed at Google, changed password).
    SignIn,
    /// No Google client ID, or Google does not accept it.
    Client,
    /// The Gmail API is not turned on in the Google project.
    Api,
    /// The account's admin does not allow outside apps.
    Blocked,
    /// Google is slow, over a limit or down for the moment.
    Busy,
    /// Gmail does not take this: a wrong address, a file that is too large.
    Refused,
}

impl Fail {
    pub fn name(self) -> &'static str {
        match self {
            Fail::Offline => "offline",
            Fail::SignIn => "signin",
            Fail::Client => "client",
            Fail::Api => "api",
            Fail::Blocked => "blocked",
            Fail::Busy => "busy",
            Fail::Refused => "refused",
        }
    }

    /// Checking again changes nothing until the person does something.
    fn stops(self) -> bool {
        matches!(self, Fail::SignIn | Fail::Client | Fail::Blocked)
    }
}

/* ---------- What the UI sees ---------- */

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct SignIn {
    waiting: bool,
    /// The account it is for. None when adding one.
    email: Option<String>,
    /// Why the last one did not work.
    error: Option<&'static str>,
    /// Google's page, while it waits for the person. It can be opened again.
    #[serde(skip)]
    page: Option<String>,
}

impl SignIn {
    /// Whether it is under way for this account already.
    fn is_for(&self, email: Option<&str>) -> bool {
        self.waiting && self.email.as_deref() == email
    }
}

struct View {
    status: &'static str,
    mails: Vec<Mail>,
}

enum Msg {
    /// Look now.
    Check,
    /// The sign-in or the client changed.
    Renewed,
    /// The person changed this in the mail window.
    Changed(Change),
}

struct Worker {
    tx: Sender<Msg>,
    /// Cleared when the account is removed, so a check still under way
    /// cannot bring its mail back.
    alive: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
    workers: HashMap<String, Worker>,
    views: HashMap<String, View>,
    /// For the mail window: each account's calls, apart from the checks.
    apis: HashMap<String, Arc<Mutex<desk::Real>>>,
    /// How many workers were started, to spread out their checks.
    started: u64,
    /// The user's own client has a secret here.
    has_secret: bool,
    sign_in: SignIn,
    /// Counts sign-ins, so a newer one or Cancel ends the one waiting.
    attempt: u64,
    /// New mails waiting to go out as one alert.
    outbox: Vec<Mail>,
}

#[derive(Default)]
pub struct Hub(Mutex<Inner>);

impl Hub {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Send the state to the UI. Called with the lock held, so two accounts
/// cannot publish out of order.
fn show(app: &AppHandle, inner: &Inner) {
    let status: HashMap<&String, &str> = inner.views.iter().map(|(k, v)| (k, v.status)).collect();
    let mut mails: Vec<&Mail> = inner.views.values().flat_map(|v| &v.mails).collect();
    mails.sort_by(|a, b| b.at_ms.total_cmp(&a.at_ms));
    publish(
        app,
        "mail://state",
        &json!({ "status": status, "mails": mails, "hasSecret": inner.has_secret, "builtIn": built_in().is_some(), "signIn": inner.sign_in }),
    );
}

/* ---------- One thread per account ---------- */

pub fn start(app: &AppHandle) {
    let hub = app.state::<Hub>();
    let mut inner = hub.lock();
    inner.has_secret = matches!(VAULT.get(CLIENT_SECRET), Ok(Some(_)));
    for account in settings::get(app).mail.accounts {
        spawn_worker(app, &mut inner, account.email);
    }
    show(app, &inner);
}

fn spawn_worker(app: &AppHandle, inner: &mut Inner, email: String) {
    let (tx, rx) = mpsc::channel();
    let alive = Arc::new(AtomicBool::new(true));
    let phase = (inner.started * SPREAD_MS) % POLL_MS;
    let delay = Duration::from_millis(inner.started.min(10) * 1500);
    inner.started += 1;
    inner.workers.insert(email.clone(), Worker { tx, alive: alive.clone() });
    inner.views.insert(email.clone(), View { status: "loading", mails: Vec::new() });
    let app = app.clone();
    crate::spawn("gmail", move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let Ok(http) = WebHttp::new() else { return };
        thread::sleep(delay);
        work(&app, Sync::new(Api::new(&email, client(&app), http, VAULT)), &rx, &alive, phase);
    });
}

fn work(
    app: &AppHandle,
    mut sync: Sync<WebHttp, Credentials>,
    rx: &mpsc::Receiver<Msg>,
    alive: &AtomicBool,
    phase: u64,
) {
    let clock = Instant::now();
    let mut last: Option<u64> = None;
    let mut fails = 0u32;
    let mut stopped = false;
    let mut status = "loading";
    loop {
        let mut force = last.is_none();
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(Msg::Check) => force |= !stopped,
            Ok(Msg::Renewed) => {
                sync.api.client = client(app);
                sync.api.reset();
                (stopped, force) = (false, true);
            }
            Ok(Msg::Changed(change)) => {
                if sync.change(&change) {
                    set_view(app, &sync.api.email, alive, status, sync.mails.clone());
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if !settings::enabled(app, |m| m.mail) {
            if last.is_some() {
                sync.forget();
                set_view(app, &sync.api.email, alive, "loading", Vec::new());
            }
            (last, status) = (None, "loading");
            continue;
        }
        let now = clock.elapsed().as_millis() as u64 + POLL_MS;
        let away = crate::island::is_hidden(app) || crate::sources::system::idle_ms() > QUIET_AFTER_MS;
        if !force && (stopped || !due(last.unwrap_or(0), now, phase, wait_ms(away, fails))) {
            continue;
        }
        last = Some(now);
        let result = sync.step();
        let (next, changed, fresh) = match result {
            Ok(step) => {
                (fails, stopped) = (0, false);
                ("ok", step.changed, step.fresh)
            }
            Err(fail) => {
                // Being offline costs Google nothing: keep the normal pace,
                // so mail is back soon after the network is.
                fails = if fail == Fail::Offline { 0 } else { fails + 1 };
                stopped = fail.stops();
                (fail.name(), false, Vec::new())
            }
        };
        if changed || next != status {
            status = next;
            set_view(app, &sync.api.email, alive, next, sync.mails.clone());
        }
        announce(app, alive, fresh);
    }
}

/// The time between checks.
fn wait_ms(away: bool, fails: u32) -> u64 {
    let base = if away { QUIET_POLL_MS } else { POLL_MS };
    (base << fails.min(6)).min(MAX_WAIT_MS).max(base)
}

/// Checks fall on a fixed grid, shifted per account, instead of "so long
/// after the last one". Otherwise a PC waking from sleep would leave every
/// account checking at the same moment from then on.
fn due(last: u64, now: u64, phase: u64, every: u64) -> bool {
    let slot = |t: u64| t.saturating_sub(phase) / every;
    slot(now) > slot(last)
}

fn set_view(app: &AppHandle, email: &str, alive: &AtomicBool, status: &'static str, mails: Vec<Mail>) {
    let hub = app.state::<Hub>();
    let mut inner = hub.lock();
    if !alive.load(Ordering::SeqCst) {
        return;
    }
    inner.views.insert(email.into(), View { status, mails });
    show(app, &inner);
}

/* ---------- Alerts ---------- */

fn announce(app: &AppHandle, alive: &AtomicBool, fresh: Vec<Mail>) {
    if fresh.is_empty() {
        return;
    }
    let mail = settings::get(app).mail;
    if quiet_now(&mail.quiet, local_minutes()) {
        return;
    }
    let hub = app.state::<Hub>();
    let mut inner = hub.lock();
    if !alive.load(Ordering::SeqCst) {
        return;
    }
    let first = inner.outbox.is_empty();
    inner.outbox.extend(to_announce(&mail.accounts, fresh));
    if !first || inner.outbox.is_empty() {
        return;
    }
    // Wait a moment for the other accounts, then send one alert.
    let app = app.clone();
    crate::spawn("gmail-alert", move || {
        thread::sleep(GATHER);
        let hub = app.state::<Hub>();
        let mails = std::mem::take(&mut hub.lock().outbox);
        if !mails.is_empty() {
            let _ = app.emit("mail://new", mails);
        }
    });
}

/// The new mails each account's setting lets through.
fn to_announce(accounts: &[MailAccount], fresh: Vec<Mail>) -> Vec<Mail> {
    let choice = |m: &Mail| accounts.iter().find(|a| a.email == m.account).map(|a| a.announce.as_str());
    fresh.into_iter().filter(|m| choice(m).is_some_and(|c| m.wanted(c))).collect()
}

/// Whether `now` (minutes after midnight) is inside the quiet hours.
fn quiet_now(quiet: &Quiet, now: u32) -> bool {
    let (Some(from), Some(to)) = (minutes(&quiet.from), minutes(&quiet.to)) else {
        return false;
    };
    quiet.on
        && if from <= to {
            (from..to).contains(&now)
        } else {
            now >= from || now < to
        }
}

/// "07:30" as minutes after midnight.
fn minutes(time: &str) -> Option<u32> {
    let (h, m) = time.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn local_minutes() -> u32 {
    let t = unsafe { GetLocalTime() };
    t.wHour as u32 * 60 + t.wMinute as u32
}

/* ---------- Accounts ---------- */

/// The Google client from `.env`, built in by build.rs while developing. The
/// UI only learns whether there is one.
#[cfg(debug_assertions)]
fn built_in() -> Option<Client> {
    read_built_in(option_env!("NOTCH_GOOGLE_CLIENT_ID"), option_env!("NOTCH_GOOGLE_CLIENT_SECRET"))
}

/// Release builds are shared, so they never hold one, not even when the
/// variables are set in the shell that builds them.
#[cfg(not(debug_assertions))]
fn built_in() -> Option<Client> {
    read_built_in(None, None)
}

fn read_built_in(id: Option<&str>, secret: Option<&str>) -> Option<Client> {
    let (id, secret) = (id.filter(|id| is_client_id(id))?, secret.filter(|s| !s.is_empty())?);
    Some(Client { id: id.into(), secret: Some(secret.into()) })
}

fn client(app: &AppHandle) -> Client {
    choose_client(settings::get(app).mail.client_id, VAULT.get(CLIENT_SECRET).ok().flatten(), built_in())
}

/// The user's own client wins over the built-in one. The ID and the secret
/// always come from the same one, even when that leaves no secret.
fn choose_client(own_id: String, own_secret: Option<String>, built_in: Option<Client>) -> Client {
    if own_id.is_empty() {
        built_in.unwrap_or_default()
    } else {
        Client { id: own_id, secret: own_secret }
    }
}

/// Keep the user's own Google client. The secret goes to Credential Manager
/// and never comes back to the UI. No ID goes back to the built-in client.
#[tauri::command(async)]
pub fn mail_set_client(app: AppHandle, id: String, secret: String) -> Result<(), &'static str> {
    let (id, secret) = (id.trim().to_string(), secret.trim().to_string());
    let back = id.is_empty() && built_in().is_some();
    if !back && !is_client_id(&id) {
        return Err("id");
    }
    let before = settings::get(&app).mail.client_id;
    if !back && !secret.is_empty() {
        VAULT.put(CLIENT_SECRET, &secret).map_err(|_| "vault")?;
    } else if before != id {
        // The old client's secret does not fit the new one.
        VAULT.delete(CLIENT_SECRET).map_err(|_| "vault")?;
    }
    settings::update(&app, |s| s.mail.client_id = id);
    let hub = app.state::<Hub>();
    let mut inner = hub.lock();
    inner.has_secret = matches!(VAULT.get(CLIENT_SECRET), Ok(Some(_)));
    inner.sign_in.error = None;
    inner.apis.clear();
    for w in inner.workers.values() {
        let _ = w.tx.send(Msg::Renewed);
    }
    show(&app, &inner);
    Ok(())
}

fn is_client_id(id: &str) -> bool {
    id.strip_suffix(".apps.googleusercontent.com")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

/// Add an account, or sign in to one again (`email`). Google's page opens in
/// the browser; the result shows up in `mail://state`. Asked again while it
/// waits, the same page opens once more, so either tab can finish it.
#[tauri::command(async)]
pub fn mail_sign_in(app: AppHandle, email: Option<String>) {
    let attempt = {
        let hub = app.state::<Hub>();
        let mut inner = hub.lock();
        if inner.sign_in.is_for(email.as_deref()) {
            if let Some(page) = inner.sign_in.page.clone() {
                crate::shelf::open_path(page);
            }
            return;
        }
        inner.attempt += 1;
        inner.sign_in = SignIn { waiting: true, email: email.clone(), ..Default::default() };
        show(&app, &inner);
        inner.attempt
    };
    crate::spawn("gmail-signin", move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let result = sign_in(&app, attempt, email.as_deref());
        let hub = app.state::<Hub>();
        let mut inner = hub.lock();
        // Cancelled, or replaced by a newer one that is still open.
        if inner.attempt == attempt {
            inner.sign_in = SignIn { email, error: result.err(), ..Default::default() };
            show(&app, &inner);
        }
    });
}

#[tauri::command(async)]
pub fn mail_sign_in_cancel(app: AppHandle) {
    let hub = app.state::<Hub>();
    let mut inner = hub.lock();
    inner.attempt += 1;
    inner.sign_in = SignIn::default();
    show(&app, &inner);
}

fn sign_in(app: &AppHandle, attempt: u64, hint: Option<&str>) -> Result<(), &'static str> {
    let client = client(app);
    if client.id.is_empty() {
        return Err("client");
    }
    let http = WebHttp::new().map_err(|_| "failed")?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| "failed")?;
    let port = listener.local_addr().map_err(|_| "failed")?.port();
    let redirect = format!("http://127.0.0.1:{port}");
    let (verifier, state) = oauth::random().zip(oauth::random()).ok_or("failed")?;
    let challenge = oauth::challenge(&verifier).ok_or("failed")?;
    let page = oauth::auth_url(&client.id, &redirect, &state, &challenge, hint, settings::get(app).calendar.on);
    let gone = || app.state::<Hub>().lock().attempt != attempt;
    let keep = |page: Option<String>| {
        let hub = app.state::<Hub>();
        let mut inner = hub.lock();
        if inner.attempt == attempt {
            inner.sign_in.page = page;
        }
    };
    keep(Some(page.clone()));
    crate::shelf::open_path(page);
    let code = oauth::wait_for_code(&listener, &state, SIGN_IN_LIMIT, gone)?;
    drop(listener);
    keep(None);
    let tokens = oauth::exchange(&http, &client, &code, &verifier, &redirect)?;
    let email = sync::read_address(&http, &tokens.access)?;
    if gone() {
        return Err("cancelled");
    }
    let grant = Grant { refresh: tokens.refresh.ok_or("failed")?, client: client.id };
    VAULT.put_grant(&email, &grant).map_err(|_| "vault")?;

    // The same account again renews its sign-in instead of adding a copy.
    settings::update(app, |s| add_account(&mut s.mail.accounts, &email));
    let hub = app.state::<Hub>();
    let mut inner = hub.lock();
    inner.apis.remove(&email);
    match inner.workers.get(&email) {
        Some(w) => {
            let _ = w.tx.send(Msg::Renewed);
        }
        None => spawn_worker(app, &mut inner, email),
    }
    calendar::look_again();
    Ok(())
}

fn add_account(accounts: &mut Vec<MailAccount>, email: &str) {
    if accounts.iter().any(|a| a.email == email) {
        return;
    }
    let free = COLORS.iter().find(|c| accounts.iter().all(|a| a.color != **c));
    let name: String = email.split('@').next().unwrap_or(email).chars().take(NAME_MAX).collect();
    accounts.push(MailAccount {
        email: email.into(),
        name,
        color: free.unwrap_or(&COLORS[accounts.len() % COLORS.len()]).to_string(),
        announce: "primary".into(),
    });
}

const NAME_MAX: usize = 20;

/// Change an account's name, color or which mail to announce.
#[tauri::command(async)]
pub fn mail_account_set(
    app: AppHandle,
    email: String,
    name: Option<String>,
    color: Option<String>,
    announce: Option<String>,
) {
    settings::update(&app, |s| {
        let Some(a) = s.mail.accounts.iter_mut().find(|a| a.email == email) else { return };
        if let Some(n) = name.map(|n| n.trim().chars().take(NAME_MAX).collect::<String>()).filter(|n| !n.is_empty()) {
            a.name = n;
        }
        if let Some(c) = color.filter(|c| COLORS.contains(&c.as_str())) {
            a.color = c;
        }
        if let Some(x) = announce.filter(|x| ANNOUNCE.contains(&x.as_str())) {
            a.announce = x;
        }
    });
}

/// Remove one account: forget its mail, delete its sign-in here and end it
/// at Google. False when Google could not be told (no connection).
#[tauri::command(async)]
pub fn mail_remove(app: AppHandle, email: String) -> Result<bool, &'static str> {
    let grant = VAULT.grant(&email).map_err(|_| "vault")?;
    VAULT.delete_grant(&email).map_err(|_| "vault")?;
    {
        let hub = app.state::<Hub>();
        let mut inner = hub.lock();
        if let Some(w) = inner.workers.remove(&email) {
            w.alive.store(false, Ordering::SeqCst);
        }
        inner.views.remove(&email);
        inner.apis.remove(&email);
        inner.outbox.retain(|m| m.account != email);
        settings::update(&app, |s| s.mail.accounts.retain(|a| a.email != email));
        show(&app, &inner);
    }
    calendar::look_again();
    let Some(grant) = grant else { return Ok(true) };
    Ok(WebHttp::new().is_ok_and(|http| oauth::revoke(&http, &grant.refresh)))
}

/// The latest inbox mails of all accounts.
pub fn inbox(app: &AppHandle) -> Vec<Mail> {
    app.state::<Hub>().lock().views.values().flat_map(|v| v.mails.clone()).collect()
}

/// Every account was looked at, or could not be.
pub fn is_loaded(app: &AppHandle) -> bool {
    app.state::<Hub>().lock().views.values().all(|v| v.status != "loading")
}

/// Look for new mail now (the Mail tab was opened).
#[tauri::command(async)]
pub fn mail_check(app: AppHandle) {
    for w in app.state::<Hub>().lock().workers.values() {
        let _ = w.tx.send(Msg::Check);
    }
}

/// Open a mail in Gmail, in the browser, in the right account. The address
/// is built here, from a known account and a checked id, not by the page.
#[tauri::command(async)]
pub fn mail_open(app: AppHandle, email: String, id: String) {
    if app.state::<Hub>().lock().views.contains_key(&email) && sync::is_id(&id) {
        crate::shelf::open_path(gmail_url(&email, &id));
    }
}

fn gmail_url(email: &str, id: &str) -> String {
    format!("https://mail.google.com/mail/?authuser={}#all/{id}", oauth::encode(email))
}

/// The Google pages the setup steps point to.
#[tauri::command(async)]
pub fn mail_help(page: String) {
    let url = match page.as_str() {
        "project" => "https://console.cloud.google.com/projectcreate",
        "api" => "https://console.cloud.google.com/apis/library/gmail.googleapis.com",
        "calendar-api" => "https://console.cloud.google.com/apis/library/calendar-json.googleapis.com",
        "consent" => "https://console.cloud.google.com/auth/overview",
        "publish" => "https://console.cloud.google.com/auth/audience",
        "client" => "https://console.cloud.google.com/auth/clients",
        "permissions" => "https://myaccount.google.com/connections",
        _ => return,
    };
    crate::shelf::open_path(url.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet(from: &str, to: &str) -> Quiet {
        Quiet { on: true, from: from.into(), to: to.into() }
    }

    #[test]
    fn a_sign_in_is_for_one_account() {
        let one = SignIn { waiting: true, email: Some("a@x.com".into()), page: Some("https://secret".into()), ..Default::default() };
        assert!(one.is_for(Some("a@x.com")) && !one.is_for(Some("b@x.com")) && !one.is_for(None));
        let adding = SignIn { waiting: true, ..Default::default() };
        assert!(adding.is_for(None) && !adding.is_for(Some("a@x.com")));
        assert!(!SignIn { email: Some("a@x.com".into()), ..Default::default() }.is_for(Some("a@x.com")));
        // The page's address stays in Rust.
        assert_eq!(json!(one), json!({ "waiting": true, "email": "a@x.com", "error": null }));
    }

    #[test]
    fn quiet_hours() {
        let at = |h: u32, m: u32| h * 60 + m;
        let night = quiet("22:00", "07:00");
        assert!(quiet_now(&night, at(22, 0)) && quiet_now(&night, at(0, 0)) && quiet_now(&night, at(6, 59)));
        assert!(!quiet_now(&night, at(7, 0)) && !quiet_now(&night, at(21, 59)));
        let day = quiet("09:00", "17:30");
        assert!(quiet_now(&day, at(12, 0)) && !quiet_now(&day, at(17, 30)) && !quiet_now(&day, at(3, 0)));
        // The same time twice is no time at all, and nonsense is ignored.
        assert!(!quiet_now(&quiet("08:00", "08:00"), at(8, 0)));
        assert!(!quiet_now(&quiet("25:00", "x"), at(1, 0)));
        assert!(!quiet_now(&Quiet { on: false, ..night }, at(23, 0)));
        assert!(local_minutes() < 24 * 60);
    }

    #[test]
    fn checks_take_turns_even_after_sleep() {
        // Three accounts all checked at the same moment, as after a sleep.
        let woke = 10 * 3_600_000 + 4_000;
        let next = |phase: u64| (woke..).step_by(500).find(|t| due(woke, *t, phase, POLL_MS)).unwrap();
        let times = [next(0), next(SPREAD_MS), next(2 * SPREAD_MS)];
        for (i, a) in times.iter().enumerate() {
            assert!(a - woke <= POLL_MS);
            for b in &times[i + 1..] {
                assert!(a.abs_diff(*b) >= 5_000);
            }
        }
    }

    #[test]
    fn slower_when_away_and_when_gmail_is_busy() {
        assert_eq!(wait_ms(false, 0), 30_000);
        assert_eq!(wait_ms(true, 0), 120_000);
        assert_eq!(wait_ms(false, 2), 120_000);
        assert_eq!(wait_ms(false, 60), MAX_WAIT_MS);
    }

    #[test]
    fn accounts_are_added_once_and_kept_apart() {
        let mut list = Vec::new();
        add_account(&mut list, "priya@example.com");
        add_account(&mut list, "work@example.com");
        list[0].name = "Personal".into();
        // Signing in again keeps its name and adds nothing.
        add_account(&mut list, "priya@example.com");
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].name.as_str(), list[1].name.as_str()), ("Personal", "work"));
        assert_ne!(list[0].color, list[1].color);
        for i in 0..8 {
            add_account(&mut list, &format!("{i}@example.com"));
        }
        assert!(list.iter().all(|a| COLORS.contains(&a.color.as_str())));
    }

    #[test]
    fn own_client_wins_and_is_never_mixed_with_the_built_in_one() {
        const ID: &str = "1-built.apps.googleusercontent.com";
        let built = || read_built_in(Some(ID), Some("built-secret"));
        let pick = |id: &str, secret: Option<&str>, built: Option<Client>| {
            let c = choose_client(id.into(), secret.map(Into::into), built);
            (c.id, c.secret)
        };
        let some = |s: &str| Some(s.to_string());
        assert!(pick("own", Some("own-secret"), built()) == ("own".into(), some("own-secret")));
        assert!(pick("own", None, built()) == ("own".into(), None));
        assert!(pick("", None, built()) == (ID.into(), some("built-secret")));
        // A secret left behind without its ID is not used.
        assert!(pick("", Some("own-secret"), built()) == (ID.into(), some("built-secret")));
        // Built without `.env`: only the user's own.
        assert!(pick("own", Some("own-secret"), None) == ("own".into(), some("own-secret")));
        assert!(pick("", None, None).0.is_empty());
        // Half a client, or something else in its place, is none.
        assert!(read_built_in(None, None).is_none());
        assert!(read_built_in(Some(ID), None).is_none() && read_built_in(Some(ID), Some("")).is_none());
        assert!(read_built_in(None, Some("s")).is_none() && read_built_in(Some("me@gmail.com"), Some("s")).is_none());
    }

    /// Settings are sent to the UI: they must read an older file without
    /// mail in it, and hold nothing secret.
    #[test]
    fn saved_settings() {
        let old: settings::Settings = serde_json::from_str(r#"{"modules":{"timer":false}}"#).unwrap();
        assert!(old.modules.mail && !old.modules.timer && old.mail.accounts.is_empty());
        let mut now = old;
        now.mail.client_id = "1-a.apps.googleusercontent.com".into();
        add_account(&mut now.mail.accounts, "a@x.com");
        let text = serde_json::to_string(&now).unwrap();
        assert!(!text.to_lowercase().contains("secret") && !text.contains("token"));
        let back: settings::Settings = serde_json::from_str(&text).unwrap();
        assert!(back.mail == now.mail);
    }

    #[test]
    fn addresses_and_client_ids() {
        assert_eq!(gmail_url("a+b@x.com", "18f"), "https://mail.google.com/mail/?authuser=a%2Bb%40x.com#all/18f");
        assert!(is_client_id("123-ab.apps.googleusercontent.com"));
        assert!(!is_client_id("me@gmail.com") && !is_client_id(".apps.googleusercontent.com"));
        assert!(!is_client_id("a&scope=x.apps.googleusercontent.com"));
    }
}
