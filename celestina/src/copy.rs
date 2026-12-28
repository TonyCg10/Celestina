// language-contract: product-copy
//! Every word of the shell a person reads, in Spanish (ADR 0007 of the suite,
//! `docs/decisions/0007-spanish-product-copy.md`). The string literals of
//! this file are the product copy; the comments and identifiers around them
//! are development truth, in English. No other file of the shell holds a
//! Spanish string: the views and the tests name these items.

/// Shown in the capsule, instead of the workspace dots, until the compositor
/// reports this output's workspaces (no niri, or the socket is gone).
pub const WORKSPACES_FALLBACK: &str = "Espacios";

/// A workspace without a name, by its index on its output ("Workspace 3").
#[must_use]
pub fn workspace_number(idx: u8) -> String {
    format!("Espacio {idx}")
}

/// The accessible name of the bar's Workspaces piece ("Workspaces"). The
/// Notifications and Tray pieces are named by their pages' titles.
pub const PIECE_WORKSPACES: &str = "Espacios de trabajo";

/// The accessible name of a workspace in the bar: its label and, when it is
/// the one shown on the output, that it is the current one.
#[must_use]
pub fn bar_workspace_name(label: &str, active: bool) -> String {
    if active {
        format!("{label}, actual")
    } else {
        label.to_owned()
    }
}

/// The accessible state of the bar's notifications bell: unread
/// notifications and whether do-not-disturb is on.
#[must_use]
pub fn bar_notifications_state(unread: bool, do_not_disturb: bool) -> &'static str {
    match (unread, do_not_disturb) {
        (true, true) => "Notificaciones, sin leer, no molestar activado",
        (true, false) => "Notificaciones, sin leer",
        (false, true) => "Notificaciones, no molestar activado",
        (false, false) => "Notificaciones",
    }
}

/// The accessible name of a tray item in the bar: its title (or the
/// untitled word) and, when it is not simply active, its status.
#[must_use]
pub fn bar_tray_item_name(title: &str, needs_attention: bool, passive: bool) -> String {
    let title = if title.is_empty() {
        TRAY_ITEM_UNTITLED
    } else {
        title
    };
    if needs_attention {
        format!("{title}, {}", TRAY_NEEDS_ATTENTION.to_lowercase())
    } else if passive {
        format!("{title}, {}", TRAY_PASSIVE.to_lowercase())
    } else {
        title.to_owned()
    }
}

/// The title of the Activity page (workspaces and windows).
pub const PAGE_ACTIVITY: &str = "Actividad";

/// The title of the Notifications page.
pub const PAGE_NOTIFICATIONS: &str = "Notificaciones";

/// The title of the Tray page.
pub const PAGE_TRAY: &str = "Bandeja";

/// The columns of a workspace, after its name ("3 columns"); one is
/// singular.
#[must_use]
pub fn column_count(n: u16) -> String {
    if n == 1 {
        "1 columna".to_owned()
    } else {
        format!("{n} columnas")
    }
}

/// The title of a window that has neither a title nor an application id
/// ("Untitled").
pub const WINDOW_UNTITLED: &str = "Sin título";

/// The Activity page's only row while the compositor has sent nothing for
/// this output ("No compositor data").
pub const ACTIVITY_EMPTY: &str = "Sin datos del compositor";

/// The label of the do-not-disturb switch on the Notifications page
/// ("Do not disturb").
pub const DO_NOT_DISTURB: &str = "No molestar";

/// The Notifications page's only row while nothing holds the
/// notifications name and no history exists yet ("No notifications").
pub const NOTIFICATIONS_EMPTY: &str = "Sin notificaciones";

/// The Tray page's only row while the tray has no items ("No tray items").
pub const TRAY_EMPTY: &str = "Sin elementos en la bandeja";

/// The Notifications page's explanation while another program holds the
/// notifications name; `owner` describes the holder
/// ("Another program serves the notifications: {owner}").
#[must_use]
pub fn notifications_owner(owner: &str) -> String {
    format!("Otro programa atiende las notificaciones: {owner}")
}

/// The Tray page's explanation while another program holds the tray's
/// name: the holder's process name `comm` with its unique bus name
/// `unique`, or the unique name alone
/// ("Another program serves the tray: noctalia (:1.42)").
#[must_use]
pub fn tray_owner(unique: &str, comm: Option<&str>) -> String {
    match comm {
        Some(comm) if !comm.is_empty() => {
            format!("Otro programa atiende la bandeja: {comm} ({unique})")
        }
        _ => format!("Otro programa atiende la bandeja: {unique}"),
    }
}

/// The launcher's field while it is empty
/// ("Search applications or type /").
pub const LAUNCHER_PLACEHOLDER: &str = "Buscar aplicaciones o escribir /";

/// The launcher's only line while nothing answers the query ("No results").
pub const LAUNCHER_EMPTY: &str = "Sin resultados";

/// The launcher's Recent tab ("Recents").
pub const LAUNCHER_TAB_RECENT: &str = "Recientes";

/// The launcher's All tab, every application by name ("All").
pub const LAUNCHER_TAB_ALL: &str = "Todas";

/// The launcher's only line in the Recent tab before any application was
/// opened ("You have not opened any application yet").
pub const LAUNCHER_RECENT_EMPTY: &str = "Aún no has abierto ninguna aplicación";

/// The calculator row's action word ("Copy"), shown beside the Enter key.
pub const LAUNCHER_CALC_COPY: &str = "Copiar";

/// The calculator row's word once the result is copied ("Copied").
pub const LAUNCHER_CALC_COPIED: &str = "Copiado";

/// The key cap beside the calculator row's action: the Enter key's name.
pub const LAUNCHER_CALC_KEY: &str = "Enter";

/// The launcher's group names, in tab order: Internet, Multimedia, Games,
/// Development, Office, System, Utilities. Each is also a word that finds
/// the group's applications.
pub const LAUNCHER_GROUP_INTERNET: &str = "Internet";
pub const LAUNCHER_GROUP_MULTIMEDIA: &str = "Multimedia";
pub const LAUNCHER_GROUP_GAMES: &str = "Juegos";
pub const LAUNCHER_GROUP_DEVELOPMENT: &str = "Desarrollo";
pub const LAUNCHER_GROUP_OFFICE: &str = "Oficina";
pub const LAUNCHER_GROUP_SYSTEM: &str = "Sistema";
pub const LAUNCHER_GROUP_UTILITIES: &str = "Utilidades";

/// The words, in Spanish, that find an application by its desktop category
/// (the search matches them like keywords).
/// `WebBrowser`: "web browser".
pub const LAUNCHER_ALIAS_WEB_BROWSER: &str = "navegador web";
/// `TerminalEmulator`: "terminal console".
pub const LAUNCHER_ALIAS_TERMINAL_EMULATOR: &str = "terminal consola";
/// `TextEditor`: "text editor".
pub const LAUNCHER_ALIAS_TEXT_EDITOR: &str = "editor de texto";
/// `FileManager`: "files explorer".
pub const LAUNCHER_ALIAS_FILE_MANAGER: &str = "archivos explorador";
/// `Player`: "player".
pub const LAUNCHER_ALIAS_PLAYER: &str = "reproductor";
/// `IDE`: "program code".
pub const LAUNCHER_ALIAS_IDE: &str = "programar código";
/// `InstantMessaging`: "chat messages".
pub const LAUNCHER_ALIAS_INSTANT_MESSAGING: &str = "chat mensajes";
/// `Monitor`: "monitor".
pub const LAUNCHER_ALIAS_MONITOR: &str = "monitor";
/// `Emulator`: "emulator".
pub const LAUNCHER_ALIAS_EMULATOR: &str = "emulador";
/// `AudioVideoEditing`: "editor".
pub const LAUNCHER_ALIAS_AUDIO_VIDEO_EDITING: &str = "editor";
/// `RasterGraphics` and `2DGraphics`: "image drawing".
pub const LAUNCHER_ALIAS_GRAPHICS: &str = "imagen dibujo";

/// The launcher command that opens the Notifications page, as typed.
pub const SWITCH_NOTIFICATIONS: &str = "/notificaciones";

/// The launcher command that turns do-not-disturb on or off, as typed.
pub const SWITCH_DO_NOT_DISTURB: &str = "/no-molestar";

/// The launcher command that opens the Activity page, as typed.
pub const SWITCH_ACTIVITY: &str = "/actividad";

/// The launcher command that opens the Tray page, as typed.
pub const SWITCH_TRAY: &str = "/bandeja";

/// What the notifications command does, beside it
/// ("Opens the Notifications page").
pub const SWITCH_NOTIFICATIONS_LABEL: &str = "Abre la página Notificaciones";

/// What the do-not-disturb command does, beside it
/// ("Turns Do not disturb on or off").
pub const SWITCH_DO_NOT_DISTURB_LABEL: &str = "Activa o desactiva No molestar";

/// What the activity command does, beside it ("Opens the Activity page").
pub const SWITCH_ACTIVITY_LABEL: &str = "Abre la página Actividad";

/// What the tray command does, beside it ("Opens the Tray page").
pub const SWITCH_TRAY_LABEL: &str = "Abre la página Bandeja";
// Banners (CEL-1-F).

/// The name of the small button that dismisses one banner; the button
/// shows only its icon (the suite has no tooltips), so this is the name an
/// assistive technology reads ("Dismiss").
pub const BANNER_DISMISS: &str = "Descartar";

/// The name of the spinner of a notice whose work is under way; the glyph
/// has no button, so this is what an assistive technology reads ("In
/// progress").
pub const BANNER_BUSY: &str = "En curso";

// The Notifications page's rows (CEL-1-F).

/// The button above the list that empties it, live rows and finished ones
/// alike ("Clear all").
pub const NOTIFICATIONS_CLEAR_ALL: &str = "Borrar todo";

/// The Tray page's title for an item that has none ("Untitled").
pub const TRAY_ITEM_UNTITLED: &str = "Sin título";

/// The Tray page's status word for an item that wants attention
/// ("Needs attention").
pub const TRAY_NEEDS_ATTENTION: &str = "Requiere atención";

/// The last entry of a tray app's menu while its icon is in the bar
/// ("Hide from the bar").
pub const TRAY_HIDE: &str = "Ocultar de la barra";

/// The last entry of a tray app's menu while its icon is hidden ("Show in
/// the bar").
pub const TRAY_SHOW: &str = "Mostrar en la barra";

/// The accessible name of the tray's chevron while at least one app is hidden
/// from the bar ("Hidden icons").
pub const TRAY_HIDDEN: &str = "Iconos ocultos";

/// The chevron's accessible name while a hidden app needs attention ("Hidden
/// icons, one needs attention").
pub const TRAY_HIDDEN_ATTENTION: &str = "Iconos ocultos, uno requiere atención";

/// The Tray page's status word for a passive item ("Inactive").
pub const TRAY_PASSIVE: &str = "Inactivo";

// The polkit prompt (CEL-2-I). The message and the action id on the card are
// polkit's own words, shown as polkitd sent them; everything below is the
// shell's labels around them.

/// The card's title ("Authorization needed").
pub const POLKIT_TITLE: &str = "Se necesita autorización";

/// The label of the line that shows the action id ("Action").
pub const POLKIT_ACTION_LABEL: &str = "Acción";

/// The label of the line that shows the account being asked for ("Account").
pub const POLKIT_ACCOUNT_LABEL: &str = "Cuenta";

/// The button that sends the answer ("Authenticate").
pub const POLKIT_AUTHENTICATE: &str = "Autenticar";

/// The button that gives the request up ("Cancel").
pub const POLKIT_CANCEL: &str = "Cancelar";

/// The accessible name of the answer field ("Password").
pub const POLKIT_FIELD_NAME: &str = "Contraseña";

/// The accessible state of the answer field while nothing is typed ("empty").
pub const POLKIT_FIELD_EMPTY: &str = "vacío";

/// The accessible state of the answer field once something is typed; the
/// field says nothing else about it, so neither the characters nor their
/// count can be read ("has content").
pub const POLKIT_FIELD_HAS_CONTENT: &str = "con contenido";

/// The line under the card's text before the card is ready to take the
/// password, while the keyboard is not yet proven ("Preparing the
/// authentication...").
pub const POLKIT_PREPARING: &str = "Preparando la autenticación…";

/// The line under the card's text while the card waits for the password, when
/// PAM has asked nothing in words of its own ("Password"). The card is ready to
/// type before the system's helper has been contacted, so this is the card's
/// own label; PAM's prompt replaces it only for a second question.
pub const POLKIT_PASSWORD_PROMPT: &str = "Contraseña";

/// The line shown while the answer is with the system's helper
/// ("Checking...").
pub const POLKIT_CHECKING: &str = "Comprobando…";

/// The line shown when the answer was wrong and attempts remain; one left is
/// singular ("Wrong answer. 1 attempt left").
#[must_use]
pub fn polkit_attempts_left(left: u32) -> String {
    if left == 1 {
        "Respuesta incorrecta. Queda 1 intento".to_owned()
    } else {
        format!("Respuesta incorrecta. Quedan {left} intentos")
    }
}

/// The name the shell's notices are raised under ("Celestina").
pub const POLKIT_NOTICE_APP: &str = "Celestina";

/// The notice's summary when a request for authorization could not be shown
/// ("An authorization request could not be shown").
pub const POLKIT_UNSHOWN_SUMMARY: &str = "No se pudo mostrar una solicitud de autorización";

/// The notice's body when a request for authorization could not be shown
/// ("A program asked for authorization and the password prompt could not
/// take the keyboard. The request was cancelled.").
pub const POLKIT_UNSHOWN_BODY: &str =
    "Un programa pidió autorización y la ventana de contraseña no pudo tomar el teclado. La solicitud se canceló.";

/// The notice's summary when requests are being cancelled unshown
/// ("Authorization requests paused").
pub const POLKIT_COOLDOWN_SUMMARY: &str = "Solicitudes de autorización en pausa";

/// The notice's body when requests are being cancelled unshown ("Several
/// requests in a row were closed without an answer. For one minute they are
/// cancelled without being shown.").
pub const POLKIT_COOLDOWN_BODY: &str =
    "Varias solicitudes seguidas se cerraron sin respuesta. Durante un minuto se cancelan sin mostrarse.";
/// The notice's summary when polkit's helper could not be used ("An
/// authorization could not be completed").
pub const POLKIT_HELPER_SUMMARY: &str = "No se pudo completar una autorización";

/// The notice's body when polkit's helper could not be used ("Polkit's
/// password helper is not available. The request was cancelled.").
pub const POLKIT_HELPER_BODY: &str =
    "El ayudante de contraseñas de polkit no está disponible. La solicitud se canceló.";

// The keyring prompt (CEL-I-047). The title, the message, the description and
// the button labels the keyring daemon sends are its own words; everything
// below is the shell's labels around them, and the defaults where it sent
// none.

/// The label over the password field ("Password").
pub const KEYRING_PASSWORD_LABEL: &str = POLKIT_PASSWORD_PROMPT;

/// The label over the second field of a new keyring's password ("Confirm
/// password").
pub const KEYRING_CONFIRM_LABEL: &str = "Confirmar contraseña";

/// The label over the password field while the daemon checks the password
/// ("Checking...").
pub const KEYRING_CHECKING: &str = POLKIT_CHECKING;

/// The line under the field when the daemon asks again after a wrong
/// password ("Wrong password. Type it again.").
pub const KEYRING_WRONG: &str = STEP_WRONG_SECRET;

/// The line under the fields of a new password while the two differ ("The
/// passwords do not match").
pub const KEYRING_MISMATCH: &str = "Las contraseñas no coinciden";

/// The line under the fields of a new password while both are empty
/// ("Without a password, the keyring stays unencrypted").
pub const KEYRING_UNENCRYPTED: &str = "Sin contraseña, el llavero queda sin cifrar";

/// The checkbox's label when the daemon offers the choice ("Unlock
/// automatically at login").
pub const KEYRING_CHOICE: &str = "Desbloquear automáticamente al iniciar sesión";

/// The continue button of a password prompt when the daemon names none
/// ("Unlock").
pub const KEYRING_UNLOCK: &str = "Desbloquear";

/// The continue button of a new keyring's password when the daemon names none
/// ("Create").
pub const KEYRING_CREATE: &str = "Crear";

/// The continue button of a confirmation when the daemon names none
/// ("Continue").
pub const KEYRING_CONTINUE: &str = "Continuar";

/// The cancel button when the daemon names none ("Cancel").
pub const KEYRING_CANCEL: &str = POLKIT_CANCEL;

/// The title of a password prompt when the daemon sends none ("Unlock
/// keyring").
pub const KEYRING_TITLE_UNLOCK: &str = "Desbloquear llavero";

/// The title of a new keyring's password prompt when the daemon sends none
/// ("New keyring").
pub const KEYRING_TITLE_NEW: &str = "Llavero nuevo";

