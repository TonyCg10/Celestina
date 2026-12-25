//! The single-instance hand-off: a second launch raises the running window and exits; and the way to
//! raise Hematita from the Inicio page.

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use celestina_app::activation::{self, Handoff};
use celestina_core::activation::{self as bus, ActivationName, Owner};

use crate::{app::Message, args::valid_key};

/// Barita's bus name and app id.
pub const NAME: ActivationName = bus::BARITA;

/// How long the call to a running Hematita may take.
const HAND_OFF: Duration = Duration::from_secs(3);

/// The object path prefix that carries an application key through the hand-off, which only moves paths.
const APP_PREFIX: &str = "/calisto-app";

/// Claims [`NAME`] before any window exists. A running instance takes this launch (with `app`, the
/// key `--app` named, if any) and the process exits 0 here; `None` means the bus could not settle
/// it (said on stderr) and the launch goes on alone.
pub fn claim(raise: &Handoff<Message>, app: Option<&str>) -> Option<Owner> {
    let paths: Vec<PathBuf> = app.map(app_path).into_iter().collect();
    activation::serve(NAME, raise, &paths, || Message::Activate, open)
}

/// The object [`claim`] serves, without the bus: the tests' way to reach Barita's own hand-off.
#[cfg(test)]
pub fn served(raise: &Handoff<Message>) -> Box<dyn bus::Activatable> {
    activation::served(raise, || Message::Activate, open)
}

/// What a hand-off with `paths` asks for: the application the first path names, or only a raise.
/// Any other path is ignored.
fn open(paths: Vec<PathBuf>) -> Message {
    paths
        .first()
        .and_then(|path| app_of(path))
        .map_or(Message::Activate, Message::OpenApp)
}

/// The path that stands for application `key`.
pub fn app_path(key: &str) -> PathBuf {
    Path::new(APP_PREFIX).join(encode(key))
}

/// The key a path stands for, if it is one of [`app_path`]'s and the key is valid.
pub fn app_of(path: &Path) -> Option<String> {
    let rest = path.strip_prefix(APP_PREFIX).ok()?;
    let mut parts = rest.components();
    let part = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    decode(part.as_os_str().to_str()?).filter(|key| valid_key(key))
}

/// Percent-encodes everything but ASCII letters, digits, `-` and `_`: no `/`, no `.`, so one path part.
fn encode(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for byte in key.bytes() {
        if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let pair = text.get(at + 1..at + 3)?;
            out.push(u8::from_str_radix(pair, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Raises Hematita, or starts it when nobody owns its name. Hematita takes no section argument
/// (`hematita/src/args.rs` reads only the common words and a folder), so it opens as it was.
///
/// # Errors
///
/// The bus failed or Hematita could not start; the text is for a notice's log line.
pub fn open_hematita() -> Result<(), String> {
    match bus::open_in(bus::HEMATITA, &[], HAND_OFF) {
        Ok(true) => Ok(()),
        Ok(false) => {
            let mut child = Command::new("hematita")
                .spawn()
                .map_err(|error| format!("hematita: {error}"))?;
            // Waited for on a thread, so no zombie is left per click.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_goes_through_the_hand_off_path_and_back() {
        for key in [
            "exe:/usr/bin/x",
            "user:a@b.service",
            "%",
            "a b",
            "..",
            "\u{f1}and\u{fa}/%2F",
            "flatpak:org.mozilla.firefox",
        ] {
            let path = app_path(key);
            assert!(path.starts_with(APP_PREFIX));
            assert_eq!(path.components().count(), 3, "{path:?}");
            assert_eq!(app_of(&path).as_deref(), Some(key), "{key}");
        }
    }

    #[test]
    fn only_the_apps_prefix_is_read() {
        for other in [
            "/home/toni/file",
            "/calisto-app",
            "/calisto-app/a/b",
            "/calisto-app/%zz",
            "/calisto-app/%C3",
            "/calisto-app/%0A",
            "/calisto-applications/a",
        ] {
            assert_eq!(app_of(Path::new(other)), None, "{other}");
        }
        assert!(matches!(
            open(vec![PathBuf::from("/tmp/x")]),
            Message::Activate
        ));
        assert!(matches!(open(Vec::new()), Message::Activate));
        assert!(matches!(
            open(vec![app_path("exe:/usr/bin/x")]),
            Message::OpenApp(key) if key == "exe:/usr/bin/x"
        ));
    }
}
