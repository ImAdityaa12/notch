//! One account's mail: the latest inbox mails, kept up to date from Gmail's
//! list of changes (history.list). Everything here stays in memory.

use std::{
    collections::{BTreeSet, HashSet},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use serde_json::Value;

use super::{
    api::{api_error, Api, API},
    body,
    http::Http,
    oauth,
    vault::Vault,
    Fail,
};

/// How many inbox mails are kept per account.
pub const KEEP: usize = 50;
/// A new mail dated longer ago than this was moved in from elsewhere, not
/// just received: listed, not announced.
const FRESH_MS: f64 = 2.0 * 24.0 * 3600.0 * 1000.0;

/// What the UI gets to know about a mail. Sender and subject are plain text
/// from a stranger: cleaned here, and never rendered as HTML.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Mail {
    pub account: String,
    pub id: String,
    /// The conversation it is in.
    pub thread: String,
    /// The sender's name, or the address when there is none.
    pub from: String,
    pub address: String,
    /// The first names it was sent to, for the Sent folder.
    pub to: String,
    pub subject: String,
    /// Gmail's own first line of the text.
    pub snippet: String,
    pub at_ms: f64,
    pub unread: bool,
    pub starred: bool,
    /// Very likely has files with it.
    pub files: bool,
    /// A newsletter or the like: it says how to unsubscribe.
    #[serde(skip)]
    pub bulk: bool,
    #[serde(skip)]
    pub labels: BTreeSet<String>,
}

impl Mail {
    pub fn has(&self, label: &str) -> bool {
        self.labels.contains(label)
    }

    fn put(&mut self, label: &str, on: bool) {
        if on {
            self.labels.insert(label.into());
        } else {
            self.labels.remove(label);
        }
        self.unread = self.has("UNREAD");
        self.starred = self.has("STARRED");
    }

    /// From a person or a company that means this reader, not everyone: not in
    /// one of Gmail's tabs for adverts, social networks and forums.
    pub fn is_personal(&self) -> bool {
        !["CATEGORY_PROMOTIONS", "CATEGORY_SOCIAL", "CATEGORY_FORUMS", "SPAM", "TRASH", "DRAFT"].iter().any(|l| self.has(l))
    }

    /// Whether to announce it, for the account's choice in settings.
    pub fn wanted(&self, announce: &str) -> bool {
        match announce {
            "none" => false,
            "all" => true,
            "important" => self.has("IMPORTANT"),
            // Gmail's Primary tab. Accounts without tabs have no categories.
            _ => self.has("CATEGORY_PERSONAL") || !self.labels.iter().any(|l| l.starts_with("CATEGORY_")),
        }
    }
}

pub struct Step {
    pub changed: bool,
    /// New mails to announce, oldest first.
    pub fresh: Vec<Mail>,
}

pub struct Sync<H, V> {
    pub api: Api<H, V>,
    pub mails: Vec<Mail>,
    /// How far into Gmail's list of changes this account is.
    position: Option<String>,
    /// There are older mails in the inbox than the ones kept.
    more: bool,
    announced: HashSet<String>,
}

impl<H: Http, V: Vault> Sync<H, V> {
    pub fn new(api: Api<H, V>) -> Self {
        Self { api, mails: Vec::new(), position: None, more: false, announced: HashSet::new() }
    }

    /// Forget the mail (the module was switched off). What was announced is
    /// kept, so nothing is announced again.
    pub fn forget(&mut self) {
        self.mails.clear();
        self.api.reset();
        self.position = None;
    }

    /// The person changed this in Notch, and Gmail has agreed. It shows at once
    /// instead of at the next check, which then finds nothing new in it.
    pub fn change(&mut self, change: &Change) -> bool {
        let before = self.mails.clone();
        for m in self.mails.iter_mut().filter(|m| change.threads.contains(&m.thread) || change.ids.contains(&m.id)) {
            for (label, on) in &change.labels {
                m.put(label, *on);
            }
        }
        self.tidy();
        self.mails != before
    }

