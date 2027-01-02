// language-contract: product-copy
//! The words a person reads in Cuprita's window: the one file of product copy
//! (Spanish). Every other file is English; sections add their own copy here
//! in their units.

use cuprita_core::{
    boot::{
        Copy, Error as BootError, Failure as BootFailure, Fallback, Problem, Running, Snapshot,
    },
    error::{AudioError, BluetoothError, NetworkError},
    model::{NetworkState, Security},
};

use crate::{
    appearance::{wallpaper::FolderError, Failure},
    boot::{worker::Command as BootCommand, Done},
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
        Section::Boot => "Arranque",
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
pub const WALLPAPER_BRIGHTNESS: &str = "Brillo del fondo";
pub const SCREEN: &str = "Pantalla";
pub const CORNER_CURVE: &str = "Curva de las esquinas";
pub const CORNERS_STRAIGHT: &str = "Rectas";
pub const CORNERS_FULLSCREEN: &str = "También a pantalla completa";
pub const CORNERS_FULLSCREEN_DETAIL: &str = "Juegos y vídeos";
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
        Group::Halo => "FONDO DE LOS MENÚS",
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
        Group::Halo => Some(
            "Lo que rodea a los menús del shell. Con la sombra y el desenfoque a 0 no se dibuja nada.",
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
        Knob::PlateBlur | Knob::HaloBlur => "Desenfoque",
        Knob::HaloShadow => "Sombra",
        Knob::HaloReach => "Hasta dónde llega",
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

// The Arranque section (CEL-I-077).

pub const BOOT_FALLBACK: &str = "Respaldo del arranque";
pub const BOOT_CURRENT: &str = "Copia actual";
pub const BOOT_PREVIOUS: &str = "Copia anterior (respaldo)";
pub const BOOT_OLD: &str = "Copias antiguas";
pub const BOOT_READING: &str = "Leyendo las copias…";
pub const BOOT_READING_STATUS: &str = "Leyendo…";
pub const BOOT_UNAVAILABLE_STATUS: &str = "No disponible";
pub const BOOT_UNAVAILABLE: &str = "No se pudieron leer las copias";
pub const BOOT_UNAVAILABLE_DETAIL: &str = "La tarea que las lee terminó";
pub const BOOT_ENTRY: &str = "Entrada «Niri (rescate)» en el greeter";
pub const BOOT_HOOK: &str = "Hook de pacman para libdisplay-info";
pub const BOOT_INSTALLED: &str = "Instalado";
pub const BOOT_ENTRY_MISSING: &str =
    "Falta. Se instala con sudo (celestina/contrib/session/install.sh)";
pub const BOOT_HOOK_MISSING: &str =
    "Falta. Sin él, una actualización puede dejar tu niri sin arrancar";
pub const BOOT_LAST_FAILURE: &str = "Último fallo";
pub const BOOT_NO_FAILURE: &str = "Ninguno registrado";
pub const BOOT_FAILURE_UNREAD: &str = "No se pudo leer el registro";
pub const BOOT_PINNED_BROKEN: &str = "La copia fijada no arranca";
pub const BOOT_PINNED_BROKEN_DETAIL: &str = "Vuelve a automático o elige otra";
pub const BOOT_NO_CURRENT: &str = "No hay niri propio instalado.";
pub const BOOT_NO_PREVIOUS: &str =
    "Todavía no hay. Se crea cuando el niri actual aguanta 10 minutos.";
pub const BOOT_NO_OLD: &str = "No hay copias antiguas.";
pub const BOOT_SAVE: &str = "Guardar como anterior";
pub const BOOT_ALREADY_PREVIOUS: &str = "Ya es la anterior";
pub const BOOT_SAVE_VERB: &str = "Guardar";
pub const BOOT_SAVE_TITLE: &str = "¿Guardar la actual como anterior?";
pub const BOOT_USE: &str = "Usar de respaldo";
pub const BOOT_USE_TITLE: &str = "¿Usar esta copia de respaldo?";
pub const BOOT_DELETE: &str = "Borrar";
pub const BOOT_DELETE_TITLE: &str = "¿Borrar esta copia?";
pub const BOOT_PINNED: &str = "Fijada";
pub const BOOT_PINNED_DETAIL: &str = "Los arranques no la reemplazan";
pub const BOOT_UNPIN: &str = "Volver a automático";
pub const BOOT_AUTOMATIC: &str = "Automática";
pub const BOOT_AUTOMATIC_DETAIL: &str = "Se reemplaza cuando el niri actual aguanta 10 minutos";
pub const BOOT_PIN_IGNORED: &str = "El supervisor instalado no respeta la fijación";
pub const BOOT_PIN_IGNORED_DETAIL: &str = "Reinstálalo con celestina/contrib/session/install.sh";

const MONTHS: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

/// The year, month, day and `hh:mm` of `yyyy-mm-ddThh:mm`.
fn parts(stamp: &str) -> Option<(&str, &str, u8, &str)> {
    let month: usize = stamp.get(5..7)?.parse().ok()?;
    Some((
        stamp.get(0..4)?,
        MONTHS.get(month.checked_sub(1)?)?,
        stamp.get(8..10)?.parse().ok()?,
        stamp.get(11..16)?,
    ))
}

/// Day, month and time of a stamp, with the year when `year`.
pub fn boot_date(stamp: &str, year: bool) -> String {
    match parts(stamp) {
        Some((y, month, day, time)) if year => format!("{day} {month} {y}, {time}"),
        Some((_, month, day, time)) => format!("{day} {month}, {time}"),
        None => "fecha desconocida".to_owned(),
    }
}

/// The stamp as a moment inside a sentence, if it reads.
fn boot_moment(stamp: &str) -> Option<String> {
    let (_, month, day, time) = parts(stamp)?;
    Some(format!("{day} {month} a las {time}"))
}

pub fn boot_size(bytes: u64) -> String {
    format!("{} MiB", (bytes + 524_288) / 1_048_576)
}

/// `v26.04-516 · 7d255c4c` of `v26.04-516-g7d255c4c`.
fn boot_version(version: &str) -> String {
    match version.rsplit_once("-g") {
        Some((tag, commit)) => format!("{tag} · {commit}"),
        None => version.to_owned(),
    }
}

/// An old copy's name without its prefix and date.
pub fn boot_name(file: &str) -> String {
    let name = file.strip_prefix("niri.pre-").unwrap_or(file);
    match name.rsplit_once('-') {
        Some((head, date)) if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) => {
            head.to_owned()
        }
        _ => name.to_owned(),
    }
}

/// A copy's second line.
pub fn boot_copy(copy: &Copy, year: bool) -> String {
    let date = boot_date(&copy.modified, year);
    let size = boot_size(copy.size);
    let shared = if copy.shared && copy.name.starts_with("niri.pre-") {
        " · comparte el archivo"
    } else {
        ""
    };
    match &copy.version {
        Ok(version) => format!("{} · {date} · {size}{shared}", boot_version(version)),
        Err(Problem::MissingLibrary(library)) => {
            format!("{date} · {size}{shared} · No arranca: falta {library}")
        }
        Err(Problem::Other(_)) => format!("{date} · {size}{shared} · No arranca"),
    }
}

pub fn boot_total(count: usize, bytes: u64) -> String {
    let noun = if count == 1 { "copia" } else { "copias" };
    format!("{count} {noun} · {}", boot_size(bytes))
}

/// The state row's title and second line.
pub fn boot_state(fallback: &Fallback) -> (String, String) {
    let (title, detail) = match fallback {
        Fallback::NotInstalled => (
            "No instalado",
            "Se instala con celestina/contrib/session/install.sh".to_owned(),
        ),
        Fallback::Unknown => (
            "No se sabe si está activo",
            "niri.service no responde o no está en marcha".to_owned(),
        ),
        Fallback::NextLogin { since } => (
            "Instalado, entra en el próximo inicio",
            match boot_moment(since) {
                Some(at) => format!("Esta sesión empezó el {at}, antes de instalarlo"),
                None => "Esta sesión empezó antes de instalarlo".to_owned(),
            },
        ),
        Fallback::Active { since, running } => {
            let (title, what) = match running {
                Running::Current => ("Activo", "corre el niri actual"),
                Running::Replaced => ("Activo", "el niri actual cambió después"),
                Running::Previous => ("En uso: la copia anterior", "no corre el niri actual"),
                Running::Rescue => ("En uso: el niri de rescate", "no corre tu niri"),
            };
            let from = match boot_moment(since) {
                Some(at) => format!("Desde el inicio de sesión del {at}"),
                None => "Desde el inicio de sesión".to_owned(),
            };
            (title, format!("{from} · {what}"))
        }
    };
    (title.to_owned(), detail)
}

pub fn boot_failure(failure: &BootFailure) -> String {
    format!(
        "{} · salió con código {} a los {} s",
        boot_date(&failure.at, false),
        failure.code,
        failure.seconds
    )
}

/// An old copy as a dialog names it: two may share a name but not a date.
fn boot_named(copy: &Copy) -> String {
    let name = boot_name(&copy.name);
    if copy.modified.is_empty() {
        name
    } else {
        format!("{name} del {}", boot_date(&copy.modified, false))
    }
}

pub fn boot_delete_body(copy: &Copy) -> String {
    let name = boot_named(copy);
    if copy.shared {
        [
            format!("«{name}» comparte el archivo con otra copia: no libera espacio."),
            "No se puede deshacer.".to_owned(),
        ]
        .join(" ")
    } else {
        format!("«{name}», {}. No se puede deshacer.", boot_size(copy.size))
    }
}

pub fn boot_use_body(copy: &Copy) -> String {
    let version = copy
        .version
        .as_deref()
        .map(boot_version)
        .unwrap_or_default();
    let name = boot_named(copy);
    [
        format!("«{name}» ({version}) será la copia anterior."),
        "La de ahora se guarda entre las antiguas.".to_owned(),
        "Queda fijada hasta que vuelvas a automático.".to_owned(),
    ]
    .join(" ")
}

pub fn boot_save_body(snapshot: &Snapshot) -> String {
    let warning = match (&snapshot.fallback, &snapshot.current) {
        (Fallback::NextLogin { since }, Some(current)) if current.modified > *since => {
            "Este niri todavía no ha arrancado ninguna sesión. "
        }
        (
            Fallback::Active {
                running: Running::Replaced,
                ..
            },
            _,
        ) => "Este niri todavía no ha arrancado ninguna sesión. ",
        (
            Fallback::Active {
                running: Running::Previous | Running::Rescue,
                ..
            },
            _,
        ) => "Este niri no es el que está corriendo. ",
        _ => "",
    };
    format!("{warning}La copia anterior de ahora se guarda entre las antiguas. Queda fijada.")
}

pub fn boot_done(done: Done) -> String {
    match done {
        Done::Chosen => "Copia de respaldo cambiada".to_owned(),
        Done::Unpinned => "El respaldo vuelve a ser automático".to_owned(),
        Done::Deleted(Some(bytes)) => format!("Copia borrada · {} libres", boot_size(bytes)),
        Done::Deleted(None) => "Copia borrada".to_owned(),
    }
}

pub fn boot_refusal(command: &BootCommand, error: &BootError, denied: bool) -> String {
    match error {
        BootError::Name => "Esa copia ya no está".to_owned(),
        BootError::Broken => "Esa copia no arranca".to_owned(),
        BootError::Changed => "Esa copia cambió; revísala de nuevo".to_owned(),
        BootError::Io { .. } => {
            let what = match command {
                BootCommand::Delete(name, _) => format!("No se pudo borrar {name}"),
                BootCommand::Unpin => "No se pudo volver a automático".to_owned(),
                _ => "No se pudo cambiar el respaldo".to_owned(),
            };
            if denied {
                format!("{what}: permiso denegado")
            } else {
                what
            }
        }
    }
}
