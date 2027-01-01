//! Siderita's host-free model (plan `2026-12-18-siderita-rust-plan.md`): what
//! the window shows and keeps, with no window host under it.
//!
//! The product copy is in [`copy`], the only Spanish-copy file of Siderita.
//! Removable volumes ([`volumes`], [`drives`]) and phones ([`devices`],
//! [`phones`]) are read over the buses; the Trash is listed by [`trash`] and a
//! folder searched by [`search`]; places, favorites and bookmarks become the
//! side panel's rows ([`marks`], [`sidedata`]).
#![forbid(unsafe_code)]

pub mod actions;
pub mod apps;
pub mod bookmarks;
pub mod copy;
pub mod devices;
pub mod display;
pub mod drives;
pub mod entry;
pub mod favorites;
pub mod folder_views;
pub mod format;
pub mod fsformat;
pub mod icons;
pub mod localzone;
pub mod location;
pub mod marks;
pub mod mime_globs;
pub mod pathkey;
pub mod pendingnav;
pub mod phones;
pub mod places;
pub mod recent;
pub mod search;
pub mod settings;
pub mod shell;
pub mod sidedata;
pub mod sorting;
pub mod suite;
pub mod trash;
pub mod usage_session;
pub mod view_options;
pub mod volumes;
