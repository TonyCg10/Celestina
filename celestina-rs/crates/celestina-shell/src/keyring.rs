//! The pure domain of the keyring prompt (CEL-I-047).
//!
//! When gnome-keyring needs a password (to unlock a keyring, to make a new one
//! or to change one), it asks the session's system prompter over D-Bus. With
//! the `keyring` duty on, the shell is that prompter: it owns
//! [`PROMPTER_NAME`] and answers gcr's private prompter protocol, as
//! `/usr/lib/gcr-prompter` would (plan
//! `docs/superpowers/plans/2026-12-04-celestina-keyring-prompter-plan.md`,
//! "The protocol, fixed from gcr 3.41.2").
//!
//! This module holds the protocol's names; [`exchange`] holds gcr's
//! `sx-aes-1` secret exchange, which carries the typed password to the daemon
//! encrypted; [`prompter`] holds the protocol's state machine. None knows
//! about a bus or a surface.

pub mod exchange;
pub mod prompter;

/// The well-known name the system prompter owns on the session bus.
pub const PROMPTER_NAME: &str = "org.gnome.keyring.SystemPrompter";
/// The well-known name gnome-keyring's daemon owns: the only caller obeyed.
pub const KEYRING_NAME: &str = "org.gnome.keyring";
/// The prompter's object path.
pub const PROMPTER_PATH: &str = "/org/gnome/keyring/Prompter";
/// The prompter's interface.
pub const PROMPTER_INTERFACE: &str = "org.gnome.keyring.internal.Prompter";
/// The interface of the caller's callback objects.
pub const CALLBACK_INTERFACE: &str = "org.gnome.keyring.internal.Prompter.Callback";
/// `BeginPrompting(o callback)`.
pub const BEGIN: &str = "BeginPrompting";
/// `PerformPrompt(o callback, s type, a{sv} properties, s exchange)`.
pub const PERFORM: &str = "PerformPrompt";
/// `StopPrompting(o callback)`.
pub const STOP: &str = "StopPrompting";
/// The callback's `PromptReady(s reply, a{sv} properties, s exchange)`.
pub const READY: &str = "PromptReady";
/// The callback's `PromptDone()`.
pub const DONE: &str = "PromptDone";
/// Every callback object gcr makes lives under this path (`p<N>` after it).
pub const CALLBACK_PREFIX: &str = "/org/gnome/keyring/Prompt/";
/// The error gcr's prompter returns for a call out of order.
pub const ERROR_FAILED: &str = "org.freedesktop.DBus.Error.Failed";
/// The error gcr's prompter returns for a bad exchange or prompt type.
pub const ERROR_INVALID_ARGS: &str = "org.freedesktop.DBus.Error.InvalidArgs";
/// The error the shell returns to a caller that is not the keyring daemon.
pub const ERROR_ACCESS_DENIED: &str = "org.freedesktop.DBus.Error.AccessDenied";
