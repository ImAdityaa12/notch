//! What a mail says (PLAN.md section 17e), twice: as plain text with links, for
//! the model, for answers and for mails without a look of their own, and as the
//! HTML it came with. A mail comes from anyone, and the page can call Notch's
//! commands, so the page may put that HTML only into a sealed frame without
//! scripts (src/desk/MailFrame.tsx), never into itself.

use base64::{
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
    Engine,
};
use serde::Serialize;
use serde_json::Value;
use windows::Win32::Globalization::{MultiByteToWideChar, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};

use super::sync::{header, id_of, is_invisible, plain, read_people, read_sender, strings};

/// More than this is not a letter. The rest is in Gmail.
const LONGEST: usize = 150_000;
const LONGEST_HTML: usize = 3_000_000;
/// Mails in mails in mails.
const DEEPEST: usize = 12;

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Person {
    pub name: String,
    pub address: String,
}

/// A piece of the text, or a link with the address it really leads to.
#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Run {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// A file that came with a mail.
#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Attached {
    /// Its place in the mail, as Gmail numbers it.
    pub part: String,
    pub name: String,
    pub size: u64,
}

/// A picture that belongs in the text, by the name the HTML has for it.
#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Picture {
    pub part: String,
    pub cid: String,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub from: Person,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    /// Where an answer goes: Reply-To, or who sent it.
    pub reply_to: Vec<Person>,
    pub subject: String,
    pub at_ms: f64,
    pub unread: bool,
    pub starred: bool,
    /// The person sent it.
    pub sent: bool,
    pub trashed: bool,
    pub body: Vec<Run>,
    /// The earlier mails it repeats below.
    pub quoted: Vec<Run>,
    /// As it came. Only for the sealed frame.
    pub html: Option<String>,
    pub pictures: Vec<Picture>,
    pub files: Vec<Attached>,
    /// Only the first part of a very long one.
    pub cut: bool,
    #[serde(skip)]
    pub draft: bool,
    /// For the headers of an answer.
    #[serde(skip)]
    pub message_id: String,
    #[serde(skip)]
    pub references: String,
}

impl Message {
    pub fn text(&self) -> String {
        self.body.iter().map(|r| r.text.as_str()).collect()
    }
}

/// A mail as Gmail gives it with `format=full`.
pub fn read(v: &Value) -> Option<Message> {
    let payload = &v["payload"];
    let labels = strings(&v["labelIds"]);
    let has = |label: &str| labels.iter().any(|l| l == label);
    let people = |name: &str| {
        read_people(header(payload, name)).into_iter().map(|(name, address)| Person { name, address }).collect::<Vec<_>>()
    };
    let (name, address) = read_sender(header(payload, "From"));
    let from = Person { name, address };
    let mut reply_to = people("Reply-To");
    if reply_to.is_empty() {
        reply_to.push(from.clone());
    }
    let mut found = Parts::default();
    parts(payload, 0, &mut found);
    let (mut body, mut quoted) = match (&found.html, &found.text) {
        (Some(html), text) => {
            let (body, quoted) = from_html(html);
            // Only a picture: the text says more, if there is one.
            match text {
                Some(text) if length(&body) + length(&quoted) == 0 => from_text(text),
                _ => (body, quoted),
            }
        }
        (None, Some(text)) => from_text(text),
        (None, None) => Default::default(),
    };
    let cut = shorten(&mut body) | shorten(&mut quoted);
    let html = found.html.map(|mut h| {
        h.truncate(end_of(&h));
        h
    });
    // What the HTML never shows is a file like any other, so nothing is lost.
    let mut files = found.files;
    let mut pictures = Vec::new();
    let named = html.as_deref().map(|h| h.to_lowercase().replace("%40", "@")).unwrap_or_default();
    for (cid, file) in found.pictures {
        if !cid.is_empty() && named.contains(&format!("cid:{}", cid.to_lowercase())) {
            pictures.push(Picture { part: file.part, cid });
        } else {
            files.push(file);
        }
    }
    Some(Message {
        id: id_of(v)?,
        from,
        to: people("To"),
        cc: people("Cc"),
        reply_to,
        subject: plain(header(payload, "Subject"), 500),
        at_ms: v["internalDate"].as_str().and_then(|d| d.parse().ok()).unwrap_or(0.0),
        unread: has("UNREAD"),
        starred: has("STARRED"),
        sent: has("SENT"),
        trashed: has("TRASH"),
        body,
        quoted,
        html,
        pictures,
        files,
        cut,
        draft: has("DRAFT"),
        message_id: header(payload, "Message-ID").trim().into(),
        references: header(payload, "References").trim().into(),
    })
}

