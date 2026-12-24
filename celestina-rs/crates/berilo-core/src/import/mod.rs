//! Import from Zen and Floorp profiles: read-only, bounded, web addresses only.

mod floorp;
pub mod mozlz4;
mod zen;

use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::bookmarks::{Bookmarks, Node, MAX_DEPTH, MAX_NODES};
use crate::profile::{ProfileId, MAX_SPACES, MAX_TABS};
use crate::space::{Space, SpaceId};
use crate::store::{read_bounded, StoreError};
use crate::tab::{clamp_title, is_restorable_url, Tab, TabId, TabState};
pub use mozlz4::MozLz4Error;

const MAX_INI_BYTES: u64 = 64 * 1024;
const MAX_BACKUP_FILES: usize = 10_000;
const DEFAULT_SPACE_NAME: &str = "Imported";

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    MozLz4(#[from] MozLz4Error),
    #[error("cannot read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot parse {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("no usable profile in profiles.ini")]
    NoProfile,
    #[error("profile path {0:?} leaves the browser folder")]
    UnsafePath(String),
    #[error("nothing to import under {0}")]
    NothingFound(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Browser {
    Zen,
    Floorp,
}

impl Browser {
    /// The Berilo profile that receives this browser's import.
    pub fn target_profile(self) -> &'static str {
        match self {
            Browser::Zen => "trabajo",
            Browser::Floorp => "personal",
        }
    }

    /// The browser's data folder under the user's home directory.
    pub fn default_root(self, home: &Path) -> PathBuf {
        match self {
            Browser::Zen => home.join(".config/zen"),
            Browser::Floorp => home.join(".var/app/one.ablaze.floorp/.floorp"),
        }
    }
}

/// What an import found, for the caller to merge into the target profile.
/// Ids are numbered from the `first_id` given; `next_id` is the first unused.
#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    pub profile: ProfileId,
    pub spaces: Vec<Space>,
    pub pinned: Vec<Tab>,
    pub bookmarks: Bookmarks,
    pub next_id: u64,
}

/// Reads the default profile under `root` (the browser's data folder).
pub fn import(browser: Browser, root: &Path, first_id: u64) -> Result<Imported, ImportError> {
    let dir = default_profile_dir(root)?;
    let mut builder = Builder::new(first_id);
    let found = match browser {
        Browser::Zen => zen::read(&dir, &mut builder)?,
        Browser::Floorp => floorp::read(&dir, &mut builder)?,
    };
    let bookmarks = read_bookmarks(&dir)?;
    if !found && bookmarks.roots.is_empty() {
        return Err(ImportError::NothingFound(dir));
    }
    Ok(builder.finish(ProfileId(browser.target_profile().into()), bookmarks))
}

/// Firefox session tab; Zen and Floorp add their own keys. Other keys are ignored.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct FxTab {
    #[serde(default)]
    entries: Vec<FxEntry>,
    /// 1-based position of the current entry.
    #[serde(default)]
    index: usize,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, rename = "zenWorkspace")]
    pub zen_workspace: Option<String>,
    #[serde(default, rename = "floorpWorkspaceId")]
    pub floorp_workspace: Option<String>,
    #[serde(default, rename = "userContextId")]
    pub user_context_id: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
struct FxEntry {
    #[serde(default)]
    url: String,
    #[serde(default)]
    title: String,
}

impl FxTab {
    /// URL and title of the entry the tab shows.
    pub fn current(&self) -> Option<(&str, &str)> {
        let at = if self.index == 0 {
            self.entries.len().checked_sub(1)?
        } else {
            (self.index - 1).min(self.entries.len().checked_sub(1)?)
        };
        let entry = self.entries.get(at)?;
        Some((&entry.url, &entry.title))
    }
}

/// Collects spaces and tabs under the caps, assigning ids.
pub(crate) struct Builder {
    next_id: u64,
    spaces: Vec<Space>,
    pinned: Vec<Tab>,
    tabs: usize,
}

impl Builder {
    fn new(first_id: u64) -> Self {
        Self {
            next_id: first_id,
            spaces: Vec::new(),
            pinned: Vec::new(),
            tabs: 0,
        }
    }

    fn id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Returns the new space's index, or `None` past the space cap.
    pub fn add_space(&mut self, name: &str) -> Option<usize> {
        if self.spaces.len() >= MAX_SPACES {
            return None;
        }
        let mut name = name.to_owned();
        clamp_title(&mut name);
        let id = SpaceId(self.id());
        self.spaces.push(Space::new(id, name));
        Some(self.spaces.len() - 1)
    }

    /// Adds a tab to `space` (the first space when `None`), or to the pinned
    /// row. Anything that is not a web address, or is over the caps, is dropped.
    pub fn add_tab(&mut self, space: Option<usize>, pinned: bool, tab: &FxTab) {
        let Some((url, title)) = tab.current() else {
            return;
        };
        if self.tabs >= MAX_TABS || !is_restorable_url(url) {
            return;
        }
        let mut title = title.to_owned();
        clamp_title(&mut title);
        let mut made = Tab::new(TabId(self.id()), url);
        made.title = title;
        made.state = TabState::Sleeping;
        self.tabs += 1;
        if pinned {
            self.pinned.push(made);
            return;
        }
        let index = match space {
            Some(i) if i < self.spaces.len() => Some(i),
            _ if !self.spaces.is_empty() => Some(0),
            _ => self.add_space(DEFAULT_SPACE_NAME),
        };
        match index.and_then(|i| self.spaces.get_mut(i)) {
            Some(space) => space.tabs.push(made),
            None => self.tabs -= 1,
        }
    }

