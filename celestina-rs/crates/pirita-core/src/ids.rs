//! Program ids and bottle slugs (file-name-safe bottle identifiers).

use serde::{Deserialize, Serialize};

/// The identity of a program in Pirita's library (a UUID's text).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProgramId(pub String);

impl ProgramId {
    /// Whether the id can name a file as it is: ASCII letters, digits, `-`
    /// and `_`, 1 to 128 bytes (a UUID is).
    pub fn is_file_name(&self) -> bool {
        (1..=128).contains(&self.0.len())
            && self
                .0
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    }
}

/// A bottle's folder and file name: ASCII `[a-z0-9-]`, never empty.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BottleSlug(String);

/// Text that is not a valid slug.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid bottle slug {0:?}: expected non-empty ASCII [a-z0-9-]")]
pub struct InvalidSlug(pub String);

/// Slug used when a name leaves nothing after cleaning.
const FALLBACK: &str = "bottle";

impl BottleSlug {
    /// Lowercases, turns every other character into `-`, collapses and trims
    /// dashes. A name with no usable character becomes `bottle`.
    pub fn from_name(name: &str) -> Self {
        let mut out = String::new();
        let mut pending_dash = false;
        for c in name.chars() {
            if c.is_ascii_alphanumeric() {
                if pending_dash && !out.is_empty() {
                    out.push('-');
                }
                pending_dash = false;
                out.push(c.to_ascii_lowercase());
            } else {
                pending_dash = true;
            }
        }
        if out.is_empty() {
            out.push_str(FALLBACK);
        }
        Self(out)
    }

    /// Accepts text that is already a slug (what a file holds).
    pub fn parse(text: &str) -> Result<Self, InvalidSlug> {
        let ok = !text.is_empty()
            && text
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if ok {
            Ok(Self(text.to_owned()))
        } else {
            Err(InvalidSlug(text.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for BottleSlug {
    type Error = InvalidSlug;
    fn try_from(text: String) -> Result<Self, InvalidSlug> {
        Self::parse(&text)
    }
}

impl From<BottleSlug> for String {
    fn from(slug: BottleSlug) -> String {
        slug.0
    }
}

impl std::fmt::Display for BottleSlug {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
