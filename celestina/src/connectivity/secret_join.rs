//! The payload of a join that needs what no action may carry: a Wi-Fi
//! password, a hidden network's name, or both (ADR 0029, decisions 3 to 5).
//!
//! The closed action list has no room for either, so a [`SecretJoin`] travels
//! on the network lane's queue beside the step that permits it. The lane
//! checks that step first; a refused one drops the value unread, and the
//! secret wipes itself as it is dropped.
//!
//! Nothing in this file can print, copy, compare or serialise a secret or a
//! hidden network's name, and nothing here writes to the journal: the types
//! derive nothing and implement no formatting trait. The source guard
//! `celestina/tests/connectivity_secret_guard.rs` reads this file and fails on
//! any of that, comments and tests included, so the words it looks for do not
//! appear here either.
#![forbid(unsafe_code)]

use celestina_shell::connectivity::{is_unshowable, Action, RowId};
use celestina_ui::{Secret, MAX_SECRET_BYTES};
use zeroize::Zeroizing;

/// The most bytes a Wi-Fi network's name holds (IEEE 802.11).
pub const MAX_HIDDEN_NAME_BYTES: usize = 32;

/// The name of a network that does not broadcast it, as the person typed it.
/// It is service data like any network name: it reaches the one client call
/// and nothing else.
pub struct HiddenName(String);

impl HiddenName {
    /// Keeps `raw` byte for byte when it is 1 to [`MAX_HIDDEN_NAME_BYTES`]
    /// bytes and holds no control, bidirectional or invisible character
    /// ([`is_unshowable`], the rule every name the shell shows goes through).
    /// Anything else is refused. Nothing is trimmed, collapsed, removed or
    /// cut: a network's name is its bytes, spaces included, and a changed
    /// name is another network's.
    #[must_use]
    pub fn new(raw: &str) -> Option<Self> {
        let sound =
            (1..=MAX_HIDDEN_NAME_BYTES).contains(&raw.len()) && !raw.chars().any(is_unshowable);
        sound.then(|| Self(raw.into()))
    }

    /// The name, for the client call.
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

/// What a [`SecretJoin`] joins.
pub enum JoinTarget {
    /// A row of the last inventory.
    Row(RowId),
    /// A network that is in no inventory because it hides its name.
    Hidden(HiddenName),
}

/// Why a secret was not lent. Fixed kinds: neither says anything about the
/// content.
pub(super) enum Unusable {
    /// A secret was given and holds nothing.
    Empty,
    /// The bytes are not one line of text.
    NotText,
}

/// One join and what travels with it. `secret` is `None` for a network with
/// no password (an open hidden network, or a row joined as it is).
pub struct SecretJoin {
    target: JoinTarget,
    secret: Option<Secret>,
}

impl SecretJoin {
    /// Takes the secret by value: [`Secret`] cannot be copied, so the caller's
    /// field is empty from here on.
    #[must_use]
    pub fn new(target: JoinTarget, secret: Option<Secret>) -> Self {
        Self { target, secret }
    }

    /// The action whose check permits this join; the lane and the loop's
    /// state both run it before anything is read from the value.
    ///
    /// - a row with a secret is [`Action::JoinSecret`] (a passphrase Wi-Fi
    ///   row, saved or not);
    /// - a row with no secret is [`Action::Join`] (a saved row, or an open
    ///   unsaved Wi-Fi row): it is exactly that join;
    /// - a hidden network, with or without a secret, is
    ///   [`Action::JoinHidden`] (Wi-Fi enabled).
    pub(super) fn permission(&self) -> Action {
        match (&self.target, &self.secret) {
            (JoinTarget::Row(id), Some(_)) => Action::JoinSecret(id.clone()),
            (JoinTarget::Row(id), None) => Action::Join(id.clone()),
            (JoinTarget::Hidden(_), _) => Action::JoinHidden,
        }
    }

