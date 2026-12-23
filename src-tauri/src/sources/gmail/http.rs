//! HTTPS through Windows itself (Windows.Web.Http), so Notch needs no
//! network library of its own. Behind a trait so the tests can stand in for
//! Google.

use std::{sync::mpsc, time::Duration};

use windows::{
    core::{Interface, RuntimeType, HSTRING},
    Foundation::Uri,
    Storage::Streams::{DataReader, UnicodeEncoding},
    Web::Http::{
        Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior},
        Headers::HttpCredentialsHeaderValue,
        HttpClient, HttpMethod, HttpRequestMessage, HttpStringContent,
    },
};

/// Longer than any answer Gmail gives; a connection left over from before a
/// sleep would otherwise hang.
const TIMEOUT: Duration = Duration::from_secs(30);

pub struct Response {
    pub status: u16,
    pub body: String,
}

/// No answer at all: no network, a timeout or a broken connection.
#[derive(Debug)]
pub struct Offline;

pub trait Http {
    fn get(&self, url: &str, bearer: &str) -> Result<Response, Offline>;
    /// `form` is already encoded.
    fn post(&self, url: &str, form: &str) -> Result<Response, Offline>;
}

pub struct WebHttp(HttpClient);

impl WebHttp {
    pub fn new() -> windows::core::Result<Self> {
        let filter = HttpBaseProtocolFilter::new()?;
        // Windows would keep answers in its disk cache by default. Mail and
        // tokens stay in memory only.
        let cache = filter.CacheControl()?;
        cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        // Google's API does not redirect; a token must not follow one.
        filter.SetAllowAutoRedirect(false)?;
        filter.SetAllowUI(false)?;
        Ok(Self(HttpClient::Create(&filter)?))
    }

    fn send(&self, request: &HttpRequestMessage) -> windows::core::Result<Response> {
        let response = wait(self.0.SendRequestAsync(request)?)?;
        let status = response.StatusCode()?.0 as u16;
        // The request finishes only once the whole body is here, so this does
        // not wait on the network.
        let buffer = response.Content()?.ReadAsBufferAsync()?.join()?;
        let mut bytes = vec![0u8; buffer.Length()? as usize];
        let reader = DataReader::FromBuffer(&buffer)?;
        reader.SetUnicodeEncoding(UnicodeEncoding::Utf8)?;
        reader.ReadBytes(&mut bytes)?;
        Ok(Response { status, body: String::from_utf8_lossy(&bytes).into_owned() })
    }
}

/// Wait for a Windows operation, but not forever.
fn wait<T: RuntimeType + Send + 'static, P: RuntimeType + 'static>(
    op: windows_future::IAsyncOperationWithProgress<T, P>,
) -> windows::core::Result<T> {
    let (tx, rx) = mpsc::channel();
    op.when(move |r| {
        let _ = tx.send(r);
    })?;
    rx.recv_timeout(TIMEOUT).unwrap_or_else(|_| {
        let _ = op.cast::<windows_future::IAsyncInfo>().and_then(|i| i.Cancel());
        Err(windows::Win32::Foundation::ERROR_TIMEOUT.into())
    })
}

// The errors are dropped on purpose: their text can hold the address asked
// for, and nothing about mail is logged.
impl Http for WebHttp {
    fn get(&self, url: &str, bearer: &str) -> Result<Response, Offline> {
        let run = || {
            let request = HttpRequestMessage::Create(&HttpMethod::Get()?, &Uri::CreateUri(&HSTRING::from(url))?)?;
            request.Headers()?.SetAuthorization(&HttpCredentialsHeaderValue::CreateFromSchemeWithToken(
                &HSTRING::from("Bearer"),
                &HSTRING::from(bearer),
            )?)?;
            self.send(&request)
        };
        run().map_err(|_| Offline)
    }

    fn post(&self, url: &str, form: &str) -> Result<Response, Offline> {
        let run = || {
            let request = HttpRequestMessage::Create(&HttpMethod::Post()?, &Uri::CreateUri(&HSTRING::from(url))?)?;
            request.SetContent(&HttpStringContent::CreateFromStringWithEncodingAndMediaType(
                &HSTRING::from(form),
                UnicodeEncoding::Utf8,
                &HSTRING::from("application/x-www-form-urlencoded"),
            )?)?;
            self.send(&request)
        };
        run().map_err(|_| Offline)
    }
}
