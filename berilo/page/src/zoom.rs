//! `zoom.toml`: the zoom each site keeps when it is not the setting's, and the steps the keys and the wheel move by.

use std::{collections::BTreeMap, fs, io, path::Path};

pub const FILE: &str = "zoom.toml";
/// Largest file read.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Most sites kept; the file never grows past what it reads back.
const MAX_SITES: usize = 5000;
/// The percentages a step stops at.
pub const STEPS: &[u32] = &[
    25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    In,
    Out,
    /// Back to the setting's zoom.
    Reset,
}

/// Percent by site (`berilo_core::site::domain_of`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Zooms(BTreeMap<String, u32>);

impl Zooms {
    pub fn sites(&self) -> &BTreeMap<String, u32> {
        &self.0
    }

    /// Moves the zoom of `site` one step from what it shows now; `true` when
    /// it changed. A site back at `default` is forgotten.
    pub fn step(&mut self, site: &str, default: u32, step: Step) -> bool {
        let now = self.0.get(site).copied().unwrap_or(default);
        let next = match step {
            Step::In => STEPS.iter().copied().find(|s| *s > now).unwrap_or(now),
            Step::Out => STEPS
                .iter()
                .rev()
                .copied()
                .find(|s| *s < now)
                .unwrap_or(now),
            Step::Reset => default,
        };
        if next == default {
            return self.0.remove(site).is_some();
        }
        let room = self.0.len() < MAX_SITES || self.0.contains_key(site);
        next != now && room && usable(site) && {
            self.0.insert(site.to_owned(), next);
            true
        }
    }

    /// Reads the file; a missing one is empty. Blocks: call from a worker.
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = match fs::File::open(path) {
            Ok(file) => {
                let mut bytes = Vec::new();
                io::Read::read_to_end(&mut io::Read::take(file, MAX_FILE_BYTES + 1), &mut bytes)?;
                bytes
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let bad = |what: String| io::Error::new(io::ErrorKind::InvalidData, what);
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(bad(format!("{FILE} is too large")));
        }
        let mut sites = BTreeMap::new();
        for (i, line) in String::from_utf8_lossy(&bytes).lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line == "[sites]" {
                continue;
            }
            let (site, percent) = line
                .split_once('=')
                .and_then(|(site, percent)| {
                    let site = site.trim().strip_prefix('"')?.strip_suffix('"')?;
                    let percent = percent.trim().parse::<u32>().ok()?;
                    (usable(site) && STEPS.contains(&percent)).then_some((site, percent))
                })
                .ok_or_else(|| bad(format!("{FILE}: line {}", i + 1)))?;
            if sites.len() < MAX_SITES {
                sites.insert(site.to_owned(), percent);
            }
        }
        Ok(Self(sites))
    }

    /// Writes the file whole, 0600. Blocks: call from a worker.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut text = String::from("[sites]\n");
        for (site, percent) in &self.0 {
            text.push_str(&format!("\"{site}\" = {percent}\n"));
        }
        berilo_core::store::write_private(path, text.as_bytes())
    }
}

fn usable(site: &str) -> bool {
    !site.is_empty()
        && !site
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\'))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_step_moves_from_the_settings_zoom_and_reset_forgets_the_site() {
        let mut zooms = Zooms::default();
        assert!(zooms.step("a.example", 110, Step::In));
        assert_eq!(zooms.sites().get("a.example"), Some(&125));
        assert!(zooms.step("a.example", 110, Step::Out));
        assert!(zooms.sites().is_empty(), "back at the setting's zoom");
        assert!(zooms.step("a.example", 100, Step::Out));
        assert_eq!(zooms.sites().get("a.example"), Some(&90));
        assert!(zooms.step("a.example", 100, Step::Reset));
        assert!(!zooms.step("a.example", 100, Step::Reset));
        for _ in 0..30 {
            zooms.step("a.example", 100, Step::In);
        }
        assert_eq!(zooms.sites().get("a.example"), Some(&500));
        assert!(!zooms.step("a.example", 100, Step::In));
    }

    #[test]
    fn the_file_is_private_and_reads_back() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("berilo-zoom-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let path = dir.join(FILE);
        assert_eq!(Zooms::load(&path)?, Zooms::default());
        let mut zooms = Zooms::default();
        zooms.step("a.example", 100, Step::In);
        zooms.step("[::1]", 100, Step::Out);
        zooms.save(&path)?;
        assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
        assert_eq!(Zooms::load(&path)?, zooms);
        for bad in ["\"a\" = 7\n", "a = 100\n", "\"a b\" = 110\n"] {
            fs::write(&path, bad)?;
            assert!(Zooms::load(&path).is_err(), "{bad}");
        }
        fs::remove_dir_all(dir)
    }
}
