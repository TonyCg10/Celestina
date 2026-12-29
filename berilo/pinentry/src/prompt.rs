//! What a prompt asks, chosen from `rbw`'s text without ever showing it
//! (threat model 7.3, audit F9).

use crate::copy;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Master,
    /// The own password, to unlock.
    Own,
    /// A new own password.
    OwnNew,
    OwnRepeat,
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
            "Own Password" => Self::Own,
            "New Own Password" => Self::OwnNew,
            "Repeat Own Password" => Self::OwnRepeat,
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
            Self::Own | Self::OwnNew => copy::OWN,
            Self::OwnRepeat => copy::OWN_REPEAT,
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

/// Why `rbw` asks again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A wrong password: this attempt, and how many there are.
    Wrong(u8, u8),
    TooShort,
    Mismatch,
    Unknown,
}

impl Fault {
    /// From `SETERROR`.
    pub fn of(error: &str) -> Self {
        match error {
            "own password too short" => Self::TooShort,
            "own passwords do not match" => Self::Mismatch,
            _ => attempt(error).map_or(Self::Unknown, |(n, of)| Self::Wrong(n, of)),
        }
    }

    pub fn text(self) -> String {
        match self {
            Self::Wrong(n, of) => copy::wrong(n, of),
            Self::TooShort => copy::OWN_TOO_SHORT.to_owned(),
            Self::Mismatch => copy::OWN_MISMATCH.to_owned(),
            Self::Unknown => copy::GENERIC.to_owned(),
        }
    }
}

/// `SETERROR`'s "(attempt N/3)" ending, or "(attempt N/5)" for the own
/// password.
fn attempt(error: &str) -> Option<(u8, u8)> {
    let (n, of) = error
        .trim_end()
        .strip_suffix(')')?
        .rsplit_once("(attempt ")?
        .1
        .split_once('/')?;
    let of = match of {
        "3" => 3,
        "5" => 5,
        _ => return None,
    };
    let n = n.parse::<u8>().ok()?;
    (1..=of).contains(&n).then_some((n, of))
}

/// What the dialog shows: fixed strings only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    pub kind: Option<Kind>,
    pub fault: Option<Fault>,
}

impl Prompt {
    pub fn label(&self) -> &'static str {
        self.kind.unwrap_or(Kind::Generic).label()
    }

    pub fn title(&self) -> &'static str {
        match self.kind {
            Some(Kind::OwnNew | Kind::OwnRepeat) => copy::TITLE_OWN_NEW,
            _ => copy::TITLE,
        }
    }

    /// The main button.
    pub fn action(&self) -> &'static str {
        match self.kind {
            Some(Kind::Master | Kind::Own) => copy::UNLOCK,
            Some(Kind::OwnRepeat) => copy::CREATE,
            _ => copy::CONTINUE,
        }
    }

    /// Whether the dialog has a button for the master password instead.
    pub fn offers_master(&self) -> bool {
        self.kind == Some(Kind::Own)
    }

    /// What to know before choosing, under the field.
    pub fn warning(&self) -> Option<&'static str> {
        (self.kind == Some(Kind::OwnNew)).then_some(copy::OWN_WARNING)
    }

    pub fn error(&self) -> Option<String> {
        self.fault.map(Fault::text)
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
        assert_eq!(attempt("invalid password (attempt 2/3)"), Some((2, 3)));
        assert_eq!(attempt("bad (attempt 9/3)"), None);
        assert_eq!(attempt("anything"), None);
        let p = Prompt {
            kind: Some(Kind::Master),
            fault: Some(Fault::of("invalid password (attempt 2/3)")),
        };
        assert_eq!(p.error(), Some(copy::wrong(2, 3)));
    }

    #[test]
    fn own_password_lines_are_fixed() {
        for (line, title, label, action) in [
            ("Own Password", copy::TITLE, copy::OWN, copy::UNLOCK),
            (
                "New Own Password",
                copy::TITLE_OWN_NEW,
                copy::OWN,
                copy::CONTINUE,
            ),
            (
                "Repeat Own Password",
                copy::TITLE_OWN_NEW,
                copy::OWN_REPEAT,
                copy::CREATE,
            ),
            ("Own Password!", copy::TITLE, copy::GENERIC, copy::CONTINUE),
        ] {
            let p = Prompt {
                kind: Some(Kind::of(line)),
                fault: None,
            };
            assert_eq!((p.title(), p.label(), p.action()), (title, label, action));
        }
    }

    #[test]
    fn own_password_errors_are_fixed() {
        let told = |error: &str| Fault::of(error).text();
        assert_eq!(
            told("Own password is incorrect. Try again. (attempt 3/5)"),
            copy::wrong(3, 5)
        );
        assert_eq!(told("own password too short"), copy::OWN_TOO_SHORT);
        assert_eq!(told("own passwords do not match"), copy::OWN_MISMATCH);
        for hostile in ["x (attempt 6/5)", "x (attempt 0/5)", "x (attempt 2/9)", "x"] {
            assert_eq!(told(hostile), copy::GENERIC, "{hostile}");
        }
    }
}
