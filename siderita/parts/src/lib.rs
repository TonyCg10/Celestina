//! Siderita's window parts (plan `2026-12-18-siderita-rust-plan.md`): what the
//! application value drives but does not hold.
//!
//! Each tab reads its folder through [`folder`]: scans on [`scan`]'s workers,
//! one shared [`watch`] per folder and [`navigation`]. File operations run on
//! [`ops`]' workers; [`dialogs`], the [`quicklook`] and the [`editor`] are
//! drawn over the window; right-click menus are built in [`menus`]. Every
//! worker reports to the loop as a [`message::Message`].
#![forbid(unsafe_code)]

pub mod args;
pub mod chooser;
pub mod devicemodel;
pub mod dialogs;
pub mod editor;
pub mod folder;
pub mod icon;
pub mod menus;
pub mod message;
pub mod navigation;
pub mod ops;
pub mod phone;
pub mod pick;
pub mod quicklook;
pub mod scan;
pub mod selection;
pub mod thumbnails;
pub mod watch;

// The model's modules under their old `crate::` names, so the parts read
// them as they did inside one crate.
use siderita_model::{
    actions, apps, copy, devices, display, drives, format, fsformat, icons, localzone, pendingnav,
    search, suite, usage_session, volumes,
};
