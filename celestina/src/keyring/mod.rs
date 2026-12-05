//! The keyring prompt on the loop's side (CEL-I-047; plan
//! `docs/superpowers/plans/2026-12-04-celestina-keyring-prompter-plan.md`,
//! Task 5).
//!
//! When the keyring daemon asks the shell's prompter
//! ([`crate::providers::keyring`]) for a password or a confirmation, the loop
//! shows it the way it shows polkit's prompt: a dimmed overlay on every
//! output and, on one of them, a card that holds the keyboard exclusively.
//! [`state`] decides what that card may do and when, [`view`] is the card as
//! a pure view. The surfaces, the keyboard proof, the guard window, the loss
//! grace and the non-dumpable window are polkit's
//! ([`crate::polkit::state`]); only the card and its answers are the
//! keyring's.
//!
//! **The password is moved, never copied**: the card owns the typed
//! [`celestina_ui::Secret`]s and submit moves the first one into
//! [`Reply::Password`], which [`KeyringPort::answer`] moves on.

pub mod duty;
pub mod state;
pub mod view;

use celestina_shell::keyring::prompter::SessionId;

use crate::providers::keyring::Reply;
use crate::providers::Reaper;

pub use state::KeyringState;

/// The prompt surfaces' layer-shell namespace, for the author's niri layer
/// rule.
pub const NAMESPACE: &str = "celestina-keyring-prompt";

/// What the state asks of the prompter's worker.
pub trait KeyringPort {
    /// Moves the card's answer for `session` to the prompter.
    fn answer(&self, session: SessionId, reply: Reply);
    /// Gives the worker up without waiting for it; the reaper joins it.
    fn retire(self: Box<Self>) -> Reaper;
}

/// What the state holds once its port was handed off: it answers nothing.
struct NoPort;

impl KeyringPort for NoPort {
    fn answer(&self, _session: SessionId, _reply: Reply) {}

    fn retire(self: Box<Self>) -> Reaper {
        Reaper::default()
    }
}
