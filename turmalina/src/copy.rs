// language-contract: product-copy
//! The words a person reads in Turmalina: the one file of product copy
//! (Spanish). Every other file is English.

use turmalina_core::{Brightness, CellName, EqPreset, NoiseMode, PinchAction, Resistance};

/// The application's name, in the window's title.
pub const APP_NAME: &str = "Turmalina";

/// The side list's two labels and its foot row.
pub const CONNECTED: &str = "CONECTADOS";
pub const OFFLINE: &str = "SIN CONEXIÓN";
pub const ADD_DEVICE: &str = "Añadir dispositivo";

/// Opens Cuprita, where Bluetooth is paired.
pub const OPEN_BLUETOOTH: &str = "Abrir Bluetooth en Cuprita";

/// The states a device's head shows on its first line.
pub const STATE_CONNECTED: &str = "Conectado";
pub const STATE_EARBUDS: &str = "Conectados";
pub const STATE_OFFLINE: &str = "Sin conexión";
pub const LOW_BATTERY: &str = "Batería baja";

/// The head's first line for a single battery cell at `percent`.
pub fn battery_line(percent: u8) -> String {
    format!("Batería al {percent} %")
}

/// A battery's value, as the side list and the bar show it.
pub fn percent(percent: u8) -> String {
    format!("{percent} %")
}

/// The short name of a battery cell of a device that has several.
pub const fn cell_name(name: CellName) -> &'static str {
    match name {
        CellName::Main => "Batería",
        CellName::Left => "Izq.",
        CellName::Right => "Der.",
        CellName::Case => "Estuche",
    }
}

/// How a device is connected, for the head's second line.
pub fn via_receiver(name: &str) -> String {
    format!("Receptor {name}")
}
pub const VIA_USB: &str = "USB";
pub const VIA_BLUETOOTH: &str = "Bluetooth";

/// The slot the device is on, after the connection.
pub fn host_of(current: usize, total: usize) -> String {
    format!("equipo {current} de {total}")
}

/// The firmware of earbuds, after the connection.
pub fn firmware(version: &str) -> String {
    format!("firmware {version}")
}

/// What an offline device's head says it last saw.
pub fn last_seen(via: &str) -> String {
    format!("Visto por última vez por {via} · los cambios se aplican al conectarlo")
}

/// The page of a device Turmalina has no controls for (board 7).
pub const NO_DRIVER_TITLE: &str = "Turmalina aún no tiene controles para este dispositivo";
pub const NO_DRIVER_DETAIL: &str = "Se muestra lo que el sistema sabe de él";
pub const FACT_MAKER: &str = "Fabricante";
pub const FACT_CONNECTION: &str = "Conexión";
pub const FACT_IDENTIFIER: &str = "Identificador";

/// The window with no device at all (board 8D).
pub const SECTION: &str = "Dispositivos";
pub const EMPTY_TITLE: &str = "No hay dispositivos";
pub const EMPTY_DETAIL: &str =
    "Conecta un periférico por USB o Bluetooth, o añade uno al receptor Bolt.";

/// The window while the daemon does not answer.
pub const SERVICE_DOWN: &str = "Servicio no disponible";
/// What the unavailable page says under its title.
pub const SERVICE_DOWN_DETAIL: &str = "Turmalina no puede hablar con su servicio.";

/// The notice when Cuprita could not be opened.
pub const CUPRITA_FAILED: &str = "No se pudo abrir Cuprita";

/// The section labels of the capability plates.
pub const GROUP_BUTTONS: &str = "BOTONES";
pub const GROUP_POINTER: &str = "PUNTERO";
pub const GROUP_WHEEL: &str = "RUEDA";
pub const GROUP_THUMB_WHEEL: &str = "RUEDA LATERAL";
pub const GROUP_BACKLIGHT: &str = "RETROILUMINACIÓN";
pub const GROUP_TOP_ROW: &str = "FILA SUPERIOR";
pub const GROUP_HOSTS: &str = "EQUIPOS";
pub const GROUP_NOISE: &str = "CONTROL DE RUIDO";
pub const GROUP_SOUND: &str = "SONIDO";
pub const GROUP_EAR_GESTURES: &str = "GESTOS EN LOS AURICULARES";
pub const GROUP_OTHER: &str = "OTROS";
pub const GROUP_GAMES: &str = "JUEGOS";
pub const XBOX_MODE: &str = "Modo Xbox";
pub const XBOX_OFF: &str = "Los juegos ven un mando de Xbox 360";
pub const XBOX_ON: &str =
    "Activado · sin giroscopio, panel táctil ni gatillos adaptativos en los juegos";
