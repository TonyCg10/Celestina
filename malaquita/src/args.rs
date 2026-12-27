//! The binary's command line: the page to open and a search to run, and the words every
//! application shares (`celestina_app::args`). The same words travel in a second launch's
//! hand-off, so a running window opens the page too.

use std::{
    ffi::OsString,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

use celestina_core::percent;

use celestina_app::args::{ArgsError as CommonError, CommonArgs};
use thiserror::Error;

use crate::section::Section;

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
    /// `--page <explorar|instalados|actualizaciones|mantenimiento|historial>`.
    pub page: Option<Section>,
    /// `--search <text>`: opens the results for it.
    pub search: Option<String>,
    /// `--install <path>`: opens the `AppImage` sheet of that file.
    pub install: Option<PathBuf>,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error(transparent)]
    Common(#[from] CommonError),
    #[error("{0} needs a value")]
    NeedsValue(&'static str),
    #[error("unknown page {0:?}")]
    UnknownPage(String),
}

/// What a hand-off or the command line asks the window to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Open {
    pub page: Option<Section>,
    pub search: Option<String>,
    pub install: Option<PathBuf>,
}

impl Open {
    /// The paths of this request, as the hand-off carries them: it moves only object paths and
    /// makes each absolute, so each word travels as one path part under a fixed prefix; empty when
    /// it asks for nothing.
    pub fn words(&self) -> Vec<PathBuf> {
        let mut words = Vec::new();
        if let Some(page) = self.page {
            words.push(Path::new(PAGE_PREFIX).join(page.page_word()));
        }
        if let Some(search) = &self.search {
            words.push(Path::new(SEARCH_PREFIX).join(escape(search)));
        }
        if let Some(path) = &self.install {
            words.push(Path::new(INSTALL_PREFIX).join(escape_bytes(path.as_os_str().as_bytes())));
        }
        words
    }

    /// Reads the paths of a hand-off; what it does not understand is ignored, since the
    /// sender is another launch of this program.
    pub fn from_words(words: &[PathBuf]) -> Open {
        let mut open = Open::default();
        for path in words {
            if let Some(word) = part(path, PAGE_PREFIX) {
                open.page = open.page.or_else(|| Section::from_page_word(word));
            } else if let Some(word) = part(path, SEARCH_PREFIX) {
                open.search = open.search.take().or_else(|| unescape(word));
            } else if let Some(word) = part(path, INSTALL_PREFIX) {
                open.install = open.install.take().or_else(|| unescape_path(word));
            }
        }
        open
    }
}

const PAGE_PREFIX: &str = "/malaquita-page";
const SEARCH_PREFIX: &str = "/malaquita-search";
const INSTALL_PREFIX: &str = "/malaquita-install";

/// The one path part after `prefix`, when the path is exactly that.
fn part<'a>(path: &'a Path, prefix: &str) -> Option<&'a str> {
    let mut parts = path.strip_prefix(prefix).ok()?.components();
    let part = parts.next()?.as_os_str().to_str()?;
    parts.next().is_none().then_some(part)
}

/// Percent-encodes `text` so it is one path part: `/` and `.` (which `absolute` would fold) too.
fn escape(text: &str) -> String {
    escape_bytes(text.as_bytes())
}

fn escape_bytes(bytes: &[u8]) -> String {
    percent::encode(bytes)
        .replace('/', "%2F")
        .replace('.', "%2E")
}

/// A path the hand-off carried; only an absolute one is one.
fn unescape_path(word: &str) -> Option<PathBuf> {
    let path = PathBuf::from(OsString::from_vec(percent::decode_strict(word)?));
    path.is_absolute().then_some(path)
}

fn unescape(word: &str) -> Option<String> {
    String::from_utf8(percent::decode_strict(word)?).ok()
}

impl Args {
    /// Reads the arguments after the program name. `--page`, `--search` and `--install` take
    /// their value as the next word or after `=`.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown option or page, a missing value or a bad `--exit-after`.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut page = None;
        let mut search = None;
        let mut install = None;
        let mut rest: Vec<OsString> = Vec::new();
        let mut words = args.into_iter().map(Into::into);
        while let Some(word) = words.next() {
            let text = word.to_str().map(str::to_owned);
            let (name, inline) = match text.as_deref() {
                Some(text) => match text.split_once('=') {
                    Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
                    None => (text.to_owned(), None),
                },
                None => (String::new(), None),
            };
            match name.as_str() {
                "--page" | "--search" => {
                    let option = if name == "--page" {
                        "--page"
                    } else {
                        "--search"
                    };
                    let value = match inline {
                        Some(value) => value,
                        None => words
                            .next()
                            .and_then(|value| value.into_string().ok())
                            .ok_or(ArgsError::NeedsValue(option))?,
                    };
                    if option == "--page" {
                        page = Some(
                            Section::from_page_word(&value).ok_or(ArgsError::UnknownPage(value))?,
                        );
                    } else {
                        search = Some(value);
                    }
                }
                "--install" => {
                    let value = match inline {
                        Some(value) => PathBuf::from(value),
                        None => words
                            .next()
                            .map(PathBuf::from)
                            .ok_or(ArgsError::NeedsValue("--install"))?,
                    };
                    if value.as_os_str().is_empty() {
                        return Err(ArgsError::NeedsValue("--install"));
                    }
                    install = Some(value);
                }
                "--exit-after" => {
                    // The common parser reads this one's value itself.
                    rest.push(word);
                    if let Some(value) = words.next() {
                        rest.push(value);
                    }
                }
                _ => rest.push(word),
            }
        }
        let common = CommonArgs::take(&mut rest.into_iter())?;
        Ok(Args {
            common,
            page,
            search,
            install,
        })
    }

    /// What the first window shows. The path travels canonical, so a running window in
    /// another directory reads the same file; one that does not exist travels absolute and
    /// the sheet says so.
    pub fn open(&self) -> Open {
        Open {
            page: self.page,
            search: self.search.clone(),
            install: self.install.as_ref().map(|path| {
                std::fs::canonicalize(path)
                    .or_else(|_| std::path::absolute(path))
                    .unwrap_or_else(|_| path.clone())
            }),
        }
    }
}
