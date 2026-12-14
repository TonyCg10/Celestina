//! The binary's command line: the folder Almacenamiento opens on, and what
//! the smoke and a developer need.

use std::{ffi::OsString, path::PathBuf, time::Duration};

use thiserror::Error;

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Stop the loop after this long (`--exit-after SECONDS`).
    pub exit_after: Option<Duration>,
    /// Print the runtime's frame summary on exit (`--metrics`).
    pub metrics: bool,
    /// Say on stderr which section is shown whenever it changes
    /// (`--log-sections`), so a smoke can see a shortcut work.
    pub log_sections: bool,
    /// A folder to open Almacenamiento on (`Exec=hematita %f`), byte-exact
    /// as the command line gave it.
    pub folder: Option<PathBuf>,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error("{0} needs a number of seconds")]
    NeedsSeconds(&'static str),
    #[error("unknown argument {0:?}")]
    Unknown(String),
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
        let mut parsed = Args::default();
        let mut args = args.into_iter().map(Into::into);
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--exit-after") => {
                    let seconds = args
                        .next()
                        .and_then(|value| value.to_str().and_then(|v| v.parse::<u64>().ok()))
                        .ok_or(ArgsError::NeedsSeconds("--exit-after"))?;
                    parsed.exit_after = Some(Duration::from_secs(seconds));
                }
                Some("--metrics") => parsed.metrics = true,
                Some("--log-sections") => parsed.log_sections = true,
                Some(option) if option.starts_with('-') => {
                    return Err(ArgsError::Unknown(option.to_owned()))
                }
                _ if parsed.folder.is_some() => {
                    return Err(ArgsError::SecondFolder(PathBuf::from(arg)))
                }
                _ => parsed.folder = Some(PathBuf::from(arg)),
            }
        }
        Ok(parsed)
    }
}