/// The checkbox's accessible state when it is ticked ("checked").
pub const KEYRING_CHOICE_ON: &str = "marcada";

/// The checkbox's accessible state when it is not ticked ("unchecked").
pub const KEYRING_CHOICE_OFF: &str = "sin marcar";

// The access dialog (CEL-I-071, spec §4.4): the portal's permission card. Every
// word on it is the shell's; of what xdg-desktop-portal sends, only the app id
// and, for a request of unknown kind, its quoted text are shown.

/// The title of a camera request ("Allow the use of the camera?").
pub const ACCESS_TITLE_CAMERA: &str = "¿Permitir el uso de la cámara?";

/// The title of a screenshot permission kept until revoked ("Allow
/// screenshots?").
pub const ACCESS_TITLE_SCREENSHOT_ALWAYS: &str = "¿Permitir capturas de pantalla?";

/// The title of a one-time screenshot request ("Allow one screenshot?").
pub const ACCESS_TITLE_SCREENSHOT_ONCE: &str = "¿Permitir una captura de pantalla?";

/// The title of a location request ("Allow access to your location?").
pub const ACCESS_TITLE_LOCATION: &str = "¿Permitir el acceso a tu ubicación?";

/// The title of a wallpaper request ("Allow it to change the wallpaper?").
pub const ACCESS_TITLE_WALLPAPER: &str = "¿Permitir que cambie el fondo de pantalla?";

/// The title of a request of unknown kind ("An application asks for a
/// permission").
pub const ACCESS_TITLE_GENERIC: &str = "Una aplicación pide un permiso";

/// The body of a request whose answer the portal keeps ("Your answer will be
/// remembered for this application.").
pub const ACCESS_BODY_REMEMBERED: &str = "Se recordará tu respuesta para esta aplicación.";

/// The body of a screenshot permission kept until revoked ("It will be able to
/// capture the screen whenever it wants, without asking again.").
pub const ACCESS_BODY_SCREENSHOT_ALWAYS: &str =
    "Podrá capturar la pantalla cuando quiera, sin volver a preguntar.";

/// The body of a one-time screenshot request ("Only this time.").
pub const ACCESS_BODY_SCREENSHOT_ONCE: &str = "Solo esta vez.";

/// Appended to the body of a request from an app without an id ("Without an
/// id, your answer will apply to every unidentified application.").
pub const ACCESS_BODY_HOST_SUFFIX: &str =
    "Sin identificador, tu respuesta valdrá para todas las aplicaciones sin identificar.";

/// The label over the app's name ("Application").
pub const ACCESS_APP_LABEL: &str = "Aplicación";

/// The label over the app's id ("Identifier").
pub const ACCESS_ID_LABEL: &str = "Identificador";

/// In place of a name no trusted `.desktop` file gives ("Unverified name").
pub const ACCESS_UNVERIFIED: &str = "Nombre sin verificar";

/// In place of the name of an app that sent no id ("Unidentified").
pub const ACCESS_HOST: &str = "Sin identificar";

/// The label over the quoted text of a request of unknown kind ("What the
/// request says").
pub const ACCESS_QUOTE_LABEL: &str = "Lo que dice la petición";

/// The deny button ("Do not allow").
pub const ACCESS_DENY: &str = "No permitir";

/// The grant button ("Allow").
pub const ACCESS_GRANT: &str = "Permitir";

/// The line over the buttons before the card has the keyboard
/// ("Preparing…").
pub const ACCESS_PREPARING: &str = "Preparando…";

/// The notice's summary when a request could not be shown ("A permission
/// request could not be shown").
pub const ACCESS_UNSHOWN_SUMMARY: &str = "No se pudo mostrar una solicitud de permiso";

/// The notice's body when a request could not be shown ("An application asked
/// for a permission and it could not be shown. No answer was saved.").
pub const ACCESS_UNSHOWN_BODY: &str =
    "Una aplicación pidió un permiso y no se pudo mostrar. No se ha guardado ninguna respuesta.";

/// The notice's summary when requests are refused for a while ("Permission
/// requests paused").
pub const ACCESS_COOLDOWN_SUMMARY: &str = "Solicitudes de permiso en pausa";

/// The notice's body when requests are refused for a while ("Several closed
/// without an answer. They show again within a minute.").
pub const ACCESS_COOLDOWN_BODY: &str =
    "Se cerraron varias sin respuesta. Vuelven a mostrarse dentro de un minuto.";

// The NetworkManager secret card (CEL-I-072, spec §4.2–§4.7). A connection's
// name, its user, a VPN plugin's field labels and the VPN server's message come
// from outside, sanitised; every other word is the shell's.

/// The title when a personal or WEP network asks ("The Wi-Fi network asks for
/// its password").
pub const NMS_TITLE_WIFI: &str = "La red Wi-Fi pide su contraseña";

/// The title when an 802.1X network asks ("The network asks for your
/// password").
pub const NMS_TITLE_ENTERPRISE: &str = "La red pide tu contraseña";

/// The title when a VPN asks ("The VPN asks for your details").
pub const NMS_TITLE_VPN: &str = "La VPN pide tus datos";

/// The title when a modem asks for its PIN ("Unlock the SIM").
pub const NMS_TITLE_SIM: &str = "Desbloquear la SIM";

/// The title of any other request ("A connection asks for a password").
pub const NMS_TITLE_OTHER: &str = "Una conexión pide una contraseña";

/// The label over a network's name ("Network").
pub const NMS_FACT_NETWORK: &str = PAGE_NETWORK;

/// The label over a network's security ("Security").
pub const NMS_FACT_SECURITY: &str = STEP_DETAIL_SECURITY;

/// The label over the 802.1X identity ("Identity").
pub const NMS_FACT_IDENTITY: &str = "Identidad";

/// The label over a VPN's name.
pub const NMS_FACT_VPN: &str = NET_VPN;

/// The label over a VPN's or a connection's type ("Type").
pub const NMS_FACT_TYPE: &str = STEP_DETAIL_TYPE;

/// The label over a VPN's user ("User").
pub const NMS_FACT_USER: &str = "Usuario";

/// The label over any other connection's name ("Connection").
pub const NMS_FACT_CONNECTION: &str = "Conexión";

/// The security of a `wpa-psk` network.
pub const NMS_WPA2_PERSONAL: &str = "WPA2 Personal";

/// The security of an `sae` network.
pub const NMS_WPA3_PERSONAL: &str = "WPA3 Personal";

/// The security of an 802.1X network ("WPA2 Enterprise ({method})").
#[must_use]
pub fn nms_wpa2_enterprise(method: &str) -> String {
    format!("WPA2 Empresa ({method})")
}

/// The label over a password field ("Password").
pub const NMS_FIELD_PASSWORD: &str = POLKIT_FIELD_NAME;

/// The label over a WEP key's field ("WEP key").
pub const NMS_FIELD_WEP: &str = "Clave WEP";

/// The label over the field of an 802.1X private key's password ("Password of
/// the private key").
pub const NMS_FIELD_PRIVATE_KEY: &str = "Contraseña de la clave privada";

/// The label over the SIM's PIN field.
pub const NMS_FIELD_PIN: &str = "PIN";

/// What the empty PIN field shows ("PIN of the SIM").
pub const NMS_FIELD_PIN_PLACEHOLDER: &str = "PIN de la SIM";

/// The SIM card's body ("After several failed attempts the SIM will ask for
/// the PUK.").
pub const NMS_BODY_SIM: &str = "Tras varios intentos fallidos la SIM pedirá el PUK.";

/// The label over the VPN server's message ("What the server says").
pub const NMS_QUOTE_LABEL: &str = "Lo que dice el servidor";

/// The cancel button ("Cancel").
pub const NMS_CANCEL: &str = POLKIT_CANCEL;

/// The main button ("Connect").
pub const NMS_CONNECT: &str = STEP_CONNECT;

/// The main button of the SIM card ("Unlock").
pub const NMS_UNLOCK: &str = KEYRING_UNLOCK;

/// The line before the card has the keyboard ("Preparing…").
pub const NMS_PREPARING: &str = ACCESS_PREPARING;

/// The line after the secret was sent ("Connecting…").
pub const NMS_CONNECTING: &str = NET_CONNECTING;

/// The line after the PIN was sent ("Unlocking…").
pub const NMS_UNLOCKING: &str = "Desbloqueando…";

/// The error when the password just typed did not work ("Wrong password. Type
/// it again.").
pub const NMS_WRONG: &str = STEP_WRONG_SECRET;

/// The error when the PIN just typed did not work ("Wrong PIN. Type it
/// again.").
pub const NMS_PIN_WRONG: &str = "PIN incorrecto. Escríbelo de nuevo.";

/// The error of a first card whose stored password did not work ("The saved
/// password did not work. Type it again.").
pub const NMS_SAVED_FAILED: &str = "La contraseña guardada no funcionó. Escríbela de nuevo.";

/// The error of a first card whose stored PIN did not work ("The saved PIN did
/// not work. Type it again.").
pub const NMS_PIN_SAVED_FAILED: &str = "El PIN guardado no funcionó. Escríbelo de nuevo.";

/// The notice's summary when the lock ended or refused a request ("“{name}”
/// did not connect").
#[must_use]
pub fn nms_locked_summary(name: &str) -> String {
    format!("«{name}» no se conectó")
}

/// The notice's body when the lock ended or refused a request ("The password
/// was cancelled when the session locked. Connect again from Network.").
pub const NMS_LOCKED_BODY: &str =
    "Se canceló la contraseña al bloquear la sesión. Conéctate de nuevo desde Red.";

/// The notice's summary when a card could not be shown ("A password request
/// could not be shown").
pub const NMS_UNSHOWN_SUMMARY: &str = "No se pudo mostrar una petición de contraseña";

/// The notice's body when a card could not be shown ("“{name}” did not
/// connect.").
#[must_use]
pub fn nms_unshown_body(name: &str) -> String {
    format!("«{name}» no se conectó.")
}

/// The notice's summary when requests are refused for a while ("Password
/// requests paused").
pub const NMS_COOLDOWN_SUMMARY: &str = "Peticiones de contraseña en pausa";

/// The notice's body when requests are refused for a while ("Several were
/// closed without an answer. They show again within a minute.").
pub const NMS_COOLDOWN_BODY: &str =
    "Se cerraron varias sin responder. Vuelven a mostrarse dentro de un minuto.";

/// The notice's summary for a VPN the shell cannot ask about ("“{name}” needs
/// another program").
#[must_use]
pub fn nms_unsupported_summary(name: &str) -> String {
    format!("«{name}» necesita otro programa")
}

/// The notice's body for a VPN the shell cannot ask about ("This type of VPN
/// cannot be asked from Celestina. Connect it with nmcli --ask.").
pub const NMS_UNSUPPORTED_BODY: &str =
    "Este tipo de VPN no se puede preguntar desde Celestina. Conéctala con nmcli --ask.";

// The notice of a window that stopped answering (CEL-I-045).

/// The summary of the notice of a window that stopped answering
/// ("{name} is not responding").
#[must_use]
pub fn unresponsive_summary(name: &str) -> String {
    format!("{name} no responde")
}

/// The notice's body: wait, or force it closed ("You can wait for it to come
/// back or force it closed; you will lose what you have not saved.").
pub const UNRESPONSIVE_BODY: &str =
    "Puedes esperar a que vuelva o forzar el cierre; perderás lo que no hayas guardado.";

/// The notice's body while the process is being ended ("Closing {name}...").
#[must_use]
pub fn unresponsive_closing(name: &str) -> String {
    format!("Cerrando {name}…")
}

/// The button that keeps waiting ("Wait").
pub const UNRESPONSIVE_WAIT: &str = "Esperar";

/// The button that ends the process ("Force close").
pub const UNRESPONSIVE_FORCE: &str = "Forzar cierre";

/// The summary when the window could not be closed ("Could not close
/// {name}").
#[must_use]
pub fn unresponsive_failed(name: &str) -> String {
    format!("No se pudo cerrar {name}")
}

/// The body when the process of the window is not known ("It is not known
/// which process this window is. Close it from the application itself.").
pub const UNRESPONSIVE_FAILED_BODY: &str =
    "No se sabe qué proceso es esta ventana. Ciérrala desde la propia aplicación.";

/// The body when the process was known but forcing it did not close the
/// window: refused by a guard, failed, or it ended and the window stayed
/// ("The process of this window could not be closed. Close it from the
/// application itself.").
pub const UNRESPONSIVE_FORCE_FAILED_BODY: &str =
    "No se pudo cerrar el proceso de esta ventana. Ciérrala desde la propia aplicación.";

/// The button that dismisses the failure ("Dismiss").
pub const UNRESPONSIVE_DISMISS: &str = BANNER_DISMISS;

/// What a window with no name at all is called ("A window").
pub const UNRESPONSIVE_UNNAMED: &str = "Una ventana";

// Glance: the system monitor, the weather and the calendar (CEL-2-K).

/// The title of the Clock page ("Clock").
pub const PAGE_CLOCK: &str = "Reloj";

/// The title of the System monitor page ("System").
pub const PAGE_SYSMON: &str = "Sistema";

/// The accessible name of the bar's weather piece ("Weather").
pub const PIECE_WEATHER: &str = "Tiempo";

/// The launcher command that opens the Clock page, as typed.
pub const SWITCH_CLOCK: &str = "/reloj";

/// The launcher command that opens the System page, as typed.
pub const SWITCH_SYSMON: &str = "/sistema";

/// What the clock command does, beside it ("Opens the Clock page").
pub const SWITCH_CLOCK_LABEL: &str = "Abre la página Reloj";

/// What the system command does, beside it ("Opens the System page").
pub const SWITCH_SYSMON_LABEL: &str = "Abre la página Sistema";

/// The calendar's button to the previous month ("Previous"). The surface has
/// no accessible-name channel beyond the visible text, so the word stays.
pub const CALENDAR_PREVIOUS: &str = "Anterior";

/// The calendar's button back to the current month ("Today").
pub const CALENDAR_TODAY: &str = "Hoy";

/// The calendar's button to the next month ("Next").
pub const CALENDAR_NEXT: &str = "Siguiente";

/// The Clock page's only row while the shell has no date yet: the date comes
/// with the Island's first clock reading ("No date yet").
pub const CLOCK_NO_DATE: &str = "Todavía no hay fecha.";

/// The System page's only row while no reading exists: the sampler runs only
/// for a placed piece ("No data: place the sysmon piece in the bar").
pub const SYSMON_EMPTY: &str = "Sin datos: coloca la pieza «sysmon» en la barra.";

/// The label of the processor's meter ("CPU").
pub const SYSMON_CPU: &str = "CPU";

/// The label of the memory's meter ("RAM").
pub const SYSMON_RAM: &str = "RAM";

/// The label of the processor temperature row ("Temperature").
pub const SYSMON_TEMPERATURE: &str = "Temperatura";

/// The label of the System page's row that opens the resource monitor
/// ("Open the system monitor").
pub const SYSMON_OPEN_MONITOR: &str = "Abrir el monitor del sistema";

/// The weekday names, Monday first, three letters.
const WEEKDAYS_SHORT: [&str; 7] = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];

/// The weekday initials the calendar's header shows, Monday first.
const WEEKDAYS_INITIAL: [&str; 7] = ["L", "M", "X", "J", "V", "S", "D"];

/// The weekday names, Monday first.
const WEEKDAYS_FULL: [&str; 7] = [
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
];

/// The month names, January first.
const MONTHS_FULL: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];

/// The month abbreviations, January first.
const MONTHS_SHORT: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

/// The three-letter name of weekday `weekday` (0 = Monday); empty outside
/// 0-6.
#[must_use]
pub fn weekday_short(weekday: u8) -> &'static str {
    WEEKDAYS_SHORT
        .get(usize::from(weekday))
        .copied()
        .unwrap_or("")
}

/// The initial of weekday `weekday` (0 = Monday); empty outside 0-6.
#[must_use]
pub fn weekday_initial(weekday: u8) -> &'static str {
    WEEKDAYS_INITIAL
        .get(usize::from(weekday))
        .copied()
        .unwrap_or("")
}

/// The full name of weekday `weekday` (0 = Monday); empty outside 0-6.
#[must_use]
pub fn weekday_full(weekday: u8) -> &'static str {
    WEEKDAYS_FULL
        .get(usize::from(weekday))
        .copied()
        .unwrap_or("")
}

/// The full name of month `month` (1 = January); empty outside 1-12.
#[must_use]
pub fn month_full(month: u8) -> &'static str {
    usize::from(month)
        .checked_sub(1)
        .and_then(|i| MONTHS_FULL.get(i))
        .copied()
        .unwrap_or("")
}

