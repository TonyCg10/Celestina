//! Berilo's profiles: the session file of the data directory and the registry of saved profiles.
#![forbid(unsafe_code)]

pub mod registry;
pub use berilo_session_io as session_io;

/// A profile id names folders under the data directory: 1 to 32 of `a`–`z`,
/// digits and `-`, so no separator and no `..`.
pub fn valid_profile_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
