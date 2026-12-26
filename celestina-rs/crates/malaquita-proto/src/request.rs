//! The helper's request: its argv is the whole request, never stdin.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{MAX_NAMES, MAX_NAME_LEN};

/// Why a request or an operation was refused before anything privileged ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// No operation word.
    Empty,
    /// The first word is not an operation the helper knows.
    UnknownOperation(String),
    /// A package name outside `[a-z0-9@._+-]{1,128}` or starting with `-` or `.`.
    BadName(String),
    /// More than [`MAX_NAMES`] names.
    TooManyNames(usize),
    /// An operation that needs names got none.
    MissingNames,
    /// An operation that takes no names got some, or an unknown flag came.
    Unexpected(String),
    /// A path that is not an absolute `.pkg.tar.zst` path.
    BadPath(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "no operation"),
            Self::UnknownOperation(word) => write!(f, "unknown operation {word:?}"),
            Self::BadName(name) => write!(f, "bad package name {name:?}"),
            Self::TooManyNames(count) => write!(f, "{count} names, at most {MAX_NAMES}"),
            Self::MissingNames => write!(f, "the operation needs package names"),
            Self::Unexpected(word) => write!(f, "unexpected argument {word:?}"),
            Self::BadPath(path) => write!(f, "bad package path {path:?}"),
        }
    }
}

impl std::error::Error for Refused {}

/// A package name that passed the helper's grammar.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(String);

