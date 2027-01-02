// language-contract: product-copy
//! The words a person reads in Berilo: the one file of product copy
//! (Spanish). Every other file is English. Its own package: `berilo` stays
//! under the crate size cap.

#![forbid(unsafe_code)]

use berilo_dark::SiteDark;
use berilo_settings::{ActionId, SectionWords, Words};
use berilo_settings_ui::{KeyNames, ListData, ListRow, ListWords, Texts};

/// The notice of a full-screen page, after the site's name.
pub const FULLSCREEN_IS_ON: &str = "está en pantalla completa";
pub const FULLSCREEN_HOW: &str = "Pulsa Esc para salir";
/// The image zoom's badge, buttons and answers (BER-30).
pub const ZOOM_NATURAL: &str = "tamaño real";
pub const ZOOM_SEARCHING: &str = "Buscando el original…";
pub const ZOOM_ORIGINAL: &str = "Original";
pub const ZOOM_KEY_COPY: &str = "copiar";
pub const ZOOM_KEY_SAVE: &str = "guardar";
pub const ZOOM_COPY: &str = "Copiar";
pub const ZOOM_SAVE_ORIGINAL: &str = "Guardar original";
pub const ZOOM_UNPIN: &str = "Soltar";
pub const ZOOM_PINNED: &str = "Fijado · Esc cierra";
pub const ZOOM_COPIED: &str = "Copiado";
pub const ZOOM_SAVED: &str = "Guardado en Descargas";
pub const ZOOM_SAVED_ELSEWHERE: &str = "Guardado";
pub const ZOOM_FAILED: &str = "No se pudo bajar el original";
pub const ZOOM_RETRY: &str = "reintentar";
pub const ZOOM_PARTS: &str = "Vídeo por partes: no se puede guardar";
pub const ZOOM_KEY_COPY_ADDRESS: &str = "copiar dirección";
pub const ZOOM_COPY_ADDRESS: &str = "Copiar dirección";
pub const ZOOM_SAVE: &str = "Guardar";
pub const ZOOM_MUTED: &str = "sin sonido";
pub const ZOOM_PAUSE: &str = "Pausa";
pub const ZOOM_PLAY: &str = "Reproducir";

/// The capsule of a video key (speed and skips).
pub const VIDEO_NORMAL_SPEED: &str = "Velocidad normal";

/// A speed given in quarters: `1,25×`.
pub fn video_rate(quarters: u8) -> String {
    let rest = ["", ",25", ",5", ",75"][usize::from(quarters % 4)];
    format!("{}{rest}\u{d7}", quarters / 4)
}

pub fn video_skip(forward: bool, seconds: u8) -> String {
    let sign = if forward { '+' } else { '\u{2212}' };
    format!("{sign}{seconds} s")
}

/// The floating video window, its controls and what the tab says of it.
pub const FLOAT_RETURN: &str = "Volver a la pestaña";
pub const FLOAT_CLOSE: &str = "Cerrar";
pub const FLOAT_PAUSE: &str = "Pausa";
pub const FLOAT_PLAY: &str = "Reproducir";
pub const FLOAT_MUTE: &str = "Silenciar";
pub const FLOAT_UNMUTE: &str = "Activar sonido";
/// The address bar's button while the tab's video floats.
pub const FLOAT_BRING: &str = "Traer el vídeo";
/// Its request: the address bar's button while a video plays, and the page
/// menu's row.
pub const FLOAT_ASK: &str = "Ventana flotante";
pub const FLOAT_ASK_ROW: &str = "Vídeo en ventana flotante";
/// Where the video was, and the button that brings it back.
pub const FLOAT_HELD: &str = "El vídeo está en la ventana flotante";
pub const FLOAT_BRING_HERE: &str = "Traerlo aquí";
pub const FLOAT_PAGE_CHANGED: &str = "La página cambió: se cerró la ventanita";

pub fn float_skip(forward: bool, seconds: u8) -> String {
    let way = if forward { "Adelante" } else { "Atrás" };
    format!("{way} {seconds} s")
}

pub fn float_time(at: &str, length: &str) -> String {
    format!("{at} / {length}")
}

/// The link capsule names these addresses instead of showing them.
pub const LINK_RUNS_CODE: &str = "Ejecuta código de esta página (javascript:)";
pub const LINK_HOLDS_DATA: &str = "Abre datos escritos en el propio enlace (data:)";

/// The application's name, in the window's title.
pub const APP_NAME: &str = "Berilo";

/// The glance's button that turns it into a tab of its own.
pub const GLANCE_OPEN_AS_TAB: &str = "Abrir como pestaña";
pub const GLANCE_CLOSE: &str = "Cerrar (Esc)";
/// The page menu's row that searches the selection in a glance.
pub const PAGE_SEARCH_GLANCE: &str = "Buscar en un vistazo";

/// The page area once the engine stopped because a page ran outside its
/// sandbox (threat model 4.1).
pub const ENGINE_STOPPED: &str =
    "El navegador se ha detenido: el aislamiento de las páginas no funciona.";

// The window and its sidebar (preview section 1). Strings marked "derived"
// are not in the approved preview and follow its wording.

pub const NEW_TAB: &str = "Nueva pestaña";
/// The tab preview's badge on a sleeping tab.
pub const TAB_ASLEEP: &str = "Dormida";
pub const CLOSE_TAB: &str = "Cerrar pestaña";
pub const BACK: &str = "Atrás";
pub const FORWARD: &str = "Adelante";
pub const RELOAD: &str = "Recargar";
/// What a mouse gesture would do, where the bar has no words for it.
pub const NEW_TAB_GESTURE: &str = "Pestaña nueva";
pub const NO_GESTURE: &str = "Gesto sin acción";
pub const NEXT_PAGE: &str = "Página siguiente";
pub const PREV_PAGE: &str = "Página anterior";
pub const NO_NEXT_PAGE: &str = "No encuentro la página siguiente";
pub const NO_PREV_PAGE: &str = "No encuentro la página anterior";
pub const LOAD_MORE: &str = "Cargar más";
pub const LOADING_MORE: &str = "Cargo más";
pub const NO_LOAD_MORE: &str = "No encuentro el botón de cargar más";
pub const FORGOT_PAGER: &str = "Olvidado: volveré a preguntar";

/// The question over a page with several controls.
pub fn pager_ask(count: usize) -> String {
    format!("¿Cuál es? Clic o 1–{count} · Esc cancela")
}
pub const ZOOM_PAUSED: &str = "Ampliador en pausa";
pub const ZOOM_RESUMED: &str = "Ampliador activo";
pub const ZOOM_OFF: &str = "El ampliador está apagado en Ajustes";
pub const SEARCH_PLACEHOLDER: &str = "Busca o escribe una dirección";
pub const SLEEP_SPACE: &str = "Dormir el espacio";
pub const DOWNLOADS: &str = "Descargas";
pub const SETTINGS: &str = "Ajustes";
pub const NEW_SPACE: &str = "Nuevo espacio";
/// The name of the space a profile starts with, and of any saved without one.
pub const DEFAULT_SPACE: &str = "Predeterminado";
pub const UNDO: &str = "Deshacer";
pub const EMPTY_SPACE: &str = "Espacio vacío";

pub const SPACE_SLEEP: &str = "Dormir";
pub const SPACE_EDIT: &str = "Editar";
pub const SPACE_EDIT_ANY: &str = "Editar espacio";

// Context menus (derived).
pub const MENU_CLOSE: &str = "Cerrar";
pub const MENU_SLEEP: &str = "Dormir";
pub const MENU_DUPLICATE: &str = "Duplicar";
pub const MENU_MOVE_TO_SPACE: &str = "Mover a espacio";
pub const MENU_PIN: &str = "Fijar";
pub const MENU_UNPIN: &str = "Desfijar";
pub const MENU_DELETE_SPACE: &str = "Borrar espacio";
pub const DELETE: &str = "Borrar";
pub fn delete_space_title(name: &str) -> String {
    format!("¿Borrar el espacio «{name}»?")
}
pub fn delete_space_body(tabs: usize) -> String {
    match tabs {
        0 => "No tiene pestañas.".to_owned(),
        1 => "Se cierra su pestaña.".to_owned(),
        n => format!("Se cierran sus {n} pestañas."),
    }
}

// The page's menu.
pub const PAGE_OPEN_LINK: &str = "Abrir enlace en pestaña nueva";
pub const PAGE_MIDDLE_CLICK: &str = "Clic central";
pub const PAGE_OPEN_IN_SPACE: &str = "Abrir enlace en otro espacio…";
pub const PAGE_OPEN_IN_PROFILE: &str = "Abrir enlace en otro perfil…";
pub const PAGE_COPY_LINK: &str = "Copiar dirección del enlace";
pub const PAGE_OPEN_IMAGE: &str = "Abrir imagen en pestaña nueva";
pub const PAGE_SAVE_IMAGE: &str = "Guardar imagen…";
pub const PAGE_COPY_IMAGE: &str = "Copiar imagen";
pub const PAGE_COPY_IMAGE_URL: &str = "Copiar dirección de la imagen";
pub const PAGE_CUT: &str = "Cortar";
pub const PAGE_COPY: &str = "Copiar";
pub const PAGE_PASTE: &str = "Pegar";
pub const PAGE_SELECT_ALL: &str = "Seleccionar todo";
pub const PAGE_BACK: &str = "Atrás";
pub const PAGE_FORWARD: &str = "Adelante";
pub const PAGE_RELOAD: &str = "Recargar";
pub const PAGE_PRINT: &str = "Imprimir…";
pub const PAGE_COPY_URL: &str = "Copiar dirección de la página";
pub const PAGE_FORGET_PAGER: &str = "Olvidar el paginador de esta página";

// Send to phone.
pub const PAGE_SEND_IMAGE: &str = "Enviar imagen al teléfono";
pub const PAGE_SEND_PAGE: &str = "Enviar página al teléfono";
pub const PAGE_SEND_LINK: &str = "Enviar enlace al teléfono";
pub const PHONE_NONE: &str = "No hay ningún teléfono conectado";

/// A row of the submenu when several phones are connected.
pub fn phone_send_to(name: &str) -> String {
    format!("Enviar a {name}")
}

pub fn phone_image_sent(name: &str) -> String {
    format!("Imagen enviada a {name}")
}

pub fn phone_address_copied(name: &str) -> String {
    format!("Dirección copiada en {name}")
}

pub fn phone_failed(name: &str) -> String {
    format!("No se pudo enviar a {name}")
}
pub const PAGE_IMAGES: &str = "Descargar las imágenes…";
pub const PAGE_CAPTURE: &str = "Capturar la página entera";

// Full-page capture.
pub const CAPTURING: &str = "Capturando la página…";
pub const CAPTURE_CANCEL: &str = "Cancelar";
/// The captured file's name before the date, as Selenita's own.
pub const CAPTURE_STEM: &str = "Captura";
pub const CAPTURE_LONG: &str = "La página es demasiado larga";
pub const CAPTURE_GREW: &str = "La página creció al capturarla";
pub const CAPTURE_DISCARD: &str = "Descartar";
pub const CAPTURE_OPEN_PART: &str = "Abrir lo capturado";
pub const CAPTURE_NO_SELENITA: &str = "No se pudo abrir Selenita";
pub const CAPTURE_OPEN_FOLDER: &str = "Abrir carpeta";
pub const CAPTURE_CLOSE: &str = "Cerrar";
pub const CAPTURE_BUSY: &str = "Ya hay una captura en marcha";
pub const CAPTURE_FAILED: &str = "No se pudo capturar la página";
pub const CAPTURE_TOO_LARGE: &str = "La captura pasa de 64 MB y no se ha guardado";
pub const CAPTURE_INTERRUPTED: &str = "Captura cancelada";
pub const CAPTURE_NOT_SAVED: &str = "No se pudo guardar la captura";