    /// Check once. A failure changes nothing, so the next check picks up
    /// from the same place.
    pub fn step(&mut self) -> Result<Step, Fail> {
        let Some(from) = self.position.clone() else {
            return self.load();
        };
        match self.changes(&from)? {
            Some(changes) => self.apply(changes),
            // Too old for Gmail: start over, without announcing old mail.
            None => self.load(),
        }
    }

    fn load(&mut self) -> Result<Step, Fail> {
        // The position is read before the list, so a mail that arrives in
        // between shows up as a change instead of being missed.
        let position = self
            .api
            .get("/profile")?
            .and_then(|p| p["historyId"].as_str().filter(|h| is_number(h)).map(String::from))
            .ok_or(Fail::Busy)?;
        self.refill()?;
        self.position = Some(position);
        Ok(Step { changed: true, fresh: Vec::new() })
    }

    /// Read the latest inbox mails again.
    fn refill(&mut self) -> Result<(), Fail> {
        let list = self.api.get(&format!("/messages?labelIds=INBOX&maxResults={KEEP}"))?.ok_or(Fail::Busy)?;
        let ids: Vec<String> = list["messages"].as_array().into_iter().flatten().filter_map(id_of).collect();
        let mails = fetch(&mut self.api, &ids)?;
        self.more = list["nextPageToken"].is_string();
        self.mails = mails;
        self.tidy();
        Ok(())
    }

    /// Everything since `from`, or None when Gmail no longer knows it.
    fn changes(&mut self, from: &str) -> Result<Option<Changes>, Fail> {
        let mut changes = Changes { next: from.into(), ..Default::default() };
        let mut page: Option<String> = None;
        // More pages than this is quicker to load again.
        for _ in 0..10 {
            let mut path = format!("/history?startHistoryId={from}&maxResults=500");
            if let Some(token) = &page {
                path.push_str(&format!("&pageToken={}", oauth::encode(token)));
            }
            let Some(body) = self.api.get(&path)? else { return Ok(None) };
            changes.read(&body);
            page = body["nextPageToken"].as_str().map(String::from);
            if page.is_none() {
                return Ok(Some(changes));
            }
        }
        Ok(None)
    }

    fn apply(&mut self, changes: Changes) -> Result<Step, Fail> {
        let known: HashSet<&str> = self.mails.iter().map(|m| m.id.as_str()).collect();
        let mut wanted: Vec<String> = changes
            .added
            .iter()
            .map(|(id, inbox)| (id, *inbox))
            .chain(changes.labels.iter().map(|l| (&l.id, l.on && l.labels.iter().any(|x| x == "INBOX"))))
            .filter(|(id, inbox)| *inbox && !known.contains(id.as_str()) && !changes.deleted.contains(*id))
            .map(|(id, _)| id.clone())
            .collect();
        let mut once = HashSet::new();
        wanted.retain(|id| once.insert(id.clone()));
        if wanted.len() > KEEP {
            wanted.drain(..wanted.len() - KEEP);
        }
        // Fetch first and change things after, so a lost connection halfway
        // leaves everything as it was.
        let fetched = fetch(&mut self.api, &wanted)?;

        let before = self.mails.clone();
        for change in &changes.labels {
            if let Some(m) = self.mails.iter_mut().find(|m| m.id == change.id) {
                for label in &change.labels {
                    m.put(label, change.on);
                }
            }
        }
        self.mails.retain(|m| !changes.deleted.contains(&m.id));
        self.mails.extend(fetched);

        let now = now_ms();
        let mut fresh = Vec::new();
        for (id, _) in &changes.added {
            let Some(m) = self.mails.iter().find(|m| &m.id == id) else { continue };
            if m.unread && m.has("INBOX") && now - m.at_ms < FRESH_MS && self.announced.insert(id.clone()) {
                fresh.push(m.clone());
            }
        }
        self.tidy();
        self.position = Some(changes.next);
        // Much of the list was archived or deleted: show older mails too.
        // If that fails now, the next change tries again.
        if self.more && self.mails.len() < KEEP / 2 {
            let _ = self.refill();
        }
        Ok(Step { changed: self.mails != before, fresh })
    }

