//! The network backend: NetworkManager in production, `FakeNetwork` in tests.

use crate::error::NetworkError;
use crate::model::NetworkSnapshot;

pub trait Network: Send {
    fn snapshot(&mut self) -> Result<NetworkSnapshot, NetworkError>;
    fn set_wifi_enabled(&mut self, on: bool) -> Result<(), NetworkError>;
    fn set_airplane(&mut self, on: bool) -> Result<(), NetworkError>;
    /// Activates a network. A password, when given, is handed to the backend
    /// inside the activation call and never kept.
    fn connect(&mut self, id: &str, password: Option<&str>) -> Result<(), NetworkError>;
    fn disconnect(&mut self, id: &str) -> Result<(), NetworkError>;
    fn forget(&mut self, id: &str) -> Result<(), NetworkError>;
    fn set_vpn_active(&mut self, id: &str, on: bool) -> Result<(), NetworkError>;
    /// Joins a network that does not broadcast its name. The name is 1 to 32
    /// bytes; a password, when given, is handed to the backend inside the
    /// call and never kept. The default fails: a backend that cannot do it
    /// says so.
    fn connect_hidden(&mut self, _ssid: &str, _password: Option<&str>) -> Result<(), NetworkError> {
        Err(NetworkError::unsupported())
    }
    /// Enters the secret of a saved passphrase network again, so a changed
    /// password needs no agent: the network is joined as a new profile and
    /// the saved one is deleted only once the new join works. When it fails
    /// the saved profile stays and the row carries the failure, so the
    /// person can try again; the old profile's own settings are lost only
    /// when the new password works. A row whose connection is up or coming
    /// up is refused with `Busy`. The default fails.
    fn rejoin(&mut self, _id: &str, _password: &str) -> Result<(), NetworkError> {
        Err(NetworkError::unsupported())
    }
    /// Asks the Wi-Fi radio for a fresh scan. A refusal for scanning too
    /// often is not an error. The default fails.
    fn scan(&mut self) -> Result<(), NetworkError> {
        Err(NetworkError::unsupported())
    }
}
