//! Floorp profile: workspaces become spaces, container bindings decide the rest.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

use super::{read_optional, Builder, FxSession, ImportError};
use crate::profile::MAX_SPACES;
use crate::store::{read_bounded, StoreError, MAX_FILE_BYTES};

#[derive(Debug, Deserialize)]
struct FloorpWorkspace {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
}

/// Adds Floorp's workspaces and tabs to `builder`; false when there was nothing.
///
/// A tab goes to its workspace; without one, to the workspace its container is
/// bound to. Containers themselves do not carry over: the space is the unit.
pub(super) fn read(dir: &Path, builder: &mut Builder) -> Result<bool, ImportError> {
    let mut files: Vec<_> = std::fs::read_dir(dir.join("workspaces"))
        .map(|listing| {
            listing
                .take(MAX_SPACES * 4)
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "jsonlz4"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let bindings = read_bindings(&dir.join("floorp-workspace-container-bindings.json"))?;
    let mut spaces: Vec<(String, Option<usize>)> = Vec::new();
    for file in files.iter().take(MAX_SPACES) {
        if let Some(ws) = read_optional::<FloorpWorkspace>(file)? {
            spaces.push((ws.id, builder.add_space(&ws.name)));
        }
    }
    let session =
        read_optional::<FxSession>(&dir.join("sessionstore-backups").join("recovery.jsonlz4"))?;
    let found = session.is_some() || !spaces.is_empty();
    for tab in session.into_iter().flat_map(FxSession::into_tabs) {
        let by_id = |id: &str| spaces.iter().find(|(s, _)| s == id).and_then(|(_, i)| *i);
        let space = tab.floorp_workspace.as_deref().and_then(by_id).or_else(|| {
            let container = tab.user_context_id?;
            let (workspace, _) = bindings.iter().find(|(_, c)| **c == container)?;
            by_id(workspace)
        });
        builder.add_tab(space, tab.pinned, &tab);
    }
    Ok(found)
}

/// Workspace id to container id; a missing file means no bindings.
fn read_bindings(path: &Path) -> Result<HashMap<String, u64>, ImportError> {
    let bytes = match read_bounded(path, MAX_FILE_BYTES) {
        Ok(bytes) => bytes,
        Err(StoreError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
            return Ok(HashMap::new());
        }
        Err(e) => return Err(e.into()),
    };
    serde_json::from_slice(&bytes).map_err(|source| ImportError::Json {
        path: path.to_path_buf(),
        source,
    })
}