/// The abbreviation of month `month` (1 = January); empty outside 1-12.
#[must_use]
pub fn month_short(month: u8) -> &'static str {
    usize::from(month)
        .checked_sub(1)
        .and_then(|i| MONTHS_SHORT.get(i))
        .copied()
        .unwrap_or("")
}

/// The bar's short date: the weekday and the day ("fri 17").
#[must_use]
pub fn short_date(weekday: u8, day: u8) -> String {
    format!("{} {day}", weekday_short(weekday))
}

/// The calendar's title for a month ("February 2024").
#[must_use]
pub fn month_title(year: i32, month: u8) -> String {
    let name = month_full(month);
    let mut chars = name.chars();
    let head: String = chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    format!("{head}{} de {year}", chars.as_str())
}

/// The System menu's subtitle ("CPU 23% · RAM 41%").
#[must_use]
pub fn bar_sysmon(cpu: u8, ram: u8) -> String {
    format!("{SYSMON_CPU} {cpu}% · {SYSMON_RAM} {ram}%")
}

/// A percentage ("23%").
#[must_use]
pub fn percent(value: u8) -> String {
    format!("{value}%")
}

/// A size in KiB as GiB with one decimal and a decimal comma ("3,9 GiB").
#[must_use]
pub fn gib(kib: u64) -> String {
    // Tenths of a GiB, rounded to nearest.
    let tenths = (u128::from(kib) * 10 + 524_288) / 1_048_576;
    format!("{},{} GiB", tenths / 10, tenths % 10)
}

/// The memory row's value: used of total ("6,2 of 15,6 GiB").
#[must_use]
pub fn memory_usage(used_kib: u64, total_kib: u64) -> String {
    let total = gib(total_kib);
    let used = gib(used_kib);
    let used = used.strip_suffix(" GiB").unwrap_or(&used);
    format!("{used} de {total}")
}

/// A temperature in whole degrees Celsius ("62 °C").
#[must_use]
pub fn celsius(degrees: i16) -> String {
    format!("{degrees} °C")
}

/// The bar's weather: the temperature in whole degrees ("12°").
#[must_use]
pub fn bar_weather(degrees: i16) -> String {
    format!("{degrees}°")
}

/// The words for an Open-Meteo weather code ("Clear"). Only the codes the
/// service defines have words; every other number, the shell's unknown code
/// among them, is "Undetermined".
#[must_use]
pub fn weather_condition(code: u8) -> &'static str {
    match code {
        0 => "Despejado",
        1 => "Mayormente despejado",
        2 => "Parcialmente nublado",
        3 => "Nublado",
        45 | 48 => "Niebla",
        51 | 53 | 55 | 56 | 57 => "Llovizna",
        61 | 63 | 65 | 66 | 67 => "Lluvia",
        71 | 73 | 75 | 77 => "Nieve",
        80..=82 => "Chubascos",
        85 | 86 => "Chubascos de nieve",
        95 | 96 | 99 => "Tormenta",
        _ => "Sin determinar",
    }
}

/// When the weather reading arrived ("updated 14:05").
#[must_use]
pub fn weather_updated(time: &str) -> String {
    format!("actualizado {time}")
}

/// The Clock page's weather line while `shell.json` names no place ("No
/// place for the weather").
pub const WEATHER_NO_PLACE: &str = "Sin lugar para el tiempo";

/// Under it, what to do ("Pick one with the button").
pub const WEATHER_NO_PLACE_HINT: &str = "Elige uno con el botón";

/// The weather block's button while no place is set ("Pick a place").
pub const WEATHER_PICK: &str = "Elegir lugar";

/// The same button with a place set ("Change").
pub const WEATHER_CHANGE: &str = "Cambiar";

/// The title of the place picker, a view of the Clock page ("Weather's
/// place").
pub const PLACE_TITLE: &str = "Lugar del tiempo";

/// The picker's button back to the calendar ("Back").
pub const PLACE_BACK: &str = "Atrás";

/// The picker's field while empty ("Search for a city").
pub const PLACE_PLACEHOLDER: &str = "Busca una ciudad";

/// What the picker says before any search: what leaves the machine, and when
/// ("Enter sends only what you type to Open-Meteo").
pub const PLACE_NOTICE: &str = "Enter envía solo lo que escribes a Open-Meteo.";

/// While a search is out ("Searching…").
pub const PLACE_SEARCHING: &str = "Buscando…";

/// A search that found nothing ("No place has that name").
pub const PLACE_NOTHING: &str = "No hay ningún lugar con ese nombre.";

/// A search that failed ("The search failed. Check the connection.").
pub const PLACE_FAILED: &str = "No se pudo buscar. Revisa la conexión.";

/// The button that removes the weather's place ("Remove place").
pub const PLACE_REMOVE: &str = "Quitar lugar";

/// The Clock page's weather line while the place has no fresh reading ("No
/// weather data").
pub const WEATHER_NO_DATA: &str = "Sin datos del tiempo";

/// Under it, the place and why ("Madrid · no recent reading"); a place
/// without a label leaves only the reason.
#[must_use]
pub fn weather_unread(label: &str) -> String {
    if label.is_empty() {
        "Sin lectura reciente".to_owned()
    } else {
        format!("{label} · sin lectura reciente")
    }
}

// The Clipboard page and piece (CEL-2-G). Nothing of an entry is ever
// translated or kept here: only the words around it.

/// The title of the Clipboard page ("Clipboard").
pub const PAGE_CLIPBOARD: &str = "Portapapeles";

/// The Clipboard page's only row while the history holds nothing
/// ("No entries").
pub const CLIPBOARD_EMPTY: &str = "Sin entradas";

/// The Clipboard page's only row while the duty is off
/// ("The clipboard history is off").
pub const CLIPBOARD_OFF: &str = "El historial del portapapeles está desactivado";

/// The Clipboard page's only row when the session offers no way to watch
/// the clipboard ("The clipboard is not available in this session").
pub const CLIPBOARD_UNAVAILABLE: &str = "El portapapeles no está disponible en esta sesión";

/// The accessible name of the cross on a clipboard row ("Remove").
pub const CLIPBOARD_REMOVE: &str = "Quitar del historial";

/// The button that stops recording copies ("Pause").
pub const CLIPBOARD_PAUSE: &str = "Pausar";

/// The button that records copies again ("Resume").
pub const CLIPBOARD_RESUME: &str = "Reanudar";

/// Shown beside the buttons while recording is paused ("Paused").
pub const CLIPBOARD_PAUSED: &str = "En pausa";

/// The button that starts emptying the history ("Clear").
pub const CLIPBOARD_CLEAR: &str = "Vaciar";

/// The question the confirmation step asks ("Clear the history?").
pub const CLIPBOARD_CLEAR_ASK: &str = "¿Vaciar?";

/// The button that confirms emptying the history: the action's own verb.
pub const CLIPBOARD_CLEAR_CONFIRM: &str = CLIPBOARD_CLEAR;

/// The button that gives up emptying the history ("Cancel").
pub const CLIPBOARD_CLEAR_CANCEL: &str = "Cancelar";

/// The pill under the notification list that counts what did not fit
/// ("4 more").
#[must_use]
pub fn notifications_more(left_out: usize) -> String {
    format!("{left_out} más")
}

/// The line under the rows that counts the entries the Island page has no
/// room for ("N more").
#[must_use]
pub fn clipboard_more(left_out: usize) -> String {
    format!("{left_out} más")
}

/// The accessible name and label of an image entry: a fixed word and its
/// size, never a pixel ("Image, 340 KB").
#[must_use]
pub fn clipboard_image_name(bytes: usize) -> String {
    const KIB: usize = 1024;
    const MIB: usize = 1024 * 1024;
    if bytes >= MIB {
        let tenths = bytes.saturating_mul(10) / MIB;
        format!("Imagen, {},{} MB", tenths / 10, tenths % 10)
    } else if bytes >= KIB {
        format!("Imagen, {} KB", bytes / KIB)
    } else {
        format!("Imagen, {bytes} B")
    }
}

/// The accessible state of the bar's clipboard icon: whether recording is
/// paused.
#[must_use]
pub fn bar_clipboard_state(paused: bool) -> &'static str {
    if paused {
        "Portapapeles, en pausa"
    } else {
        "Portapapeles"
    }
}

// Connectivity and power (CEL-2-F): the network, Bluetooth, battery and
// power-profile pieces and their pages. Service-supplied text (a network's
// name, a device's alias) is data, shown only as a row's name, and never
// goes into one of these sentences: a failure is described by its kind.

/// The title of the Network page, and the network piece's accessible name.
pub const PAGE_NETWORK: &str = "Red";

/// The title of the Bluetooth page, and the Bluetooth piece's accessible
/// name.
pub const PAGE_BLUETOOTH: &str = "Bluetooth";

/// The title of the Power page ("Energy"), the battery's and the profile's.
pub const PAGE_POWER: &str = "Energía";

/// The accessible name of the bar's battery piece ("Battery").
pub const PIECE_BATTERY: &str = "Batería";

/// The accessible name of the bar's power-profile piece ("Power profile").
pub const PIECE_POWER_PROFILE: &str = "Perfil de energía";

/// The label of the row that opens the editing program ("Edit...").
pub const EDIT: &str = "Editar…";

/// What the network page's edit row opens, beside it
/// ("Network profiles and passwords").
pub const EDIT_NETWORK_DETAIL: &str = "Perfiles de red y contraseñas";

/// Shown under the network edit row when its program is not installed
/// ("Cuprita is not installed").
pub const EDITOR_NETWORK_MISSING: &str = "Cuprita no está instalado";

/// A row's state while its request waits for the system to confirm it
/// ("Applying...").
pub const APPLYING: &str = "Aplicando…";

/// The Wi-Fi switch's label ("Wi-Fi").
pub const NET_WIFI: &str = "Wi-Fi";

/// Under the Wi-Fi switch while the hardware blocks the radio
/// ("Blocked by the hardware").
pub const NET_WIFI_BLOCKED: &str = "Bloqueado por el hardware";

/// The Network page's only row while NetworkManager is not on the bus
/// ("NetworkManager is not available").
pub const NET_UNAVAILABLE: &str = "NetworkManager no está disponible";

/// The Network page's only row while the radio is off and no wired or VPN
/// link exists ("Wi-Fi is off").
pub const NET_WIFI_OFF: &str = "El Wi-Fi está apagado";

/// The Network page's only row while no network is in range
/// ("No networks in range").
pub const NET_EMPTY: &str = "No hay redes al alcance";

/// A network row's title when its name is empty ("Unnamed network").
pub const NET_UNNAMED: &str = "Red sin nombre";

/// A network row's state while it is active ("Connected").
pub const NET_CONNECTED: &str = "Conectada";

/// A VPN row's state while it is off ("Disconnected").
pub const NET_DISCONNECTED_VPN: &str = "Desconectada";

/// A network row's state while it activates ("Connecting...").
pub const NET_CONNECTING: &str = "Conectando…";

/// A network row's state when it has a saved profile and is not active
/// ("Saved").
pub const NET_SAVED: &str = "Guardada";

/// A Wi-Fi row's detail while it has no security ("Open").
pub const NET_OPEN: &str = "Abierta";

/// A Wi-Fi row's detail for a passphrase network ("Protected").
pub const NET_PASSPHRASE: &str = "Protegida";

/// A Wi-Fi row's detail for an enterprise network ("Enterprise").
pub const NET_ENTERPRISE: &str = "Empresarial";

/// A Wi-Fi row's detail for a WEP network.
pub const NET_WEP: &str = "WEP";

/// A wired row's detail ("Wired").
pub const NET_WIRED: &str = "Cableada";

/// A VPN row's detail.
pub const NET_VPN: &str = "VPN";

/// A network row's detail: its kind or security, then, while active, its
/// address ("Protected · 192.168.1.20").
#[must_use]
pub fn net_detail(kind: &str, address: Option<&str>) -> String {
    match address {
        Some(address) => format!("{kind} · {address}"),
        None => kind.to_owned(),
    }
}

/// The airplane-mode switch's label ("Airplane mode").
pub const NET_AIRPLANE: &str = "Modo avión";

/// Under the Wi-Fi switch while airplane mode holds the radio off
/// ("Off because of airplane mode").
pub const NET_AIRPLANE_WIFI: &str = "Apagado por el modo avión";

/// The Network page's only row while airplane mode is on
/// ("Airplane mode: Wi-Fi and Bluetooth are off").
pub const NET_AIRPLANE_ON: &str = "Modo avión: Wi-Fi y Bluetooth apagados";

/// The captive-portal notice's title ("This network asks you to sign in").
pub const NET_PORTAL_TITLE: &str = "Esta red pide iniciar sesión";

/// The captive-portal notice's second line ("No internet until you sign in").
pub const NET_PORTAL_DETAIL: &str = "Sin internet hasta que entres";

/// The captive-portal notice's control, which opens the login page
/// ("Open page").
pub const NET_PORTAL_OPEN: &str = "Abrir página";

/// A Wi-Fi row's state while the network is up but behind a captive portal
/// ("No internet").
pub const NET_NO_INTERNET: &str = "Sin internet";

/// The label of the section of active links and VPNs ("Connected").
pub const NET_SECTION_CONNECTED: &str = "Conectadas";

/// The label of the section of networks one can join ("Available").
pub const NET_SECTION_AVAILABLE: &str = "Disponibles";

/// The scan control's label on the network page ("Search networks").
pub const NET_SCAN: &str = "Buscar redes";
/// At the end of the "Available" label while a Wi-Fi scan runs
/// ("Searching...").
pub const NET_SEARCHING: &str = "Buscando…";

/// The row that starts joining a network by its name ("Hidden network...").
pub const NET_HIDDEN: &str = "Red oculta…";

/// The row that opens the full network editor ("Advanced settings...").
pub const NET_ADVANCED: &str = "Ajustes avanzados…";

/// What the advanced-settings row opens, beside it ("Fixed IP, enterprise
/// networks, new VPNs").
pub const NET_ADVANCED_DETAIL: &str = "IP fija, redes de empresa, VPN nuevas";

/// A row's state when the shell cannot join it and only the editor can
/// ("In advanced settings").
pub const NET_ADVANCED_ONLY: &str = "En ajustes avanzados";

/// The password step's prompt ("The network's password").
pub const STEP_SECRET_PROMPT: &str = "Contraseña de la red";

/// The password step's line after the network refused the password
/// ("Wrong password. Type it again.").
pub const STEP_WRONG_SECRET: &str = "Contraseña incorrecta. Escríbela de nuevo.";

/// The hidden-network step's title ("Hidden network").
pub const STEP_HIDDEN_TITLE: &str = "Red oculta";

/// The hidden-network step's prompt for the name ("The network's name").
pub const STEP_HIDDEN_NAME: &str = "Nombre de la red";

/// The hidden-network step's prompt for the password ("Password (empty if
/// the network is open)").
pub const STEP_HIDDEN_SECRET: &str = "Contraseña (vacía si es abierta)";

/// The step's control that sends the join ("Connect").
pub const STEP_CONNECT: &str = "Conectar";

/// The detail step's control that leaves the network ("Disconnect").
pub const STEP_DISCONNECT: &str = "Desconectar";

/// The detail step's control that deletes the saved profile ("Forget
/// network").
pub const STEP_FORGET: &str = "Olvidar red";

/// The detail step's state of an unsaved Wi-Fi network in range ("In
/// range").
pub const STEP_STATE_IN_RANGE: &str = "Al alcance";

/// The detail step's security line of an open network: it says the traffic
/// can be read ("Open: what you send can be read").
pub const STEP_OPEN_WARNING: &str = "Abierta: lo que envíes se puede leer";

/// The detail step's control that deletes a VPN's saved profile ("Forget").
pub const STEP_FORGET_VPN: &str = "Olvidar";

/// The detail step's line for the kind of connection ("Type").
pub const STEP_DETAIL_TYPE: &str = "Tipo";

/// The detail step's line for the link's state ("State").
pub const STEP_DETAIL_STATE: &str = "Estado";

/// The detail step's line for the security class ("Security").
pub const STEP_DETAIL_SECURITY: &str = "Seguridad";

/// The detail step's line for the signal ("Signal").
pub const STEP_DETAIL_SIGNAL: &str = "Señal";

/// The detail step's line for the address ("Address").
pub const STEP_DETAIL_ADDRESS: &str = "Dirección";

/// A signal of 75 % or more ("Very good").
pub const STEP_SIGNAL_VERY_GOOD: &str = "Muy buena";

/// A signal of 50 % up to 75 % ("Good").
pub const STEP_SIGNAL_GOOD: &str = "Buena";

/// A signal of 25 % up to 50 % ("Fair").
pub const STEP_SIGNAL_FAIR: &str = "Regular";

/// A signal under 25 % ("Weak").
pub const STEP_SIGNAL_WEAK: &str = "Débil";

/// The Bluetooth switch's label ("Bluetooth").
pub const BT_SWITCH: &str = "Bluetooth";