pub const XBOX_PAUSED: &str = "En pausa: hay un juego de Steam abierto";
pub const XBOX_FAILED: &str =
    "No se puede crear el mando virtual. Revisa el permiso de /dev/uinput.";
pub const GROUP_LIGHT: &str = "LUZ";
pub const GROUP_TRIGGERS: &str = "GATILLOS";
pub const GROUP_VIBRATION: &str = "VIBRACIÓN";

/// A fact the system does not know.
pub const UNKNOWN: &str = "—";

/// The tabs of a mouse's page.
pub const TAB_BUTTONS: &str = "Botones";
pub const TAB_POINTER: &str = "Puntero y ruedas";

/// The profile selector and its menu.
pub const ALL_APPS: &str = "Todas las aplicaciones";
pub const NEW_PROFILE: &str = "Nuevo perfil para una aplicación…";
pub const NO_OPEN_APPS: &str = "No hay otras aplicaciones abiertas";
pub fn remove_profile(app: &str) -> String {
    format!("Quitar el perfil de {app}")
}
pub fn remove_profile_title(app: &str) -> String {
    format!("¿Quitar el perfil de {app}?")
}
pub const REMOVE_PROFILE_BODY: &str = "Sus ajustes se borran y no se pueden recuperar.";
pub const REMOVE: &str = "Quitar";

/// A profile row that follows the base, and one that is its own.
pub const AS_IN_ALL: &str = "Como en todas";
pub const OWN: &str = "Propio";
pub const BACK_TO_ALL: &str = "Volver a como en todas";

/// The name of a control by its id; `None` leaves the daemon's name.
pub const fn control_name(id: u16) -> Option<&'static str> {
    match id {
        0x52 => Some("Botón central"),
        0x53 => Some("Atrás"),
        0x56 => Some("Adelante"),
        0xc3 => Some("Botón de gestos"),
        0xc4 => Some("Botón de modo de rueda"),
        _ => None,
    }
}

/// What a control does while the device keeps its own meaning for it.
pub const fn natural_action(id: u16) -> &'static str {
    match id {
        0x52 => "Clic central",
        0x53 => "Atrás",
        0x56 => "Adelante",
        _ => "Predeterminada",
    }
}

pub const GESTURE_HINT: &str = "Mantén pulsado y mueve el ratón";
pub const GESTURES: &str = "Gestos";
/// The five gestures, in the order of the nested rows.
pub const GESTURE_PRESS: &str = "Pulsar";
pub const GESTURE_UP: &str = "Mover arriba";
pub const GESTURE_DOWN: &str = "Mover abajo";
pub const GESTURE_LEFT: &str = "Mover a la izquierda";
pub const GESTURE_RIGHT: &str = "Mover a la derecha";

/// The action menu.
pub const OVERVIEW: &str = "Vista general";
pub const SUB_WORKSPACE: &str = "Espacio de trabajo";
pub const SUB_WINDOW: &str = "Ventana";
pub const SUB_MEDIA: &str = "Multimedia";
pub const POINTER_SPEED_CYCLE: &str = "Velocidad del puntero";
pub const WHEEL_MODE: &str = "Cambiar modo de rueda";
pub const SUB_HOLD: &str = "Mantener una tecla";
/// The nested row under a button with an action of its own.
pub const DOUBLE_PRESS: &str = "Dos pulsaciones rápidas";
pub const KEY_OR_SHORTCUT: &str = "Tecla o atajo…";
pub const RUN_COMMAND: &str = "Ejecutar orden…";
pub const NOTHING: &str = "Nada";
pub const WORKSPACE_UP: &str = "Espacio de trabajo anterior";
pub const WORKSPACE_DOWN: &str = "Espacio de trabajo siguiente";
pub const COLUMN_LEFT: &str = "Columna de la izquierda";
pub const COLUMN_RIGHT: &str = "Columna de la derecha";
pub const MOVE_COLUMN_LEFT: &str = "Mover columna a la izquierda";
pub const MOVE_COLUMN_RIGHT: &str = "Mover columna a la derecha";
pub const CLOSE_WINDOW: &str = "Cerrar ventana";
pub const MAXIMIZE_COLUMN: &str = "Maximizar columna";
pub const FULLSCREEN: &str = "Pantalla completa";
pub const PLAY_PAUSE: &str = "Reproducir o pausar";
pub const NEXT_TRACK: &str = "Siguiente";
pub const PREVIOUS_TRACK: &str = "Anterior";
pub const MUTE: &str = "Silenciar";
pub const VOLUME_UP: &str = "Volumen +";
pub const VOLUME_DOWN: &str = "Volumen −";
pub const BUTTON_MIDDLE: &str = "Clic central";
pub const BUTTON_BACK: &str = "Atrás";
pub const BUTTON_FORWARD: &str = "Adelante";
pub fn open_app(id: &str) -> String {
    format!("Abrir {id}")
}

