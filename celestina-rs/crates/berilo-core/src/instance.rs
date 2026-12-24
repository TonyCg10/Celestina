//! Berilo's single-instance channel: one line in, one line out, over a
//! Unix socket in `$XDG_RUNTIME_DIR/berilo` (0700). Another launch hands
//! its URL over; `berilo-pinentry` asks whether its nonce may prompt (7.3).

use std::path::{Path, PathBuf};

pub const DIR: &str = "berilo";
pub const SOCKET: &str = "instancia";
/// Longest request or reply line, line end included.
pub const MAX_LINE: usize = 8 * 1024;
const MAX_EMAIL: usize = 254;

pub fn socket_path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join(DIR).join(SOCKET)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Open this address (or a new window, empty) in the running Berilo.
    Open(String),
    /// May the pinentry holding this nonce prompt?
    Pin(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Ok,
    /// Yes, for the vault of this email.
    Yes(String),
    No,
}

fn clean(s: &str) -> bool {
    !s.chars().any(char::is_control)
}

impl Request {
    pub fn parse(line: &str) -> Option<Self> {
        let line = line.strip_suffix('\n').unwrap_or(line);
        if line.len() >= MAX_LINE || !clean(line) {
            return None;
        }
        if let Some(nonce) = line.strip_prefix("pin ") {
            let ok = nonce.len() == 32
                && nonce
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
            return ok.then(|| Self::Pin(nonce.to_owned()));
        }
        if line == "abrir" {
            return Some(Self::Open(String::new()));
        }
        line.strip_prefix("abrir ")
            .map(|url| Self::Open(url.to_owned()))
    }

    pub fn line(&self) -> String {
        match self {
            Self::Open(url) if url.is_empty() => "abrir\n".to_owned(),
            Self::Open(url) => format!("abrir {url}\n"),
            Self::Pin(nonce) => format!("pin {nonce}\n"),
        }
    }
}

impl Reply {
    pub fn parse(line: &str) -> Option<Self> {
        let line = line.strip_suffix('\n').unwrap_or(line);
        match line {
            "ok" => Some(Self::Ok),
            "no" => Some(Self::No),
            _ => line
                .strip_prefix("si ")
                .filter(|e| !e.is_empty() && e.len() <= MAX_EMAIL && clean(e))
                .map(|e| Self::Yes(e.to_owned())),
        }
    }

    pub fn line(&self) -> String {
        match self {
            Self::Ok => "ok\n".to_owned(),
            Self::No => "no\n".to_owned(),
            Self::Yes(email) if email.len() <= MAX_EMAIL && clean(email) => format!("si {email}\n"),
            Self::Yes(_) => "no\n".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_round_trip_and_junk_is_refused() {
        let pin = Request::Pin("0123456789abcdef0123456789abcdef".into());
        assert_eq!(Request::parse(&pin.line()), Some(pin));
        assert_eq!(
            Request::parse("abrir https://a.example/\n"),
            Some(Request::Open("https://a.example/".into()))
        );
        assert_eq!(
            Request::parse("abrir\n"),
            Some(Request::Open(String::new()))
        );
        assert_eq!(Request::parse("pin ABC\n"), None);
        assert_eq!(Request::parse("abrir a\u{7}b"), None);
        assert_eq!(Reply::parse("si a@b.c\n"), Some(Reply::Yes("a@b.c".into())));
        assert_eq!(Reply::parse("si \n"), None);
        assert_eq!(Reply::Yes("a\nsi x".into()).line(), "no\n");
    }
}