/// `px` written in Spanish: groups of three from five digits on.
fn pixels(px: u32) -> String {
    let digits = px.to_string();
    if digits.len() < 5 {
        return digits;
    }
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{a0}');
        }
        out.push(digit);
    }
    out
}

pub fn capture_cut(taken: u32, of: u32) -> String {
    format!(
        "Se capturaron los primeros {} px de {}.",
        pixels(taken),
        pixels(of)
    )
}

pub fn capture_kept_in(folder: &str) -> String {
    format!("La captura está en {folder}.")
}

// Gallery download.
pub const GALLERY_TITLE: &str = "Imágenes de la página";
pub const GALLERY_SEARCHING: &str = "Buscando imágenes…";
pub const GALLERY_SEARCHING_DETAIL: &str = "Se recorre la página para que carguen las diferidas.";
pub const GALLERY_EMPTY: &str = "No hay imágenes grandes aquí";
pub const GALLERY_EMPTY_DETAIL: &str = "Prueba a bajar el tamaño mínimo.";
pub const GALLERY_ALL: &str = "Todas";
pub const GALLERY_NONE: &str = "Ninguna";
pub const GALLERY_STOP: &str = "Parar";
pub const GALLERY_CANCEL: &str = "Cancelar";
pub const GALLERY_CLOSE: &str = "Cerrar";
pub const GALLERY_CHANGE: &str = "Cambiar…";
pub const GALLERY_OPEN: &str = "Abrir carpeta";
pub const GALLERY_RETRY: &str = "Reintentar";
pub const GALLERY_REFUSED: &str = "Berilo no descarga en esa carpeta";
pub const GALLERY_BUSY: &str = "Ya hay otra descarga de imágenes en marcha";
pub const GALLERY_ELSEWHERE: &str = "También en la isla y en Descargas.";

pub fn gallery_counts(found: usize, chosen: usize) -> String {
    format!("{found} encontradas · {chosen} elegidas")
}

pub fn gallery_size(min: u32) -> String {
    match min {
        0 => "Cualquier tamaño".to_owned(),
        min => format!("Más de {min} px"),
    }
}

pub fn gallery_download(count: usize) -> String {
    format!("Descargar {count}")
}

/// Where a gallery goes, as its footer says it.
pub fn gallery_folder(site: &str, standard: bool) -> String {
    if standard {
        format!("Descargas/{site}")
    } else {
        format!("{site}, en tu carpeta de descargas")
    }
}

pub fn gallery_progress(done: usize, total: usize) -> String {
    format!("Descargando {done} de {total}")
}

pub fn gallery_started(total: usize, folder: &str) -> String {
    format!("Imágenes pedidas: {total}. Carpeta: {folder}")
}

/// Where the images that did make it are, once some did not.
pub fn gallery_rest(done: usize, folder: &str) -> String {
    format!("Las otras {done} están en {folder}.")
}

/// A tile's label: which image of how many, its size and whether it is chosen.
pub fn gallery_image(at: usize, of: usize, size: &str, chosen: bool) -> String {
    let size = if size.is_empty() {
        String::new()
    } else {
        format!(", {size} px")
    };
    let chosen = if chosen { "elegida" } else { "sin elegir" };
    format!("Imagen {at} de {of}{size}, {chosen}")
}

pub fn gallery_finished(done: usize) -> String {
    format!("Imágenes descargadas: {done}")
}

pub fn gallery_failed(failed: usize) -> String {
    format!("Imágenes que no se bajaron: {failed}")
}

pub fn page_search(text: &str, engine: &str) -> String {
    format!("Buscar «{text}» con {engine}")
}

// Space dialog.
pub const EDIT_SPACE_TITLE: &str = "Editar espacio"; // derived
pub const NAME_PLACEHOLDER: &str = "Nombre"; // derived
pub const PROFILE: &str = "Perfil";
pub const PROFILE_HINT: &str = "Cookies y sesiones del perfil";
pub const CANCEL: &str = "Cancelar";
pub const CREATE: &str = "Crear";
pub const SAVE: &str = "Guardar"; // derived

// Profile menu.
pub const NEW_PROFILE: &str = "Nuevo perfil";
pub const OPEN_IN_NEW_WINDOW: &str = "Abrir en ventana nueva";

// Profile dialog, delete confirm and notices.
pub const EDIT_PROFILE: &str = "Editar perfil";
pub const PROFILE_NAME: &str = "Nombre";
pub const PROFILE_COLOUR: &str = "Color";
pub const COLOUR_NAMES: [&str; 6] = ["Azul", "Verde", "Amarillo", "Naranja", "Violeta", "Gris"];
pub const DELETE_PROFILE: &str = "Borrar perfil";
pub const NAME_MISSING: &str = NAME_REQUIRED;
pub const DELETE_OFF_HERE: &str =
    "Es el perfil de esta ventana. Para borrarlo, cambia antes a otro.";
pub const DELETE_OFF_ELSEWHERE: &str = "Está abierto en otra ventana. Ciérrala antes de borrarlo.";
pub const DELETE_LEAD: &str = "Se borra todo lo que guarda y no se puede deshacer:";
pub const DELETE_LOST: [&str; 3] = [
    "Sus cookies y sesiones: tendrás que volver a entrar en cada sitio",
    "Su historial, marcadores, pestañas fijadas y espacios",
    "Sus permisos de sitios y la lista de descargas",
];
pub const DELETE_KEPT: &str = "Los archivos que ya descargaste se quedan en tu carpeta de descargas. Las contraseñas están en tu bóveda y no se tocan.";

pub fn name_taken(x: &str) -> String {
    format!("Ya hay un perfil que se llama «{x}»")
}

pub fn delete_title(x: &str) -> String {
    format!("¿Borrar el perfil «{x}»?")
}

pub fn profile_created(x: &str) -> String {
    format!("Perfil «{x}» creado")
}

pub fn profile_deleted(x: &str) -> String {
    format!("Perfil «{x}» borrado")
}

pub fn profile_not_deleted(x: &str) -> String {
    format!("No se pudo borrar el perfil «{x}»")
}

pub fn open_profile_in_new_window(name: &str) -> String {
    format!("Abrir {name} en ventana nueva")
}

pub fn empty_space_hint(space: &str) -> String {
    format!("Las pestañas que abras aquí se quedan en «{space}».")
}

pub fn tab_count(n: usize) -> String {
    if n == 1 {
        "1 pestaña".to_owned()
    } else {
        format!("{n} pestañas")
    }
}

/// The notice after "Dormir el espacio" (the preview adds the memory freed,
/// which the engine does not report yet).
pub fn slept_notice(n: usize) -> String {
    if n == 1 {
        "1 pestaña dormida".to_owned()
    } else {
        format!("{n} pestañas dormidas")
    }
}
pub const NAME_REQUIRED: &str = "Escribe un nombre"; // derived

// Address bar and suggestions (preview section 2). "derived" is not in the
// approved preview and follows its wording.
pub const NOT_SECURE: &str = "No segura";
pub const BLOCKER: &str = "Bloqueador";
pub const GO_TO_ADDRESS: &str = "Ir a la dirección"; // derived
pub const SUGGEST_HINT: &str = "Enter busca · Alt+Enter abre en vistazo · Tab completa";

pub fn search_with(engine: &str) -> String {
    format!("Buscar con {engine}")
}

pub fn looks_like(site: &str) -> String {
    format!("Parece {site}")
}

pub fn go_to_tab(host: &str) -> String {
    format!("{host} · Ir a la pestaña")
}

pub fn bookmark_of(host: &str) -> String {
    format!("{host} · Marcador")
}

// Native sheets (preview sections 5 to 7; threat model 5.1). "derived" is not
// in the approved preview and follows its wording.

pub const PERM_BLOCK: &str = "Bloquear";
pub const PERM_ONCE: &str = "Solo esta vez";
pub const PERM_ALWAYS: &str = "Siempre en este sitio";
pub const PERM_CAMERA: &str = "Cámara";
pub const PERM_MICROPHONE: &str = "Micrófono";
pub const PERM_NOTIFICATIONS: &str = "Notificaciones";
pub const PERM_POINTER_LOCK: &str = "Bloquear el puntero"; // derived

pub fn wants_to_use(site: &str) -> String {
    format!("{site} quiere usar")
}

pub fn wants_notifications(site: &str) -> String {
    format!("{site} quiere enviar notificaciones")
}

pub fn wants_clipboard(site: &str) -> String {
    format!("{site} quiere leer el portapapeles") // derived
}

pub const PERM_CLIPBOARD: &str = "Leer el portapapeles";
pub const FORGET_ALL: &str = "Borrar todo";

/// A stored decision's line under its site: what, and the answer.
pub fn decision_line(what: &str, allowed: bool) -> String {
    let answer = if allowed {
        "Permitir siempre"
    } else {
        "Bloquear"
    };
    format!("{what} \u{b7} {answer}")
}

pub fn protocol_links(scheme: &str) -> String {
    format!("Abrir enlaces {scheme}:") // derived
}

pub const EXT_DENY: &str = "No abrir";
pub const EXT_OPEN: &str = "Abrir";
pub const EXT_ALWAYS: &str = "Abrir siempre desde este sitio"; // derived

pub fn ext_title(scheme: &str) -> String {
    format!("¿Abrir {scheme}?")
}

pub fn ext_note(site: &str, scheme: &str) -> String {
    format!("{site} quiere abrir un enlace {scheme}: con otra app.")
}

pub const POPUP_BLOCKED: &str = "Ventana emergente bloqueada";
pub const POPUP_OPEN_ONCE: &str = "Abrir una vez";
pub const POPUP_DISMISS: &str = "Descartar"; // derived

pub const CERT_TITLE: &str = "Esta conexión no es segura";
pub const CERT_BACK: &str = "Volver";
pub const CERT_DETAILS: &str = "Detalles";
pub const CONTINUE_ANYWAY: &str = "Continuar de todos modos";
pub const CERT_CONTINUE_NOTE: &str = "Si confías en esta red y sabes por qué falla, puedes entrar solo durante esta visita. La barra se quedará en rojo.";
pub const CERT_KEY_ERROR: &str = "Error";
pub const CERT_KEY_SITE: &str = "Sitio";
pub const CERT_KEY_PRINT: &str = "Huella SHA-256";
pub const CERT_DATE: &str = "NET::ERR_CERT_DATE_INVALID";
pub const CERT_NAME: &str = "NET::ERR_CERT_COMMON_NAME_INVALID";
pub const CERT_AUTHORITY: &str = "NET::ERR_CERT_AUTHORITY_INVALID";

pub fn cert_final(code: i32) -> String {
    format!("NET::ERR ({code})")
}

pub fn cert_body(site: &str) -> String {
    format!("Alguien podría estar haciéndose pasar por {site} para robar lo que escribas.")
}

pub const CERT_WHY_DATE: &str = "El certificado del sitio caducó o todavía no es válido.";
pub const CERT_WHY_NAME: &str = "El certificado no corresponde a este sitio.";
pub const CERT_WHY_AUTHORITY: &str = "El certificado lo emitió una entidad en la que no confías.";
pub const CERT_WHY_FINAL: &str = "El certificado no es válido y no se puede continuar.";

pub const PHISHING_TITLE: &str = "Sitio peligroso";
pub const PHISHING_NOTE: &str = "Si sabes lo que haces, puedes continuar bajo tu responsabilidad."; // derived

pub fn phishing_body(site: &str) -> String {
    format!("{site} está en una lista de sitios que roban datos o instalan programas dañinos.")
}

pub const INSECURE_TITLE: &str = "Esta página no va cifrada"; // derived
pub const INSECURE_NOTE: &str =
    "Si continúas, este sitio se abrirá sin cifrar solo durante esta visita."; // derived

