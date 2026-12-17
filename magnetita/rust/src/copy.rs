// language-contract: product-copy
//! The words a person reads in Magnetita's window: the one file of product
//! copy (Spanish), from the Qt build's strings and the approved preview. Every
//! other file is English; the pages add their own copy here in their chunks.

use crate::section::Section;

/// The application's name, in the window's title and the top bar.
pub const APP_NAME: &str = "Magnetita";

/// The title of `section` in the side list and the top bar.
pub const fn section_title(section: Section) -> &'static str {
    match section {
        Section::Devices => "Dispositivos",
        Section::Messages => "Mensajes",
        Section::Settings => "Ajustes",
    }
}

/// The side list's foot line while no phone is connected.
pub const NONE_CONNECTED: &str = "Ningún dispositivo conectado";
/// The side list's foot line while the daemon does not answer.
pub const SERVICE_DOWN: &str = "Servicio no disponible";

/// The side list's foot line for `count` connected devices (`count` > 0).
pub fn connected_line(count: usize) -> String {
    if count == 1 {
        "1 dispositivo conectado".to_owned()
    } else {
        format!("{count} dispositivos conectados")
    }
}

/// What the scripted phone of `MAGNETITA_FAKE=1` shows.
pub mod fake {
    pub const PHONE: &str = "Pixel de Ana";
    pub const CALLER: &str = "Marta";
    pub const MEDIA_TITLE: &str = "Nocturno";
    pub const MEDIA_ARTIST: &str = "Orquesta del Sur";
    pub const MEDIA_ALBUM: &str = "Noches";
    pub const TABLET: &str = "Tableta";
    pub const CONNECTED: &str = "Conectado";
    pub const SEND_FAILED: &str = "No se pudo enviar foto.jpg";
    pub const HOME: &str = "Casa";
    pub const BANK: &str = "Banco";
    pub const DINNER: &str = "¿Llegas a la cena?";
    pub const BREAD: &str = "Compra pan, por favor";
    pub const CODE: &str = "Tu código es 123456";
    pub const REPLY: &str = "Sí, voy";
    pub const LOCK: &str = "Bloquear";
    pub const MUTE: &str = "Silenciar";
}

/// The words of the mirror window (`--mirror`).
pub mod mirror {
    /// The title's first word: the compositor's window rule matches it.
    pub const TITLE: &str = "Espejo";
    /// The picture's accessible name.
    pub const PICTURE: &str = "Pantalla del móvil";
    /// Shown while the phone's name is not known yet.
    pub const CONNECTING: &str = "Conectando con el móvil…";
    /// The decoder could not start.
    pub const NO_DECODER: &str = "No se pudo abrir el decodificador";

    /// The window's title for the phone `name`.
    pub fn title(name: Option<&str>) -> String {
        match name {
            Some(name) => format!("{TITLE} · {name}"),
            None => TITLE.to_owned(),
        }
    }

    /// The line over the picture until it shows, for the phone `name`.
    pub fn connecting(name: Option<&str>) -> String {
        match name {
            Some(name) => format!("Conectando con {name}…"),
            None => CONNECTING.to_owned(),
        }
    }
}

/// The words of Dispositivos, from the Qt build's `DevicesPage.qml` and its
/// components and the approved preview.
pub mod devices {
    pub const PAIR_PHONE: &str = "Vincular un teléfono";
    pub const NO_PHONE: &str = "Sin ningún teléfono. Vincula uno con su código.";
    pub const SERVICE_DOWN: &str = "El servicio Magnetita no está disponible.";

    pub const CALL_RINGING: &str = "Llamada entrante";
    pub const CALL_ANSWERED: &str = "En llamada";
    pub const CALL_MISSED: &str = "Llamada perdida";
    pub const MUTE: &str = "Silenciar";
    pub const ANSWER: &str = "Responder";
    pub const HANG_UP: &str = "Colgar";

    pub const CONNECTED: &str = "Conectado";
    pub const DISCONNECTED: &str = "Desconectado";
    pub const LOCAL_NETWORK: &str = "Red local";
    pub const KIND_PHONE: &str = "Teléfono";
    pub const KIND_TABLET: &str = "Tableta";
    pub const VERIFY: &str = "Verifica en ambos dispositivos · ";
    pub const OPEN_FILES: &str = "Abrir los archivos del móvil";
    pub const PAIR_DEVICE: &str = "Emparejar el móvil";
    pub const RING: &str = "Hacer sonar el móvil";
    pub const UNPAIR: &str = "Desvincular el móvil";
    pub const MIRROR: &str = "Reflejar la pantalla";
    pub const MIRROR_STOP: &str = "Detener el espejo";
    pub const MIRROR_SETTINGS: &str = "Ajustes del espejo";

