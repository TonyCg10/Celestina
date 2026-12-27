//! Files and folders handed to an isolated application through the document portal (protocol 10):
//! the `handed` answer and the bounds of `handed_withdraw`.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::profiles::PathMode;
use crate::proto::open_enum;

/// The most ids one `handed_withdraw` names, and the most items one answer lists.
pub const MAX_HANDED_IDS: usize = 256;

open_enum!(HandedKind { File => "file", Folder => "folder" });

/// One document the application may read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandedItem {
    /// The portal's document id.
    pub id: String,
    /// The host path, lossy UTF-8.
    pub path: String,
    pub kind: HandedKind,
    pub mode: PathMode,
    /// Nothing is at `path` any more; `kind` is then `file`.
    pub missing: bool,
}

/// The answer to `handed`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Handed {
    /// Sorted by path, at most [`MAX_HANDED_IDS`].
    pub items: Vec<HandedItem>,
    /// Documents that did not fit in `items`.
    pub more: u32,
}

/// A document id: 1 to 64 bytes of `[A-Za-z0-9_-]`.
#[must_use]
pub fn valid_handed_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
