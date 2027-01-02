//! `ampliador.toml`: which kind of source gave each site's picture in the image zoom. A browsing trace: nothing is noted with history off, and it goes with the history.

use std::{collections::BTreeMap, fs, io, io::Read as _, path::Path};

use berilo_settings::History as Kept;
use berilo_zoom::Kind;

use crate::history::cutoff;

pub const FILE: &str = "ampliador.toml";
/// Most sites kept; the one used longest ago goes first.
pub const MAX_SITES: usize = 512;
const MAX_FILE_BYTES: u64 = 256 * 1024;
/// The longest domain name.
const MAX_SITE_BYTES: usize = 253;

/// The site a frame's address is remembered under.
pub fn site(frame_url: &str) -> Option<String> {
    let url = url::Url::parse(frame_url).ok()?;
    berilo_core::site::domain_of(&url).filter(|site| usable(site))
}

/// By site: the kind that won and when it last did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory(BTreeMap<String, (Kind, u64)>);

impl Memory {
    /// The profile's file, without what is older than a retention of `days`.
    /// A missing or damaged file is empty. Blocks: call from a worker.
    pub fn load(dir: &Path, now: u64, days: Option<u64>) -> Self {
        let mut memory = Self::read(&dir.join(FILE)).unwrap_or_default();
        if let Some(days) = days {
            memory.prune(cutoff(now, days));
        }
        memory
    }

    pub fn kind(&self, site: &str) -> Option<Kind> {
        self.0.get(site).map(|(kind, _)| *kind)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Notes that `kind` won on `site`, unless the person keeps no history;
    /// `true` when there is something new to save.
    pub fn note(&mut self, kept: Kept, now: u64, site: &str, kind: Kind) -> bool {
        if kept.days() == Some(0) || !usable(site) {
            return false;
        }
        if self.0.insert(site.to_owned(), (kind, now)) == Some((kind, now)) {
            return false;
        }
        while self.0.len() > MAX_SITES {
            let others = self.0.iter().filter(|(other, _)| *other != site);
            let Some(oldest) = others.min_by_key(|(_, (_, used))| *used) else {
                break;
            };
            let oldest = oldest.0.clone();
            self.0.remove(&oldest);
        }
        true
    }

    /// Drops what was used from `since` on; `true` when something went.
    pub fn forget_since(&mut self, since: u64) -> bool {
        self.retain(|used| used < since)
    }

    /// Drops what was last used before `cutoff`; `true` when something went.
    pub fn prune(&mut self, cutoff: u64) -> bool {
        self.retain(|used| used >= cutoff)
    }

    fn retain(&mut self, keep: impl Fn(u64) -> bool) -> bool {
        let before = self.0.len();
        self.0.retain(|_, (_, used)| keep(*used));
        before != self.0.len()
    }

    /// Writes the file whole, 0600; an empty memory leaves no file. Blocks:
    /// call from a worker.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let path = dir.join(FILE);
        if self.0.is_empty() {
            return remove(&path);
        }
        let mut text = String::from("[sites]\n");
        for (site, (kind, used)) in &self.0 {
            let name = kind.name();
            text.push_str(&format!("\"{site}\" = \"{name} {used}\"\n"));
        }
        berilo_core::store::write_private(&path, text.as_bytes())
    }

    fn read(path: &Path) -> io::Result<Self> {
        let mut text = String::new();
        match fs::File::open(path) {
            Ok(file) => file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let bad = || io::Error::new(io::ErrorKind::InvalidData, format!("{FILE} is damaged"));
        if text.len() as u64 > MAX_FILE_BYTES {
            return Err(bad());
        }
        let mut sites = BTreeMap::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') || line == "[sites]" {
                continue;
            }
            let (site, entry) = parse(line).ok_or_else(bad)?;
            if sites.len() < MAX_SITES {
                sites.insert(site, entry);
            }
        }
        Ok(Self(sites))
    }
}

/// Applies a removal of history to the file of the profile directory `dir`.
/// A file that cannot be read is removed: nothing says what it holds.
pub fn forget(dir: &Path, drop: impl FnOnce(&mut Memory) -> bool) {
    let path = dir.join(FILE);
    let done = match Memory::read(&path) {
        Ok(mut memory) => match drop(&mut memory) {
            true => memory.save(dir),
            false => Ok(()),
        },
        Err(_) => remove(&path),
    };
    if let Err(error) = done {
        eprintln!("berilo: the zoom's memory of sites stays: {error}");
    }
}

pub(crate) fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn parse(line: &str) -> Option<(String, (Kind, u64))> {
    let quoted = |text: &str| Some(text.trim().strip_prefix('"')?.strip_suffix('"')?.to_owned());
    let (site, value) = line.split_once('=')?;
    let (site, value) = (quoted(site)?, quoted(value)?);
    let (name, used) = value.split_once(' ')?;
    let kind = Kind::ALL.into_iter().find(|kind| kind.name() == name)?;
    let used = used.parse().ok()?;
    usable(&site).then_some((site, (kind, used)))
}