fn length(runs: &[Run]) -> usize {
    runs.iter().map(|r| r.text.trim().len()).sum()
}

fn shorten(runs: &mut Vec<Run>) -> bool {
    let mut left = LONGEST;
    for i in 0..runs.len() {
        let n = runs[i].text.chars().count();
        if n > left {
            runs[i].text = runs[i].text.chars().take(left).collect();
            runs.truncate(i + 1);
            return true;
        }
        left -= n;
    }
    false
}

/* ---------- The parts of a mail ---------- */

#[derive(Default)]
struct Parts {
    html: Option<String>,
    text: Option<String>,
    files: Vec<Attached>,
    /// The ones that may belong in the text, with their Content-ID.
    pictures: Vec<(String, Attached)>,
}

fn parts(part: &Value, depth: usize, found: &mut Parts) {
    if depth > DEEPEST {
        return;
    }
    let kind = part["mimeType"].as_str().unwrap_or_default().to_lowercase();
    let name = part["filename"].as_str().unwrap_or_default();
    let body = &part["body"];
    if !name.is_empty() || body["attachmentId"].is_string() || kind.starts_with("image/") {
        let file = Attached {
            part: part["partId"].as_str().unwrap_or_default().into(),
            name: plain(if name.is_empty() { "Attachment" } else { name }, 200),
            size: body["size"].as_u64().unwrap_or(0),
        };
        // A picture in the text has a name too. The HTML says which ones are.
        if kind.starts_with("image/") {
            let cid = header(part, "Content-ID").trim().trim_matches(['<', '>']).to_string();
            found.pictures.push((cid, file));
        } else {
            found.files.push(file);
        }
        return;
    }
    let slot = match kind.as_str() {
        "text/html" => &mut found.html,
        "text/plain" => &mut found.text,
        _ => {
            for p in part["parts"].as_array().into_iter().flatten() {
                parts(p, depth + 1, found);
            }
            return;
        }
    };
    if let Some(bytes) = body["data"].as_str().and_then(decode) {
        let text = to_text(&bytes, header(part, "Content-Type"));
        slot.get_or_insert_default().push_str(&text);
    }
}

/// Gmail's base64 is the one for web addresses, sometimes without the padding.
pub fn decode(data: &str) -> Option<Vec<u8>> {
    const URL_SAFE: GeneralPurpose = GeneralPurpose::new(
        &base64::alphabet::URL_SAFE,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    URL_SAFE.decode(data).ok()
}

/// Almost all mail is UTF-8 by the time Gmail gives it out. The rest is read as
/// its header says, or as Western European.
fn to_text(bytes: &[u8], content_type: &str) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    let lower = content_type.to_lowercase();
    let charset = lower.split("charset=").nth(1).unwrap_or_default();
    let charset = charset.split(';').next().unwrap_or_default().trim_matches(|c: char| c == '"' || c.is_whitespace());
    let number = |prefix: &str| charset.strip_prefix(prefix).and_then(|n| n.parse::<u32>().ok());
    let page = match charset {
        "shift_jis" | "shift-jis" => 932,
        "gb2312" | "gbk" | "gb18030" => 936,
        "euc-kr" | "ks_c_5601-1987" => 949,
        "big5" => 950,
        "koi8-r" => 20866,
        "iso-8859-1" => 1252,
        _ => number("windows-").or(number("iso-8859-").map(|n| 28590 + n)).unwrap_or(1252),
    };
    let convert = |page: u32| unsafe {
        let mut out = vec![0u16; bytes.len() + 1];
        let n = MultiByteToWideChar(page, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut out)) as usize;
        (n > 0).then(|| String::from_utf16_lossy(&out[..n]))
    };
    convert(page).or_else(|| convert(1252)).unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned())
}

