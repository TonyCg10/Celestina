//! When a fill may happen (threat model 7.5): the frame's checks, the
//! first-fill record and the re-check right before the password is read.

use std::{collections::BTreeMap, path::Path};

use url::{Host, Url};
use zeroize::Zeroizing;

use berilo_core::site::site_of;

/// The frame a fill is for, as CEF reported it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub frame_id: String,
    pub frame_url: String,
    pub top_url: String,
    /// Commits seen in the tab; a fill needs the same count as at open.
    pub commits: u64,
    pub cert_exception: bool,
    pub devtools: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotSecure,
    /// A login form in a frame of another site: `frame` inside `top`.
    CrossSite {
        frame: String,
        top: String,
    },
    CertException,
    DevTools,
    /// The frame navigated or went away since the panel opened.
    Changed,
}

fn loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name == "localhost" || name.ends_with(".localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// The four conditions of 7.5.
pub fn check(target: &Target) -> Result<(), Refusal> {
    if target.devtools {
        return Err(Refusal::DevTools);
    }
    if target.cert_exception {
        return Err(Refusal::CertException);
    }
    let frame = Url::parse(&target.frame_url).map_err(|_| Refusal::NotSecure)?;
    let secure = frame.scheme() == "https" || (frame.scheme() == "http" && loopback(&frame));
    if !secure {
        return Err(Refusal::NotSecure);
    }
    let top = Url::parse(&target.top_url).map_err(|_| Refusal::NotSecure)?;
    let same =
        |u: &Url| site_of(u).map(|s| s.split_once("://").map_or(s.clone(), |(_, h)| h.to_owned()));
    if same(&frame) != same(&top) || same(&frame).is_none() {
        return Err(Refusal::CrossSite {
            frame: frame.host_str().unwrap_or_default().to_owned(),
            top: top.host_str().unwrap_or_default().to_owned(),
        });
    }
    Ok(())
}

/// Right before the password is read: the frame must be the one the panel
/// opened on, at the same address, with no commit since.
pub fn recheck(opened: &Target, now: Option<&Target>) -> Result<(), Refusal> {
    let Some(now) = now else {
        return Err(Refusal::Changed);
    };
    let origin = |u: &str| Url::parse(u).ok().map(|u| u.origin());
    if now.frame_id != opened.frame_id
        || now.commits != opened.commits
        || origin(&now.frame_url) != origin(&opened.frame_url)
    {
        return Err(Refusal::Changed);
    }
    check(now)
}

/// One fill message's JSON. Its buffer holds the worst escaping of `len`
/// bytes from the start, so no smaller one is left unwiped.
fn payload(body: &impl serde::Serialize, len: usize) -> Zeroizing<String> {
    let mut out = Zeroizing::new(Vec::with_capacity(len * 6 + 64));
    if serde_json::to_writer(&mut *out, body).is_err() {
        return Zeroizing::default();
    }
    Zeroizing::new(String::from_utf8(std::mem::take(&mut *out)).unwrap_or_default())
}

pub(crate) fn login_payload(user: &str, password: &str) -> Zeroizing<String> {
    #[derive(serde::Serialize)]
    struct Login<'a> {
        user: &'a str,
        password: &'a str,
    }
    payload(&Login { user, password }, user.len() + password.len())
}

pub(crate) fn user_payload(user: &str) -> Zeroizing<String> {
    #[derive(serde::Serialize)]
    struct User<'a> {
        user: &'a str,
    }
    payload(&User { user }, user.len())
}

pub(crate) fn code_payload(code: &str) -> Zeroizing<String> {
    #[derive(serde::Serialize)]
    struct Code<'a> {
        code: &'a str,
    }
    payload(&Code { code }, code.len())
}

pub const SEEN_FILE: &str = "boveda/vistos.toml";

/// Pairs (item, host) already confirmed once (D2), with the date.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pairs: BTreeMap<(String, String), String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SeenFile {
    #[serde(default)]
    visto: Vec<SeenRow>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SeenRow {
    item: String,
    host: String,
    fecha: String,
}

const SEEN_CAP: usize = 10_000;
const SEEN_MAX_BYTES: u64 = 2 << 20;

impl Seen {
    pub fn contains(&self, item: &str, host: &str) -> bool {
        self.pairs
            .contains_key(&(item.to_owned(), host.to_ascii_lowercase()))
    }

