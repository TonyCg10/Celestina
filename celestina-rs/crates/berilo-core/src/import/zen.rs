//! Zen profile: `zen-sessions.jsonlz4` holds the spaces, pinned tabs and tabs.

use std::path::Path;

use serde::Deserialize;

use super::{read_optional, Builder, FxTab, ImportError};
use crate::profile::MAX_SPACES;

#[derive(Debug, Default, Deserialize)]
struct ZenSessions {
    #[serde(default)]
    spaces: Vec<ZenSpace>,
    #[serde(default)]
    tabs: Vec<FxTab>,
}

#[derive(Debug, Deserialize)]
struct ZenSpace {
    #[serde(default)]
    uuid: String,
    #[serde(default)]
    name: String,
}

/// Adds Zen's spaces and tabs to `builder`; false when the file is missing.
pub(super) fn read(dir: &Path, builder: &mut Builder) -> Result<bool, ImportError> {
    let Some(sessions) = read_optional::<ZenSessions>(&dir.join("zen-sessions.jsonlz4"))? else {
        return Ok(false);
    };
    let mut ids: Vec<(String, Option<usize>)> = Vec::new();
    for space in sessions.spaces.iter().take(MAX_SPACES) {
        ids.push((space.uuid.clone(), builder.add_space(&space.name)));
    }
    for tab in &sessions.tabs {
        let space = tab
            .zen_workspace
            .as_ref()
            .and_then(|w| ids.iter().find(|(id, _)| id == w))
            .and_then(|(_, index)| *index);
        builder.add_tab(space, tab.pinned, tab);
    }
    Ok(true)
}
