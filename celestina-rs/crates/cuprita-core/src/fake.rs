//! Scripted backends: deterministic state that every command mutates, so the
//! adapter, the QML pages and the tests run without NetworkManager, BlueZ or
//! PipeWire. `CUPRITA_FAKE=1` makes the binary use them.

use crate::audio::Audio;
use crate::bluetooth::Bluetooth;
use crate::error::{AudioError, BluetoothError, NetworkError};
use crate::model::{
    AudioEndpoint, AudioSnapshot, AudioStream, BluetoothDevice, BluetoothSnapshot, CardProfile,
    Connectivity, DeviceKind, EndpointKind, JoinFailure, Network as NetworkEntry, NetworkKind,
    NetworkSnapshot, NetworkState, Security,
};
use crate::network::Network;
use crate::order::order_networks;
use crate::volume::clamp_volume;

#[derive(Debug, Clone)]
pub struct FakeNetwork {
    pub state: NetworkSnapshot,
}

impl FakeNetwork {
    /// A wired link in use at 192.168.1.23, a saved PSK Wi-Fi at 72, an open
    /// cafe Wi-Fi at 20 and a saved VPN that is down.
    #[must_use]
    pub fn scripted() -> Self {
        let entry = |id: &str, kind, name: &str, state, signal, security, known| NetworkEntry {
            id: id.to_owned(),
            kind,
            name: name.to_owned(),
            state,
            signal,
            security,
            known,
            address: None,
        };
        let mut wired = entry(
            "wired",
            NetworkKind::Ethernet,
            "Ethernet",
            NetworkState::Connected,
            None,
            Security::Open,
            true,
        );
        wired.address = Some("192.168.1.23".to_owned());
        Self {
            state: NetworkSnapshot {
                wifi_enabled: true,
                airplane: false,
                connectivity: Connectivity::Full,
                scanning: false,
                portal_uri: None,
                join_failures: Vec::new(),
                networks: vec![
                    wired,
                    entry(
                        "home-wifi",
                        NetworkKind::Wifi,
                        "Home",
                        NetworkState::Disconnected,
                        Some(72),
                        Security::Psk,
                        true,
                    ),
                    entry(
                        "open-cafe",
                        NetworkKind::Wifi,
                        "Corner Cafe",
                        NetworkState::Disconnected,
                        Some(20),
                        Security::Open,
                        false,
                    ),
                    entry(
                        "office-vpn",
                        NetworkKind::Vpn,
                        "Office",
                        NetworkState::Disconnected,
                        None,
                        Security::Open,
                        true,
                    ),
                ],
            },
        }
    }

    /// Scripts the last join of the row `id` as failed for `failure`: a Wi-Fi
    /// row goes to `Failed`, as it does under NetworkManager, and the
    /// snapshot reports the failure for it. A second call for the same id
    /// replaces the first. A successful connect, rejoin or forget of the row
    /// clears it. For any other row the call is kept but never reported.
    pub fn fail_join(&mut self, id: &str, failure: JoinFailure) {
        self.clear_failure(id);
        if let Some(row) = self
            .state
            .networks
            .iter_mut()
            .find(|n| n.id == id && n.kind == NetworkKind::Wifi)
        {
            row.state = NetworkState::Failed;
        }
        self.state.join_failures.push((id.to_owned(), failure));
    }

    fn clear_failure(&mut self, id: &str) {
        self.state.join_failures.retain(|(row, _)| row != id);
    }

    fn find(&mut self, id: &str) -> Result<&mut NetworkEntry, NetworkError> {
        self.state
            .networks
            .iter_mut()
            .find(|n| n.id == id)
            .ok_or_else(|| NetworkError::NotFound(id.to_owned()))
    }
}

