//! Calisto's local socket protocol (v1 to v12) for Barita and the shell: wire types, a client with
//! reconnection, and an in-memory source for previews and tests. Calisto stays authoritative;
//! nothing here holds policy.

#![forbid(unsafe_code)]

pub mod appimages;
pub mod client;
pub mod copy;
pub mod fake;
pub mod footprint;
pub mod handed;
pub mod net;
mod preview;
pub mod profiles;
pub mod proto;
pub mod socket;

pub use client::{backoff, AreaView, CallError, Client, Link, Source, NEEDS_NEWER};
pub use fake::FakeSource;
pub use net::{
    classify_destination, NetPendingItem, NetRequest, NetResult, NetRuleItem, NetRulesItem,
    RevertedItem, RuleDest, PENDING_KEY, RESUME_RULE, REVERTED_PREFIX,
};
pub use profiles::X11Support;
pub use proto::*;
pub use socket::CalistoConfig;

#[cfg(test)]
mod tests;
