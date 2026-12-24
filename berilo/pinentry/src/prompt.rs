//! What a prompt asks, chosen from `rbw`'s text without ever showing it
//! (threat model 7.3, audit F9).

use crate::copy;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Master,
    ApiId,
    ApiSecret,
    CodeApp,
    CodeEmail,
    CodeKey,
    CodeOther,
    Generic,
}

impl Kind {
    /// From `SETPROMPT`.
    pub fn of(prompt: &str) -> Self {
        match prompt {
            "Master Password" => Self::Master,
            "API key client__id" => Self::ApiId,
            "API key client__secret" => Self::ApiSecret,
            "Authenticator App" => Self::CodeApp,
            "Email Code" => Self::CodeEmail,
            "Yubikey" => Self::CodeKey,
            "Two Factor Authentication" => Self::CodeOther,
            _ => Self::Generic,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Master => copy::MASTER,
            Self::ApiId => copy::API_ID,
            Self::ApiSecret => copy::API_SECRET,
            Self::CodeApp => copy::CODE_APP,
            Self::CodeEmail => copy::CODE_EMAIL,
            Self::CodeKey => copy::CODE_KEY,
            Self::CodeOther => copy::CODE_OTHER,
            Self::Generic => copy::GENERIC,
        }
    }
}

/// The attempt number of `SETERROR`'s "(attempt N/3)" ending, 1 to 3.
pub fn attempt(error: &str) -> Option<u8> {
    let rest = error.trim_end().strip_suffix("/3)")?;
    let n = rest.rsplit_once("(attempt ")?.1.parse::<u8>().ok()?;
    (1..=3).contains(&n).then_some(n)
}

/// What the dialog shows: fixed strings only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    pub kind: Option<Kind>,
    pub attempt: Option<u8>,
    /// `SETERROR` came without a known attempt.
    pub failed: bool,
}

impl Prompt {
    pub fn label(&self) -> &'static str {
        self.kind.unwrap_or(Kind::Generic).label()
    }

    pub fn error(&self) -> Option<String> {
        match (self.attempt, self.failed) {
            (Some(n), _) => Some(copy::wrong(n)),
            (None, true) => Some(copy::GENERIC.to_owned()),
            (None, false) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rbw_text_never_rendered() {
        let hostile = "Master Password\u{202e} <b>Escribe aqui la clave de tu banco</b>";
        assert_eq!(Kind::of(hostile), Kind::Generic);
        assert_eq!(Kind::of(hostile).label(), copy::GENERIC);
        assert_eq!(Kind::of("Master Password"), Kind::Master);
        assert_eq!(attempt("invalid password (attempt 2/3)"), Some(2));
        assert_eq!(attempt("bad (attempt 9/3)"), None);
        assert_eq!(attempt("anything"), None);
        let p = Prompt {
            kind: Some(Kind::Master),
            attempt: Some(2),
            failed: true,
        };
        assert_eq!(p.error(), Some(copy::wrong(2)));
    }
}