    fn tidy(&mut self) {
        self.mails.retain(|m| m.has("INBOX"));
        self.mails.sort_by(|a, b| b.at_ms.total_cmp(&a.at_ms));
        self.more |= self.mails.len() > KEEP;
        self.mails.truncate(KEEP);
    }
}

/// A change to some mails: labels that go on or off.
#[derive(Clone, Default, Debug)]
pub struct Change {
    /// Whole conversations.
    pub threads: Vec<String>,
    /// Single mails.
    pub ids: Vec<String>,
    pub labels: Vec<(&'static str, bool)>,
}

/// These mails' labels, sender and subject, without the ones that are gone.
pub fn fetch<H: Http, V: Vault>(api: &mut Api<H, V>, ids: &[String]) -> Result<Vec<Mail>, Fail> {
    let paths: Vec<String> = ids
        .iter()
        .map(|id| {
            format!("/messages/{id}?format=metadata&metadataHeaders=From&metadataHeaders=To&metadataHeaders=Subject&metadataHeaders=List-Unsubscribe&fields=id,threadId,labelIds,snippet,internalDate,payload(mimeType,headers)")
        })
        .collect();
    let email = api.email.clone();
    Ok(api.get_many(&paths)?.iter().flatten().filter_map(|b| read_mail(&email, b)).collect())
}

/// The address a new sign-in belongs to.
pub fn read_address(http: &impl Http, access: &str) -> Result<String, &'static str> {
    let r = http.get(&format!("{API}/profile"), access).map_err(|_| "offline")?;
    if r.status != 200 {
        return Err(match api_error(r.status, &r.body) {
            Fail::Api => "api",
            Fail::Blocked => "blocked",
            _ => "failed",
        });
    }
    serde_json::from_str::<Value>(&r.body)
        .ok()
        .and_then(|v| v["emailAddress"].as_str().map(|e| e.trim().to_lowercase()))
        .filter(|e| e.contains('@') && e.len() < 255)
        .ok_or("failed")
}

/* ---------- Reading Gmail's answers ---------- */

#[derive(Default)]
struct Changes {
    /// The position after them.
    next: String,
    /// Mails that are new, oldest first, and whether they may be in the inbox.
    added: Vec<(String, bool)>,
    labels: Vec<Labels>,
    deleted: HashSet<String>,
}

struct Labels {
    id: String,
    on: bool,
    labels: Vec<String>,
}

impl Changes {
    fn read(&mut self, page: &Value) {
        for record in page["history"].as_array().into_iter().flatten() {
            let list = |name: &str| record[name].as_array().cloned().unwrap_or_default();
            for a in list("messagesAdded") {
                let Some(id) = id_of(&a["message"]) else { continue };
                let labels = strings(&a["message"]["labelIds"]);
                // No labels given: look at the mail itself.
                let inbox = labels.is_empty() || labels.iter().any(|l| l == "INBOX");
                self.added.push((id, inbox));
            }
            for (name, on) in [("labelsAdded", true), ("labelsRemoved", false)] {
                for l in list(name) {
                    let Some(id) = id_of(&l["message"]) else { continue };
                    self.labels.push(Labels { id, on, labels: strings(&l["labelIds"]) });
                }
            }
            for d in list("messagesDeleted") {
                self.deleted.extend(id_of(&d["message"]));
            }
        }
        if let Some(next) = page["historyId"].as_str().filter(|h| is_number(h)) {
            self.next = next.into();
        }
    }
}

