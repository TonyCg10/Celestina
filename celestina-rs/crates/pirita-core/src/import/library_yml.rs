//! `library.yml` cover thumbnails (`grid:<file>`) resolved to files under the Bottles root.

use std::path::{Path, PathBuf};

use yaml_rust2::{Yaml, YamlLoader};

use super::check_text;
use crate::ProgramId;

/// Covers for every library entry that has a `grid:` thumbnail: `<root>/bottles/<bottle>/grids/<file>`.
/// Entries without one, with another prefix, or with an unsafe file name are skipped; bad text gives an empty list.
pub fn read_library(yaml: &str, root: &Path) -> Vec<(ProgramId, PathBuf)> {
    if check_text(yaml).is_err() {
        return Vec::new();
    }
    let Ok(docs) = YamlLoader::load_from_str(yaml) else {
        return Vec::new();
    };
    let Some(map) = docs.first().and_then(Yaml::as_hash) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, entry) in map {
        let Some(thumb) = entry["thumbnail"].as_str() else {
            continue;
        };
        let Some(file) = thumb.strip_prefix("grid:") else {
            continue;
        };
        let Some(bottle) = entry["bottle"]["path"]
            .as_str()
            .or_else(|| entry["bottle"]["name"].as_str())
        else {
            continue;
        };
        if !safe_name(file) || !safe_name(bottle) {
            continue;
        }
        let Some(id) = entry["id"].as_str().or_else(|| key.as_str()) else {
            continue;
        };
        out.push((
            ProgramId(id.to_owned()),
            root.join("bottles").join(bottle).join("grids").join(file),
        ));
    }
    out
}

/// Icons for every library entry whose `icon` is a file of its bottle's
/// `icons` folder: `<root>/bottles/<bottle>/icons/<file>`. Bottles writes an
/// absolute path; only its last three parts are kept, joined under `root`.
pub fn read_library_icons(yaml: &str, root: &Path) -> Vec<(ProgramId, PathBuf)> {
    if check_text(yaml).is_err() {
        return Vec::new();
    }
    let Ok(docs) = YamlLoader::load_from_str(yaml) else {
        return Vec::new();
    };
    let Some(map) = docs.first().and_then(Yaml::as_hash) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, entry) in map {
        let Some(icon) = entry["icon"].as_str().map(Path::new) else {
            continue;
        };
        let Some(bottle) = entry["bottle"]["path"]
            .as_str()
            .or_else(|| entry["bottle"]["name"].as_str())
        else {
            continue;
        };
        let file = icon.file_name().and_then(|f| f.to_str()).unwrap_or("");
        let folder = icon.parent();
        let inside = folder
            .and_then(Path::file_name)
            .is_some_and(|f| f == "icons")
            && folder
                .and_then(Path::parent)
                .and_then(Path::file_name)
                .is_some_and(|b| b == bottle);
        if !inside || !safe_name(file) || !safe_name(bottle) {
            continue;
        }
        let Some(id) = entry["id"].as_str().or_else(|| key.as_str()) else {
            continue;
        };
        out.push((
            ProgramId(id.to_owned()),
            root.join("bottles").join(bottle).join("icons").join(file),
        ));
    }
    out
}

fn safe_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}