impl Name {
    /// Accepts `[a-z0-9@._+-]{1,128}` that does not start with `-` or `.`.
    ///
    /// # Errors
    /// [`Refused::BadName`] otherwise.
    pub fn parse(text: &str) -> Result<Self, Refused> {
        let ok_chars = text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"@._+-".contains(&b));
        let ok_start = !text.starts_with('-') && !text.starts_with('.');
        if text.is_empty() || text.len() > MAX_NAME_LEN || !ok_chars || !ok_start {
            return Err(Refused::BadName(text.chars().take(MAX_NAME_LEN).collect()));
        }
        Ok(Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for Name {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// One privileged operation, the closed set the helper serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Refresh and upgrade the whole system, installing `install` in the
    /// same transaction. The only operation that refreshes.
    Upgrade { install: Vec<Name> },
    /// Repository packages by exact name, no refresh.
    Install(Vec<Name>),
    /// `-R`.
    Remove(Vec<Name>),
    /// `-Rs`.
    RemoveDeps(Vec<Name>),
    /// `-Rns` of what is orphaned at that moment.
    RemoveOrphans,
    /// Package cache beyond the latest two of each package, plus partials.
    CleanCache,
    /// `journalctl --vacuum-size=200M`.
    VacuumJournal,
    /// A one-password session for an AUR operation; the names are shown in
    /// the authentication dialog.
    AurSession { names: Vec<Name> },
}

const UPGRADE: &str = "upgrade";
const INSTALL: &str = "install";
const REMOVE: &str = "remove";
const REMOVE_ORPHANS: &str = "remove-orphans";
const CLEAN_CACHE: &str = "clean-cache";
const VACUUM_JOURNAL: &str = "vacuum-journal";
const AUR_SESSION: &str = "aur-session";
const DEPS_FLAG: &str = "--deps";

impl Request {
    /// The argv words after the program name. `remove` keeps `remove` as its
    /// first word for both forms, so one polkit action covers both.
    #[must_use]
    pub fn to_argv(&self) -> Vec<String> {
        fn with(word: &str, flag: Option<&str>, names: &[Name]) -> Vec<String> {
            let mut argv = vec![word.to_owned()];
            argv.extend(flag.map(str::to_owned));
            argv.extend(names.iter().map(|n| n.as_str().to_owned()));
            argv
        }
        match self {
            Self::Upgrade { install } => with(UPGRADE, None, install),
            Self::Install(names) => with(INSTALL, None, names),
            Self::Remove(names) => with(REMOVE, None, names),
            Self::RemoveDeps(names) => with(REMOVE, Some(DEPS_FLAG), names),
            Self::RemoveOrphans => vec![REMOVE_ORPHANS.to_owned()],
            Self::CleanCache => vec![CLEAN_CACHE.to_owned()],
            Self::VacuumJournal => vec![VACUUM_JOURNAL.to_owned()],
            Self::AurSession { names } => with(AUR_SESSION, None, names),
        }
    }

    /// Parses the argv words after the program name.
    ///
    /// # Errors
    /// [`Refused`] for any shape outside the closed set.
    pub fn from_argv(argv: &[String]) -> Result<Self, Refused> {
        let (word, rest) = argv.split_first().ok_or(Refused::Empty)?;
        match word.as_str() {
            UPGRADE => Ok(Self::Upgrade {
                install: names(rest, false)?,
            }),
            INSTALL => Ok(Self::Install(names(rest, true)?)),
            REMOVE => match rest.split_first() {
                Some((flag, tail)) if flag == DEPS_FLAG => Ok(Self::RemoveDeps(names(tail, true)?)),
                _ => Ok(Self::Remove(names(rest, true)?)),
            },
            REMOVE_ORPHANS => no_arguments(rest).map(|()| Self::RemoveOrphans),
            CLEAN_CACHE => no_arguments(rest).map(|()| Self::CleanCache),
            VACUUM_JOURNAL => no_arguments(rest).map(|()| Self::VacuumJournal),
            AUR_SESSION => Ok(Self::AurSession {
                names: names(rest, false)?,
            }),
            other => Err(Refused::UnknownOperation(
                other.chars().take(MAX_NAME_LEN).collect(),
            )),
        }
    }

    /// The polkit action that guards this operation.
    #[must_use]
    pub fn action_id(&self) -> &'static str {
        match self {
            Self::Upgrade { .. } => "org.celestina.malaquita.upgrade",
            Self::Install(_) => "org.celestina.malaquita.install",
            Self::Remove(_) | Self::RemoveDeps(_) => "org.celestina.malaquita.remove",
            Self::RemoveOrphans => "org.celestina.malaquita.remove-orphans",
            Self::CleanCache => "org.celestina.malaquita.clean-cache",
            Self::VacuumJournal => "org.celestina.malaquita.vacuum-journal",
            Self::AurSession { .. } => "org.celestina.malaquita.aur",
        }
    }
}

/// Every operation word with the polkit action that guards it, for the policy
/// file's test.
pub const ACTIONS: [(&str, &str); 7] = [
    (UPGRADE, "org.celestina.malaquita.upgrade"),
    (INSTALL, "org.celestina.malaquita.install"),
    (REMOVE, "org.celestina.malaquita.remove"),
    (REMOVE_ORPHANS, "org.celestina.malaquita.remove-orphans"),
    (CLEAN_CACHE, "org.celestina.malaquita.clean-cache"),
    (VACUUM_JOURNAL, "org.celestina.malaquita.vacuum-journal"),
    (AUR_SESSION, "org.celestina.malaquita.aur"),
];

fn names(words: &[String], required: bool) -> Result<Vec<Name>, Refused> {
    if words.len() > MAX_NAMES {
        return Err(Refused::TooManyNames(words.len()));
    }
    if required && words.is_empty() {
        return Err(Refused::MissingNames);
    }
    words.iter().map(|word| Name::parse(word)).collect()
}

fn no_arguments(rest: &[String]) -> Result<(), Refused> {
    match rest.first() {
        None => Ok(()),
        Some(word) => Err(Refused::Unexpected(
            word.chars().take(MAX_NAME_LEN).collect(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> Name {
        Name::parse(text).expect("valid name")
    }

    fn argv(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    fn every_request() -> Vec<Request> {
        vec![
            Request::Upgrade { install: vec![] },
            Request::Upgrade {
                install: vec![name("firefox"), name("gtk3")],
            },
            Request::Install(vec![name("firefox")]),
            Request::Remove(vec![name("firefox"), name("c++utilities")]),
            Request::RemoveDeps(vec![name("firefox")]),
            Request::RemoveOrphans,
            Request::CleanCache,
            Request::VacuumJournal,
            Request::AurSession {
                names: vec![name("xdg-ninja")],
            },
            Request::AurSession { names: vec![] },
        ]
    }

    #[test]
    fn argv_round_trips_for_every_request() {
        for request in every_request() {
            assert_eq!(Request::from_argv(&request.to_argv()), Ok(request));
        }
    }

    #[test]
    fn remove_and_remove_deps_share_one_polkit_action() {
        let plain = Request::Remove(vec![name("a")]);
        let deps = Request::RemoveDeps(vec![name("a")]);
        assert_eq!(plain.action_id(), deps.action_id());
        assert_eq!(plain.to_argv()[0], deps.to_argv()[0]);
    }

    #[test]
    fn every_action_is_listed_once() {
        for request in every_request() {
            let word = request.to_argv()[0].clone();
            assert!(
                ACTIONS.contains(&(word.as_str(), request.action_id())),
                "{word}"
            );
        }
    }

    #[test]
    fn refused_shapes() {
        let many: Vec<String> = std::iter::once("install".to_owned())
            .chain((0..501).map(|n| format!("p{n}")))
            .collect();
        let cases: Vec<(Vec<String>, Refused)> = vec![
            (vec![], Refused::Empty),
            (
                argv(&["format-disk"]),
                Refused::UnknownOperation("format-disk".into()),
            ),
            (argv(&["install"]), Refused::MissingNames),
            (argv(&["remove", "--deps"]), Refused::MissingNames),
            (
                argv(&["install", "Firefox"]),
                Refused::BadName("Firefox".into()),
            ),
            (argv(&["install", "-dd"]), Refused::BadName("-dd".into())),
            (
                argv(&["install", ".hidden"]),
                Refused::BadName(".hidden".into()),
            ),
            (argv(&["install", "a/b"]), Refused::BadName("a/b".into())),
            (argv(&["install", "a b"]), Refused::BadName("a b".into())),
            (argv(&["install", ""]), Refused::BadName(String::new())),
            (argv(&["clean-cache", "x"]), Refused::Unexpected("x".into())),
            (
                argv(&["remove-orphans", "--force"]),
                Refused::Unexpected("--force".into()),
            ),
            (many, Refused::TooManyNames(501)),
        ];
        for (words, expected) in cases {
            assert_eq!(Request::from_argv(&words), Err(expected), "{words:?}");
        }
        let long = "a".repeat(129);
        assert!(matches!(Name::parse(&long), Err(Refused::BadName(_))));
        assert!(Name::parse(&"a".repeat(128)).is_ok());
    }

    #[test]
    fn exactly_five_hundred_names_pass() {
        let words: Vec<String> = std::iter::once("install".to_owned())
            .chain((0..500).map(|n| format!("p{n}")))
            .collect();
        assert!(Request::from_argv(&words).is_ok());
    }

    #[test]
    fn names_deserialize_through_the_grammar() {
        assert!(serde_json::from_str::<Name>("\"firefox\"").is_ok());
        assert!(serde_json::from_str::<Name>("\"--root\"").is_err());
    }
}
