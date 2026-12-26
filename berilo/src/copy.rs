// language-contract: product-copy
//! The words a person reads in Berilo: the one file of product copy
//! (Spanish). Every other file is English.

/// The application's name, in the window's title.
pub const APP_NAME: &str = "Berilo";

/// The glance's button that turns it into a tab of its own.
pub const GLANCE_OPEN_AS_TAB: &str = "Abrir como pestaña";

/// The page area once the engine stopped because a page ran outside its
/// sandbox (threat model 4.1).
pub const ENGINE_STOPPED: &str =
    "El navegador se ha detenido: el aislamiento de las páginas no funciona.";

// The window and its sidebar (preview section 1). Strings marked "derived"
// are not in the approved preview and follow its wording.

pub const NEW_TAB: &str = "Nueva pestaña";
pub const CLOSE_TAB: &str = "Cerrar pestaña";
pub const BACK: &str = "Atrás";
pub const FORWARD: &str = "Adelante";
pub const RELOAD: &str = "Recargar";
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
pub const SHIELD_DARK: &str = "Modo oscuro en este sitio";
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

pub fn dl_done(size: u64) -> String {
    format!("Descargado · {}", bytes(size))
}

// The vault panel (preview 3A, threat model 7.5). Strings marked "derived"
// are not in the approved preview and follow its wording.

pub const VAULT_KEY: &str = "Rellenar con la bóveda";
pub fn vault_head(site: &str) -> String {
    format!("Bóveda · {site}")
}
pub const VAULT_LOCK_NOW: &str = "Bloquear ahora";
pub const VAULT_LOCKED: &str = "La bóveda está bloqueada";
pub const VAULT_LOCKED_HINT: &str = "Desbloquéala para ver las cuentas de este sitio.";
pub const VAULT_UNLOCK: &str = "Desbloquear…";
pub fn vault_none(site: &str) -> String {
    format!("No hay cuentas para {site}")
}
/// Derived: the preview's hint without search and save, which are not in
/// this build.
pub const VAULT_NONE_HINT: &str = "Guárdala en Bitwarden y vuelve a abrir el panel.";
pub const VAULT_OFFLINE: &str = "Sin conexión con Bitwarden";
/// Derived: the preview's line without the cache's age, which rbw does not tell.
pub const VAULT_OFFLINE_HINT: &str = "Usando la copia cifrada de este equipo.";
pub fn vault_cross_site(frame: &str, top: &str) -> String {
    format!("Este formulario es de {frame} dentro de {top}")
}
pub fn vault_first_fill(name: &str, host: &str) -> String {
    format!("Vas a enviar la contraseña de «{name}» a {host}")
}
/// Derived: the stronger line for an item of another site (7.5).
pub fn vault_other_site(name: &str, item_site: &str, host: &str) -> String {
    format!("«{name}» es de {item_site}, no de {host}. Vas a enviar su contraseña a {host}")
}
pub const VAULT_SEND: &str = "Enviar";
pub const VAULT_CHANGED: &str = "La página ha cambiado";
pub const VAULT_NO_ANSWER: &str = "La bóveda no responde";
pub const VAULT_COPY: &str = "Copiar";
pub const VAULT_COPIED: &str = "Copiada; se borra en 30 s";
pub const VAULT_CODE: &str = "Código de un solo uso";
pub const VAULT_FILL_CODE: &str = "Rellenar código";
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

// Ajustes (approved preview, section 11 and the packages stages of section 4).
pub fn settings_title(sub: &str) -> String {
    format!("Ajustes · {sub}")
}
pub const SETTINGS_GENERAL: &str = "General";
pub const SETTINGS_VAULT: &str = "Bóveda";
pub const SETTINGS_PACKAGES: &str = "Paquetes";
pub const SETTINGS_IMPORT: &str = "Importar";

