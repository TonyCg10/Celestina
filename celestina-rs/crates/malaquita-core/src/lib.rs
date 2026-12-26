//! Malaquita's domain: no toolkit, no window.
//!
//! - [`catalog`], [`search`], [`alpm_read`], [`card`] — what can be installed
//!   and what is installed.
//! - [`flatpak`], [`history`], [`cleanup`], [`news`] — Flatpak text, the
//!   transaction log, what the system piles up, Arch news.
//! - [`aur`] — AUR search and info read from paru's text.
//! - [`install`] — whether the packaged helper can be trusted.
//! - [`run`], [`bridge`] — the child processes and the AUR bridge.

#![forbid(unsafe_code)]

pub mod alpm_read;
pub mod aur;
pub mod bridge;
pub mod card;
pub mod catalog;
pub mod cleanup;
pub mod flatpak;
pub mod history;
pub mod install;
pub mod news;
pub mod run;
pub mod search;
