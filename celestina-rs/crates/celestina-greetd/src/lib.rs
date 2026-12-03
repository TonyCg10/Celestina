//! The greeter's pure domain: greetd's IPC codec, the login state machine, and account and session parsing.

#![forbid(unsafe_code)]

pub mod ipc;
pub mod machine;
pub mod sessions;
pub mod text;
pub mod users;
