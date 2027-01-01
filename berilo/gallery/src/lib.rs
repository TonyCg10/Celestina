//! The gallery download of a page's images (threat model 6.6): what of a page's list is taken, the
//! size filter and the choice, the folder and file names, and the queue one press starts.

use std::{
    collections::{HashSet, VecDeque},
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use berilo_core::{download::safe_name_as, site};
use berilo_zoom::nameable_from;
use url::Url;

/// Addresses taken of a page's list, and the longest one.
pub const MOST: usize = 500;
pub const URL_MAX: usize = 4096;
/// Rows of a page's list that are read at all.
const READ_MOST: usize = 4 * MOST;
/// Downloads under way at once.
pub const AT_ONCE: usize = 4;
/// How long a started address may stay without a download or a refusal: the
/// engine drops some (a listed host on a redirect) without a word.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(60);
/// The smallest longer side shown, px, in the order the filter button goes
/// through them; 0 shows all.
pub const SIZES: [u32; 4] = [600, 1200, 0, 200];
/// The folder of a page with no usable host.
const NO_SITE: &str = "images";
/// The image types a gallery keeps, with the extensions each goes by. SVG is
/// left out: opened, it runs script.
const TYPES: [(&str, &[&str]); 6] = [
    ("image/jpeg", &["jpg", "jpeg"]),
    ("image/png", &["png"]),
    ("image/gif", &["gif"]),
    ("image/webp", &["webp"]),
    ("image/avif", &["avif"]),
    ("image/bmp", &["bmp"]),
];

/// An image of the page, by the page's word. A side of 0 is not known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub url: String,
    pub width: u32,
    pub height: u32,
}

/// The images of a page's list, `[[url, width, height], …]`: each address
/// once, at most [`MOST`]. Anything else in it is left out.
pub fn parse(list: &str, page: &str) -> Vec<Image> {
    let page = Url::parse(page).ok();
    let rows: Vec<serde_json::Value> = serde_json::from_str(list).unwrap_or_default();
    let mut seen = HashSet::new();
    let side = |v: Option<&serde_json::Value>| {
        v.and_then(serde_json::Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0)
    };
    rows.iter()
        .take(READ_MOST)
        .filter_map(|row| {
            let url = nameable_from(row.get(0)?.as_str()?, page.as_ref())?;
            seen.insert(url.clone()).then(|| Image {
                url,
                width: side(row.get(1)),
                height: side(row.get(2)),
            })
        })
        .take(MOST)
        .collect()
}

/// The folder a page's images go into: its registrable domain in ASCII.
pub fn folder(page: &str) -> String {
    let domain = Url::parse(page).ok().and_then(|u| site::domain_of(&u));
    let name: String = domain
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        .take(100)
        .collect();
    let name = name.trim_matches('.');
    if name.is_empty() {
        NO_SITE.to_owned()
    } else {
        name.to_owned()
    }
}

/// `<downloads>/<folder>`, made when missing. A link or a file under that name
/// is refused. Blocking: workers only.
pub fn destination(downloads: &Path, folder: &str) -> io::Result<PathBuf> {
    let dir = downloads.join(folder);
    match fs::create_dir(&dir) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    if !fs::symlink_metadata(&dir)?.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotADirectory, "not a folder"));
    }
    Ok(dir)
}

/// The name an answer of type `mime` is saved under: `suggested` with an
/// extension of that type, so that no answer chooses what opens it. `None`:
/// no image type.
pub fn file_name(suggested: &str, mime: &str) -> Option<String> {
    let mime = mime.split(';').next()?.trim().to_ascii_lowercase();
    let (_, extensions) = TYPES.iter().find(|(kind, _)| *kind == mime)?;
    let (stem, ext) = match suggested.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty() && extensions.contains(&ext.to_ascii_lowercase().as_str()) =>
        {
            (stem, ext)
        }
        _ => (suggested, extensions[0]),
    };
    // Whole after the download folder's own cleaning, which cuts long names.
    Some(safe_name_as(stem, ext))
}

/// The images of a page and which the person keeps.
#[derive(Clone, Debug, Default)]
pub struct Choice {
    images: Vec<Image>,
    chosen: Vec<bool>,
    /// Index in [`SIZES`].
    size: usize,
}

impl Choice {
    /// Every image chosen.
    pub fn new(images: Vec<Image>) -> Self {
        Self {
            chosen: vec![true; images.len()],
            images,
            size: 0,
        }
    }

    pub fn images(&self) -> &[Image] {
        &self.images
    }

    pub fn min_side(&self) -> u32 {
        SIZES[self.size]
    }