pub fn insecure_body(site: &str) -> String {
    format!("{site} se abre por HTTP: la red puede leer y cambiar lo que ves y lo que escribes.")
}

pub fn site_says(site: &str) -> String {
    format!("{site} dice:")
}

pub const DIALOG_OK: &str = "Aceptar";
pub const DIALOG_CANCEL: &str = "Cancelar";
pub const LEAVE_TITLE: &str = "Hay cambios sin guardar. ¿Salir de la página?";
pub const LEAVE_NOTE: &str = "Si sales, se perderán los cambios que no se hayan guardado.";
pub const LEAVE_STAY: &str = "Quedarme";
pub const LEAVE_GO: &str = "Salir";
pub const PROMPT_PLACEHOLDER: &str = "Respuesta"; // derived

pub fn auth_title(host: &str, proxy: bool) -> String {
    if proxy {
        format!("El proxy {host} pide usuario y contraseña")
    } else {
        format!("{host} pide usuario y contraseña")
    }
}

pub fn auth_realm(realm: &str) -> String {
    format!("Zona: {realm}")
}

pub const AUTH_USER: &str = "Usuario";
pub const AUTH_PASSWORD: &str = "Contraseña";
pub const AUTH_ENTER: &str = "Entrar";
pub const AUTH_NOTE: &str = "Berilo no guarda estos datos."; // derived

pub const DOWNLOAD_ASK: &str = "Esta pestaña quiere descargar otro archivo";
pub const DOWNLOAD_ASK_OK: &str = "Descargar";

pub fn download_ask_name(name: &str) -> String {
    format!("Archivo: {name}")
}

// The shield panel (preview section 2).
pub const SHIELD_BLOCKING: &str = "Bloqueo en este sitio";
pub const SHIELD_DARK_GROUP: &str = "Modo oscuro";
pub const SHIELD_BY_SETTING: &str = "Según Ajustes";
pub const SHIELD_DARK: &str = "Oscuro";
pub const SHIELD_DIMMED: &str = "Atenuado";
pub const SHIELD_ORIGINAL: &str = "Original";

/// A dark choice as the shield menu and the settings sheet name it.
pub fn dark_choice(choice: SiteDark) -> &'static str {
    match choice {
        SiteDark::Dark => SHIELD_DARK,
        SiteDark::Dimmed => SHIELD_DIMMED,
        SiteDark::Original => SHIELD_ORIGINAL,
    }
}

/// The settings sheet of the sites with a dark choice of their own.
pub fn dark_list(sites: &[(String, SiteDark)]) -> ListData {
    ListData {
        action: ActionId::DarkSites,
        rows: sites
            .iter()
            .map(|(site, choice)| ListRow {
                key: site.clone(),
                // An `http:` site shows its scheme: it is not the `https:` one.
                title: site.strip_prefix("https://").unwrap_or(site).to_owned(),
                detail: dark_choice(*choice).to_owned(),
                removable: true,
            })
            .collect(),
        extra: Vec::new(),
    }
}
pub const SHIELD_BLOCKING_OFF: &str = "Bloqueo apagado en Ajustes"; // derived

// What came of the page's cookie notice (preview row 5).
pub const COOKIES_REJECTING: &str = "Rechazando el aviso…";
pub const COOKIES_REJECTED: (&str, &str) = (
    "Cookies rechazadas",
    "Comprobado en lo que guardó el sitio.",
);
pub const COOKIES_NOT_CHECKED: (&str, &str) = (
    "Rechazo enviado, sin comprobar",
    "Este sitio no deja leer lo que guardó.",
);
pub const COOKIES_FAILED: &str = "No se pudieron rechazar";
pub const COOKIES_ACCEPTED_TEXT: &str =
    "El sitio guardó que aceptas. Revisa sus preferencias o borra sus datos.";
pub const COOKIES_REFUSED_TEXT: &str =
    "No se pudo rechazar sin aceptar algo. Revisa el aviso en la página.";
pub const COOKIES_PAY: (&str, &str) = (
    "«Pagar o aceptar»: no se toca",
    "Este aviso lo contestas tú.",
);
pub const COOKIES_CLEAR: &str = "Borrar datos del sitio";
pub const COOKIES_NOT_HERE: &str = "No rechazar aquí";
pub const COOKIES_CAPSULE: &str = "No se pudieron rechazar las cookies";
/// Reading mode: the address bar's two buttons, the card and the capsule.
pub const READER_ENTER: &str = "Modo lectura";
pub const READER_LEAVE: &str = "Salir del modo lectura";
pub const READER_LOOK: &str = "Aspecto";
pub const READER_FACES: [&str; 2] = ["Serif", "Sans"];
pub const READER_SIZE: &str = "Tamaño";
pub const READER_SMALLER: &str = "A−";
pub const READER_LARGER: &str = "A+";
pub const READER_WIDTH: &str = "Ancho";
pub const READER_WIDTHS: [&str; 3] = ["Estrecho", "Medio", "Ancho"];
pub const READER_BACKGROUND: &str = "Fondo";
pub const READER_BACKGROUNDS: [&str; 3] = ["Oscuro", "Sepia", "Claro"];
pub const READER_NONE: &str = "Esta página no tiene un artículo que leer";

pub fn reader_size(px: u8) -> String {
    format!("{px} px")
}

/// SponsorBlock's capsule, and what is said once when it does not answer.
pub fn sponsor_skipped(seconds: u32) -> String {
    format!("Patrocinio saltado ({seconds} s)")
}
pub const SPONSOR_SILENT: &str = "SponsorBlock no responde: sin saltos";

pub const COOKIES_SEE: &str = "Ver";
/// The shield button while it has its dot.
pub const BLOCKER_FAILED: &str = "Bloqueador: no se pudieron rechazar las cookies"; // derived

pub const BLOCKER_WORDS: berilo_settings_ui::BlockerWords = berilo_settings_ui::BlockerWords {
    count: sites_count,
    site: berilo_guard::site_label,
    updated: |when| {
        use berilo_blocker::update::When;
        match when {
            None => "Nunca".to_owned(),
            Some(When::Today(time)) => format!("hoy a las {time}"),
            Some(When::Day(day, time)) => format!("el {day} a las {time}"),
        }
    },
    updating: "Actualizando…",      // derived
    failed: "No se pudo descargar", // derived
};

pub const SHIELD_NO_SITE: &str = "Esta página no se puede ajustar";

// The downloads panel (preview section 8).
pub const DL_OPEN_FOLDER: &str = "Abrir la carpeta Descargas";
pub const DL_CLEAR: &str = "Limpiar la lista";
pub const DL_SHOW: &str = "Mostrar en la carpeta";
pub const DL_OPEN: &str = "Abrir";
pub const DL_CANCEL: &str = "Cancelar";
pub const DL_EMPTY: &str = "No hay descargas";
pub const DL_CANCELLED: &str = "Cancelada";
pub const DL_FAILED: &str = "Falló la descarga";
pub const DL_DANGEROUS: &str = "Viene de un sitio peligroso: no lo abras"; // derived
pub const DL_EXECUTABLE: &str = "Es un programa: se guardó sin permiso para ejecutarse";

/// "744 MB", "1,2 GB": decimal units, a comma as the decimal mark.
pub fn bytes(n: u64) -> String {
    const KB: u64 = 1_000;
    const MB: u64 = 1_000_000;
    const GB: u64 = 1_000_000_000;
    if n >= GB {
        format!("{:.1} GB", n as f64 / GB as f64).replace('.', ",")
    } else if n >= MB {
        format!("{} MB", n / MB)
    } else if n >= KB {
        format!("{} KB", n / KB)
    } else {
        format!("{n} B")
    }
}

pub fn dl_progress(received: u64, total: Option<u64>) -> String {
    match total {
        Some(total) => format!("{} de {}", bytes(received), bytes(total)),
        None => bytes(received),
    }
}

// A download's live notice on the Island.
pub const DL_LIVE_NAMELESS: &str = "Descarga";
pub const DL_LIVE_UNKNOWN_SIZE: &str = "Tamaño desconocido";

/// "1,1 de 2,9 GB": the unit is said once when both share it.
pub fn dl_live_progress(received: u64, total: u64) -> String {
    let (done, all) = (bytes(received), bytes(total));
    let done = match (done.split_once(' '), all.split_once(' ')) {
        (Some((number, unit)), Some((_, other))) if unit == other => number,
        _ => &done,
    };
    format!("{done} de {all}")
}

pub fn dl_done(size: u64) -> String {
    format!("Descargado · {}", bytes(size))
}

// The question for translation models (BER-32 preview, piece 10; threat model 6.14). Strings marked
// "derived" are not in the approved preview and follow its wording.

pub const MODELS_NOT_NOW: &str = "Ahora no";
pub const MODELS_CANCEL: &str = "Cancelar";
pub const MODELS_CLOSE: &str = "Cerrar";
pub const MODELS_RETRY: &str = "Reintentar";
pub const MODELS_DOWNLOAD: &str = "Descargar y traducir";
pub const MODELS_WRONG: &str = "El modelo no se pudo comprobar";
pub const MODELS_WRONG_DETAIL: &str =
    "Lo descargado no coincide con la firma esperada y se ha borrado.";
pub const MODELS_OFFLINE: &str = "Sin conexión";
pub const MODELS_SERVER: &str = "El servidor no dio el modelo"; // derived
pub const MODELS_DISK: &str = "No se pudo guardar el modelo"; // derived
pub const MODELS_DISK_DETAIL: &str = "Comprueba que queda espacio en el disco."; // derived
pub const RULE_ADD_AND_DOWNLOAD: &str = "Añadir y descargar";
pub const RULE_CHANGE: &str = "Cambiar";
pub const RULE_CHANGE_AND_DOWNLOAD: &str = "Cambiar y descargar"; // derived

/// A language of the translation catalogue by its code, as it reads inside a
/// sentence; the code itself for one without a name.
pub fn language(code: &str) -> &str {
    match code {
        "af" => "afrikáans",
        "ar" => "árabe",
        "az" => "azerí",
        "be" => "bielorruso",
        "bg" => "búlgaro",
        "bn" => "bengalí",
        "bs" => "bosnio",
        "ca" => "catalán",
        "cs" => "checo",
        "da" => "danés",
        "de" => "alemán",
        "el" => "griego",
        "en" => "inglés",
        "es" => "español",
        "et" => "estonio",
        "eu" => "euskera",
        "fa" => "persa",
        "fi" => "finés",
        "fr" => "francés",
        "gl" => "gallego",
        "gu" => "guyaratí",
        "he" => "hebreo",
        "hi" => "hindi",
        "hr" => "croata",
        "hu" => "húngaro",
        "id" => "indonesio",
        "is" => "islandés",
        "it" => "italiano",
        "ja" => "japonés",
        "kn" => "canarés",
        "ko" => "coreano",
        "lt" => "lituano",
        "lv" => "letón",
        "ml" => "malabar",
        "mr" => "maratí",
        "ms" => "malayo",
        "nb" => "noruego",
        "nl" => "neerlandés",
        "pl" => "polaco",
        "pt" => "portugués",
        "ro" => "rumano",
        "ru" => "ruso",
        "sk" => "eslovaco",
        "sl" => "esloveno",
        "sq" => "albanés",
        "sr" => "serbio",
        "sv" => "sueco",
        "ta" => "tamil",
        "te" => "telugu",
        "th" => "tailandés",
        "tl" => "tagalo",
        "tr" => "turco",
        "ug" => "uigur",
        "uk" => "ucraniano",
        "ur" => "urdu",
        "vi" => "vietnamita",
        "zh-Hans" => "chino simplificado",
        "zh-Hant" => "chino tradicional",
        other => other,
    }
}

