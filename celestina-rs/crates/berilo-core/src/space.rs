//! A space: a named, ordered group of tabs inside a profile.

use serde::{Deserialize, Serialize};

use crate::tab::Tab;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SpaceId(pub u64);

/// Its place in the bottom row is its place in `Profile::spaces`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Space {
    pub id: SpaceId,
    pub name: String,
    /// Name from the suite's icon set.
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub tabs: Vec<Tab>,
    /// Keys this build does not know, written back untouched.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Space {
    pub fn new(id: SpaceId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            icon: String::new(),
            tabs: Vec::new(),
            extra: serde_json::Map::new(),
        }
    }
}