    /// The next size of the filter.
    pub fn next_size(&mut self) {
        self.size = (self.size + 1) % SIZES.len();
    }

    fn passes(&self, image: &Image) -> bool {
        let side = image.width.max(image.height);
        side == 0 || side >= self.min_side()
    }

    /// The indices of the images the filter lets through.
    pub fn shown(&self) -> Vec<usize> {
        (0..self.images.len())
            .filter(|&i| self.passes(&self.images[i]))
            .collect()
    }

    pub fn is_chosen(&self, index: usize) -> bool {
        self.chosen.get(index).copied().unwrap_or(false)
    }

    pub fn toggle(&mut self, index: usize) {
        if let Some(on) = self.chosen.get_mut(index) {
            *on = !*on;
        }
    }

    /// Chooses every shown image, or none of them.
    pub fn set_all(&mut self, on: bool) {
        for i in self.shown() {
            self.chosen[i] = on;
        }
    }

    /// How many a press would download: chosen and shown.
    pub fn count(&self) -> usize {
        self.shown().iter().filter(|&&i| self.chosen[i]).count()
    }

    /// The person's press: the queue of the chosen, shown images. The only way
    /// to one that downloads anything.
    pub fn press(&self) -> Option<Queue> {
        let waiting: VecDeque<String> = self
            .shown()
            .into_iter()
            .filter(|&i| self.chosen[i])
            .map(|i| self.images[i].url.clone())
            .collect();
        (!waiting.is_empty()).then(|| Queue {
            total: waiting.len(),
            waiting,
            ..Queue::default()
        })
    }
}

/// Where a gallery is saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// This folder name under the downloads one.
    Site(String),
    /// The folder the person chose for this gallery.
    Chosen(PathBuf),
}

/// A started address that has not ended.
#[derive(Clone, Debug)]
struct Flight {
    url: String,
    since: Instant,
    /// The engine's download, once the answer was taken.
    id: Option<u32>,
}

/// What a download that starts is to a queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Claim {
    /// Not one of the gallery's.
    Other,
    /// The gallery's, saved under this name.
    Take(String),
    /// The gallery's, and no image: refused.
    Drop,
}

/// The downloads of one press.
#[derive(Clone, Debug, Default)]
pub struct Queue {
    waiting: VecDeque<String>,
    flying: Vec<Flight>,
    total: usize,
    done: usize,
    /// The addresses that did not make it.
    failed: Vec<String>,
    /// Stopped: an address asked and not yet answered is dropped when it is.
    stopped: bool,
}

impl Queue {
    /// The addresses to start now, at most [`AT_ONCE`] under way; one with no
    /// answer for [`ANSWER_WITHIN`] counts as failed.
    pub fn due(&mut self, now: Instant) -> Vec<String> {
        let failed = &mut self.failed;
        self.flying.retain(|f| {
            let waits = f.id.is_some() || now.duration_since(f.since) < ANSWER_WITHIN;
            if !waits {
                failed.push(f.url.clone());
            }
            waits
        });
        let mut start = Vec::new();
        while self.flying.len() < AT_ONCE {
            let Some(url) = self.waiting.pop_front() else {
                break;
            };
            self.flying.push(Flight {
                url: url.clone(),
                since: now,
                id: None,
            });
            start.push(url);
        }
        start
    }

    /// The download `id` of `url`, first asked as `original`, starts. One that
    /// is not an image is dropped and counted as failed.
    pub fn claim(
        &mut self,
        id: u32,
        url: &str,
        original: &str,
        suggested: &str,
        mime: &str,
    ) -> Claim {
        let Some(at) = self
            .flying
            .iter()
            .position(|f| f.id.is_none() && (f.url == original || f.url == url))
        else {
            return Claim::Other;
        };
        if self.stopped {
            self.flying.remove(at);
            return Claim::Drop;
        }
        match file_name(suggested, mime) {
            Some(name) => {
                self.flying[at].id = Some(id);
                Claim::Take(name)
            }
            None => {
                self.fail(at);
                Claim::Drop
            }
        }
    }

    fn fail(&mut self, at: usize) {
        let flight = self.flying.remove(at);
        self.failed.push(flight.url);
    }

    /// `url` gets no download: its host is listed. `false`: it is not awaited.
    pub fn refused(&mut self, url: &str) -> bool {
        let at = self.flying.iter().position(|f| f.url == url);
        at.map(|at| self.fail(at)).is_some()
    }

    /// When the oldest address still awaiting its answer is given up.
    pub fn next_deadline(&self) -> Option<Instant> {
        let asked = self.flying.iter().filter(|f| f.id.is_none());
        asked.map(|f| f.since + ANSWER_WITHIN).min()
    }

