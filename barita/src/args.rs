//! The binary's command line: the words every application of the suite shares, and `--app KEY`, the
//! application Conexiones opens on.

use std::{ffi::OsString, fmt};

use celestina_app::args::{ArgsError as CommonError, CommonArgs};

/// The longest application key `--app` and the hand-off take, in bytes.
pub const MAX_KEY: usize = 512;

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
    /// `--app KEY`: the Conexiones application to open on.
    pub app: Option<String>,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArgsError {
    Common(CommonError),
    /// `--app` without a value, twice, or with a key that is too long or holds a control character.
    BadApp(&'static str),
}

impl From<CommonError> for ArgsError {
    fn from(error: CommonError) -> ArgsError {
        ArgsError::Common(error)
    }
}

impl fmt::Display for ArgsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArgsError::Common(error) => error.fmt(f),
            ArgsError::BadApp(why) => write!(f, "--app: {why}"),
        }
    }
}

impl std::error::Error for ArgsError {}

/// Whether `key` can name an application: not empty, at most [`MAX_KEY`] bytes, no control character.
pub fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= MAX_KEY && !key.chars().any(char::is_control)
}

impl Args {
    /// Reads the arguments after the program name.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown word, a bad `--exit-after` or a bad `--app`.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut app: Option<String> = None;
        let mut want_value = false;
        let mut words = args.into_iter().map(Into::into);
        let common = CommonArgs::take_with(&mut words, |word| {
            if want_value {
                want_value = false;
                let key = word
                    .to_str()
                    .filter(|key| valid_key(key))
                    .ok_or(ArgsError::BadApp(
                        "the key is empty, too long, not text or holds a control character",
                    ))?;
                app = Some(key.to_owned());
                Ok(())
            } else if word.to_str() == Some("--app") {
                if app.is_some() {
                    return Err(ArgsError::BadApp("given twice"));
                }
                want_value = true;
                Ok(())
            } else {
                Err(CommonError::Unknown(word.to_string_lossy().into_owned()).into())
            }
        })?;
        if want_value {
            return Err(ArgsError::BadApp("needs an application key"));
        }
        Ok(Args { common, app })
    }
}
