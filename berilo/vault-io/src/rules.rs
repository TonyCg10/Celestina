//! The person's vault settings (threat model 11, V1–V5) as the vault reads them: what locks it, how a fill is confirmed and matched, how long a copy stays, and what `rbw`'s configuration must say.

use std::time::Duration;

use berilo_settings::{Settings, TextRule, VaultConfirm, VaultMatch, VaultServer};

/// What `rbw`'s configuration must say beyond the account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terms {
    /// The agent's lock after inactivity, 1 to 60.
    pub lock_minutes: u32,
    pub sync_secs: u32,
    /// The origin of the person's own server; `None` is Bitwarden's cloud.
    pub server: Option<String>,
}

/// How the panel offers and confirms a fill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FillRules {
    pub confirm: VaultConfirm,
    pub matching: VaultMatch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    pub on_sleep: bool,
    pub on_session: bool,
    pub fill: FillRules,
    /// The menu asks for the sites' icons.
    pub icons: bool,
    /// A sign-up may bring up the offer to save its account.
    pub offer_save: bool,
    /// `None` leaves a copied secret in the clipboard.
    pub clear_after: Option<Duration>,
    pub terms: Terms,
}

impl From<&Settings> for Rules {
    fn from(values: &Settings) -> Self {
        Self {
            on_sleep: values.vault_on_sleep,
            on_session: values.vault_on_session,
            fill: FillRules {
                confirm: values.vault_confirm,
                matching: values.vault_match,
            },
            icons: values.vault_icons,
            offer_save: values.vault_offer_save,
            clear_after: values.vault_clipboard.secs().map(Duration::from_secs),
            terms: Terms {
                lock_minutes: values.vault_lock.number().clamp(1, 60),
                sync_secs: values.vault_sync.secs(),
                server: (values.vault_server == VaultServer::Own).then(|| values.vault_url.clone()),
            },
        }
    }
}

impl Default for Rules {
    fn default() -> Self {
        Self::from(&Settings::default())
    }
}

impl Default for Terms {
    fn default() -> Self {
        Rules::default().terms
    }
}

/// Whether `origin` is one an account may live on: an `https:` origin, as
/// the settings keep it.
pub fn valid_server(origin: &str) -> bool {
    TextRule::VaultServer.clean(origin).as_deref() == Some(origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_what_the_vault_did_before_the_settings() {
        let rules = Rules::default();
        assert!(rules.on_sleep && rules.on_session);
        assert_eq!(rules.fill, FillRules::default());
        assert_eq!(rules.clear_after, Some(crate::control::COPY_FOR));
        let terms = Terms {
            lock_minutes: crate::worker::LOCK_MINUTES_DEFAULT,
            sync_secs: 3600,
            server: None,
        };
        assert_eq!(rules.terms, terms);
        assert_eq!(terms.lock_minutes * 60, crate::LOCK_TIMEOUT);
    }

    #[test]
    fn an_account_lives_only_on_an_https_origin() {
        assert!(valid_server("https://vault.example"));
        assert!(valid_server("https://vault.example:8443"));
        for bad in [
            "",
            "http://vault.example",
            "http://127.0.0.1:8000",
            "https://vault.example/",
            "https://vault.example/x",
            "https://user@vault.example",
            "vault.example",
        ] {
            assert!(!valid_server(bad), "{bad}");
        }
    }
}
