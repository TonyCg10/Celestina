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
        Section::Calls => "Llamadas",
        Section::Messages => "Mensajes",
        Section::Settings => "Ajustes",
    }
}

/// The bar's status line, and the unavailable page's title, while the daemon
/// does not answer.
pub const SERVICE_UNAVAILABLE: &str = "Servicio no disponible";

/// The bar's status line while the service answers and no phone is connected.
pub const NONE_CONNECTED: &str = "Ningún móvil conectado";

/// The bar's status line for `count` connected phones (`count` > 1; one shows
/// its name, or this line when it has none).
pub fn connected_line(count: usize) -> String {
    if count == 1 {
        "1 móvil conectado".to_owned()
    } else {
        format!("{count} móviles conectados")
    }
}

/// The questions before something is forgotten or removed.
pub mod ask {
    pub const FORGET: &str = "Olvidar";
    pub const FORGET_BODY: &str = "Habrá que emparejarlo de nuevo.";
    pub const REMOVE: &str = "Quitar";
    pub const REMOVE_BODY: &str = "El móvil dejará de ver esta orden.";

    pub fn forget_title(name: &str) -> String {
        format!("¿Olvidar {name}?")
    }

    pub fn remove_title(name: &str) -> String {
        format!("¿Quitar «{name}»?")
    }
}

/// What the scripted phone of `MAGNETITA_FAKE=1` shows.
pub mod fake {
    pub const PHONE: &str = "Galaxy S25 Ultra";
    pub const ADDRESS: &str = "10.0.0.92";
    pub const PLAYER: &str = "YouTube";
    pub const CALLER: &str = "Marta";
    pub const MEDIA_TITLE: &str = "EL ÚLTIMO ADIÓS A LOS SANTOS - Grand Theft Auto V Enhanced #1";
    pub const MEDIA_ARTIST: &str = "IlloJuan";
    pub const MEDIA_ALBUM: &str = "";
    pub const TABLET: &str = "Tableta";
    pub const CONNECTED: &str = "Conectado";
    pub const SEND_FAILED: &str = "No se pudo enviar foto.jpg";
    pub const JAVI: &str = "Javi";
    pub const JAVI_TEXT: &str = "¿Vienes el sábado?";
    pub const MATT: &str = "Matt Waymouth";
    pub const MATT_TEXT: &str = "Got time to talk?";
    pub const TIM: &str = "Tim Waymouth";
    pub const TIM_TEXT: &str = "Thanks!";
    pub const GROUP_TEXT: &str = "Tim: see you there";
    pub const ANTONIO: &str = "Antonio Corcoba";
    pub const ANTONIO_TEXT: &str = "Perfecto, gracias";
    pub const MICHIGAN: &str = "Michigan Eye Institute";
    pub const MICHIGAN_CODE_TEXT: &str = "Your check-in verification code: 281600";
    pub const YAHOO_TEXT: &str = "Tu código de verificación es 438446. NUNCA te llamaremos";
    pub const GUSTO_TEXT: &str = "985082 is your Gusto verification code.";
    pub const AMAZON_TEXT: &str =
        "Amazon: 268438 es tu código. ¿No lo solicitaste? Toca para rechazar";
    pub const YELP_TEXT: &str = "Gracias por confiar en nosotros. Compruebe con nosotros en Yelp";
    pub const DISCUSS_TEXT: &str = "Can I discuss a minute?";
    pub const FRENCH_TEXT: &str = "Bonjour, c’est bien vous pour l’annonce ?";
    pub const REPLY: &str = "Sí, voy";
    pub const LOCK: &str = "Bloquear";
    pub const MUTE: &str = "Silenciar";

