//! The binary's command line: the words every application of the suite shares, and where to open:
//! `--page NAME`, `--app KEY` (Conexiones on one application, or Permisos on an isolation profile), `--pkg BASE` (the review sheet of one
//! AUR package) and `--area quarantine` (the tab a detection's notice opens).

use std::{ffi::OsString, fmt};

use calisto_client::valid_profile_name;
use celestina_app::args::{ArgsError as CommonError, CommonArgs};

use crate::message::Section;

/// The longest application key `--app` and the hand-off take, in bytes.
pub const MAX_KEY: usize = 512;
/// The longest package base `--pkg` takes: pacman's own bound for a name.
pub const MAX_PKGBASE: usize = 255;
/// The only word `--area` takes: Antivirus on its quarantine tab.
pub const QUARANTINE_AREA: &str = "quarantine";

/// Where a launch asks the window to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Open {
    Page(Section),
    /// Conexiones on this application key.
    App(String),
    /// The review sheet of this package base, on the AUR page.
    Pkg(String),
    /// Antivirus on its quarantine tab.
    Quarantine,
    /// Permisos on this isolation profile.
    Profile(String),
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
    /// `--area quarantine`.
    pub quarantine: bool,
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
    /// `--area` without a value, twice, or with another word.
    BadArea(&'static str),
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
            ArgsError::BadArea(why) => write!(f, "--area: {why}"),
            ArgsError::Conflict(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ArgsError {}

/// The profile an application key names: `calisto:NAME`, or the profile's id, which is what the
/// notice of a launch Calisto refused carries.
pub fn profile_of(key: &str) -> Option<&str> {
    key.strip_prefix("calisto:")
        .or_else(|| key.strip_prefix("org.calisto.run."))
        .filter(|name| valid_profile_name(name))
}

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
    Area,
}

impl Args {
    /// Reads the arguments after the program name.
    ///
    /// # Errors
    ///
    /// [`ArgsError`] for an unknown word, a bad `--exit-after`, `--app`, `--page`, `--pkg` or
    /// `--area`, or words that ask for different places.
    pub fn parse<I>(args: I) -> Result<Args, ArgsError>
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        let mut app: Option<String> = None;
        let mut page: Option<Section> = None;
        let mut pkg: Option<String> = None;
        let mut quarantine = false;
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
            Some(Want::Area) => {
                if word.to_str() != Some(QUARANTINE_AREA) {
                    return Err(ArgsError::BadArea("the only area is quarantine"));
                }
                quarantine = true;
                Ok(())
            }
            None => match word.to_str() {
                Some("--app") if app.is_some() => Err(ArgsError::BadApp("given twice")),
                Some("--page") if page.is_some() => Err(ArgsError::BadPage("given twice")),
                Some("--pkg") if pkg.is_some() => Err(ArgsError::BadPkg("given twice")),
                Some("--area") if quarantine => Err(ArgsError::BadArea("given twice")),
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
                Some("--area") => {
                    want = Some(Want::Area);
                    Ok(())
                }
                _ => Err(CommonError::Unknown(word.to_string_lossy().into_owned()).into()),
            },
        })?;
        match want {
            Some(Want::App) => return Err(ArgsError::BadApp("needs an application key")),
            Some(Want::Page) => return Err(ArgsError::BadPage("needs a page name")),
            Some(Want::Pkg) => return Err(ArgsError::BadPkg("needs a package base")),
            Some(Want::Area) => return Err(ArgsError::BadArea("needs an area")),
            None => {}
        }
        if app.is_some() && pkg.is_some() {
            return Err(ArgsError::Conflict("--app and --pkg open different pages"));
        }
        let opens = app
            .as_deref()
            .map(|key| profile_of(key).map_or(Section::Connections, |_| Section::Permissions));
        if opens.is_some_and(|opens| page.is_some_and(|page| page != opens)) {
            return Err(ArgsError::Conflict(
                "--app opens Conexiones, or Permisos on a profile",
            ));
        }
        if pkg.is_some() && page.is_some_and(|page| page != Section::Reviews) {
            return Err(ArgsError::Conflict("--pkg opens the AUR page only"));
        }
        if quarantine
            && (app.is_some() || pkg.is_some() || page.is_some_and(|p| p != Section::Antivirus))
        {
            return Err(ArgsError::Conflict("--area opens the Antivirus page only"));
        }
        Ok(Args {
            common,
            page,
            app,
            pkg,
            quarantine,
        })
    }

    /// The place the launch asks for: the package's sheet, else the application, else the
    /// quarantine, else the page.
    pub fn target(&self) -> Option<Open> {
        self.pkg
            .clone()
            .map(Open::Pkg)
            .or_else(|| {
                self.app.as_deref().map(|key| {
                    profile_of(key).map_or_else(
                        || Open::App(key.to_owned()),
                        |name| Open::Profile(name.to_owned()),
                    )
                })
            })
            .or_else(|| self.quarantine.then_some(Open::Quarantine))
            .or_else(|| self.page.map(Open::Page))
    }
}
