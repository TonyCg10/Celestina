//! Workers: the host-free part is in `celestina-app-kit`; this crate's
//! `Sender` posts through it (impl in `celestina-app-contract`).

pub use celestina_app_kit::worker::*;
