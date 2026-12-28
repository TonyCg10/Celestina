//! The pure domain of the Celestina shell (`celestina/`): the notifications
//! state machine, launcher ranking, the workspace model, coalescing and the
//! shell's durable settings, as plain Rust types the product consumes in
//! process (design §6.2,
//! `docs/superpowers/specs/2026-10-14-celestina-rust-shell-design.md`). It
//! knows nothing about Wayland, GL or D-Bus.
//!
//! Every module was copied from the halted `celestina-shell-core` under the
//! root contract's salvage rule and adapted: no line protocol, no provider
//! envelope, no host commands. Each file's head names its source and commit.
//!
//! - [`audio`], [`brightness`] — what the session's sound and a monitor's
//!   backlight are at, read from `wpctl`, `pactl` and `ddcutil` text, and the
//!   step arithmetic for changing them.
//! - [`bluetooth_files`] — a received file's safe name, clash names, sizes, the
//!   service and kind an ask names, and what a locked session refused.
//! - [`osd`] — when the on-screen display shows, what, and for how long.
//! - [`bounded`] — the one bound on text from another process.
//! - [`coalesce`] — how often a changing provider may reach the event loop.
//! - [`connectivity`] — what the network, Bluetooth, battery and power-profile
//!   pieces know, the closed list of actions their pages may ask for, and how
//!   each is checked and confirmed.
//! - [`notification_picture`] — the bounded pixels of a notification's picture.
//! - [`notifications`] — identity, replacement, expiry, actions, capabilities
//!   and how much history is kept and shown.
//! - [`launcher`] — which application a person means by part of a name.
//! - [`workspace_groups`] — which monitor a workspace belongs to once that
//!   monitor is gone.
//! - [`workspace_map`] — what a workspace holds, as shares of its columns.
//! - [`storage`] — which removable drives count, what is mounted when one is
//!   plugged in, and the order of an eject: every unmount before the power
//!   off.
//! - [`calc`] — whether a launcher query is a math expression, and its result
//!   as shown.
//! - [`calendar`] — which day falls where in a month.
//! - [`clipboard`] — what the clipboard history may keep, for how long, and
//!   the text-only form it is persisted in.
//! - [`idle`] — what the shell does when the person stops using the session:
//!   screen off, then lock and suspend, failing closed without a locker.
//! - [`media`] — which MPRIS player is shown, the pin over it, and the bounds
//!   on what a player says.
//! - [`nightlight`] — the fixed night-light whitepoint, its bounded transition
//!   and the gamma ramps a compositor takes.
//! - [`melibea`] — re-export of `melibea-client`: Melibea's socket protocol and the ordered projection of
//!   minimized windows.
//! - [`phone`] — which device is the phone and what the bar shows of it.
//! - [`session`] — the two-state switch and the session requests a person
//!   cannot take back.
//! - [`wallpaper`] — which image an output shows, how it is laid on the
//!   output, and the next or previous image of a folder.
//! - [`display_text`] — text a stranger wrote, made safe to paint and bounded.
//! - [`polkit`] — the polkit authentication agent's pure domain: requests,
//!   the queue and its limits, the helper's line protocol, how a request
//!   ends and what polkitd is told (the agent never grants).
//! - [`weather`] — the one request the shell makes, how its answer is read, and
//!   when a reading stops counting.
//! - [`glance`] — load levels and today's date for the bar's readings.
//! - [`live`] — the Island's running activities: what can be done with each
//!   and how they are laid out beside and below the time.
//! - [`lock`] — when the shell's own session lock is started, what its
//!   confirmations mean, and the only way to mint a proof that the session is
//!   covered before it suspends.
//! - [`veil`] — how long a session transition waits for the compositor's
//!   black veil, bounded whatever the compositor answers.
//! - [`session_restore`] — how the last session's windows are kept and put
//!   back.
//! - [`updates`] — the pending package updates read from `checkupdates` and
//!   `paru -Qua` text, and when the next check is due.
//! - [`access`] — the portal access dialog's requests: the app id and its
//!   trusted name, the kind, the choices, the reply (only a person's answer
//!   is a response) and the gate.
//! - [`nm_secrets`] — the secrets NetworkManager asks for: the request's kind,
//!   facts and fields, the errors and where each secret goes in the reply.
//! - [`prompt_gate`] — how often a prompt a stranger can raise may show.
//! - [`unresponsive`] — the notice for windows that stop answering, one per
//!   process, and the judge of which process the shell may end.

#![forbid(unsafe_code)]

pub mod access;
pub mod audio;
pub mod bluetooth_files;
pub mod bounded;
pub mod brightness;
pub mod calc;
pub mod calendar;
pub mod clipboard;
pub mod coalesce;
pub mod connectivity;
pub mod display_text;
pub mod glance;
pub mod idle;
pub mod keybinds;
pub mod keyring;
pub mod launcher;
pub mod launcher_search;
pub mod live;
pub mod lock;
pub mod media;
pub mod nightlight;
pub mod nm_secrets;
pub mod notification_picture;
pub mod notifications;
pub mod osd;
pub mod phone;
pub mod places;
pub mod polkit;
pub mod prompt_gate;
pub mod session;
pub mod session_restore;
pub mod storage;
pub mod thumbnail;
pub mod unresponsive;
pub mod updates;
pub mod veil;
pub mod wallpaper;
pub mod weather;
pub mod workspace_groups;
pub mod workspace_map;

/// Melibea's protocol moved into its own crate, shared with Pirita; the old
/// path keeps every `celestina_shell::melibea::…` caller unchanged.
pub use melibea_client as melibea;
