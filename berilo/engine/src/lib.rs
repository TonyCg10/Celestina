//! Berilo's engine seam over CEF: the only crate that links CEF. `unsafe` is
//! allowed here for the CEF and EGL boundary only, every block with a
//! `// SAFETY:` line (`clippy::undocumented_unsafe_blocks` denies one without).

pub mod bridge;
pub mod cef;
pub mod leftover;
pub mod policy;
pub mod probe;
pub mod seam;

pub use berilo_consent as consent;
pub use berilo_world as world;
pub use policy::*;
pub use seam::*;
