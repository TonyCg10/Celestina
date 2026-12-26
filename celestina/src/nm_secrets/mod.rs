//! The NetworkManager secret card on the loop's side (CEL-I-072): its port to
//! the agent's worker, its host and its notices.
//!
//! A typed secret is moved, never copied: from the card's field into the
//! [`SecretReply`] that [`NmSecretPort::answer`] moves on.

pub mod duty;
pub mod state;
pub mod view;

use celestina_shell::nm_secrets::Ending;
use celestina_shell::notifications::{Incoming, Urgency};

use crate::copy;
use crate::polkit::PromptHost;
use crate::providers::nm_agent::{RequestId, SecretReply};
use crate::providers::Reaper;

pub use state::NmSecretState;

/// The card surfaces' layer-shell namespace, for the author's niri layer rule.
pub const NAMESPACE: &str = "celestina-nm-secret";

/// What the state asks of the agent's worker.
pub trait NmSecretPort {
    /// Ends request `id` with the secrets, or with the error of an ending.
    fn answer(&self, id: RequestId, answer: Result<SecretReply, Ending>);
    /// Ends request `id` with `NoSecrets`: the shell could not ask, and
    /// NetworkManager may try another agent.
    fn refuse(&self, id: RequestId);
    /// Gives the worker up without waiting for it; the reaper joins it.
    fn retire(self: Box<Self>) -> Reaper;
}

/// What the state holds once its port was handed off: it answers nothing.
struct NoPort;

impl NmSecretPort for NoPort {
    fn answer(&self, _id: RequestId, _answer: Result<SecretReply, Ending>) {}

    fn refuse(&self, _id: RequestId) {}

    fn retire(self: Box<Self>) -> Reaper {
        Reaper::default()
    }
}

/// A notice the shell raises about secret requests. `name` is the
/// connection's, sanitised; `None` when it has none that can be shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NmSecretNotice {
    /// The lock ended the card, or a request came while the session was locked.
    Locked { name: Option<String> },
    /// A card never got, or lost for good, the keyboard or its surface.
    Unshown { name: Option<String> },
    /// Requests are refused for a while after several ended unanswered.
    Cooldown,
    /// A VPN whose plugin the shell cannot ask through.
    Unsupported { name: Option<String> },
}

/// What only the app can do for the secret card.
pub trait NmSecretHost: PromptHost {
    /// Raises `notice` through the shell's own notification path.
    fn nm_secret_notice(&mut self, notice: NmSecretNotice);
}

/// The notice as a notification the shell posts to itself, under the name
/// polkit's notices use. The unshown one stays until dismissed: a client that
/// suppresses the card must not also hide that it happened.
#[must_use]
pub fn notice_incoming(notice: &NmSecretNotice) -> Incoming {
    let shown = |name: &Option<String>| name.clone().unwrap_or_else(|| copy::NET_UNNAMED.into());
    let (summary, body, urgency, expire_timeout) = match notice {
        NmSecretNotice::Locked { name } => (
            copy::nms_locked_summary(&shown(name)),
            copy::NMS_LOCKED_BODY.to_owned(),
            Urgency::Normal,
            -1,
        ),
        NmSecretNotice::Unshown { name } => (
            copy::NMS_UNSHOWN_SUMMARY.to_owned(),
            copy::nms_unshown_body(&shown(name)),
            Urgency::Critical,
            0,
        ),
        NmSecretNotice::Cooldown => (
            copy::NMS_COOLDOWN_SUMMARY.to_owned(),
            copy::NMS_COOLDOWN_BODY.to_owned(),
            Urgency::Normal,
            -1,
        ),
        NmSecretNotice::Unsupported { name } => (
            copy::nms_unsupported_summary(&shown(name)),
            copy::NMS_UNSUPPORTED_BODY.to_owned(),
            Urgency::Normal,
            -1,
        ),
    };
    Incoming {
        app_name: copy::POLKIT_NOTICE_APP.to_owned(),
        summary,
        body,
        urgency,
        expire_timeout,
        ..Incoming::default()
    }
}

/// Writes `notice` to the journal when its banner could not be raised, without
/// the connection's name (ADR 0029).
pub fn notice_unraised(notice: &NmSecretNotice) {
    match notice {
        NmSecretNotice::Locked { .. } => tracing::warn!(
            "nm-secrets: the lock ended a request, and the notice could not be raised"
        ),
        NmSecretNotice::Unshown { .. } => tracing::error!(
            "nm-secrets: a request ended unshown, and the notice could not be raised"
        ),
        NmSecretNotice::Cooldown => tracing::warn!(
            "nm-secrets: requests are refused for a while, and the notice could not be raised"
        ),
        NmSecretNotice::Unsupported { .. } => tracing::warn!(
            "nm-secrets: a VPN cannot be asked about, and the notice could not be raised"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notices_speak_the_secret_cards_copy() {
        let name = || Some("Office".to_owned());
        let said = |notice: NmSecretNotice| {
            let incoming = notice_incoming(&notice);
            assert_eq!(incoming.app_name, copy::POLKIT_NOTICE_APP);
            (incoming.summary, incoming.body)
        };
        assert_eq!(
            said(NmSecretNotice::Locked { name: name() }),
            (
                copy::nms_locked_summary("Office"),
                copy::NMS_LOCKED_BODY.to_owned()
            )
        );
        assert_eq!(
            said(NmSecretNotice::Unshown { name: name() }),
            (
                copy::NMS_UNSHOWN_SUMMARY.to_owned(),
                copy::nms_unshown_body("Office")
            )
        );
        assert_eq!(
            said(NmSecretNotice::Cooldown),
            (
                copy::NMS_COOLDOWN_SUMMARY.to_owned(),
                copy::NMS_COOLDOWN_BODY.to_owned()
            )
        );
        assert_eq!(
            said(NmSecretNotice::Unsupported { name: None }),
            (
                copy::nms_unsupported_summary(copy::NET_UNNAMED),
                copy::NMS_UNSUPPORTED_BODY.to_owned()
            )
        );
    }

    #[test]
    fn only_the_unshown_notice_stays() {
        let unshown = notice_incoming(&NmSecretNotice::Unshown { name: None });
        assert_eq!(unshown.urgency, Urgency::Critical);
        assert_eq!(unshown.expire_timeout, 0);
        for notice in [
            NmSecretNotice::Locked { name: None },
            NmSecretNotice::Cooldown,
            NmSecretNotice::Unsupported { name: None },
        ] {
            let incoming = notice_incoming(&notice);
            assert_eq!(incoming.urgency, Urgency::Normal);
            assert_eq!(incoming.expire_timeout, -1);
        }
    }
}
