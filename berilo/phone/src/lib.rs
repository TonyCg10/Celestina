//! Send to phone (threat model 6.12): the address that may leave, the image
//! cache under `~/.cache/berilo/telefono/` and the downloads that fill it.
//! The functions that touch the disk block: call them from a worker.

#![forbid(unsafe_code)]

use std::{
    ffi::OsStr,
    fs::{self, DirBuilder, Permissions},
    io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use berilo_gallery::{file_name, Claim};
use url::Url;

/// How long a cached image is kept.
pub const KEEP: Duration = Duration::from_secs(60 * 60);
/// How long a download may stay unasked before it counts as failed.
pub const UNANSWERED: Duration = Duration::from_secs(30);
/// Longest address sent: the phone drops a longer text (the wire's bound).
const ADDRESS_MOST: usize = 4096;
/// Characters of a device's name that are shown.
const NAME_MOST: usize = 40;
/// Downloads waited for at once; the oldest goes first.
const FLIGHTS_MOST: usize = 8;

/// A connected phone, as the menu and the notices name it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
}

impl Device {
    /// The name is the phone's own word: one line, cut.
    pub fn new(id: String, name: &str) -> Self {
        let name = name
            .chars()
            .filter(|c| !c.is_control())
            .take(NAME_MOST)
            .collect();
        Self { id, name }
    }
}

/// `url` if it may go to the phone: `http(s)`, without credentials.
pub fn address(url: &str) -> Option<&str> {
    if url.len() > ADDRESS_MOST {
        return None;
    }
    let parsed = Url::parse(url).ok()?;
    let web = matches!(parsed.scheme(), "http" | "https");
    let anonymous = parsed.username().is_empty() && parsed.password().is_none();
    (web && anonymous).then_some(url)
}

/// The cache folder, from `XDG_CACHE_HOME` or else `HOME`.
pub fn cache_dir(xdg: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    let absolute = |value: &OsStr| Some(PathBuf::from(value)).filter(|p| p.is_absolute());
    xdg.and_then(absolute)
        .or_else(|| home.and_then(absolute).map(|h| h.join(".cache")))
        .map(|base| base.join("berilo/telefono"))
}

/// Makes the folder, private and no link, and removes what an earlier run
/// left past its time.
pub fn prepare(dir: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotADirectory, "not a folder"));
    }
    fs::set_permissions(dir, Permissions::from_mode(0o700))?;
    sweep(dir, SystemTime::now());
    Ok(())
}

/// Removes the files of `dir` written [`KEEP`] before `now` or earlier.
pub fn sweep(dir: &Path, now: SystemTime) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let old = entry.metadata().is_ok_and(|m| {
            m.is_file()
                && m.modified()
                    .is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age >= KEEP))
        });
        if old {
            // Gone already or not removable: the next sweep sees it again.
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[derive(Debug)]
struct Flight {
    view: u64,
    url: String,
    to: Device,
    asked: Instant,
    download: Option<u32>,
    mime: String,
    path: Option<PathBuf>,
}

/// An image whose download ended, whole or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landed {
    pub to: Device,
    pub path: PathBuf,
    pub mime: String,
}

/// The images on their way to a phone and the files kept for them. Dropping it
/// removes those files.
#[derive(Debug, Default)]
pub struct Images {
    flights: Vec<Flight>,
    files: Vec<(PathBuf, Instant)>,
}

impl Images {
    /// The person asked to send the image at `url` of `view`.
    pub fn ask(&mut self, view: u64, url: &str, to: Device, now: Instant) {
        if self.flights.len() >= FLIGHTS_MOST {
            self.flights.remove(0);
        }
        self.flights.push(Flight {
            view,
            url: url.to_owned(),
            to,
            asked: now,
            download: None,
            mime: String::new(),
            path: None,
        });
    }

    /// The download `id` of `url`, first asked as `original`, starts. The
    /// `Device` comes with a [`Claim::Drop`]: an answer that is no image.
    pub fn claim(
        &mut self,
        view: u64,
        id: u32,
        url: &str,
        original: &str,
        suggested: &str,
        mime: &str,
    ) -> (Claim, Option<Device>) {
        let Some(at) = self.waiting(view, |u| u == original || u == url) else {
            return (Claim::Other, None);
        };
        match file_name(suggested, mime) {
            Some(name) => {
                self.flights[at].download = Some(id);
                self.flights[at].mime = mime.to_owned();
                (Claim::Take(name), None)
            }
            None => (Claim::Drop, Some(self.flights.remove(at).to)),
        }
    }

    fn waiting(&self, view: u64, is: impl Fn(&str) -> bool) -> Option<usize> {
        self.flights
            .iter()
            .position(|f| f.view == view && f.download.is_none() && is(&f.url))
    }

    /// `url` gets no download at all.
    pub fn refused(&mut self, view: u64, url: &str) -> Option<Device> {
        let at = self.waiting(view, |u| u == url)?;
        Some(self.flights.remove(at).to)
    }

    fn flying(&self, id: u32) -> Option<usize> {
        self.flights.iter().position(|f| f.download == Some(id))
    }

    /// `path` was reserved for download `id`. `false`: nobody wants it now.
    pub fn reserved(&mut self, id: u32, path: &Path) -> bool {
        let Some(at) = self.flying(id) else {
            return false;
        };
        let until = self.flights[at].asked + KEEP;
        self.flights[at].path = Some(path.to_owned());
        // A name freed by a sweep or a failure is this file's now.
        self.files.retain(|(kept, _)| kept != path);
        self.files.push((path.to_owned(), until));
        true
    }