/// The Bluetooth page's only row while BlueZ or its adapter is absent
/// ("Bluetooth is not available").
pub const BT_UNAVAILABLE: &str = "Bluetooth no está disponible";

/// The Bluetooth page's only row while the adapter is off
/// ("Bluetooth is off").
pub const BT_OFF: &str = "Bluetooth apagado";

/// The Bluetooth page's only row while no device is paired
/// ("No paired devices").
pub const BT_EMPTY: &str = "No hay dispositivos emparejados";

/// A device row's title when its alias is empty ("Unnamed device").
pub const BT_UNNAMED: &str = "Dispositivo sin nombre";

/// A device row's state while connected ("Connected").
pub const BT_CONNECTED: &str = "Conectado";

/// A device row's state while paired and not connected ("Paired").
pub const BT_PAIRED: &str = "Emparejado";

/// The label of the section of paired devices ("My devices").
pub const BT_SECTION_PAIRED: &str = "Mis dispositivos";

/// The label of the section of devices in range that are not paired
/// ("Nearby").
pub const BT_SECTION_NEARBY: &str = "Cerca";

/// At the end of the "Nearby" label while the adapter looks for devices
/// ("Searching..."): the same word as the network list's scan.
pub const BT_NEARBY_SEARCHING: &str = NET_SEARCHING;

/// A device's state in its card while it is in range and not paired
/// ("Nearby, not paired").
pub const BT_NEARBY_STATE: &str = "Cerca, sin emparejar";

/// Under the "Nearby" label when the shell has no pairing agent, whatever
/// the reason ("Cannot pair from here"); the edit row below it opens the
/// program that pairs.
pub const BT_PAIRING_UNAVAILABLE: &str = "No se puede emparejar desde aquí";

/// Under a device row whose pairing failed for no reason the shell can name
/// ("Could not pair").
pub const BT_PAIR_FAILED: &str = "No se pudo emparejar";

/// Under a device row whose pairing got no answer in time ("Could not pair:
/// the device did not answer").
pub const BT_PAIR_NO_ANSWER: &str = "No se pudo emparejar: el dispositivo no respondió";

/// The kind of an audio device in its card ("Audio").
pub const BT_KIND_AUDIO: &str = "Audio";

/// The kind of a phone in its card ("Phone").
pub const BT_KIND_PHONE: &str = "Teléfono";

/// The kind of a computer in its card ("Computer").
pub const BT_KIND_COMPUTER: &str = "Ordenador";

/// The kind of a keyboard in its card ("Keyboard").
pub const BT_KIND_KEYBOARD: &str = "Teclado";

/// The kind of a mouse or other pointing device in its card ("Mouse").
pub const BT_KIND_POINTER: &str = "Ratón";

/// The device card's line for the battery ("Battery").
pub const STEP_DETAIL_BATTERY: &str = "Batería";

/// The device card's line for the kind of device ("Type").
pub const STEP_DETAIL_KIND: &str = "Tipo";

/// A battery level as the device card's value ("80 %").
#[must_use]
pub fn bt_battery_value(percent: u8) -> String {
    format!("{percent} %")
}

/// The device card's control that pairs a device in range ("Pair"); also the
/// PIN step's control that sends the PIN.
pub const STEP_PAIR: &str = "Emparejar";

/// The device card's control that removes a paired device ("Forget
/// device").
pub const STEP_FORGET_DEVICE: &str = "Olvidar dispositivo";

/// The title of a pairing step ("Pair Pixel 8").
#[must_use]
pub fn bt_pair_title(alias: &str) -> String {
    format!("Emparejar {alias}")
}

/// The code-confirmation step's question ("Do you see this code on the
/// Pixel 8?").
#[must_use]
pub fn bt_confirm_prompt(alias: &str) -> String {
    format!("¿Ves este código en el {alias}?")
}

/// The code-confirmation step's control for a code that differs ("It does
/// not match").
pub const STEP_CODE_NO: &str = "No coincide";

/// The code-confirmation step's control for a code that is the same ("Yes,
/// it matches").
pub const STEP_CODE_YES: &str = "Sí, coincide";

/// The prompt of the step that shows a code to type on the device ("Type
/// this code on the keyboard and press Enter").
pub const STEP_PASSKEY_PROMPT: &str = "Escribe este código en el teclado y pulsa Intro";

/// The PIN step's prompt ("The device's PIN").
pub const STEP_PIN_PROMPT: &str = "PIN del dispositivo";

/// The Power page's only row while neither UPower nor the profile daemon
/// has anything to show ("No power data").
pub const POWER_UNAVAILABLE: &str = "No hay datos de energía";

/// A battery in percent ("Battery 64 %"): the Power page's battery row title
/// and a Bluetooth device row's detail, one recipe for both.
#[must_use]
pub fn battery_percent(percent: u8) -> String {
    format!("Batería {percent} %")
}

/// The battery is charging ("Charging").
pub const BATTERY_CHARGING: &str = "Cargando";

/// The battery is discharging ("Discharging").
pub const BATTERY_DISCHARGING: &str = "Descargando";

/// The battery is full ("Fully charged").
pub const BATTERY_FULL: &str = "Carga completa";

/// The battery is empty ("Empty").
pub const BATTERY_EMPTY: &str = "Descargada";

/// The battery waits to charge ("Waiting to charge").
pub const BATTERY_PENDING_CHARGE: &str = "Esperando para cargar";

/// The battery waits to discharge ("Waiting to discharge").
pub const BATTERY_PENDING_DISCHARGE: &str = "Esperando para descargar";

/// UPower reports no state ("Unknown state").
pub const BATTERY_UNKNOWN: &str = "Estado desconocido";

/// A span of `secs` seconds, to the minute ("2 h 5 min", "35 min").
#[must_use]
pub fn duration(secs: u64) -> String {
    let minutes = secs / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{} min", minutes.max(1)),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// The battery row's detail while discharging: the state and the time left
/// ("Discharging · 2 h left").
#[must_use]
pub fn battery_remaining(state: &str, span: &str) -> String {
    format!("{state} · quedan {span}")
}

/// The battery row's detail while charging: the state and the time to full
/// ("Charging · 35 min to full").
#[must_use]
pub fn battery_to_full(state: &str, span: &str) -> String {
    format!("{state} · faltan {span}")
}

/// The performance profile's label ("Performance").
pub const PROFILE_PERFORMANCE: &str = "Rendimiento";

/// The balanced profile's label ("Balanced").
pub const PROFILE_BALANCED: &str = "Equilibrado";

/// The power-saver profile's label ("Power saver").
pub const PROFILE_POWER_SAVER: &str = "Ahorro de energía";

/// A profile row's state while it is the active one ("Active").
pub const PROFILE_ACTIVE: &str = "Activo";

/// Under the profiles while the daemon reports a laptop on the lap
/// ("Performance is limited: the computer is on a lap").
pub const PROFILE_DEGRADED_LAP: &str = "Rendimiento limitado: el equipo está sobre las piernas";

/// Under the profiles while the daemon reports heat
/// ("Performance is limited by temperature").
pub const PROFILE_DEGRADED_HEAT: &str = "Rendimiento limitado por la temperatura";

/// Under the profiles while the daemon reports another reason
/// ("Performance is limited").
pub const PROFILE_DEGRADED_OTHER: &str = "Rendimiento limitado";

// The sentence under a row whose request failed, by kind of failure.

/// No confirmation came in time ("No answer in time").
pub const FAIL_TIMEOUT: &str = "No hubo respuesta a tiempo";

/// The saved network needs credentials the system does not hold
/// ("The credentials are missing"); a VPN row shows it too.
pub const FAIL_NEEDS_SECRET: &str = "Faltan las credenciales";

/// The network refused the password that was sent ("The password is not
/// right").
pub const FAIL_WRONG_SECRET: &str = "La contraseña no es correcta";

/// The system denied the change ("The system did not allow it").
pub const FAIL_DENIED: &str = "El sistema no lo permitió";

/// The network or device is gone ("It is no longer in range").
pub const FAIL_NOT_FOUND: &str = "Ya no está al alcance";

/// The service stopped answering ("The service stopped answering").
pub const FAIL_UNREACHABLE: &str = "El servicio dejó de responder";

/// Another request is still waiting ("Another request is in progress; try
/// again").
pub const FAIL_BUSY: &str = "Hay otra petición en curso; inténtalo de nuevo";

/// Any other failure ("It could not be completed").
pub const FAIL_OTHER: &str = "No se pudo completar";

// The sentence under a row whose request the shell refused before sending.

/// The service has not reported yet ("There is no data from the service
/// yet").
pub const REFUSED_NO_INVENTORY: &str = "Todavía no hay datos del servicio";

/// The row is gone ("It is no longer available").
pub const REFUSED_UNKNOWN: &str = "Ya no está disponible";

/// The network has no saved profile ("It has no saved profile: set it up in
/// advanced settings").
pub const REFUSED_NOT_KNOWN: &str = "No tiene perfil guardado: se configura en ajustes avanzados";

/// The action does not fit this kind of connection ("This connection does
/// not allow that").
pub const REFUSED_KIND: &str = "Esta conexión no lo permite";

/// An enterprise or WEP network ("It needs credentials: set it up in
/// advanced settings").
pub const REFUSED_SECRET_CLASS: &str = "Necesita credenciales: se configura en ajustes avanzados";

/// Leaving a network that is not active ("It is not connected").
pub const REFUSED_NOT_ACTIVE: &str = "No está conectada";

/// A device that is not paired ("It is not paired: pair it from its card").
pub const REFUSED_NOT_PAIRED: &str = "No está emparejado: se empareja desde su tarjeta";

/// Pairing a device that is already paired ("It is already paired").
pub const REFUSED_ALREADY_PAIRED: &str = "Ya está emparejado";

/// Scanning for devices with the adapter off ("Bluetooth is off").
pub const REFUSED_NOT_POWERED: &str = "El Bluetooth está apagado";

/// Scanning a service that has nothing to scan ("There is nothing to look
/// for").
pub const REFUSED_NOTHING_TO_SCAN: &str = "No hay nada que buscar";

/// Joining a Wi-Fi network with the radio off ("Wi-Fi is off").
pub const REFUSED_WIFI_OFF: &str = "El Wi-Fi está apagado";

/// Turning Wi-Fi on under a hardware block ("Wi-Fi is blocked by the
/// hardware").
pub const REFUSED_HARDWARE: &str = "El Wi-Fi está bloqueado por el hardware";

/// A profile the daemon does not offer ("That profile does not exist").
pub const REFUSED_NO_PROFILE: &str = "Ese perfil no existe";

/// Cycling with nothing to cycle to ("There is no other profile").
pub const REFUSED_NOTHING_TO_CYCLE: &str = "No hay otro perfil";

// The on-screen display (CEL-2-C).

/// The level the on-screen display shows beside its bar ("60 %"), written
/// as the suite writes a percentage: the number, a space, the sign.
#[must_use]
pub fn osd_percent(percent: u8) -> String {
    format!("{percent} %")
}

// The Volume and Brightness pieces and their sheet (CEL-2-C).

/// The accessible name of the bar's Volume piece and the sheet's heading
/// ("Volume").
pub const PIECE_VOLUME: &str = "Volumen";

/// The accessible name of the bar's Brightness piece and the sheet's heading
/// ("Brightness").
pub const PIECE_BRIGHTNESS: &str = "Brillo";

/// The name of a monitor that shares its model with another, with its
/// connector to tell them apart ("LG ULTRAGEAR+ (DP-1)").
#[must_use]
pub fn monitor_with_connector(name: &str, connector: &str) -> String {
    format!("{name} ({connector})")
}

/// The sheet's heading for the microphone's row ("Microphone").
pub const MICROPHONE: &str = "Micrófono";

/// The volume sheet's heading of the output devices ("Output").
pub const AUDIO_OUTPUT_DEVICE: &str = "Salida";

/// The volume sheet's heading of the input devices ("Input").
pub const AUDIO_INPUT_DEVICE: &str = "Entrada";

/// The volume sheet's heading of the applications that play sound
/// ("Applications").
pub const AUDIO_APPS: &str = "Aplicaciones";

/// The line under that heading while no application plays sound ("No
/// application is playing").
pub const AUDIO_NO_APPS: &str = "Ninguna aplicación suena";

/// The accessible state of the bar's Volume piece: the level, or that the
/// output is muted ("Volume, 60 %" / "Volume, muted").
#[must_use]
pub fn bar_volume_state(percent: u8, muted: bool) -> String {
    if muted {
        format!("{PIECE_VOLUME}, silenciado")
    } else {
        format!("{PIECE_VOLUME}, {}", osd_percent(percent))
    }
}

/// The accessible state of the bar's Brightness piece ("Brightness, 60 %").
#[must_use]
pub fn bar_brightness_state(percent: u8) -> String {
    format!("{PIECE_BRIGHTNESS}, {}", osd_percent(percent))
}

// The phone and the bubbles (CEL-2-J).

/// The title of the Phone page, and the accessible name of the bar's phone
/// piece ("Phone").
pub const PAGE_PHONE: &str = "Teléfono";

/// A battery charge as the bar and the page show it ("80 %"), with a
/// no-break space before the sign.
#[must_use]
pub fn charge_percent(level: u8) -> String {
    format!("{level}\u{a0}%")
}

/// The Phone page's only row while no phone is connected
/// ("No phone is connected.").
pub const PHONE_NONE: &str = "No hay ningún teléfono conectado.";

/// The Phone page's battery row; `battery` is the charge when known
/// ("Battery: 80 %", "Battery: unknown").
#[must_use]
pub fn phone_battery(battery: Option<u8>) -> String {
    match battery {
        Some(level) => format!("Batería: {}", charge_percent(level)),
        None => "Batería: desconocida".to_owned(),
    }
}

/// The word beside the battery while it charges ("Charging").
pub const PHONE_CHARGING: &str = "Cargando";

/// The heading of the media section while the phone's player plays
/// ("Playing").
pub const PHONE_PLAYING: &str = "Reproduciendo";

/// The heading of the media section while the player is paused ("Paused").
pub const PHONE_PAUSED: &str = "En pausa";

/// The phone capsule's mirror button and its label ("Whole screen").
pub const PHONE_MIRROR_FULL: &str = "Pantalla completa";
/// The same button while the mirror runs ("Stop the mirror").
pub const PHONE_MIRROR_STOP: &str = "Detener el espejo";
/// The phone capsule's app button and its menu ("One app").
pub const PHONE_MIRROR_APP: &str = "Una app";
/// The label of the capsule's disc and title ("Open Magnetita").
pub const PHONE_OPEN_MAGNETITA: &str = "Abrir Magnetita";
/// The `"Una app"` menu's rows and their details ("Choose on the PC", "Opens
/// Magnetita with the list of apps", "Choose on the phone", "Android asks
/// which app to share").
pub const PHONE_PICK_ON_PC: &str = "Elegir en el PC";
pub const PHONE_PICK_ON_PC_DETAIL: &str = "Abre Magnetita con la lista de apps";
pub const PHONE_PICK_ON_PHONE: &str = "Elegir en el móvil";
pub const PHONE_PICK_ON_PHONE_DETAIL: &str = "Android pregunta qué app compartir";
/// Why `"Elegir en el PC"` is off ("No wireless debugging: turn it on in the
/// phone's developer options").
pub const PHONE_NO_ADB: &str =
    "Sin depuración inalámbrica: actívala en el móvil, en Opciones de desarrollador.";

/// The accessible name of one bubble: it restores the window titled
/// `title`, or the untitled word ("Restore {title}").
#[must_use]
pub fn bubble_restore(title: &str) -> String {
    let title = if title.is_empty() {
        WINDOW_UNTITLED
    } else {
        title
    };
    format!("Restaurar {title}")
}

/// The placeholder of the `Mod+K` selector's search field
/// ("Search minimised windows").
pub const SELECTOR_PLACEHOLDER: &str = "Buscar ventanas minimizadas";

/// The selector's only line while Melibea keeps no window minimised
/// ("No minimised windows.").
pub const SELECTOR_NO_WINDOWS: &str = "No hay ventanas minimizadas.";

/// The selector's only line while Melibea is absent, refused or lost
/// ("Melibea is not available.").
pub const SELECTOR_UNAVAILABLE: &str = "Melibea no está disponible.";

// Media (CEL-2-D).

/// The title of the Media page and the accessible name of the Media piece.
pub const PAGE_MEDIA: &str = "Medios";

/// The Media page's only line while no player is on the bus
/// ("Nothing is playing").
pub const MEDIA_NOTHING_PLAYING: &str = "Nada suena";

/// The Media page's only line while the media duty is off
/// ("Media is off in shell.json").
pub const MEDIA_DUTY_OFF: &str = "Medios está apagado en shell.json";

/// The Media page's only line while the session bus cannot be followed
/// ("Media is not available").
pub const MEDIA_UNAVAILABLE: &str = "Medios no está disponible";

/// The name of the previous-track button ("Previous").
pub const MEDIA_PREVIOUS: &str = "Anterior";

/// The name of the play button, shown while the player is paused ("Play").
pub const MEDIA_PLAY: &str = "Reproducir";

/// The name of the play button, shown while the player plays ("Pause").
pub const MEDIA_PAUSE: &str = "Pausar";

/// The name of the next-track button ("Next").
pub const MEDIA_NEXT: &str = "Siguiente";

/// The title of a track that has none ("Untitled").
pub const MEDIA_UNTITLED: &str = "Sin título";

/// The accessible name of the bar's Media piece: what plays and whether it
/// is playing ("Medios, Artist - Title, reproduciendo").
#[must_use]
pub fn bar_media_name(line: &str, playing: bool) -> String {
    let state = if playing { "reproduciendo" } else { "en pausa" };
    if line.is_empty() {
        format!("{PAGE_MEDIA}, {state}")
    } else {
        format!("{PAGE_MEDIA}, {line}, {state}")
    }
}

/// The title of every notice of the session lock.
pub const NOTICE_LOCK_TITLE: &str = "Bloqueo de sesión";
/// An explicit request met a lock that is not available; `{motivo}` is
/// [`NOTICE_LOCK_WHY_DUTY_OFF`] or [`NOTICE_LOCK_WHY_NOT_PINNED`].
pub const NOTICE_LOCK_UNAVAILABLE: &str = "No se puede bloquear: {motivo}";
/// The reason when the lock's duty is off.
pub const NOTICE_LOCK_WHY_DUTY_OFF: &str = "el bloqueo está desactivado en los ajustes";
/// The reason when the lock's programs are missing or fail their checks.
pub const NOTICE_LOCK_WHY_NOT_PINNED: &str = "faltan los programas del bloqueo";
/// The lock ended without covering the session, and a person had asked.
pub const NOTICE_LOCK_NOT_LOCKED: &str = "No se ha podido bloquear la sesión.";
/// The compositor refused the lock and the retries ran out.
pub const NOTICE_LOCK_REFUSED: &str =
    "El compositor no ha concedido el bloqueo; no se ha suspendido.";
/// A suspend was dropped because the lock was not confirmed in time.
pub const NOTICE_LOCK_NOT_CONFIRMED: &str =
    "El bloqueo no se ha confirmado a tiempo; no se ha suspendido.";
/// The lock died more often than it is started again.
pub const NOTICE_LOCK_RELAUNCH_LIMIT: &str =
    "El bloqueo se ha cerrado varias veces seguidas; usa otra consola para recuperarlo.";
/// The PAM service file is not installed.
pub const NOTICE_PAM_MISSING: &str = "Falta el servicio PAM celestina-lock: el bloqueo cubrirá la pantalla pero no podrá desbloquearse. Instálalo como explica celestina/README.md.";

/// The title and body of a lock notice, chosen by its reason.
#[must_use]
pub fn lock_notice(notice: celestina_shell::lock::Notice) -> (&'static str, String) {
    use celestina_shell::lock::{Notice, Why};
    let body = match notice {
        Notice::Unavailable(why) => NOTICE_LOCK_UNAVAILABLE.replace(
            "{motivo}",
            match why {
                Why::DutyOff => NOTICE_LOCK_WHY_DUTY_OFF,
                Why::NotPinned => NOTICE_LOCK_WHY_NOT_PINNED,
            },
        ),
        Notice::NotLocked => NOTICE_LOCK_NOT_LOCKED.to_owned(),
        Notice::CompositorRefused => NOTICE_LOCK_REFUSED.to_owned(),
        Notice::NotConfirmed => NOTICE_LOCK_NOT_CONFIRMED.to_owned(),
        Notice::RelaunchLimit => NOTICE_LOCK_RELAUNCH_LIMIT.to_owned(),
        Notice::PamMissing => NOTICE_PAM_MISSING.to_owned(),
    };
    (NOTICE_LOCK_TITLE, body)
}

// The overview panel (CEL-2-L).

/// The Desktop tab of the overview ("Desktop").
pub const OVERVIEW_TAB_DESKTOP: &str = "Escritorio";

/// The Shortcuts tab of the overview ("Shortcuts").
pub const OVERVIEW_TAB_SHORTCUTS: &str = "Atajos";

/// Shown when the compositor reports no workspace for this output
/// ("There are no workspaces to show").
pub const OVERVIEW_EMPTY: &str = "No hay espacios de trabajo que mostrar";

/// Shown inside a workspace that holds no window ("Empty"): the overview's
/// strip and the workspaces sheet's row.
pub const WORKSPACE_EMPTY: &str = "Vacío";

/// The title of a window that has none ("Untitled").
pub const OVERVIEW_WINDOW_UNTITLED: &str = "Sin título";

/// What a workspace strip says when windows did not fit the map ("and 3
/// more").
#[must_use]
pub fn overview_hidden(count: usize) -> String {
    format!("y {count} más")
}

/// The accessible name of a window tile: its title and, when it has the
/// focus, that it is the current one.
#[must_use]
pub fn overview_window_name(title: &str, focused: bool) -> String {
    if focused {
        format!("{title}, actual")
    } else {
        title.to_owned()
    }
}

/// The accessible name of a workspace's header in the overview: its label
/// and how many windows it holds ("Espacio 2, 3 ventanas").
#[must_use]
pub fn overview_workspace_name(label: &str, windows: usize) -> String {
    match windows {
        0 => format!("{label}, vacío"),
        n => format!("{label}, {}", window_count(n)),
    }
}

// The overview's Shortcuts mode (CEL-2-L, T7).

/// The title of the group of normal key bindings ("Keyboard shortcuts").
pub const SHORTCUTS_NORMAL_TITLE: &str = "Atajos de teclado";

/// Shown when no niri configuration file exists ("niri's configuration was
/// not found").
pub const SHORTCUTS_MISSING: &str = "No se encontró la configuración de niri";

/// Shown when the configuration exists but cannot be read ("niri's
/// configuration cannot be read").
pub const SHORTCUTS_UNREADABLE: &str = "No se puede leer la configuración de niri";

/// Shown when the configuration is too big to be read ("niri's configuration
/// is too large to show").
pub const SHORTCUTS_TOO_LARGE: &str = "La configuración de niri es demasiado grande para mostrarla";

/// Shown when the configuration is not valid ("niri's configuration cannot
/// be interpreted").
pub const SHORTCUTS_INVALID: &str = "La configuración de niri no se puede interpretar";

/// Shown when the configuration defines no shortcut ("The configuration
/// defines no shortcuts").
pub const SHORTCUTS_EMPTY: &str = "La configuración no define ningún atajo";

/// What a shortcut that runs a shell command does, when its owner gave it no
/// title ("Run a command").
pub const SHORTCUTS_RUN_COMMAND: &str = "Ejecutar un comando";

/// What a shortcut that starts a program does, when its owner gave it no
/// title ("Open kitty"): the application's name, or the program's.
#[must_use]
pub fn shortcuts_open_program(program: &str) -> String {
    format!("Abrir {program}")
}

/// The heading of a binding mode: its name and, when a shortcut enters it,
/// that shortcut ("Mode «resize», entered with Mod+R").
#[must_use]
pub fn shortcuts_mode_heading(name: &str, enter: Option<&str>) -> String {
    match enter {
        Some(chord) => format!("Modo «{name}», se activa con {chord}"),
        None => format!("Modo «{name}»"),
    }
}

// What a binding does, said by the shell for a bind its owner gave no title,
// and the names of the keymap's maps and keys (CEL-D-033).

/// What the niri action `action` does, for the actions that take no argument
/// the words depend on; `None` for an action the shell has no words for.
#[must_use]
pub fn bind_phrase(action: &str) -> Option<&'static str> {
    Some(match action {
        "focus-monitor-left" => "Ir al monitor izquierdo",
        "focus-monitor-down" => "Ir al monitor de abajo",
        "focus-monitor-up" => "Ir al monitor de arriba",
        "focus-monitor-right" => "Ir al monitor derecho",
        "move-column-to-monitor-left" => "Llevar la columna a la izquierda",
        "move-column-to-monitor-down" => "Llevar la columna abajo",
        "move-column-to-monitor-up" => "Llevar la columna arriba",
        "move-column-to-monitor-right" => "Llevar la columna a la derecha",
        "switch-preset-column-width" => "Cambiar ancho prefijado",
        "switch-preset-window-height" => "Cambiar alto prefijado",
        "reset-window-height" => "Restablecer el alto",
        "maximize-column" => "Maximizar la columna",
        "expand-column-to-available-width" => "Ocupar el ancho libre",
        "center-column" => "Centrar la columna",
        "center-visible-columns" => "Centrar las columnas visibles",
        "consume-or-expel-window-left" => "Meter o sacar por la izquierda",
        "consume-or-expel-window-right" => "Meter o sacar por la derecha",
        "consume-window-into-column" => "Meter ventana en la columna",
        "expel-window-from-column" => "Sacar ventana de la columna",
        "toggle-window-floating" => "Alternar flotante",
        "switch-focus-between-floating-and-tiling" => "Foco entre flotante y mosaico",
        "toggle-column-tabbed-display" => "Columna en pestañas",
        "magnify-in" => "Ampliar",
        "magnify-out" => "Reducir",
        "magnify-reset" => "Tamaño normal",
        "minimize-window" => "Minimizar la ventana",
        _ => return None,
    })
}