/* ---------- Text ---------- */

/// Collects words and links, with single spaces and at most one empty line.
#[derive(Default)]
struct Out {
    runs: Vec<Run>,
    /// Line breaks that come before the next word.
    breaks: usize,
    space: bool,
    link: Option<String>,
}

impl Out {
    fn line(&mut self, breaks: usize) {
        self.breaks = self.breaks.max(breaks);
        self.space = false;
    }

    fn push(&mut self, s: &str) {
        let url = self.link.as_ref();
        match self.runs.last_mut().filter(|r| r.url.as_ref() == url) {
            Some(run) => run.text.push_str(s),
            None => self.runs.push(Run { text: s.into(), url: url.cloned() }),
        }
    }

    /// The space or line breaks that are due.
    fn gap(&mut self) {
        let gap = if self.runs.is_empty() {
            String::new()
        } else if self.breaks > 0 {
            "\n".repeat(self.breaks.min(2))
        } else if self.space {
            " ".into()
        } else {
            String::new()
        };
        (self.breaks, self.space) = (0, false);
        if gap.is_empty() {
            return;
        }
        // Not a part of the link it comes before.
        if self.runs.last().is_some_and(|r| r.url == self.link) {
            return self.push(&gap);
        }
        let link = self.link.take();
        self.push(&gap);
        self.link = link;
    }

    fn word(&mut self, c: char) {
        self.gap();
        self.push(c.encode_utf8(&mut [0; 4]));
    }

    /// Words as HTML has them: any white space is one space.
    fn words(&mut self, text: &str) {
        for c in text.chars().filter(|c| !is_invisible(*c) && *c != '\u{200C}') {
            if c.is_whitespace() || c.is_control() {
                self.space = true;
            } else {
                self.word(c);
            }
        }
    }

    /// Text that has its own line breaks.
    fn lines(&mut self, text: &str) {
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                self.breaks += 1;
                self.space = false;
            }
            for c in line.chars().filter(|c| !is_invisible(*c)) {
                if c.is_whitespace() {
                    self.space = true;
                } else if !c.is_control() {
                    self.word(c);
                }
            }
        }
    }
}

/// The words with the web addresses in them as links.
fn with_links(runs: Vec<Run>) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let mut put = |text: &str, url: Option<String>| {
        if !text.is_empty() {
            out.push(Run { text: text.into(), url });
        }
    };
    for run in runs {
        if run.url.is_some() {
            put(&run.text, run.url);
            continue;
        }
        let text = run.text.as_str();
        // Written up to here, and looked at up to there.
        let (mut done, mut from) = (0, 0);
        while let Some(at) = ["https://", "http://"].iter().filter_map(|s| text[from..].find(s)).min().map(|i| from + i) {
            let tail = &text[at..];
            let end = tail.find(|c: char| c.is_whitespace() || "<>\"".contains(c)).unwrap_or(tail.len());
            let mut url = &tail[..end];
            // The full stop and the bracket after it, not ones of its own.
            loop {
                let odd = |open: char, close: char| url.ends_with(close) && !url.contains(open);
                if !(url.ends_with(['.', ',', ';', ':', '!', '?', '\'', '*', '_']) || odd('(', ')') || odd('[', ']')) {
                    break;
                }
                url = &url[..url.len() - 1];
            }
            if let Some(address) = web_address(url) {
                put(&text[done..at], None);
                put(url, Some(address));
                done = at + url.len();
            }
            from = at + end;
        }
        put(&text[done..], None);
    }
    out
}

