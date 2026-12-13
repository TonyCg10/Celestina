//! The binary's command line: only what the smoke and a developer need.

use std::time::Duration;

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
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error("{0} needs a number of seconds")]
    NeedsSeconds(&'static str),
    #[error("unknown argument {0:?}")]
    Unknown(String),
}

impl Args {
    /// Reads the arguments after the program name.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown argument or a bad `--exit-after`.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, ArgsError> {
        let mut parsed = Args::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--exit-after" => {
                    let seconds = args
                        .next()
                        .and_then(|value| value.parse::<u64>().ok())
                        .ok_or(ArgsError::NeedsSeconds("--exit-after"))?;
                    parsed.exit_after = Some(Duration::from_secs(seconds));
                }
                "--metrics" => parsed.metrics = true,
                "--log-sections" => parsed.log_sections = true,
                _ => return Err(ArgsError::Unknown(arg)),
            }
        }
        Ok(parsed)
    }
}
