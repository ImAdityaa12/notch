//! Writes a mail the way it travels (RFC 5322 and MIME). Whatever is typed or
//! was in the mail being answered, no line of it can become a header.

use base64::{engine::general_purpose::STANDARD, Engine};

use super::sync::plain;

/// So many bytes of text go in one piece of an encoded header, which keeps its
/// lines under the 78 characters they should have.
const WORD: usize = 42;

pub struct File {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub struct Letter {
    /// The name Gmail sends with. May be empty.
    pub name: String,
    pub from: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub text: String,
    pub files: Vec<File>,
    /// The Message-ID of the mail this answers, and the ones before it.
    pub answers: String,
    pub references: String,
    /// Tells this mail apart in the Sent folder.
    pub mark: String,
}

/// The header that holds the mark.
pub const MARK: &str = "X-Notch-Id";

/// An address someone typed or picked: `priya@example.com` or with a name,
/// `Priya <priya@example.com>`. None when it cannot be one.
pub fn address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let bare = match typed.rsplit_once('<') {
        Some((_, rest)) => rest.strip_suffix('>')?,
        None => typed,
    };
    let (local, domain) = bare.rsplit_once('@')?;
    let good = |s: &str, more: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c));
    let dots = |s: &str| !s.starts_with('.') && !s.ends_with('.') && !s.contains("..");
    let right = good(local, ".!#$%&'*+-/=?^_`{|}~") && good(domain, ".-") && dots(local) && dots(domain) && domain.contains('.');
    (right && bare.len() <= 254).then(|| bare.to_string())
}

impl Letter {
    /// The finished mail. Only ASCII, with lines of a safe length.
    pub fn write(&self, boundary: &str) -> String {
        let mut out = String::new();
        let mut put = |name: &str, value: &str| {
            if !value.is_empty() {
                out.push_str(&format!("{name}: {value}\r\n"));
            }
        };
        let list = |all: &[String]| all.iter().filter_map(|a| address(a)).collect::<Vec<_>>().join(",\r\n ");
        let from = address(&self.from).unwrap_or_default();
        let name = plain(&self.name, 100);
        put("From", &if name.is_empty() { from } else { format!("{}\r\n <{from}>", encoded(&name)) });
        put("To", &list(&self.to));
        put("Cc", &list(&self.cc));
        put("Bcc", &list(&self.bcc));
        put("Subject", &encoded(&plain(&self.subject, 900)));
        let answers = ids(&self.answers);
        // The newest twenty are enough to find the conversation.
        let mut before = ids(&self.references);
        before.retain(|id| !answers.contains(id));
        before.drain(..before.len().saturating_sub(20));
        before.extend(answers.iter().cloned());
        put("In-Reply-To", &answers.join(" "));
        put("References", &before.join("\r\n "));
        put(MARK, &plain(&self.mark, 60));
        put("MIME-Version", "1.0");
        let text = format!(
            "Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}",
            wrapped(self.text.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes())
        );
        if self.files.is_empty() {
            return out + &text;
        }
        out.push_str(&format!("Content-Type: multipart/mixed; boundary=\"{boundary}\"\r\n\r\n--{boundary}\r\n{text}"));
        for f in &self.files {
            let name = file_name(&f.name);
            // The plain name for old programs, the real one for the rest.
            let simple: String = name.chars().map(|c| if c.is_ascii() { c } else { '_' }).collect();
            out.push_str(&format!(
                "--{boundary}\r\nContent-Type: application/octet-stream\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment; filename=\"{simple}\";\r\n filename*=UTF-8''{}\r\n\r\n{}",
                super::oauth::encode(&name),
                wrapped(&f.bytes)
            ));
        }
        out + &format!("--{boundary}--\r\n")
    }
}

/// The `<...@...>` parts of a header, nothing else.
fn ids(header: &str) -> Vec<String> {
    header
        .split_whitespace()
        .filter(|id| id.len() <= 500 && id.starts_with('<') && id.ends_with('>') && id.contains('@') && id.bytes().all(|b| b.is_ascii_graphic()))
        .map(String::from)
        .collect()
}

/// Header text: as it is when that is safe, else in pieces of base64 that each
/// hold whole characters.
fn encoded(text: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || " .-_!?:/#'&+%".contains(c);
    if text.len() <= WORD && !text.contains("=?") && text.chars().all(safe) {
        return text.into();
    }
    let mut words = vec![String::new()];
    for c in text.chars() {
        if words[words.len() - 1].len() + c.len_utf8() > WORD {
            words.push(String::new());
        }
        let last = words.len() - 1;
        words[last].push(c);
    }
    words.iter().map(|w| format!("=?UTF-8?B?{}?=", STANDARD.encode(w))).collect::<Vec<_>>().join("\r\n ")
}