    /// Lends the target and the password to `f` for one call.
    ///
    /// The secret is written once, with [`Secret::write_line_to`], into a
    /// buffer that wipes itself when dropped and is allocated at its final
    /// size (a buffer that grew would leave its earlier bytes in a freed
    /// block). The newline that ends the line is cut and the rest lent as
    /// text. Buffer and borrow end with this call.
    ///
    /// `f` is not called for a secret that cannot be a password: an empty one,
    /// or bytes that are not one line of text. The `Err` is how such a join is
    /// refused by kind instead of being forwarded as something else.
    pub(super) fn with_password<R>(
        &self,
        f: impl FnOnce(&JoinTarget, Option<&str>) -> R,
    ) -> Result<R, Unusable> {
        let Some(secret) = &self.secret else {
            return Ok(f(&self.target, None));
        };
        let mut line = Zeroizing::new(Vec::with_capacity(MAX_SECRET_BYTES + 1));
        secret
            .write_line_to(&mut *line)
            .map_err(|_| Unusable::NotText)?;
        let password = password_of(&line)?;
        Ok(f(&self.target, Some(password)))
    }
}

/// The password inside one written line: the bytes before its final newline,
/// as text.
fn password_of(line: &[u8]) -> Result<&str, Unusable> {
    let (last, content) = line.split_last().ok_or(Unusable::NotText)?;
    if *last != b'\n' || content.contains(&b'\n') {
        return Err(Unusable::NotText);
    }
    if content.is_empty() {
        return Err(Unusable::Empty);
    }
    std::str::from_utf8(content).map_err(|_| Unusable::NotText)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Secret {
        let mut secret = Secret::new();
        for c in text.chars() {
            assert!(secret.push(c).is_ok());
        }
        secret
    }

    fn row(raw: &str) -> JoinTarget {
        JoinTarget::Row(RowId::new(raw).expect("id"))
    }

    #[test]
    fn a_hidden_name_is_kept_byte_for_byte_or_refused() {
        // A network's name is bytes: spaces are part of it, wherever they are.
        for kept in [" guest", "guest ", "Lab  5G", "Attic", "k€y µ"] {
            assert!(HiddenName::new(kept).is_some_and(|name| name.as_str() == kept));
        }
        // What cannot be seen in the field is refused, never removed: the
        // name without it is another network's.
        for refused in [
            "",
            "Attic\u{7}",
            "At\ntic",
            "At\ttic",
            "Attic\u{202e}",
            "At\u{200b}tic",
            "\u{feff}Attic",
        ] {
            assert!(HiddenName::new(refused).is_none());
        }
        // The bound is bytes, not characters, and a longer name is not cut.
        assert!(HiddenName::new(&"a".repeat(32)).is_some());
        assert!(HiddenName::new(&"a".repeat(33)).is_none());
        assert!(HiddenName::new(&"µ".repeat(16)).is_some());
        assert!(HiddenName::new(&"µ".repeat(17)).is_none());
    }

    #[test]
    fn the_permission_follows_the_target_and_the_secret() {
        let id = RowId::new("attic").expect("id");
        let with = SecretJoin::new(row("attic"), Some(typed("pw")));
        assert!(with.permission() == Action::JoinSecret(id.clone()));
        let without = SecretJoin::new(row("attic"), None);
        assert!(without.permission() == Action::Join(id));
        let name = || JoinTarget::Hidden(HiddenName::new("Attic").expect("name"));
        assert!(SecretJoin::new(name(), Some(typed("pw"))).permission() == Action::JoinHidden);
        assert!(SecretJoin::new(name(), None).permission() == Action::JoinHidden);
    }

    #[test]
    fn the_password_is_lent_without_its_newline() {
        let join = SecretJoin::new(row("attic"), Some(typed("k€y µ 42")));
        let lent = join.with_password(|target, password| {
            matches!(target, JoinTarget::Row(id) if id.as_str() == "attic")
                && password == Some("k€y µ 42")
        });
        assert!(matches!(lent, Ok(true)));
        // The longest secret fits the buffer it is written into.
        let long = "x".repeat(MAX_SECRET_BYTES);
        let join = SecretJoin::new(row("attic"), Some(typed(&long)));
        let lent = join.with_password(|_, password| password.map(str::len));
        assert!(matches!(lent, Ok(Some(MAX_SECRET_BYTES))));
    }

    #[test]
    fn no_secret_lends_none() {
        let join = SecretJoin::new(row("attic"), None);
        assert!(matches!(
            join.with_password(|_, password| password.is_none()),
            Ok(true)
        ));
    }

    #[test]
    fn an_empty_secret_is_refused_and_nothing_is_called() {
        let join = SecretJoin::new(row("attic"), Some(Secret::new()));
        let mut called = false;
        let lent = join.with_password(|_, _| called = true);
        assert!(matches!(lent, Err(Unusable::Empty)));
        assert!(!called);
    }

    #[test]
    fn bytes_that_are_not_one_line_of_text_are_refused() {
        assert!(matches!(password_of(b"abc\n"), Ok("abc")));
        assert!(matches!(password_of(b"\n"), Err(Unusable::Empty)));
        assert!(matches!(password_of(b""), Err(Unusable::NotText)));
        assert!(matches!(password_of(b"abc"), Err(Unusable::NotText)));
        assert!(matches!(password_of(b"a\nb\n"), Err(Unusable::NotText)));
        assert!(matches!(password_of(b"\xff\xfe\n"), Err(Unusable::NotText)));
    }
}