impl Network for FakeNetwork {
    fn snapshot(&mut self) -> Result<NetworkSnapshot, NetworkError> {
        let mut snapshot = self.state.clone();
        if !snapshot.wifi_enabled || snapshot.airplane {
            snapshot.networks.retain(|n| n.kind != NetworkKind::Wifi);
        }
        order_networks(&mut snapshot.networks);
        // As `NmNetwork` does: only a Wi-Fi row that reads `Failed`.
        let rows = &snapshot.networks;
        snapshot.join_failures.retain(|(id, _)| {
            rows.iter().any(|n| {
                n.id == *id && n.kind == NetworkKind::Wifi && n.state == NetworkState::Failed
            })
        });
        // A scan reads as running for the one snapshot that follows it.
        self.state.scanning = false;
        Ok(snapshot)
    }

    fn set_wifi_enabled(&mut self, on: bool) -> Result<(), NetworkError> {
        self.state.wifi_enabled = on;
        Ok(())
    }

    fn set_airplane(&mut self, on: bool) -> Result<(), NetworkError> {
        self.state.airplane = on;
        Ok(())
    }

    fn connect(&mut self, id: &str, password: Option<&str>) -> Result<(), NetworkError> {
        let network = self.find(id)?;
        if network.security != Security::Open && !network.known && password.is_none() {
            return Err(NetworkError::Denied);
        }
        network.state = NetworkState::Connected;
        network.known = true;
        self.clear_failure(id);
        Ok(())
    }

    fn connect_hidden(&mut self, ssid: &str, password: Option<&str>) -> Result<(), NetworkError> {
        if !self.state.wifi_enabled || self.state.airplane {
            return Err(NetworkError::Unavailable);
        }
        if !(1..=32).contains(&ssid.len()) {
            return Err(NetworkError::invalid_ssid());
        }
        if password.is_some_and(str::is_empty) {
            return Err(NetworkError::password_required());
        }
        let security = if password.is_some() {
            Security::Psk
        } else {
            Security::Open
        };
        let existing = self
            .state
            .networks
            .iter_mut()
            .find(|n| n.kind == NetworkKind::Wifi && n.name == ssid);
        if let Some(network) = existing {
            network.state = NetworkState::Connected;
            network.known = true;
            let id = network.id.clone();
            self.clear_failure(&id);
            return Ok(());
        }
        self.state.networks.push(NetworkEntry {
            id: format!("hidden-{ssid}"),
            kind: NetworkKind::Wifi,
            name: ssid.to_owned(),
            state: NetworkState::Connected,
            // No access point is in view, so there is no strength to show.
            signal: Some(0),
            security,
            known: true,
            address: None,
        });
        Ok(())
    }

    fn rejoin(&mut self, id: &str, password: &str) -> Result<(), NetworkError> {
        let network = self.find(id)?;
        if network.kind != NetworkKind::Wifi || !network.known {
            return Err(NetworkError::NotFound(id.to_owned()));
        }
        if network.security != Security::Psk {
            return Err(NetworkError::not_passphrase());
        }
        if password.is_empty() {
            return Err(NetworkError::password_required());
        }
        network.state = NetworkState::Connected;
        self.clear_failure(id);
        Ok(())
    }

    fn scan(&mut self) -> Result<(), NetworkError> {
        self.state.scanning = true;
        Ok(())
    }

    fn disconnect(&mut self, id: &str) -> Result<(), NetworkError> {
        let network = self.find(id)?;
        network.state = NetworkState::Disconnected;
        network.address = None;
        Ok(())
    }

    fn forget(&mut self, id: &str) -> Result<(), NetworkError> {
        let network = self.find(id)?;
        network.known = false;
        network.state = NetworkState::Disconnected;
        network.address = None;
        self.clear_failure(id);
        Ok(())
    }

