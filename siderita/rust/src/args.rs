//! The binary's command line: the paths to open, `--portal-bus ADDRESS`, and
//! the words every application shares (`celestina_app::args`).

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
    /// `--portal-bus ADDRESS`: the one bus the portal and `FileManager1` names
    /// may be requested on; without it nothing is (until the switch).
    pub portal_bus: Option<String>,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error(transparent)]
    Common(#[from] CommonError),
    #[error("{uri}: {reason}")]
    Uri { uri: String, reason: FileUriError },
    #[error("--portal-bus needs a bus address")]
    PortalBusNeedsAddress,
    #[error("--portal-bus takes one address")]
    PortalBusTwice,
}

/// A word as a path: a `file://` URI (`Exec=siderita-rust %U`) is decoded, any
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
    /// names no local file, or a `--portal-bus` without exactly one address.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut paths: Vec<PathBuf> = Vec::new();
        let mut portal_bus: Option<String> = None;
        let mut awaiting_bus = false;
        let common = CommonArgs::take_with(&mut args.into_iter().map(Into::into), |word| {
            if awaiting_bus {
                awaiting_bus = false;
                portal_bus = Some(
                    word.into_string()
                        .map_err(|_| ArgsError::PortalBusNeedsAddress)?,
                );
                return Ok::<(), ArgsError>(());
            }
            match word.to_str() {
                Some("--portal-bus") if portal_bus.is_some() => Err(ArgsError::PortalBusTwice),
                Some("--portal-bus") => {
                    awaiting_bus = true;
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
        if awaiting_bus {
            return Err(ArgsError::PortalBusNeedsAddress);
        }
        Ok(Args {
            common,
            paths,
            portal_bus,
        })
    }
}
