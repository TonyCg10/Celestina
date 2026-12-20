//! Pirita's host IO: bounded children, copies, downloads, extraction, Wine
//! and winetricks. Every function here blocks; call it from a worker.

pub mod child;
pub mod copy;
pub mod download;
pub mod extract;
pub mod paths;
pub mod prefix;
pub mod tools;
pub mod wine;
pub mod winetricks;

/// The host's environment as text; a variable that is not UTF-8 is left out
/// rather than ending the program (`std::env::vars` panics on one).
pub fn host_env() -> Vec<(String, String)> {
    std::env::vars_os()
        .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
        .collect()
}

#[cfg(test)]
mod tests;
