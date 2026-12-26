//! The single-instance hand-off: a second launch raises the running window and exits; and the ways to
//! raise Hematita from the Inicio page and Malaquita from an AppImage's profile.

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use celestina_app::activation::{self, Handoff};
use celestina_core::activation::{self as bus, ActivationName, Owner};

use crate::{
    args::{profile_of, valid_key, valid_pkgbase, Open},
    message::{Message, Section},
};

/// Barita's bus name and app id.
pub const NAME: ActivationName = bus::BARITA;

/// How long the call to a running Hematita may take.
const HAND_OFF: Duration = Duration::from_secs(3);

/// The object path prefixes that carry what a launch asks for through the hand-off, which only moves
/// paths: an application key (Conexiones), a page slug, and a package base (the review sheet).
const APP_PREFIX: &str = "/calisto-app";
const PAGE_PREFIX: &str = "/calisto-page";
const PKG_PREFIX: &str = "/calisto-pkg";
/// The path that stands for `--area quarantine` in the hand-off.
const QUARANTINE_PATH: &str = "/calisto-area/quarantine";

/// Claims [`NAME`] before any window exists. A running instance takes this launch (with `target`,
/// the place its words named, if any) and the process exits 0 here; `None` means
/// the bus could not settle it (said on stderr) and the launch goes on alone.
pub fn claim(raise: &Handoff<Message>, target: Option<&Open>) -> Option<Owner> {
    let paths: Vec<PathBuf> = target.map(path_of).into_iter().collect();
    activation::serve(NAME, raise, &paths, || Message::Activate, open)
}

/// The object [`claim`] serves, without the bus: the tests' way to reach Barita's own hand-off.
#[cfg(test)]
pub fn served(raise: &Handoff<Message>) -> Box<dyn bus::Activatable> {
    activation::served(raise, || Message::Activate, open)
}

/// What a hand-off with `paths` asks for: the place the first path names, or only a raise. Any
/// other path is ignored.
fn open(paths: Vec<PathBuf>) -> Message {
    paths
        .first()
        .and_then(|path| open_of(path))
        .map_or(Message::Activate, Message::Open)
}

/// The path that stands for `target`.
pub fn path_of(target: &Open) -> PathBuf {
    match target {
        Open::App(key) => app_path(key),
        Open::Profile(name) => app_path(&format!("calisto:{name}")),
        Open::Page(section) => Path::new(PAGE_PREFIX).join(section.slug()),
        Open::Pkg(base) => pkg_path(base),
        Open::Quarantine => PathBuf::from(QUARANTINE_PATH),
    }
}

/// The place a path stands for, if it is one of [`path_of`]'s and its word is valid.
pub fn open_of(path: &Path) -> Option<Open> {
    if path == Path::new(QUARANTINE_PATH) {
        return Some(Open::Quarantine);
    }
    if let Some(key) = app_of(path) {
        return Some(match profile_of(&key) {
            Some(name) => Open::Profile(name.to_owned()),
            None => Open::App(key),
        });
    }
    if let Some(word) = single(path, PAGE_PREFIX) {
        return Section::from_name(word.to_str()?).map(Open::Page);
    }
    single(path, PKG_PREFIX)
        .and_then(|part| decode(part.to_str()?))
        .filter(|base| valid_pkgbase(base))
        .map(Open::Pkg)
}

/// The one path part after `prefix`, when the path is exactly that.
fn single<'a>(path: &'a Path, prefix: &str) -> Option<&'a std::ffi::OsStr> {
    let rest = path.strip_prefix(prefix).ok()?;
    let mut parts = rest.components();
    let part = parts.next()?;
    parts.next().is_none().then_some(part.as_os_str())
}

/// The path that stands for the review sheet of package base `base`.
pub fn pkg_path(base: &str) -> PathBuf {
    Path::new(PKG_PREFIX).join(encode(base))
}

/// The path that stands for application `key`.
pub fn app_path(key: &str) -> PathBuf {
    Path::new(APP_PREFIX).join(encode(key))
}

/// The key a path stands for, if it is one of [`app_path`]'s and the key is valid.
pub fn app_of(path: &Path) -> Option<String> {
    decode(single(path, APP_PREFIX)?.to_str()?).filter(|key| valid_key(key))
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

/// Starts Malaquita on its installed page; a running one takes the launch.
///
/// # Errors
///
/// Malaquita could not start; the text is for a notice's log line.
pub fn open_malaquita() -> Result<(), String> {
    let mut child = Command::new("malaquita")
        .args(["--page", "instalados"])
        .spawn()
        .map_err(|error| format!("malaquita: {error}"))?;
    // Waited for on a thread, so no zombie is left per click.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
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
            Message::Open(Open::App(key)) if key == "exe:/usr/bin/x"
        ));
    }

    #[test]
    fn the_quarantine_goes_through_the_hand_off() {
        assert!(matches!(
            open(vec![path_of(&Open::Quarantine)]),
            Message::Open(Open::Quarantine)
        ));
    }

    #[test]
    fn a_profile_goes_through_the_hand_off_by_name_or_id() {
        let target = Open::Profile("mpv".to_owned());
        assert_eq!(open_of(&path_of(&target)), Some(target.clone()));
        assert_eq!(open_of(&app_path("org.calisto.run.mpv")), Some(target));
    }

    #[test]
    fn a_page_and_a_package_go_through_the_hand_off_too() {
        for section in Section::ALL {
            let path = path_of(&Open::Page(section));
            assert_eq!(open_of(&path), Some(Open::Page(section)), "{path:?}");
        }
        for base in ["it87-dkms-git", "lib32-libxslt", "a@b_c+d.e"] {
            let path = pkg_path(base);
            assert_eq!(path.components().count(), 3, "{path:?}");
            assert_eq!(open_of(&path), Some(Open::Pkg(base.to_owned())), "{base}");
        }
        assert!(matches!(
            open(vec![pkg_path("example-bin")]),
            Message::Open(Open::Pkg(base)) if base == "example-bin"
        ));
        assert!(matches!(
            open(vec![path_of(&Open::Page(Section::Reviews))]),
            Message::Open(Open::Page(Section::Reviews))
        ));
    }

    #[test]
    fn a_path_that_names_no_page_or_package_is_only_a_raise() {
        for other in [
            "/calisto-area",
            "/calisto-area/scans",
            "/calisto-page",
            "/calisto-page/nowhere",
            "/calisto-page/aur/x",
            "/calisto-pkg",
            "/calisto-pkg/%2Fetc",
            "/calisto-pkg/-rf",
            "/calisto-pkg/.hidden",
            "/calisto-pkg/a/b",
            "/calisto-pkg/%0A",
            "/calisto-pkg/%zz",
        ] {
            assert_eq!(open_of(Path::new(other)), None, "{other}");
            assert!(
                matches!(open(vec![PathBuf::from(other)]), Message::Activate),
                "{other}"
            );
        }
    }
}