/// "37 MB", rounded up: what a download costs is never said short.
fn megabytes(n: u64) -> String {
    format!("{} MB", n.div_ceil(1_000_000))
}

pub fn models_ask(to: &str) -> String {
    format!("¿Traducir al {to}?")
}

pub fn models_ask_between(from: &str, to: &str) -> String {
    format!("¿Traducir del {from} al {to}?")
}

pub fn models_first_time(from: &str, to: &str, bytes: u64) -> String {
    format!(
        concat!(
            "La página está en {0}. La primera vez hay que bajar el modelo de {0} a {1}: ",
            "{2}, de los servidores de Mozilla. ",
            "Se traduce en tu equipo: el texto no sale de él."
        ),
        from,
        to,
        megabytes(bytes)
    )
}

pub fn models_through_english(missing: usize, bytes: u64) -> String {
    let size = megabytes(bytes);
    if missing > 1 {
        format!("Pasa por el inglés: hacen falta dos modelos, unos {size}.")
    } else {
        format!("Pasa por el inglés: hace falta un modelo más, unos {size}.") // derived
    }
}

pub fn models_download(bytes: u64) -> String {
    format!("Descargar {} y traducir", megabytes(bytes))
}

pub fn models_downloading(done: u64, all: u64) -> String {
    format!(
        "Descargando el modelo… {} de {}",
        done / 1_000_000,
        megabytes(all)
    )
}

pub fn models_page_stays(from: &str) -> String {
    format!("No se pudo bajar el modelo. La página sigue en {from}.")
}

pub fn models_rule_waits(from: &str) -> String {
    format!(
        "No se pudo bajar el modelo. La regla queda guardada y se reintenta en la próxima página en {from}."
    )
}

// The translation card and its settings (the same preview, pieces 10 and "Ajustes de traducción").

pub const TRANSLATE: &str = "Traducir";
pub const TRANSLATE_NEVER: &str = "Nunca este idioma";
pub const TRANSLATE_ORIGINAL: &str = "Ver original";
pub const TRANSLATING: &str = "Traduciendo la página…"; // derived
pub const TRANSLATE_WAITS: &str = "Esperando a que acabe otra descarga…"; // derived
pub const TRANSLATE_FAILED: &str = "No se pudo traducir la página"; // derived
pub const TRANSLATE_NO_TEXT: &str = "La página no tiene texto que traducir"; // derived
pub const RULES_TITLE: &str = "Traducir siempre";
pub const RULE_FROM: &str = "De";
pub const RULE_TO: &str = "A";
pub const RULE_READY: &str = "Modelo descargado";
pub const RULE_THROUGH: &str = "Pasa por el inglés · dos modelos";
pub const RULE_WAITS: &str = "Esperando la descarga del modelo"; // derived
pub const RULE_NO_MODEL: &str = "Modelo sin descargar"; // derived
pub const RULE_SAME: &str = "Esa regla ya está puesta."; // derived
pub const RULE_BUSY: &str = "Hay otra descarga de modelos en marcha."; // derived
pub const RULE_NO_WAY: &str = "No hay modelos entre esos dos idiomas."; // derived
pub const KEPT_ENGINE: &str = "Motor";
pub const KEPT_NONE: &str = "Ninguno";
pub const KEPT_NONE_NOTE: &str = "Se bajan cuando traduces por primera vez o al añadir una regla.";
pub const KEPT_NOT_DELETED: &str = "No se pudo borrar el modelo"; // derived
pub const RULES_NONE: &str = "Ningún idioma todavía";
pub const RULES_NONE_NOTE: &str = "También se añaden desde la tarjeta de una página traducida.";

/// "36,8 MB".
pub fn kept_size(n: u64) -> String {
    format!("{:.1} MB", n as f64 / 1e6).replace('.', ",")
}

/// The card of the models on disk, by what they and the engine take.
pub fn kept_title(total: u64) -> String {
    format!("Modelos descargados · {}", kept_size(total))
}

pub fn kept_model(from: &str, to: &str) -> String {
    format!("{} → {}", language_title(from), language(to))
}

