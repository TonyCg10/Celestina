//! The binary's command line: URLs to open, the profile, a new window, and the
//! words every application shares (`celestina_app::args`).

use std::ffi::OsString;

use celestina_app::args::{ArgsError as CommonError, CommonArgs};
use thiserror::Error;

/// What the process does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The browser window, with the profile to open and the addresses as typed.
    Window {
        profile: Option<String>,
        urls: Vec<String>,
    },
}

/// What the command line asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
    pub mode: Mode,
    /// `--ventana-nueva`: open a new window even when one is running.
    pub new_window: bool,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ArgsError {
    #[error(transparent)]
    Common(#[from] CommonError),
    #[error("--perfil needs a profile id")]
    ProfileNeedsId,
    /// The id names folders under the data directory: no separator, no
    /// `..`, nothing but `a`–`z`, digits and `-`.
    #[error("--perfil takes 1 to 32 of a-z, 0-9 and -")]
    BadProfileId,
}

fn valid_profile_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Args {
    /// Reads the arguments after the program name. A word that does not start
    /// with `-` is an address, kept as typed; the scheme filter comes later.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown option, a bad `--exit-after`, or `--perfil`
    /// without a valid id.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut profile = None;
        let mut urls = Vec::new();
        let mut new_window = false;
        let mut wants_profile = false;
        let common = CommonArgs::take_with(&mut args.into_iter().map(Into::into), |word| {
            let Some(text) = word.to_str() else {
                return Err(ArgsError::Common(CommonError::Unknown(
                    word.to_string_lossy().into_owned(),
                )));
            };
            if wants_profile {
                wants_profile = false;
                if !valid_profile_id(text) {
                    return Err(ArgsError::BadProfileId);
                }
                profile = Some(text.to_owned());
                return Ok(());
            }
            match text {
                "--perfil" => wants_profile = true,
                "--ventana-nueva" => new_window = true,
                other if other.starts_with('-') => {
                    return Err(ArgsError::Common(CommonError::Unknown(other.to_owned())));
                }
                url => urls.push(url.to_owned()),
            }
            Ok(())
        })?;
        if wants_profile {
            return Err(ArgsError::ProfileNeedsId);
        }
        Ok(Args {
            common,
            mode: Mode::Window { profile, urls },
            new_window,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_parse_profile_and_urls() {
        let args = Args::parse(["--perfil", "trabajo", "https://a.example", "b.example/x"]);
        assert_eq!(
            args.map(|a| a.mode),
            Ok(Mode::Window {
                profile: Some("trabajo".into()),
                urls: vec!["https://a.example".into(), "b.example/x".into()],
            })
        );
        assert_eq!(
            Args::parse::<[&str; 0]>([]).map(|a| a.mode),
            Ok(Mode::Window {
                profile: None,
                urls: vec![]
            })
        );
        assert_eq!(Args::parse(["--perfil"]), Err(ArgsError::ProfileNeedsId));
        for bad in ["../x", "a/b", "", "Trabajo", "..", &"a".repeat(33)] {
            assert_eq!(
                Args::parse(["--perfil", bad]),
                Err(ArgsError::BadProfileId),
                "{bad:?}"
            );
        }
        assert!(Args::parse(["--perfil", &"a".repeat(32)]).is_ok());
        assert!(Args::parse(["--ventana-nueva"]).is_ok_and(|a| a.new_window));
        assert!(Args::parse(["--metrics", "--exit-after", "3"])
            .is_ok_and(|a| a.common.metrics && a.common.exit_after.is_some()));
        assert!(matches!(Args::parse(["--nope"]), Err(ArgsError::Common(_))));
    }
}
