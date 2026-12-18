//! The binary's command line: the files to open, and the words every
//! application shares (`celestina_app::args`).

use std::{ffi::OsString, path::PathBuf};

use celestina_app::args::{ArgsError as CommonError, CommonArgs};
use celestina_core::file_uri::{self, FileUriError};
use thiserror::Error;

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
    /// The files to open, one tab each, in the order given.
    pub paths: Vec<PathBuf>,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error(transparent)]
    Common(#[from] CommonError),
    #[error("{uri}: {reason}")]
    Uri { uri: String, reason: FileUriError },
}

impl Args {
    /// Reads the arguments after the program name. A word that is no option
    /// is a file: a `file://` URI (`Exec=grafita-rust %U`) is decoded, any
    /// other word is kept byte for byte, so a name that is not UTF-8 opens.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown option, a bad `--exit-after` or a URI
    /// that names no local file.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut paths: Vec<PathBuf> = Vec::new();
        let common =
            CommonArgs::take_with(&mut args.into_iter().map(Into::into), |word| {
                match word.to_str() {
                    Some(option) if option.starts_with('-') => {
                        Err(ArgsError::Common(CommonError::Unknown(option.to_owned())))
                    }
                    Some(uri)
                        if uri
                            .get(..5)
                            .is_some_and(|s| s.eq_ignore_ascii_case("file:")) =>
                    {
                        let path = file_uri::to_path(uri).map_err(|reason| ArgsError::Uri {
                            uri: uri.to_owned(),
                            reason,
                        })?;
                        paths.push(path);
                        Ok::<(), ArgsError>(())
                    }
                    _ => {
                        paths.push(PathBuf::from(word));
                        Ok(())
                    }
                }
            })?;
        Ok(Args { common, paths })
    }
}