/// An address that may be opened in the browser: the web, and nothing else.
pub fn web_address(url: &str) -> Option<String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let good = !host.is_empty()
        && url.len() <= 8000
        && !url.chars().any(|c| c.is_control() || c.is_whitespace() || is_invisible(c) || "\"<>\\^`".contains(c));
    good.then(|| url.to_string())
}

/// Plain text, and the earlier mails below it.
fn from_text(text: &str) -> (Vec<Run>, Vec<Run>) {
    let lines: Vec<&str> = text.lines().collect();
    let at = quote_start(&lines).unwrap_or(lines.len());
    let read = |lines: &[&str]| {
        let mut out = Out::default();
        out.lines(&lines.join("\n"));
        with_links(out.runs)
    };
    let (body, quoted) = (read(&lines[..at]), read(&lines[at..]));
    // Nothing of their own: a forwarded mail is what it is about.
    if length(&body) == 0 {
        (quoted, Vec::new())
    } else {
        (body, quoted)
    }
}

/// Where a mail stops and what it answers begins. Answers between the lines of
/// the other mail are left as they are.
fn quote_start(lines: &[&str]) -> Option<usize> {
    let wrote = |l: &str| l.trim().ends_with("wrote:");
    let quoted = |l: &&str| l.trim().is_empty() || l.trim_start().starts_with('>') || wrote(l);
    (0..lines.len()).find(|&i| {
        let line = lines[i].trim();
        if line.starts_with("-----Original Message-----") || line.starts_with("________________________________") {
            return true;
        }
        // "On Mon, 4 May, Priya wrote:", sometimes over two lines.
        let next = lines.get(i + 1).is_some_and(|l| wrote(l));
        let begins = line.starts_with('>') || (line.starts_with("On ") && (wrote(line) || next));
        begins && lines[i + 1..].iter().all(|l| quoted(l))
    })
}

/* ---------- HTML ---------- */

const BLOCKS: [&str; 24] = [
    "p", "div", "table", "tr", "ul", "ol", "li", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "pre", "hr", "section",
    "article", "header", "footer", "center", "dl", "dt", "dd",
];
/// With an empty line around them.
const SPACED: [&str; 11] = ["p", "ul", "ol", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "pre"];
/// What is in them is not for reading.
const SILENT: [&str; 9] = ["script", "style", "title", "template", "svg", "math", "noscript", "object", "select"];
const EMPTY: [&str; 10] = ["br", "img", "hr", "meta", "link", "input", "col", "wbr", "area", "base"];

struct Tag<'a> {
    name: String,
    closes: bool,
    attributes: &'a str,
}

impl Tag<'_> {
    /// An attribute's value, or "".
    fn get(&self, name: &str) -> String {
        let mut rest = self.attributes;
        loop {
            rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/' || c == '=');
            if rest.is_empty() {
                return String::new();
            }
            let end = rest.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(rest.len());
            let key = &rest[..end];
            let value;
            (value, rest) = match rest[end..].trim_start().strip_prefix('=').map(str::trim_start) {
                None => ("", &rest[end..]),
                Some(v) => match v.chars().next() {
                    Some(q @ ('"' | '\'')) => v[1..].split_once(q).unwrap_or((&v[1..], "")),
                    _ => v.split_at(v.find(char::is_whitespace).unwrap_or(v.len())),
                },
            };
            if key.eq_ignore_ascii_case(name) {
                return unescape(value);
            }
        }
    }

    /// Not shown, as the lines some mails hide for the list of an inbox.
    fn is_hidden(&self) -> bool {
        let style: String = self.get("style").to_lowercase().split_whitespace().collect();
        ["display:none", "visibility:hidden", "max-height:0", "font-size:0"].iter().any(|s| {
            // "max-height:0.5em" is not nothing.
            style.match_indices(s).any(|(i, _)| !style[i + s.len()..].starts_with(|c: char| c == '.' || c.is_ascii_digit()))
        })
    }

    /// The earlier mails begin here, as mail programs mark them.
    fn is_quote(&self) -> bool {
        let (class, id) = (self.get("class").to_lowercase(), self.get("id").to_lowercase());
        let known = ["gmail_quote", "gmail_quote_container", "yahoo_quoted", "moz-cite-prefix", "protonmail_quote"];
        class.split_whitespace().any(|c| known.contains(&c))
            || matches!(id.as_str(), "appendonsend" | "divrplyfwdmsg")
            || (self.name == "blockquote" && self.get("type").eq_ignore_ascii_case("cite"))
    }
}