    /// Whether an address asked may still be answered.
    pub fn awaits(&self, now: Instant) -> bool {
        self.flying
            .iter()
            .any(|f| f.id.is_none() && now.duration_since(f.since) < ANSWER_WITHIN)
    }

    /// Whether the download `id` is one this queue still wants.
    pub fn holds(&self, id: u32) -> bool {
        self.flying.iter().any(|f| f.id == Some(id))
    }

    /// The download `id` ended, whole or not; `false`: it is not of this queue.
    pub fn ended(&mut self, id: u32, whole: bool) -> bool {
        let Some(at) = self.flying.iter().position(|f| f.id == Some(id)) else {
            return false;
        };
        if whole {
            self.flying.remove(at);
            self.done += 1;
        } else {
            self.fail(at);
        }
        true
    }

    /// Stops: nothing more starts. The downloads to cancel.
    pub fn cancel(&mut self) -> Vec<u32> {
        let ids = self.flying.iter().filter_map(|f| f.id).collect();
        self.waiting.clear();
        self.flying.retain(|f| f.id.is_none());
        self.stopped = true;
        ids
    }

    pub fn finished(&self) -> bool {
        self.waiting.is_empty() && (self.stopped || self.flying.is_empty())
    }

    /// Saved, failed and asked for.
    pub fn progress(&self) -> (usize, usize, usize) {
        (self.done, self.failed.len(), self.total)
    }

