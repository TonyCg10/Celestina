//! Calisto's local socket protocol (v1, v2 and v3) for Barita and the shell: wire types, a client with
//! reconnection, and an in-memory source for previews and tests. Calisto stays authoritative;
//! nothing here holds policy.

#![forbid(unsafe_code)]

pub mod client;
pub mod copy;
pub mod fake;
mod preview;
pub mod proto;
pub mod socket;

pub use client::{backoff, AreaView, CallError, Client, Link, Source, NEEDS_NEWER};
pub use fake::FakeSource;
pub use proto::*;
pub use socket::CalistoConfig;

#[cfg(test)]
mod tests;
