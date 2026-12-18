//! The binary's command line: `--send PATH…`, `--mirror`, `--pick-app` and the words every
//! application shares (`celestina_app::args`).

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use celestina_app::args::{ArgsError as CommonError, CommonArgs};
use magnetita_client::send::{self, SendError, SendRequest, DRY_RUN_FLAG, SEND_FLAG};
use thiserror::Error;

/// The word that opens only the phone's screen, with no main window.
pub const MIRROR_FLAG: &str = "--mirror";

/// The word that opens the window on the phone's app list, to mirror one
/// app (the shell's phone capsule, PHONE-BAR-1).
pub const PICK_APP_FLAG: &str = "--pick-app";

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
    /// `--mirror`: no main window; the process ends with the mirror.
    pub mirror: bool,
    /// `--pick-app`: the window opens the app picker once the phone answers.
    pub pick_app: bool,
    /// `--send PATH…`: the files, absolute, byte for byte as given.
    pub send: Option<SendRequest>,
    /// Files given without `--send`: ignored, so nothing reaches a phone
    /// unless the person asked for it.
    pub ignored: Vec<PathBuf>,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error(transparent)]
    Common(#[from] CommonError),
    #[error("--send needs at least one file")]
    NoFiles,
}

impl Args {
    /// Reads the arguments after the program name; a relative path after
    /// `--send` is taken from `cwd`.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown option, a bad `--exit-after` or `--send`
    /// with no file.
    pub fn parse<I>(args: I, cwd: &Path) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut rest: Vec<OsString> = Vec::new();
        let mut sending = false;
        let mut mirror = false;
        let mut pick_app = false;
        let common = CommonArgs::take_with(&mut args.into_iter().map(Into::into), |word| {
            if word == SEND_FLAG {
                sending = true;
            } else if sending {
                // After the flag every word is a file.
            } else if word == MIRROR_FLAG {
                mirror = true;
                return Ok(());
            } else if word == PICK_APP_FLAG {
                pick_app = true;
                return Ok(());
            } else if word != DRY_RUN_FLAG && word.as_encoded_bytes().starts_with(b"--") {
                return Err(CommonError::Unknown(word.to_string_lossy().into_owned()).into());
            }
            rest.push(word);
            Ok::<(), ArgsError>(())
        })?;
        let ignored = send::ignored_arguments(rest.clone())
            .into_iter()
            .map(PathBuf::from)
            .collect();
        let send = match send::parse(rest, cwd) {
            None => None,
            Some(Ok(request)) => Some(request),
            Some(Err(SendError::NoPaths)) => return Err(ArgsError::NoFiles),
        };
        Ok(Args {
            common,
            mirror,
            pick_app,
            send,
            ignored,
        })
    }
}
