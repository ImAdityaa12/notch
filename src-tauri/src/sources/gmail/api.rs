//! Calls to Gmail for one account: gets an access token when it needs one, and
//! says in a word why a call failed. The mail checks (`sync.rs`) and the mail
//! window (`desk.rs`) each have one of their own.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::{
    http::Http,
    oauth::{self, Client},
    vault::Vault,
    Fail,
};

pub const API: &str = "https://gmail.googleapis.com/gmail/v1/users/me";
const UPLOAD: &str = "https://gmail.googleapis.com/upload/gmail/v1/users/me";
/// Gmail allows about 50 mails a second. This many are asked for at once.
const AT_ONCE: usize = 10;
/// An answer to a small change comes at once.
const SHORT: Duration = Duration::from_secs(30);
/// 25 MB of attachments on a slow line.
const LONG: Duration = Duration::from_secs(5 * 60);

pub struct Api<H, V> {
    pub email: String,
    pub client: Client,
    http: H,
    vault: V,
    access: Option<(String, Instant)>,
}

impl<H: Http, V: Vault> Api<H, V> {
    pub fn new(email: &str, client: Client, http: H, vault: V) -> Self {
        Self { email: email.into(), client, http, vault, access: None }
    }

    /// Signed in again, or another client: get a new access token.
    pub fn reset(&mut self) {
        self.access = None;
    }

    /// None is Gmail's "not found".
    pub fn get(&mut self, path: &str) -> Result<Option<Value>, Fail> {
        Ok(self.get_many(&[path.to_string()])?.pop().flatten())
    }

    /// Several at once, in the same order.
    pub fn get_many(&mut self, paths: &[String]) -> Result<Vec<Option<Value>>, Fail> {
        let urls: Vec<String> = paths.iter().map(|p| format!("{API}{p}")).collect();
        self.fetch(&urls)
    }

    /// From another of Google's services, with the same sign-in.
    pub fn get_at(&mut self, url: &str) -> Result<Option<Value>, Fail> {
        Ok(self.fetch(&[url.to_string()])?.pop().flatten())
    }

    fn fetch(&mut self, all_urls: &[String]) -> Result<Vec<Option<Value>>, Fail> {
        let mut all = Vec::with_capacity(all_urls.len());
        for urls in all_urls.chunks(AT_ONCE) {
            let mut found: Vec<Option<Option<Value>>> = vec![None; urls.len()];
            for again in [false, true] {
                let wanted: Vec<usize> = (0..urls.len()).filter(|i| found[*i].is_none()).collect();
                if wanted.is_empty() {
                    break;
                }
                let token = self.token()?;
                let ask: Vec<String> = wanted.iter().map(|i| urls[*i].clone()).collect();
                for (i, r) in wanted.iter().zip(self.http.get_many(&ask, &token)) {
                    let r = r.map_err(|_| Fail::Offline)?;
                    match r.status {
                        200 => found[*i] = Some(Some(serde_json::from_str(&r.body).map_err(|_| Fail::Busy)?)),
                        404 => found[*i] = Some(None),
                        // The access token ended early: get another, once.
                        401 if !again => self.access = None,
                        status => return Err(api_error(status, &r.body)),
                    }
                }
            }
            for f in found {
                all.push(f.ok_or(Fail::SignIn)?);
            }
        }
        Ok(all)
    }

    /// Change something. False when it is not there any more.
    pub fn post(&mut self, path: &str, body: &Value) -> Result<bool, Fail> {
        self.send(&format!("{API}{path}"), "application/json", &body.to_string(), SHORT).map(|r| r.is_some())
    }

    /// Send a finished mail, in a conversation or in one of its own.
    pub fn deliver(&mut self, mail: &str, thread: Option<&str>) -> Result<(), Fail> {
        let mark = oauth::random().ok_or(Fail::Busy)?;
        let about = match thread {
            Some(id) => serde_json::json!({ "threadId": id }),
            None => serde_json::json!({}),
        };
        let body = format!(
            "--{mark}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{about}\r\n--{mark}\r\nContent-Type: message/rfc822\r\n\r\n{mail}\r\n--{mark}--\r\n"
        );
        let url = format!("{UPLOAD}/messages/send?uploadType=multipart");
        self.send(&url, &format!("multipart/related; boundary=\"{mark}\""), &body, LONG)?.map(|_| ()).ok_or(Fail::Busy)
    }

    fn send(&mut self, url: &str, kind: &str, body: &str, limit: Duration) -> Result<Option<Value>, Fail> {
        for again in [false, true] {
            let token = self.token()?;
            let r = self.http.post_as(url, &token, kind, body, limit).map_err(|_| Fail::Offline)?;
            match r.status {
                // Some answers have no body at all.
                200..=299 => return Ok(Some(serde_json::from_str(&r.body).unwrap_or(Value::Null))),
                404 => return Ok(None),
                401 if !again => self.access = None,
                status => return Err(api_error(status, &r.body)),
            }
        }
        Err(Fail::SignIn)
    }

    fn token(&mut self) -> Result<String, Fail> {
        if let Some((token, until)) = &self.access {
            if Instant::now() < *until {
                return Ok(token.clone());
            }
        }
        if self.client.id.is_empty() {
            return Err(Fail::Client);
        }
        let grant = self.vault.grant(&self.email).map_err(|_| Fail::Busy)?.ok_or(Fail::SignIn)?;
        // Given to another Google client: only a new sign-in helps.
        if grant.client != self.client.id {
            return Err(Fail::SignIn);
        }
        let tokens = oauth::renew(&self.http, &self.client, &grant.refresh)?;
        let until = Instant::now() + tokens.expires.saturating_sub(Duration::from_secs(60));
        self.access = Some((tokens.access.clone(), until));
        Ok(tokens.access)
    }
}

pub fn api_error(status: u16, body: &str) -> Fail {
    let says = |words: &[&str]| words.iter().any(|w| body.contains(w));
    match status {
        401 => Fail::SignIn,
        403 if says(&["accessNotConfigured", "SERVICE_DISABLED"]) => Fail::Api,
        403 if says(&["insufficientPermissions", "ACCESS_TOKEN_SCOPE_INSUFFICIENT"]) => Fail::SignIn,
        403 if says(&["domainPolicy"]) => Fail::Blocked,
        400 | 413 => Fail::Refused,
        _ => Fail::Busy,
    }
}
