//! Wine version text and the downgrade check that warns before an older runner touches a prefix.

use serde::{Deserialize, Serialize};

/// A Wine build's version as shown by `wine --version`, with `(major, minor)` read out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct WineVersion {
    text: String,
    major: u32,
    minor: u32,
}

/// Text with no `major.minor` number.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("no wine version number in {0:?}")]
pub struct VersionError(pub String);

impl WineVersion {
    /// Reads the first `N.M` in the text: `wine-10.0-20260425 (CachyOS)` is 10.0.
    pub fn parse(text: &str) -> Result<Self, VersionError> {
        let err = || VersionError(text.to_owned());
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i].is_ascii_digit() {
                let (major, after) = number(bytes, i);
                if bytes.get(after) == Some(&b'.')
                    && bytes.get(after + 1).is_some_and(u8::is_ascii_digit)
                {
                    let (minor, _) = number(bytes, after + 1);
                    return Ok(Self {
                        text: text.to_owned(),
                        major: major.ok_or_else(err)?,
                        minor: minor.ok_or_else(err)?,
                    });
                }
                i = after;
            } else {
                i += 1;
            }
        }
        Err(err())
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn major(&self) -> u32 {
        self.major
    }

    pub fn minor(&self) -> u32 {
        self.minor
    }
}

/// Digits starting at `start`: the value (None on overflow) and the index after them.
fn number(bytes: &[u8], start: usize) -> (Option<u32>, usize) {
    let mut end = start;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let value = std::str::from_utf8(&bytes[start..end])
        .ok()
        .and_then(|s| s.parse().ok());
    (value, end)
}

impl TryFrom<String> for WineVersion {
    type Error = VersionError;
    fn try_from(text: String) -> Result<Self, VersionError> {
        Self::parse(&text)
    }
}

impl From<WineVersion> for String {
    fn from(v: WineVersion) -> String {
        v.text
    }
}

/// True when `chosen` is older than the version that last touched the prefix (major.minor).
pub fn downgrade(prefix_last: &WineVersion, chosen: &WineVersion) -> bool {
    (chosen.major, chosen.minor) < (prefix_last.major, prefix_last.minor)
}
