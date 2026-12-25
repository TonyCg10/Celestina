//! Floorp profile: workspaces become spaces, container bindings decide the rest.
//! Floorp 12 keeps its workspaces in `prefs.js` and a bindings file of another
//! shape; older versions had one file per workspace and a flat bindings map.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

use super::{read_optional, Builder, FxSession, ImportError};
use crate::profile::MAX_SPACES;
use crate::store::{read_bounded, StoreError, MAX_FILE_BYTES};

/// The `floorp.workspaces.v4.store` pref: `data` is `[id, workspace]` pairs.
#[derive(Debug, Deserialize)]
struct WorkspaceStore {
    #[serde(default)]
    data: Vec<(String, StoredWorkspace)>,
    #[serde(default)]
    order: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct StoredWorkspace {
    #[serde(default)]
    name: String,
}

const STORE_PREF: &str = "user_pref(\"floorp.workspaces.v4.store\", ";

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
    if spaces.is_empty() {
        for (id, name) in stored_workspaces(dir).into_iter().take(MAX_SPACES) {
            spaces.push((id, builder.add_space(&name)));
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

/// Floorp 12's workspaces from `prefs.js`, in their order; none without the pref.
fn stored_workspaces(dir: &Path) -> Vec<(String, String)> {
    // Floorp's own settings file only names the spaces: unreadable, the tabs
    // still come in, in the first space.
    let Ok(bytes) = read_bounded(&dir.join("prefs.js"), MAX_FILE_BYTES) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    // The pref's value is a JSON string literal holding the store's JSON.
    let Some(store) = text
        .lines()
        .find_map(|line| line.strip_prefix(STORE_PREF)?.strip_suffix(");"))
        .and_then(|literal| serde_json::from_str::<String>(literal).ok())
        .and_then(|json| serde_json::from_str::<WorkspaceStore>(&json).ok())
    else {
        return Vec::new();
    };
    let mut named: HashMap<String, String> = store
        .data
        .into_iter()
        .map(|(id, ws)| (id, ws.name))
        .collect();
    let mut ordered: Vec<(String, String)> = store
        .order
        .iter()
        .filter_map(|id| Some((id.clone(), named.remove(id)?)))
        .collect();
    let mut rest: Vec<_> = named.into_iter().collect();
    rest.sort();
    ordered.extend(rest);
    ordered
}

/// Workspace id to container id; a missing file, or Floorp 12's file of
/// another shape, means no bindings.
fn read_bindings(path: &Path) -> Result<HashMap<String, u64>, ImportError> {
    let bytes = match read_bounded(path, MAX_FILE_BYTES) {
        Ok(bytes) => bytes,
        Err(StoreError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
            return Ok(HashMap::new());
        }
        Err(e) => return Err(e.into()),
    };
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|source| ImportError::Json {
            path: path.to_path_buf(),
            source,
        })?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}