    /// The phone's launchable apps: label and package. The last one's name
    /// is far longer than a tile, to show the cut.
    pub const APPS: [(&str, &str); 13] = [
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
        (
            "Gestor de contraseñas y notas seguras con un nombre exageradamente largo",
            "org.example.gestor",
        ),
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

    pub const CONNECTED: &str = "Conectado · cifrado";
    pub const DISCONNECTED: &str = "Desconectado";
    /// The transport of a connected phone's second line, with no address known.
    pub const WIFI: &str = "Wi-Fi";
    pub const KIND_PHONE: &str = "Teléfono";
    pub const KIND_TABLET: &str = "Tableta";
    pub const VERIFY: &str = "Verifica en ambos dispositivos · ";
    pub const OPEN_FILES: &str = "Abrir los archivos del móvil";
    pub const PAIR_DEVICE: &str = "Emparejar el móvil";
    pub const RING: &str = "Hacer sonar el móvil";
    pub const UNPAIR: &str = "Olvidar el móvil";
    pub const MIRROR_FULL: &str = "Pantalla completa";
    pub const MIRROR_APP: &str = "Una app";
    pub const MIRROR_FROM_PC: &str = "Elegir en el PC";
    pub const MIRROR_FROM_PHONE: &str = "Elegir en el móvil";
    /// The row under a card's buttons while the phone's adb does not answer.
    pub const WIRELESS_ROW: &str = "Espejo sin cable:";
    pub const UNPAIRED: &str = "sin vincular";
    pub const MIRROR_STOP: &str = "Detener el espejo";
    pub const MIRROR_OPTIONS: &str = "Opciones del espejo";

    pub const SOUND: &str = "Sonido";
    pub const SOUND_PHONE: &str = "Móvil";
    pub const SOUND_PC: &str = "PC";
    pub const SCREEN_OFF: &str = "Pantalla del móvil apagada";
    pub const WIRELESS: &str = "Espejo sin cable";
    pub const MIRROR_OPEN: &str = "Se aplica la próxima vez";
    pub const PAIR: &str = "Vincular";

    pub const NOTHING_PLAYING: &str = "Nada reproduciéndose";
    pub const CONTROLS_AUDIO: &str = "Controla el audio del móvil";
    /// The chip of a card with no player.
    pub const NO_PLAYER: &str = "Multimedia";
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

/// The dialog that pairs the wireless mirror with the phone's adb.
pub mod adb {
    pub const TITLE: &str = "Espejo sin cable";
    pub const INTRO: &str =
        "Vincula una vez y el PC podrá reflejar el móvil sin pedirte permiso en él.";
    pub const TAB_QR: &str = "Con QR";
    pub const TAB_CODE: &str = "Con código";
    pub const STEP_SETTINGS: &str =
        "En el móvil: Ajustes → Opciones de desarrollador → Depuración inalámbrica.";
    pub const STEP_QR_TAP: &str = "Toca «Vincular dispositivo con código QR».";
    pub const STEP_QR_SCAN: &str = "Escanea este código.";
    pub const STEP_CODE_TAP: &str = "Toca «Vincular dispositivo con código de vinculación».";
    pub const STEP_CODE_TYPE: &str = "Escribe el código de 6 cifras que muestra el móvil.";
    pub const WAITING: &str = "Esperando al móvil…";
    pub const PAIRING: &str = "Vinculando…";
    pub const FOUND_UNNAMED: &str = "Móvil encontrado";
    pub const DONE: &str = "Vinculado. Ya puedes usar «Pantalla completa» sin tocar el móvil.";
    pub const WRONG_CODE: &str = "El código no es correcto. Mira el móvil y vuelve a escribirlo.";
    pub const EXPIRED: &str = "El código QR caducó. Genera otro.";
    pub const NO_PAIRING_SCREEN: &str =
        "El móvil no muestra la pantalla de vinculación. Ábrela e inténtalo otra vez.";
    pub const OTHER: &str = "No se pudo vincular. Inténtalo otra vez.";
    pub const NO_CONNECT: &str =
        "Vinculado, pero el móvil no responde todavía. El espejo lo seguirá buscando.";
    pub const NEW_QR: &str = "Generar otro código";
    pub const CANCEL: &str = "Cancelar";
    pub const PAIR: &str = "Vincular";
    pub const READY: &str = "Listo";
    pub const CLOSE: &str = "Cerrar";
    pub const QR_NAME: &str = "Código QR de depuración inalámbrica";
    pub const CODE_NAME: &str = "Código de vinculación";
    pub const CODE_PLACEHOLDER: &str = "000000";

    /// The QR's clock, `m:ss`.
    pub fn expires(seconds: u32) -> String {
        format!("Caduca en {}:{:02}", seconds / 60, seconds % 60)
    }

    /// The line while the phone `name` is found.
    pub fn found(name: &str) -> String {
        format!("{name} encontrado")
    }

    /// The line when the daemon could not make a QR.
    pub fn qr_failed(reason: &str) -> String {
        format!(
            "No se pudo preparar el código QR: {}",
            super::mirror::reason(reason)
        )
    }

    /// The line for the daemon's `failed:<reason>` word.
    pub fn failed(reason: &str) -> &'static str {
        match reason {
            "expired" => EXPIRED,
            "pair-rejected" => WRONG_CODE,
            "no-pairing-screen" => NO_PAIRING_SCREEN,
            "no-connect" => NO_CONNECT,
            _ => OTHER,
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
    pub const EMPTY_CONTACTS: &str = "Sin conversaciones con contactos.";
    pub const EMPTY_CODES: &str = "Sin códigos de verificación.";
    pub const EMPTY_OTHER: &str = "Sin otros mensajes.";
    pub const NO_MATCH: &str = "Ningún mensaje coincide.";
    pub const OPEN: &str = "Abrir";
    pub const SEARCH_PLACEHOLDER: &str = "Buscar en los mensajes";
    pub const COPY: &str = "Copiar";
    pub const GROUP: &str = "Grupo";
    /// A sender that is no contact and whose country is not known.
    pub const UNKNOWN: &str = "Desconocido";
    pub const TODAY: &str = "Hoy";
    pub const YESTERDAY_HEADER: &str = "Ayer";
    pub const THIS_WEEK: &str = "Esta semana";
    pub const BEFORE: &str = "Antes";
    pub const YESTERDAY: &str = "ayer";
    /// Sunday first, as the calendar counts.
    pub const WEEKDAYS: [&str; 7] = ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"];
    pub const MONTHS: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];

    /// A tab's title with its unread count: none when nothing is unread, and
    /// `Otros` (the last) never counts.
    pub fn tab(index: usize, unread: u32) -> String {
        let name = match index {
            0 => "Contactos",
            1 => "Códigos",
            _ => return "Otros".to_owned(),
        };
        if unread == 0 {
            name.to_owned()
        } else {
            format!("{name} {unread}")
        }
    }

    /// The country a number's calling code (digits after the `+`) names.
    /// `+1` is two countries, so it names neither.
    pub fn country(number: &str) -> Option<&'static str> {
        let digits = number.trim().strip_prefix('+')?;
        match () {
            () if digits.starts_with("33") => Some("Francia"),
            () if digits.starts_with("34") => Some("España"),
            () if digits.starts_with("44") => Some("Reino Unido"),
            () => None,
        }
    }

    /// The tag of a number that is no contact.
    pub fn unknown_from(country: Option<&str>) -> String {
        match country {
            Some(country) => format!("{country} · desconocido"),
            None => UNKNOWN.to_owned(),
        }
    }

    pub fn unread(count: u32) -> String {
        format!("{count} sin leer")
    }

    /// The accessible name of a code row's button.
    pub fn copy_code(code: &str) -> String {
        format!("Copiar el código {code}")
    }
}

/// Llamadas.
pub mod calls {
    pub const NO_PHONE: &str = "Sin teléfono conectado.";
    pub const DOWN: &str = "El servicio Magnetita no está disponible.";
    pub const EMPTY: &str = "Sin llamadas todavía.";
    pub const NO_MATCH: &str = "Ninguna llamada coincide.";
    pub const FIELD: &str = "Nombre o número";
    pub const CALL: &str = "Llamar";
    pub const HANG_UP: &str = "Colgar";
    pub const DIALING: &str = "Llamando desde el móvil…";
    pub const INCOMING: &str = "Entrante";
    pub const OUTGOING: &str = "Saliente";
    pub const MISSED: &str = "Perdida";
    pub const REJECTED: &str = "Rechazada";
    /// What the daemon's log entry of a call the phone refused starts with.
    pub const DIAL_LOG_PREFIX: &str = "llamada: ";