/// The dialogs of "Tecla o atajo…" and "Ejecutar orden…".
pub const CHORD_TITLE: &str = "Tecla o atajo";
pub const CHORD_DETAIL: &str = "Pulsa la tecla o el atajo que quieres usar";
pub const CHORD_WAITING: &str = "Pulsa una tecla…";
pub const CHORD_UNKNOWN_KEY: &str = "Esa tecla no se puede usar en un atajo";
pub const COMMAND_TITLE: &str = "Ejecutar orden";
pub const COMMAND_DETAIL: &str = "Se ejecuta tal cual, sin shell: sin comodines ni variables";
pub const COMMAND_PLACEHOLDER: &str = "Programa y argumentos";
pub const COMMAND_EMPTY: &str = "Escribe un programa";
pub const COMMAND_TOO_MANY: &str = "Demasiados argumentos";
pub const COMMAND_TOO_LONG: &str = "La orden es demasiado larga";
pub const CANCEL: &str = "Cancelar";
pub const ACCEPT: &str = "Aceptar";

/// The name of a key in a chord.
pub fn key_name(key: turmalina_core::KeyName) -> String {
    use turmalina_core::KeyName as K;
    match key {
        K::CtrlLeft | K::CtrlRight => "Ctrl".to_owned(),
        K::ShiftLeft | K::ShiftRight => "Mayús".to_owned(),
        K::AltLeft => "Alt".to_owned(),
        K::AltRight => "Alt Gr".to_owned(),
        K::SuperLeft | K::SuperRight => "Súper".to_owned(),
        K::Up => "Arriba".to_owned(),
        K::Down => "Abajo".to_owned(),
        K::Left => "Izquierda".to_owned(),
        K::Right => "Derecha".to_owned(),
        K::Enter => "Intro".to_owned(),
        K::Tab => "Tab".to_owned(),
        K::Space => "Espacio".to_owned(),
        K::Escape => "Esc".to_owned(),
        K::Backspace => "Retroceso".to_owned(),
        K::Delete => "Supr".to_owned(),
        K::Insert => "Ins".to_owned(),
        K::Home => "Inicio".to_owned(),
        K::End => "Fin".to_owned(),
        K::PageUp => "Re Pág".to_owned(),
        K::PageDown => "Av Pág".to_owned(),
        K::PlayPause => PLAY_PAUSE.to_owned(),
        K::NextTrack => NEXT_TRACK.to_owned(),
        K::PreviousTrack => PREVIOUS_TRACK.to_owned(),
        K::Mute => MUTE.to_owned(),
        K::VolumeDown => VOLUME_DOWN.to_owned(),
        K::VolumeUp => VOLUME_UP.to_owned(),
        other => other.name().to_uppercase(),
    }
}

/// The pointer and wheel plates.
pub const POINTER_SPEED: &str = "Velocidad";
pub fn pointer_speed_range(min: u16, max: u16) -> String {
    format!("De {min} a {max} ppp")
}
pub fn dpi(value: u16) -> String {
    format!("{value} ppp")
}
pub const FREE_SPIN_AUTO: &str = "Cambio automático a giro libre";
pub const FREE_SPIN_AUTO_DETAIL: &str = "La rueda se suelta sola al girarla rápido";
pub const FREE_SPIN_THRESHOLD: &str = "Umbral del cambio";
pub const SMOOTH_SCROLL: &str = "Desplazamiento suave";
pub const SMOOTH_SCROLL_DETAIL: &str = "Usa la alta resolución de la rueda";
pub const NATURAL_SCROLL: &str = "Sentido natural";
pub const NATURAL_SCROLL_DETAIL: &str = "El contenido sigue al dedo";
pub const THUMB_ACTION: &str = "Acción";
pub const THUMB_SPEED: &str = "Velocidad";
pub const THUMB_INVERT: &str = "Invertir sentido";
pub const THUMB_SCROLL_HORIZONTAL: &str = "Desplazar en horizontal";
/// The thumb wheel's speed, 1..=5.
pub const fn thumb_speed(level: u8) -> &'static str {
    match level {
        0 | 1 => "Muy baja",
        2 => "Baja",
        3 => "Media",
        4 => "Alta",
        _ => "Muy alta",
    }
}

