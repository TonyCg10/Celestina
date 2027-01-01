//! Siderita in Rust (plan `2026-12-18-siderita-rust-plan.md`): the window of
//! the suite's file manager on `celestina-app`.
//!
//! [`app::Siderita`] is the one `App` value; [`window`] draws it. A second
//! launch hands its paths to the running window ([`activation`]); the command
//! line is read in [`args`]; the services it may serve are named in
//! [`services`]; removable volumes and phones are kept current by
//! [`devicemodel`]'s workers. The host-free model is the `siderita-model`
//! package and the parts the window drives (folders, file operations,
//! dialogs, quick look, editor, menus) are the `siderita-parts` package; both
//! are re-exported below under their old paths.
#![forbid(unsafe_code)]

pub mod activation;
pub mod app;
pub mod chooser;
pub mod picker;
pub mod services;
pub mod window;

pub use siderita_model::{
    actions, apps, bookmarks, copy, devices, display, drives, favorites, folder_views, format,
    fsformat, icons, localzone, marks, pathkey, pendingnav, phones, places, recent, search,
    settings, shell, sorting, suite, trash, usage_session, view_options, volumes,
};
pub use siderita_parts::args;
pub use siderita_parts::{
    devicemodel, dialogs, editor, folder, menus, navigation, ops, phone, pick, quicklook, scan,
    watch,
};

#[cfg(test)]
mod devicemodel_tests;
#[cfg(test)]
mod fakes;
#[cfg(test)]
mod folder_tests;
#[cfg(test)]
mod tests;