/// `set-column-width` with a signed percentage ("Width +10 %"); the minus is
/// the typographic one.
#[must_use]
pub fn bind_column_width_step(grows: bool, percent: &str) -> String {
    format!("Ancho {}{percent} %", step_sign(grows))
}

/// `set-window-height` with a signed percentage ("Height +10 %").
#[must_use]
pub fn bind_window_height_step(grows: bool, percent: &str) -> String {
    format!("Alto {}{percent} %", step_sign(grows))
}

fn step_sign(grows: bool) -> char {
    if grows {
        '+'
    } else {
        '\u{2212}'
    }
}

/// `set-column-width` with any other argument ("Change the width").
pub const BIND_SET_COLUMN_WIDTH: &str = "Cambiar el ancho";
/// `set-window-height` with any other argument ("Change the height").
pub const BIND_SET_WINDOW_HEIGHT: &str = "Cambiar el alto";

/// A bind that enters the binding mode whose name is `map` ("Go to the map
/// Zoom").
#[must_use]
pub fn bind_enter_mode(map: &str) -> String {
    format!("Pasar al mapa {map}")
}

/// The name of a binding mode the shell knows; `None` for any other, which
/// shows its own name.
#[must_use]
pub fn keymap_mode_name(mode: &str) -> Option<&'static str> {
    Some(match mode {
        "tools" => "Herramientas",
        "apps" => "Aplicaciones",
        "bubbles" => "Minimizadas",
        "monitor" => "Monitores",
        "size" => "Tamaño",
        "window" => "Ventanas",
        "zoom" => "Lupa",
        _ => return None,
    })
}

/// How a key niri names is written on its chip; `None` for any other, which is
/// written as the configuration has it.
#[must_use]
pub fn key_word(key: &str) -> Option<&'static str> {
    Some(match key {
        "Left" => "←",
        "Right" => "→",
        "Up" => "↑",
        "Down" => "↓",
        "Shift" => "Mayús",
        "Comma" => ",",
        "Period" => ".",
        "Equal" => "=",
        "Minus" => "-",
        "KP_Add" => "Num +",
        "KP_Subtract" => "Num \u{2212}",
        "WheelScrollUp" => "Rueda ↑",
        "WheelScrollDown" => "Rueda ↓",
        "Return" => "Intro",
        "Space" => "Espacio",
        "Escape" => "Esc",
        _ => return None,
    })
}

/// The keymap card of a map with no shortcuts ("This map defines no
/// shortcuts").
pub const KEYMAP_EMPTY: &str = "Este mapa no define atajos";

/// The keymap card's footer, beside the Escape key ("Leave the map").
pub const KEYMAP_EXIT: &str = "Salir del mapa";

/// The keymap card's last line when `n` rows did not fit ("+3 more").
#[must_use]
pub fn keymap_more(n: usize) -> String {
    format!("+{n} más")
}

/// The Capture piece's name, and its menu's subtitle (CEL-I-032).
pub const PIECE_CAPTURE: &str = "Captura";
/// The capture menu's rows: what the keys of the compositor's tools mode do.
pub const CAPTURE_REGION: &str = "Capturar una región";
pub const CAPTURE_WINDOW: &str = "Capturar la ventana";
pub const CAPTURE_SCREEN: &str = "Capturar la pantalla";
pub const CAPTURE_RECORD: &str = "Grabar otra pantalla";
pub const CAPTURE_RECORD_REGION: &str = "Grabar una región";
pub const CAPTURE_RECORD_WINDOW: &str = "Grabar una ventana";
/// The record row while a recording is under way.
pub const CAPTURE_STOP: &str = "Detener la grabación";

/// The recording capsule left of the Island, by its accessible name.
pub const PIECE_RECORDING: &str = "Grabación";
/// The label of the capsule's time: a click brings Selenita's window.
pub const RECORDING_RAISE: &str = "Abrir Selenita";
pub const RECORDING_PAUSE: &str = "Pausar";
pub const RECORDING_RESUME: &str = "Reanudar";
pub const RECORDING_STOP: &str = "Detener y guardar";
pub const RECORDING_DISCARD: &str = "Descartar";
/// The bin's label once a first press armed it.
pub const RECORDING_DISCARD_ARMED: &str = "Pulsa otra vez para borrar la grabación";
/// The spinner's label while the file is being finished.
pub const RECORDING_STOPPING: &str = "Terminando el archivo";
pub const CAPTURE_RECORD_SCREEN: &str = "Grabar esta pantalla";
pub const CAPTURE_COLOR: &str = "Copiar un color";
pub const CAPTURE_TEXT: &str = "Copiar un texto";
pub const CAPTURE_RULER: &str = "Regla de pantalla";

/// The Storage piece's accessible name, and its sheet's subtitle (CEL-I-044).
pub const PIECE_STORAGE: &str = "Almacenamiento";
/// The storage sheet's caption of a drive that is being ejected.
pub const STORAGE_EJECTING: &str = "Expulsando…";
/// The accessible name of the storage sheet's button that opens every drive.
pub const STORAGE_OPEN_EVERY: &str = "Abrir Siderita con todas las unidades";
/// A mounted notice's button.
pub const STORAGE_OPEN: &str = "Abrir";

/// The Peripherals piece's accessible name, and its sheet's subtitle (TUR-1).
pub const PIECE_PERIPHERALS: &str = "Periféricos";
/// The peripherals sheet's button, which opens the Turmalina window.
pub const PERIPHERALS_OPEN: &str = "Abrir Turmalina";
/// The cells of a device with more than one battery, in the sheet's detail
/// line, and what separates them.
pub const PERIPHERAL_CELL_MAIN: &str = "Batería";
pub const PERIPHERAL_CELL_LEFT: &str = "Izq.";
pub const PERIPHERAL_CELL_RIGHT: &str = "Der.";
pub const PERIPHERAL_CELL_CASE: &str = "Estuche";
pub const PERIPHERAL_CELL_SEP: &str = " · ";
/// How a peripheral connects, when the sheet's detail line says so.
pub const PERIPHERAL_USB: &str = "USB";
pub const PERIPHERAL_BLUETOOTH: &str = "Bluetooth";

/// A peripheral behind the receiver `name` ("Receiver Bolt").
#[must_use]
pub fn peripheral_via_receiver(name: &str) -> String {
    format!("Receptor {name}")
}

/// The foot's line naming the peripherals that are off ("DualSense, no
/// connection").
#[must_use]
pub fn peripherals_offline(names: &[&str]) -> String {
    format!("{} sin conexión", names.join(", "))
}

/// A peripheral's accessible name in the bar: its charge, and whether it
/// charges.
#[must_use]
pub fn peripheral_piece_name(name: &str, percent: u8, charging: bool) -> String {
    if charging {
        format!("{name}, cargando, {}", charge_percent(percent))
    } else {
        format!("{name}, batería al {}", charge_percent(percent))
    }
}

/// What a device nobody named is called in a notice.
pub const STORAGE_FALLBACK_NAME: &str = "Disco";
/// The app name of the storage notices.
pub const STORAGE_NOTICE_APP: &str = "Celestina";
/// The notices' buttons.
pub const STORAGE_EJECT: &str = "Expulsar";
pub const STORAGE_RETRY: &str = "Reintentar";
/// The title of the notice that ends an eject.
pub const STORAGE_EJECTED: &str = "Ya puedes quitarlo";
/// The body of a notice about a format udisks cannot mount.
pub const STORAGE_UNRECOGNIZED: &str = "Formato no reconocido";
/// The body of a notice about an encrypted volume (never unlocked here).
pub const STORAGE_ENCRYPTED: &str = "Disco cifrado";

