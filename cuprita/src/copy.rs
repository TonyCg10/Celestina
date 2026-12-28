// language-contract: product-copy
//! The words a person reads in Cuprita's window: the one file of product copy
//! (Spanish). Every other file is English; sections add their own copy here
//! in their units.

use cuprita_core::{
    error::{AudioError, BluetoothError, NetworkError},
    model::{NetworkState, Security},
};

use crate::{
    appearance::{wallpaper::FolderError, Failure},
    material::{self, Group, Knob, Unit},
    section::Section,
};

/// The application's name, in the window's title and the top bar.
pub const APP_NAME: &str = "Cuprita";

/// A section's title: the side list, the top bar and the page's marker.
pub const fn section_title(section: Section) -> &'static str {
    match section {
        Section::Network => "Red",
        Section::Bluetooth => "Bluetooth",
        Section::Audio => "Audio",
        Section::Appearance => "Apariencia",
        Section::Material => "Material",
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
pub const FORGET_DEVICE_BODY: &str = "Habrá que emparejarlo de nuevo.";
pub const FORGET_NETWORK_BODY: &str = "Habrá que volver a escribir su contraseña.";

/// The question before forgetting a device or a saved network.
pub fn forget_title(name: &str) -> String {
    format!("¿Olvidar {name}?")
}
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

// The Apariencia section (R5).

pub const WALLPAPER: &str = "Fondo de pantalla";
pub const TEXT_AND_MOTION: &str = "Texto y movimiento";
pub const SHAPE_AND_SPACE: &str = "Forma y espacio";
pub const DENSITY: &str = "Densidad";
/// The densities, in the order of `Density`.
pub const DENSITY_OPTIONS: [&str; 3] = ["Compacta", "Normal", "Amplia"];
pub const ROUNDNESS: &str = "Redondez";
/// The roundnesses, in the order of `Roundness`.
pub const ROUNDNESS_OPTIONS: [&str; 3] = ["Recta", "Suave", "Actual"];
const COMPOSITOR_UNWRITTEN: &str =
    "No se pudo escribir la configuración del compositor en ~/.config/niri";
pub const APPEARANCE: &str = "Apariencia";
pub const READING_APPEARANCE: &str = "Leyendo la apariencia…";
pub const FIT: &str = "Ajuste";
/// The four ways a picture is laid onto an output, in the order of
/// `shell_file::Mode`: fill, fit, stretch, center.
pub const FIT_OPTIONS: [&str; 4] = ["Rellenar", "Ajustar", "Estirar", "Centrar"];
pub const FOLDER: &str = "Carpeta";
pub const FOLDER_PLACEHOLDER: &str = "/ruta/de/tu/carpeta";
pub const TEXT_SIZE: &str = "Tamaño del texto";
/// The four text sizes, in the order of `TextScale`.
pub const TEXT_SIZE_OPTIONS: [&str; 4] = ["Compacto", "Normal", "Grande", "Muy grande"];
pub const REDUCE_MOTION: &str = "Reducir el movimiento";
pub const ANIMATION_SPEED: &str = "Velocidad de animación";
/// The speeds, in the order of `AnimationSpeed`.
pub const ANIMATION_SPEED_OPTIONS: [&str; 4] = ["Instantánea", "Rápida", "Normal", "Lenta"];
pub const PRESS_RECOIL: &str = "Hundimiento al pulsar";
pub const BOUNCE: &str = "Rebote";
/// The strengths, in the order of `Feel`.
pub const FEEL_OPTIONS: [&str; 4] = ["Ninguno", "Suave", "Normal", "Marcado"];
pub const CONTENT_CHANGE: &str = "Cambio de contenido";
/// The ways content replaces content, in the order of `ContentChange`.
pub const CONTENT_CHANGE_OPTIONS: [&str; 2] = ["Fundido", "Al instante"];
pub const SCROLLING: &str = "Al desplazar";
pub const SCROLL_EDGE: &str = "Borde del contenido";
/// The edges of a scrolled body, in the order of `ScrollEdgeMode`.
pub const SCROLL_EDGE_OPTIONS: [&str; 4] = ["Corte", "Fundido", "Sombra", "Desenfoque"];
pub const SCROLL_EDGE_HEIGHT: &str = "Altura del borde";
pub const SCROLL_SHADE: &str = "Intensidad de la sombra";
pub const MOTION_FORCED: &str = "Forzado por el entorno";
pub const EMPTY_FOLDER: &str = "La carpeta no tiene imágenes";
pub const NO_FOLDER: &str = "Escribe la ruta de una carpeta con imágenes";
pub const FOLDER_UNREADABLE: &str = "No se puede leer la carpeta";
pub const NO_OUTPUTS: &str = "No se detectan las pantallas";
/// The top bar's words after the title when the section cannot work.
pub const APPEARANCE_UNAVAILABLE_STATUS: &str = "No disponible";

/// The line under the grid when the folder holds more pictures than it offers.
pub fn first_pictures(shown: usize) -> String {
    format!("Se muestran las primeras {shown} imágenes")
}

/// What is wrong with a typed folder path.
pub fn folder_error(error: FolderError) -> &'static str {
    match error {
        FolderError::Empty => "Escribe la ruta de la carpeta",
        FolderError::NotAbsolute => "La ruta debe empezar por /",
        FolderError::TooLong => "La ruta es demasiado larga",
        FolderError::BadCharacter => "La ruta tiene caracteres no válidos",
    }
}