/// Where to stop reading.
fn end_of(html: &str) -> usize {
    (0..=html.len().min(LONGEST_HTML)).rev().find(|i| html.is_char_boundary(*i)).unwrap_or(0)
}

/// The words of an HTML mail, and the earlier mails below them.
fn from_html(html: &str) -> (Vec<Run>, Vec<Run>) {
    let mut rest = &html[..end_of(html)];
    let mut out = Out::default();
    let mut body: Option<Vec<Run>> = None;
    // The element that is skipped, and how many of the same name are open in it.
    let mut skip: Option<(String, usize)> = None;
    let mut pre = 0usize;
    let mut said = 0usize;
    while !rest.is_empty() {
        let at = rest.find('<').unwrap_or(rest.len());
        if at > 0 {
            if skip.is_none() && said < LONGEST * 4 {
                let text = unescape(&rest[..at]);
                said += text.len();
                if pre > 0 {
                    out.lines(&text);
                } else {
                    out.words(&text);
                }
            }
            rest = &rest[at..];
            continue;
        }
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.split_once("-->").map_or("", |c| c.1);
            continue;
        }
        let Some((tag, after)) = read_tag(rest) else {
            // A lone "<" is only a sign.
            if skip.is_none() {
                out.words("<");
            }
            rest = &rest[1..];
            continue;
        };
        rest = after;
        let name = tag.name.as_str();
        if let Some((skipped, open)) = &mut skip {
            if name == skipped.as_str() {
                match (tag.closes, *open) {
                    (false, _) => *open += 1,
                    (true, 0) => skip = None,
                    (true, _) => *open -= 1,
                }
            }
            continue;
        }
        if !tag.closes && !EMPTY.contains(&name) && (SILENT.contains(&name) || tag.is_hidden()) {
            skip = Some((tag.name, 0));
            continue;
        }
        if !tag.closes && body.is_none() && tag.is_quote() && length(&out.runs) > 0 {
            body = Some(std::mem::take(&mut out).runs);
        }
        if BLOCKS.contains(&name) {
            out.line(if SPACED.contains(&name) { 2 } else { 1 });
        }
        match name {
            "br" => {
                out.breaks += 1;
                out.space = false;
            }
            "li" if !tag.closes => out.words("• "),
            "td" | "th" => out.space = true,
            "pre" => pre = if tag.closes { pre.saturating_sub(1) } else { pre + 1 },
            "a" => out.link = if tag.closes { None } else { web_address(&tag.get("href")) },
            _ => {}
        }
    }
    match body {
        Some(body) => (with_links(body), with_links(out.runs)),
        None => (with_links(out.runs), Vec::new()),
    }
}

