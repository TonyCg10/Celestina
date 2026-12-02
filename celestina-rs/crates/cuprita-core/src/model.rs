//! The plain values every layer exchanges: one snapshot per section.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkKind {
    Ethernet,
    Wifi,
    Vpn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkState {
    Disconnected,
    Connecting,
    Connected,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    Open,
    Psk,
    Enterprise,
    /// WEP only: shown so the person sees why Cuprita will not join it.
    Wep,
}

/// Why the last join of a Wi-Fi row failed, as far as the service said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinFailure {
    /// The secret was missing or wrong (active-connection reason `NO_SECRETS`
    /// 9 or `LOGIN_FAILED` 10): the row should offer the password again.
    Secret,
    /// Any other reason: a timeout, a network out of reach.
    Other,
}

/// What the network manager knows of the internet beyond the link
/// (`NMConnectivityState` 0 to 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Connectivity {
    #[default]
    Unknown,
    /// No link at all.
    None,
    /// A captive portal intercepts the traffic.
    Portal,
    /// A link with no internet behind it.
    Limited,
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// Stable across snapshots: the connection or access-point identity.
    pub id: String,
    pub kind: NetworkKind,
    pub name: String,
    pub state: NetworkState,
    /// Wi-Fi strength, 0..=100; `None` for wired and VPN links.
    pub signal: Option<u8>,
    pub security: Security,
    /// A saved connection exists for it.
    pub known: bool,
    /// The device's first IPv4 address while this link is connected;
    /// `None` otherwise and for VPNs.
    pub address: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetworkSnapshot {
    pub wifi_enabled: bool,
    pub airplane: bool,
    pub networks: Vec<Network>,
    pub connectivity: Connectivity,
    /// A Wi-Fi scan was requested a moment ago and has not finished.
    pub scanning: bool,
    /// The address the manager checks connectivity against, for opening a
    /// captive portal's page: only an `http://` or `https://` address of at
    /// most 2048 bytes, `None` otherwise.
    pub portal_uri: Option<String>,
    /// Row id to why its last join failed, for the Wi-Fi rows in `Failed`.
    /// At most one entry per id, and only ids of rows in this snapshot.
    pub join_failures: Vec<(String, JoinFailure)>,
}

impl NetworkSnapshot {
    /// Why the last join of the row `id` failed, when it did.
    #[must_use]
    pub fn join_failure(&self, id: &str) -> Option<JoinFailure> {
        self.join_failures
            .iter()
            .find(|(row, _)| row == id)
            .map(|(_, failure)| *failure)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Audio,
    Input,
    Phone,
    Computer,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothDevice {
    pub address: String,
    pub name: String,
    pub kind: DeviceKind,
    pub paired: bool,
    pub connected: bool,
    pub trusted: bool,
    /// Battery percentage when the device reports one.
    pub battery: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BluetoothSnapshot {
    pub powered: bool,
    pub discovering: bool,
    pub devices: Vec<BluetoothDevice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointKind {
    Sink,
    Source,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioEndpoint {
    pub id: u32,
    pub kind: EndpointKind,
    pub name: String,
    pub description: String,
    /// Linear, 0.0..=`volume::VOLUME_MAX`.
    pub volume: f32,
    pub muted: bool,
    pub default: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioStream {
    pub id: u32,
    pub app_name: String,
    pub app_icon: String,
    pub volume: f32,
    pub muted: bool,
    /// The endpoint the stream plays to or records from.
    pub endpoint: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardProfile {
    pub card_id: u32,
    pub id: String,
    pub description: String,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AudioSnapshot {
    pub endpoints: Vec<AudioEndpoint>,
    pub streams: Vec<AudioStream>,
    pub profiles: Vec<CardProfile>,
}
