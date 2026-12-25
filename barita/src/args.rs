//! The binary's command line: the words every application of the suite shares, and nothing else.

use std::ffi::OsString;

use celestina_app::args::{ArgsError, CommonArgs};

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
}

impl Args {
    /// Reads the arguments after the program name.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown word or a bad `--exit-after`.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut words = args.into_iter().map(Into::into);
        Ok(Args {
            common: CommonArgs::take(&mut words)?,
        })
    }
}
