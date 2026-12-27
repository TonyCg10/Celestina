//! The footprint inventory (protocol 12): which application created or writes each folder of
//! the home, the `footprint` request and its pages.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::proto::open_enum;

/// The most items the inventory holds, and the most a client reads across pages.
pub const MAX_FOOTPRINT_ITEMS: usize = 4096;

open_enum!(WriterKind {
    Flatpak => "flatpak",
    Desktop => "desktop",
    Unit => "unit",
    Exe => "exe",
    Unknown => "unknown",
});

/// Who wrote: an application id, a unit or the path of an executable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Writer {
    pub kind: WriterKind,
    #[serde(default)]
    pub id: String,
}

/// One folder and one writer of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintItem {
    pub path: String,
    pub writer: Writer,
    /// The pacman package that owns the executable or the `.desktop` file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// The writer created the folder.
    #[serde(default)]
    pub created: bool,
    /// A folder of the person's documents, never offered.
    #[serde(default)]
    pub documents: bool,
    pub first_seen: String,
    pub last_seen: String,
}

/// The whole inventory, every page read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Footprint {
    /// `calistod` delivers events now.
    pub observing: bool,
    /// Absent when nothing was ever observed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    pub items: Vec<FootprintItem>,
}
