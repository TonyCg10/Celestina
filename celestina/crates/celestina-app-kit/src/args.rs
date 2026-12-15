//! The command line words every application of the suite shares, read by
//! one parser: `--exit-after SECONDS`, `--metrics` and `--log-sections`.
//! An application with words of its own (a folder to open) hands each word
//! that is not common to its own function through [`CommonArgs::take_with`].

use std::{ffi::OsString, time::Duration};

use thiserror::Error;

/// What the common words asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommonArgs {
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
    /// An option that takes a number of seconds had none, or not a number.
    #[error("{0} needs a number of seconds")]
    NeedsSeconds(&'static str),
    /// A word nobody reads.
    #[error("unknown argument {0:?}")]
    Unknown(String),
}

impl CommonArgs {
    /// Reads every word of `args` (the arguments after the program name); a
    /// word that is not common is [`ArgsError::Unknown`].
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown word or a bad `--exit-after`.
    pub fn take(args: &mut impl Iterator<Item = OsString>) -> Result<CommonArgs, ArgsError> {
        CommonArgs::take_with(args, |word| {
            Err(ArgsError::Unknown(word.to_string_lossy().into_owned()))
        })
    }

    /// Reads every word of `args`; each word that is not common goes to
    /// `own`, which keeps what it means (or refuses it with its own error:
    /// `E` takes [`ArgsError`] for the common words' faults).
    ///
    /// # Errors
    ///
    /// A bad `--exit-after`, or what `own` refuses a word with.
    pub fn take_with<E: From<ArgsError>>(
        args: &mut impl Iterator<Item = OsString>,
        mut own: impl FnMut(OsString) -> Result<(), E>,
    ) -> Result<CommonArgs, E> {
        let mut common = CommonArgs::default();
        while let Some(word) = args.next() {
            match word.to_str() {
                Some("--exit-after") => {
                    let seconds = args
                        .next()
                        .and_then(|value| value.to_str().and_then(|v| v.parse::<u64>().ok()))
                        .ok_or(ArgsError::NeedsSeconds("--exit-after"))?;
                    common.exit_after = Some(Duration::from_secs(seconds));
                }
                Some("--metrics") => common.metrics = true,
                Some("--log-sections") => common.log_sections = true,
                _ => own(word)?,
            }
        }
        Ok(common)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> std::vec::IntoIter<OsString> {
        list.iter()
            .map(OsString::from)
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn the_common_words_are_read() {
        let parsed = CommonArgs::take(&mut words(&[
            "--exit-after",
            "6",
            "--metrics",
            "--log-sections",
        ]));
        assert_eq!(
            parsed,
            Ok(CommonArgs {
                exit_after: Some(Duration::from_secs(6)),
                metrics: true,
                log_sections: true,
            })
        );
        assert_eq!(CommonArgs::take(&mut words(&[])), Ok(CommonArgs::default()));
    }

    #[test]
    fn a_bad_or_unknown_word_is_refused() {
        assert_eq!(
            CommonArgs::take(&mut words(&["--exit-after"])),
            Err(ArgsError::NeedsSeconds("--exit-after"))
        );
        assert_eq!(
            CommonArgs::take(&mut words(&["--exit-after", "x"])),
            Err(ArgsError::NeedsSeconds("--exit-after"))
        );
        assert_eq!(
            CommonArgs::take(&mut words(&["--nope"])),
            Err(ArgsError::Unknown("--nope".to_owned()))
        );
    }

    #[test]
    fn the_app_reads_its_own_words_and_the_toolkit_the_rest() {
        let mut folder = None;
        let parsed = CommonArgs::take_with(
            &mut words(&["--metrics", "/tmp/a", "--exit-after", "2"]),
            |word| {
                folder = Some(word);
                Ok::<(), ArgsError>(())
            },
        );
        assert_eq!(
            parsed.map(|a| (a.metrics, a.exit_after)),
            Ok((true, Some(Duration::from_secs(2))))
        );
        assert_eq!(folder, Some(OsString::from("/tmp/a")));
    }

    #[test]
    fn a_word_that_is_not_utf8_reaches_the_app_byte_for_byte() {
        use std::os::unix::ffi::OsStringExt;
        let raw = OsString::from_vec(vec![b'/', 0xff, b'x']);
        let mut seen = Vec::new();
        let mut args = vec![raw.clone()].into_iter();
        let parsed = CommonArgs::take_with(&mut args, |word| {
            seen.push(word);
            Ok::<(), ArgsError>(())
        });
        assert_eq!(parsed, Ok(CommonArgs::default()));
        assert_eq!(seen, [raw]);
    }
}
