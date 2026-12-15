//! Which backends an application's window drives: the real ones, or the
//! scripted fakes a smoke and a screenshot run on. An environment variable of
//! the application's own (`CUPRITA_FAKE`, `HEMATITA_FAKE`) selects them; only
//! the value `1` does.

use std::ffi::{OsStr, OsString};

/// Fake or real backends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The system's own services.
    Real,
    /// The application's scripted backends.
    Fake,
}

impl Mode {
    /// The mode the environment variable `var` asks for.
    pub fn from_env(var: &str) -> Mode {
        Mode::from_value(std::env::var_os(var))
    }

    /// The mode a value of the variable asks for: only `1` selects the fakes.
    pub fn from_value(value: Option<OsString>) -> Mode {
        if value.as_deref() == Some(OsStr::new("1")) {
            Mode::Fake
        } else {
            Mode::Real
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_one_selects_the_fakes() {
        assert_eq!(Mode::from_value(None), Mode::Real);
        assert_eq!(Mode::from_value(Some(OsString::from("1"))), Mode::Fake);
        for other in ["0", "", "yes", "true", "11"] {
            assert_eq!(Mode::from_value(Some(OsString::from(other))), Mode::Real);
        }
    }

    #[test]
    fn an_unset_variable_is_real() {
        assert_eq!(
            Mode::from_env("CELESTINA_APP_MODE_TEST_NEVER_SET"),
            Mode::Real
        );
    }
}
