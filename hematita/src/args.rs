//! The binary's command line: the folder Almacenamiento opens on, and the
//! words every application shares (`celestina_app::args`).

use std::{ffi::OsString, path::PathBuf};

use celestina_app::args::{ArgsError as CommonError, CommonArgs};
use thiserror::Error;

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
    /// A folder to open Almacenamiento on (`Exec=hematita %f`), byte-exact
    /// as the command line gave it.
    pub folder: Option<PathBuf>,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error(transparent)]
    Common(#[from] CommonError),
    #[error("one folder at most, not also {0:?}")]
    SecondFolder(PathBuf),
}

impl Args {
    /// Reads the arguments after the program name. A word that is no option
    /// is the folder; its bytes are kept, so a name that is not UTF-8 opens.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown option, a bad `--exit-after` or a second
    /// folder.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut folder: Option<PathBuf> = None;
        let common = CommonArgs::take_with(&mut args.into_iter().map(Into::into), |word| {
            if word.to_str().is_some_and(|option| option.starts_with('-')) {
                Err(CommonError::Unknown(word.to_string_lossy().into_owned()).into())
            } else if folder.is_some() {
                Err(ArgsError::SecondFolder(PathBuf::from(word)))
            } else {
                folder = Some(PathBuf::from(word));
                Ok(())
            }
        })?;
        Ok(Args { common, folder })
    }
}
