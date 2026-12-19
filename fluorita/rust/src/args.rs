//! The binary's command line: `--edit PATH`, the files to open, and the words
//! every application shares (`celestina_app::args`).

use std::{ffi::OsString, path::PathBuf};

use celestina_app::args::{ArgsError as CommonError, CommonArgs};
use celestina_core::file_uri::{self, FileUriError};
use thiserror::Error;

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
    /// `--edit PATH`: the one file the floating editor opens, alone.
    pub edit: Option<PathBuf>,
    /// The files to open, in the order given.
    pub paths: Vec<PathBuf>,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error(transparent)]
    Common(#[from] CommonError),
    #[error("{uri}: {reason}")]
    Uri { uri: String, reason: FileUriError },
    #[error("--edit needs a file")]
    EditNeedsPath,
    #[error("--edit takes exactly one file and nothing else to open")]
    EditWithOthers,
}

/// A word as a path: a `file://` URI (`Exec=fluorita-rust %f`) is decoded, any
/// other word is kept byte for byte, so a name that is not UTF-8 opens.
fn path_of(word: OsString) -> Result<PathBuf, ArgsError> {
    match word.to_str() {
        Some(uri)
            if uri
                .get(..5)
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case("file:")) =>
        {
            file_uri::to_path(uri).map_err(|reason| ArgsError::Uri {
                uri: uri.to_owned(),
                reason,
            })
        }
        _ => Ok(PathBuf::from(word)),
    }
}

impl Args {
    /// Reads the arguments after the program name.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown option, a bad `--exit-after`, a URI that
    /// names no local file, or an `--edit` without exactly one file.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut paths: Vec<PathBuf> = Vec::new();
        let mut edit: Option<PathBuf> = None;
        let mut edit_asked = false;
        let mut awaiting_edit = false;
        let common = CommonArgs::take_with(&mut args.into_iter().map(Into::into), |word| {
            if awaiting_edit {
                awaiting_edit = false;
                edit = Some(path_of(word)?);
                return Ok::<(), ArgsError>(());
            }
            match word.to_str() {
                Some("--edit") if edit_asked => Err(ArgsError::EditWithOthers),
                Some("--edit") => {
                    edit_asked = true;
                    awaiting_edit = true;
                    Ok(())
                }
                Some(option) if option.starts_with('-') => {
                    Err(ArgsError::Common(CommonError::Unknown(option.to_owned())))
                }
                _ => {
                    paths.push(path_of(word)?);
                    Ok(())
                }
            }
        })?;
        if awaiting_edit {
            return Err(ArgsError::EditNeedsPath);
        }
        if edit_asked && !paths.is_empty() {
            return Err(ArgsError::EditWithOthers);
        }
        Ok(Args {
            common,
            edit,
            paths,
        })
    }
}
