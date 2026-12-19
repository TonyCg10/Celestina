//! What the side panel lists, as plain values: its sections and the rows of
//! places, volumes, phones, favorites and bookmarks the window draws.

use std::path::{Path, PathBuf};

use crate::{copy, location::Location};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Places,
    Devices,
    Phone,
    Favorites,
    Bookmarks,
}

impl Section {
    pub const ALL: [Section; 5] = [
        Section::Places,
        Section::Devices,
        Section::Phone,
        Section::Favorites,
        Section::Bookmarks,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::Places => copy::SECTION_PLACES,
            Section::Devices => copy::SECTION_DEVICES,
            Section::Phone => copy::SECTION_PHONE,
            Section::Favorites => copy::SECTION_FAVORITES,
            Section::Bookmarks => copy::SECTION_BOOKMARKS,
        }
    }

    /// The phone section is static: no chevron, no hover.
    pub fn collapsible(self) -> bool {
        self != Section::Phone
    }
}

/// A row that opens a location.
#[derive(Clone, Debug, PartialEq)]
pub struct SideRow {
    pub label: String,
    pub icon: &'static str,
    pub target: Location,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Volume {
    pub row: SideRow,
    pub mounted: bool,
    /// The device node (`/dev/sdb1`) the volume is named by in every action:
    /// the rows are sorted by name and rebuilt on every hotplug.
    pub device: String,
    /// Part of the running system: never renamed or formatted. A volume of
    /// unknown data counts as system.
    pub system: bool,
    /// Its file system takes a label.
    pub can_label: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Phone {
    /// Magnetita's stable id.
    pub id: String,
    pub label: String,
    pub connected: bool,
    /// Where it is mounted; `None` while it is not (the row opens nothing).
    pub mount: Option<PathBuf>,
}

/// What the panel lists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SideData {
    pub places: Vec<SideRow>,
    pub volumes: Vec<Volume>,
    pub phones: Vec<Phone>,
    pub favorites: Vec<SideRow>,
    pub bookmarks: Vec<SideRow>,
    pub hidden_devices: usize,
    /// How many places the settings hide.
    pub hidden_places: usize,
    /// The volumes' rows carry no eject button (the picker's).
    pub no_eject: bool,
}

impl SideData {
    /// The default catalogue of places under `home`.
    pub fn catalogue(home: &Path) -> SideData {
        let folder = |dir: &str, label: &str, icon| SideRow {
            label: label.to_owned(),
            icon,
            target: Location::Folder(home.join(dir)),
        };
        SideData {
            places: vec![
                SideRow {
                    label: copy::PLACE_HOME.to_owned(),
                    icon: "go-home",
                    target: Location::Folder(home.to_path_buf()),
                },
                folder("Desktop", copy::PLACE_DESKTOP, "monitor"),
                folder("Documents", copy::PLACE_DOCUMENTS, "files"),
                folder("Downloads", copy::PLACE_DOWNLOADS, "folder-down"),
                folder("Music", copy::PLACE_MUSIC, "music"),
                folder("Pictures", copy::PLACE_PICTURES, "image"),
                folder("Videos", copy::PLACE_VIDEOS, "film"),
                SideRow {
                    label: copy::PLACE_RECENT.to_owned(),
                    icon: "clock-arrow-up",
                    target: Location::Recent,
                },
                SideRow {
                    label: copy::PLACE_TRASH.to_owned(),
                    icon: "user-trash",
                    target: Location::Trash,
                },
            ],
            ..SideData::default()
        }
    }

    /// Whether `section` has anything to show (bookmarks always do).
    pub fn shows(&self, section: Section) -> bool {
        match section {
            Section::Places | Section::Bookmarks => true,
            Section::Devices => !self.volumes.is_empty() || self.hidden_devices > 0,
            Section::Phone => !self.phones.is_empty(),
            Section::Favorites => !self.favorites.is_empty(),
        }
    }
}