fn wrapped(bytes: &[u8]) -> String {
    // 57 bytes are 76 letters.
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + bytes.len() / 28 + 8);
    for line in bytes.chunks(57) {
        STANDARD.encode_string(line, &mut out);
        out.push_str("\r\n");
    }
    out
}

/// A name for a file on this PC or in a mail: no folders, nothing Windows
/// treats specially, and no text that runs backwards to hide what it ends in.
pub fn file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let safe: String = plain(last, 150).chars().map(|c| if "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let safe = safe.trim_matches(|c: char| c == '.' || c == ' ');
    let stem = safe.split('.').next().unwrap_or_default().to_uppercase();
    let number = |p: &str| stem.strip_prefix(p).is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()));
    if safe.is_empty() {
        "Attachment".into()
    } else if ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || number("COM") || number("LPT") {
        format!("_{safe}")
    } else {
        safe.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter() -> Letter {
        Letter {
            from: "me@x.com".into(),
            to: vec!["Priya <p@y.com>".into(), "j@z.com".into()],
            subject: "Hello".into(),
            text: "Hi\nthere".into(),
            ..Letter::default()
        }
    }

    #[test]
    fn addresses() {
        assert_eq!(address(" Priya Shah <p.s+a@mail.example.com> ").as_deref(), Some("p.s+a@mail.example.com"));
        assert_eq!(address("a@b.co").as_deref(), Some("a@b.co"));
        for bad in ["", "a", "a@b", "a b@c.de", "a@b.c, d@e.fg", "a@b.co\r\nBcc: x@y.zz", "<a@b.co", ".a@b.co", "a@b..co", "a@@b.co"] {
            assert_eq!(address(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_simple_mail() {
        let mail = letter().write("b");
        let (head, body) = mail.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("From: me@x.com\r\nTo: p@y.com,\r\n j@z.com\r\nSubject: Hello\r\n"));
        assert!(!head.contains("Cc") && !head.contains("In-Reply-To"));
        assert_eq!(STANDARD.decode(body.trim()).unwrap(), b"Hi\r\nthere");
    }

    #[test]
    fn nothing_typed_becomes_a_header() {
        let mail = Letter {
            name: "Me\r\nBcc: a@b.co".into(),
            subject: "x\r\nBcc: evil@x.com\r\n\r\nbody".into(),
            cc: vec!["a@b.co\r\nBcc: evil@x.com".into()],
            answers: "<1@x>\r\nBcc: evil@x.com".into(),
            references: "<0@x> junk".into(),
            mark: "m\r\nBcc: q".into(),
            ..letter()
        }
        .write("b");
        let head = mail.split_once("\r\n\r\n").unwrap().0;
        assert!(!head.lines().any(|l| l.to_lowercase().starts_with("bcc")), "{head}");
        assert!(head.contains("In-Reply-To: <1@x>\r\nReferences: <0@x>\r\n <1@x>\r\n"));
    }

    #[test]
    fn other_letters_and_long_lines() {
        let subject = "Größe 😀 ".repeat(20);
        let mail = Letter { subject: subject.clone(), name: "Žofie".into(), ..letter() }.write("b");
        assert!(mail.is_ascii() && mail.lines().all(|l| l.len() <= 78), "{mail}");
        let head = mail.split("Subject: ").nth(1).unwrap().split("\r\nMIME").next().unwrap();
        let back: String = head
            .split("\r\n ")
            .map(|w| w.strip_prefix("=?UTF-8?B?").unwrap().strip_suffix("?=").unwrap())
            .map(|w| String::from_utf8(STANDARD.decode(w).unwrap()).unwrap())
            .collect();
        assert_eq!(back, subject.trim());
    }

    #[test]
    fn files_go_along() {
        let files = vec![File { name: "Übersicht \"1\".pdf".into(), bytes: vec![7; 200] }];
        let mail = Letter { files, ..letter() }.write("mark");
        assert_eq!(mail.matches("--mark").count(), 3);
        assert!(mail.ends_with("--mark--\r\n") && mail.is_ascii());
        assert!(mail.contains("filename=\"_bersicht _1_.pdf\""));
        let data = mail.rsplit("\r\n\r\n").next().unwrap().split("--mark--").next().unwrap().replace("\r\n", "");
        assert_eq!(STANDARD.decode(data).unwrap(), vec![7; 200]);
    }

    #[test]
    fn safe_file_names() {
        assert_eq!(file_name("..\\..\\Startup\\run.bat"), "run.bat");
        assert_eq!(file_name("a/b/c.txt "), "c.txt");
        assert_eq!(file_name("invoice\u{202E}fdp.exe"), "invoicefdp.exe");
        assert_eq!(file_name("x:y|z?.pdf"), "x_y_z_.pdf");
        assert_eq!((file_name("con.txt").as_str(), file_name("..").as_str(), file_name("COM1").as_str()), ("_con.txt", "Attachment", "_COM1"));
    }
}
