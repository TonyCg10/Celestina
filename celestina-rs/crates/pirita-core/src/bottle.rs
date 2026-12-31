//! A bottle (Wine prefix): its base settings, dependencies and last-applied state.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{ids::BottleSlug, settings::BaseSettings, version::WineVersion};

/// Where a dependency was installed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DependencySource {
    Bottles,
    Winetricks,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dependency {
    pub name: String,
    pub source: DependencySource,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bottle {
    pub slug: BottleSlug,
    pub name: String,
    #[serde(default)]
    pub base: BaseSettings,
    /// Windows version the prefix emulates (e.g. `win10`).
    #[serde(default)]
    pub windows: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<Dependency>,
    /// Wine that last touched the prefix, for the downgrade warning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_wine: Option<WineVersion>,
    /// Registry values already written, so a launch writes only what changed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub applied_registry: BTreeMap<String, String>,
    /// Folders came from Bottles' permissions (shown as a sub-line).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folders_from_bottles: bool,
}

impl Bottle {
    /// An empty bottle named `name` with default settings.
    pub fn new(name: &str) -> Self {
        Self {
            slug: BottleSlug::from_name(name),
            name: name.to_owned(),
            base: BaseSettings::default(),
            windows: String::new(),
            dependencies: Vec::new(),
            last_wine: None,
            applied_registry: BTreeMap::new(),
            folders_from_bottles: false,
        }
    }
}

/// The verb a name Bottles recorded stands for; a name that is already a verb is its own.
pub fn verb_of_bottles_name(name: &str) -> &str {
    match name {
        "vcredist2005" => "vcrun2005",
        "vcredist2008" => "vcrun2008",
        "vcredist2010" => "vcrun2010",
        "vcredist2012" => "vcrun2012",
        "vcredist2013" => "vcrun2013",
        "vcredist2015" => "vcrun2015",
        "vcredist2019" => "vcrun2019",
        "vcredist2022" => "vcrun2022",
        "d3dx11" => "d3dx11_43",
        "arial32" => "corefonts",
        other => other,
    }
}

/// Whether `bottle` has `verb`, under its own name or a Bottles one mapped to it.
pub fn is_installed(bottle: &Bottle, verb: &str) -> bool {
    bottle
        .dependencies
        .iter()
        .any(|dependency| verb_of_bottles_name(&dependency.name) == verb)
}
