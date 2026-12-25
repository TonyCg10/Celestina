//! Berilo's vault calls without the interface: `rbw` runs, login matching, fill checks and what locks the vault (threat model 7).
#![forbid(unsafe_code)]

pub mod fill;
pub mod lock;
pub mod matching;
pub mod rbw;
pub use berilo_core::secret;