    /// Records a confirmed pair; the oldest go past the cap.
    pub fn record(&mut self, item: &str, host: &str, date: &str) {
        self.pairs.insert(
            (item.to_owned(), host.to_ascii_lowercase()),
            date.to_owned(),
        );
        while self.pairs.len() > SEEN_CAP {
            let oldest = self
                .pairs
                .iter()
                .min_by(|a, b| a.1.cmp(b.1))
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => self.pairs.remove(&k),
                None => break,
            };
        }
    }

    /// Blocks: call from a worker. A missing file is an empty record.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        let meta = match std::fs::metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        if meta.len() > SEEN_MAX_BYTES {
            return Err(std::io::Error::other("seen file over its cap"));
        }
        let text = std::fs::read_to_string(path)?;
        let file: SeenFile = toml::from_str(&text).map_err(std::io::Error::other)?;
        let mut seen = Self::default();
        for row in file.visto.into_iter().take(SEEN_CAP) {
            seen.pairs.insert((row.item, row.host), row.fecha);
        }
        Ok(seen)
    }

    /// Blocks. Temp file and rename, mode 0600.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let file = SeenFile {
            visto: self
                .pairs
                .iter()
                .map(|((item, host), fecha)| SeenRow {
                    item: item.clone(),
                    host: host.clone(),
                    fecha: fecha.clone(),
                })
                .collect(),
        };
        let text = toml::to_string(&file).map_err(std::io::Error::other)?;
        berilo_core::store::write_private(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(frame: &str, top: &str) -> Target {
        Target {
            frame_id: "f".into(),
            frame_url: frame.into(),
            top_url: top.into(),
            commits: 1,
            cert_exception: false,
            devtools: false,
        }
    }

    #[test]
    fn fill_refused_on_http() {
        assert_eq!(
            check(&target("http://banco.example/", "http://banco.example/")),
            Err(Refusal::NotSecure)
        );
        assert_eq!(
            check(&target("http://localhost:8080/", "http://localhost:8080/")),
            Ok(())
        );
        assert_eq!(
            check(&target("http://127.0.0.1/", "http://127.0.0.1/")),
            Ok(())
        );
        assert_eq!(
            check(&target("data:text/html,x", "https://a.example/")),
            Err(Refusal::NotSecure)
        );
    }

    #[test]
    fn cross_site_frame_never_filled() {
        let t = target("https://pagos.procesador.net/", "https://tienda.example/");
        assert_eq!(
            check(&t),
            Err(Refusal::CrossSite {
                frame: "pagos.procesador.net".into(),
                top: "tienda.example".into()
            })
        );
        assert_eq!(
            check(&target(
                "https://login.tienda.example/",
                "https://www.tienda.example/"
            )),
            Ok(())
        );
    }

    #[test]
    fn exceptions_and_devtools_refused() {
        let mut t = target("https://a.example/", "https://a.example/");
        t.cert_exception = true;
        assert_eq!(check(&t), Err(Refusal::CertException));
        t.cert_exception = false;
        t.devtools = true;
        assert_eq!(check(&t), Err(Refusal::DevTools));
    }

    #[test]
    fn fill_aborts_if_frame_navigated() {
        let opened = target("https://a.example/login", "https://a.example/login");
        let mut later = opened.clone();
        assert_eq!(recheck(&opened, Some(&later)), Ok(()));
        later.commits += 1;
        assert_eq!(recheck(&opened, Some(&later)), Err(Refusal::Changed));
        let mut other = opened.clone();
        other.frame_id = "g".into();
        assert_eq!(recheck(&opened, Some(&other)), Err(Refusal::Changed));
        assert_eq!(recheck(&opened, None), Err(Refusal::Changed));
    }

    #[test]
    fn first_fill_asks_once_per_host() {
        let dir = std::env::temp_dir().join(format!("berilo-seen-{}", std::process::id()));
        let path = dir.join("vistos.toml");
        let mut seen = Seen::load(&path).unwrap_or_default();
        assert!(!seen.contains("id1", "banco.example"));
        seen.record("id1", "Banco.Example", "2026-12-20");
        assert!(seen.contains("id1", "banco.example"));
        assert!(
            !seen.contains("id1", "otro.example"),
            "another host asks again"
        );
        assert!(seen.save(&path).is_ok());
        let back = Seen::load(&path).unwrap_or_default();
        assert!(back.contains("id1", "banco.example"));
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path)
            .map(|m| m.permissions().mode() & 0o777)
            .unwrap_or(0);
        assert_eq!(mode, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
