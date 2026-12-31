//! A library program: executable, arguments, home and setting overrides.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    ids::{BottleSlug, ProgramId},
    settings::ProgramSettings,
};

/// Where a program lives: in a bottle, or loose with its own private prefix.
/// Stored as `loose` or `bottle:<slug>` (toml 0.5 cannot encode newtype variants).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Home {
    Bottle(BottleSlug),
    Loose,
}

/// Text that is neither `loose` nor `bottle:<valid slug>`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid program home {0:?}: expected `loose` or `bottle:<slug>`")]
pub struct InvalidHome(pub String);

impl TryFrom<String> for Home {
    type Error = InvalidHome;
    fn try_from(text: String) -> Result<Self, InvalidHome> {
        if text == "loose" {
            return Ok(Home::Loose);
        }
        text.strip_prefix("bottle:")
            .and_then(|slug| BottleSlug::parse(slug).ok())
            .map(Home::Bottle)
            .ok_or(InvalidHome(text))
    }
}

impl From<Home> for String {
    fn from(home: Home) -> String {
        match home {
            Home::Loose => "loose".to_owned(),
            Home::Bottle(slug) => format!("bottle:{slug}"),
        }
    }
}

/// Where programs are listed; each one hides on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListSection {
    /// The window's library.
    Library,
    /// The program's own list: its environment's page, or the loose ones'.
    Own,
    /// Console mode, in the window and over a game.
    Console,
}

impl ListSection {
    pub const ALL: [ListSection; 3] =
        [ListSection::Library, ListSection::Own, ListSection::Console];
}

/// Who set a program's cover. Tagged by field because toml 0.5 cannot
/// encode a newtype variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CoverOrigin {
    Imported,
    #[serde(rename = "steamgriddb")]
    SteamGridDb {
        grid: u64,
    },
    /// The person picked or removed it: the automatic search leaves it alone.
    Chosen,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub id: ProgramId,
    pub name: String,
    pub exe: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
    #[serde(default)]
    pub args: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<PathBuf>,
    /// Where `cover` came from; `None` with a cover counts as `Imported`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_origin: Option<CoverOrigin>,
    /// The executable's icon from the import, drawn when there is no cover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<PathBuf>,
    pub home: Home,
    #[serde(default)]
    pub settings: ProgramSettings,
    /// The executable did not exist when the program was imported.
    #[serde(default)]
    pub broken: bool,
    /// A Linux program (ELF, script, AppImage): loose, with no prefix and no
    /// runner, started by `launch::native`.
    #[serde(default)]
    pub native: bool,
    /// The sections whose lists leave it out until asked for; it stays
    /// installed. What a list shows is [`crate::activity::Activity::lists`].
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden_in: BTreeSet<ListSection>,
}

impl Program {
    /// The program's folder-of-launch: its `cwd`, else the executable's folder.
    pub fn working_dir(&self) -> PathBuf {
        match &self.cwd {
            Some(dir) => dir.clone(),
            None => self
                .exe
                .parent()
                .map_or_else(PathBuf::new, Path::to_path_buf),
        }
    }
}
