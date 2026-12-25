//! Profile registry: list, name checks, ids, colours, edit and delete of saved profiles.

use std::path::Path;

use berilo_core::{Profile, ProfileId, Space, SpaceId, Tab, TabId};

use crate::{session_io, valid_profile_id};

pub const COLOURS: [&str; 6] = [
    "#6cabff", "#8ee0b4", "#f3cf8e", "#f7b27f", "#c4b5fd", "#95a3b3",
];
pub const MAX_NAME_CHARS: usize = 60;
const MAX_ID_BYTES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameError {
    Missing,
    TooLong,
    /// The saved name of the other profile that has it.
    Taken(String),
}

/// The trimmed name, or why it cannot be used. `editing` is the profile whose own name may stay.
pub fn check_name(
    name: &str,
    profiles: &[Profile],
    editing: Option<&ProfileId>,
) -> Result<String, NameError> {
    check_name_among(
        name,
        profiles.iter().map(|p| (&p.id, p.name.as_str())),
        editing,
    )
}

/// `check_name` over any (id, saved name) pairs, such as the picker's entries.
pub fn check_name_among<'a>(
    name: &str,
    others: impl IntoIterator<Item = (&'a ProfileId, &'a str)>,
    editing: Option<&ProfileId>,
) -> Result<String, NameError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NameError::Missing);
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(NameError::TooLong);
    }
    let lower = name.to_lowercase();
    match others
        .into_iter()
        .find(|(id, saved)| Some(*id) != editing && saved.to_lowercase() == lower)
    {
        Some((_, saved)) => Err(NameError::Taken(saved.to_owned())),
        None => Ok(name.to_owned()),
    }
}

pub fn first_free_colour(profiles: &[Profile]) -> &'static str {
    first_free_among(profiles.iter().map(|p| p.colour.as_str()))
}

/// `first_free_colour` over any colours in use.
pub fn first_free_among<'a>(used: impl IntoIterator<Item = &'a str>) -> &'static str {
    let used: Vec<&str> = used.into_iter().collect();
    COLOURS
        .iter()
        .find(|c| !used.iter().any(|u| u.eq_ignore_ascii_case(c)))
        .copied()
        .unwrap_or(COLOURS[0])
}

fn base_letter(c: char) -> char {
    match c {
        '\u{e1}' | '\u{e0}' | '\u{e4}' | '\u{e2}' => 'a',
        '\u{e9}' | '\u{e8}' | '\u{eb}' | '\u{ea}' => 'e',
        '\u{ed}' | '\u{ec}' | '\u{ef}' | '\u{ee}' => 'i',
        '\u{f3}' | '\u{f2}' | '\u{f6}' | '\u{f4}' => 'o',
        '\u{fa}' | '\u{f9}' | '\u{fc}' | '\u{fb}' => 'u',
        '\u{f1}' => 'n',
        '\u{e7}' => 'c',
        other => other,
    }
}

/// A valid id from the name, unique among `taken`.
pub fn slug(name: &str, taken: &[ProfileId]) -> ProfileId {
    let mut base = String::new();
    for c in name.to_lowercase().chars().map(base_letter) {
        let c = if c.is_ascii_lowercase() || c.is_ascii_digit() {
            c
        } else {
            '-'
        };
        if c != '-' || !base.ends_with('-') {
            base.push(c);
        }
    }
    base.truncate(MAX_ID_BYTES);
    let mut base = base.trim_matches('-').to_owned();
    if base.is_empty() {
        base = "perfil".to_owned();
    }
    let exists = |id: &str| taken.iter().any(|t| t.0 == id);
    if !exists(&base) {
        return ProfileId(base);
    }
    for n in 2u32.. {
        let suffix = format!("-{n}");
        let mut cut = base.clone();
        cut.truncate(MAX_ID_BYTES - suffix.len());
        let candidate = format!("{}{suffix}", cut.trim_end_matches('-'));
        if !exists(&candidate) {
            return ProfileId(candidate);
        }
    }
    ProfileId(base)
}

pub fn new_profile(
    name: &str,
    colour: &str,
    profiles: &[Profile],
    default_space: &str,
) -> Result<Profile, NameError> {
    let name = check_name(name, profiles, None)?;
    let taken: Vec<ProfileId> = profiles.iter().map(|p| p.id.clone()).collect();
    let mut profile = Profile::new(slug(&name, &taken), name);
    profile.colour = colour.to_owned();
    let mut space = Space::new(SpaceId(1), default_space);
    space.tabs.push(Tab::new(TabId(1), "about:blank"));
    profile.spaces.push(space);
    Ok(profile)
}

/// Saved profiles in file order; a missing colour takes the by-place one of `session_io`.
pub fn list(data: &Path) -> Vec<Profile> {
    let Some(session) = session_io::load(data) else {
        return Vec::new();
    };
    let mut profiles = session.profiles;
    for (place, profile) in profiles.iter_mut().enumerate() {
        if profile.colour.trim().is_empty() {
            profile.colour = session_io::fallback_colour(place).to_owned();
        }
    }
    profiles
}

/// Blocking: workers only.
pub fn edit(data: &Path, id: &ProfileId, name: &str, colour: &str) -> std::io::Result<()> {
    session_io::update(data, |session| {
        if let Some(p) = session.profiles.iter_mut().find(|p| &p.id == id) {
            p.name = name.to_owned();
            p.colour = colour.to_owned();
        }
    })
}

#[derive(Debug, thiserror::Error)]
pub enum DeleteError {
    #[error("bad profile id")]
    BadId,
    #[error("the profile is open in a window")]
    Open,
    #[error("no such profile")]
    Unknown,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

fn remove_path(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Blocking: workers only. Removes the profile's two folders and its session entries.
pub fn delete(data: &Path, id: &ProfileId, open: &[ProfileId]) -> Result<(), DeleteError> {
    if !valid_profile_id(&id.0) {
        return Err(DeleteError::BadId);
    }
    if open.contains(id) {
        return Err(DeleteError::Open);
    }
    let saved = session_io::load(data).unwrap_or_default();
    if !saved.profiles.iter().any(|p| &p.id == id) {
        return Err(DeleteError::Unknown);
    }
    remove_path(&data.join("perfiles").join(&id.0))?;
    remove_path(&data.join("cef").join(&id.0))?;
    session_io::update(data, |session| {
        session.profiles.retain(|p| &p.id != id);
        session.windows.retain(|w| &w.profile != id);
    })?;
    Ok(())
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