    /// The accessible name of a row's call button.
    pub fn call_to(who: &str) -> String {
        format!("Llamar a {who}")
    }

    /// `seconds` as the history writes a duration.
    pub fn duration(seconds: u32) -> String {
        if seconds >= 60 {
            format!("{} min", seconds / 60)
        } else {
            format!("{seconds} s")
        }
    }

    /// The line under a call's name: how it went, how long, and that the
    /// number is no contact.
    pub fn kind_line(kind: &str, seconds: u32, unknown: bool) -> String {
        let mut line = kind.to_owned();
        if seconds > 0 {
            line.push_str(" · ");
            line.push_str(&duration(seconds));
        }
        if unknown {
            line.push_str(" · ");
            line.push_str(super::messages::UNKNOWN);
        }
        line
    }

    /// Why a call did not start: the bus's or the phone's word, as a line.
    pub fn dial_failed(word: &str) -> &'static str {
        // A bus error arrives as `org.freedesktop.DBus.Error.X: <message>`.
        let has = |part: &str| word.contains(part);
        if has("permission-denied") {
            "Magnetita no tiene permiso para llamar desde el móvil."
        } else if has("invalid-number") || has("invalid number") {
            "El número no es válido."
        } else if has("dial-refused") {
            "El móvil no quiso llamar."
        } else if has("no está conectado") || has("not connected") {
            "El móvil no está conectado."
        } else {
            "No se pudo llamar: el servicio no respondió como se esperaba."
        }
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
    pub const WIRELESS: &str = "ESPEJO SIN CABLE";
    pub const WIRELESS_LINE: &str = "Depuración inalámbrica del móvil";
    pub const WIRELESS_PAIR: &str = "Vincular";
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