pub const SET_SEARCH_GROUP: &str = "Buscador";
pub const SET_SEARCH: &str = "Buscador";
pub const ENGINE_DUCKDUCKGO: &str = "DuckDuckGo";
pub const ENGINE_GOOGLE: &str = "Google";
pub const ENGINE_WIKIPEDIA: &str = "Wikipedia";
pub const ENGINE_YOUTUBE: &str = "YouTube";
pub const SET_TABS_GROUP: &str = "Pestañas";
pub const SET_SLEEP_AFTER: &str = "Dormir pestañas tras";
pub const SLEEP_15_MIN: &str = "15 min";
pub const SLEEP_1_H: &str = "1 h";
pub const SLEEP_4_H: &str = "4 h";
pub const SLEEP_NEVER: &str = "nunca";
pub const SET_DOWNLOADS_GROUP: &str = "Descargas";
pub const SET_DOWNLOADS_FOLDER: &str = "Guardar en Descargas";
pub const SET_DOWNLOADS_ASK: &str = "Preguntar cada vez";
pub const SET_BROWSER_GROUP: &str = "Navegador";
pub const SET_DEFAULT_BROWSER: &str = "Navegador predeterminado";
pub const SET_MAKE_DEFAULT: &str = "Hacer predeterminado";
pub const SET_DNS: &str = "DNS seguro";
pub const SET_DNS_NOTE: &str = "Cifra las consultas y oculta el sitio al operador";
pub const DNS_CLOUDFLARE: &str = "Cloudflare";
pub const DNS_QUAD9: &str = "Quad9";
pub const DNS_MULLVAD: &str = "Mullvad";
pub const DNS_SYSTEM: &str = "Apagado";
pub const SET_IS_DEFAULT: &str = "Berilo es tu navegador predeterminado";

pub fn engine_old(weeks: u32) -> String {
    format!("Motor sin actualizar desde hace {weeks} semanas")
}

pub const SET_VAULT_GROUP: &str = "Bitwarden";
pub const SET_VAULT_EMAIL: &str = "Correo de Bitwarden";
pub const SET_VAULT_EMAIL_PLACEHOLDER: &str = "nombre@correo.es";
pub const SET_VAULT_NOTE: &str =
    "Se usa la nube oficial de Bitwarden. La contraseña maestra la pide una ventana de Berilo, nunca la página.";
pub const SET_VAULT_CONNECT: &str = "Conectar";
pub const SET_VAULT_EMAIL_INVALID: &str = "Escribe un correo válido.";

pub fn vault_connected_as(email: &str) -> String {
    format!("Conectada como {email}")
}
pub const SET_VAULT_LOCK_AFTER: &str = "Bloquear tras";
pub const SET_VAULT_LOCK_NOW: &str = "Bloquear ahora";
pub const SET_VAULT_DISCONNECT_GROUP: &str = "Desconectar";
pub const SET_VAULT_DISCONNECT_LINE: &str =
    "Se borra la copia local cifrada; tus datos siguen en Bitwarden.";
pub const SET_VAULT_DISCONNECT: &str = "Desconectar la bóveda";
pub const SET_VAULT_DISCONNECT_CONFIRM: &str = "Pulsa otra vez para desconectar la bóveda.";
pub const SET_VAULT_OFF_MISSING: &str =
    "Falta el componente de la bóveda (rbw): instálalo para usarla";
pub const SET_VAULT_OFF_VERSION: &str = "La versión de rbw no es la revisada";
pub const SET_VAULT_OFF_CONFIG: &str = "La configuración de la bóveda cambió fuera de Berilo";
pub const SET_VAULT_RESET: &str = "Restablecer";

pub fn lock_minutes(minutes: u32) -> String {
    format!("{minutes} min")
}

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

pub const SET_IMPORT_GROUP: &str = "Desde otros navegadores";
pub const SET_IMPORT_AGAIN: &str = "Importar otra vez";
pub const SET_IMPORT_NOTE: &str = "Se traen marcadores, pestañas fijadas y espacios. No se traen historial, contraseñas ni cookies.";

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
pub const HOME_LABEL: &str = "Inicio · Alt+Inicio";
pub fn home_search_placeholder(engine: &str) -> String {
    format!("Buscar con {engine} o escribir una dirección")
}
pub const HOME_MOST_VISITED: &str = "MÁS VISITADAS";
pub const HOME_REMOVE: &str = "Quitar de Inicio";
pub const HOME_REMOVED: &str = "Quitado de Inicio";
pub const HOME_EMPTY_TITLE: &str = "Todavía no hay sitios aquí";
pub const HOME_EMPTY_HINT: &str = "Los que más visites con este perfil aparecerán en Inicio. Las pestañas fijadas no salen, porque ya las tienes en la barra.";
pub const HOME_RESTORE: &str = "Restablecer";
pub const SET_HOME_GROUP: &str = "Inicio";
pub const SET_HOME_SITES: &str = "Mostrar los sitios más visitados";
pub const SET_HOME_SITES_NOTE: &str =
    "Solo en este perfil. «Restablecer» devuelve los que quitaste.";
