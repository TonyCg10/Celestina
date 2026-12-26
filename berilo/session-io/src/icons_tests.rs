//! The favicon cache file: round trip by host, bounds, and damaged files.

use super::*;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("berilo-icons-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join(ICONS_FILE)
}

#[test]
fn icons_are_read_back_by_host() -> Result<(), Box<dyn std::error::Error>> {
    let path = scratch("round");
    remember(&path, "a.example", &[1; 16], (2, 2))?;
    remember(&path, "b.example", &[2; 4], (1, 1))?;
    let cache = IconCache::load(&path);
    assert_eq!(cache.get("a.example").map(|i| i.size), Some((2, 2)));
    assert_eq!(
        cache.get("b.example").map(|i| i.rgba.to_vec()),
        Some(vec![2; 4])
    );
    assert_eq!(host_of("https://me@a.example:8/x?y"), Some("a.example:8"));
    assert_eq!(host_of("about:blank"), None);
    Ok(())
}

#[test]
fn a_damaged_or_oversized_file_reads_empty() -> Result<(), Box<dyn std::error::Error>> {
    let path = scratch("damaged");
    remember(&path, "a.example", &[1; 16], (2, 2))?;
    let good = std::fs::read(&path)?;
    let mut wide = good.clone();
    // The width sits after the magic, the count, the length and the host.
    let at = MAGIC.len() + 2 + 1 + "a.example".len();
    wide[at..at + 2].copy_from_slice(&u16::MAX.to_le_bytes());
    let mut many = good.clone();
    many[MAGIC.len()..MAGIC.len() + 2].copy_from_slice(&u16::MAX.to_le_bytes());
    for bad in [
        good[..good.len() - 1].to_vec(),
        [good.clone(), vec![0]].concat(),
        wide,
        many,
        vec![0; MAX_BYTES + 1],
    ] {
        std::fs::write(&path, bad)?;
        assert_eq!(IconCache::load(&path), IconCache::default());
    }
    Ok(())
}

#[test]
fn the_oldest_hosts_leave_at_the_bounds() {
    let mut cache = IconCache::default();
    for i in 0..MAX_HOSTS + 3 {
        cache.put(&format!("h{i}"), &[0; 4], (1, 1));
    }
    assert!(cache.get("h2").is_none() && cache.get("h3").is_some());
    let big = vec![0; (MAX_SIDE * MAX_SIDE * 4) as usize];
    for i in 0..40 {
        cache.put(&format!("big{i}"), &big, (MAX_SIDE, MAX_SIDE));
    }
    assert!(cache.encode().len() <= MAX_BYTES);
    assert!(cache.get("big39").is_some() && cache.get("big0").is_none());
    assert!(!cache.put("big39", &big, (MAX_SIDE, MAX_SIDE)), "unchanged");
    assert!(!cache.put("x", &[0; 3], (1, 1)));
}