/// The notice when the device or the daemon refused a change.
pub const SET_FAILED: &str = "No se pudo aplicar el cambio";

/// The keyboard's plates (board 4).
pub const BACKLIGHT_ON: &str = "Encendida";
pub const BACKLIGHT_AUTO: &str = "Brillo automático";
pub const BACKLIGHT_AUTO_DETAIL: &str = "Según la luz de la habitación";
pub const BACKLIGHT_LEVEL: &str = "Brillo";
pub fn backlight_level(level: u8, levels: u8) -> String {
    format!("{} de {levels}", u16::from(level) + 1)
}
pub const BACKLIGHT_TIMEOUT: &str = "Apagar sin uso";
pub fn after_seconds(seconds: u16) -> String {
    format!("Tras {seconds} s")
}
pub const FN_INVERSION: &str = "F1–F12 sin pulsar Fn";
pub const FN_INVERSION_DETAIL: &str = "Las funciones de abajo pasan a pedir Fn";
/// The name of the top row's key at `index` (0-based) on the preview's
/// keyboard; the daemon's own name is used past them.
pub const fn top_key_name(index: usize) -> Option<&'static str> {
    Some(match index {
        0 => "Brillo −",
        1 => "Brillo +",
        2 => "Luz de teclas −",
        3 => "Luz de teclas +",
        4 => "Dictado",
        5 => "Emojis",
        6 => "Captura",
        7 => "Silenciar micrófono",
        8 => "Anterior",
        9 => "Reproducir",
        10 => "Siguiente",
        11 => "Silenciar",
        12 => "Volumen −",
        13 => "Volumen +",
        14 => "Calculadora",
        15 => "Buscar",
        16 => "Bloquear",
        _ => return None,
    })
}
pub fn top_key_detail(number: usize) -> String {
    format!("Tecla {number} de la fila superior")
}
pub const IN_USE: &str = "En uso";
pub const CHANGE_HOST: &str = "Cambiar";
pub fn host_title(number: usize, name: &str) -> String {
    format!("{number} \u{b7} {name}")
}
pub const HOST_THIS: &str = "Este equipo";
pub const HOST_FREE: &str = "Libre";
pub const HOST_PAIRED: &str = "Equipo emparejado";
/// How a host slot is reached, from the daemon's bus word.
pub fn host_bus(bus: &str) -> String {
    match bus {
        "bolt" => via_receiver("Bolt"),
        "bluetooth" => VIA_BLUETOOTH.to_owned(),
        other => other.to_owned(),
    }
}

/// The earbuds' plates (board 5).
pub const fn noise_mode(mode: NoiseMode) -> &'static str {
    match mode {
        NoiseMode::Off => "Apagado",
        NoiseMode::Ambient => "Sonido ambiente",
        NoiseMode::Adaptive => "Adaptativo",
        NoiseMode::Anc => "Cancelación",
    }
}
pub const AMBIENT_LEVEL: &str = "Nivel de sonido ambiente";
/// The ambient level `level` of `max`, in thirds.
pub const fn ambient_name(level: u8, max: u8) -> &'static str {
    let (steps, max) = (level as u16 * 3, max as u16);
    if steps <= max {
        "Bajo"
    } else if steps <= max * 2 {
        "Medio"
    } else {
        "Alto"
    }
}
pub const CONVERSATION: &str = "Detectar conversación";
pub const CONVERSATION_DETAIL: &str = "Baja el volumen y deja pasar la voz al hablar";
pub const EQUALISER: &str = "Ecualizador";
pub const fn eq_preset(preset: EqPreset) -> &'static str {
    match preset {
        EqPreset::Normal => "Equilibrado",
        EqPreset::BassBoost => "Graves reforzados",
        EqPreset::Soft => "Suave",
        EqPreset::Dynamic => "Dinámico",
        EqPreset::Clear => "Claro",
        EqPreset::TrebleBoost => "Agudos reforzados",
    }
}
pub const PINCH_LEFT: &str = "Pellizco largo izquierdo";
pub const PINCH_RIGHT: &str = "Pellizco largo derecho";
pub const fn pinch(action: PinchAction) -> &'static str {
    match action {
        PinchAction::NoiseControl => "Control de ruido",
        PinchAction::Assistant => "Asistente",
        PinchAction::Volume => "Volumen",
        PinchAction::Spotify => "Spotify",
    }
}
pub const VOLUME_SWIPE: &str = "Deslizar para el volumen";
pub const WEAR_PAUSE: &str = "Pausar al quitarlos";
pub const FIND: &str = "Buscar mis auriculares";
pub const FIND_DETAIL: &str = "Hace sonar los dos auriculares";
pub const FIND_START: &str = "Hacer sonar";
pub const FIND_STOP: &str = "Parar";