    /// Another press: the queue of the failed addresses alone, once this one
    /// is over and was not stopped.
    pub fn retry(&self) -> Option<Queue> {
        (self.finished() && !self.stopped && !self.failed.is_empty()).then(|| Queue {
            total: self.failed.len(),
            waiting: self.failed.iter().cloned().collect(),
            ..Queue::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://www.site.example/album";

    fn list(urls: &[&str]) -> String {
        let rows: Vec<_> = urls.iter().map(|u| (*u, 800, 600)).collect();
        serde_json::to_string(&rows).unwrap_or_default()
    }

    #[test]
    fn only_http_images() {
        let long = format!("https://a.example/{}", "x".repeat(URL_MAX));
        let found = parse(
            &list(&[
                "https://a.example/1.jpg",
                "http://b.example/2.jpg",
                "data:image/png;base64,AA",
                "blob:https://a.example/x",
                "file:///etc/passwd",
                "ftp://a.example/3.jpg",
                "https://u:p@a.example/4.jpg",
                "http://192.168.1.1/5.jpg",
                "http://[::ffff:127.0.0.1]/6.jpg",
                "http://localhost/7.jpg",
                &long,
                "https://a.example/1.jpg",
            ]),
            PAGE,
        );
        let urls: Vec<_> = found.iter().map(|i| i.url.as_str()).collect();
        assert_eq!(urls, ["https://a.example/1.jpg", "http://b.example/2.jpg"]);
        let own = parse(&list(&["http://192.168.1.1/a.jpg"]), "http://192.168.1.1/");
        assert_eq!(own.len(), 1, "a page's own host is its own gallery");
        let other = list(&["http://192.168.1.1:9000/a.jpg"]);
        assert!(
            parse(&other, "http://192.168.1.1/").is_empty(),
            "not its other ports"
        );
        let tls = list(&["https://192.168.1.1/a.jpg"]);
        assert!(
            parse(&tls, "http://192.168.1.1/").is_empty(),
            "nor another scheme's default port"
        );
        assert!(parse("not json", PAGE).is_empty());
    }

    #[test]
    fn five_hundred_at_most() {
        let urls: Vec<String> = (0..600)
            .map(|i| format!("https://a.example/{i}.jpg"))
            .collect();
        let urls: Vec<&str> = urls.iter().map(String::as_str).collect();
        assert_eq!(parse(&list(&urls), PAGE).len(), MOST);
    }

    #[test]
    fn folder_from_site() {
        assert_eq!(folder("https://img.example.co.uk/a?b"), "example.co.uk");
        assert_eq!(folder("https://www.se\u{f1}al.es/"), "xn--seal-hqa.es");
        assert_eq!(folder("http://127.0.0.1:8000/"), "127.0.0.1");
        assert_eq!(folder("about:blank"), NO_SITE);
        assert_eq!(folder("http://[::1]/"), "1");
    }

    #[test]
    fn a_non_image_answer_is_dropped() {
        let now = Instant::now();
        let choice = Choice::new(parse(&list(&["https://a.example/1.jpg"]), PAGE));
        let Some(mut queue) = choice.press() else {
            return assert_eq!(choice.count(), 1);
        };
        let url = queue.due(now).remove(0);
        assert_eq!(
            queue.claim(7, &url, &url, "1.jpg", "text/html"),
            Claim::Drop
        );
        assert_eq!(queue.progress(), (0, 1, 1));
        assert!(queue.finished());
        assert_eq!(file_name("x.svg", "image/svg+xml"), None);
        assert_eq!(
            file_name("run.sh", "image/png").as_deref(),
            Some("run.sh.png")
        );
        assert_eq!(
            file_name("a.JPEG", "image/jpeg; q=1").as_deref(),
            Some("a.JPEG")
        );
    }

    #[test]
    fn a_long_name_keeps_the_image_extension() {
        for bad in [".html", ".svg"] {
            for length in [195, 199, 200, 400] {
                let suggested = format!("{}{bad}", "a".repeat(length));
                let name = file_name(&suggested, "image/png").unwrap_or_default();
                assert!(name.len() <= 200 && name.ends_with(".png"), "{name}");
                assert_eq!(berilo_core::download::safe_name(&name), name);
            }
        }
    }

    #[test]
    fn nothing_downloads_without_the_press() {
        let now = Instant::now();
        let urls: Vec<String> = (0..6)
            .map(|i| format!("https://a.example/{i}.jpg"))
            .collect();
        let urls: Vec<&str> = urls.iter().map(String::as_str).collect();
        let mut choice = Choice::new(parse(&list(&urls), PAGE));
        let mut unpressed = Queue::default();
        assert!(unpressed.due(now).is_empty());
        assert_eq!(
            unpressed.claim(1, urls[0], urls[0], "0.jpg", "image/jpeg"),
            Claim::Other
        );
        choice.set_all(false);
        assert!(choice.press().is_none());
        choice.toggle(2);
        let started: Vec<String> = choice.press().map(|mut q| q.due(now)).unwrap_or_default();
        assert_eq!(started, [urls[2]]);
    }

    #[test]
    fn the_queue_holds_a_few_at_once_and_gives_up_on_silence() {
        let now = Instant::now();
        let urls: Vec<String> = (0..6)
            .map(|i| format!("https://a.example/{i}.jpg"))
            .collect();
        let urls: Vec<&str> = urls.iter().map(String::as_str).collect();
        let choice = Choice::new(parse(&list(&urls), PAGE));
        let mut queue = choice.press().unwrap_or_default();
        assert_eq!(queue.due(now).len(), AT_ONCE);
        assert!(queue.due(now).is_empty());
        assert_eq!(
            queue.claim(1, urls[0], urls[0], "0.jpg", "image/jpeg"),
            Claim::Take("0.jpg".to_owned())
        );
        assert!(queue.ended(1, true));
        assert_eq!(queue.due(now).len(), 1);
        assert_eq!(queue.due(now + ANSWER_WITHIN).len(), 1);
        assert_eq!(queue.progress(), (1, 4, 6));
        assert!(queue.cancel().is_empty());
        assert!(queue.finished());
        // Asked before the stop, answered after it.
        assert_eq!(
            queue.claim(9, urls[5], urls[5], "5.jpg", "image/jpeg"),
            Claim::Drop
        );
    }

    #[test]
    fn a_retry_holds_the_failed_addresses_alone() {
        let now = Instant::now();
        let choice = Choice::new(parse(
            &list(&["https://a.example/1.jpg", "https://a.example/2.jpg"]),
            PAGE,
        ));
        let mut queue = choice.press().unwrap_or_default();
        let urls = queue.due(now);
        assert!(queue.retry().is_none(), "not over yet");
        queue.claim(1, &urls[0], &urls[0], "1.jpg", "image/jpeg");
        assert!(queue.ended(1, true));
        queue.refused(&urls[1]);
        let again = queue.retry().map(|mut q| q.due(now)).unwrap_or_default();
        assert_eq!(again, [urls[1].clone()]);
    }

    #[test]
    fn the_filter_keeps_large_and_unknown_sizes() {
        let image = |width, height| Image {
            url: format!("https://a.example/{width}x{height}"),
            width,
            height,
        };
        let mut choice = Choice::new(vec![image(100, 50), image(900, 10), image(0, 0)]);
        assert_eq!(choice.shown(), [1, 2]);
        assert_eq!(choice.count(), 2);
        choice.next_size();
        assert_eq!(choice.shown(), [2]);
        choice.next_size();
        assert_eq!(choice.shown(), [0, 1, 2]);
    }
}
