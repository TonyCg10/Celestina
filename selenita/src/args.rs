//! The binary's command line: the words every application shares
//! (`celestina_app::args`) and the grammar of niri's key bindings
//! (`selenita_engine::flags`).

use std::ffi::OsString;

use celestina_app::args::{ArgsError as CommonError, CommonArgs};
use selenita_engine::flags::{self, FlagError, Launch};
use thiserror::Error;

/// What the command line asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
    /// What this launch does: open the window, take a capture, record, stop.
    pub launch: Launch,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error(transparent)]
    Common(#[from] CommonError),
    #[error(transparent)]
    Flag(#[from] FlagError),
}

impl Args {
    /// Reads the arguments after the program name. The shared words go to
    /// the toolkit's parser; every other word goes on to the key bindings'
    /// grammar, which ignores what it does not know, so a path handed to
    /// Selenita never triggers anything.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for a bad `--exit-after` or a `--screenshot` without a
    /// target.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut rest: Vec<OsString> = Vec::new();
        let common = CommonArgs::take_with(&mut args.into_iter().map(Into::into), |word| {
            rest.push(word);
            Ok::<(), ArgsError>(())
        })?;
        let launch = flags::parse(rest)?;
        Ok(Args { common, launch })
    }
}