    fn finish(self, profile: ProfileId, mut bookmarks: Bookmarks) -> Imported {
        bookmarks.sanitize();
        Imported {
            profile,
            spaces: self.spaces,
            pinned: self.pinned,
            bookmarks,
            next_id: self.next_id,
        }
    }
}

/// Firefox session file: `windows[].tabs[]`.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct FxSession {
    #[serde(default)]
    windows: Vec<FxWindow>,
}

#[derive(Debug, Default, Deserialize)]
struct FxWindow {
    #[serde(default)]
    tabs: Vec<FxTab>,
}

impl FxSession {
    pub fn into_tabs(self) -> impl Iterator<Item = FxTab> {
        self.windows.into_iter().flat_map(|w| w.tabs)
    }
}

/// Reads an optional mozLz4 JSON file; `None` when it does not exist.
pub(crate) fn read_optional<T: serde::de::DeserializeOwned>(
    path: &Path,
) -> Result<Option<T>, ImportError> {
    match mozlz4::read_json(path) {
        Ok(value) => Ok(Some(value)),
        Err(MozLz4Error::Store(StoreError::Io { source, .. }))
            if source.kind() == std::io::ErrorKind::NotFound =>
        {
            Ok(None)
        }
        Err(e) => Err(e.into()),
    }
}

#[derive(Debug, Deserialize)]
struct FxBookmark {
    #[serde(default)]
    title: Option<String>,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    uri: Option<String>,
    #[serde(default)]
    children: Vec<FxBookmark>,
}

/// Newest `bookmarkbackups/*.jsonlz4` as a bookmark tree; empty when there is none.
fn read_bookmarks(profile: &Path) -> Result<Bookmarks, ImportError> {
    let dir = profile.join("bookmarkbackups");
    let Ok(listing) = std::fs::read_dir(&dir) else {
        return Ok(Bookmarks::default());
    };
    // Backup names start with their date, so the greatest name is the newest.
    let newest = listing
        .take(MAX_BACKUP_FILES)
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".jsonlz4"))
        .max_by_key(|e| e.file_name());
    let Some(file) = newest else {
        return Ok(Bookmarks::default());
    };
    let Some(root) = read_optional::<FxBookmark>(&file.path())? else {
        return Ok(Bookmarks::default());
    };
    let mut budget = MAX_NODES;
    let mut roots = Vec::new();
    for child in root.children {
        convert(child, 1, &mut budget, &mut roots);
    }
    Ok(Bookmarks { roots })
}

fn convert(node: FxBookmark, depth: usize, budget: &mut usize, out: &mut Vec<Node>) {
    if *budget == 0 || depth > MAX_DEPTH + 1 {
        return;
    }
    let title = node.title.unwrap_or_default();
    if node.kind.ends_with("place-container") {
        *budget -= 1;
        let mut children = Vec::new();
        for child in node.children {
            convert(child, depth + 1, budget, &mut children);
        }
        out.push(Node::Folder { title, children });
    } else if let Some(url) = node.uri.filter(|u| is_restorable_url(u)) {
        *budget -= 1;
        out.push(Node::Bookmark { title, url });
    }
}

/// Folder of the default profile named by `profiles.ini` under `root`.
pub fn default_profile_dir(root: &Path) -> Result<PathBuf, ImportError> {
    let raw = read_bounded(&root.join("profiles.ini"), MAX_INI_BYTES)?;
    let text = String::from_utf8_lossy(&raw);
    let sections = parse_ini(&text);
    let get = |section: &Section, key: &str| -> Option<String> {
        section
            .1
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.clone())
    };
    let install = sections
        .iter()
        .filter(|s| s.0.starts_with("Install"))
        .find_map(|s| get(s, "Default").map(|p| (p, true)));
    let profile = || {
        let profiles = sections.iter().filter(|s| s.0.starts_with("Profile"));
        let chosen = profiles
            .clone()
            .find(|s| get(s, "Default").as_deref() == Some("1"))
            .or_else(|| profiles.clone().next())?;
        let path = get(chosen, "Path")?;
        let relative = get(chosen, "IsRelative").as_deref() != Some("0");
        Some((path, relative))
    };
    let (path, relative) = install.or_else(profile).ok_or(ImportError::NoProfile)?;
    let rel = Path::new(&path);
    if relative {
        if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(ImportError::UnsafePath(path));
        }
        Ok(root.join(rel))
    } else if rel.is_absolute() {
        Ok(rel.to_path_buf())
    } else {
        Err(ImportError::UnsafePath(path))
    }
}

type Section = (String, Vec<(String, String)>);

/// Minimal INI reader: `[Section]` headers and `key=value` lines, bounded.
fn parse_ini(text: &str) -> Vec<Section> {
    const MAX_SECTIONS: usize = 256;
    const MAX_LINES: usize = 4096;
    let mut sections: Vec<Section> = Vec::new();
    for line in text.lines().take(MAX_LINES) {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if sections.len() >= MAX_SECTIONS {
                break;
            }
            sections.push((name.to_owned(), Vec::new()));
        } else if let (Some((key, value)), Some(section)) =
            (line.split_once('='), sections.last_mut())
        {
            section
                .1
                .push((key.trim().to_owned(), value.trim().to_owned()));
        }
    }
    sections
}

#[cfg(test)]
mod tests;