/// [`language`] as it starts a label.
pub fn language_title(code: &str) -> String {
    let name = language(code);
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

pub fn translated_from(from: &str) -> String {
    format!("Traducida del {from}")
}

pub fn translate_page_stays(from: &str) -> String {
    format!("La página sigue en {from}.") // derived
}

pub fn from_language(from: &str) -> String {
    format!("De {from}")
}

pub fn to_language(to: &str) -> String {
    format!("A {to}")
}

pub fn rule_into(to: &str) -> String {
    format!("a {to}")
}

pub fn rule_remove(from: &str) -> String {
    format!("Quitar la regla de {from}")
}

/// A group of a long language menu, by its first and last names.
pub fn languages_between(first: &str, last: &str) -> String {
    format!("{first} – {last}") // derived
}

pub fn rule_title(from: &str, to: &str) -> String {
    format!("Traducir siempre del {from} al {to}")
}

pub fn rule_changes(from: &str, now: &str, to: &str) -> String {
    format!("El {from} ya se traduce al {now}. Se cambiará a {to}.")
}

pub fn rule_downloads(missing: usize, bytes: u64) -> String {
    let what = if missing > 1 {
        "dos modelos"
    } else {
        "un modelo"
    };
    format!(
        "Hay que bajar {what}, unos {}, de los servidores de Mozilla.",
        megabytes(bytes)
    )
}

// The vault menu (BER-19 preview, threat model 7.5). Strings marked "derived"
// are not in the approved preview and follow its wording.

pub const VAULT_KEY: &str = "Rellenar con la bóveda";
pub const VAULT_LOCK_NOW: &str = "Bloquear ahora";
pub const VAULT_LOCKED: &str = "La bóveda está bloqueada";
pub const VAULT_LOCKED_HINT: &str = "Desbloquéala para ver y cambiar tus elementos.";
pub const VAULT_UNLOCK: &str = "Desbloquear…";
pub const VAULT_OFFLINE: &str = "Sin conexión con Bitwarden";
pub fn vault_cross_site(frame: &str, top: &str) -> String {
    format!("Este formulario es de {frame} dentro de {top}")
}
/// Derived: the first-fill line for a one-time code.
pub fn vault_first_code(name: &str, host: &str) -> String {
    format!("Vas a enviar el código de «{name}» a {host}")
}
/// The first step of a two-step login: only the user name goes.
pub fn vault_first_user(name: &str, host: &str) -> String {
    format!("Vas a enviar tu usuario de «{name}» a {host}")
}
pub fn vault_first_fill(name: &str, host: &str) -> String {
    format!("Vas a enviar la contraseña de «{name}» a {host}")
}
/// Derived: the stronger line for an item of another site (7.5).
pub fn vault_other_site(name: &str, item_site: &str, host: &str) -> String {
    format!("«{name}» es de {item_site}, no de {host}. Vas a enviar su contraseña a {host}")
}
pub const VAULT_SEND: &str = "Enviar";
// The list under a focused field (BER-22 spec, section 1).
pub fn focus_head(host: &str) -> String {
    format!("Berilo · {host}")
}
pub const FOCUS_SEARCH: &str = "Buscar en la bóveda…";
pub const FOCUS_UNLOCK: &str = "Desbloquear la bóveda";
pub const FOCUS_UNLOCK_OWN: &str = "Con tu contraseña propia";
pub const FOCUS_EMPTY: &str = "No hay cuentas para este sitio";
/// `code`: the digits, already grouped; `None` until it is asked for.
pub fn focus_code(name: &str, code: Option<&str>) -> String {
    match code {
        Some(code) => format!("{name} · código {code}"),
        None => format!("{name} · código"),
    }
}
pub fn focus_left(seconds: u64) -> String {
    format!("Quedan {seconds} s")
}
pub const FOCUS_SHARING: &str = "Oculto mientras compartes pantalla";
pub const FOCUS_SHARING_HINT: &str = "Ábrelo desde la llave si lo necesitas";
/// The card that offers to save the account of a sign-up.
pub const OFFER_ASK: &str = "¿Guardar esta cuenta?";
pub const OFFER_SAVE: &str = "Guardar";
pub const OFFER_NOT_NOW: &str = "Ahora no";
pub const OFFER_NEVER: &str = "No preguntar en este sitio";
pub const OFFER_NO_USER: &str = "Sin usuario";
pub const OFFER_SAVED: &str = "Cuenta guardada";
pub const OFFER_KNOWN: &str = "Ya la tenías guardada";
pub const OFFER_FAILED: &str = "No se pudo guardar";
pub const OFFER_RETRY: &str = "Reintentar";
pub const VAULT_OWN_GONE: &str =
    "Cinco intentos fallidos: la contraseña propia se ha borrado. Podrás crear otra en Ajustes.";
pub const VAULT_UPDATE_NEEDED: &str = "Actualiza la bóveda para gestionarla";
pub const VAULT_CHANGED_ELSEWHERE: &str = "El elemento cambió en otro sitio";
pub const VAULT_NOT_SAVED: &str = "No se ha guardado";
pub const VAULT_SAVE_UNREACHABLE: &str =
    "La bóveda no responde. Tus cambios siguen en el formulario.";
/// Derived.
pub const VAULT_SAVE_REFUSED: &str =
    "Bitwarden ha rechazado el cambio. Tus cambios siguen en el formulario.";
/// Derived.
pub const VAULT_LOCKED_DROPPED: &str =
    "La bóveda se ha bloqueado: los cambios sin guardar se han descartado.";
/// Derived.
pub const VAULT_SHARING: &str = "No se muestra mientras compartes la pantalla.";
/// Derived.
pub const VAULT_NEEDS_NAME: &str = "Falta el nombre.";
/// Derived.
pub const VAULT_TOO_LONG: &str = "Es demasiado largo.";
/// Derived: the title of a creation that got no answer.
pub const VAULT_UNCONFIRMED: &str = "No se sabe si se ha guardado";
/// Derived.
pub const VAULT_CHECK_LIST: &str =
    "La bóveda no ha respondido a tiempo. Mira la lista antes de guardar otra vez: puede que el elemento ya esté.";
pub const VAULT_CHANGED: &str = "La página ha cambiado";
pub const VAULT_NO_ANSWER: &str = "La bóveda no responde";
pub const VAULT_COPY: &str = "Copiar";
// The menu's screens.
pub const VAULT_TITLE: &str = "Bóveda";
pub const VAULT_NEW: &str = "Nuevo";
pub const VAULT_SYNC: &str = "Sincronizar";
pub const VAULT_SEARCH: &str = "Buscar";
pub const VAULT_SEARCH_TRASH: &str = "Buscar en la papelera";
/// Derived.
pub const VAULT_FOLDER_ALL: &str = "Todas las carpetas";
pub const VAULT_FOLDER_NONE: &str = "Sin carpeta";
/// Derived.
pub const VAULT_KIND_ALL: &str = "Todos los tipos";
pub const VAULT_SUGGESTIONS: &str = "Sugerencias para";
pub const VAULT_FAVORITES: &str = "Favoritos";
pub const VAULT_ALL: &str = "Todos los elementos";
pub const VAULT_FILL: &str = "Rellenar";
pub const VAULT_FILL_CODE: &str = "Rellenar código";
/// Derived.
pub const VAULT_CANCEL: &str = "Cancelar";
pub const VAULT_OPEN: &str = "Ver ficha";
pub const VAULT_SECURE_NOTE: &str = "Nota segura";
pub const VAULT_IDENTITY: &str = "Identidad";
pub const VAULT_SSH_KEY: &str = "Clave SSH";
pub const VAULT_READING: &str = "Leyendo la bóveda…";
/// Derived.
pub const VAULT_EMPTY: &str = "La bóveda está vacía";
pub fn vault_no_match(query: &str) -> String {
    format!("Nada coincide con «{query}»")
}
pub const VAULT_NEW_ITEM: &str = "Nuevo elemento";
pub const VAULT_OFFLINE_LINE: &str =
    "Puedes ver y copiar. Para crear, editar o borrar hace falta conexión.";
pub const VAULT_RETRY: &str = "Reintentar";
pub const VAULT_TAB_VAULT: &str = "Bóveda";
pub const VAULT_TAB_GENERATOR: &str = "Generador";
pub const VAULT_TAB_TRASH: &str = "Papelera";
pub const VAULT_BACK: &str = "Volver";

// Detail.
pub const VAULT_VIEW_LOGIN: &str = "Ver cuenta";
pub const VAULT_VIEW_NOTE: &str = "Ver nota";
pub const VAULT_VIEW_CARD: &str = "Ver tarjeta";
pub const VAULT_VIEW_IDENTITY: &str = "Ver identidad";
pub const VAULT_VIEW_SSH: &str = "Ver clave SSH";
pub const VAULT_FAVOURITE_ADD: &str = "Añadir a favoritos";
pub const VAULT_FAVOURITE_REMOVE: &str = "Quitar de favoritos";
pub const VAULT_SECTION_LOGIN: &str = "Credenciales de acceso";
pub const VAULT_SECTION_AUTOFILL: &str = "Opciones de autocompletado";
/// Derived.
pub const VAULT_SECTION_DATA: &str = "Datos";
pub const VAULT_SECTION_NOTES: &str = "Notas";
/// Derived.
pub const VAULT_SECTION_CUSTOM: &str = "Campos personalizados";
pub const VAULT_SECTION_HISTORY: &str = "Historial";
pub fn vault_history(count: usize) -> String {
    format!("Historial de contraseñas ({count})")
}
/// Derived.
pub fn vault_old_password(n: usize) -> String {
    format!("Contraseña anterior {n}")
}
/// `date` is RFC 3339; empty when it cannot be read.
pub fn vault_edited(date: &str) -> String {
    const MONTHS: [&str; 12] = [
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
    let mut parts = date.split(['-', 'T']);
    let mut next = || parts.next().and_then(|p| p.parse::<usize>().ok());
    let (Some(year), Some(month), Some(day)) = (next(), next(), next()) else {
        return String::new();
    };
    match month.checked_sub(1).and_then(|m| MONTHS.get(m)) {
        Some(month) => format!("Editado el {day} de {month} de {year}"),
        None => String::new(),
    }
}
pub const VAULT_MASK: &str = "••••••••••••";
pub const VAULT_SHOW: &str = "Mostrar";
pub const VAULT_HIDE: &str = "Ocultar";
pub const VAULT_TO_TRASH: &str = "A la papelera";
pub const VAULT_EDIT: &str = "Editar";

// Fields.
pub const VAULT_F_NAME: &str = "Nombre";
pub const VAULT_F_USER: &str = "Usuario";
pub const VAULT_F_PASSWORD: &str = "Contraseña";
pub const VAULT_F_TOTP: &str = "Código de verificación (TOTP)";
/// Derived: the form takes the seed, not the code.
pub const VAULT_F_TOTP_SEED: &str = "Clave de un solo uso (opcional)";
pub const VAULT_F_SITE: &str = "Sitio web";
pub const VAULT_F_NOTES: &str = "Notas";
pub const VAULT_F_NOTE: &str = "Nota";
pub const VAULT_F_FOLDER: &str = "Carpeta";
pub const VAULT_F_FAVOURITE: &str = "Favorito";
pub const VAULT_FORM_SITES: &str = "Sitios web";
pub const VAULT_FORM_MORE: &str = "Más";
pub const VAULT_F_HOLDER: &str = "Titular";
pub const VAULT_F_BRAND: &str = "Marca";
pub const VAULT_F_NUMBER: &str = "Número";
pub const VAULT_F_MONTH: &str = "Mes de caducidad";
pub const VAULT_F_YEAR: &str = "Año de caducidad";
pub const VAULT_F_CODE: &str = "Código de seguridad";
pub const VAULT_F_TITLE: &str = "Tratamiento";
pub const VAULT_F_FIRST_NAME: &str = "Nombre de pila";
pub const VAULT_F_MIDDLE_NAME: &str = "Segundo nombre";
pub const VAULT_F_LAST_NAME: &str = "Apellidos";
pub const VAULT_F_COMPANY: &str = "Empresa";
pub const VAULT_F_SSN: &str = "Número de la Seguridad Social";
pub const VAULT_F_PASSPORT: &str = "Pasaporte";
pub const VAULT_F_LICENSE: &str = "Permiso de conducir";
pub const VAULT_F_EMAIL: &str = "Correo";
pub const VAULT_F_PHONE: &str = "Teléfono";
pub const VAULT_F_ADDRESS1: &str = "Dirección";
pub const VAULT_F_ADDRESS2: &str = "Dirección (línea 2)";
pub const VAULT_F_ADDRESS3: &str = "Dirección (línea 3)";
pub const VAULT_F_CITY: &str = "Ciudad";
pub const VAULT_F_STATE: &str = "Provincia";
pub const VAULT_F_POSTAL: &str = "Código postal";
pub const VAULT_F_COUNTRY: &str = "País";
pub const VAULT_F_PUBLIC_KEY: &str = "Clave pública";
pub const VAULT_F_FINGERPRINT: &str = "Huella";
pub const VAULT_F_PRIVATE_KEY: &str = "Clave privada";

// Form.
pub const VAULT_NEW_TITLE: &str = "Nuevo elemento";
/// Derived.
pub const VAULT_EDIT_TITLE: &str = "Editar elemento";
pub const VAULT_TYPE_LOGIN: &str = "Cuenta";
pub const VAULT_TYPE_NOTE: &str = "Nota";
pub const VAULT_TYPE_CARD: &str = "Tarjeta";
pub const VAULT_TAKE_PAGE: &str = "Tomar de la página";
/// Derived.
pub const VAULT_ADD_SITE: &str = "Añadir sitio";
/// Derived.
pub const VAULT_REMOVE: &str = "Quitar";
/// Derived.
pub const VAULT_FOLDER_PICK: &str = "Elegir carpeta";
/// Derived.
pub const VAULT_ADD_FIELD: &str = "Añadir campo";
/// Derived.
pub const VAULT_ADD_HIDDEN: &str = "Añadir campo oculto";
/// Derived.
pub const VAULT_FIELD_NAME: &str = "Nombre del campo";
/// Derived.
pub const VAULT_FIELD_VALUE: &str = "Valor";
/// Derived.
pub const VAULT_FIELD_HIDDEN: &str = "Oculto";
/// Derived.
pub const VAULT_NOT_EDITABLE: &str = "Demasiado largo para editarlo aquí.";
pub const VAULT_SAVE: &str = "Guardar";

// Generator.
pub const VAULT_GEN_PASSWORD: &str = "Contraseña";
pub const VAULT_GEN_PHRASE: &str = "Frase";
pub const VAULT_GEN_OPTIONS: &str = "Opciones";
pub const VAULT_GEN_LENGTH: &str = "Longitud";
/// Derived.
pub const VAULT_GEN_WORDS: &str = "Palabras";
pub const VAULT_GEN_USER: &str = "Usuario";
pub const VAULT_GEN_KIND: &str = "Tipo";
pub const VAULT_GEN_PLUS: &str = "Correo con +";
pub const VAULT_GEN_NUMBER: &str = "Número al final";
pub const VAULT_GEN_CAPITAL: &str = "Mayúscula inicial";
pub const VAULT_GEN_MAIL: &str = "Tu correo";
pub const VAULT_GEN_MAIL_BAD: &str = "Escribe un correo válido";
pub const VAULT_GEN_FOR_USER: &str = "Generar usuario";
pub const VAULT_GEN_FOR_PASSWORD: &str = "Generar contraseña";
pub const VAULT_GEN_SYMBOLS: &str = "Símbolos";
pub const VAULT_GEN_DIGITS: &str = "Solo números";
pub const VAULT_GEN_NONCONFUSABLE: &str = "Sin confusos";
pub const VAULT_GEN_OTHER: &str = "Otra contraseña";

// Trash and the questions.
pub const VAULT_RESTORE: &str = "Restaurar";
pub const VAULT_TRASH_NOTE: &str = "Bitwarden borra para siempre lo que lleva 30 días aquí. Berilo no borra nada de forma definitiva.";
/// Derived.
pub const VAULT_TRASH_EMPTY: &str = "La papelera está vacía";
pub fn vault_trash_ask(name: &str) -> String {
    format!("¿Mover «{name}» a la papelera?")
}
pub const VAULT_TRASH_ASK_LINE: &str = "Podrás restaurarlo durante 30 días.";
pub const VAULT_TRASH_VERB: &str = "Mover a la papelera";

pub const VAULT_COPIED: &str = "Copiada; se borra en 30 s";
pub fn vault_copied(rule: berilo_settings::VaultClipboard) -> &'static str {
    use berilo_settings::VaultClipboard as Rule;
    match rule {
        Rule::Sec10 => "Copiada; se borra en 10 s",
        Rule::Sec30 => VAULT_COPIED,
        Rule::Min2 => "Copiada; se borra en 2 min",
        Rule::Never => "Copiada; no se borra sola",
    }
}
/// Derived.
pub const VAULT_NOT_SECURE: &str = "Esta página no es segura: la bóveda no la rellena.";
/// Derived.
pub const VAULT_EXCEPTION: &str =
    "Esta pestaña tiene una excepción de certificado: la bóveda no la rellena.";
/// Derived.
pub const VAULT_NO_FORM: &str = "No hay un formulario de acceso en esta página.";
/// Derived.
pub const VAULT_OFF_MISSING: &str = "La bóveda no está instalada.";
/// Derived.
pub const VAULT_OFF_VERSION: &str =
    "Esta versión de rbw no está auditada: la bóveda está desactivada.";
/// Derived.
pub const VAULT_OFF_SETUP: &str = "Configura la bóveda en Ajustes.";
/// Derived.
pub const VAULT_OFF_CONFIG: &str = "La configuración de la bóveda ha cambiado fuera de Berilo.";
/// Derived.
pub const VAULT_WRONG: &str = "No se ha desbloqueado.";

// Screen share (6.4).
pub fn share_title(site: &str) -> String {
    format!("{site} quiere ver tu pantalla")
}
pub const SHARE_CHOOSE: &str = "Elegir qué compartir…";
pub const SHARE_DENY: &str = "No permitir";
pub const SHARE_STOP: &str = "Dejar de compartir la pantalla";
pub const SHARE_TAB: &str = "Compartiendo la pantalla";

// First start: bringing in Zen and Floorp (approved preview). The build
// imports no history, so the counts have none.
pub const IMPORT_TITLE: &str = "Bienvenido a Berilo";
pub const IMPORT_LINE: &str =
    "Puedes traer lo que tienes en Zen y Floorp. Cada uno va a su perfil.";
pub const IMPORT_ROW_ZEN: &str = "Zen → perfil Trabajo";
pub const IMPORT_ROW_FLOORP: &str = "Floorp → perfil Personal";
pub const IMPORT_NOTE: &str =
    "No se traen contraseñas (están en Bitwarden) ni cookies: tendrás que iniciar sesión otra vez. Zen y Floorp no se tocan.";
pub const IMPORT_SKIP: &str = "Empezar vacío";
pub const IMPORT_GO: &str = "Importar";
/// Display names of the profiles an import fills.
pub const PROFILE_TRABAJO: &str = "Trabajo";
pub const PROFILE_PERSONAL: &str = "Personal";

pub fn import_counts(pinned: usize, spaces: usize, bookmarks: usize) -> String {
    format!("{pinned} fijadas · {spaces} espacios · {bookmarks} marcadores")
}

// The settings page's title and its cards beside the registry's rows.
pub fn settings_title(sub: &str) -> String {
    format!("Ajustes · {sub}")
}
pub const SETTINGS_PACKAGES: &str = "Paquetes";
pub const ENGINE_DUCKDUCKGO: &str = "DuckDuckGo";
pub const ENGINE_GOOGLE: &str = "Google";
pub const ENGINE_WIKIPEDIA: &str = "Wikipedia";
pub const ENGINE_YOUTUBE: &str = "YouTube";
pub const SET_IS_DEFAULT: &str = "Berilo es tu navegador predeterminado";

// Ajustes (approved preview of 2026-12-25).

macro_rules! sections {
    ($($title:literal $icon:literal [$($group:literal),+];)+) => {
        &[$(SectionWords { title: $title, icon: $icon, groups: &[$($group),+] }),+]
    };
}

macro_rules! words {
    ($($id:literal $title:literal $note:literal [$($option:literal),*] $({$($at:literal $risk:literal),+})?;)+) => {
        &[$(Words {
            id: $id,
            title: $title,
            note: $note,
            options: &[$($option),*],
            risks: &[$($(($at, $risk)),+)?],
        }),+]
    };
}

pub const SETTINGS_SECTIONS: &[SectionWords] = sections! {
    "General" "settings" ["Al abrir", "Enlaces de otras apps", "Impresión", "Ratón", "Traducción", "Traducir siempre", "No ofrecer nunca", "Modelos descargados"];
    "Apariencia" "paintbrush" ["Barra lateral", "Páginas"];
    "Pestañas" "app-window" ["Dormir", "Comportamiento"];
    "Búsqueda" "search" ["Buscador", "Sugerencias propias", "Inicio"];
    "Privacidad" "eye-off" ["Red", "Rastreo"];
    "Permisos" "bell" ["Lo que piden los sitios", "Decisiones guardadas"];
    "Seguridad" "shield" ["Páginas peligrosas", "Mantenimiento"];
    "Bloqueador" "circle-stop" ["Bloqueo", "Listas", "Actualizar", "Avisos de cookies", "Vídeo"];
    "Descargas" "arrow-down" ["Dónde", "Cómo"];
    "Datos" "clock-arrow-up" ["Historial", "Datos de los sitios", "Estos ajustes"];
    "Bóveda" "key" ["Bloqueo", "Desbloqueo", "Rellenar", "Cuenta"];
    "Atajos" "keyboard" ["Pestañas", "Espacios", "Página", "Vídeo"];
    "Paquetes" "package" ["Paquetes"];
    "Importar" "folder-down" ["Desde otros navegadores"];
};

pub const SETTINGS_WORDS: &[Words] = words! {
    "start" "Al iniciar" "" ["Seguir donde estaba", "Solo las fijadas", "Inicio"];
    "new_tab" "Pestaña nueva" "" ["Inicio", "Página en blanco", "Una dirección…"];
    "window_size" "Tamaño de la ventana" "" ["Recordar el último", "1248 × 768"];
    "external_links" "Se abren en" "" ["Una pestaña de esta ventana", "Una ventana nueva", "Preguntar perfil"];
    "default_browser" "Navegador predeterminado" "" ["Hacer predeterminado"];
    "print" "Al imprimir" "El PDF se abre en Calcita" ["Abrir en Calcita", "Guardar en Descargas"];
    "mouse_gestures" "Gestos con el botón derecho" "← atrás · → adelante · ↓ nueva · ↓→ cerrar · > siguiente · < anterior · v cargar más" [];
    "forget_pagers" "Olvidar los paginadores recordados" "" ["Olvidar"];
    "translate_offer" "Ofrecer traducir" "" [];
    "translate_to" "Idioma al que traducir" "El que se propone en páginas sin regla." [];
    "translate_always" "Añadir idioma" "" ["Añadir…"];
    "translate_never" "Añadir idioma" "" ["Añadir…"];
    "sidebar_side" "Lado" "" ["Izquierda", "Derecha"];
    "density" "Densidad" "" ["Normal", "Compacta"];
    "bar_thickness" "Grosor de la barra" "" ["Fina", "Media", "Ancha"];
    "bar_order" "Orden de las barras" "" ["Editar…"];
    "pin_columns" "Columnas de fijadas" "" ["3", "4", "5"];
    "compact_delay" "La barra compacta aparece tras" "" ["Al momento", "250 ms", "500 ms"];
    "dark" "Modo oscuro" "Solo oscurece las páginas que no traen uno" ["Automático", "Siempre", "Atenuado", "Apagado"];
    "dark_sites" "Modo oscuro por sitio" "" ["Editar…"];
    "zoom" "Zoom normal" "Cada sitio recuerda el suyo" ["90 %", "100 %", "110 %", "125 %"];
    "min_font" "Letra mínima" "" ["Ninguna", "12 px", "14 px"];
    "frame_rate" "Fotogramas por segundo" "" ["30", "60", "Los de la pantalla"];
    "sleep" "Dormir una pestaña sin usar tras" "" ["15 min", "1 h", "4 h", "12 h", "Nunca"];
    "sleep_pinned" "Dormir también las fijadas" "" [];
    "never_sleep" "Sitios que nunca duermen" "" ["Editar…"];
    "after_close" "Al cerrar una pestaña, ir a" "" ["La última usada", "La de al lado"];
    "middle_click" "Clic central en un enlace" "" ["Abre detrás", "Abre y muestra"];
    "wheel_tabs" "La rueda sobre la lista cambia de pestaña" "" [];
    "swipe_spaces" "Deslizar con dos dedos cambia de espacio" "" [];
    "tab_preview" "Miniatura al pasar por una pestaña" "" [];
    "engine" "Buscador" "" [];
    "own_engines" "Buscadores y palabras clave" "" ["Editar…"];
    "remote_suggestions" "Sugerencias del buscador mientras escribes" "" [] {1 "Cada letra que escribas llega al buscador."};
    "suggest_tabs" "Pestañas abiertas" "" [];
    "suggest_history" "Historial" "" [];
    "suggest_bookmarks" "Marcadores" "" [];
    "suggest_count" "Cuántas mostrar" "" ["5", "8", "12"];
    "home_sites" "Mostrar sitios destacados" "" [];
    "home_count" "Cuántos" "" ["4", "8", "12", "16"];
    "home_restore" "Sitios quitados" "" ["Restaurar"];
    "dns" "DNS seguro" "Cifra las consultas y oculta el sitio al operador" ["Cloudflare", "Quad9", "Mullvad", "Otro servidor…", "Apagado"] {4 "Tu operador ve qué sitios abres y puede bloquearlos."};
    "https_only" "Solo HTTPS" "Pregunta antes de abrir un sitio sin cifrar" ["Preguntar", "Nunca sin cifrar", "Permitir"] {2 "La red puede leer y cambiar esas páginas."};
    "proxy" "Proxy" "" ["Ninguno", "El del sistema", "Manual…"] {2 "Todo tu tráfico pasa por ese servidor."};
    "webrtc" "Dirección IP en videollamadas" "" ["Solo la pública", "Ocultarla siempre", "Mostrar todas"] {2 "Los sitios ven la dirección de tu red local."};
    "preload" "Precargar enlaces" "" [] {1 "Conecta con sitios que aún no has abierto."};
    "third_party_cookies" "Cookies de otros sitios" "" ["Bloquear", "Permitir"] {1 "Las redes de anuncios te siguen entre sitios."};
    "clean_links" "Limpiar enlaces acortados y de rastreo" "" [];
    "camera" "Cámara" "" ["Preguntar", "Bloquear", "Permitir siempre"] {2 "Cualquier sitio puede verte sin preguntar."};
    "microphone" "Micrófono" "" ["Preguntar", "Bloquear", "Permitir siempre"] {2 "Cualquier sitio puede oírte sin preguntar."};
    "screen_share" "Compartir pantalla" "Siempre eliges qué se comparte" ["Preguntar", "Bloquear"];
    "notifications" "Notificaciones" "" ["Preguntar", "Bloquear", "Permitir siempre"] {2 "Cualquier sitio puede avisarte."};
    "clipboard_read" "Leer el portapapeles" "" ["Bloquear", "Preguntar"] {1 "Un sitio con permiso lee lo último que copiaste."};
    "popups" "Ventanas emergentes" "" ["Solo tras un clic", "Bloquear", "Permitir"] {2 "Las páginas abren pestañas solas."};
    "autoplay" "Reproducir solo" "" ["Sin sonido", "Con sonido", "Nunca"];
    "external_apps" "Abrir otras apps" "" ["Preguntar", "Nunca"];
    "permission_sites" "Sitios con permisos" "" ["Ver y borrar…"];
    "silence_after" "Dejar de preguntar tras" "" ["1 negativa", "3 negativas", "Nunca"];
    "phishing" "Sitios de estafa y virus" "" ["Avisar y dejar seguir", "Bloquear del todo", "No avisar"] {2 "Entrarás en sitios de estafa sin aviso."};
    "lookalike" "Avisar de nombres que imitan a otros" "" [] {0 "Un nombre falso como «paypa1» no se marca."};
    "certificates" "Errores de certificado" "" ["Dejar seguir en mi red", "No dejar nunca", "Dejar seguir en cualquiera"] {2 "Quien controle la red puede hacerse pasar por el sitio."};
    "certificate_memory" "Recordar esas excepciones" "" ["Hasta cerrar la pestaña", "7 días", "Siempre"] {1 "Un cambio del sitio pasa sin aviso esos días.", 2 "Un cambio del sitio pasa sin aviso."};
    "engine_notice" "Avisar si el motor lleva sin actualizar" "" ["2 semanas", "6 semanas", "3 meses"] {2 "Los fallos conocidos quedan abiertos más tiempo."};
    "blocker" "Bloquear anuncios y rastreadores" "" [] {0 "Los anuncios y rastreadores cargan en todos los sitios."};
    "blocker_sites" "Sitios sin bloqueo" "" ["Editar…"];
    "list_easylist" "EasyList" "" [];
    "list_easyprivacy" "EasyPrivacy" "" [];
    "list_ublock_filters" "uBlock · filtros" "" [];
    "list_ublock_badware" "uBlock · páginas dañinas" "" [] {0 "Los sitios de virus dejan de bloquearse."};
    "list_ublock_privacy" "uBlock · privacidad" "" [];
    "list_ublock_quick_fixes" "uBlock · arreglos rápidos" "" [];
    "list_ublock_unbreak" "uBlock · páginas rotas" "" [];
    "list_plowe" "Peter Lowe · anuncios" "" [];
    "list_urlhaus" "URLhaus · virus" "" [] {0 "Los sitios de virus dejan de bloquearse."};
    "list_phishing" "Sitios de estafa" "" [] {0 "Los sitios de estafa dejan de avisarse."};
    "list_spanish" "Español" "" [];
    "own_lists" "Otra lista por dirección" "" ["Añadir…"];
    "own_rules" "Mis reglas" "" ["Editar…"];
    "lists_every" "Cada" "" ["6 h", "24 h", "7 días"];
    "lists_now" "Última vez" "" ["Actualizar ya"];
    "reject_cookies" "Rechazar los avisos de cookies" "Con las reglas de Consent-O-Matic. Comprueba lo que guardó el sitio." [];
    "cookie_sites" "Sitios donde no rechazar" "" ["Editar…"];
    "skip_sponsors" "Saltar patrocinios (SponsorBlock)" "Pregunta a sponsor.ajay.app, que ve qué vídeos miras por un trozo de su código." [];
    "download_folder" "Guardar en" "~/Descargas" ["Esta carpeta", "Otra carpeta…"];
    "ask_downloads" "Preguntar cada vez" "" [];
    "folder_per_profile" "Una carpeta por perfil" "" [];
    "many_downloads" "Varias descargas seguidas de un sitio" "" ["Preguntar", "Bloquear", "Permitir"] {2 "Un sitio puede llenar la carpeta."};
    "open_pdfs" "Abrir los PDF al terminar" "" [] {1 "Un sitio puede hacer que se abra un archivo suyo."};
    "dangerous_files" "Archivos de sitios peligrosos" "" ["Parar", "Avisar"] {1 "El archivo llega al disco antes de que decidas."};
    "history" "Guardar" "" ["No guardar", "30 días", "90 días", "1 año", "Siempre"];
    "clear_history" "Borrar historial" "" ["Borrar…"];
    "on_exit" "Al cerrar Berilo" "" ["Conservar", "Borrar cookies y caché"];
    "site_data" "Datos por sitio" "" ["Ver y borrar…"];
    "export" "Copia de los ajustes" "" ["Exportar…"];
    "import" "Traer una copia" "" ["Importar…"];
    "factory_reset" "Volver a los de fábrica" "" ["Restablecer…"];
    "vault_lock" "Bloquear tras" "" ["1 min", "5 min", "15 min", "30 min", "60 min"];
    "vault_on_sleep" "Bloquear al suspender" "" [] {0 "Al despertar el equipo, la bóveda sigue abierta."};
    "vault_on_session" "Bloquear con la sesión" "" [] {0 "La bóveda sigue abierta tras la pantalla de bloqueo."};
    "vault_confirm" "Confirmar al rellenar" "" ["La primera vez en cada sitio", "Siempre", "Nunca"] {2 "Un sitio que imita a otro no te da ocasión de verlo."};
    "vault_on_focus" "Mostrar cuentas al enfocar un campo" "" [];
    "vault_offer_save" "Ofrecer guardar cuentas nuevas" "Al registrarte en un sitio, Berilo lee lo que escribiste y pregunta." [];
    "vault_never" "Sitios sin preguntar" "" ["Vaciar"];
    "vault_match" "Ofrecer cuentas de" "" ["Todo el dominio", "Solo el mismo sitio"];
    "vault_clipboard" "Borrar lo copiado tras" "" ["10 s", "30 s", "2 min", "Nunca"] {3 "La contraseña queda en el portapapeles."};
    "vault_master_on_start" "Pedir la maestra al abrir Berilo" "Más seguro: no queda ninguna clave en el disco." [];
    "vault_icons" "Mostrar los iconos de los sitios" "Pide cada icono a Bitwarden, que ve de qué dominios son tus cuentas." [];
    "vault_sync" "Sincronizar cada" "" ["15 min", "1 h", "6 h"];
    "vault_server" "Servidor" "" ["Bitwarden", "Propio…"] {1 "Ese servidor guarda tu bóveda cifrada."};
    "key_new_tab" "Pestaña nueva" "" [];
    "key_close_tab" "Cerrar pestaña" "" [];
    "key_next_tab" "Siguiente" "" [];
    "key_prev_tab" "Anterior" "" [];
    "key_space_next" "Espacio siguiente" "" [];
    "key_space_prev" "Espacio anterior" "" [];
    "key_sleep_space" "Dormir espacio" "" [];
    "key_new_space" "Espacio nuevo" "" [];
    "key_compact" "Barra compacta" "" [];
    "key_address" "Ir a la dirección" "" [];
    "key_home" "Inicio" "" [];
    "key_print" "Imprimir" "" [];
    "key_vault" "Bóveda" "" [];
    "key_finder" "Buscador" "" [];
    "key_reader" "Modo lectura" "" [];
    "key_image_zoom" "Pausar el ampliador" "" [];
    "video_keys" "Teclas de vídeo" "En cualquier vídeo, salvo escribiendo en un campo." [];
    "video_key_back" "Retroceder" "" [];
    "video_key_forward" "Avanzar" "" [];
    "video_key_slower" "Más lento" "" [];
    "video_key_faster" "Más rápido" "" [];
    "video_key_normal" "Velocidad normal" "" [];
    "video_back_seconds" "Segundos al retroceder" "" ["2 s", "5 s", "10 s", "15 s", "30 s"];
    "video_forward_seconds" "Segundos al avanzar" "" ["2 s", "5 s", "10 s", "15 s", "30 s"];
    "packages" "Usar paquetes en este perfil" "" [];
    "image_zoom" "Ampliador de imágenes" "De casa · todos los sitios" [];
    "image_zoom_originals" "Buscar la imagen original" "" [];
    "image_zoom_linked_page" "Mirar la página enlazada" "El sitio ve la visita aunque no hagas clic." [];
    "package_blocked" "Sitios donde no entran" "" ["Editar…"];
    "import_browsers" "Importar otra vez" "Zen y Floorp" ["Importar"];
};

macro_rules! lists {
    ($($action:ident $title:literal $empty:literal [$($field:literal),*] $invalid:literal;)+) => {
        &[$(ListWords {
            action: ActionId::$action,
            title: $title,
            empty: $empty,
            fields: &[$($field),*],
            invalid: $invalid,
        }),+]
    };
}

const SETTINGS_LISTS: &[ListWords] = lists! {
    DarkSites "Modo oscuro por sitio" "Ninguno" [] "";
    BarOrder "Orden de las barras" "" [] "";
    PermissionSites "Sitios con permisos" "Ninguno" [] "";
    NeverSleep "Sitios que nunca duermen" "Ninguno" ["ejemplo.es"] "Escribe un sitio.";
    Engines "Buscadores y palabras clave" "Ninguno" ["Palabra clave", "Nombre", "https://ejemplo.es/buscar?q={}"] "Revisa la palabra clave y la dirección.";
    OwnLists "Otra lista por dirección" "Ninguna" ["https://ejemplo.es/lista.txt"] "Escribe una dirección https.";
    BlockerSites "Sitios sin bloqueo" "Ninguno" ["ejemplo.es"] "Escribe un sitio.";
    OwnRules "Mis reglas" "Ninguna" ["||ejemplo.es^"] "Berilo no admite esa regla.";
    CookieSites "Sitios donde no rechazar" "Ninguno" ["ejemplo.es"] "Escribe un sitio.";
    PackageBlocked "Sitios donde no entran" "Ninguno" ["ejemplo.es"] "Escribe un sitio.";
    ClearHistory "Borrar historial" "Se borra el historial de este perfil." [] "";
    SiteData "Datos por sitio" "Ningún sitio guarda cookies." [] "";
    Import "Traer una copia" "Ninguno" [] "";
    FactoryReset "Volver a los de fábrica" "Ninguno" [] "";
};

pub const SETTINGS_TEXTS: Texts = Texts {
    sections: SETTINGS_SECTIONS,
    words: SETTINGS_WORDS,
    engines: &[
        ("d", ENGINE_DUCKDUCKGO),
        ("g", ENGINE_GOOGLE),
        ("w", ENGINE_WIKIPEDIA),
        ("y", ENGINE_YOUTUBE),
    ],
    language: language_title,
    lists: SETTINGS_LISTS,
    order: berilo_settings_ui::OrderWords {
        bar_title: "Barra de arriba",
        column_title: "Columna lateral",
        bar: &[
            "Espacio",
            "Atrás",
            "Adelante",
            "Recargar",
            "Inicio",
            "Dirección",
            "Descargas",
            "Ajustes",
        ],
        column: &["Perfil", "Fijadas", "Pestañas", "Pestaña nueva"],
        up: "Subir",
        down: "Bajar",
    },
    search: "Buscar un ajuste",
    results: "Resultados",
    found: |n| {
        if n == 1 {
            "1 resultado".to_owned()
        } else {
            format!("{n} resultados")
        }
    },
    none: |query| format!("Ningún ajuste coincide con «{query}»"),
    lowered: |n| {
        if n == 1 {
            "1 protección rebajada".to_owned()
        } else {
            format!("{n} protecciones rebajadas")
        }
    },
    restore: "Volver a lo seguro",
    keep: "Dejarlo como está",
    change: "Cambiar",
    save: "Guardar",
    cancel: "Cancelar",
    add: "Añadir",
    remove: "Quitar",
    erase: "Borrar",
    close: "Cerrar",
    on: "activar",
    off: "apagar",
    invalid: "Ese valor no sirve.",
    keys: KEY_NAMES,
    recording: "Pulsa las teclas…",
    reserved_key: "Berilo o la edición de texto lo necesitan",
    unusable_key: "Hace falta Ctrl o Alt",
    unusable_video_key: "Una sola tecla, sin Ctrl ni Alt",
    taken_key: |name| format!("Ya lo usa «{name}»"),
    reset: "Restablecer",
    reset_all: "Restablecer todos",
};

pub const KEY_NAMES: KeyNames = KeyNames {
    ctrl: "Ctrl",
    alt: "Alt",
    shift: "Mayús",
    none: "Ninguno",
    keys: &[
        ("tab", "Tab"),
        ("home", "Inicio"),
        ("end", "Fin"),
        ("pageup", "Re Pág"),
        ("pagedown", "Av Pág"),
        ("delete", "Supr"),
        ("insert", "Insert"),
        ("space", "Espacio"),
        ("left", "←"),
        ("up", "↑"),
        ("right", "→"),
        ("down", "↓"),
    ],
};

/// The note of a row that counts sites.
pub fn sites_count(n: usize) -> String {
    match n {
        0 => "Ninguno".to_owned(),
        1 => "1 sitio".to_owned(),
        n => format!("{n} sitios"),
    }
}

/// The note of the row that forgets them.
pub fn pagers_count(n: usize) -> String {
    match n {
        0 => "Ninguno".to_owned(),
        1 => "1 página".to_owned(),
        n => format!("{n} páginas"),
    }
}

// Data rows (BER-11).

pub const DATA_WORDS: berilo_settings_ui::DataWords = berilo_settings_ui::DataWords {
    history_note: "Lo anterior se borra",
    export_note: "De la bóveda solo van sus ajustes",
    ranges: ["Última hora", "Hoy", "7 días", "Todo"],
    bring: "Traer ajustes",
    reset: "Restablecer",
    reset_explained:
        "Todos los ajustes vuelven a los de fábrica. Los permisos y datos de los sitios se quedan.",
    sites: sites_count,
    cookies: |n| {
        if n == 1 {
            "1 cookie".to_owned()
        } else {
            format!("{n} cookies")
        }
    },
    changes: |n| match n {
        0 => "No cambia ningún ajuste".to_owned(),
        1 => "Cambia 1 ajuste".to_owned(),
        n => format!("Cambian {n} ajustes"),
    },
    unknown: |n| {
        if n == 1 {
            "1 clave desconocida o no válida".to_owned()
        } else {
            format!("{n} claves desconocidas o no válidas")
        }
    },
    rules: |new, passing| {
        let new = if new == 1 {
            "1 regla nueva".to_owned()
        } else {
            format!("{new} reglas nuevas")
        };
        match passing {
            0 => new,
            1 => format!("{new}; 1 deja pasar lo que se bloquea"),
            n => format!("{new}; {n} dejan pasar lo que se bloquea"),
        }
    },
    unblocked: |n| {
        if n == 1 {
            "Los paquetes vuelven a entrar en 1 sitio".to_owned()
        } else {
            format!("Los paquetes vuelven a entrar en {n} sitios")
        }
    },
};
pub const EXPORT_NAME: &str = "berilo-ajustes.toml";
pub const IMPORT_FILTER: &str = "Ajustes de Berilo";
pub const EXPORTED: &str = "Ajustes exportados";
pub const EXPORT_FAILED: &str = "No se pudieron exportar los ajustes";
pub const IMPORT_REFUSED: &str = "Ese archivo no es una copia de los ajustes";
pub const HISTORY_CLEARED: &str = "Historial borrado";
pub const ICONS_STAY: &str = "Historial borrado, pero quedan iconos de los sitios";
pub const HISTORY_FAILED: &str = "No se pudo borrar el historial";
pub const SITES_UNREAD: &str = "No se pudieron leer los sitios con datos";
pub const SITE_FAILED: &str = "No se pudo borrar todo lo de ese sitio";

pub fn links_more(n: usize) -> String {
    format!("y {n} más")
}

pub fn engines_count(keywords: &[&str]) -> String {
    format!("{} buscadores: {}", keywords.len(), keywords.join(", "))
}

pub const ENGINE_REFUSED: &str = "El motor no aceptó ese cambio; sigue el ajuste que había"; // derived
pub const SETTINGS_BAD: &str = "Algunos ajustes no se entendían y usan su valor de fábrica";

pub fn engine_old(weeks: u32) -> String {
    format!("Motor sin actualizar desde hace {weeks} semanas")
}

pub const SET_VAULT_GROUP: &str = "Bitwarden";
pub const SET_VAULT_EMAIL: &str = "Correo";
pub const SET_VAULT_EMAIL_PLACEHOLDER: &str = "nombre@correo.es";
pub const SET_VAULT_NOTE: &str =
    "Se usa la nube oficial de Bitwarden. La contraseña maestra la pide una ventana de Berilo, nunca la página.";
/// The same with the person's own server.
pub fn vault_note(server: &str) -> String {
    SET_VAULT_NOTE.replacen("la nube oficial de Bitwarden", server, 1)
}
pub const SET_VAULT_CONNECT: &str = "Conectar";
pub const SET_VAULT_EMAIL_INVALID: &str = "Escribe un correo válido.";

pub fn vault_connected_as(email: &str) -> String {
    format!("Conectada como {email}")
}
pub const SET_VAULT_LOCK_NOW: &str = "Bloquear ahora";
pub const SET_VAULT_OWN: &str = "Contraseña propia";
pub const SET_VAULT_OWN_LINE: &str = "Más corta que la maestra, solo en este equipo.";
/// Derived: creating one needs the vault open.
pub const SET_VAULT_OWN_LOCKED: &str = "Desbloquea la bóveda para crearla o cambiarla.";
/// Derived: the setting that asks the master at start deleted it.
pub const SET_VAULT_OWN_DROPPED: &str =
    "Se ha quitado del disco. Con la bóveda abierta, créala otra vez.";
/// Derived: why it was not created or changed.
pub fn vault_own_not_set(why: berilo_vault_io::rbw::Failure) -> &'static str {
    use berilo_vault_io::rbw::Failure;
    match why {
        Failure::OwnTooShort => "No se ha guardado: necesita 8 caracteres o más.",
        Failure::OwnMismatch => "No se ha guardado: las dos no coinciden.",
        Failure::WrongPassword => "No se ha guardado: la maestra no es correcta.",
        _ => "No se ha guardado. Inténtalo otra vez.",
    }
}
/// Derived.
pub const SET_VAULT_OWN_NOT_REMOVED: &str = "No se ha podido quitar. Inténtalo otra vez.";
pub const SET_VAULT_OWN_CREATE: &str = "Crear…";
pub const SET_VAULT_OWN_CHANGE: &str = "Cambiar…";
pub const SET_VAULT_OWN_REMOVE: &str = "Quitar";
pub const SET_VAULT_DISCONNECT_GROUP: &str = "Desconectar";
pub const SET_VAULT_DISCONNECT_LINE: &str =
    "Se borra la copia local cifrada; tus datos siguen en Bitwarden.";