/// The body of a mounted device with one volume.
#[must_use]
pub fn storage_mounted_at(path: &str) -> String {
    format!("Montado en {path}")
}

/// The body of a mounted device with several volumes.
#[must_use]
pub fn storage_volumes_mounted(n: usize) -> String {
    format!("{n} volúmenes montados")
}

/// The body while a device is being ejected.
#[must_use]
pub fn storage_ejecting_body(name: &str) -> String {
    format!("Expulsando {name}…")
}

/// The body of the notice that ends an eject.
#[must_use]
pub fn storage_ejected_body(name: &str) -> String {
    format!("{name} se ha expulsado.")
}

/// The app name of the shell's Bluetooth notices.
pub const BT_NOTICE_APP: &str = "Celestina";

/// The title of the notices that say what a locked session refused.
pub const BT_LOCKED_TITLE: &str = "Mientras estaba bloqueado";

/// The body of one refusal made while locked: who asked and what.
#[must_use]
pub fn bt_locked_body(alias: &str, what: &celestina_shell::bluetooth_files::Refused) -> String {
    use celestina_shell::bluetooth_files::Refused;
    let who = bt_who(alias);
    match what {
        Refused::File(name) if name.is_empty() => {
            format!("{who} intentó enviarte un archivo. Se rechazó.")
        }
        Refused::File(name) => format!("{who} intentó enviarte {name}. Se rechazó."),
        Refused::Pairing => format!("{who} pidió emparejarse. Se rechazó."),
        Refused::Service => format!("{who} pidió un servicio. Se rechazó."),
    }
}

/// The last notice when more than five refusals were made.
#[must_use]
pub fn bt_locked_more(n: usize) -> String {
    format!("y {n} más")
}

/// Who a Bluetooth ask names when the device gave no alias.
const BT_SOMEONE: &str = "Un dispositivo";

/// `alias`, or [`BT_SOMEONE`] when it is empty.
fn bt_who(alias: &str) -> &str {
    if alias.is_empty() {
        BT_SOMEONE
    } else {
        alias
    }
}

/// The body of the step that asks to pair with no code.
pub const BT_AUTHORIZE_BODY: &str =
    "Pide emparejarse sin código. Acepta solo si lo estás conectando tú.";

/// The negative control of the authorization and service steps.
pub const BT_DENY: &str = "No permitir";

/// The control that lets a service of an unpaired device through, once.
pub const BT_ALLOW_ONCE: &str = "Permitir esta vez";

/// The service step's title ("Pixel 8 pide un servicio").
#[must_use]
pub fn bt_service_title(alias: &str) -> String {
    format!("{} pide un servicio", bt_who(alias))
}

/// The service step's label for the name of the service.
pub const BT_SERVICE_LABEL: &str = "Servicio";

/// The service step's state: the device is not paired.
pub const BT_UNPAIRED: &str = "Sin emparejar";

/// The service step's label for the UUID.
pub const BT_UUID_LABEL: &str = "Identificador";

/// What a service is called, by its profile.
#[must_use]
pub fn bt_service_name(service: celestina_shell::bluetooth_files::ServiceName) -> &'static str {
    use celestina_shell::bluetooth_files::ServiceName;
    match service {
        ServiceName::Audio => "Audio",
        ServiceName::Calls => "Llamadas",
        ServiceName::Files => "Envío de archivos",
        ServiceName::Input => "Teclado o ratón",
        ServiceName::Network => "Red",
        ServiceName::Other => "Otro servicio",
    }
}

/// The incoming-file step's title ("Archivo de Pixel 8").
#[must_use]
pub fn bt_push_title(alias: &str) -> String {
    format!("Archivo de {}", bt_who(alias))
}

/// What kind of file a push announces.
#[must_use]
pub fn bt_file_kind(kind: celestina_shell::bluetooth_files::FileKind) -> &'static str {
    use celestina_shell::bluetooth_files::FileKind;
    match kind {
        FileKind::Image => "Imagen",
        FileKind::Video => "Vídeo",
        FileKind::Audio => "Audio",
        FileKind::Pdf => "Documento PDF",
        FileKind::Text => "Texto",
        FileKind::Other => "Archivo",
    }
}

/// The file row's second line ("3,2 MB · Imagen"); the kind alone when the
/// sender announced no size.
#[must_use]
pub fn bt_file_meta(size: Option<u64>, kind: celestina_shell::bluetooth_files::FileKind) -> String {
    match size {
        Some(size) => format!(
            "{} · {}",
            celestina_shell::bluetooth_files::format_size(size),
            bt_file_kind(kind)
        ),
        None => bt_file_kind(kind).to_owned(),
    }
}

/// The incoming-file step's label for where the file goes.
pub const BT_SAVES_IN: &str = "Se guarda en";

/// The folder the file goes to, as the person names it.
pub const BT_DOWNLOADS: &str = "Descargas";

/// The incoming-file step's negative control.
pub const BT_PUSH_REJECT: &str = "Rechazar";

/// The incoming-file step's positive control.
pub const BT_PUSH_ACCEPT: &str = "Aceptar";

/// The line a step ends in when the device withdrew its request.
#[must_use]
pub fn bt_withdrawn(alias: &str) -> String {
    format!("{} lo canceló", bt_who(alias))
}

/// The transfer row's title in the Bluetooth page, and the capsule's name
/// for assistive technology ("Recibiendo foto.jpg").
#[must_use]
pub fn bt_receiving(name: &str) -> String {
    format!("Recibiendo {name}")
}

/// The transfer row's detail: what arrived of what ("1,2 MB de 3,2 MB"); the
/// received part alone when the size is not known.
#[must_use]
pub fn bt_receiving_progress(transferred: u64, size: Option<u64>) -> String {
    use celestina_shell::bluetooth_files::format_size;
    match size {
        Some(size) => format!("{} de {}", format_size(transferred), format_size(size)),
        None => format_size(transferred),
    }
}

/// The transfer row's control.
pub const BT_TRANSFER_CANCEL: &str = POLKIT_CANCEL;

/// The title of the notice of a file that arrived.
pub const BT_RECEIVED_TITLE: &str = "Archivo recibido";

/// The body of the notice of a file that arrived ("foto.jpg · 3,2 MB, en
/// Descargas").
#[must_use]
pub fn bt_received_body(name: &str, size: u64) -> String {
    format!(
        "{name} · {}, en {BT_DOWNLOADS}",
        celestina_shell::bluetooth_files::format_size(size)
    )
}

/// The received-file notice's control that opens the file.
pub const BT_OPEN_FILE: &str = "Abrir";

/// The received-file notice's control that opens the folder.
pub const BT_SHOW_IN_FOLDER: &str = "Mostrar en la carpeta";

/// The title of the notice of a file that did not arrive.
#[must_use]
pub fn bt_not_received_title(name: &str) -> String {
    format!("No se recibió {name}")
}

/// The body of that notice when the file arrived and the folder did not take
/// it.
pub const BT_NOT_SAVED: &str = "No se pudo guardar en Descargas.";

/// The body of that notice: the sender stopped it, or it broke off with no
/// name to say it by.
#[must_use]
pub fn bt_not_received_body(alias: &str) -> String {
    if alias.is_empty() {
        "El envío se interrumpió.".to_owned()
    } else {
        format!("{alias} canceló el envío.")
    }
}

/// The body of a notice about a mount that failed.
#[must_use]
pub fn storage_mount_failed(name: &str) -> String {
    format!("No se pudo montar {name}")
}

/// A device's size in a title ("32 GB", "2 TB"): whole from 10 of a unit up,
/// else one decimal ("9,5 GB").
#[must_use]
pub fn storage_size(bytes: u64) -> String {
    celestina_shell::bluetooth_files::format_size(bytes)
}

/// A device's free space ("19,5 GB", "78 GB"): one decimal, ",0" dropped.
#[must_use]
pub fn storage_free(free_bytes: u64) -> String {
    celestina_shell::bluetooth_files::si_size(free_bytes, f64::INFINITY)
}

/// The caption under a drive's track ("19,5 GB libres").
#[must_use]
pub fn storage_free_caption(free_bytes: u64) -> String {
    format!("{} libres", storage_free(free_bytes))
}

/// What kind of device a drive is, in a row's title.
#[must_use]
pub fn storage_kind_word(kind: celestina_shell::storage::Kind) -> &'static str {
    use celestina_shell::storage::Kind;
    match kind {
        Kind::Usb => "USB",
        Kind::Disk => "Disco externo",
        Kind::Optical => "Disco óptico",
    }
}

/// The title of a device's notice ("USB de 32 GB"); an optical disc has no
/// size in it.
#[must_use]
pub fn storage_title(kind: celestina_shell::storage::Kind, size_bytes: u64) -> String {
    use celestina_shell::storage::Kind;
    match kind {
        Kind::Usb => format!("USB de {}", storage_size(size_bytes)),
        Kind::Disk => format!("Disco externo de {}", storage_size(size_bytes)),
        Kind::Optical => storage_kind_word(kind).to_owned(),
    }
}

/// The dim end of a sheet row's title (" · USB · 32 GB"), after the name.
#[must_use]
pub fn storage_row_tail(kind: celestina_shell::storage::Kind, size_bytes: u64) -> String {
    format!(
        " · {} · {}",
        storage_kind_word(kind),
        storage_size(size_bytes)
    )
}

/// A sheet row's whole title ("KINGSTON · USB · 32 GB").
#[must_use]
pub fn storage_row_title(
    name: &str,
    kind: celestina_shell::storage::Kind,
    size_bytes: u64,
) -> String {
    format!("{name}{}", storage_row_tail(kind, size_bytes))
}

/// The accessible name of a row (it opens the drive in Siderita).
#[must_use]
pub fn storage_open_name(name: &str) -> String {
    format!("Abrir {name} en Siderita")
}

/// The accessible name of a row's eject button.
#[must_use]
pub fn storage_eject_name(name: &str) -> String {
    format!("Expulsar {name}")
}

/// The accessible name of the piece while `mounted` devices are mounted.
#[must_use]
pub fn storage_piece_name(mounted: usize) -> String {
    if mounted == 1 {
        "Almacenamiento: 1 montado".to_owned()
    } else {
        format!("Almacenamiento: {mounted} montados")
    }
}

/// The note under a row whose eject failed: which drive, and why when the
/// reason is one a person can act on.
#[must_use]
pub fn storage_eject_failed(error: celestina_shell::storage::EjectError, name: &str) -> String {
    use celestina_shell::storage::EjectError;
    match error {
        EjectError::Busy => format!("No se puede expulsar: hay archivos abiertos en {name}"),
        EjectError::Denied | EjectError::Gone | EjectError::Failed => {
            format!("No se pudo expulsar {name}")
        }
    }
}

/// The Session piece's accessible name.
pub const PIECE_SESSION: &str = "Sesión";
/// The session menu's rows, in order.
pub const SESSION_LOCK: &str = "Bloquear";
pub const SESSION_SUSPEND: &str = "Suspender";
pub const SESSION_LOG_OUT: &str = "Cerrar sesión";
pub const SESSION_REBOOT: &str = "Reiniciar";
pub const SESSION_POWER_OFF: &str = "Apagar";
/// The session menu's confirmation card: the way back.
pub const SESSION_CANCEL: &str = "Cancelar";
/// The question the confirmation card asks for each dangerous row.
pub const SESSION_ASK_LOG_OUT: &str = "¿Cerrar la sesión? Se cerrarán todas las aplicaciones.";
pub const SESSION_ASK_REBOOT: &str = "¿Reiniciar el equipo ahora?";
pub const SESSION_ASK_POWER_OFF: &str = "¿Apagar el equipo ahora?";

/// A count of windows ("1 window", "3 windows"); one is singular.
#[must_use]
pub fn window_count(n: usize) -> String {
    if n == 1 {
        "1 ventana".to_owned()
    } else {
        format!("{n} ventanas")
    }
}

/// What the workspaces sheet's row says when `n` windows did not fit its
/// icons ("+3").
#[must_use]
pub fn more_windows(n: usize) -> String {
    format!("+{n}")
}

// The launcher's search modes and its window and switch rows (CEL-I-029).

/// The files mode's name, on its chip and its pill.
pub const LAUNCHER_MODE_FILES: &str = "Archivos";
/// The web mode's name.
pub const LAUNCHER_MODE_WEB: &str = "Web";
/// The clipboard mode's name.
pub const LAUNCHER_MODE_CLIPBOARD: &str = "Portapapeles";
/// The emoji mode's name.
pub const LAUNCHER_MODE_EMOJI: &str = "Emoji";

/// What the files mode does, on its row ("Search in your personal folder").
pub const LAUNCHER_MODE_FILES_ABOUT: &str = "Buscar en tu carpeta personal";
/// What the web mode does ("Search the internet with your browser").
pub const LAUNCHER_MODE_WEB_ABOUT: &str = "Buscar en internet con tu navegador";
/// What the clipboard mode does ("Search in what you have copied").
pub const LAUNCHER_MODE_CLIPBOARD_ABOUT: &str = "Buscar en lo que has copiado";
/// What the emoji mode does ("Search an emoji by its name").
pub const LAUNCHER_MODE_EMOJI_ABOUT: &str = "Buscar un emoji por su nombre";

/// The search field's placeholder in the files mode.
pub const LAUNCHER_MODE_FILES_PLACEHOLDER: &str = "Buscar archivos";
/// The placeholder in the web mode.
pub const LAUNCHER_MODE_WEB_PLACEHOLDER: &str = "Buscar en la web";
/// The placeholder in the clipboard mode.
pub const LAUNCHER_MODE_CLIPBOARD_PLACEHOLDER: &str = "Buscar en el portapapeles";
/// The placeholder in the emoji mode.
pub const LAUNCHER_MODE_EMOJI_PLACEHOLDER: &str = "Buscar emoji";

/// The switches' names, which the default search answers without a slash.
pub const SWITCH_NOTIFICATIONS_NAME: &str = "Notificaciones";
pub const SWITCH_DO_NOT_DISTURB_NAME: &str = "No molestar";
pub const SWITCH_ACTIVITY_NAME: &str = "Actividad";
pub const SWITCH_TRAY_NAME: &str = "Bandeja";
pub const SWITCH_SYSMON_NAME: &str = "Sistema";
pub const SWITCH_CLOCK_NAME: &str = "Reloj";

/// The kind of a window's row, first on its right ("Window").
pub const LAUNCHER_DETAIL_WINDOW: &str = "Ventana";
/// Where a minimised window is ("Minimised").
pub const LAUNCHER_DETAIL_MINIMISED: &str = "Minimizada";
/// Before a workspace's number ("Workspace").
pub const LAUNCHER_DETAIL_WORKSPACE: &str = "Espacio";
/// The kind of a switch's row answered by name ("Action").
pub const LAUNCHER_DETAIL_ACTION: &str = "Acción";
/// What opens the web row ("Default browser").
pub const LAUNCHER_DETAIL_BROWSER: &str = "Navegador por defecto";

/// The web mode with nothing typed ("Type what you want to search on the
/// internet").
pub const LAUNCHER_NOTE_WEB: &str = "Escribe lo que quieres buscar en internet";
/// The clipboard mode with the duty off ("The clipboard is off").
pub const LAUNCHER_NOTE_CLIPBOARD_OFF: &str = "El portapapeles está apagado";
/// The clipboard mode while reading is paused ("The clipboard is paused").
pub const LAUNCHER_NOTE_CLIPBOARD_PAUSED: &str = "El portapapeles está en pausa";
/// The clipboard mode with no entry ("The clipboard is empty").
pub const LAUNCHER_NOTE_CLIPBOARD_EMPTY: &str = "El portapapeles está vacío";
/// The files mode with nothing to look for ("Type to search in your
/// personal folder").
pub const LAUNCHER_NOTE_FILES: &str = "Escribe para buscar en tu carpeta personal";
/// The files mode while its answer takes longer than a moment ("Searching
/// files…").
pub const LAUNCHER_NOTE_SEARCHING: &str = "Buscando archivos…";
/// The files mode when the session names no home directory ("Your personal
/// folder cannot be found").
pub const LAUNCHER_NOTE_FILES_UNAVAILABLE: &str = "No se encuentra tu carpeta personal";

/// A window row's detail on workspace `index` ("Window · Workspace 2").
#[must_use]
pub fn launcher_window_on_workspace(index: u8) -> String {
    format!("{LAUNCHER_DETAIL_WINDOW} · {LAUNCHER_DETAIL_WORKSPACE} {index}")
}