    /// Download `id` is over, or gets no file. `None`: it is not one of these.
    pub fn ended(&mut self, id: u32) -> Option<(Device, Option<Landed>)> {
        let at = self.flying(id)?;
        let flight = self.flights.remove(at);
        let landed = flight.path.map(|path| Landed {
            to: flight.to.clone(),
            path,
            mime: flight.mime,
        });
        Some((flight.to, landed))
    }

    /// The page of `view` is gone: its downloads are waited for no longer.
    pub fn gone(&mut self, view: u64) {
        self.flights.retain(|f| f.view != view);
    }

    /// The downloads the engine never asked about.
    pub fn give_up(&mut self, now: Instant) -> Vec<Device> {
        let mut failed = Vec::new();
        self.flights.retain(|f| {
            let late = f.download.is_none() && now.duration_since(f.asked) >= UNANSWERED;
            if late {
                failed.push(f.to.clone());
            }
            !late
        });
        failed
    }

    /// The files whose time is up, for the caller to remove.
    pub fn expire(&mut self, now: Instant) -> Vec<PathBuf> {
        let mut due = Vec::new();
        self.files.retain(|(path, until)| {
            let over = now >= *until;
            if over {
                due.push(path.clone());
            }
            !over
        });
        due
    }
}

impl Drop for Images {
    fn drop(&mut self) {
        // The loop is over: no worker is left to hand this to.
        for (path, _) in &self.files {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel() -> Device {
        Device::new("a1".into(), "Pixel")
    }

    #[test]
    fn a_credentialed_address_is_refused() {
        for refused in [
            "https://user:secret@a.example/x",
            "https://user@a.example/x",
            "http://:secret@a.example/x",
            "file:///etc/passwd",
            "data:text/plain,a",
            "javascript:alert(1)",
        ] {
            assert_eq!(address(refused), None, "{refused}");
        }
        assert_eq!(
            address("https://a.example/x@y?q=@"),
            Some("https://a.example/x@y?q=@")
        );
        let long = format!("https://a.example/{}", "a".repeat(ADDRESS_MOST));
        assert_eq!(address(&long), None);
    }

    #[test]
    fn the_cached_image_is_removed() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("berilo-phone-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = cache_dir(Some(root.as_os_str()), None).ok_or("no folder")?;
        prepare(&dir)?;
        assert_eq!(fs::metadata(&dir)?.permissions().mode() & 0o777, 0o700);
        let now = Instant::now();
        let cached = |images: &mut Images, id: u32, name: &str| -> io::Result<PathBuf> {
            let url = format!("https://a.example/{name}");
            images.ask(1, &url, pixel(), now);
            let (claim, _) = images.claim(1, id, &url, &url, name, "image/png");
            assert_eq!(claim, Claim::Take(name.to_owned()));
            let path = dir.join(name);
            fs::write(&path, "x")?;
            assert!(images.reserved(id, &path));
            Ok(path)
        };
        // After an hour.
        let mut images = Images::default();
        let path = cached(&mut images, 1, "a.png")?;
        assert!(images
            .expire(now + KEEP - Duration::from_secs(1))
            .is_empty());
        assert_eq!(images.expire(now + KEEP), std::slice::from_ref(&path));
        // A name used again keeps its new time.
        let mut again = Images::default();
        cached(&mut again, 3, "d.png")?;
        again.ask(1, "https://a.example/d.png", pixel(), now + KEEP);
        again.claim(1, 4, "https://a.example/d.png", "", "d.png", "image/png");
        assert!(again.reserved(4, &dir.join("d.png")));
        assert!(again.expire(now + KEEP).is_empty());
        // At exit.
        let path = cached(&mut images, 2, "b.png")?;
        drop(images);
        assert!(!path.exists());
        // Left by a run that did not end well.
        let left = dir.join("c.png");
        fs::write(&left, "x")?;
        sweep(&dir, SystemTime::now());
        assert!(left.exists());
        sweep(&dir, SystemTime::now() + KEEP);
        assert!(!left.exists());
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn only_an_awaited_image_answer_is_taken() {
        let (mut images, now) = (Images::default(), Instant::now());
        let url = "https://a.example/a";
        images.ask(1, url, pixel(), now);
        let other = images.claim(2, 1, url, url, "a", "image/png");
        assert_eq!(other, (Claim::Other, None), "another page's");
        let page = images.claim(1, 1, url, url, "a.html", "text/html");
        assert_eq!(page, (Claim::Drop, Some(pixel())));
        images.ask(1, url, pixel(), now);
        assert_eq!(images.refused(1, url), Some(pixel()));
        images.ask(1, url, pixel(), now);
        assert!(images.give_up(now).is_empty());
        assert_eq!(images.give_up(now + UNANSWERED), [pixel()]);
        assert!(!images.reserved(9, Path::new("/nowhere")));
    }

    #[test]
    fn a_device_name_is_one_short_line() {
        let name = format!("Pix\nel{}", "x".repeat(100));
        let device = Device::new("a1".into(), &name);
        assert!(device.name.starts_with("Pixel"));
        assert_eq!(device.name.chars().count(), NAME_MOST);
    }
}
