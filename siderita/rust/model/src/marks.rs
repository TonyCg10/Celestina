//! What the side panel lists from the person's marks: the XDG places that
//! exist (`places.rs`), the bookmarks (`bookmarks.rs`) and the starred paths
//! (`favorites.rs`), each row holding the byte path its key decodes to.

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

use crate::{
    bookmarks::Bookmark,
    copy, display,
    location::Location,
    pathkey,
    sidedata::{SideData, SideRow},
};

/// The places Siderita offers, in order: the key the settings hide them
/// by (Qt's catalogue), the label and the icon. `HOME`, `RECENT` and
/// `TRASH` are always there; the XDG ones when `places` resolved them.
const PLACES: [(&str, &str, &str); 9] = [
    ("HOME", copy::PLACE_HOME, "go-home"),
    ("DESKTOP", copy::PLACE_DESKTOP, "monitor"),
    ("DOCUMENTS", copy::PLACE_DOCUMENTS, "files"),
    ("DOWNLOAD", copy::PLACE_DOWNLOADS, "folder-down"),
    ("MUSIC", copy::PLACE_MUSIC, "music"),
    ("PICTURES", copy::PLACE_PICTURES, "image"),
    ("VIDEOS", copy::PLACE_VIDEOS, "film"),
    ("RECENT", copy::PLACE_RECENT, "clock-arrow-up"),
    ("TRASH", copy::PLACE_TRASH, "user-trash"),
];

/// The settings key of a places row, found by its icon (one per place).
pub fn place_key(row: &SideRow) -> Option<&'static str> {
    PLACES
        .iter()
        .find(|(_, _, icon)| *icon == row.icon)
        .map(|(key, _, _)| *key)
}

/// The places rows not in `hidden`: home, the XDG folders `places`
/// resolved, then `Recientes` and `Papelera`.
fn place_rows(home: &Path, places: &HashMap<String, PathBuf>, hidden: &[String]) -> Vec<SideRow> {
    PLACES
        .iter()
        .filter(|(key, _, _)| !hidden.iter().any(|h| h == key))
        .filter_map(|&(key, label, icon)| {
            let target = match key {
                "HOME" => Location::Folder(home.to_path_buf()),
                "RECENT" => Location::Recent,
                "TRASH" => Location::Trash,
                _ => Location::Folder(places.get(key)?.clone()),
            };
            Some(SideRow {
                label: label.to_owned(),
                icon,
                target,
            })
        })
        .collect()
}

/// The side panel's data from the marks; a key that does not decode is
/// skipped rather than guessed at.
pub fn side_data(
    home: &Path,
    places: &HashMap<String, PathBuf>,
    bookmarks: &[Bookmark],
    favorites: &BTreeSet<String>,
) -> SideData {
    SideData {
        places: place_rows(home, places, &[]),
        bookmarks: bookmarks
            .iter()
            .filter_map(|mark| {
                let path = pathkey::decode_str(&mark.path).ok()?;
                Some(SideRow {
                    label: mark.name.clone(),
                    icon: "folder",
                    target: Location::Folder(path),
                })
            })
            .collect(),
        favorites: favorites
            .iter()
            .filter_map(|key| {
                let path = pathkey::decode_str(key).ok()?;
                Some(SideRow {
                    label: display::display_name(&path),
                    icon: "star",
                    target: Location::Folder(path),
                })
            })
            .collect(),
        ..SideData::default()
    }
}

/// The marks saved in Siderita's config, read now.
pub fn load(home: &Path) -> SideData {
    match crate::settings::config_dir() {
        Some(dir) => load_in(home, &dir),
        None => side_data(home, &crate::places::resolve(), &[], &BTreeSet::new()),
    }
}

/// The marks saved in the config folder `dir`, with the places and the
/// count of devices the settings hide.
pub fn load_in(home: &Path, dir: &Path) -> SideData {
    let settings = crate::settings::load_from(&crate::settings::file_in(dir));
    let places = crate::places::resolve();
    let mut side = side_data(
        home,
        &places,
        &crate::bookmarks::load_from(&crate::bookmarks::file_in(dir)),
        &crate::favorites::load_from(&crate::favorites::file_in(dir)),
    );
    side.places = place_rows(home, &places, &settings.hidden_places);
    side.hidden_places = settings.hidden_places.len();
    side.hidden_devices = settings.hidden_devices.len();
    side
}
