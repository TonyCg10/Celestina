//! The binary's command line: the paths to open, the `--portal` and
//! `--file-manager` words the D-Bus service files pass, and the words every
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
    /// The folders and files to open, in the order given.
    pub paths: Vec<PathBuf>,
    /// Why this process runs: a person's launch, or a bus activation.
    pub mode: Mode,
}

/// Why the process runs. The service files start it with `--portal` or
/// `--file-manager`; a process the bus started never claims the activation
/// name, or a normal launch would hand its folders to a window nobody sees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// A launch: the window shows at once and the activation name is claimed.
    #[default]
    Window,
    /// Activated for the portal's file chooser: no main window, only pickers.
    Portal,
    /// Activated for `FileManager1`: the window waits for the first request.
    FileManager,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error(transparent)]
    Common(#[from] CommonError),
    #[error("{uri}: {reason}")]
    Uri { uri: String, reason: FileUriError },
    #[error("--portal and --file-manager cannot be given together")]
    TwoModes,
}

/// A word as a path: a `file://` URI (`Exec=siderita %U`) is decoded, any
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
    /// names no local file, or both `--portal` and `--file-manager`.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut paths: Vec<PathBuf> = Vec::new();
        let mut mode = Mode::Window;
        let common = CommonArgs::take_with(&mut args.into_iter().map(Into::into), |word| {
            let asked = match word.to_str() {
                Some("--portal") => Some(Mode::Portal),
                Some("--file-manager") => Some(Mode::FileManager),
                _ => None,
            };
            if let Some(asked) = asked {
                if mode != Mode::Window {
                    return Err(ArgsError::TwoModes);
                }
                mode = asked;
                return Ok(());
            }
            match word.to_str() {
                Some(option) if option.starts_with('-') => {
                    Err(ArgsError::Common(CommonError::Unknown(option.to_owned())))
                }
                _ => {
                    paths.push(path_of(word)?);
                    Ok(())
                }
            }
        })?;
        Ok(Args {
            common,
            paths,
            mode,
        })
    }
}