/// The tag this text starts with, and what comes after it.
fn read_tag(text: &str) -> Option<(Tag<'_>, &str)> {
    let inner = &text[1..];
    if !inner.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!' || c == '?') {
        return None;
    }
    // A ">" in quotes does not end it.
    let mut quote = None;
    let end = inner.char_indices().find(|(_, c)| {
        match (quote, *c) {
            (None, '>') => return true,
            (None, '"' | '\'') => quote = Some(*c),
            (Some(q), c) if q == c => quote = None,
            _ => {}
        }
        false
    });
    // An odd quote somewhere must not swallow the whole mail.
    let end = end.map(|e| e.0).or_else(|| inner.find('>'))?;
    let (tag, after) = (&inner[..end], &inner[end + 1..]);
    let (closes, tag) = tag.strip_prefix('/').map_or((false, tag), |t| (true, t));
    let cut = tag.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(tag.len());
    Some((Tag { name: tag[..cut].to_ascii_lowercase(), closes, attributes: &tag[cut..] }, after))
}

/// `&amp;` and the like as the signs they stand for.
pub fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let name = rest.find(';').filter(|end| *end <= 10).map(|end| &rest[..end]);
        match name.and_then(|n| Some((n.len(), sign(n)?))) {
            Some((n, c)) => {
                out.push(c);
                rest = &rest[n + 1..];
            }
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    out
}

fn sign(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code);
    }
    const NAMES: [(&str, char); 55] = [
        ("amp", '&'), ("lt", '<'), ("gt", '>'), ("quot", '"'), ("apos", '\''), ("nbsp", ' '), ("ensp", ' '), ("emsp", ' '),
        ("thinsp", ' '), ("zwnj", '\u{200C}'), ("shy", '\u{00AD}'), ("ndash", '–'), ("mdash", '—'), ("hellip", '…'),
        ("lsquo", '‘'), ("rsquo", '’'), ("sbquo", '‚'), ("ldquo", '“'), ("rdquo", '”'), ("bdquo", '„'), ("laquo", '«'),
        ("raquo", '»'), ("bull", '•'), ("middot", '·'), ("copy", '©'), ("reg", '®'), ("trade", '™'), ("euro", '€'),
        ("pound", '£'), ("yen", '¥'), ("cent", '¢'), ("sect", '§'), ("deg", '°'), ("times", '×'), ("rarr", '→'), ("larr", '←'),
        ("auml", 'ä'), ("ouml", 'ö'), ("uuml", 'ü'), ("Auml", 'Ä'), ("Ouml", 'Ö'), ("Uuml", 'Ü'), ("szlig", 'ß'), ("eacute", 'é'),
        ("egrave", 'è'), ("ecirc", 'ê'), ("agrave", 'à'), ("aacute", 'á'), ("ccedil", 'ç'), ("ntilde", 'ñ'), ("oacute", 'ó'),
        ("iacute", 'í'), ("uacute", 'ú'), ("oslash", 'ø'), ("aring", 'å'),
    ];
    NAMES.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

#[cfg(test)]
mod tests {
    use base64::engine::general_purpose::URL_SAFE;
    use serde_json::json;

    use super::*;

    fn all(runs: &[Run]) -> String {
        runs.iter().map(|r| r.text.as_str()).collect()
    }

    fn words(html: &str) -> String {
        all(&from_html(html).0)
    }

    #[test]
    fn html_becomes_words_and_nothing_else() {
        assert_eq!(words("<p>Hi&nbsp;Sam,</p><p>see   you<br>at <b>five</b>.</p>"), "Hi Sam,\n\nsee you\nat five.");
        assert_eq!(words("<ul><li>One</li><li>Two</li></ul>"), "• One\n• Two");
        assert_eq!(words("<table><tr><td>Total</td><td>12</td></tr></table>"), "Total 12");
        assert_eq!(words("<pre>a\n  b</pre>"), "a\nb");
        assert_eq!(words("5 < 6 &amp;&lt;b&gt; &unknown; &"), "5 < 6 &<b> &unknown; &");
    }

