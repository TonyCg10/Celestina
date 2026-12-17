// language-contract: product-copy
//! The words a person reads in Magnetita's window: the one file of product
//! copy (Spanish), from the approved preview. Every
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
    pub const MARTA: &str = "Marta Ruiz";
    pub const DINNER: &str = "¿Llegas a las ocho o te espero en la puerta?";
    pub const GROUP: &str = "Grupo · Escalada";
    pub const GROUP_TEXT: &str = "Álvaro: el sábado vamos a Patones si no llueve";
    pub const DAD: &str = "Papá";
    pub const DAD_TEXT: &str = "Vale, mañana te llamo";
    pub const NUMBER: &str = "+34 612 48 31 07";
    pub const NUMBER_TEXT: &str = "Hola, soy Lucía, la del curso de cerámica";
    pub const JAVIER: &str = "Javier Soto";
    pub const JAVIER_TEXT: &str = "Te paso la factura esta tarde";
    pub const BBVA_TEXT: &str = "Tu código de verificación es 482 913. No lo compartas.";
    pub const CORREOS_TEXT: &str = "Tu envío PK48213 llega hoy entre las 10:00 y las 14:00";
    pub const VODAFONE_TEXT: &str = "Tu factura de diciembre ya está disponible";
    pub const CODE_TEXT: &str = "Código de acceso: 559 201. Caduca en 5 minutos";
    pub const APPOINTMENT_TEXT: &str = "Recordatorio: cita el 19/12 a las 09:15";
    pub const REPLY: &str = "Sí, voy";
    pub const LOCK: &str = "Bloquear";
    pub const MUTE: &str = "Silenciar";

    /// The phone's twelve launchable apps: label and package.
    pub const APPS: [(&str, &str); 12] = [
        ("WhatsApp", "com.whatsapp"),
        ("Instagram", "com.instagram.android"),
        ("Gmail", "com.google.android.gm"),
        ("Spotify", "com.spotify.music"),
        ("Google Maps", "com.google.android.apps.maps"),
        ("Ajustes", "com.android.settings"),
        ("Cámara", "com.android.camera"),
        ("Chrome", "com.android.chrome"),
        ("Telegram", "org.telegram.messenger"),
        ("YouTube", "com.google.android.youtube"),
        ("Calendario", "com.google.android.calendar"),
        ("Revolut", "com.revolut.revolut"),
    ];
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

    /// The line over the picture while the phone takes no touches.
    pub const INPUT_OFF: &str =
        "El móvil no acepta toques: activa Magnetita en Ajustes → Accesibilidad.";

    /// The daemon's reason word as a clause that follows a colon; an
    /// unknown word (often English from the bus) gets a generic clause.
    pub fn reason(word: &str) -> String {
        match word {
            "adb-unavailable" => "la depuración inalámbrica no responde".to_owned(),
            "server-missing" => "falta el servidor de scrcpy en este equipo".to_owned(),
            "version-mismatch" => "la versión del servidor de scrcpy no coincide".to_owned(),
            "server-failed" => "el servidor no arrancó en el móvil".to_owned(),
            "stream-ended" => "el móvil cerró la transmisión".to_owned(),
            "timeout" => "el móvil no respondió a tiempo".to_owned(),
            "no window" => "la app no abrió ninguna ventana".to_owned(),
            _ => "el servicio no respondió como se esperaba".to_owned(),
        }
    }

    /// The line over the picture when the link failed for `reason`.
    pub fn failed(reason: &str) -> String {
        format!("No se pudo reflejar el móvil: {}", self::reason(reason))
    }

    /// The line over the picture until it shows, for the phone `name`.
    pub fn connecting(name: Option<&str>) -> String {
        match name {
            Some(name) => format!("Conectando con {name}…"),
            None => CONNECTING.to_owned(),
        }
    }
}

/// The words of Dispositivos.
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
    pub const MIRROR_FULL: &str = "Pantalla completa";
    pub const MIRROR_APP: &str = "Una app";
    pub const MIRROR_FROM_PC: &str = "Elegir en el PC";
    pub const MIRROR_FROM_PHONE: &str = "Elegir en el móvil";
    pub const NO_ADB: &str = "Sin depuración inalámbrica: «Pantalla completa» pedirá permiso en el móvil y «Elegir en el PC» no está disponible. Actívala en el móvil, en Opciones de desarrollador.";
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

    pub const PICKER_SEARCH: &str = "Buscar app";
    pub const PICKER_LOADING: &str = "Pidiendo la lista de apps al móvil…";
    pub const PICKER_CANCEL: &str = "Cancelar";
    pub const PICKER_REFLECT: &str = "Reflejar";
    pub const PICKER_NONE: &str = "Ninguna app coincide.";

    /// The title of the app picker for the device `name`.
    pub fn picker_title(name: &str) -> String {
        format!("Reflejar una app de {name}")
    }

    /// The app picker's line when the phone's list could not be read.
    pub fn apps_failed(reason: &str) -> String {
        format!(
            "No se pudo pedir la lista de apps al móvil: {}",
            super::mirror::reason(reason)
        )
    }

    /// The app picker's line when `app` did not open on its own screen.
    pub fn app_failed(app: &str, reason: &str) -> String {
        format!(
            "No se pudo abrir {app} en una pantalla aparte: {}",
            super::mirror::reason(reason)
        )
    }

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
    pub const EMPTY_PEOPLE: &str = "Sin conversaciones con personas.";
    pub const EMPTY_AUTOMATED: &str = "Sin mensajes automáticos.";
    pub const TODAY: &str = "Hoy";
    pub const THIS_WEEK: &str = "Esta semana";
    pub const BEFORE: &str = "Antes";
    pub const YESTERDAY: &str = "ayer";
    /// Sunday first, as the calendar counts.
    pub const WEEKDAYS: [&str; 7] = ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"];
    pub const MONTHS: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];

    /// A tab's title with its unread count, none when nothing is unread.
    pub fn tab(index: usize, unread: u32) -> String {
        let name = if index == 0 {
            "Personas"
        } else {
            "Automáticos"
        };
        if unread == 0 {
            name.to_owned()
        } else {
            format!("{name} {unread}")
        }
    }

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