    fn set_vpn_active(&mut self, id: &str, on: bool) -> Result<(), NetworkError> {
        let network = self.find(id)?;
        if network.kind != NetworkKind::Vpn {
            return Err(NetworkError::NotFound(id.to_owned()));
        }
        network.state = if on {
            NetworkState::Connected
        } else {
            NetworkState::Disconnected
        };
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct FakeBluetooth {
    pub state: BluetoothSnapshot,
}

impl FakeBluetooth {
    /// Paired headphones at 80 % battery and a phone that was never paired.
    #[must_use]
    pub fn scripted() -> Self {
        Self {
            state: BluetoothSnapshot {
                powered: true,
                discovering: false,
                devices: vec![
                    BluetoothDevice {
                        address: "AA:BB:CC:00:00:01".to_owned(),
                        name: "Headphones".to_owned(),
                        kind: DeviceKind::Audio,
                        paired: true,
                        connected: false,
                        trusted: true,
                        battery: Some(80),
                    },
                    BluetoothDevice {
                        address: "AA:BB:CC:00:00:02".to_owned(),
                        name: "Phone".to_owned(),
                        kind: DeviceKind::Phone,
                        paired: false,
                        connected: false,
                        trusted: false,
                        battery: None,
                    },
                ],
            },
        }
    }

    fn find(&mut self, address: &str) -> Result<&mut BluetoothDevice, BluetoothError> {
        self.state
            .devices
            .iter_mut()
            .find(|d| d.address == address)
            .ok_or_else(|| BluetoothError::NotFound(address.to_owned()))
    }

    fn powered(&self) -> Result<(), BluetoothError> {
        if self.state.powered {
            Ok(())
        } else {
            Err(BluetoothError::Unavailable)
        }
    }
}

impl Bluetooth for FakeBluetooth {
    fn snapshot(&mut self) -> Result<BluetoothSnapshot, BluetoothError> {
        let mut snapshot = self.state.clone();
        if !snapshot.powered {
            snapshot.devices.clear();
        }
        Ok(snapshot)
    }

    fn set_powered(&mut self, on: bool) -> Result<(), BluetoothError> {
        self.state.powered = on;
        if !on {
            self.state.discovering = false;
            for device in &mut self.state.devices {
                device.connected = false;
            }
        }
        Ok(())
    }

    fn set_discovering(&mut self, on: bool) -> Result<(), BluetoothError> {
        self.powered()?;
        self.state.discovering = on;
        Ok(())
    }

    fn pair(&mut self, address: &str) -> Result<(), BluetoothError> {
        self.powered()?;
        let device = self.find(address)?;
        device.paired = true;
        device.trusted = true;
        Ok(())
    }

    fn connect(&mut self, address: &str) -> Result<(), BluetoothError> {
        self.powered()?;
        let device = self.find(address)?;
        if !device.paired {
            return Err(BluetoothError::Failed("not paired".to_owned()));
        }
        device.connected = true;
        Ok(())
    }

    fn disconnect(&mut self, address: &str) -> Result<(), BluetoothError> {
        self.find(address)?.connected = false;
        Ok(())
    }

    fn forget(&mut self, address: &str) -> Result<(), BluetoothError> {
        let before = self.state.devices.len();
        self.state.devices.retain(|d| d.address != address);
        if self.state.devices.len() == before {
            return Err(BluetoothError::NotFound(address.to_owned()));
        }
        Ok(())
    }
}

/// The ids the scripted audio graph uses, so tests name them.
pub mod ids {
    pub const SINK_A: u32 = 40;
    pub const SINK_B: u32 = 41;
    pub const SOURCE: u32 = 50;
    pub const STREAM_MUSIC: u32 = 60;
    pub const STREAM_BROWSER: u32 = 61;
    pub const CARD: u32 = 30;
}

#[derive(Debug, Clone)]
pub struct FakeAudio {
    pub state: AudioSnapshot,
}

impl FakeAudio {
    /// Speakers (default) and HDMI out, one microphone, two applications
    /// playing, and a card with two profiles.
    #[must_use]
    pub fn scripted() -> Self {
        let endpoint = |id, kind, name: &str, description: &str, default| AudioEndpoint {
            id,
            kind,
            name: name.to_owned(),
            description: description.to_owned(),
            volume: 0.6,
            muted: false,
            default,
        };
        let stream = |id, app_name: &str, app_icon: &str| AudioStream {
            id,
            app_name: app_name.to_owned(),
            app_icon: app_icon.to_owned(),
            volume: 1.0,
            muted: false,
            endpoint: ids::SINK_A,
        };
        let profile = |id: &str, description: &str, active| CardProfile {
            card_id: ids::CARD,
            id: id.to_owned(),
            description: description.to_owned(),
            active,
        };
        Self {
            state: AudioSnapshot {
                endpoints: vec![
                    endpoint(
                        ids::SINK_A,
                        EndpointKind::Sink,
                        "alsa_output.analog-stereo",
                        "Speakers",
                        true,
                    ),
                    endpoint(
                        ids::SINK_B,
                        EndpointKind::Sink,
                        "alsa_output.hdmi-stereo",
                        "HDMI",
                        false,
                    ),
                    endpoint(
                        ids::SOURCE,
                        EndpointKind::Source,
                        "alsa_input.analog-stereo",
                        "Microphone",
                        true,
                    ),
                ],
                streams: vec![
                    stream(ids::STREAM_MUSIC, "Music", "audio-x-generic"),
                    stream(ids::STREAM_BROWSER, "Browser", "web-browser"),
                ],
                profiles: vec![
                    profile("output:analog-stereo", "Analog Stereo", true),
                    profile("output:hdmi-stereo", "HDMI Stereo", false),
                ],
            },
        }
    }
}

impl Audio for FakeAudio {
    fn snapshot(&mut self) -> Result<AudioSnapshot, AudioError> {
        Ok(self.state.clone())
    }

    fn set_default(&mut self, id: u32) -> Result<(), AudioError> {
        let kind = self
            .state
            .endpoints
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.kind)
            .ok_or_else(|| AudioError::NotFound(id.to_string()))?;
        for endpoint in &mut self.state.endpoints {
            if endpoint.kind == kind {
                endpoint.default = endpoint.id == id;
            }
        }
        Ok(())
    }

    fn set_volume(&mut self, id: u32, volume: f32) -> Result<(), AudioError> {
        let volume = clamp_volume(volume);
        if let Some(e) = self.state.endpoints.iter_mut().find(|e| e.id == id) {
            e.volume = volume;
        } else if let Some(s) = self.state.streams.iter_mut().find(|s| s.id == id) {
            s.volume = volume;
        } else {
            return Err(AudioError::NotFound(id.to_string()));
        }
        Ok(())
    }

    fn set_muted(&mut self, id: u32, muted: bool) -> Result<(), AudioError> {
        if let Some(e) = self.state.endpoints.iter_mut().find(|e| e.id == id) {
            e.muted = muted;
        } else if let Some(s) = self.state.streams.iter_mut().find(|s| s.id == id) {
            s.muted = muted;
        } else {
            return Err(AudioError::NotFound(id.to_string()));
        }
        Ok(())
    }

    fn set_profile(&mut self, card_id: u32, profile: &str) -> Result<(), AudioError> {
        let card: Vec<_> = self
            .state
            .profiles
            .iter_mut()
            .filter(|p| p.card_id == card_id)
            .collect();
        if !card.iter().any(|p| p.id == profile) {
            return Err(AudioError::NotFound(profile.to_owned()));
        }
        for p in card {
            p.active = p.id == profile;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Connectivity;

    #[test]
    fn the_scripted_network_is_online_and_idle() {
        let snapshot = FakeNetwork::scripted().snapshot().unwrap();
        assert_eq!(snapshot.connectivity, Connectivity::Full);
        assert!(!snapshot.scanning);
        assert_eq!(snapshot.portal_uri, None);
        assert!(snapshot.join_failures.is_empty());
    }

    #[test]
    fn a_hidden_join_adds_a_connected_known_row() {
        let mut network = FakeNetwork::scripted();
        network.connect_hidden("Trastero", Some("x")).unwrap();
        let snapshot = network.snapshot().unwrap();
        let row = snapshot
            .networks
            .iter()
            .find(|n| n.name == "Trastero")
            .unwrap();
        assert_eq!(row.state, NetworkState::Connected);
        assert!(row.known);
        assert_eq!(row.kind, NetworkKind::Wifi);
        assert_eq!(row.security, Security::Psk);
    }

    #[test]
    fn an_open_hidden_join_reads_open() {
        let mut network = FakeNetwork::scripted();
        network.connect_hidden("Trastero", None).unwrap();
        let row = network
            .state
            .networks
            .iter()
            .find(|n| n.name == "Trastero")
            .unwrap();
        assert_eq!(row.security, Security::Open);
    }

    #[test]
    fn a_hidden_join_checks_the_name_and_the_password() {
        let mut network = FakeNetwork::scripted();
        let before = network.state.networks.len();
        assert!(network.connect_hidden("", None).is_err());
        assert!(network.connect_hidden(&"a".repeat(33), None).is_err());
        assert!(network.connect_hidden("Trastero", Some("")).is_err());
        assert_eq!(network.state.networks.len(), before);
        assert!(network.connect_hidden(&"a".repeat(32), None).is_ok());
    }

    #[test]
    fn rejoining_an_unknown_id_is_not_found() {
        let mut network = FakeNetwork::scripted();
        assert_eq!(
            network.rejoin("nope", "secret"),
            Err(NetworkError::NotFound("nope".to_owned()))
        );
    }

    #[test]
    fn rejoining_a_saved_row_connects_it_and_clears_its_failure() {
        let mut network = FakeNetwork::scripted();
        network.find("home-wifi").unwrap().state = NetworkState::Failed;
        network.fail_join("home-wifi", JoinFailure::Secret);
        let failed = network.snapshot().unwrap();
        assert_eq!(failed.join_failure("home-wifi"), Some(JoinFailure::Secret));
        network.rejoin("home-wifi", "new secret").unwrap();
        let snapshot = network.snapshot().unwrap();
        let home = snapshot.networks.iter().find(|n| n.id == "home-wifi");
        assert_eq!(home.unwrap().state, NetworkState::Connected);
        assert_eq!(snapshot.join_failure("home-wifi"), None);
        assert!(snapshot.join_failures.is_empty());
    }

    #[test]
    fn a_failure_is_kept_once_per_id_and_cleared_by_connect_and_forget() {
        let mut network = FakeNetwork::scripted();
        network.fail_join("home-wifi", JoinFailure::Other);
        network.fail_join("home-wifi", JoinFailure::Secret);
        let snapshot = network.snapshot().unwrap();
        assert_eq!(snapshot.join_failures.len(), 1);
        assert_eq!(
            snapshot.join_failure("home-wifi"),
            Some(JoinFailure::Secret)
        );
        network.connect("home-wifi", None).unwrap();
        assert_eq!(network.snapshot().unwrap().join_failure("home-wifi"), None);
        network.fail_join("home-wifi", JoinFailure::Other);
        network.forget("home-wifi").unwrap();
        assert_eq!(network.snapshot().unwrap().join_failure("home-wifi"), None);
    }

    #[test]
    fn a_failure_of_a_row_that_is_not_there_is_dropped() {
        let mut network = FakeNetwork::scripted();
        network.fail_join("gone", JoinFailure::Secret);
        assert!(network.snapshot().unwrap().join_failures.is_empty());
        // Wi-Fi off hides the Wi-Fi rows, and their failures with them.
        network.fail_join("home-wifi", JoinFailure::Secret);
        network.set_wifi_enabled(false).unwrap();
        assert!(network.snapshot().unwrap().join_failures.is_empty());
    }

    #[test]
    fn rejoining_needs_a_saved_passphrase_wifi_row() {
        let mut network = FakeNetwork::scripted();
        assert!(network.rejoin("wired", "x").is_err());
        assert!(network.rejoin("office-vpn", "x").is_err());
        // Saved is required: the open cafe was never saved.
        assert!(network.rejoin("open-cafe", "x").is_err());
        assert!(network.rejoin("home-wifi", "").is_err());
    }

    #[test]
    fn scanning_sets_the_flag_for_one_snapshot() {
        let mut network = FakeNetwork::scripted();
        network.scan().unwrap();
        assert!(network.snapshot().unwrap().scanning);
        assert!(!network.snapshot().unwrap().scanning);
    }

    #[test]
    fn a_scripted_failure_puts_the_row_in_failed() {
        let mut network = FakeNetwork::scripted();
        network.fail_join("home-wifi", JoinFailure::Secret);
        let snapshot = network.snapshot().unwrap();
        let home = snapshot.networks.iter().find(|n| n.id == "home-wifi");
        assert_eq!(home.unwrap().state, NetworkState::Failed);
        assert_eq!(
            snapshot.join_failure("home-wifi"),
            Some(JoinFailure::Secret)
        );
    }

    #[test]
    fn a_failure_is_reported_only_for_a_wifi_row_in_failed() {
        let mut network = FakeNetwork::scripted();
        network.fail_join("home-wifi", JoinFailure::Secret);
        // The row was reconnected by hand behind the script's back.
        network.find("home-wifi").unwrap().state = NetworkState::Connected;
        assert_eq!(network.snapshot().unwrap().join_failure("home-wifi"), None);
        // Wired and VPN rows carry no join failure.
        network.fail_join("wired", JoinFailure::Other);
        assert!(network.snapshot().unwrap().join_failures.is_empty());
    }

    #[test]
    fn a_hidden_join_needs_the_radio_on() {
        let mut network = FakeNetwork::scripted();
        network.set_wifi_enabled(false).unwrap();
        assert_eq!(
            network.connect_hidden("Trastero", None),
            Err(NetworkError::Unavailable)
        );
        network.set_wifi_enabled(true).unwrap();
        network.set_airplane(true).unwrap();
        assert_eq!(
            network.connect_hidden("Trastero", None),
            Err(NetworkError::Unavailable)
        );
    }

    #[test]
    fn a_backend_without_the_new_calls_fails_them() {
        struct Bare;
        impl Network for Bare {
            fn snapshot(&mut self) -> Result<NetworkSnapshot, NetworkError> {
                Ok(NetworkSnapshot::default())
            }
            fn set_wifi_enabled(&mut self, _: bool) -> Result<(), NetworkError> {
                Ok(())
            }
            fn set_airplane(&mut self, _: bool) -> Result<(), NetworkError> {
                Ok(())
            }
            fn connect(&mut self, _: &str, _: Option<&str>) -> Result<(), NetworkError> {
                Ok(())
            }
            fn disconnect(&mut self, _: &str) -> Result<(), NetworkError> {
                Ok(())
            }
            fn forget(&mut self, _: &str) -> Result<(), NetworkError> {
                Ok(())
            }
            fn set_vpn_active(&mut self, _: &str, _: bool) -> Result<(), NetworkError> {
                Ok(())
            }
        }
        let mut bare = Bare;
        assert!(matches!(
            bare.connect_hidden("a", None),
            Err(NetworkError::Failed(_))
        ));
        assert!(matches!(
            bare.rejoin("a", "b"),
            Err(NetworkError::Failed(_))
        ));
        assert!(matches!(bare.scan(), Err(NetworkError::Failed(_))));
        assert_eq!(bare.snapshot().unwrap().connectivity, Connectivity::Unknown);
    }
}
