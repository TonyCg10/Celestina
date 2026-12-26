//! The portal's app chooser: [`service::AppChooser`] turns each
//! `ChooseApplication` call into a message; the windows live in
//! `siderita_parts::chooser`.

pub mod service;

pub use siderita_parts::chooser::{load, window, Ask, Choosers, Fx};

#[cfg(test)]
mod tests;
