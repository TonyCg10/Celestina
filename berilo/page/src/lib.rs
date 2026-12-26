//! Berilo's per-page helpers: the shield's site list (`escudo.toml`), each site's zoom, the search engine's suggestions and clipboard payloads.
#![forbid(unsafe_code)]

pub mod clipboard;
pub mod notify;
pub mod shield;
pub mod suggest;
pub mod zoom;