pub const SET_VAULT_DISCONNECT: &str = "Desconectar la bóveda";
pub const SET_VAULT_DISCONNECT_CONFIRM: &str = "Pulsa otra vez para desconectar la bóveda.";
pub const SET_VAULT_OFF_MISSING: &str =
    "Falta el componente de la bóveda (rbw): instálalo para usarla";
pub const SET_VAULT_OFF_VERSION: &str = "La versión de rbw no es la revisada";
pub const SET_VAULT_OFF_CONFIG: &str = "La configuración de la bóveda cambió fuera de Berilo";
pub const SET_VAULT_OFF_SERVER: &str =
    "El servidor ha cambiado. La bóveda sigue bloqueada hasta que desconectes la cuenta";
pub const SET_VAULT_RESET: &str = "Restablecer";

pub const PKG_INSTALL_FILE: &str = "Instalar desde archivo…";
pub const PKG_LOAD_FOLDER: &str = "Cargar carpeta (desarrollo)";
pub const PKG_HOUSE_GROUP: &str = "De la casa";
pub const PKG_USER_GROUP: &str = "Instalados por ti";
pub const PKG_REMOVE: &str = "Quitar";
pub const PKG_EMPTY: &str = "Todavía no has instalado ningún paquete.";
pub const PKG_NOT_HOUSE: &str = "No viene de la casa: revisa lo que pide";
pub const PKG_STYLES_ONLY: &str = "Solo cambia el aspecto de esas páginas";
pub const PKG_SITES_GROUP: &str = "Sitios";
pub const PKG_CAN_GROUP: &str = "Puede";
pub const PKG_CANNOT_GROUP: &str = "No puede";
pub const PKG_CANCEL: &str = "Cancelar";

