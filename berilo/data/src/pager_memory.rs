//! `paginador.toml`: the paginator and "load more" control the person picked for each site and kind of page. A browsing trace: with history off it lasts until Berilo closes, and it goes with the history.

use std::{collections::BTreeMap, fs, io, io::Read as _, path::Path};

use berilo_settings::History as Kept;

use crate::{
    history::cutoff,
    zoom_memory::{self, remove},
};

pub const FILE: &str = "paginador.toml";
/// Most pages kept; the one used longest ago goes first.
pub const MAX_PAGES: usize = 512;
const MAX_FILE_BYTES: usize = 256 * 1024;
/// The most of a path a key keeps.
const MAX_SHAPE_BYTES: usize = 256;
/// The longest signature of a control.
pub const MAX_SIGNATURE_BYTES: usize = 512;

/// Which of a page's two memories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// The next and previous of one paginator.
    Pager,
    /// "Load more".
    More,
}

/// The key an address is remembered under: its site and its path with every
/// run of digits as `#`.
pub fn key(url: &str) -> Option<String> {
    let site = zoom_memory::site(url)?;
    let url = url::Url::parse(url).ok()?;
    let mut shape = String::new();
    for c in url.path().chars() {
        if !c.is_ascii_digit() {
            shape.push(c);
        } else if !shape.ends_with('#') {
            shape.push('#');
        }
        if shape.len() >= MAX_SHAPE_BYTES {
            break;
        }
    }
    let key = format!("{site}|{shape}");
    (clean(&key) && !key.contains(char::is_whitespace)).then_some(key)
}

/// Whether a signature the page gave is one Berilo keeps.
pub fn usable(signature: &str) -> bool {
    !signature.is_empty() && signature.len() <= MAX_SIGNATURE_BYTES && clean(signature)
}

/// Nothing that would break the file's quoting.
fn clean(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() || matches!(c, '"' | '\\'))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Entry {
    pager: Option<String>,
    more: Option<String>,
    used: u64,
    /// Noted with history off: never written.
    unsaved: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory(BTreeMap<String, Entry>);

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

    pub fn get(&self, key: &str, slot: Slot) -> Option<&str> {
        let entry = self.0.get(key)?;
        match slot {
            Slot::Pager => entry.pager.as_deref(),
            Slot::More => entry.more.as_deref(),
        }
    }

    pub fn holds(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Notes the pick; `true` when there is something to save, which with
    /// history off there never is.
    pub fn note(&mut self, kept: Kept, now: u64, key: &str, slot: Slot, signature: &str) -> bool {
        if !usable(signature) || !clean(key) {
            return false;
        }
        let entry = self.0.entry(key.to_owned()).or_default();
        let value = Some(signature.to_owned());
        match slot {
            Slot::Pager => entry.pager = value,
            Slot::More => entry.more = value,
        }
        entry.used = now;
        entry.unsaved = kept.days() == Some(0);
        let saves = !entry.unsaved;
        while self.0.len() > MAX_PAGES {
            let others = self.0.iter().filter(|(other, _)| *other != key);
            let Some(oldest) = others.min_by_key(|(_, e)| e.used) else {
                break;
            };
            let oldest = oldest.0.clone();
            self.0.remove(&oldest);
        }
        saves
    }

    /// The page's pick is in use: the retention and the cap count from now.
    /// `true` when there is something to save, once a day at most.
    pub fn touch(&mut self, kept: Kept, now: u64, key: &str) -> bool {
        let Some(entry) = self.0.get_mut(key) else {
            return false;
        };
        if kept.days() == Some(0) || now.saturating_sub(entry.used) < 86_400 {
            return false;
        }
        entry.used = now;
        !entry.unsaved
    }

    /// Forgets one page; `true` when it was there.
    pub fn forget(&mut self, key: &str) -> bool {
        self.0.remove(key).is_some()
    }

    pub fn clear(&mut self) {
        self.0.clear();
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
        self.0.retain(|_, entry| keep(entry.used));
        before != self.0.len()
    }

    /// Writes the file whole, 0600; an empty memory leaves no file. Blocks:
    /// call from a worker.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let path = dir.join(FILE);
        let mut lines: Vec<(u64, String)> = self
            .0
            .iter()
            .filter(|(_, e)| !e.unsaved)
            .map(|(key, e)| {
                let pager = e.pager.as_deref().unwrap_or_default();
                let more = e.more.as_deref().unwrap_or_default();
                let line = format!("\"{key}\" = \"{}\t{pager}\t{more}\"\n", e.used);
                (e.used, line)
            })
            .collect();
        if lines.is_empty() {
            return remove(&path);
        }
        // The newest that fit: a larger file would not load.
        lines.sort_by_key(|(used, _)| std::cmp::Reverse(*used));
        let mut text = String::from("[pages]\n");
        for (_, line) in lines {
            if text.len() + line.len() <= MAX_FILE_BYTES {
                text.push_str(&line);
            }
        }
        berilo_core::store::write_private(&path, text.as_bytes())
    }

    fn read(path: &Path) -> io::Result<Self> {
        let mut text = String::new();
        let most = MAX_FILE_BYTES as u64 + 1;
        match fs::File::open(path) {
            Ok(file) => file.take(most).read_to_string(&mut text)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let bad = || io::Error::new(io::ErrorKind::InvalidData, format!("{FILE} is damaged"));
        if text.len() > MAX_FILE_BYTES {
            return Err(bad());
        }
        let mut pages = BTreeMap::new();
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') || line == "[pages]" {
                continue;
            }
            let (key, entry) = parse(line).ok_or_else(bad)?;
            if pages.len() < MAX_PAGES {
                pages.insert(key, entry);
            }
        }
        Ok(Self(pages))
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
        eprintln!("berilo: the paginators remembered stay: {error}");
    }
}

