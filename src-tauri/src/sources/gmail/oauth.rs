//! Google sign-in for a desktop app: Google's own page in the default
//! browser, which returns to a temporary address on this PC (127.0.0.1),
//! with PKCE. Notch never sees the password.

use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::Value;
use windows::Win32::Security::Cryptography::{
    BCryptGenRandom, BCryptHash, BCRYPT_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};

use super::{http::Http, Fail};

const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const REVOKE: &str = "https://oauth2.googleapis.com/revoke";
pub const SCOPE: &str = "https://www.googleapis.com/auth/gmail.modify";
/// To look at appointments, and nothing more. The person can leave it out on
/// Google's page and still have their mail.
pub const CALENDAR: &str = "https://www.googleapis.com/auth/calendar.events.readonly";

/// The Google client Notch signs in with: the user's own, or the built-in one.
/// No `Debug`, so it cannot end up in a log by accident.
#[derive(Clone, Default)]
pub struct Client {
    pub id: String,
    /// Google calls it optional for desktop apps but gives one to each.
    pub secret: Option<String>,
}

pub struct Tokens {
    pub access: String,
    pub expires: Duration,
    /// Only when signing in, not when renewing.
    pub refresh: Option<String>,
}

/// 32 random bytes as 43 URL-safe characters: a PKCE verifier or a state.
pub fn random() -> Option<String> {
    let mut bytes = [0u8; 32];
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().ok()?;
    Some(URL_SAFE_NO_PAD.encode(bytes))
}

pub fn challenge(verifier: &str) -> Option<String> {
    let mut hash = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, verifier.as_bytes(), &mut hash) }.ok().ok()?;
    Some(URL_SAFE_NO_PAD.encode(hash))
}

/// Google's account chooser, or straight to `hint` when signing in again.
pub fn auth_url(client: &str, redirect: &str, state: &str, challenge: &str, hint: Option<&str>, calendar: bool) -> String {
    let scope = if calendar { format!("{SCOPE} {CALENDAR}") } else { SCOPE.into() };
    let mut fields = vec![
        ("client_id", client),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", &scope),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("state", state),
        ("access_type", "offline"),
    ];
    match hint {
        Some(email) => fields.extend([("login_hint", email), ("prompt", "consent")]),
        None => fields.push(("prompt", "select_account consent")),
    }
    format!("{AUTH}?{}", form(&fields))
}

/// Wait for Google to send the browser back with a code. Anything without
/// this attempt's `state` is ignored: any page or program can call the port.
pub fn wait_for_code(
    listener: &TcpListener,
    state: &str,
    limit: Duration,
    cancelled: impl Fn() -> bool,
) -> Result<String, &'static str> {
    listener.set_nonblocking(true).map_err(|_| "failed")?;
    let start = Instant::now();
    while start.elapsed() < limit {
        if cancelled() {
            return Err("cancelled");
        }
        let Ok((stream, _)) = listener.accept() else {
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        if let Some(result) = answer(stream, state) {
            return result;
        }
    }
    Err("timeout")
}

fn answer(mut stream: TcpStream, state: &str) -> Option<Result<String, &'static str>> {
    // Browsers open spare connections that never say anything.
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(1))).ok()?;
    let mut request = Vec::new();
    let mut chunk = [0u8; 2048];
    while request.len() < 16 * 1024 && !request.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => request.extend_from_slice(&chunk[..n]),
        }
    }
    let text = String::from_utf8_lossy(&request);
    let result = read_redirect(text.lines().next().unwrap_or_default(), state);
    let (status, words) = match &result {
        Some(Ok(_)) => ("200 OK", "Signed in. You can close this tab and go back to Notch."),
        Some(Err(_)) => ("200 OK", "Notch was not connected. You can close this tab and try again from Notch."),
        None => ("404 Not Found", "Nothing here."),
    };
    let page = format!(
        "<!doctype html><meta charset=utf-8><title>Notch</title><body style=\"font:16px system-ui;background:#000;color:#eef0f5;display:grid;place-items:center;height:90vh\"><p>{words}</p>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    result
}

/// The code or the error in "GET /?code=...&state=... HTTP/1.1".
fn read_redirect(line: &str, state: &str) -> Option<Result<String, &'static str>> {
    let path = line.strip_prefix("GET ")?.split(' ').next()?;
    let query = path.strip_prefix("/?")?;
    let field = |name: &str| {
        query
            .split('&')
            .filter_map(|p| p.split_once('='))
            .find(|(k, _)| *k == name)
            .map(|(_, v)| decode(v))
    };
    if field("state")? != state {
        return None;
    }
    if let Some(error) = field("error") {
        return Some(Err(match error.as_str() {
            "access_denied" => "denied",
            "admin_policy_enforced" | "org_internal" => "blocked",
            _ => "failed",
        }));
    }
    field("code").filter(|c| !c.is_empty()).map(Ok)
}

pub fn exchange(
    http: &impl Http,
    client: &Client,
    code: &str,
    verifier: &str,
    redirect: &str,
) -> Result<Tokens, &'static str> {
    let mut fields = vec![
        ("client_id", client.id.as_str()),
        ("code", code),
        ("code_verifier", verifier),
        ("grant_type", "authorization_code"),
        ("redirect_uri", redirect),
    ];
    if let Some(secret) = &client.secret {
        fields.push(("client_secret", secret));
    }
    let r = http.post(TOKEN, &form(&fields)).map_err(|_| "offline")?;
    if r.status != 200 {
        return Err(match token_error(r.status, &r.body) {
            Fail::Client => "client",
            Fail::Blocked => "blocked",
            _ => "failed",
        });
    }
    let v: Value = serde_json::from_str(&r.body).map_err(|_| "failed")?;
    // Google lets people untick the permission on its page.
    if !v["scope"].as_str().unwrap_or_default().split(' ').any(|s| s == SCOPE) {
        return Err("scope");
    }
    let tokens = read_tokens(&v).ok_or("failed")?;
    if tokens.refresh.is_none() {
        return Err("failed");
    }
    Ok(tokens)
}