pub fn pkg_install_title(name: &str, version: &str) -> String {
    format!("Instalar «{name}» {version}")
}
pub fn pkg_install_in(profile: &str) -> String {
    format!("Instalar en {profile}")
}
pub fn pkg_runs_on(count: usize) -> String {
    if count == 1 {
        "Se ejecuta en 1 sitio".to_owned()
    } else {
        format!("Se ejecuta en {count} sitios")
    }
}
pub fn pkg_update_title(name: &str, version: &str) -> String {
    format!("{name}: la {version} pide permisos nuevos")
}
pub fn pkg_update_still(old: &str) -> String {
    format!("Sigue activa la {old} hasta que decidas")
}
pub fn pkg_keep_old(old: &str) -> String {
    format!("Quedarme con la {old}")
}
pub fn pkg_update_to(new: &str) -> String {
    format!("Actualizar a la {new}")
}

/// The file dialog's filter when installing a package.
pub const PKG_FILE_FILTER: &str = "Paquete de Berilo";
/// The development dialog asks for the folder's manifest.
pub const PKG_MANIFEST_FILTER: &str = "Manifiesto del paquete";
pub const PKG_FROM_FILE: &str = "De un archivo";
pub const PKG_FROM_FOLDER: &str = "Carpeta de desarrollo, sin fijar";
pub const PKG_CAN_READ: &str = "Leer y cambiar esas páginas";
pub const PKG_CAN_READ_DETAIL: &str = "Todo lo que ves en ellas, incluidos los formularios";
pub const PKG_CAN_SEND: &str = "Enviar lo que lee";
pub const PKG_CAN_SEND_DETAIL: &str = "A cualquier servidor con el que esas páginas puedan hablar";
pub const PKG_CAN_LOOK: &str = "Cambiar cómo se ven esas páginas";
pub const PKG_CAN_LOOK_DETAIL: &str = "Solo estilos: no lee lo que escribes";
pub const PKG_CAN_STORE: &str = "Guardar sus ajustes";
pub const PKG_CAN_STORE_DETAIL: &str = "Por sitio, hasta 1 MB";
pub const PKG_CANNOT: &str = "Ver la bóveda, tus otras pestañas ni otros perfiles.";
pub const PKG_ALL_SITES: &str = "Todos los sitios";
pub const PKG_NEW_SITE: &str = "Nuevo sitio";
pub const PKG_NEW_PERMISSION: &str = "Nuevo permiso: guardar ajustes";
pub const PKG_NEW_SCRIPTS: &str = "Ahora también ejecuta código";
pub const PKG_BROKEN: &str = "Desactivado: un archivo cambió desde que lo instalaste";