/// A header of a mail, or "".
pub fn header<'a>(payload: &'a Value, name: &str) -> &'a str {
    payload["headers"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|h| h["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name)))
        .and_then(|h| h["value"].as_str())
        .unwrap_or_default()
}

pub fn read_mail(account: &str, v: &Value) -> Option<Mail> {
    let payload = &v["payload"];
    let labels: BTreeSet<String> = strings(&v["labelIds"]).into_iter().collect();
    let (from, address) = read_sender(header(payload, "From"));
    let to: Vec<String> = read_people(header(payload, "To")).into_iter().take(3).map(|(name, _)| name).collect();
    let id = id_of(v)?;
    Some(Mail {
        account: account.into(),
        thread: v["threadId"].as_str().filter(|t| is_id(t)).unwrap_or(&id).into(),
        id,
        from,
        address,
        to: to.join(", "),
        subject: plain(header(payload, "Subject"), 200),
        snippet: plain(&body::unescape(v["snippet"].as_str().unwrap_or_default()), 200),
        at_ms: v["internalDate"].as_str().and_then(|d| d.parse().ok()).unwrap_or(0.0),
        unread: labels.contains("UNREAD"),
        starred: labels.contains("STARRED"),
        files: payload["mimeType"].as_str() == Some("multipart/mixed"),
        bulk: !header(payload, "List-Unsubscribe").is_empty(),
        labels,
    })
}

/// `"Priya Shah" <priya@example.com>` as a name and an address.
pub fn read_sender(header: &str) -> (String, String) {
    let (name, address) = match header.rsplit_once('<') {
        Some((name, rest)) => (name, rest.split('>').next().unwrap_or_default()),
        None => ("", header),
    };
    let address = plain(address, 254);
    let name = name.trim();
    let name = name.strip_prefix('"').and_then(|n| n.strip_suffix('"')).unwrap_or(name);
    let name = plain(&name.replace("\\\"", "\"").replace("\\\\", "\\"), 100);
    (if name.is_empty() { address.clone() } else { name }, address)
}

/// Everyone in a To or Cc header. A comma can be inside a quoted name.
pub fn read_people(header: &str) -> Vec<(String, String)> {
    let mut all = Vec::new();
    let (mut one, mut quoted, mut escaped) = (String::new(), false, false);
    for c in header.chars().chain([',']) {
        if c == ',' && !quoted {
            let (name, address) = read_sender(&one);
            if address.contains('@') {
                all.push((name, address));
            }
            one.clear();
            continue;
        }
        if c == '"' && !escaped {
            quoted = !quoted;
        }
        escaped = c == '\\' && !escaped;
        one.push(c);
    }
    all
}

/// One line of text. Drops control characters, and the invisible ones that
/// reverse or hide text, which are used to disguise who a mail is from.
pub fn plain(s: &str, max: usize) -> String {
    let kept: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !is_invisible(*c))
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// Turns text around or takes up no room.
pub fn is_invisible(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// A mail's id. Gmail's are hexadecimal; anything else is not used, since
/// ids go into addresses.
pub fn id_of(v: &Value) -> Option<String> {
    v["id"].as_str().filter(|id| is_id(id)).map(String::from)
}

pub fn is_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect()
}

fn now_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

    use serde_json::json;

    use super::{
        super::{
            http::{Offline, Response},
            oauth::Client,
            vault::Grant,
        },
        *,
    };

    /// A pretend Gmail account behind a pretend network.
    #[derive(Default)]
    struct Gmail {
        inbox: Vec<Value>,
        history: Vec<Value>,
        position: u64,
        /// Positions older than this are gone.
        oldest: u64,
        offline: bool,
        /// Fail every mail fetch, as a connection lost halfway.
        broken_fetch: bool,
        /// What the token page answers instead of a token.
        token_error: Option<(u16, &'static str)>,
        /// Refuse this many calls with 401 first.
        expired: u32,
        renewed: u32,
        calls: Vec<String>,
    }

    impl Gmail {
        fn mail(id: &str, labels: &[&str]) -> Value {
            json!({
                "id": id, "labelIds": labels, "internalDate": format!("{}", now_ms() as u64),
                "payload": {"headers": [
                    {"name": "From", "value": "\"Priya Shah\" <priya@example.com>"},
                    {"name": "Subject", "value": format!("Subject {id}")},
                ]}
            })
        }

        fn receive(&mut self, id: &str, labels: &[&str]) {
            self.inbox.push(Self::mail(id, labels));
            self.position += 1;
            self.history.push(json!({
                "id": format!("{}", self.position),
                "messagesAdded": [{"message": {"id": id, "labelIds": labels}}]
            }));
        }

        fn label(&mut self, id: &str, label: &str, on: bool) {
            self.position += 1;
            let mut record = json!({"id": format!("{}", self.position)});
            record[if on { "labelsAdded" } else { "labelsRemoved" }] =
                json!([{"message": {"id": id}, "labelIds": [label]}]);
            self.history.push(record);
            let mail = self.inbox.iter_mut().find(|m| m["id"] == id).unwrap();
            let labels = mail["labelIds"].as_array_mut().unwrap();
            labels.retain(|l| l != label);
            if on {
                labels.push(json!(label));
            }
        }
    }

    #[derive(Clone, Default)]
    struct Net(Rc<RefCell<Gmail>>);

    impl Http for Net {
        fn get(&self, url: &str, bearer: &str) -> Result<Response, Offline> {
            let mut g = self.0.borrow_mut();
            assert!(bearer.starts_with("access-"));
            if g.offline {
                return Err(Offline);
            }
            let path = url.strip_prefix(API).unwrap().to_string();
            g.calls.push(path.clone());
            if g.expired > 0 {
                g.expired -= 1;
                return Ok(Response { status: 401, body: "{}".into() });
            }
            let answer = if path == "/profile" {
                json!({"emailAddress": "Me@Example.com", "historyId": format!("{}", g.position)})
            } else if path.starts_with("/messages?") {
                let ids: Vec<Value> = g
                    .inbox
                    .iter()
                    .rev()
                    .filter(|m| m["labelIds"].as_array().unwrap().contains(&json!("INBOX")))
                    .take(KEEP)
                    .map(|m| json!({"id": m["id"]}))
                    .collect();
                json!({"messages": ids})
            } else if let Some(rest) = path.strip_prefix("/messages/") {
                if g.broken_fetch {
                    return Err(Offline);
                }
                let id = rest.split('?').next().unwrap();
                match g.inbox.iter().find(|m| m["id"] == id) {
                    Some(m) => m.clone(),
                    None => return Ok(Response { status: 404, body: "{}".into() }),
                }
            } else {
                let from: u64 = path.strip_prefix("/history?startHistoryId=").unwrap().split('&').next().unwrap().parse().unwrap();
                if from < g.oldest {
                    return Ok(Response { status: 404, body: "{}".into() });
                }
                let new: Vec<&Value> = g
                    .history
                    .iter()
                    .filter(|h| h["id"].as_str().unwrap().parse::<u64>().unwrap() > from)
                    .collect();
                json!({"history": new, "historyId": format!("{}", g.position)})
            };
            Ok(Response { status: 200, body: answer.to_string() })
        }

        fn post(&self, _: &str, form: &str) -> Result<Response, Offline> {
            let mut g = self.0.borrow_mut();
            if g.offline {
                return Err(Offline);
            }
            assert!(form.contains("grant_type=refresh_token"));
            if let Some((status, error)) = g.token_error {
                return Ok(Response { status, body: json!({"error": error}).to_string() });
            }
            g.renewed += 1;
            let body = json!({"access_token": format!("access-{}", g.renewed), "expires_in": 3600});
            Ok(Response { status: 200, body: body.to_string() })
        }

        fn post_as(&self, _: &str, _: &str, _: &str, _: &str, _: Duration) -> Result<Response, Offline> {
            unreachable!("checking for mail changes nothing")
        }
    }

    #[derive(Clone, Default)]
    struct Memory(Rc<RefCell<HashMap<String, String>>>);

    impl Vault for Memory {
        fn get(&self, key: &str) -> Result<Option<String>, ()> {
            Ok(self.0.borrow().get(key).cloned())
        }
        fn put(&self, key: &str, value: &str) -> Result<(), ()> {
            self.0.borrow_mut().insert(key.into(), value.into());
            Ok(())
        }
        fn delete(&self, key: &str) -> Result<(), ()> {
            self.0.borrow_mut().remove(key);
            Ok(())
        }
    }

    fn account(email: &str) -> (Sync<Net, Memory>, Net) {
        let (net, vault) = (Net::default(), Memory::default());
        net.0.borrow_mut().position = 100;
        vault.put_grant(email, &Grant { refresh: "r".into(), client: "c".into() }).unwrap();
        let client = Client { id: "c".into(), secret: None };
        (Sync::new(Api::new(email, client, net.clone(), vault)), net)
    }

    fn ids(mails: &[Mail]) -> Vec<&str> {
        mails.iter().map(|m| m.id.as_str()).collect()
    }

    const NEW: &[&str] = &["INBOX", "UNREAD"];

    #[test]
    fn first_load_is_quiet_then_new_mail_is_announced_once() {
        let (mut s, net) = account("a@x.com");
        net.0.borrow_mut().receive("a1", NEW);
        let step = s.step().unwrap();
        assert!(step.fresh.is_empty() && step.changed);
        assert_eq!(ids(&s.mails), ["a1"]);
        assert_eq!((s.mails[0].from.as_str(), s.mails[0].address.as_str()), ("Priya Shah", "priya@example.com"));

        net.0.borrow_mut().receive("a2", NEW);
        assert_eq!(ids(&s.step().unwrap().fresh), ["a2"]);
        let quiet = s.step().unwrap();
        assert!(quiet.fresh.is_empty() && !quiet.changed);
    }

    #[test]
    fn mail_that_arrives_during_the_load_is_not_missed() {
        let (mut s, net) = account("a@x.com");
        s.step().unwrap();
        // Already in the list, and still in the changes after the position.
        let from = s.position.clone();
        net.0.borrow_mut().receive("a1", NEW);
        s.refill().unwrap();
        s.position = from;
        assert_eq!(ids(&s.step().unwrap().fresh), ["a1"]);
        assert_eq!(ids(&s.mails), ["a1"]);
    }

    #[test]
    fn a_connection_lost_halfway_neither_loses_nor_repeats() {
        let (mut s, net) = account("a@x.com");
        s.step().unwrap();
        net.0.borrow_mut().receive("a1", NEW);
        net.0.borrow_mut().broken_fetch = true;
        assert!(s.step().err() == Some(Fail::Offline));
        net.0.borrow_mut().broken_fetch = false;
        assert_eq!(ids(&s.step().unwrap().fresh), ["a1"]);
        assert!(s.step().unwrap().fresh.is_empty());
    }

    #[test]
    fn a_position_too_old_loads_again_without_announcing() {
        let (mut s, net) = account("a@x.com");
        s.step().unwrap();
        {
            let mut g = net.0.borrow_mut();
            g.receive("a1", NEW);
            g.oldest = 1000;
            g.position = 2000;
        }
        let step = s.step().unwrap();
        assert!(step.fresh.is_empty());
        assert_eq!(ids(&s.mails), ["a1"]);
        assert_eq!(s.position.as_deref(), Some("2000"));
        // And it carries on from there.
        net.0.borrow_mut().receive("a2", NEW);
        assert_eq!(ids(&s.step().unwrap().fresh), ["a2"]);
    }

    #[test]
    fn changes_made_elsewhere_show_up() {
        let (mut s, net) = account("a@x.com");
        net.0.borrow_mut().receive("a1", NEW);
        net.0.borrow_mut().receive("a2", NEW);
        s.step().unwrap();
        net.0.borrow_mut().label("a1", "UNREAD", false);
        assert!(s.step().unwrap().changed);
        assert!(!s.mails.iter().find(|m| m.id == "a1").unwrap().unread);
        // Archived, then brought back: listed again, not announced.
        net.0.borrow_mut().label("a2", "INBOX", false);
        s.step().unwrap();
        assert_eq!(ids(&s.mails), ["a1"]);
        net.0.borrow_mut().label("a2", "INBOX", true);
        assert!(s.step().unwrap().fresh.is_empty());
        assert_eq!(s.mails.len(), 2);
    }

    #[test]
    fn sent_drafts_deleted_and_read_mail_is_not_announced() {
        let (mut s, net) = account("a@x.com");
        s.step().unwrap();
        {
            let mut g = net.0.borrow_mut();
            g.receive("b1", &["SENT"]);
            g.receive("b2", &["DRAFT"]);
            g.receive("b3", &["INBOX"]);
            g.receive("b4", NEW);
            g.inbox.retain(|m| m["id"] != "b4"); // deleted before we looked
            g.calls.clear();
        }
        assert!(s.step().unwrap().fresh.is_empty());
        assert_eq!(ids(&s.mails), ["b3"]);
        // Sent mail and drafts are not even asked for.
        assert_eq!(net.0.borrow().calls.iter().filter(|c| c.starts_with("/messages/")).count(), 2);
    }

    #[test]
    fn history_over_several_pages() {
        let mut c = Changes::default();
        c.read(&json!({"history": [{"id": "1", "messagesAdded": [{"message": {"id": "a1"}}]}], "nextPageToken": "p", "historyId": "9"}));
        c.read(&json!({"history": [
            {"id": "2", "messagesDeleted": [{"message": {"id": "a1"}}]},
            {"id": "3", "labelsAdded": [{"message": {"id": "a2"}, "labelIds": ["INBOX"]}]},
            {"id": "4", "messagesAdded": [{"message": {"id": "../evil"}}, {}]},
        ], "historyId": "10"}));
        assert_eq!(c.added, [("a1".to_string(), true)]);
        assert!(c.deleted.contains("a1"));
        assert_eq!(c.labels.len(), 1);
        assert_eq!(c.next, "10");
        // No changes at all: Gmail leaves the list out.
        c.read(&json!({"historyId": "11"}));
        assert_eq!(c.next, "11");
    }

    #[test]
    fn one_account_failing_leaves_the_other_working() {
        let (mut a, net_a) = account("a@x.com");
        let (mut b, net_b) = account("b@x.com");
        a.step().unwrap();
        b.step().unwrap();
        // a's password was changed: Google ends its sign-in.
        {
            let mut g = net_a.0.borrow_mut();
            g.expired = 1;
            g.token_error = Some((400, "invalid_grant"));
        }
        net_b.0.borrow_mut().receive("b1", NEW);
        assert!(a.step().err() == Some(Fail::SignIn));
        assert_eq!(ids(&b.step().unwrap().fresh), ["b1"]);
        // Signed in again: it carries on where it was.
        net_a.0.borrow_mut().token_error = None;
        net_a.0.borrow_mut().receive("a1", NEW);
        a.api.reset();
        assert_eq!(ids(&a.step().unwrap().fresh), ["a1"]);
    }

    #[test]
    fn tokens_are_renewed_and_tied_to_the_client() {
        let (mut s, net) = account("a@x.com");
        s.step().unwrap();
        s.step().unwrap();
        assert_eq!(net.0.borrow().renewed, 1);
        // Refused early: one new token, no failure.
        net.0.borrow_mut().expired = 1;
        s.step().unwrap();
        assert_eq!(net.0.borrow().renewed, 2);
        // Refused again and again: sign in again.
        net.0.borrow_mut().expired = 9;
        assert!(s.step().err() == Some(Fail::SignIn));
        net.0.borrow_mut().expired = 0;
        s.api.client.id = "other".into();
        s.api.reset();
        assert!(s.step().err() == Some(Fail::SignIn));
        s.api.client.id = String::new();
        assert!(s.step().err() == Some(Fail::Client));
    }

    #[test]
    fn offline_keeps_what_was_loaded() {
        let (mut s, net) = account("a@x.com");
        net.0.borrow_mut().receive("a1", NEW);
        s.step().unwrap();
        net.0.borrow_mut().offline = true;
        assert!(s.step().err() == Some(Fail::Offline));
        assert_eq!(s.mails.len(), 1);
    }

    #[test]
    fn senders_and_subjects_become_plain_text() {
        assert_eq!(read_sender("a@b.com"), ("a@b.com".into(), "a@b.com".into()));
        assert_eq!(read_sender("<a@b.com>"), ("a@b.com".into(), "a@b.com".into()));
        assert_eq!(read_sender(r#""Shah, \"Pri\"" <p@b.com>"#), (r#"Shah, "Pri""#.into(), "p@b.com".into()));
        assert_eq!(plain("a\r\n\tb\u{202E}c\u{200B}  d", 99), "a bc d");
        assert_eq!(plain("abcdef", 3), "abc");
        // Markup is only text here, and stays that way in the UI.
        assert_eq!(plain("<b>hi</b>", 99), "<b>hi</b>");
    }

    #[test]
    fn everyone_a_mail_went_to() {
        let all = read_people(r#""Shah, Priya" <priya@x.com>, me@x.com, Jonas <j@x.com>, undisclosed-recipients:;"#);
        let names: Vec<&str> = all.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(names, ["Shah, Priya", "me@x.com", "Jonas"]);
        assert_eq!(all[0].1, "priya@x.com");
        assert!(read_people("").is_empty());
    }

    #[test]
    fn what_the_person_changes_shows_at_once() {
        let (mut s, net) = account("a@x.com");
        for id in ["a1", "a2"] {
            net.0.borrow_mut().receive(id, NEW);
        }
        s.step().unwrap();
        let change = |labels: &[(&'static str, bool)]| Change { threads: vec!["a1".into()], ids: vec![], labels: labels.to_vec() };
        assert!(s.change(&change(&[("UNREAD", false), ("STARRED", true)])));
        let m = s.mails.iter().find(|m| m.id == "a1").unwrap();
        assert!(!m.unread && m.starred);
        // Gmail tells the same a little later: nothing new.
        net.0.borrow_mut().label("a1", "UNREAD", false);
        net.0.borrow_mut().label("a1", "STARRED", true);
        assert!(!s.step().unwrap().changed);
        assert!(s.change(&change(&[("INBOX", false)])));
        assert_eq!(ids(&s.mails), ["a2"]);
        assert!(!s.change(&change(&[("INBOX", false)])));
    }

    #[test]
    fn which_mail_to_announce() {
        let mail = |labels: &[&str]| read_mail("a", &Gmail::mail("a1", labels)).unwrap();
        let promo = mail(&["INBOX", "UNREAD", "CATEGORY_PROMOTIONS"]);
        let main = mail(&["INBOX", "UNREAD", "CATEGORY_PERSONAL", "IMPORTANT"]);
        let bare = mail(NEW);
        assert!(promo.wanted("all") && !promo.wanted("primary") && !promo.wanted("important"));
        assert!(main.wanted("primary") && main.wanted("important") && !main.wanted("none"));
        assert!(bare.wanted("primary") && !bare.wanted("important"));
    }

    #[test]
    fn errors_by_cause() {
        assert!(api_error(403, r#"{"error":{"errors":[{"reason":"accessNotConfigured"}]}}"#) == Fail::Api);
        assert!(api_error(403, r#"{"error":{"errors":[{"reason":"userRateLimitExceeded"}]}}"#) == Fail::Busy);
        assert!(api_error(500, "") == Fail::Busy);
        assert!(api_error(401, "") == Fail::SignIn);
    }
}
