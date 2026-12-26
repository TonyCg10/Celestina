//! `certificados.toml`: the certificate exceptions the person asked Berilo to remember, host and SHA-256 (threat model 5.4). Blocking IO: call from a worker.

use std::{
    collections::{BTreeMap, HashMap},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};

use berilo_settings::CertificateMemory;
use serde::{Deserialize, Serialize};
use url::Url;

/// One past this drops the oldest.
pub const MAX_HOSTS: usize = 500;
const MAX_FILE_BYTES: u64 = 256 << 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    sha256: [u8; 32],
    /// Unix seconds of the person's answer.
    date: u64,
}

/// The remembered exceptions. An entry is only ever a candidate: what the
/// settings allow now is the caller's check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Remembered {
    hosts: BTreeMap<String, Entry>,
    /// Where they are kept; `None` for a profile whose files were not read.
    path: Option<PathBuf>,
    /// A file, good or bad, was there when read: with nothing to remember it
    /// must go.
    on_disk: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileEntry {
    sha256: String,
    date: u64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    hosts: BTreeMap<String, FileEntry>,
}

/// Unix seconds; a clock before 1970 reads as 0, which lets no dated entry
/// through.
pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn alive(date: u64, memory: CertificateMemory, now: u64) -> bool {
    match memory.secs() {
        // A date still to come is a wrong clock or an edited file.
        Some(secs) => now.checked_sub(date).is_some_and(|age| age < secs),
        None => true,
    }
}

fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    let digits = text.as_bytes();
    let known = |b: &u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    if digits.len() != 64 || !digits.iter().all(known) {
        return None;
    }
    let mut out = [0; 32];
    for (byte, pair) in out.iter_mut().zip(digits.chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

fn is_host(text: &str) -> bool {
    Url::parse(&format!("https://{text}/")).is_ok_and(|u| u.host_str() == Some(text))
}

fn parse(text: &str) -> Option<BTreeMap<String, Entry>> {
    let file: File = toml::from_str(text).ok()?;
    if file.hosts.len() > MAX_HOSTS {
        return None;
    }
    file.hosts
        .into_iter()
        .map(|(host, entry)| {
            let sha256 = unhex(&entry.sha256).filter(|_| is_host(&host))?;
            let date = entry.date;
            Some((host, Entry { sha256, date }))
        })
        .collect()
}

fn read(path: &Path) -> Option<BTreeMap<String, Entry>> {
    // Checked before opening: a pipe in its place would hold the worker.
    let meta = std::fs::symlink_metadata(path).ok()?;
    let others_write = meta.permissions().mode() & 0o022 != 0;
    if !meta.is_file() || others_write {
        return None;
    }
    let bytes = berilo_core::store::read_bounded(path, MAX_FILE_BYTES).ok()?;
    parse(std::str::from_utf8(&bytes).ok()?)
}

/// The order snapshots were taken in: two workers may write them reversed.
static TAKEN: AtomicU64 = AtomicU64::new(1);
static WRITTEN: Mutex<Option<HashMap<PathBuf, u64>>> = Mutex::new(None);

/// What a worker writes: the state when it was taken.
#[derive(Clone, Debug)]
pub struct Snapshot {
    hosts: BTreeMap<String, Entry>,
    path: PathBuf,
    order: u64,
}

impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        (&self.hosts, &self.path) == (&other.hosts, &other.path)
    }
}

impl Snapshot {
    pub fn is_empty(&self) -> bool {
        self.hosts.is_empty()
    }

    /// Writes the file, or deletes it when nothing is remembered; a snapshot
    /// older than the one on disk is dropped.
    pub fn save(&self) -> std::io::Result<()> {
        let mut written = WRITTEN.lock().map_err(|_| std::io::ErrorKind::Other)?;
        let last = written
            .get_or_insert_with(HashMap::new)
            .entry(self.path.clone())
            .or_default();
        if *last > self.order {
            return Ok(());
        }
        if self.is_empty() {
            match std::fs::remove_file(&self.path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        } else {
            let hosts = self.hosts.iter().map(|(host, entry)| {
                let sha256 = hex(&entry.sha256);
                let date = entry.date;
                (host.clone(), FileEntry { sha256, date })
            });
            let file = File {
                hosts: hosts.collect(),
            };
            let text = toml::to_string(&file).map_err(std::io::Error::other)?;
            berilo_core::store::write_private(&self.path, text.as_bytes())?;
        }
        *last = self.order;
        Ok(())
    }
}

impl Remembered {
    /// A file missing, too large, not Berilo's or with anything out of shape
    /// remembers nothing.
    pub fn load(path: &Path) -> Self {
        Self {
            hosts: read(path).unwrap_or_default(),
            path: Some(path.to_path_buf()),
            on_disk: std::fs::symlink_metadata(path).is_ok(),
        }
    }

    /// `None` for a profile whose files were not read: it keeps nothing.
    pub fn snapshot(&self) -> Option<Snapshot> {
        Some(Snapshot {
            hosts: self.hosts.clone(),
            path: self.path.clone()?,
            order: TAKEN.fetch_add(1, Ordering::Relaxed),
        })
    }

    /// Whether the person passed this very certificate for `host` and
    /// `memory` still counts it.
    pub fn holds(&self, host: &str, sha256: [u8; 32], memory: CertificateMemory, now: u64) -> bool {
        self.hosts
            .get(host)
            .is_some_and(|e| e.sha256 == sha256 && alive(e.date, memory, now))
    }