/// The gamepad's plates (board 6).
pub const LIGHT_COLOUR: &str = "Color";
pub const LIGHT_BRIGHTNESS: &str = "Brillo";
pub const fn brightness(level: Brightness) -> &'static str {
    match level {
        Brightness::Dim => "Bajo",
        Brightness::Medium => "Medio",
        Brightness::Bright => "Alto",
    }
}
pub const PLAYER_NUMBER: &str = "Número de jugador";
pub const PLAYER_OFF: &str = "Apagado";
pub const MIC_LIGHT: &str = "Luz del micrófono";
pub const TRIGGER_RESISTANCE: &str = "Resistencia";
pub const TRIGGER_DETAIL: &str = "Los juegos ponen la suya mientras están abiertos";
pub const fn resistance(preset: Resistance) -> &'static str {
    match preset {
        Resistance::None => "Ninguna",
        Resistance::Soft => "Suave",
        Resistance::Medium => "Media",
        Resistance::Strong => "Fuerte",
    }
}
pub const VIBRATION_STRENGTH: &str = "Intensidad";
/// A vibration strength in percent, in thirds.
pub const fn strength_name(percent: u8) -> &'static str {
    match percent {
        0 => "Apagada",
        1..=33 => "Baja",
        34..=66 => "Media",
        _ => "Alta",
    }
}
pub const VIBRATION_TEST: &str = "Probar";
pub const VIBRATE: &str = "Vibrar";
/// The head's note while another program holds the gamepad.
pub const BUSY_ELSEWHERE: &str = "En uso por otro programa";

/// Board 8B: another program holds the buttons.
pub const SOLAAR_TITLE: &str = "Solaar está abierto";
pub const SOLAAR_DETAIL: &str = "Ciérralo para que Turmalina pueda capturar los botones. La batería y los ajustes se siguen viendo.";
pub const RECHECK: &str = "Volver a comprobar";

/// The colour dialog.
pub const COLOUR_TITLE: &str = "Otro color";
pub const COLOUR_HUE: &str = "Tono";
pub const COLOUR_HEX_PLACEHOLDER: &str = "#rrggbb";
// style: allow help text with an example colour
pub const COLOUR_HEX_BAD: &str = "Escribe un color como #3e91ff";

/// Board 8C: adding a device to the Bolt receiver.
pub const PAIR_TITLE: &str = "Añadir al receptor Bolt";
pub const PAIR_DETAIL: &str =
    "Enciende el dispositivo y mantén pulsado su botón de emparejar hasta que la luz parpadee rápido.";
pub const PAIR_SEARCHING: &str = "Buscando dispositivos…";
pub const PAIR_IS_BLUETOOTH: &str = "¿Es Bluetooth?";
pub const PAIR_VIA_CUPRITA: &str = "Se empareja desde Cuprita";
pub const OPEN_CUPRITA: &str = "Abrir Cuprita";
pub const PAIR_FOUND: &str = "Elige el dispositivo que quieres añadir";
pub const PAIR_DIGITS: &str = "Escribe estos números en el dispositivo nuevo y pulsa Intro";
pub const PAIR_CLICKS: &str = "Pulsa estos botones del ratón nuevo, en este orden";
pub const SIDE_LEFT: &str = "Izq.";
pub const SIDE_RIGHT: &str = "Der.";
pub fn pair_done(slot: u8) -> String {
    format!("Añadido en el equipo {slot}")
}
pub const PAIR_FAILED: &str = "No se pudo añadir el dispositivo";
pub const RETRY: &str = "Reintentar";
pub const DONE: &str = "Listo";
pub const CLOSE: &str = "Cerrar";