    #[test]
    fn a_mail_full_of_scripts_does_nothing() {
        let evil = r#"<html><head><title>t</title><style>p{}</style><script>alert("<p>1</p>")</script></head>
            <body onload="x()"><img src="https://track.example/1.gif" onerror="steal()">Hello
            <svg><script>2</script>3</svg><a href="javascript:alert(1)">there</a>
            <a href="tauri://localhost/x">you</a><iframe src="https://e.example"></iframe><!-- <b>4</b> -->
            <div style="display: none">hidden</div><div style="display:none"><div>x</div>y</div>.</body>"#;
        let (body, quoted) = from_html(evil);
        assert_eq!(all(&body), "Hello there you .");
        assert!(body.iter().all(|r| r.url.is_none()) && quoted.is_empty());
        // Never closed, or cut off in the middle.
        assert_eq!(words("a<script>b"), "a");
        assert_eq!(words("a <b title=\"x>y\">c</b><i title=\"z"), "a c<i title=\"z");
        assert_eq!(words("a<!-- b"), "a");
    }

    #[test]
    fn links_say_where_they_lead() {
        let (body, _) = from_html(r#"Go to <a href="https://evil.example/?a=1&amp;b=2">https://bank.example</a> now"#);
        assert_eq!(
            body,
            [
                Run { text: "Go to ".into(), url: None },
                Run { text: "https://bank.example".into(), url: Some("https://evil.example/?a=1&b=2".into()) },
                Run { text: " now".into(), url: None },
            ]
        );
        let text = "See (https://a.example/x), or http://b.example/w_(y).\nhttps:// is not one";
        let (body, _) = from_text(text);
        let urls: Vec<_> = body.iter().filter_map(|r| r.url.as_deref()).collect();
        assert_eq!(urls, ["https://a.example/x", "http://b.example/w_(y)"]);
        assert_eq!(all(&body), text);
        for bad in ["javascript:x", "file:///c:/x", "https://", "https://a b", "ms-settings:x", "https://a\"b", "data:text/html,x"] {
            assert_eq!(web_address(bad), None, "{bad}");
        }
    }

    #[test]
    fn earlier_mails_are_kept_apart() {
        let (body, quoted) = from_html(
            r#"<div>Sounds good</div><div class="gmail_quote"><div>On Monday Priya wrote:</div><blockquote>Friday?</blockquote></div>"#,
        );
        assert_eq!((all(&body).as_str(), all(&quoted).as_str()), ("Sounds good", "On Monday Priya wrote:\n\nFriday?"));
        // Only passed on.
        let (body, quoted) = from_html(r#"<div class="gmail_quote">Forwarded: hi</div>"#);
        assert!(all(&body) == "Forwarded: hi" && quoted.is_empty());

        let (body, quoted) = from_text("Yes!\n\nOn Mon, 4 May 2026 at 10:00, Priya Shah <p@x.com>\nwrote:\n\n> Friday?\n> P");
        assert_eq!(all(&body), "Yes!");
        assert!(all(&quoted).starts_with("On Mon"));
        // Answers between the lines stay where they are.
        let (body, quoted) = from_text("> Friday?\nYes\n> And lunch?\nAlso");
        assert!(all(&body).contains("Also") && quoted.is_empty());
    }

    fn full(parts: Value) -> Value {
        json!({ "id": "a1", "threadId": "a0", "internalDate": "5", "labelIds": ["INBOX", "UNREAD"], "payload": {
            "mimeType": "multipart/mixed", "filename": "",
            "headers": [
                { "name": "From", "value": "Priya <p@x.com>" }, { "name": "To", "value": "me@x.com, \"O, J\" <j@x.com>" },
                { "name": "subject", "value": "Hello" }, { "name": "Message-Id", "value": "<1@x.com>" },
            ],
            "parts": parts,
        } })
    }

    #[test]
    fn a_whole_mail() {
        let data = |s: &str| json!({ "data": URL_SAFE.encode(s), "size": s.len() });
        let m = read(&full(json!([
            { "partId": "0", "mimeType": "multipart/alternative", "filename": "", "parts": [
                { "partId": "0.0", "mimeType": "text/plain", "filename": "", "body": data("plain") },
                { "partId": "0.1", "mimeType": "text/html", "filename": "", "body": data("<b>rich</b>") },
            ] },
            { "partId": "1", "mimeType": "application/pdf", "filename": "a\u{202E}fdp.exe", "body": { "attachmentId": "x", "size": 9 } },
            { "partId": "2", "mimeType": "image/png", "filename": "logo.png", "body": { "attachmentId": "y", "size": 3 },
              "headers": [{ "name": "Content-Disposition", "value": "inline; filename=logo.png" }] },
        ])))
        .unwrap();
        assert_eq!((m.text().as_str(), m.subject.as_str(), m.message_id.as_str()), ("rich", "Hello", "<1@x.com>"));
        assert_eq!(m.html.as_deref(), Some("<b>rich</b>"));
        // The HTML does not show the logo, so it is listed.
        assert_eq!(
            m.files,
            [
                Attached { part: "1".into(), name: "afdp.exe".into(), size: 9 },
                Attached { part: "2".into(), name: "logo.png".into(), size: 3 },
            ]
        );
        assert!(m.pictures.is_empty());
        assert_eq!((m.to.len(), m.reply_to[0].address.as_str(), m.unread, m.sent), (2, "p@x.com", true, false));

        // Only a picture in the HTML.
        let m = read(&full(json!([
            { "mimeType": "text/plain", "filename": "", "body": data("words") },
            { "mimeType": "text/html", "filename": "", "body": data("<img src=x>") },
        ])))
        .unwrap();
        assert_eq!(m.text(), "words");
        assert!(read(&full(json!([]))).unwrap().body.is_empty());
    }

    #[test]
    fn pictures_in_the_text_are_no_files() {
        let html = r#"<img src="cid:Logo@x"><img src='cid:a%40b'>"#;
        let picture = |part: &str, cid: &str| {
            json!({ "partId": part, "mimeType": "image/png", "filename": "p.png", "body": { "attachmentId": "y", "size": 3 },
                "headers": [{ "name": "Content-ID", "value": cid }] })
        };
        let m = read(&full(json!([
            { "mimeType": "text/html", "filename": "", "body": { "data": URL_SAFE.encode(html) } },
            picture("1", "<logo@X>"), picture("2", "<a@b>"), picture("3", "<other@x>"),
        ])))
        .unwrap();
        assert_eq!(m.pictures.iter().map(|p| p.part.as_str()).collect::<Vec<_>>(), ["1", "2"]);
        assert_eq!(m.files.iter().map(|f| f.part.as_str()).collect::<Vec<_>>(), ["3"]);
    }

    #[test]
    fn old_encodings() {
        assert_eq!(to_text(b"caf\xe9", "text/plain; charset=\"iso-8859-1\""), "café");
        assert_eq!(to_text(b"\xcf\xf0", "text/plain; charset=windows-1251"), "Пр");
        assert_eq!(to_text(b"\x80 5", "text/plain"), "€ 5");
        assert_eq!(decode("YQ").as_deref(), Some(&b"a"[..]));
        assert_eq!(decode("YQ==").as_deref(), Some(&b"a"[..]));
    }

    #[test]
    fn long_and_broken_mails() {
        let (mut body, _) = from_html(&format!("<p>{}</p>", "wort ".repeat(60_000)));
        assert!(shorten(&mut body) && length(&body) <= LONGEST);
        assert_eq!(words(&("<div>".repeat(50_000) + "x")), "x");
        for odd in ["<", "<a", "<a href", "<a href=", "<a href='", "</", "&#x110000;", "&#xZ;", "<é>", "<a é=1 href=x>", "<a =é>"] {
            let _ = from_html(odd);
        }
    }
}