/// What a failure of the section says in a notice, in the card that cannot
/// work and in the title of the page's error state.
pub fn appearance_failure(failure: &Failure) -> &'static str {
    match failure {
        Failure::AppearanceWrite => "No se pudo guardar la apariencia",
        Failure::Compositor => COMPOSITOR_UNWRITTEN,
        Failure::AppearanceUnreadable => "El archivo de apariencia está dañado, así que no se toca",
        Failure::ShellUnreadable => {
            "La configuración del shell no se puede leer, así que no se toca"
        }
        Failure::ShellBusy => "El shell está guardando su configuración; inténtalo otra vez",
        Failure::ShellTooLarge => "La configuración del shell sería demasiado grande",
        Failure::ShellWrite => "No se pudo guardar la configuración del shell",
        Failure::FolderUnreadable => FOLDER_UNREADABLE,
        Failure::PictureUnreadable => "No se puede leer la imagen",
        Failure::OutputsUnavailable => NO_OUTPUTS,
        Failure::Busy => "Cuprita está ocupada; inténtalo de nuevo",
        Failure::Worker => "Cuprita no pudo seguir con esta tarea",
    }
}

/// The title and the detail the page's error state shows.
pub fn appearance_page_failure(failure: &Failure) -> (&'static str, &'static str) {
    ("No se pudo leer la apariencia", appearance_failure(failure))
}

// The Material section.

pub const READING_MATERIAL: &str = "Leyendo el material…";
pub const RESET_ALL: &str = "Restablecer todo";
pub const WEIGHT_OPTIONS: [&str; 3] = ["400", "500", "600"];
pub const LIQUID_TITLE: &str = "LÍQUIDO";
pub const LIQUID_TARGET: &str = "Ajustar el de";
pub const TARGET_OPTIONS: [&str; 2] = ["Ventanas", "Shell"];
pub const LIQUID_NOTE: &str = "Vidrio, refracción y contraste se guardan por separado para las ventanas de las apps y para el shell (barra, isla, menús, avisos). Placas, letra, formas y colores son comunes.";
pub const BLUR: &str = "Desenfoque";
pub const BLUR_OPTIONS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "Opaco"];
pub const MATERIAL_UNAVAILABLE_STATUS: &str = "No disponible";

/// The card's title.
pub const fn group_title(group: Group) -> &'static str {
    match group {
        Group::Glass => "VIDRIO",
        Group::Refraction => "REFRACCIÓN",
        Group::Contrast => "CONTRASTE",
        Group::Plates => "PLACAS",
        Group::Text => "LETRA",
        Group::Colors => "COLORES",
    }
}