    /// A host holds one certificate: another one takes its place.
    pub fn remember(&mut self, host: &str, sha256: [u8; 32], now: u64) {
        if !self.hosts.contains_key(host) && self.hosts.len() >= MAX_HOSTS {
            let oldest = self.hosts.iter().min_by_key(|(_, e)| e.date);
            if let Some(host) = oldest.map(|(host, _)| host.clone()) {
                self.hosts.remove(&host);
            }
        }
        self.hosts
            .insert(host.to_owned(), Entry { sha256, date: now });
        self.on_disk = true;
    }

    /// Drops what `memory` no longer counts and the hosts not `allowed`.
    /// Returns whether the file must be written or deleted.
    pub fn prune(
        &mut self,
        memory: CertificateMemory,
        now: u64,
        allowed: impl Fn(&str) -> bool,
    ) -> bool {
        let before = self.hosts.len();
        self.hosts
            .retain(|host, e| alive(e.date, memory, now) && allowed(host));
        let leftover = self.hosts.is_empty() && std::mem::take(&mut self.on_disk);
        leftover || self.hosts.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 86400;
    const NOW: u64 = 1_800_000_000;
    type Checked = Result<(), Box<dyn std::error::Error>>;

    fn folder(name: &str) -> std::io::Result<PathBuf> {
        let dir = std::env::temp_dir().join(format!("berilo-certs-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn write(path: &Path, text: &str) -> std::io::Result<()> {
        std::fs::write(path, text)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
    }

    #[test]
    fn the_file_is_private_comes_back_and_goes_when_empty() -> Checked {
        let dir = folder("trip")?;
        let path = dir.join("certificados.toml");
        let mut kept = Remembered::load(&path);
        assert!(kept.hosts.is_empty());
        kept.remember("nas.lan", [7; 32], NOW);
        kept.remember("[fd00::1]", [8; 32], NOW);
        kept.snapshot().ok_or("no path")?.save()?;
        assert_eq!(
            std::fs::metadata(&path)?.permissions().mode() & 0o777,
            0o600
        );
        let mut back = Remembered::load(&path);
        assert_eq!(back, kept);
        assert!(back.prune(CertificateMemory::Tab, NOW, |_| true));
        back.snapshot().ok_or("no path")?.save()?;
        assert!(!path.exists());
        assert!(!back.prune(CertificateMemory::Tab, NOW, |_| true));
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn an_older_snapshot_never_brings_an_exception_back() -> Checked {
        let dir = folder("order")?;
        let path = dir.join("certificados.toml");
        let mut kept = Remembered::load(&path);
        kept.remember("nas.lan", [7; 32], NOW);
        let old = kept.snapshot().ok_or("no path")?;
        kept.prune(CertificateMemory::Tab, NOW, |_| true);
        kept.snapshot().ok_or("no path")?.save()?;
        old.save()?;
        assert!(!path.exists());
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_bad_file_remembers_nothing_and_is_still_deleted() -> Checked {
        let dir = folder("bad")?;
        let path = dir.join("certificados.toml");
        let good = "a".repeat(64);
        let entry =
            |host: &str, sha: &str| format!("[hosts.\"{host}\"]\nsha256 = \"{sha}\"\ndate = 1\n");
        write(&path, &entry("nas.lan", &good))?;
        assert_eq!(Remembered::load(&path).hosts.len(), 1);
        let many: String = (0..=MAX_HOSTS)
            .map(|n| entry(&format!("h{n}.lan"), &good))
            .collect();
        for bad in [
            "not toml [".to_owned(),
            entry("nas.lan", &good) + "extra = 1\n",
            entry("nas.lan", &good) + &entry("b.lan", "aa"),
            entry("nas.lan", &"A".repeat(64)),
            entry("nas.lan", &"\u{e9}".repeat(32)),
            entry("NAS.lan", &good),
            entry("nas.lan/x", &good),
            entry("nas.lan", &good).replace("date = 1", "date = -1"),
            entry("nas.lan", &good) + &"#".repeat(256 << 10),
            many,
        ] {
            write(&path, &bad)?;
            let mut read = Remembered::load(&path);
            assert!(read.hosts.is_empty(), "{}", &bad[..40.min(bad.len())]);
            assert!(read.prune(CertificateMemory::Always, NOW, |_| true));
        }
        write(&path, &entry("nas.lan", &good))?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666))?;
        assert!(Remembered::load(&path).hosts.is_empty(), "others write it");
        let link = dir.join("link.toml");
        write(&path, &entry("nas.lan", &good))?;
        std::os::unix::fs::symlink(&path, &link)?;
        assert!(Remembered::load(&link).hosts.is_empty(), "a link");
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn memory_says_how_long_an_exception_counts() {
        use CertificateMemory::{Always, Tab, Week};
        let mut kept = Remembered::default();
        kept.remember("nas.lan", [7; 32], NOW);
        let holds = |memory, now| kept.holds("nas.lan", [7; 32], memory, now);
        assert!(!holds(Tab, NOW));
        assert!(holds(Week, NOW + 7 * DAY - 1));
        assert!(!holds(Week, NOW + 7 * DAY));
        assert!(!holds(Week, NOW - 1), "dated in the future");
        assert!(holds(Always, NOW + 4000 * DAY));
        assert!(!kept.holds("nas.lan", [8; 32], Always, NOW));
        assert!(!kept.holds("other.lan", [7; 32], Always, NOW));
        assert!(kept.prune(Always, NOW, |host| host != "nas.lan"));
        assert!(kept.hosts.is_empty());
    }

    #[test]
    fn past_the_cap_the_oldest_goes() {
        let mut kept = Remembered::default();
        for n in 0..=MAX_HOSTS as u64 {
            kept.remember(&format!("h{n}.lan"), [1; 32], NOW + n);
        }
        assert_eq!(kept.hosts.len(), MAX_HOSTS);
        assert!(!kept.hosts.contains_key("h0.lan"));
    }
}