pub fn pkg_detail(author: &str, sites: usize) -> String {
    format!("{author} · {}", pkg_runs_on(sites))
}

// Home page (BER-6).

/// What a blank tab is called.
pub const HOME: &str = "Inicio";
pub const HOME_LABEL: &str = "Inicio";
pub fn home_search_placeholder(engine: &str) -> String {
    format!("Buscar con {engine} o escribir una dirección")
}
pub const HOME_MOST_VISITED: &str = "MÁS VISITADAS";
pub const HOME_REMOVE: &str = "Quitar de Inicio";
pub const HOME_REMOVED: &str = "Quitado de Inicio";
pub const HOME_EMPTY_TITLE: &str = "Todavía no hay sitios aquí";
pub const HOME_EMPTY_HINT: &str = "Los que más visites con este perfil aparecerán en Inicio. Las pestañas fijadas no salen, porque ya las tienes en la barra.";

/// The vault panel's copy, as its model takes it.
pub const VAULT_TEXTS: berilo_vault_io::control::Texts = berilo_vault_io::control::Texts {
    changed: VAULT_CHANGED,
    no_answer: VAULT_NO_ANSWER,
    copied: VAULT_COPIED,
    wrong: VAULT_WRONG,
    not_secure: VAULT_NOT_SECURE,
    exception: VAULT_EXCEPTION,
    no_form: VAULT_NO_FORM,
    off_missing: VAULT_OFF_MISSING,
    off_version: VAULT_OFF_VERSION,
    off_setup: VAULT_OFF_SETUP,
    off_config: VAULT_OFF_CONFIG,
    cross_site: vault_cross_site,
    other_site: vault_other_site,
    first_fill: vault_first_fill,
    first_code: vault_first_code,
    first_user: vault_first_user,
    own_gone: VAULT_OWN_GONE,
    update_needed: VAULT_UPDATE_NEEDED,
    changed_elsewhere: VAULT_CHANGED_ELSEWHERE,
    not_saved: VAULT_NOT_SAVED,
    save_unreachable: VAULT_SAVE_UNREACHABLE,
    save_refused: VAULT_SAVE_REFUSED,
    offline: VAULT_OFFLINE,
    locked_dropped: VAULT_LOCKED_DROPPED,
    sharing: VAULT_SHARING,
    needs_name: VAULT_NEEDS_NAME,
    too_long: VAULT_TOO_LONG,
    unconfirmed: VAULT_UNCONFIRMED,
    check_list: VAULT_CHECK_LIST,
};

/// The sheet that asks which profile opens a link of another app.
pub const LINK_TITLE: &str = "Abrir el enlace en";
pub const LINK_CANCEL: &str = "Cancelar";
/// The notices of a printed page saved to the downloads folder.
pub fn print_saved(name: &str) -> String {
    format!("Guardado como {name}")
}
pub const PRINT_NOT_SAVED: &str = "No se ha podido guardar el PDF";
/// The chosen download folder could not be used.
pub const FOLDER_GONE: &str = "La carpeta elegida no está disponible; se usa Descargas";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dark_sheet_says_each_site_and_its_choice() {
        let sites = [
            ("https://a.com".to_owned(), SiteDark::Original),
            ("https://b.com".to_owned(), SiteDark::Dimmed),
            ("https://c.com".to_owned(), SiteDark::Dark),
            ("http://c.com".to_owned(), SiteDark::Original),
        ];
        let rows = dark_list(&sites).rows;
        let said: Vec<_> = rows
            .iter()
            .map(|r| (r.title.as_str(), r.detail.as_str()))
            .collect();
        assert_eq!(
            said,
            [
                ("a.com", SHIELD_ORIGINAL),
                ("b.com", SHIELD_DIMMED),
                ("c.com", SHIELD_DARK),
                ("http://c.com", SHIELD_ORIGINAL)
            ]
        );
        assert!(rows.iter().all(|r| r.removable));
        assert_eq!(rows[0].key, "https://a.com");
    }
}