/// The note under a card, if it has one.
pub const fn group_note(group: Group) -> Option<&'static str> {
    match group {
        Group::Refraction => Some(
            "Cuánto desvía: hasta dónde llega hacia dentro la imagen del fondo en el borde. 0 la quita.",
        ),
        Group::Contrast => Some(
            "El techo no sube de 0,42: por encima, el texto bajaría de 4,5:1 sobre un fondo blanco.",
        ),
        _ => None,
    }
}

/// A slider's name.
pub const fn knob_title(knob: Knob) -> &'static str {
    match knob {
        Knob::PlateBlur => "Desenfoque",
        Knob::Saturation | Knob::PlateSaturation => "Saturación",
        Knob::Brightness | Knob::PlateBrightness => "Brillo",
        Knob::Rim => "Filo de luz",
        Knob::Reach => "Cuánto desvía",
        Knob::Band => "Ancho del borde que refracta",
        Knob::Thin => "En barras finas",
        Knob::KneeStart => "Empieza en",
        Knob::KneeCeiling => "Techo",
        Knob::Ink => "Tinta detrás",
        Knob::Hover => "Puntero encima",
    }
}

pub const KNEE: &str = "Curva local";
pub const WEIGHT: &str = "Peso";
pub const ACCENT: &str = "Acento";
pub const DANGER_GLYPH: &str = "Borrar: rojo solo en el icono";

/// A slider's value as the person reads it (decimal comma, sign after a space).
pub fn knob_value(unit: Unit, value: f32) -> String {
    let comma = |text: String| text.replace('.', ",");
    match unit {
        Unit::Px => format!("{value:.0} px"),
        Unit::Percent => format!("{value:.0} %"),
        Unit::Times => comma(format!("×{value:.2}")),
        Unit::Plain => comma(format!("{value:.2}")),
    }
}

/// What a failure of the section says in a notice and in the error state.
pub fn material_failure(failure: &material::Failure) -> &'static str {
    match failure {
        material::Failure::Write => "No se pudo guardar el material",
        material::Failure::Unreadable => "El archivo de apariencia está dañado, así que no se toca",
        material::Failure::Compositor => COMPOSITOR_UNWRITTEN,
        material::Failure::Busy => "Cuprita está ocupada; inténtalo de nuevo",
        material::Failure::Worker => "Cuprita no pudo seguir con esta tarea",
    }
}

/// The title and the detail the page's error state shows.
pub fn material_page_failure(failure: &material::Failure) -> (&'static str, &'static str) {
    ("No se pudo leer el material", material_failure(failure))
}

/// The names icon controls show in their label popup, with the reason each
/// gives while it is off.
pub mod labels {
    /// The Wi-Fi switch while Wi-Fi is on.
    pub const WIFI_OFF: &str = "Apagar Wi-Fi";
    /// The Wi-Fi switch while Wi-Fi is off.
    pub const WIFI_ON: &str = "Encender Wi-Fi";
    /// Why the Wi-Fi switch is off: the airplane mode is on.
    pub const WIFI_AIRPLANE: &str = "modo avión activado";
    /// A network row's connect control.
    pub const CONNECT: &str = "Conectar";
    /// A connected network row's, or device's, disconnect control.
    pub const DISCONNECT: &str = "Desconectar";
    /// Why a WEP network cannot be joined.
    pub const WEP_UNSUPPORTED: &str = "red WEP, no admitida";
    /// A known Wi-Fi network's forget control.
    pub const FORGET_NETWORK: &str = "Olvidar la red";
    /// The Bluetooth switch while the adapter is on.
    pub const BLUETOOTH_OFF: &str = "Apagar Bluetooth";
    /// The Bluetooth switch while the adapter is off.
    pub const BLUETOOTH_ON: &str = "Encender Bluetooth";
    /// A device's pairing control.
    pub const PAIR: &str = "Emparejar";
    /// Why a device's control is off: an operation is running.
    pub const WAIT_FOR_IT: &str = "espera a que termine";
    /// A paired device's menu control.
    pub const MORE_OPTIONS: &str = "Más opciones";
    /// A card's reset control.
    pub const RESET: &str = "Restablecer";
}
