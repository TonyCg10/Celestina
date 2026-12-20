//! The user's own sources: checking a new one and appending it to `catalogue.toml`.

use serde::Serialize;

use super::{defaults, merge, CatalogueError, Forge, Source};

/// Why a source cannot be added.
#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("the source needs a name")]
    EmptyName,
    #[error("a source named {0:?} already exists")]
    DuplicateName(String),
    #[error("the repository must be `owner/name` with letters, digits, `-`, `_` or `.`")]
    BadRepo,
    #[error("only GitHub releases are read")]
    UnsupportedForge,
    #[error("the {0} pattern must be a file name without `/`")]
    BadPattern(&'static str),
    #[error("the written source does not read back the same")]
    NotKept,
    #[error(transparent)]
    Catalogue(#[from] CatalogueError),
    #[error("cannot write the source: {0}")]
    Write(#[from] toml::ser::Error),
}

fn safe_part(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn pattern_ok(pattern: &str) -> bool {
    !pattern.trim().is_empty() && !pattern.contains('/') && !pattern.chars().any(|c| c.is_control())
}

/// Checks the fields a person typed: name, `owner/name`, GitHub, patterns.
///
/// # Errors
///
/// The first [`SourceError`] found.
pub fn validate_source(source: &Source) -> Result<(), SourceError> {
    if source.name.trim().is_empty() || source.name.chars().any(|c| c.is_control()) {
        return Err(SourceError::EmptyName);
    }
    if source.forge != Forge::Github {
        return Err(SourceError::UnsupportedForge);
    }
    let mut parts = source.repo.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(name), None) if safe_part(owner) && safe_part(name) => {}
        _ => return Err(SourceError::BadRepo),
    }
    if !pattern_ok(&source.asset.0) {
        return Err(SourceError::BadPattern("file"));
    }
    if source.checksum.as_ref().is_some_and(|g| !pattern_ok(&g.0)) {
        return Err(SourceError::BadPattern("checksum"));
    }
    Ok(())
}

#[derive(Serialize)]
struct One<'a> {
    source: [&'a Source; 1],
}

/// `existing` (the file's text) with `source` added as a `[[source]]` table.
/// The result is parsed again with [`merge`] before it is returned, and a
/// name already in the shipped sources or in `existing` is refused.
///
/// # Errors
///
/// [`SourceError`] when the source is invalid, its name is taken, `existing`
/// does not parse, or the result would exceed the file's cap.
pub fn append_source(existing: &str, source: &Source) -> Result<String, SourceError> {
    validate_source(source)?;
    let taken = merge(defaults(), existing)?;
    if taken.iter().any(|s| s.name == source.name) {
        return Err(SourceError::DuplicateName(source.name.clone()));
    }
    let table = toml::to_string(&One { source: [source] })?;
    let mut out = String::with_capacity(existing.len() + table.len() + 1);
    out.push_str(existing);
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(&table);
    let merged = merge(defaults(), &out)?;
    if !merged.iter().any(|s| s == source) {
        return Err(SourceError::NotKept);
    }
    Ok(out)
}

/// [`merge`] that keeps only the user's sources [`validate_source`] accepts:
/// the file is written by hand too, and a source's repository goes into a
/// URL. Returns the sources and how many of the user's were left out.
///
/// # Errors
///
/// As [`merge`]: a file too large or not TOML.
pub fn merge_checked(
    defaults: Vec<Source>,
    user_toml: &str,
) -> Result<(Vec<Source>, usize), CatalogueError> {
    let user = merge(Vec::new(), user_toml)?;
    let (valid, invalid): (Vec<Source>, Vec<Source>) =
        user.into_iter().partition(|s| validate_source(s).is_ok());
    let mut out = defaults;
    for source in valid {
        match out.iter_mut().find(|s| s.name == source.name) {
            Some(slot) => *slot = source,
            None => out.push(source),
        }
    }
    Ok((out, invalid.len()))
}
