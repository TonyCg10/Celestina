//! Barita's window parts: what every page stands on (copy, controls, clock, the source and its
//! workers, the loop's [`message`], the command line and the hand-off, the boards of [`states`]) and
//! two pages, [`permissions`] and [`services`].
//!
//! The application value and the other pages live in `barita`, which reads these modules under its
//! own names.
#![forbid(unsafe_code)]

pub mod activation;
pub mod args;
pub mod browser;
pub mod clock;
pub mod copy;
pub mod copy_profiles;
pub mod message;
pub mod panic;
pub mod permissions;
pub mod services;
pub mod source;
pub mod states;
pub mod widgets;
