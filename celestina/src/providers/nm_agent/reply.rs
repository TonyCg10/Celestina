//! The typed secrets on their way from the card to NetworkManager's one reply
//! (CEL-I-072). `tests/nm_secret_guard.rs` reads this file as text.

use std::collections::HashMap;

use celestina_ui::{Secret, MAX_SECRET_BYTES};
use zbus::zvariant::Value;
use zeroize::Zeroizing;

/// The secret cannot be sent as text.
pub(super) struct NotText;

/// The body of `GetSecrets`' reply, borrowed from a [`SecretReply`].
pub(super) type Body<'a> = HashMap<&'a str, HashMap<&'a str, Value<'a>>>;

/// Secrets by their key in the reply.
pub(super) type Kept = Vec<(String, Zeroizing<Vec<u8>>)>;

/// The secrets of one card, by their key in the reply. Each buffer wipes
/// itself when dropped.
pub struct SecretReply {
    secrets: Kept,
}

impl SecretReply {
    /// Takes the secrets by value: [`Secret`] cannot be copied, so the card's
    /// fields are empty from here on.
    #[must_use]
    pub fn new(typed: Vec<(String, Secret)>) -> Self {
        let secrets = typed
            .into_iter()
            .map(|(key, secret)| {
                // Allocated at its final size: a buffer that grew would leave
                // its earlier bytes in a freed block.
                let mut bytes = Zeroizing::new(Vec::with_capacity(MAX_SECRET_BYTES));
                // Writing to a vector does not fail.
                let _ = secret.write_to(&mut *bytes);
                (key, bytes)
            })
            .collect();
        Self { secrets }
    }

    /// The secrets a VPN's dialog gave without asking the person, alone.
    pub(super) fn of_kept(kept: Kept) -> Self {
        Self { secrets: kept }
    }

    /// Adds `kept`; a typed secret wins over a kept one of the same key.
    pub(super) fn keep(&mut self, mut kept: Kept) {
        kept.append(&mut self.secrets);
        self.secrets = kept;
    }

    /// Every secret as text, by its key.
    fn texts(&self) -> impl Iterator<Item = Result<(&str, &str), NotText>> {
        self.secrets.iter().map(|(key, bytes)| {
            let text = std::str::from_utf8(bytes).map_err(|_| NotText)?;
            Ok((key.as_str(), text))
        })
    }

    /// Lends the reply's body: `{setting: {key: <s>}}`.
    pub(super) fn setting_body<'a>(&'a self, setting: &'a str) -> Result<Body<'a>, NotText> {
        let secrets = self
            .texts()
            .map(|secret| secret.map(|(key, text)| (key, Value::from(text))))
            .collect::<Result<_, _>>()?;
        Ok(HashMap::from([(setting, secrets)]))
    }

    /// Lends a VPN reply's body: `{"vpn": {"secrets": <a{ss}>}}`.
    pub(super) fn vpn_body(&self) -> Result<Body<'_>, NotText> {
        let secrets = self.texts().collect::<Result<HashMap<_, _>, _>>()?;
        Ok(HashMap::from([(
            "vpn",
            HashMap::from([("secrets", Value::from(secrets))]),
        )]))
    }
}
