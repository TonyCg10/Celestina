//! The binary's command line: the words every application of the suite shares, and where to open:
//! `--page NAME`, `--app KEY` (Conexiones on one application) and `--pkg BASE` (the review sheet of
//! one AUR package).

use std::{ffi::OsString, fmt};

use celestina_app::args::{ArgsError as CommonError, CommonArgs};

use crate::app::Section;

/// The longest application key `--app` and the hand-off take, in bytes.
pub const MAX_KEY: usize = 512;
/// The longest package base `--pkg` takes: pacman's own bound for a name.
pub const MAX_PKGBASE: usize = 255;

/// Where a launch asks the window to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Open {
    Page(Section),
    /// Conexiones on this application key.
    App(String),
    /// The review sheet of this package base, on the AUR page.
    Pkg(String),
}

/// What the command line asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--exit-after`, `--metrics` and `--log-sections`.
    pub common: CommonArgs,
    /// `--page NAME`: the section to open on.
    pub page: Option<Section>,
    /// `--app KEY`: the Conexiones application to open on.
    pub app: Option<String>,
    /// `--pkg BASE`: the AUR package whose review sheet opens.
    pub pkg: Option<String>,
}

/// A command line that cannot be run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArgsError {
    Common(CommonError),
    /// `--app` without a value, twice, or with a key that is too long or holds a control character.
    BadApp(&'static str),
    /// `--page` without a value, twice, or naming no section.
    BadPage(&'static str),
    /// `--pkg` without a value, twice, or that is not a package base.
    BadPkg(&'static str),
    /// Two words that ask for different places.
    Conflict(&'static str),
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
            ArgsError::BadPage(why) => write!(f, "--page: {why}"),
            ArgsError::BadPkg(why) => write!(f, "--pkg: {why}"),
            ArgsError::Conflict(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ArgsError {}

/// Whether `key` can name an application: not empty, at most [`MAX_KEY`] bytes, no control character.
pub fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= MAX_KEY && !key.chars().any(char::is_control)
}

/// Whether `base` can be an Arch package base: pacman's characters, at most [`MAX_PKGBASE`] bytes,
/// and not a word that starts like an option or a hidden file.
pub fn valid_pkgbase(base: &str) -> bool {
    !base.is_empty()
        && base.len() <= MAX_PKGBASE
        && !base.starts_with(['-', '.'])
        && base
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'@' | b'.' | b'_' | b'+' | b'-'))
}

/// The word of a flag that still waits for its value.
#[derive(Clone, Copy)]
enum Want {
    App,
    Page,
    Pkg,
}

impl Args {
    /// Reads the arguments after the program name.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown word, a bad `--exit-after`, `--app`, `--page` or `--pkg`, or
    /// words that ask for different places.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut app: Option<String> = None;
        let mut page: Option<Section> = None;
        let mut pkg: Option<String> = None;
        let mut want: Option<Want> = None;
        let mut words = args.into_iter().map(Into::into);
        let common = CommonArgs::take_with(&mut words, |word| match want.take() {
            Some(Want::App) => {
                let key = word
                    .to_str()
                    .filter(|key| valid_key(key))
                    .ok_or(ArgsError::BadApp(
                        "the key is empty, too long, not text or holds a control character",
                    ))?;
                app = Some(key.to_owned());
                Ok(())
            }
            Some(Want::Page) => {
                page = Some(
                    word.to_str()
                        .and_then(Section::from_name)
                        .ok_or(ArgsError::BadPage("not the name of a page"))?,
                );
                Ok(())
            }
            Some(Want::Pkg) => {
                let base = word
                    .to_str()
                    .filter(|base| valid_pkgbase(base))
                    .ok_or(ArgsError::BadPkg("not a package base"))?;
                pkg = Some(base.to_owned());
                Ok(())
            }
            None => match word.to_str() {
                Some("--app") if app.is_some() => Err(ArgsError::BadApp("given twice")),
                Some("--page") if page.is_some() => Err(ArgsError::BadPage("given twice")),
                Some("--pkg") if pkg.is_some() => Err(ArgsError::BadPkg("given twice")),
                Some("--app") => {
                    want = Some(Want::App);
                    Ok(())
                }
                Some("--page") => {
                    want = Some(Want::Page);
                    Ok(())
                }
                Some("--pkg") => {
                    want = Some(Want::Pkg);
                    Ok(())
                }
                _ => Err(CommonError::Unknown(word.to_string_lossy().into_owned()).into()),
            },
        })?;
        match want {
            Some(Want::App) => return Err(ArgsError::BadApp("needs an application key")),
            Some(Want::Page) => return Err(ArgsError::BadPage("needs a page name")),
            Some(Want::Pkg) => return Err(ArgsError::BadPkg("needs a package base")),
            None => {}
        }
        if app.is_some() && pkg.is_some() {
            return Err(ArgsError::Conflict("--app and --pkg open different pages"));
        }
        if app.is_some() && page.is_some_and(|page| page != Section::Connections) {
            return Err(ArgsError::Conflict("--app opens the Conexiones page only"));
        }
        if pkg.is_some() && page.is_some_and(|page| page != Section::Reviews) {
            return Err(ArgsError::Conflict("--pkg opens the AUR page only"));
        }
        Ok(Args {
            common,
            page,
            app,
            pkg,
        })
    }

    /// The place the launch asks for: the package's sheet, else the application, else the page.
    pub fn target(&self) -> Option<Open> {
        self.pkg
            .clone()
            .map(Open::Pkg)
            .or_else(|| self.app.clone().map(Open::App))
            .or_else(|| self.page.map(Open::Page))
    }
}
