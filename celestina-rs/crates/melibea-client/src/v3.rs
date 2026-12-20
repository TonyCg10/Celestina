//! Melibea protocol v3 (game standby): the suspended list's entries, the blocked
//! reason's code, and encoding a request at a chosen version.

use serde::Deserialize;

use crate::{validate_text, ClientEnvelope, ContractError, Request, MAX_WINDOWS};

/// One window whose game standby froze, as the `suspended` message lists it.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct SuspendedWindow {
    pub id: u64,
    pub app_id: String,
    pub title: String,
}

/// The code before the colon of a `blocked` result's `reason`. The text after
/// it is for people and may change; only the code is matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockedCode {
    NotAGame,
    GameNotRunning,
    ProtectedProcess,
    GameEscaped,
    InvalidRules,
    Systemd,
    Ledger,
    Compositor,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockedReason {
    pub code: BlockedCode,
    pub description: String,
}

impl BlockedReason {
    /// Splits `<code>: <description>`. A reason without a colon is all code.
    #[must_use]
    pub fn parse(reason: &str) -> Self {
        let (code, description) = match reason.split_once(':') {
            Some((code, rest)) => (code.trim(), rest.trim()),
            None => (reason.trim(), ""),
        };
        let code = match code {
            "not_a_game" => BlockedCode::NotAGame,
            "game_not_running" => BlockedCode::GameNotRunning,
            "protected_process" => BlockedCode::ProtectedProcess,
            "game_escaped" => BlockedCode::GameEscaped,
            "invalid_rules" => BlockedCode::InvalidRules,
            "systemd" => BlockedCode::Systemd,
            "ledger" => BlockedCode::Ledger,
            "compositor" => BlockedCode::Compositor,
            other => BlockedCode::Other(other.to_owned()),
        };
        Self {
            code,
            description: description.to_owned(),
        }
    }
}

impl ClientEnvelope {
    /// A request at version 3; suspension requests are valid at no other.
    #[must_use]
    pub const fn v3(request: Request) -> Self {
        Self {
            version: crate::PROTOCOL_VERSION_V3,
            request,
        }
    }
}

/// One request as a single JSON line without its newline, at `version`.
///
/// # Errors
///
/// Only if the fixed protocol representation itself becomes unserializable.
pub fn encode(request: Request, version: u32) -> Result<String, serde_json::Error> {
    serde_json::to_string(&ClientEnvelope { version, request })
}

pub(crate) fn validate_suspended(windows: &[SuspendedWindow]) -> Result<(), ContractError> {
    if windows.len() > MAX_WINDOWS {
        return Err(ContractError::TooManyWindows);
    }
    for window in windows {
        validate_text(&window.app_id)?;
        validate_text(&window.title)?;
    }
    Ok(())
}