pub fn renew(http: &impl Http, client: &Client, refresh: &str) -> Result<Tokens, Fail> {
    let mut fields = vec![
        ("client_id", client.id.as_str()),
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh),
    ];
    if let Some(secret) = &client.secret {
        fields.push(("client_secret", secret));
    }
    let r = http.post(TOKEN, &form(&fields)).map_err(|_| Fail::Offline)?;
    if r.status != 200 {
        return Err(token_error(r.status, &r.body));
    }
    serde_json::from_str(&r.body).ok().as_ref().and_then(read_tokens).ok_or(Fail::Busy)
}

/// End a sign-in at Google. True when Google confirmed it (or had already
/// ended it).
pub fn revoke(http: &impl Http, refresh: &str) -> bool {
    http.post(REVOKE, &form(&[("token", refresh)]))
        .is_ok_and(|r| r.status == 200 || (r.status == 400 && r.body.contains("invalid_token")))
}

fn read_tokens(v: &Value) -> Option<Tokens> {
    Some(Tokens {
        access: v["access_token"].as_str().filter(|t| !t.is_empty())?.into(),
        expires: Duration::from_secs(v["expires_in"].as_u64().unwrap_or(3600)),
        refresh: v["refresh_token"].as_str().map(Into::into),
    })
}

fn token_error(status: u16, body: &str) -> Fail {
    let error = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"].as_str().map(String::from))
        .unwrap_or_default();
    match error.as_str() {
        "invalid_client" | "unauthorized_client" | "deleted_client" | "invalid_request" => Fail::Client,
        "admin_policy_enforced" | "org_internal" => Fail::Blocked,
        "invalid_grant" => Fail::SignIn,
        _ if status == 429 || status >= 500 || error.is_empty() => Fail::Busy,
        _ => Fail::SignIn,
    }
}

/// Encoded form fields, for a request body or a query.
fn form(fields: &[(&str, &str)]) -> String {
    fields.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&")
}

pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        if let Some(v) = hex {
            out.push(v);
            i += 3;
        } else {
            out.push(if b[i] == b'+' { b' ' } else { b[i] });
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example from RFC 7636, appendix B.
    #[test]
    fn pkce_challenge() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap(),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let v = random().unwrap();
        assert_eq!(v.len(), 43);
        assert_ne!(v, random().unwrap());
    }

    #[test]
    fn sign_in_address() {
        let url = auth_url("id.apps", "http://127.0.0.1:5000", "st", "ch", None, false);
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A5000&"));
        assert!(url.contains("scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fgmail.modify&"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.ends_with("prompt=select_account%20consent"));
        let again = auth_url("id.apps", "http://127.0.0.1:5000", "st", "ch", Some("a+b@x.com"), true);
        assert!(again.contains("login_hint=a%2Bb%40x.com"));
        assert!(again.contains("gmail.modify%20https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fcalendar.events.readonly&"));
    }

    fn visit(port: u16, path: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn only_this_sign_in_is_accepted() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let browser = thread::spawn(move || {
            // A connection that says nothing, an icon, someone else's code.
            let silent = TcpStream::connect(("127.0.0.1", port)).unwrap();
            assert!(visit(port, "/favicon.ico").starts_with("HTTP/1.1 404"));
            assert!(visit(port, "/?state=other&code=stolen").starts_with("HTTP/1.1 404"));
            assert!(visit(port, "/?state=mine&code=4%2F0Ab").starts_with("HTTP/1.1 200"));
            drop(silent);
        });
        let code = wait_for_code(&listener, "mine", Duration::from_secs(20), || false);
        browser.join().unwrap();
        assert_eq!(code, Ok("4/0Ab".into()));
    }

    #[test]
    fn refused_cancelled_and_timed_out() {
        assert_eq!(read_redirect("GET /?error=access_denied&state=s HTTP/1.1", "s"), Some(Err("denied")));
        assert_eq!(read_redirect("GET /?error=admin_policy_enforced&state=s HTTP/1.1", "s"), Some(Err("blocked")));
        assert_eq!(read_redirect("GET /?code=x HTTP/1.1", "s"), None);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        assert_eq!(wait_for_code(&listener, "s", Duration::from_secs(5), || true), Err("cancelled"));
        assert_eq!(wait_for_code(&listener, "s", Duration::ZERO, || false), Err("timeout"));
    }

    #[test]
    fn token_errors_by_cause() {
        assert!(token_error(400, r#"{"error":"invalid_grant"}"#) == Fail::SignIn);
        assert!(token_error(401, r#"{"error":"invalid_client"}"#) == Fail::Client);
        assert!(token_error(503, "oops") == Fail::Busy);
    }

    /// The real network path, without an account: Google refuses a made-up
    /// client. `cargo test --lib google_answers -- --ignored`.
    #[test]
    #[ignore]
    fn google_answers() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let http = super::super::http::WebHttp::new().unwrap();
        let client = Client { id: "1-none.apps.googleusercontent.com".into(), secret: Some("x".into()) };
        assert!(renew(&http, &client, "not-a-token").err() == Some(Fail::Client));
        assert!(revoke(&http, "not-a-token"));
        let r = http.get("https://gmail.googleapis.com/gmail/v1/users/me/profile", "not-a-token").unwrap();
        assert_eq!(r.status, 401);
    }
}