/// A minimised window row's detail ("Window · Minimised").
#[must_use]
pub fn launcher_window_minimised() -> String {
    format!("{LAUNCHER_DETAIL_WINDOW} · {LAUNCHER_DETAIL_MINIMISED}")
}

/// A switch row's detail when its name answered: the kind and the command
/// ("Action · /bandeja").
#[must_use]
pub fn launcher_action_detail(command: &str) -> String {
    format!("{LAUNCHER_DETAIL_ACTION} · {command}")
}

/// A mode row's detail: its name and what it does.
#[must_use]
pub fn launcher_mode_detail(name: &str, about: &str) -> String {
    format!("{name} · {about}")
}

// The pending updates in the session menu (CEL-I-043).

/// The Session piece's accessible name while updates wait.
pub const PIECE_SESSION_UPDATES: &str = "Sesión, hay actualizaciones";
/// An update's origin, on its row: the repositories.
pub const UPDATES_OFFICIAL: &str = "Oficial";
/// An update's origin, on its row: the AUR.
pub const UPDATES_AUR: &str = "AUR";
/// The footer button that opens the terminal to update the system
/// (repositories and AUR).
pub const UPDATES_SYSTEM: &str = "Actualizar sistema";
/// The footer button that opens the terminal to update Flatpak.
pub const UPDATES_FLATPAK: &str = "Actualizar Flatpak";
/// An update's origin, on its row and its chip: Flatpak.
pub const UPDATES_ORIGIN_FLATPAK: &str = "Flatpak";
/// The filter chip that lists every origin.
pub const UPDATES_ALL: &str = "Todas";
/// The step's icon button, by name: check again now.
pub const UPDATES_RECHECK: &str = "Comprobar ahora";
/// The step's label line while a check runs.
pub const UPDATES_CHECKING: &str = "Comprobando…";
/// The panel's title when the last check failed.
pub const UPDATES_OFFLINE: &str = "Sin conexión: no se pudo comprobar";
/// The menu's row when there is no good list and the check failed.
pub const UPDATES_NOT_CHECKED: &str = "No se pudo comprobar";
/// The panel's button: check again.
pub const UPDATES_RETRY: &str = "Reintentar";
/// The step's back control.
pub const UPDATES_BACK: &str = "Volver";
/// The step's title when no list is shown.
pub const UPDATES_TITLE: &str = "Actualizaciones";

/// A count of updates ("1 actualización", "3 actualizaciones").
#[must_use]
pub fn updates_count(n: usize) -> String {
    if n == 1 {
        "1 actualización".to_owned()
    } else {
        format!("{n} actualizaciones")
    }
}

/// The label line of a step with one origin: its repository updates.
#[must_use]
pub fn updates_split_repo(n: usize) -> String {
    if n == 1 {
        "1 oficial".to_owned()
    } else {
        format!("{n} oficiales")
    }
}

/// The label line of a step with one origin: its AUR updates.
#[must_use]
pub fn updates_split_aur(n: usize) -> String {
    format!("{n} AUR")
}

/// The label line of a step with one origin: its Flatpak updates.
#[must_use]
pub fn updates_split_flatpak(n: usize) -> String {
    format!("{n} {UPDATES_ORIGIN_FLATPAK}")
}

/// An update's two versions: from and to. With no installed version, or the
/// same one (a Flatpak whose revision changed), only the new one, as a new
/// revision.
#[must_use]
pub fn updates_versions(from: &str, to: &str) -> String {
    if from.is_empty() || from == to {
        format!("{to} · revisión nueva")
    } else {
        format!("{from} \u{2192} {to}")
    }
}

/// How long ago the list was checked, `minutes` ago: "now" under a minute,
/// minutes under an hour, whole hours after.
#[must_use]
pub fn updates_age(minutes: u64) -> String {
    match minutes {
        0 => "Ahora mismo".to_owned(),
        1..=59 => format!("Hace {minutes} min"),
        _ => format!("Hace {} h", minutes / 60),
    }
}

/// When the last failed check ran, `minutes` ago, in the units of
/// [`updates_age`].
#[must_use]
pub fn updates_last_try(minutes: u64) -> String {
    match minutes {
        0 => "Último intento ahora mismo".to_owned(),
        1..=59 => format!("Último intento hace {minutes} min"),
        _ => format!("Último intento hace {} h", minutes / 60),
    }
}

/// The buttons of a live activity on the Island (CEL-D-049): "Cancel",
/// "Silence", "Answer", "Hang up", "Hide", "Move to the bar" and "Return to
/// the Island".
pub const LIVE_CANCEL: &str = "Cancelar";
/// "Stop" a scan, "Go" to a window, "Dismiss", "Restart", and what the kept
/// files can do: "To the phone", "Scan" and "Empty".
pub const LIVE_STOP: &str = "Parar";
pub const LIVE_GO: &str = "Ir";

/// What follows the application's name on a window that asks for attention.
const ATTENTION_TAIL: &str = " pide atención";

/// The application of a window that gives no name.
pub const LIVE_ATTENTION_SOMEONE: &str = "Una ventana";

/// The title of the card of a window of `app` that asks for attention.
#[must_use]
pub fn live_attention(app: &str) -> String {
    format!("{app}{ATTENTION_TAIL}")
}

/// The application named in a [`live_attention`] title.
#[must_use]
pub fn live_attention_app(title: &str) -> &str {
    title.strip_suffix(ATTENTION_TAIL).unwrap_or(title)
}
pub const LIVE_DISMISS: &str = "Descartar";
pub const LIVE_RESTART: &str = "Reiniciar";
/// How long a terminal command has run.
#[must_use]
pub fn live_duration(ms: u64) -> String {
    let seconds = ms / 1000;
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

/// What the title of a terminal command that ended begins with.
const COMMAND_DONE_HEAD: &str = "Terminado: ";

/// The title of a terminal command that ended.
#[must_use]
pub fn live_command_done(label: &str) -> String {
    format!("{COMMAND_DONE_HEAD}{label}")
}

/// Whether `title` is a [`live_command_done`] one.
#[must_use]
pub fn is_live_command_done(title: &str) -> bool {
    title.starts_with(COMMAND_DONE_HEAD)
}

/// How it ended and how long it took.
#[must_use]
pub fn live_command_result(status: u8, took_ms: u64) -> String {
    let took = live_duration(took_ms);
    if status == 0 {
        format!("Bien · {took}")
    } else {
        format!("Error {status} · {took}")
    }
}

/// A pending restart: what its segment says, and its card's two lines.
pub const LIVE_RESTART_SEGMENT: &str = "Reinicia";
pub const LIVE_RESTART_TITLE: &str = "Reinicia para terminar";
pub const LIVE_RESTART_DETAIL: &str = "Kernel nuevo instalado";
pub const LIVE_TO_PHONE: &str = "Al móvil";
pub const LIVE_ANALYZE: &str = "Analizar";
pub const LIVE_EMPTY_FILES: &str = "Vaciar";
/// How many files the tray holds.
#[must_use]
pub fn live_files(count: usize) -> String {
    match count {
        1 => "1 archivo".to_owned(),
        n => format!("{n} archivos"),
    }
}

/// The accessible name of a file of the tray, with whether it is gone.
#[must_use]
pub fn live_file(name: &str, gone: bool) -> String {
    if gone {
        format!("{name}, ya no está")
    } else {
        name.to_owned()
    }
}

/// The notice of a drop that did not fit the tray whole.
pub const FILES_NOTICE_APP: &str = "Celestina";
pub const FILES_FULL_TITLE: &str = "La bandeja está llena";

/// How many files of that drop were left out.
#[must_use]
pub fn files_left_out(count: usize) -> String {
    match count {
        1 => "1 archivo se ha quedado fuera".to_owned(),
        n => format!("{n} archivos se han quedado fuera"),
    }
}
pub const LIVE_MUTE: &str = "Silenciar";
pub const LIVE_ANSWER: &str = "Responder";
/// The title of a call whose caller gave neither name nor number.
pub const LIVE_CALL_UNKNOWN: &str = "Número desconocido";

/// The line under a call, naming the phone.
#[must_use]
pub fn live_call(ringing: bool, phone: &str) -> String {
    let what = if ringing {
        "Llamada entrante"
    } else {
        "En llamada"
    };
    if phone.is_empty() {
        what.to_owned()
    } else {
        format!("{what} en {phone}")
    }
}

/// The name of the microphone's dot and the title of its row.
#[must_use]
pub fn live_mic(who: &str) -> String {
    if who.is_empty() {
        "Se está usando el micrófono".to_owned()
    } else {
        format!("{who} usa el micrófono")
    }
}

/// The title of a camera row.
pub const LIVE_CAMERA: &str = "Cámara en uso";

/// The name of the camera's dot.
#[must_use]
pub fn live_camera(who: &str) -> String {
    format!("{who} usa la cámara")
}

/// Who has the camera and, when known, since when.
#[must_use]
pub fn live_camera_detail(who: &str, since: &str) -> String {
    if since.is_empty() {
        who.to_owned()
    } else {
        format!("{who} · desde las {since}")
    }
}

/// The scan's title, with the name of what is looked at when there is one.
#[must_use]
pub fn live_scan_title(name: Option<&str>) -> String {
    match name {
        Some(name) => format!("Analizando {name}"),
        None => "Analizando".to_owned(),
    }
}

/// How far the scan is; it counts the files before it knows how many.
#[must_use]
pub fn live_scan_detail(done: u64, total: Option<u64>) -> String {
    match total {
        Some(total) => format!("{} de {} archivos", thousands(done), thousands(total)),
        None => "Contando archivos".to_owned(),
    }
}

/// `value` with a point every three digits.
fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    grouped
}

pub const LIVE_MIC_MUTED: &str = "Silenciado";
pub const LIVE_MIC_MUTE: &str = "Silenciar micrófono";
pub const LIVE_MIC_UNMUTE: &str = "Activar micrófono";
pub const LIVE_SCREEN: &str = "Se está compartiendo la pantalla";
pub const LIVE_SCREEN_STOP: &str = "Dejar de compartir";
/// The minimized windows the Island keeps ("Kept windows").
pub const LIVE_WINDOWS: &str = "Ventanas guardadas";
/// What the slot under the Island says of what is dragged near it.
pub const LIVE_DROP: &str = "Suelta para guardar";
pub const LIVE_HANG_UP: &str = "Colgar";
pub const LIVE_HIDE: &str = "Ocultar";
pub const LIVE_TO_BAR: &str = "Pasar a la barra";
pub const LIVE_TO_ISLAND: &str = "Devolver a la Isla";
/// The "En vivo" page, its empty note and where a row's activity shows.
pub const PAGE_LIVE: &str = "En vivo";
pub const LIVE_EMPTY: &str = "Nada en curso";
pub const LIVE_IN_ISLAND: &str = "en la Isla";
pub const LIVE_IN_BAR: &str = "en la barra";
pub const LIVE_HIDDEN: &str = "oculto";

/// The title of the "En vivo" sheet opened from one activity's capsule: what
/// kind of thing it is.
#[must_use]
pub fn live_kind_title(kind: celestina_shell::live::Kind) -> &'static str {
    use celestina_shell::live::Kind;
    match kind {
        Kind::Call => "Llamada",
        Kind::Attention => "Aviso",
        Kind::Recording => "Grabación",
        Kind::Transfer => "Transferencia",
        Kind::Scan => "Análisis",
        Kind::Eject => "Expulsión",
        Kind::Progress => "En curso",
        Kind::Command => "Comando",
        Kind::Restart => "Reinicio",
        Kind::Files => "Archivos",
        Kind::Music => "Música",
        Kind::Windows => "Ventanas",
    }
}

/// How many live activities found no side ("+1").
#[must_use]
pub fn live_more(count: usize) -> String {
    format!("+{count}")
}

/// The accessible name of that count ("1 more live").
#[must_use]
pub fn live_more_name(count: usize) -> String {
    format!("{count} más en vivo")
}

#[cfg(test)]
mod updates_copy_tests {
    use super::*;

    #[test]
    fn updates_count_singular_and_plural() {
        assert_eq!(updates_count(1), "1 actualización");
        assert_eq!(updates_count(3), "3 actualizaciones");
        assert_eq!(updates_count(132), "132 actualizaciones");
        assert_eq!(updates_split_repo(11), "11 oficiales");
        assert_eq!(updates_split_repo(1), "1 oficial");
        assert_eq!(updates_split_aur(3), "3 AUR");
        assert_eq!(updates_split_flatpak(3), "3 Flatpak");
    }

    #[test]
    fn versions_say_new_revision_when_there_is_nothing_to_compare() {
        assert_eq!(updates_versions("1:1.2-1", "1:1.3-1"), "1:1.2-1 → 1:1.3-1");
        assert_eq!(updates_versions("", "24.08"), "24.08 · revisión nueva");
        assert_eq!(updates_versions("24.08", "24.08"), "24.08 · revisión nueva");
    }

    #[test]
    fn the_step_names() {
        assert_eq!(UPDATES_SYSTEM, "Actualizar sistema");
        assert_eq!(UPDATES_FLATPAK, "Actualizar Flatpak");
        assert_eq!(UPDATES_ORIGIN_FLATPAK, "Flatpak");
        assert_eq!(UPDATES_ALL, "Todas");
        assert_eq!(UPDATES_RECHECK, "Comprobar ahora");
        assert_eq!(UPDATES_CHECKING, "Comprobando…");
    }