    pub const SOUND: &str = "SONIDO";
    pub const SOUND_PHONE: &str = "En el móvil";
    pub const SOUND_PC: &str = "En el PC";
    pub const SCREEN_OFF: &str = "Apagar la pantalla del móvil";
    pub const MIRROR_OPEN: &str = "El espejo está abierto: los cambios se aplican la próxima vez.";

    pub const PAIRING_CODE: &str = "Código de vinculación";
    pub const PAIRING_CODE_PLACEHOLDER: &str = "000000";
    pub const PAIR: &str = "Vincular";

    pub const NOW_PLAYING: &str = "AHORA SUENA";
    pub const MEDIA_CONTROL: &str = "CONTROL MULTIMEDIA";
    pub const NOTHING_PLAYING: &str = "Nada reproduciéndose";
    pub const CONTROLS_AUDIO: &str = "Controla el audio del dispositivo";
    pub const LIVE: &str = "EN DIRECTO";
    pub const PREVIOUS: &str = "Anterior";
    pub const PLAY: &str = "Reproducir";
    pub const PAUSE: &str = "Pausar";
    pub const NEXT: &str = "Siguiente";

    pub const ACTIVITY: &str = "ACTIVIDAD";
    pub const TODAY: &str = "Hoy";
    pub const NO_ACTIVITY: &str = "Sin actividad todavía";
    pub const ACTIVITY_DOWN: &str = "Actividad no disponible";

    pub const PAIRING_EXPIRED: &str = "El código caducó. Genera otro.";
    pub const PAIRING_CLOSE: &str = "Cerrar";
    pub const PAIRING_AGAIN: &str = "Generar otro código";

    pub const SENDING: &str = "Enviando…";
    pub const SEND_BUSY: &str = "Hay un envío en curso";

    /// The line over a device card a file drag is over.
    pub fn drop_hint(name: &str) -> String {
        format!("Suelta para enviar archivos a {name}")
    }

    pub fn pairing_scan(seconds: i32) -> String {
        format!("Escanéalo con Magnetita en el móvil · {seconds} s")
    }

    pub fn pairing_arrived(name: &str) -> String {
        format!("{name} ya está vinculado")
    }

    pub fn send_failed(error: &str) -> String {
        format!("No se pudo enviar: {error}")
    }

    pub fn ignored(count: usize) -> String {
        format!("Solo se envían archivos locales: {count} elemento(s) ignorado(s)")
    }

    /// The line under a call's caption: who is calling.
    pub fn call_caption(state: &str) -> &'static str {
        match state {
            "ringing" => CALL_RINGING,
            "answered" => CALL_ANSWERED,
            _ => CALL_MISSED,
        }
    }
}

/// Mensajes.
pub mod messages {
    pub const NO_PHONE: &str = "Sin teléfono conectado.";
    pub const EMPTY: &str =
        "Sin conversaciones todavía. El móvil las envía cuando la app tiene permiso de SMS.";
    pub const DOWN: &str = "El servicio Magnetita no está disponible.";
    pub const BACK: &str = "Volver a las conversaciones";
    pub const PLACEHOLDER: &str = "Escribe un mensaje";
    pub const SEND: &str = "Enviar";

    pub fn unread(count: u32) -> String {
        format!("{count} sin leer")
    }
}

/// Ajustes.
pub mod settings {
    pub const DOWN: &str = "El servicio Magnetita no está disponible.";
    pub const PAIRED: &str = "DISPOSITIVOS EMPAREJADOS";
    pub const NO_PAIRED: &str = "Ningún dispositivo emparejado todavía.";
    pub const FINGERPRINT: &str = "Huella del certificado · ";
    pub const NO_FINGERPRINT: &str = "Huella del certificado no disponible";
    pub const FORGET: &str = "Olvidar";
    pub const COMMANDS: &str = "ÓRDENES DESDE EL MÓVIL";
    pub const NO_COMMANDS: &str = "Ninguna orden todavía.";
    pub const COMMANDS_NOTE: &str =
        "El móvil solo ve el nombre; el programa y sus argumentos se quedan aquí.";
    pub const NAME: &str = "Nombre";
    pub const PROGRAM: &str = "Programa";
    pub const ARGS: &str = "Argumentos";
    pub const ADD: &str = "Registrar";
    pub const ADD_LABEL: &str = "Registrar la orden";
    pub const REMOVE: &str = "Quitar la orden";
    pub const PLUGINS: &str = "PLUGINS";
}

/// El selector de `--send`.
pub mod send {
    pub const CANCEL: &str = "Cancelar";
    pub const CLOSE: &str = "Cerrar";

    pub fn title(files: usize) -> String {
        format!("Enviar {files} archivo(s) a…")
    }

    pub fn to_device(name: &str) -> String {
        format!("Enviar a {name}")
    }
}
