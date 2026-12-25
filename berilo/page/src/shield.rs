//! `escudo.toml`: the sites the person switched the request blocker off for.
//! Blocking calls: run them on a worker.

use std::{collections::HashSet, fs, io, path::Path};

/// Largest file read or written.
const MAX_FILE_BYTES: u64 = 1024 * 1024;

fn bad(path: &Path, line: usize) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: line {line}", path.display()),
    )
}

/// Reads the list; a missing file is an empty one.
pub fn load(path: &Path) -> io::Result<HashSet<String>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(HashSet::new()),
        Err(e) => return Err(e),
    };
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "escudo.toml is too large",
        ));
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut sites = HashSet::new();
    let mut in_list = false;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if in_list {
            if line == "]" {
                in_list = false;
                continue;
            }
            let item = line.trim_end_matches(',').trim();
            let site = item
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .filter(|s| !s.contains(['"', '\\']))
                .ok_or_else(|| bad(path, i + 1))?;
            sites.insert(site.to_owned());
        } else if line.strip_prefix("off_sites").map(str::trim) == Some("= [") {
            in_list = true;
        } else {
            return Err(bad(path, i + 1));
        }
    }
    if in_list {
        return Err(bad(path, text.lines().count()));
    }
    Ok(sites)
}

/// Writes a 0600 temp file beside `path`, syncs it and renames it over `path`.
pub fn save(path: &Path, sites: &HashSet<String>) -> io::Result<()> {
    let mut sorted: Vec<&String> = sites
        .iter()
        .filter(|s| !s.contains(['"', '\\', '\n']))
        .collect();
    sorted.sort();
    let mut text = String::from("off_sites = [\n");
    for site in sorted {
        text.push_str(&format!("  \"{site}\",\n"));
    }
    text.push_str("]\n");
    berilo_core::store::write_private(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_missing_file() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("berilo-shield-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let path = dir.join("escudo.toml");
        assert!(load(&path)?.is_empty());
        let sites: HashSet<String> =
            ["https://a.com".to_owned(), "https://b.org".to_owned()].into();
        save(&path, &sites)?;
        assert_eq!(load(&path)?, sites);
        fs::write(&path, "off_sites = [\n  nope\n]\n")?;
        assert!(load(&path).is_err());
        fs::remove_dir_all(dir)
    }
}
