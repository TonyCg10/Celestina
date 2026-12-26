//! `protocolos.toml`: the "always" answers to external-protocol links, keyed
//! by site and scheme (threat model 5.6). Blocking IO: call from a worker.

use std::{collections::BTreeMap, io::Read, path::Path};

use berilo_core::permissions::Decision;
use serde::{Deserialize, Serialize};

pub const MAX_SITES: usize = 10_000;
pub const MAX_SCHEMES_PER_SITE: usize = 32;
const MAX_FILE_BYTES: u64 = 1 << 20;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Protocols {
    #[serde(default)]
    sites: BTreeMap<String, BTreeMap<String, Decision>>,
}

fn invalid(text: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, text.to_owned())
}

impl Protocols {
    /// A missing file holds no decision.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut text = String::new();
        file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text)?;
        if text.len() as u64 > MAX_FILE_BYTES {
            return Err(invalid("protocolos.toml is too large"));
        }
        let protocols: Self = toml::from_str(&text).map_err(std::io::Error::other)?;
        if protocols.sites.len() > MAX_SITES
            || protocols
                .sites
                .values()
                .any(|s| s.len() > MAX_SCHEMES_PER_SITE)
        {
            return Err(invalid("protocolos.toml holds too many entries"));
        }
        Ok(protocols)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        berilo_core::store::write_private(path, text.as_bytes())
    }

    pub fn decided(&self, site: &str, scheme: &str) -> Option<Decision> {
        self.sites.get(site)?.get(scheme).copied()
    }

    /// False past the caps: the answer then counts for this visit only.
    pub fn remember(&mut self, site: &str, scheme: &str, decision: Decision) -> bool {
        if !self.sites.contains_key(site) && self.sites.len() >= MAX_SITES {
            return false;
        }
        let schemes = self.sites.entry(site.to_owned()).or_default();
        if !schemes.contains_key(scheme) && schemes.len() >= MAX_SCHEMES_PER_SITE {
            return false;
        }
        schemes.insert(scheme.to_owned(), decision);
        true
    }

    /// Site, scheme and answer of each entry, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str, Decision)> {
        self.sites.iter().flat_map(|(site, schemes)| {
            schemes
                .iter()
                .map(move |(scheme, decision)| (site.as_str(), scheme.as_str(), *decision))
        })
    }

    /// Drops one answer; whether there was one.
    pub fn forget(&mut self, site: &str, scheme: &str) -> bool {
        let Some(schemes) = self.sites.get_mut(site) else {
            return false;
        };
        let had = schemes.remove(scheme).is_some();
        if schemes.is_empty() {
            self.sites.remove(site);
        }
        had
    }

    pub fn clear(&mut self) {
        self.sites.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_missing_file() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("berilo-protocols-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("protocolos.toml");
        assert_eq!(Protocols::load(&path)?, Protocols::default());
        let mut p = Protocols::default();
        assert!(p.remember("https://a.example", "mailto", Decision::Allow));
        assert!(p.remember("https://a.example", "magnet", Decision::Deny));
        p.save(&path)?;
        let back = Protocols::load(&path)?;
        assert_eq!(back, p);
        assert_eq!(
            back.decided("https://a.example", "mailto"),
            Some(Decision::Allow)
        );
        assert_eq!(back.decided("https://a.example", "tel"), None);
        std::fs::write(&path, "[sites]\nx = 1\n")?;
        assert!(Protocols::load(&path).is_err());
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn schemes_per_site_capped() {
        let mut p = Protocols::default();
        for i in 0..MAX_SCHEMES_PER_SITE {
            assert!(p.remember("https://a.example", &format!("s{i}"), Decision::Allow));
        }
        assert!(!p.remember("https://a.example", "one-more", Decision::Allow));
        assert!(p.remember("https://a.example", "s0", Decision::Deny));
    }
}
