//! The binary's command line: the mode (`--consola`, `--run ID`, `--sobre ID`,
//! `--programa ID` or the window) and the words every application shares (`celestina_app::args`).

use std::ffi::OsString;

use celestina_app::args::{ArgsError as CommonError, CommonArgs};
use pirita_core::ProgramId;
use thiserror::Error;

/// What the process does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// The library window.
    #[default]
    Window,
    /// The full-screen console mode (`--consola`).
    Console,
    /// Start one program and follow it (`--run ID`).
    Run(ProgramId),
    /// Console mode on a layer over the paused game (`--sobre ID`).
    Over(ProgramId),
    /// The window on one program's page (`--programa ID`).
    Program(ProgramId),
}

/// The mode a flag that takes a program id stands for.
type ModeOf = fn(ProgramId) -> Mode;

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
    pub mode: Mode,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error(transparent)]
    Common(#[from] CommonError),
    #[error("{0} needs a program id")]
    NeedsId(&'static str),
    #[error("only one of --consola, --run, --sobre and --programa at a time")]
    Conflict,
}

impl Args {
    /// Reads the arguments after the program name.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown word, a bad `--exit-after`, a mode that
    /// needs an id and has none, or two modes together.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut mode = Mode::Window;
        let mut wants: Option<(&'static str, ModeOf)> = None;
        let common = CommonArgs::take_with(&mut args.into_iter().map(Into::into), |word| {
            let Some(text) = word.to_str() else {
                return Err(ArgsError::Common(CommonError::Unknown(
                    word.to_string_lossy().into_owned(),
                )));
            };
            if let Some((_, make)) = wants.take() {
                mode = make(ProgramId(text.to_owned()));
                return Ok(());
            }
            wants = match text {
                "--consola" if matches!(mode, Mode::Window | Mode::Console) => {
                    mode = Mode::Console;
                    None
                }
                "--run" if mode == Mode::Window => Some(("--run", Mode::Run)),
                "--sobre" if mode == Mode::Window => Some(("--sobre", Mode::Over)),
                "--programa" if mode == Mode::Window => Some(("--programa", Mode::Program)),
                "--consola" | "--run" | "--sobre" | "--programa" => {
                    return Err(ArgsError::Conflict)
                }
                other => return Err(ArgsError::Common(CommonError::Unknown(other.to_owned()))),
            };
            Ok(())
        })?;
        match wants {
            Some((flag, _)) => Err(ArgsError::NeedsId(flag)),
            None => Ok(Args { common, mode }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(words: &[&str]) -> Result<Mode, ArgsError> {
        Args::parse(words.iter().copied()).map(|args| args.mode)
    }

    #[test]
    fn args_parse_console_and_run() {
        let id = "6f1c2a52-0000-4000-8000-000000000001";
        assert_eq!(parse(&["--consola"]), Ok(Mode::Console));
        assert_eq!(parse(&["--run", id]), Ok(Mode::Run(ProgramId(id.into()))));
        assert_eq!(parse(&[]), Ok(Mode::Window));
        assert_eq!(parse(&["--run"]), Err(ArgsError::NeedsId("--run")));
        assert_eq!(parse(&["--consola", "--run", id]), Err(ArgsError::Conflict));
    }

    #[test]
    fn sobre_parses_with_its_id() {
        let id = ProgramId("abc".into());
        assert_eq!(parse(&["--sobre", "abc"]), Ok(Mode::Over(id.clone())));
        assert_eq!(parse(&["--programa", "abc"]), Ok(Mode::Program(id)));
        assert_eq!(parse(&["--sobre"]), Err(ArgsError::NeedsId("--sobre")));
        assert_eq!(
            parse(&["--consola", "--sobre", "abc"]),
            Err(ArgsError::Conflict)
        );
    }

    #[test]
    fn args_parse_keeps_the_common_words() {
        let args = Args::parse(["--metrics", "--exit-after", "3"]).map(|a| a.common);
        assert!(args.is_ok_and(|c| c.metrics && c.exit_after.is_some()));
        assert!(Args::parse(["--nope"]).is_err());
    }
}