    #[test]
    fn updates_age_units() {
        assert_eq!(updates_age(0), "Ahora mismo");
        assert_eq!(updates_age(1), "Hace 1 min");
        assert_eq!(updates_age(12), "Hace 12 min");
        assert_eq!(updates_age(59), "Hace 59 min");
        assert_eq!(updates_age(60), "Hace 1 h");
        assert_eq!(updates_age(125), "Hace 2 h");
        assert_eq!(updates_last_try(0), "Último intento ahora mismo");
        assert_eq!(updates_last_try(2), "Último intento hace 2 min");
        assert_eq!(updates_last_try(59), "Último intento hace 59 min");
        assert_eq!(updates_last_try(60), "Último intento hace 1 h");
        assert_eq!(updates_last_try(125), "Último intento hace 2 h");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vacio_is_the_empty_workspaces_copy() {
        assert_eq!(WORKSPACE_EMPTY, "Vacío");
        assert_eq!(more_windows(3), "+3");
        assert_eq!(more_windows(12), "+12");
    }

    #[test]
    fn window_count_is_singular_for_one() {
        assert_eq!(window_count(1), "1 ventana");
        assert_eq!(window_count(3), "3 ventanas");
        assert_eq!(window_count(0), "0 ventanas");
        for n in [1, 3] {
            assert_eq!(
                overview_workspace_name("web", n),
                format!("web, {}", window_count(n))
            );
        }
    }

    /// One bind, as the configuration's reader would hand it over.
    fn bound(action: &str, args: &[&str]) -> String {
        let bind = celestina_shell::keybinds::Bind {
            chord: "X".to_owned(),
            title: None,
            action: action.to_owned(),
            program: (action == "spawn")
                .then(|| args.first().map(|program| (*program).to_owned()))
                .flatten(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        };
        crate::keymap::describe::bind_label(&bind, &crate::keymap::describe::AppNames::default())
    }

    #[test]
    fn every_action_of_the_phrase_table_has_its_words() {
        let table: [(&str, &[&str], &str); 38] = [
            ("focus-monitor-left", &[], "Ir al monitor izquierdo"),
            ("focus-monitor-down", &[], "Ir al monitor de abajo"),
            ("focus-monitor-up", &[], "Ir al monitor de arriba"),
            ("focus-monitor-right", &[], "Ir al monitor derecho"),
            (
                "move-column-to-monitor-left",
                &[],
                "Llevar la columna a la izquierda",
            ),
            (
                "move-column-to-monitor-down",
                &[],
                "Llevar la columna abajo",
            ),
            ("move-column-to-monitor-up", &[], "Llevar la columna arriba"),
            (
                "move-column-to-monitor-right",
                &[],
                "Llevar la columna a la derecha",
            ),
            ("switch-preset-column-width", &[], "Cambiar ancho prefijado"),
            ("switch-preset-window-height", &[], "Cambiar alto prefijado"),
            ("reset-window-height", &[], "Restablecer el alto"),
            ("set-column-width", &["+10%"], "Ancho +10 %"),
            ("set-column-width", &["-10%"], "Ancho \u{2212}10 %"),
            ("set-column-width", &["800"], "Cambiar el ancho"),
            ("set-window-height", &["+10%"], "Alto +10 %"),
            ("set-window-height", &["-10%"], "Alto \u{2212}10 %"),
            ("set-window-height", &["800"], "Cambiar el alto"),
            ("maximize-column", &[], "Maximizar la columna"),
            (
                "expand-column-to-available-width",
                &[],
                "Ocupar el ancho libre",
            ),
            ("center-column", &[], "Centrar la columna"),
            (
                "center-visible-columns",
                &[],
                "Centrar las columnas visibles",
            ),
            (
                "consume-or-expel-window-left",
                &[],
                "Meter o sacar por la izquierda",
            ),
            (
                "consume-or-expel-window-right",
                &[],
                "Meter o sacar por la derecha",
            ),
            (
                "consume-window-into-column",
                &[],
                "Meter ventana en la columna",
            ),
            (
                "expel-window-from-column",
                &[],
                "Sacar ventana de la columna",
            ),
            ("toggle-window-floating", &[], "Alternar flotante"),
            (
                "switch-focus-between-floating-and-tiling",
                &[],
                "Foco entre flotante y mosaico",
            ),
            ("toggle-column-tabbed-display", &[], "Columna en pestañas"),
            ("magnify-in", &[], "Ampliar"),
            ("magnify-out", &[], "Reducir"),
            ("magnify-reset", &[], "Tamaño normal"),
            ("minimize-window", &[], "Minimizar la ventana"),
            ("enter-binding-mode", &["zoom"], "Pasar al mapa Lupa"),
            ("enter-binding-mode", &["games"], "Pasar al mapa games"),
            ("spawn", &["kitty"], "Abrir kitty"),
            ("spawn-sh", &["true"], "Ejecutar un comando"),
            ("focus-column-left", &[], "focus-column-left"),
            ("quit", &[], "quit"),
        ];
        for (action, args, words) in table {
            assert_eq!(bound(action, args), words, "{action} {args:?}");
        }
    }

    #[test]
    fn every_map_has_its_name() {
        use crate::keymap::describe::mode_name;
        let names: Vec<String> = [
            "tools", "apps", "bubbles", "monitor", "size", "window", "zoom", "games",
        ]
        .into_iter()
        .map(mode_name)
        .collect();
        assert_eq!(
            names,
            [
                "Herramientas",
                "Aplicaciones",
                "Minimizadas",
                "Monitores",
                "Tamaño",
                "Ventanas",
                "Lupa",
                "games",
            ]
        );
    }

    #[test]
    fn a_chord_is_its_keys_words_joined_by_a_space() {
        use crate::keymap::describe::chord_label;
        for (chord, words) in [
            ("Left", "←"),
            ("Right", "→"),
            ("Up", "↑"),
            ("Down", "↓"),
            ("Shift", "Mayús"),
            ("Comma", ","),
            ("Period", "."),
            ("Equal", "="),
            ("Minus", "-"),
            ("KP_Add", "Num +"),
            ("KP_Subtract", "Num \u{2212}"),
            ("WheelScrollUp", "Rueda ↑"),
            ("WheelScrollDown", "Rueda ↓"),
            ("Return", "Intro"),
            ("Space", "Espacio"),
            ("Escape", "Esc"),
            ("Q", "Q"),
            ("Shift+Left", "Mayús ←"),
            ("Ctrl+KP_Subtract", "Ctrl Num \u{2212}"),
            ("Mod+Shift+Comma", "Mod Mayús ,"),
        ] {
            assert_eq!(chord_label(chord), words, "{chord}");
        }
    }

    #[test]
    fn the_session_menu_copy_is_pinned() {
        assert_eq!(PIECE_SESSION, "Sesión");
        assert_eq!(
            [
                SESSION_LOCK,
                SESSION_SUSPEND,
                SESSION_LOG_OUT,
                SESSION_REBOOT,
                SESSION_POWER_OFF,
                SESSION_CANCEL
            ],
            [
                "Bloquear",
                "Suspender",
                "Cerrar sesión",
                "Reiniciar",
                "Apagar",
                "Cancelar"
            ]
        );
        assert_eq!(
            SESSION_ASK_LOG_OUT,
            "¿Cerrar la sesión? Se cerrarán todas las aplicaciones."
        );
        assert_eq!(SESSION_ASK_REBOOT, "¿Reiniciar el equipo ahora?");
        assert_eq!(SESSION_ASK_POWER_OFF, "¿Apagar el equipo ahora?");
    }

    #[test]
    fn names_cover_their_ranges_and_nothing_outside() {
        for weekday in 0..7 {
            assert!(!weekday_short(weekday).is_empty());
            assert_eq!(weekday_short(weekday).chars().count(), 3);
            assert_eq!(weekday_initial(weekday).chars().count(), 1);
            assert!(weekday_full(weekday).starts_with(weekday_short(weekday).trim_end_matches('é')));
        }
        assert_eq!(weekday_short(7), "");
        assert_eq!(weekday_initial(200), "");
        assert_eq!(weekday_full(7), "");
        assert_eq!(weekday_short(0), "lun");
        assert_eq!(weekday_full(2), "miércoles");
        for month in 1..=12 {
            assert!(!month_full(month).is_empty());
            assert_eq!(month_short(month).chars().count(), 3);
        }
        assert_eq!(month_full(0), "");
        assert_eq!(month_full(13), "");
        assert_eq!(month_short(0), "");
        assert_eq!(month_short(13), "");
        assert_eq!(month_full(1), "enero");
        assert_eq!(month_short(12), "dic");
    }

    #[test]
    fn the_short_date_and_the_month_title() {
        assert_eq!(short_date(4, 17), "vie 17");
        assert_eq!(short_date(6, 1), "dom 1");
        assert_eq!(month_title(2024, 2), "Febrero de 2024");
        assert_eq!(month_title(2026, 12), "Diciembre de 2026");
        assert_eq!(month_title(2026, 13), " de 2026");
    }

    #[test]
    fn the_system_figures() {
        assert_eq!(bar_sysmon(23, 41), "CPU 23% · RAM 41%");
        assert_eq!(percent(7), "7%");
        assert_eq!(gib(0), "0,0 GiB");
        assert_eq!(gib(1_048_576), "1,0 GiB");
        assert_eq!(gib(4_089_446), "3,9 GiB");
        assert_eq!(gib(u64::MAX), "17592186044416,0 GiB");
        assert_eq!(memory_usage(6_500_000, 16_360_000), "6,2 de 15,6 GiB");
        assert_eq!(celsius(62), "62 °C");
        assert_eq!(celsius(-5), "-5 °C");
        assert_eq!(bar_weather(12), "12°");
        assert_eq!(weather_updated("14:05"), "actualizado 14:05");
        assert_eq!(weather_unread("Madrid"), "Madrid · sin lectura reciente");
        assert_eq!(weather_unread(""), "Sin lectura reciente");
        assert!(WEATHER_NO_PLACE_HINT.contains("botón"));
        assert!(PLACE_NOTICE.contains("Open-Meteo") && PLACE_FAILED.contains("conexión"));
        assert!(WEATHER_NO_PLACE.contains("lugar") && WEATHER_NO_DATA.contains("datos"));
    }

    #[test]
    fn every_open_meteo_code_has_its_words() {
        let words = |codes: &[u8]| -> Vec<&'static str> {
            codes.iter().map(|c| weather_condition(*c)).collect()
        };
        assert_eq!(weather_condition(0), "Despejado");
        assert_eq!(
            words(&[1, 2, 3]),
            ["Mayormente despejado", "Parcialmente nublado", "Nublado"]
        );
        assert_eq!(words(&[45, 48]), ["Niebla", "Niebla"]);
        assert!(words(&[51, 53, 55, 56, 57])
            .iter()
            .all(|w| *w == "Llovizna"));
        assert!(words(&[61, 63, 65, 66, 67]).iter().all(|w| *w == "Lluvia"));
        assert!(words(&[71, 73, 75, 77]).iter().all(|w| *w == "Nieve"));
        assert!(words(&[80, 81, 82]).iter().all(|w| *w == "Chubascos"));
        assert_eq!(
            words(&[85, 86]),
            ["Chubascos de nieve", "Chubascos de nieve"]
        );
        assert!(words(&[95, 96, 99]).iter().all(|w| *w == "Tormenta"));
        // Codes the service does not define are not guessed.
        let defined = [
            0, 1, 2, 3, 45, 48, 51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 71, 73, 75, 77, 80, 81, 82,
            85, 86, 95, 96, 99,
        ];
        for code in 0..=u8::MAX {
            let undetermined = weather_condition(code) == "Sin determinar";
            assert_eq!(undetermined, !defined.contains(&code), "code {code}");
        }
        for code in [
            52, 54, 58, 59, 60, 62, 64, 68, 69, 70, 72, 74, 76, 78, 79, 83, 84, 87, 94, 97,
        ] {
            assert_eq!(weather_condition(code), "Sin determinar", "code {code}");
        }
        assert_eq!(
            weather_condition(celestina_shell::weather::UNKNOWN_CODE),
            "Sin determinar"
        );
    }
    #[test]
    fn every_lock_notice_has_words_and_the_reason_fills_its_place() {
        use celestina_shell::lock::{Notice, Why};
        for notice in [
            Notice::Unavailable(Why::DutyOff),
            Notice::Unavailable(Why::NotPinned),
            Notice::NotLocked,
            Notice::CompositorRefused,
            Notice::NotConfirmed,
            Notice::RelaunchLimit,
            Notice::PamMissing,
        ] {
            let (title, body) = lock_notice(notice);
            assert_eq!(title, NOTICE_LOCK_TITLE);
            assert!(
                !body.is_empty() && !body.contains('{'),
                "{notice:?}: {body}"
            );
        }
        assert!(lock_notice(Notice::Unavailable(Why::DutyOff))
            .1
            .contains(NOTICE_LOCK_WHY_DUTY_OFF));
    }

    #[test]
    fn storage_sizes_are_si_with_a_comma_and_whole_from_ten() {
        assert_eq!(storage_size(31_914_983_424), "32 GB");
        assert_eq!(storage_size(2_000_398_934_016), "2 TB");
        assert_eq!(storage_size(9_500_000_000), "9,5 GB");
        assert_eq!(storage_size(8_000_000_000), "8 GB");
        assert_eq!(storage_size(999_960_000), "1 GB");
        assert_eq!(storage_size(512), "512 B");
        assert_eq!(storage_free(19_500_000_000), "19,5 GB");
        assert_eq!(storage_free(78_000_000_000), "78 GB");
        assert_eq!(storage_free(0), "0 B");
        assert_eq!(storage_free(123_456_000_000), "123,5 GB");
        assert_eq!(storage_free_caption(19_500_000_000), "19,5 GB libres");
    }

    #[test]
    fn storage_notice_texts_carry_the_name_or_path() {
        assert_eq!(
            storage_mounted_at("/run/media/x"),
            "Montado en /run/media/x"
        );
        assert_eq!(storage_volumes_mounted(2), "2 volúmenes montados");
        assert_eq!(storage_ejecting_body("K"), "Expulsando K…");
        assert_eq!(storage_ejected_body("K"), "K se ha expulsado.");
        assert_eq!(storage_mount_failed("K"), "No se pudo montar K");
        assert_eq!(STORAGE_EJECTED, "Ya puedes quitarlo");
    }

    #[test]
    fn storage_titles_name_the_kind_and_the_size() {
        use celestina_shell::storage::Kind;
        assert_eq!(storage_title(Kind::Usb, 31_914_983_424), "USB de 32 GB");
        assert_eq!(
            storage_title(Kind::Disk, 1_000_204_886_016),
            "Disco externo de 1 TB"
        );
        assert_eq!(storage_title(Kind::Optical, 700_000_000), "Disco óptico");
        assert_eq!(
            storage_row_title("KINGSTON", Kind::Usb, 31_914_983_424),
            "KINGSTON · USB · 32 GB"
        );
        assert_eq!(
            storage_row_tail(Kind::Disk, 1_000_204_886_016),
            " · Disco externo · 1 TB"
        );
    }

    #[test]
    fn peripheral_texts_read_as_the_preview_does() {
        assert_eq!(PIECE_PERIPHERALS, "Periféricos");
        assert_eq!(PERIPHERALS_OPEN, "Abrir Turmalina");
        assert_eq!(peripheral_via_receiver("Bolt"), "Receptor Bolt");
        assert_eq!(
            peripherals_offline(&["DualSense"]),
            "DualSense sin conexión"
        );
        assert_eq!(
            peripheral_piece_name("MX Keys S", 14, true),
            "MX Keys S, cargando, 14\u{a0}%"
        );
    }

    #[test]
    fn storage_names_and_failure_notes_carry_the_device() {
        use celestina_shell::storage::EjectError;
        assert_eq!(PIECE_STORAGE, "Almacenamiento");
        assert_eq!(storage_open_name("KINGSTON"), "Abrir KINGSTON en Siderita");
        assert_eq!(storage_eject_name("KINGSTON"), "Expulsar KINGSTON");
        assert_eq!(storage_piece_name(1), "Almacenamiento: 1 montado");
        assert_eq!(storage_piece_name(2), "Almacenamiento: 2 montados");
        assert_eq!(
            storage_eject_failed(EjectError::Busy, "KINGSTON"),
            "No se puede expulsar: hay archivos abiertos en KINGSTON"
        );
        for other in [EjectError::Denied, EjectError::Gone, EjectError::Failed] {
            assert_eq!(
                storage_eject_failed(other, "KINGSTON"),
                "No se pudo expulsar KINGSTON"
            );
        }
        assert_eq!([STORAGE_EJECTING, STORAGE_OPEN], ["Expulsando…", "Abrir"]);
    }

    /// Every Bluetooth ask string equals the design's text (spec §4.2, §4.4,
    /// §4.5), with the sender's name where it goes.
    #[test]
    fn copy_matches_the_spec() {
        use celestina_shell::bluetooth_files::{FileKind, ServiceName};
        assert_eq!(bt_pair_title("Pixel 8"), "Emparejar Pixel 8");
        assert_eq!(
            BT_AUTHORIZE_BODY,
            "Pide emparejarse sin c\u{f3}digo. Acepta solo si lo est\u{e1}s conectando t\u{fa}."
        );
        assert_eq!([BT_DENY, STEP_PAIR], ["No permitir", "Emparejar"]);
        assert_eq!(bt_service_title("Pixel 8"), "Pixel 8 pide un servicio");
        assert_eq!(bt_service_title(""), "Un dispositivo pide un servicio");
        assert_eq!(
            [
                BT_SERVICE_LABEL,
                STEP_DETAIL_STATE,
                BT_UNPAIRED,
                BT_UUID_LABEL
            ],
            ["Servicio", "Estado", "Sin emparejar", "Identificador"]
        );
        assert_eq!(BT_ALLOW_ONCE, "Permitir esta vez");
        let services = [
            (ServiceName::Audio, "Audio"),
            (ServiceName::Calls, "Llamadas"),
            (ServiceName::Files, "Env\u{ed}o de archivos"),
            (ServiceName::Input, "Teclado o rat\u{f3}n"),
            (ServiceName::Network, "Red"),
            (ServiceName::Other, "Otro servicio"),
        ];
        for (service, name) in services {
            assert_eq!(bt_service_name(service), name);
        }
        assert_eq!(bt_push_title("Pixel 8"), "Archivo de Pixel 8");
        let kinds = [
            (FileKind::Image, "Imagen"),
            (FileKind::Video, "V\u{ed}deo"),
            (FileKind::Audio, "Audio"),
            (FileKind::Pdf, "Documento PDF"),
            (FileKind::Text, "Texto"),
            (FileKind::Other, "Archivo"),
        ];
        for (kind, name) in kinds {
            assert_eq!(bt_file_kind(kind), name);
        }
        assert_eq!(
            bt_file_meta(Some(3_200_000), FileKind::Image),
            "3,2 MB \u{b7} Imagen"
        );
        assert_eq!(bt_file_meta(None, FileKind::Pdf), "Documento PDF");
        assert_eq!(
            [BT_SAVES_IN, BT_DOWNLOADS, BT_PUSH_REJECT, BT_PUSH_ACCEPT],
            ["Se guarda en", "Descargas", "Rechazar", "Aceptar"]
        );
        assert_eq!(bt_withdrawn("Pixel 8"), "Pixel 8 lo cancel\u{f3}");
        assert_eq!(BT_TRANSFER_CANCEL, "Cancelar");
        assert_eq!(BT_RECEIVED_TITLE, "Archivo recibido");
        assert_eq!(
            bt_received_body("foto.jpg", 3_200_000),
            "foto.jpg \u{b7} 3,2 MB, en Descargas"
        );
        assert_eq!(
            [BT_OPEN_FILE, BT_SHOW_IN_FOLDER],
            ["Abrir", "Mostrar en la carpeta"]
        );
        assert_eq!(
            bt_not_received_title("foto.jpg"),
            "No se recibi\u{f3} foto.jpg"
        );
        assert_eq!(
            bt_not_received_body("Pixel 8"),
            "Pixel 8 cancel\u{f3} el env\u{ed}o."
        );
        assert_eq!(
            bt_not_received_body(""),
            "El env\u{ed}o se interrumpi\u{f3}."
        );
    }
}
