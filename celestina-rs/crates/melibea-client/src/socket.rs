//! Where Melibea's socket is; the trust checks and the bounded line reader
//! live in `celestina_core::user_socket` and are re-exported here.

use std::ffi::OsString;
use std::io::{self, BufRead};
use std::path::PathBuf;

use crate::MAX_MESSAGE_BYTES;

pub use celestina_core::user_socket::{check_socket, strip, GuardError, LineRead, Resolved};

/// The variable that names the socket, when absolute.
pub const SOCKET_ENV: &str = "MELIBEA_SOCKET";
/// The directory the default socket lives in.
pub const RUNTIME_ENV: &str = "XDG_RUNTIME_DIR";
/// The default socket's name inside [`RUNTIME_ENV`].
pub const SOCKET_NAME: &str = "melibea.sock";

/// Where the socket is looked for. [`MelibeaConfig::from_env`] in production;
/// tests name a socket in a directory of their own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MelibeaConfig {
    /// The value of [`SOCKET_ENV`].
    pub melibea_socket: Option<OsString>,
    /// The value of [`RUNTIME_ENV`].
    pub runtime_dir: Option<OsString>,
}

impl MelibeaConfig {
    /// The process environment, read once.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            melibea_socket: std::env::var_os(SOCKET_ENV),
            runtime_dir: std::env::var_os(RUNTIME_ENV),
        }
    }

    /// The socket at exactly `path`.
    #[must_use]
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self {
            melibea_socket: Some(path.into().into_os_string()),
            runtime_dir: None,
        }
    }
}

/// Resolves the socket path: an absolute [`SOCKET_ENV`], else
/// [`SOCKET_NAME`] in an absolute [`RUNTIME_ENV`], else none.
#[must_use]
pub fn resolve(config: &MelibeaConfig) -> Resolved {
    celestina_core::user_socket::resolve(&config.melibea_socket, &config.runtime_dir, SOCKET_NAME)
}

/// Reads up to the next newline into `line`, never past [`MAX_MESSAGE_BYTES`] + 1 bytes.
pub fn read_line_bounded(reader: &mut impl BufRead, line: &mut Vec<u8>) -> io::Result<LineRead> {
    celestina_core::user_socket::read_line_bounded(reader, line, MAX_MESSAGE_BYTES)
}
