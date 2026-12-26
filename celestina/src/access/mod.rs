//! The portal's access dialog on the loop's side (CEL-I-071; spec
//! `docs/superpowers/specs/2026-12-25-celestina-portal-access-design.md` §4.3–§4.7).
//!
//! When xdg-desktop-portal asks the shell's backend
//! (`crate::providers::access`) for a permission, the loop shows a card with
//! polkit's family: a dimmed overlay on every output (or, for a non-modal
//! request, one centred surface the card's size) and a card that holds the
//! keyboard exclusively. [`state`] decides what the card may do and when,
//! [`view`] is the card as a pure view. The surfaces, the keyboard proof, the
//! loss grace and the non-dumpable window are polkit's
//! ([`crate::polkit::state`]); the guard is polkit's, made to wait for quiet
//! here; the request model, its answers and the gate
//! are `celestina_shell::access`.
//!
//! **Only a person answers with a response code**: every other ending is
//! [`Reply::Error`], because the portal stores "no" for any response but 0.

pub mod duty;
pub mod state;
pub mod view;

use celestina_shell::access::Reply;
use celestina_shell::notifications::{Incoming, Urgency};

use crate::polkit::PromptHost;
use crate::providers::Reaper;

use crate::providers::access::{AccessEvent, RequestId, Status};
pub use state::AccessState;

/// The card surfaces' layer-shell namespace, for the author's niri layer
/// rule.
pub const NAMESPACE: &str = "celestina-access-prompt";

/// What the state asks of the backend's worker.
pub trait AccessPort {
    /// Sends `reply` as the answer of request `id`.
    fn answer(&self, id: RequestId, reply: Reply);
    /// Gives the worker up without waiting for it; the reaper joins it.
    fn retire(self: Box<Self>) -> Reaper;
}

/// What the state holds once its port was handed off: it answers nothing.
struct NoPort;

impl AccessPort for NoPort {
    fn answer(&self, _id: RequestId, _reply: Reply) {}

    fn retire(self: Box<Self>) -> Reaper {
        Reaper::default()
    }
}

/// A notice the shell raises about access requests through its own
/// notification path. Non-stealing: a banner takes no keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessNotice {
    /// A card ended with an error because it never got, or lost for good,
    /// the keyboard: a client that suppresses the card must not also hide
    /// that it happened.
    Unshown,
    /// Requests are refused for a while after several ended unanswered.
    Cooldown,
}

/// What only the app can do for the access card: polkit's host, and the
/// access notices, whose words are not polkit's.
pub trait AccessHost: PromptHost {
    /// Raises `notice` through the shell's own notification path.
    fn access_notice(&mut self, notice: AccessNotice);
}

/// The notice as a notification the shell posts to itself, under the name
/// polkit's notices use. The unshown one stays until dismissed.
#[must_use]
pub fn notice_incoming(notice: AccessNotice) -> Incoming {
    let (summary, body, urgency, expire_timeout) = match notice {
        AccessNotice::Unshown => (
            crate::copy::ACCESS_UNSHOWN_SUMMARY,
            crate::copy::ACCESS_UNSHOWN_BODY,
            Urgency::Critical,
            0,
        ),
        AccessNotice::Cooldown => (
            crate::copy::ACCESS_COOLDOWN_SUMMARY,
            crate::copy::ACCESS_COOLDOWN_BODY,
            Urgency::Normal,
            -1,
        ),
    };
    Incoming {
        app_name: crate::copy::POLKIT_NOTICE_APP.to_owned(),
        summary: summary.to_owned(),
        body: body.to_owned(),
        urgency,
        expire_timeout,
        ..Incoming::default()
    }
}

/// Writes `notice` to the journal when its banner could not be raised
/// (another program holds the notification name, or the worker is gone).
pub fn notice_unraised(notice: AccessNotice) {
    match notice {
        AccessNotice::Unshown => tracing::error!(
            ?notice,
            "access: a permission request ended unshown, and the notice could not be raised"
        ),
        AccessNotice::Cooldown => tracing::warn!(
            ?notice,
            "access: permission requests are refused for a while, and the notice could not be raised"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notices_speak_the_access_copy() {
        let unshown = notice_incoming(AccessNotice::Unshown);
        assert_eq!(unshown.summary, crate::copy::ACCESS_UNSHOWN_SUMMARY);
        assert_eq!(unshown.body, crate::copy::ACCESS_UNSHOWN_BODY);
        assert_eq!(unshown.urgency, Urgency::Critical);
        assert_eq!(unshown.expire_timeout, 0);
        assert_eq!(unshown.app_name, crate::copy::POLKIT_NOTICE_APP);
        let cooldown = notice_incoming(AccessNotice::Cooldown);
        assert_eq!(cooldown.summary, crate::copy::ACCESS_COOLDOWN_SUMMARY);
        assert_eq!(cooldown.body, crate::copy::ACCESS_COOLDOWN_BODY);
        assert_eq!(cooldown.urgency, Urgency::Normal);
    }
}
