//! The binary's command line: the mode (`--consola`, `--run ID`, or the
//! window) and the words every application shares (`celestina_app::args`).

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
}

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
    pub mode: Mode,
    /// `--secundario N`: with `--run`, start the program's N-th secondary
    /// executable instead of its main one.
    pub secondary: Option<usize>,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error(transparent)]
    Common(#[from] CommonError),
    #[error("--run needs a program id")]
    RunNeedsId,
    #[error("--consola and --run cannot be combined")]
    Conflict,
    #[error("--secundario needs an index")]
    SecondaryNeedsIndex,
    #[error("--secundario only works with --run")]
    SecondaryNeedsRun,
}

impl Args {
    /// Reads the arguments after the program name.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown word, a bad `--exit-after`, a `--run`
    /// without an id, or `--consola` together with `--run`.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut mode = Mode::Window;
        let mut wants_id = false;
        let mut wants_index = false;
        let mut secondary = None;
        let common = CommonArgs::take_with(&mut args.into_iter().map(Into::into), |word| {
            let Some(text) = word.to_str() else {
                return Err(ArgsError::Common(CommonError::Unknown(
                    word.to_string_lossy().into_owned(),
                )));
            };
            if wants_id {
                wants_id = false;
                mode = Mode::Run(ProgramId(text.to_owned()));
                return Ok(());
            }
            if wants_index {
                wants_index = false;
                secondary = Some(
                    text.parse::<usize>()
                        .map_err(|_| ArgsError::SecondaryNeedsIndex)?,
                );
                return Ok(());
            }
            match text {
                "--secundario" => {
                    wants_index = true;
                    Ok(())
                }
                "--consola" if matches!(mode, Mode::Run(_)) => Err(ArgsError::Conflict),
                "--consola" => {
                    mode = Mode::Console;
                    Ok(())
                }
                "--run" if mode == Mode::Console => Err(ArgsError::Conflict),
                "--run" => {
                    wants_id = true;
                    Ok(())
                }
                other => Err(ArgsError::Common(CommonError::Unknown(other.to_owned()))),
            }
        })?;
        if wants_id {
            return Err(ArgsError::RunNeedsId);
        }
        if wants_index {
            return Err(ArgsError::SecondaryNeedsIndex);
        }
        if secondary.is_some() && !matches!(mode, Mode::Run(_)) {
            return Err(ArgsError::SecondaryNeedsRun);
        }
        Ok(Args {
            common,
            mode,
            secondary,
        })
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
        assert_eq!(parse(&["--run"]), Err(ArgsError::RunNeedsId));
        assert_eq!(parse(&["--consola", "--run", id]), Err(ArgsError::Conflict));
    }

    #[test]
    fn args_parse_secondary_index() {
        let id = "6f1c2a52-0000-4000-8000-000000000001";
        let parsed = Args::parse(["--run", id, "--secundario", "2"]).map(|a| (a.mode, a.secondary));
        assert_eq!(parsed, Ok((Mode::Run(ProgramId(id.into())), Some(2))));
        assert_eq!(
            Args::parse(["--secundario", "0"]).map(|a| a.secondary),
            Err(ArgsError::SecondaryNeedsRun)
        );
        assert_eq!(
            Args::parse(["--run", id, "--secundario"]).map(|a| a.secondary),
            Err(ArgsError::SecondaryNeedsIndex)
        );
        assert_eq!(
            Args::parse(["--run", id, "--secundario", "x"]).map(|a| a.secondary),
            Err(ArgsError::SecondaryNeedsIndex)
        );
        assert_eq!(Args::parse(["--run", id]).map(|a| a.secondary), Ok(None));
    }

    #[test]
    fn args_parse_keeps_the_common_words() {
        let args = Args::parse(["--metrics", "--exit-after", "3"]).map(|a| a.common);
        assert!(args.is_ok_and(|c| c.metrics && c.exit_after.is_some()));
        assert!(Args::parse(["--nope"]).is_err());
    }
}
