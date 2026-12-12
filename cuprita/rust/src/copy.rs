// language-contract: product-copy
//! The words a person reads in Cuprita's window: the one file of product copy
//! (Spanish). Every other file is English; sections add their own copy here
//! in their units.

use cuprita_core::{
    error::{AudioError, BluetoothError, NetworkError},
    model::{NetworkState, Security},
};

use crate::section::Section;

/// The application's name, in the window's title and the top bar.
pub const APP_NAME: &str = "Cuprita";

/// A section's title: the side list, the top bar and the page's marker.
pub const fn section_title(section: Section) -> &'static str {
    match section {
        Section::Network => "Red",
        Section::Bluetooth => "Bluetooth",
        Section::Audio => "Audio",
        Section::Appearance => "Apariencia",
    }
}

// The Audio section (R2).

pub const OUTPUT: &str = "Salida";
pub const INPUT: &str = "Entrada";
pub const APPLICATIONS: &str = "Aplicaciones";
pub const PROFILE: &str = "Perfil";
pub const AUDIO: &str = "Audio";
pub const DEFAULT_DEVICE: &str = "Dispositivo predeterminado";
pub const CARD_PROFILE: &str = "Perfil de la tarjeta";
/// The select's value when there is no device, and the top bar's when no
/// output is the default.
pub const NONE: &str = "Ninguno";
pub const NO_STREAMS: &str = "Ninguna aplicación suena";
pub const READING_AUDIO: &str = "Leyendo el audio…";
pub const RETRY: &str = "Reintentar";
/// The top bar's words after the title when the service cannot be reached.
pub const AUDIO_UNAVAILABLE_STATUS: &str = "No disponible";

/// A volume as the person reads it, with the space before the sign.
pub fn percent_label(percent: u8) -> String {
    format!("{percent} %")
}

/// The title and the detail the error state shows for `error`.
pub fn audio_failure(error: &AudioError) -> (String, String) {
    match error {
        AudioError::Unavailable => (
            "El sonido no está disponible".to_owned(),
            "PipeWire no está en marcha en esta sesión.".to_owned(),
        ),
        other => ("No se pudo leer el audio".to_owned(), other.message_es()),
    }
}

// The Bluetooth section (R3).

pub const BLUETOOTH: &str = "Bluetooth";
pub const DEVICES: &str = "Dispositivos";
pub const NEARBY_DEVICES: &str = "Dispositivos cercanos";
pub const SEARCHING: &str = "Buscando dispositivos…";
pub const SEARCH: &str = "Buscar";
pub const STOP_SEARCH: &str = "Detener búsqueda";
pub const NO_DEVICES: &str = "Ningún dispositivo";
pub const PAIRING: &str = "Emparejando…";
pub const CONNECTED: &str = "Conectado";
pub const PAIRED: &str = "Emparejado";
pub const NOT_PAIRED: &str = "No emparejado";
pub const PAIR: &str = "Emparejar";
pub const CONNECT: &str = "Conectar";
pub const DISCONNECT: &str = "Desconectar";
pub const FORGET: &str = "Olvidar";
pub const MORE_OPTIONS: &str = "Más opciones";
/// The top bar's words after the title.
pub const BLUETOOTH_UNAVAILABLE_STATUS: &str = "No disponible";
pub const BLUETOOTH_OFF_STATUS: &str = "Apagado";
pub const BLUETOOTH_ON_STATUS: &str = "Encendido";

/// The top bar's words when `count` devices are connected.
pub fn connected_status(count: usize) -> String {
    if count == 1 {
        "1 dispositivo conectado".to_owned()
    } else {
        format!("{count} dispositivos conectados")
    }
}

// The Red section (R4).

pub const NETWORK: &str = "Red";
pub const CONNECTION: &str = "Conexión";
pub const WIFI: &str = "Wi-Fi";
pub const AIRPLANE: &str = "Modo avión";
pub const NETWORKS: &str = "Redes";
pub const VPN: &str = "VPN";
pub const KIND_WIFI: &str = "Wi-Fi";
pub const KIND_WIRED: &str = "Ethernet";
pub const NO_CONNECTION: &str = "Sin conexión";
pub const NO_NETWORKS: &str = "Ninguna red disponible";
pub const READING_NETWORKS: &str = "Buscando redes…";
/// The top bar's words after the title when the service cannot be reached.
pub const NETWORK_UNAVAILABLE_STATUS: &str = "No disponible";
/// The top bar's words after the title in airplane mode.
pub const AIRPLANE_STATUS: &str = "Modo avión";

/// The top bar's words when a link is in use.
pub fn connected_to(name: &str) -> String {
    format!("Conectado a {name}")
}

/// What a network's protection reads as in its row.
pub const fn security_label(security: Security) -> &'static str {
    match security {
        Security::Psk => "Protegida",
        Security::Enterprise => "Empresarial",
        Security::Wep => "WEP (no admitida)",
        Security::Open => "Abierta",
    }
}

/// What a network's state reads as in its row.
pub const fn state_label(state: NetworkState) -> &'static str {
    match state {
        NetworkState::Connected => "Conectado",
        NetworkState::Connecting => "Conectando…",
        NetworkState::Failed => "Error al conectar",
        NetworkState::Disconnected => "Desconectado",
    }
}

/// The title and the detail the error state shows for `error`.
pub fn bluetooth_failure(error: &BluetoothError) -> (String, String) {
    match error {
        BluetoothError::Unavailable => (
            "El Bluetooth no está disponible".to_owned(),
            "BlueZ no responde en el bus del sistema.".to_owned(),
        ),
        other => (
            "No se pudo leer el Bluetooth".to_owned(),
            other.message_es(),
        ),
    }
}

/// The notice after a device was forgotten.
pub fn forgotten(name: &str) -> String {
    format!("«{name}» olvidado")
}

// The pairing dialog.

/// The dialog's title for the device called `device`.
pub fn pair_with(device: &str) -> String {
    format!("Emparejar con «{device}»")
}

pub const PAIR_TYPE_PIN: &str = "Escribe el código que pide el dispositivo.";
pub const PAIR_CHECK_CODE: &str = "Comprueba que el dispositivo muestra este código.";
pub const PAIR_TYPE_CODE_THERE: &str = "Escribe este código en el dispositivo.";
pub const PIN_PLACEHOLDER: &str = "Código";
pub const MATCHES: &str = "Coincide";
pub const DOES_NOT_MATCH: &str = "No coincide";
pub const ACCEPT: &str = "Aceptar";
pub const CANCEL: &str = "Cancelar";

/// The title and the detail the error state shows for `error`.
pub fn network_failure(error: &NetworkError) -> (String, String) {
    match error {
        NetworkError::Unavailable => (
            "La red no está disponible".to_owned(),
            "NetworkManager no responde en el bus del sistema.".to_owned(),
        ),
        other => ("No se pudo leer la red".to_owned(), other.message_es()),
    }
}

// The Wi-Fi password dialog.

pub const PASSWORD_PLACEHOLDER: &str = "Contraseña";
pub const PASSWORD_HINT: &str = "Entre 8 y 63 bytes (la ñ y las tildes cuentan 2)";

/// The dialog's title.
pub fn password_title(name: &str) -> String {
    format!("Contraseña de «{name}»")
}