fn usable(site: &str) -> bool {
    !site.is_empty()
        && site.len() <= MAX_SITE_BYTES
        && !site
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\' | '='))
}

#[cfg(test)]
mod tests {
    use std::{os::unix::fs::PermissionsExt, path::PathBuf};

    use super::*;

    type Checked = Result<(), Box<dyn std::error::Error>>;

    const NOW: u64 = 1000 * 86_400;

    fn dir(tag: &str) -> io::Result<PathBuf> {
        let dir = std::env::temp_dir().join(format!("berilo-memory-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn keep() -> Kept {
        Kept::default()
    }

    /// A memory of `old.example` used two days ago and `new.example` now.
    fn two() -> Memory {
        let mut memory = Memory::default();
        memory.note(keep(), NOW - 2 * 86_400, "old.example", Kind::Rules);
        memory.note(keep(), NOW, "new.example", Kind::LinkedPage);
        memory
    }

    #[test]
    fn a_site_is_the_domain_of_the_frames_address() {
        assert_eq!(
            site("https://img.a.example.co.uk/p?q").as_deref(),
            Some("example.co.uk")
        );
        assert_eq!(site("data:text/html,x"), None);
        assert_eq!(site("rules"), None);
    }

    #[test]
    fn nothing_is_noted_with_history_off() -> Checked {
        let dir = dir("off")?;
        let mut memory = Memory::default();
        assert!(!memory.note(Kept::Off, NOW, "a.example", Kind::Rules));
        assert!(memory.is_empty());
        memory.save(&dir)?;
        assert!(!dir.join(FILE).exists());
        Ok(fs::remove_dir_all(dir)?)
    }

    #[test]
    fn the_file_is_private_and_reads_back_within_the_retention() -> Checked {
        let dir = dir("back")?;
        two().save(&dir)?;
        let mode = fs::metadata(dir.join(FILE))?.permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(Memory::load(&dir, NOW, None), two());
        let day = Memory::load(&dir, NOW, Some(1));
        assert_eq!(day.kind("new.example"), Some(Kind::LinkedPage));
        assert_eq!(day.kind("old.example"), None);
        assert!(Memory::load(&dir, NOW, Some(0)).is_empty());
        Ok(fs::remove_dir_all(dir)?)
    }

    #[test]
    fn the_one_used_longest_ago_goes_past_the_cap() -> Checked {
        let dir = dir("cap")?;
        let mut memory = Memory::default();
        for i in 0..MAX_SITES {
            memory.note(keep(), NOW + i as u64, &format!("s{i}.example"), Kind::Link);
        }
        memory.note(keep(), NOW + 9000, "s0.example", Kind::Link);
        memory.note(keep(), NOW + 9001, "last.example", Kind::Link);
        assert_eq!(memory.len(), MAX_SITES);
        assert_eq!(memory.kind("s1.example"), None);
        assert!(memory.kind("s0.example").is_some());
        memory.save(&dir)?;
        assert_eq!(Memory::load(&dir, NOW, None), memory);
        Ok(fs::remove_dir_all(dir)?)
    }

    #[test]
    fn a_damaged_file_is_empty_and_goes_with_the_history() -> Checked {
        let dir = dir("bad")?;
        for bad in [
            "\"a.example\" = \"wrong 1\"\n",
            "a.example = \"rules 1\"\n",
            "\"a.example\" = \"rules x\"\n",
        ] {
            fs::write(dir.join(FILE), bad)?;
            assert!(Memory::load(&dir, NOW, None).is_empty(), "{bad}");
        }
        fs::write(dir.join(FILE), [0xff, 0xfe])?;
        assert!(Memory::load(&dir, NOW, None).is_empty());
        forget(&dir, |memory| memory.forget_since(NOW));
        assert!(!dir.join(FILE).exists());
        Ok(fs::remove_dir_all(dir)?)
    }

    #[test]
    fn it_is_cleared_with_the_history() -> Checked {
        let data = dir("clear")?;
        let profile = data.join("perfiles").join("one");
        fs::create_dir_all(&profile)?;
        two().save(&profile)?;
        crate::history::clear(&profile, NOW - 3600)?;
        let left = Memory::load(&profile, NOW, None);
        assert_eq!(left.kind("old.example"), Some(Kind::Rules));
        assert_eq!(left.kind("new.example"), None);
        crate::history::clear(&profile, 0)?;
        assert!(!profile.join(FILE).exists());

        two().save(&profile)?;
        crate::history::prune_all(&data, NOW, 1);
        let left = Memory::load(&profile, NOW, None);
        assert_eq!((left.kind("old.example"), left.len()), (None, 1));
        // History off: gone, with or without a history file.
        crate::history::prune_all(&data, NOW, 0);
        assert!(!profile.join(FILE).exists());
        Ok(fs::remove_dir_all(data)?)
    }
}