fn parse(line: &str) -> Option<(String, Entry)> {
    let (key, value) = line
        .strip_prefix('"')?
        .strip_suffix('"')?
        .split_once("\" = \"")?;
    let mut fields = value.split('\t');
    let used = fields.next()?.parse().ok()?;
    let mut signature = || {
        let text = fields.next()?;
        match text {
            "" => Some(None),
            text => usable(text).then(|| Some(text.to_owned())),
        }
    };
    let (pager, more) = (signature()?, signature()?);
    let entry = Entry {
        pager,
        more,
        used,
        unsaved: false,
    };
    (fields.next().is_none() && clean(key)).then(|| (key.to_owned(), entry))
}

#[cfg(test)]
mod tests {
    use std::{os::unix::fs::PermissionsExt, path::PathBuf};

    use super::*;

    type Checked = Result<(), Box<dyn std::error::Error>>;

    const NOW: u64 = 1000 * 86_400;

    fn dir(tag: &str) -> io::Result<PathBuf> {
        let dir = std::env::temp_dir().join(format!("berilo-pager-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn keep() -> Kept {
        Kept::default()
    }

    #[test]
    fn a_key_is_the_site_and_the_shape_of_the_path() {
        assert_eq!(
            key("https://www.a.example.co.uk/c/12/p-345?page=2").as_deref(),
            Some("example.co.uk|/c/#/p-#")
        );
        assert_eq!(
            key("https://a.example/c/9/p-1"),
            key("https://a.example/c/10/p-22")
        );
        assert_eq!(key("data:text/html,x"), None);
    }

    #[test]
    fn the_file_is_private_and_reads_back() -> Checked {
        let dir = dir("back")?;
        let mut memory = Memory::default();
        assert!(memory.note(keep(), NOW, "a.example|/x", Slot::Pager, "nav.pages|pager"));
        memory.note(
            keep(),
            NOW,
            "a.example|/x",
            Slot::More,
            "div|more:show more",
        );
        memory.note(
            keep(),
            NOW - 2 * 86_400,
            "old.example|/",
            Slot::More,
            "div|more:load more",
        );
        memory.save(&dir)?;
        let mode = fs::metadata(dir.join(FILE))?.permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(Memory::load(&dir, NOW, None), memory);
        let day = Memory::load(&dir, NOW, Some(1));
        assert_eq!(
            day.get("a.example|/x", Slot::Pager),
            Some("nav.pages|pager")
        );
        assert!(!day.holds("old.example|/"));
        assert!(day.len() == 1 && !day.is_empty());
        Ok(fs::remove_dir_all(dir)?)
    }

    #[test]
    fn a_pick_in_use_stays_within_the_retention() {
        let mut memory = Memory::default();
        memory.note(keep(), NOW, "a.example|/", Slot::Pager, "nav|pager");
        assert!(!memory.touch(keep(), NOW + 60, "a.example|/"));
        assert!(!memory.touch(Kept::Off, NOW + 90_000, "a.example|/"));
        assert!(memory.touch(keep(), NOW + 90_000, "a.example|/"));
        assert!(!memory.prune(NOW + 1));
    }

    #[test]
    fn with_history_off_nothing_is_written() -> Checked {
        let dir = dir("off")?;
        let mut memory = Memory::default();
        assert!(!memory.note(Kept::Off, NOW, "a.example|/", Slot::Pager, "nav|pager"));
        assert_eq!(memory.get("a.example|/", Slot::Pager), Some("nav|pager"));
        memory.save(&dir)?;
        assert!(!dir.join(FILE).exists());
        Ok(fs::remove_dir_all(dir)?)
    }

    #[test]
    fn a_hostile_signature_is_refused() {
        let mut memory = Memory::default();
        for bad in ["", "a\"b", "a\\b", "a\nb", "a\tb", &"a".repeat(513)] {
            assert!(
                !memory.note(keep(), NOW, "a.example|/", Slot::Pager, bad),
                "{bad:?}"
            );
        }
        assert!(memory.is_empty());
    }

    #[test]
    fn it_stays_within_its_caps() -> Checked {
        let dir = dir("cap")?;
        let mut memory = Memory::default();
        let long = "a".repeat(MAX_SIGNATURE_BYTES);
        for i in 0..=MAX_PAGES {
            let key = format!("s{i}.example|/");
            memory.note(keep(), NOW + i as u64, &key, Slot::Pager, &long);
        }
        assert_eq!(memory.len(), MAX_PAGES);
        assert!(!memory.holds("s0.example|/"));
        memory.save(&dir)?;
        assert!(fs::metadata(dir.join(FILE))?.len() <= MAX_FILE_BYTES as u64);
        let back = Memory::load(&dir, NOW, None);
        assert!(back.holds(&format!("s{MAX_PAGES}.example|/")));
        Ok(fs::remove_dir_all(dir)?)
    }

    #[test]
    fn a_damaged_or_oversized_file_is_empty_and_goes() -> Checked {
        let dir = dir("bad")?;
        let huge = "#".repeat(MAX_FILE_BYTES + 1);
        for bad in [
            "a = b\n",
            "\"k\" = \"x\t\t\"\n",
            "\"k\" = \"1\ta\"\n",
            huge.as_str(),
        ] {
            fs::write(dir.join(FILE), bad)?;
            assert!(Memory::load(&dir, NOW, None).is_empty());
        }
        forget(&dir, |memory| memory.forget_since(NOW));
        assert!(!dir.join(FILE).exists());
        Ok(fs::remove_dir_all(dir)?)
    }

    #[test]
    fn it_is_cleared_with_the_history() -> Checked {
        let data = dir("clear")?;
        let profile = data.join("perfiles").join("one");
        fs::create_dir_all(&profile)?;
        let two = || {
            let mut memory = Memory::default();
            memory.note(
                keep(),
                NOW - 2 * 86_400,
                "old.example|/",
                Slot::Pager,
                "a|pager",
            );
            memory.note(keep(), NOW, "new.example|/", Slot::Pager, "b|pager");
            memory
        };
        two().save(&profile)?;
        crate::history::clear(&profile, NOW - 3600)?;
        let left = Memory::load(&profile, NOW, None);
        assert!(left.holds("old.example|/") && !left.holds("new.example|/"));
        two().save(&profile)?;
        crate::history::prune_all(&data, NOW, 1);
        assert_eq!(Memory::load(&profile, NOW, None).len(), 1);
        crate::history::prune_all(&data, NOW, 0);
        assert!(!profile.join(FILE).exists());
        Ok(fs::remove_dir_all(data)?)
    }
}
