// language-contract: product-copy
//! Spanish texts of Calisto's isolated profiles (Permisos, its dialogs and the panic strip); the F5
//! preview's copy.

use calisto_client::{Reason, ResultStatus, X11Support};

use crate::copy::plural;

pub const GROUP: &str = "Con perfil de Calisto";
pub const FLATPAK_GROUP: &str = "Flatpak";
pub const ADD: &str = "Aislar una aplicación…";
pub const ADD_SUB: &str = "del menú, con un perfil de Calisto";
pub const SUB_BAD: &str = "el archivo no es válido";
pub const SUB_PANIC: &str = "arranca sin perfil (modo pánico)";
pub const SUB_OPEN: &str = "abierta ahora";
pub const SUB: &str = "perfil de Calisto";
pub const NOT_ISOLATED_YET: &str = "Todavía no has aislado ninguna aplicación.";

pub const REMOVE_PROFILE: &str = "Quitar perfil";
pub const REMOVED_TITLE: &str = "Perfil quitado";

pub const PANIC_BANNER: &str =
    "Modo pánico: arranca sin perfil hasta que lo quites. El perfil sigue guardado.";
pub const BAD_TITLE: &str = "Este perfil no se puede usar: el archivo tiene un error";
pub const HAND_EDITED: &str =
    "Editado a mano. Ese cambio no está en el diario: «Deshacer» no lo cubre.";
pub const OPEN_BANNER: &str = "Está abierta. Lo que cambies vale la próxima vez que la abras.";

pub const SHARE: &str = "Compartir";
pub const SOCKETS: &str = "Sockets";
pub const DEVICES: &str = "Dispositivos";
pub const FILES: &str = "Archivos";
pub const PORTALS: &str = "Portales";
pub const BUS: &str = "Bus de sesión";
pub const LAUNCHER: &str = "Lanzador";

pub const NETWORK: &str = "Red";
pub const NETWORK_ON: &str = "Usa la red del equipo. Sus destinos se bloquean en Conexiones.";
pub const NETWORK_OFF: &str = "Tiene su propia red, vacía: no llega a nada, tampoco a este equipo.";
pub const WAYLAND: &str = "Ventanas Wayland";
pub const WAYLAND_TEXT: &str = "Siempre por la conexión restringida: no puede capturar la pantalla ni leer el teclado de otras ventanas.";
pub const RESTRICTED: &str = "restringida";
pub const X11: &str = "Ventanas X11";
pub const X11_TEXT: &str = "No se ofrece: con X11 una app ve y teclea en las demás ventanas X11.";
/// The one «Ventanas» row, from Calisto 0.12.
pub const WINDOWS: &str = "Ventanas";
pub const WINDOWS_WAYLAND: &str = "Wayland";
pub const WINDOWS_OWN_X11: &str = "X11 propio";
pub const WINDOWS_WAYLAND_TEXT: &str = "Por la conexión restringida: no puede capturar la pantalla ni leer el teclado de otras ventanas.";
pub const OWN_X11_TEXT: &str =
    "Tiene un servidor X11 solo para ella: no ve las demás ventanas ni lo que tecleas en ellas.";
pub const BRIDGE_GONE: &str = "Falta «xwayland-satellite»: sin él no se abre aislada.";

/// The notice after choosing where the windows go; `open` adds that it takes effect the next time.
pub fn windows_changed(name: &str, own_x11: bool, open: bool) -> String {
    let way = if own_x11 { "su propio X11" } else { "Wayland" };
    let later = if open {
        " · vale al volver a abrirla"
    } else {
        ""
    };
    format!("{name}: ventanas por {way}{later}")
}
pub const SOUND: &str = "Sonido (también puede usar el micrófono)";
pub const SOUND_TEXT: &str = "Por el socket de Pulse. La prueba C0 vio que desde ahí se puede grabar: no hay forma de dar solo el altavoz.";
pub const MIC_CHIP: &str = "micrófono";
pub const GPU: &str = "Gráfica (GPU)";
pub const GPU_TEXT: &str = "Solo el nodo de render (renderD128), nunca el que controla las pantallas. Sin ella dibuja con el procesador.";
pub const OTHER_DEVICES: &str = "Otros dispositivos";
pub const OTHER_DEVICES_TEXT: &str =
    "No se ofrecen en F5: ni cámara directa, ni mandos, ni USB. La cámara llega por su portal.";

pub const OTHER_DEVICES_MONO: &str = "devices=…";

pub fn path_mono(path: &str, mode: &str) -> String {
    format!("{path} · {mode}")
}

pub const OWN_HOME: &str = "Su casa propia";
pub const OWN_HOME_TEXT: &str =
    "Es su carpeta personal. Fuera de ella solo ve lo que nombres aquí.";
pub const ALWAYS: &str = "siempre";
pub const LOOK: &str = "Tu apariencia";
pub const LOOK_MONO: &str = "solo lectura";
pub const LOOK_TEXT: &str = "Fuentes, iconos, cursor y tema de GTK y Qt, para que no se vea distinta. Nada más de ~/.config.";
pub const PATH_FIELD: &str = "Añadir ruta, p. ej. ~/Samples o xdg-music:ro";
pub const ADD_BUTTON: &str = "Añadir";
pub const FIND: &str = "Buscar sus carpetas de siempre";
pub const FIND_NOTE: &str = "Propone; no marca nada sola.";
pub const RO: &str = "solo lectura";
pub const RW: &str = "lectura y escritura";

pub const HANDED: &str = "Carpetas y archivos que le has entregado";
pub const HANDED_WHEN: &str = "Lo que elegiste desde la app al abrir o guardar vale hasta que lo retires. Lo que abriste con ella suele valer hasta que cierres la sesión.";
pub const HANDED_NONE: &str =
    "Ninguna. Aparecen aquí cuando eliges un archivo o una carpeta desde la app.";
pub const HANDED_SILENT: &str = "No se puede leer ahora: el portal de documentos no responde.";
pub const HANDED_UNREAD: &str = "No se puede leer ahora. Barita lo vuelve a intentar.";
pub const HANDED_LOADING: &str = "Leyendo lo que le has entregado…";
pub const HANDED_FILE: &str = "archivo";
pub const HANDED_FOLDER: &str = "carpeta";
pub const HANDED_GONE: &str = "ya no existe";
pub const WITHDRAW: &str = "Retirar";
pub const WITHDRAW_ALL: &str = "Retirar todas";
pub const HANDED_STILL_OPEN: &str = ". Lo que tenga abierto sigue hasta cerrarlo.";

pub fn withdraw_item(path: &str) -> String {
    format!("{WITHDRAW} {path}")
}

pub fn handed_more(more: u32) -> String {
    format!("Y {more} más que no caben en la lista.")
}

pub fn handed_withdrawn_one(name: &str, path: &str) -> String {
    format!("{name}: ya no ve {path}")
}

pub fn handed_withdrawn(name: &str, count: usize) -> String {
    format!("{name}: retiradas las {count} carpetas y archivos")
}

/// The same, with room after it for [`HANDED_STILL_OPEN`] in the narrowest window.
pub fn handed_withdrawn_open(name: &str, count: usize) -> String {
    format!("{name}: retirados {count} accesos")
}

/// Part of it was not withdrawn. With nothing confirmed, nothing is said to remain either.
pub fn handed_partial(name: &str, gone: usize) -> String {
    let done = match gone {
        0 => {
            return format!("{name}: no se pudo confirmar la retirada. Mira en la lista qué sigue.")
        }
        1 => "se retiró 1".to_owned(),
        n => format!("se retiraron {n}"),
    };
    format!("{name}: {done} y el resto sigue. Puedes volver a intentarlo.")
}

pub const SETTINGS_PORTAL: &str = "Ajustes del escritorio";
pub const SETTINGS_MONO: &str = "Settings · solo lectura";
pub const SETTINGS_TEXT: &str =
    "Modo claro u oscuro, color de acento y tamaño de letra. No revela nada más.";
pub const NOT_OFFERED: [(&str, &str); 3] = [
    (
        "Seguir en segundo plano y arrancar al inicio",
        "No se ofrece: escriben «flatpak run», que no existe para esta app",
    ),
    (
        "Ubicación",
        "No se ofrece: sin probar con una caja de Calisto",
    ),
    (
        "Los demás portales",
        "No se ofrece: sin probar: el proxy no deja pasar sus llamadas",
    ),
];

/// A portal of a profile: its title and what it says.
pub fn portal(key: &str) -> Option<(&'static str, &'static str)> {
    Some(match key {
        "file-chooser" => (
            "Elegir archivos",
            "Solo ve los archivos que tú eliges en el diálogo",
        ),
        "notifications" => ("Notificaciones", "Probado en la prueba C0"),
        "camera" => (
            "Cámara",
            "El portal pregunta la primera vez; nunca ve /dev/video",
        ),
        "screenshot" => ("Captura de pantalla", "El portal pregunta cada vez"),
        "screencast" => (
            "Compartir pantalla",
            "Eliges qué pantalla o ventana en el selector",
        ),
        "open-uri" => (
            "Abrir enlaces",
            "Abre un enlace en tu navegador. Probado en la prueba C0",
        ),
        _ => return None,
    })
}

pub const NO_BUS: &str = "Solo los portales. Nada más del bus.";
pub const BUS_FIELD: &str = "Nombre del bus, p. ej. org.mpris.MediaPlayer2.mpv";
pub const BUS_FIELD_NOTE: &str =
    "Podrá hablar con ese nombre. Con «:own» al final, podrá adueñarse de él.";
pub const BUS_OWN: &str = "puede adueñarse del nombre";
pub const BUS_TALK: &str = "puede hablar con él";
pub const OWNER_CHIP: &str = "dueño";
pub const TALK_CHIP: &str = "hablar";

pub const HIDES: &str = "oculta la del sistema · Hidden=true";
pub const HIDES_OWN: &str = "tu entrada, guardada en el diario · Hidden=true";
pub const MIME_TEXT: &str = "Esa entrada está oculta, así que el sistema elegirá otra. Calisto no toca mimeapps.list; para que los abra la aislada:";
pub const COPY: &str = "Copiar";
pub const COPIED: &str = "Orden copiada";
pub const LAUNCHER_NOTE: &str =
    "Abierta desde una terminal o desde otro programa que no pase por el menú, arranca sin perfil.";

// Dialogs.
pub const CREATE_TITLE: &str = "Aislar una aplicación";
pub const CREATE_TEXT: &str = "Elige una del menú. Empieza sin red, sin GPU, sin sonido y sin tus archivos; luego le das lo que necesite.";
pub const SEARCH: &str = "Buscar";
pub const NEEDS_X11: &str = "Necesita X11: no se puede aislar";
pub const HAS_OWN_X11: &str = "Con su propio X11";
pub const NEEDS_BRIDGE: &str = "Necesita X11: falta xwayland-satellite";
pub const BRIDGE_REFUSAL: &str = "Necesita X11, y falta el programa que le da uno propio. Instala «xwayland-satellite» y vuelve a intentarlo.";
pub const SESSION_X11_NEVER: &str = "Calisto no le da nunca el X11 de tu sesión: desde ahí vería las demás ventanas X11 y lo que tecleas en ellas.";
pub const UNKNOWN_X11: &str =
    "Necesita X11. Calisto aún no dice si puede darle uno propio; vuelve a intentarlo.";
pub const OLDER_X11: &str = "Necesita X11. Necesita Calisto 0.12 o posterior.";
pub const X11_WHY_ENTRY: &str = "lo pide su entrada del menú";
pub const X11_WHY_NO_WAYLAND: &str = "no sabe hablar Wayland";
pub const IS_SHELL: &str = "Orden de terminal: no se puede aislar";
pub const NO_CANDIDATES: &str = "Ninguna aplicación del menú coincide.";
pub const NEXT: &str = "Siguiente";
pub const SHELL_TEXT: &str = "Su entrada del menú es una orden de terminal y no se puede aislar.";
pub const CONFIRM_TEXT: &str =
    "Calisto escribirá esto. Vale desde la próxima vez que la abras desde el menú.";
pub const ISOLATE: &str = "Aislar";
pub const OWN_ENTRY_SAVED: &str = "tu entrada, guardada en el diario";
pub const HIDES_SYSTEM: &str = "oculta la del sistema";
pub const FIND_SEARCHING: &str = "Calisto está buscando…";
pub const FIND_FOUND: &str = "Calisto buscó en ~/.config, ~/.local/share, ~/.local/state y ~/.cache carpetas con el nombre de la app. Marca las que quieras darle: tendrá lectura y escritura.";
pub const FIND_NOTHING: &str =
    "No hay carpetas con su nombre en ~/.config, ~/.local/share, ~/.local/state ni ~/.cache.";
pub const FIND_AFTER: &str = "Lo que no marques sigue fuera de su alcance. La app guardará en su casa propia lo que no encuentre aquí.";
pub const FIND_FAILED_TITLE: &str = "No se pudo buscar";
pub const REMOVE_TEXT: &str = "Volverá a abrirse sin aislar, desde su entrada de siempre. Su casa propia se queda donde está, por si vuelves a aislarla.";
pub const STAYS: &str = "se queda";
pub const OWN_ENTRY_BACK: &str = "vuelve tu entrada";

// Panic.
pub const PANIC_WORD: &str = "Modo pánico";
pub const PANIC_STRIP: &str = "Modo pánico: las aplicaciones aisladas arrancan sin perfil.";
pub const PANIC_LIFT: &str = "Quitar el modo pánico";
pub const PANIC_LIFTED: &str = "Modo pánico quitado: las aplicaciones aisladas vuelven a arrancar con su perfil. Si el pánico también quitó bloqueos de red, vuelven con «calisto panic --off» en una terminal.";
pub const PANIC_STATUS: &str = "Modo pánico: ninguna arranca aislada";

pub fn status(count: u32) -> String {
    format!(
        "{} con Calisto",
        plural(count, "aplicación aislada", "aplicaciones aisladas")
    )
}

pub fn sub_line(id: &str, entry: &str) -> String {
    format!("{id} · tapa {entry}")
}

pub fn removed(name: &str) -> String {
    format!("{name} vuelve a arrancar sin aislar, desde su entrada de siempre.")
}

/// Calisto's own words for a failure are English: what the known ones say.
fn service_text(text: &str) -> Option<String> {
    let unknown = text
        .strip_prefix("unknown key `")
        .or_else(|| text.strip_prefix("unknown field `"))
        .and_then(|rest| rest.split('`').next());
    if let Some(name) = unknown {
        return Some(format!("clave desconocida «{name}»"));
    }
    let said = match text {
        "profile is not UTF-8" => "el archivo no es texto UTF-8",
        "format must be 1" => "el formato tiene que ser 1",
        "download_failed" => "falló la descarga",
        "no asset of the release matches" => {
            "la publicación no trae ninguna descarga que corresponda"
        }
        "not an HTTPS address" => "la dirección no es HTTPS",
        "longer than announced" | "not the announced length" | "not the announced SHA-1" => {
            "lo descargado no coincide con lo que anuncia el servidor"
        }
        _ if text.starts_with("cannot read the profile") => "no se puede leer el archivo",
        _ if text.starts_with("curl") || text.starts_with("release list") => "falló la descarga",
        _ if text.starts_with("the whole filesystem")
            || text.starts_with("the home directory or one of its parents")
            || text.contains("a path the box never gets")
            || text.contains("a folder this profile can write") =>
        {
            "una ruta no está permitida"
        }
        _ => return None,
    };
    Some(said.to_owned())
}

pub fn bad_line(line: Option<u32>, key: Option<&str>, text: &str) -> String {
    let said = service_text(text)
        .unwrap_or_else(|| "el archivo tiene algo que Calisto no admite".to_owned());
    let line = line.map(|line| format!("Línea {line}"));
    let key = key
        .filter(|key| !said.contains(key))
        .map(|key| format!("clave «{key}»"));
    let place: Vec<String> = line.into_iter().chain(key).collect();
    let place = if place.is_empty() {
        String::new()
    } else {
        format!("{}: ", place.join(", "))
    };
    format!("{place}{said}. Mientras no lo arregles, al abrirla Calisto te ofrecerá abrirla sin perfil.")
}

/// Why the last job of an `AppImage` failed, when `appimage_reason` has no words for it.
pub fn failure_detail(detail: Option<&str>, reason: &Reason) -> String {
    detail.and_then(service_text).unwrap_or_else(|| {
        calisto_client::copy::reason(&ResultStatus::Failed, Some(reason)).to_owned()
    })
}

/// The launcher's own reason is already Spanish.
pub fn launch_failed(when: Option<&str>, reason: &str) -> String {
    let when = when.map_or_else(String::new, |at| format!(" ({at})"));
    format!("El último intento de abrirla aislada falló{when}: {reason}")
}

pub fn changed_file(path: &str) -> String {
    format!("{path} cambió desde que Calisto lo escribió, así que no se quitó nada. Revisa ese archivo antes de volver a intentarlo.")
}

pub const CHECKING: &str = "Calisto está comprobando qué escribiría…";
pub const FIND_ALL_GRANTED: &str = "Las carpetas con su nombre ya las tiene concedidas.";

pub fn menu_line(name: &str, exec: &str) -> String {
    format!("en el menú · Exec=calisto-run {name} -- {exec}")
}

pub fn mime_title(count: usize, entry: &str) -> String {
    format!(
        "Tu mimeapps.list abre {} con {entry}",
        plural(
            u32::try_from(count).unwrap_or(u32::MAX),
            "tipo de archivo",
            "tipos de archivo"
        )
    )
}

pub fn remove_item(what: &str) -> String {
    format!("Quitar {what}")
}

/// The notice after a switch; `open` adds that it takes effect the next time.
pub fn changed(name: &str, what: &str, on: bool, open: bool) -> String {
    let verb = if on { "concedido" } else { "quitado" };
    let later = if open {
        " · vale al volver a abrirla"
    } else {
        ""
    };
    format!("{name}: «{what}» {verb}{later}")
}

pub fn isolated(name: &str) -> String {
    format!("{name}: aislada con Calisto")
}

pub fn folders_added(name: &str, count: usize) -> String {
    format!(
        "{name}: {}",
        plural(
            u32::try_from(count).unwrap_or(u32::MAX),
            "carpeta añadida",
            "carpetas añadidas"
        )
    )
}

pub fn profile_removed(name: &str) -> String {
    format!("Perfil de {name} quitado")
}

pub fn shell_title(name: &str) -> String {
    format!("{name} no se puede aislar")
}

pub fn not_yet_title(name: &str) -> String {
    format!("{name} no se puede aislar todavía")
}

/// The note of the confirm of an application that needs X11; `why` is one of the two rules.
pub fn own_x11_note(why: &str) -> String {
    format!(
        "Necesita X11: {why}. Tendrá un servidor X11 solo para ella, sin ver las demás ventanas."
    )
}

pub fn confirm_title(name: &str) -> String {
    format!("Aislar {name}")
}

pub fn own_entry_warning(entry: &str) -> String {
    format!("Ya tienes tu propio {entry}. Calisto guarda una copia y la deja como estaba al quitar el perfil.")
}

pub fn chromium_warning(evidence: &str) -> String {
    format!("Lleva Chromium ({evidence}): dentro de un perfil probablemente se cierre al abrirse.")
}

pub fn find_title(name: &str) -> String {
    format!("Carpetas de siempre de {name}")
}

/// Why a folder was proposed, by the place it is in.
pub fn folder_why(path: &str) -> Option<String> {
    ["~/.config", "~/.local/share", "~/.local/state", "~/.cache"]
        .into_iter()
        .find(|place| path.starts_with(&format!("{place}/")))
        .map(|place| format!("carpeta con el nombre de la app en {place}"))
}

pub fn remove_title(name: &str) -> String {
    format!("¿Quitar el perfil de {name}?")
}

/// The XDG folders the preview names.
pub fn xdg(path: &str) -> Option<&'static str> {
    Some(match path {
        "xdg-videos" => "~/Vídeos",
        "xdg-music" => "~/Música",
        "xdg-download" => "~/Descargas",
        "xdg-pictures" => "~/Imágenes",
        "xdg-documents" => "~/Documentos",
        _ => return None,
    })
}

// AppImage profiles.
pub const SUB_APPIMAGE_REVIEW: &str = "AppImage · revisión pendiente";
pub const ORIGIN: &str = "Origen";
pub const OPEN_MALAQUITA: &str = "Abrir en Malaquita";
pub const MALAQUITA_FAILED: &str = "No se pudo abrir Malaquita.";
pub const SIGNED: &str = "Firmado";
pub const SIGNED_CHIP: &str = "clave fijada";
pub const UNSIGNED: &str = "Sin firma";
pub const UNSIGNED_CHIP: &str = "sin firma";
pub const UNSIGNED_TEXT: &str = "El archivo no trae firma, como la mayoría de los AppImage. Calisto no puede saber quién lo hizo: solo comprueba que cada descarga coincide con lo que publica su servidor.";
pub const UPDATES: &str = "Actualizaciones";
pub const NO_UPDATES: &str = "Sin actualizaciones automáticas.";
pub const UP_TO_DATE: &str = "Está al día.";
pub const PREVIOUS: &str = "Versión anterior";
pub const NO_PREVIOUS: &str = "Todavía no hay: se guarda al actualizar por primera vez.";
pub const CONTENT: &str = "Contenido";
pub const ANTIVIRUS: &str = "Antivirus";
pub const NOT_SCANNED: &str = "Sin analizar.";
pub const PROPOSED: &str = "propuesto";
pub const PROGRAM: &str = "Su programa";
pub const PROGRAM_MONO: &str = "/app · solo lectura";
pub const PROGRAM_TEXT: &str = "El contenido del AppImage. Siempre está, no se puede quitar.";
pub const ICON_ROW: &str = "Icono";
pub const ELECTRON_TITLE: &str = "Es una app de Electron.";
pub const ELECTRON_TEXT: &str = "Arranca con --no-sandbox: el aislamiento propio de Chromium no funciona dentro de una caja de Calisto. La caja sigue siendo la barrera: no ve tus archivos, ni tus otras ventanas, ni lo que no le des aquí.";
pub const FRESH_TITLE: &str = "Recién instalada, todo cerrado.";
pub const FRESH_TEXT: &str = "Por lo que trae la imagen, Calisto propone lo marcado con «propuesto». No lo ha concedido: decide tú.";
pub const DETECTED_TITLE: &str = "El antivirus encontró algo en esta app";
pub const REVIEW_TEXT: &str =
    "Calisto no la instaló. Sigue abriéndose la versión de siempre hasta que lo revises.";
pub const REVIEW: &str = "Revisar";
pub const FAILED_LAST: &str = "El último intento falló";
pub const RUNNING_JOB: &str = "En curso";
pub const KEY_CHANGED_TEXT: &str = "Las versiones anteriores venían firmadas con la clave que Calisto fijó. Esta viene firmada con otra. Puede ser que hayan cambiado de clave, o un archivo que no es suyo.";
pub const KEY_UNSIGNED_TEXT: &str = "Las versiones anteriores venían firmadas con la clave que Calisto fijó. Esta no trae firma. Puede ser un descuido de quien la publica, o un archivo que no es suyo.";
pub const KEY_CHECK_TEXT: &str = "Compruébalo en la web del proyecto antes de aceptar. Si aceptas, la clave nueva queda fijada y la vieja deja de valer. Si no, todo sigue como está y Calisto volverá a preguntarte con la siguiente versión.";
pub const KEY_UNSIGNED_CHECK_TEXT: &str = "Compruébalo en la web del proyecto antes de aceptar. Si aceptas, Calisto olvida la clave fijada: las versiones siguientes, sin firma o firmadas con cualquier otra clave, se instalarán sin preguntarte. Si no, todo sigue como está y Calisto volverá a preguntarte con la siguiente versión.";
pub const KEY_CAVEAT: &str =
    "Escribir el nombre evita aceptar sin querer. No para a un programa tuyo que ya actúe como tú.";
pub const KEY_NEW_UNSIGNED: &str = "nueva    (sin firma)";
pub const KEEP_OLD: &str = "Seguir con la de siempre";
pub const ACCEPT_KEY: &str = "Aceptar la clave nueva";
pub const ACCEPT_UNSIGNED: &str = "Aceptar sin firma";

fn versioned(word: &str, version: Option<&str>) -> String {
    version.map_or_else(|| word.to_owned(), |v| format!("{word} {v}"))
}

pub fn appimage_sub(version: Option<&str>, available: Option<&str>) -> String {
    let mut line = version.map_or_else(|| "AppImage".to_owned(), |v| format!("AppImage · {v}"));
    if let Some(new) = available {
        line.push_str(&format!(" · hay {new}"));
    }
    line
}

pub fn appimage_head(id: &str, version: Option<&str>) -> String {
    format!("{id} · {}", versioned("AppImage", version))
}

pub fn appimage_title(version: Option<&str>) -> String {
    versioned("AppImage", version)
}

pub fn installed_on(when: &str) -> String {
    format!("instalado el {when}")
}

/// The last four groups of a fingerprint.
pub fn short_print(print: &str) -> String {
    let groups = print_groups(print);
    format!(
        "huella … {}",
        groups[groups.len().saturating_sub(4)..].join(" ")
    )
}

fn print_groups(print: &str) -> Vec<String> {
    let chars: Vec<char> = print.chars().filter(|c| !c.is_whitespace()).collect();
    chars
        .chunks(4)
        .map(|group| group.iter().collect())
        .collect()
}

/// A fingerprint in two lines after `head`, the second aligned under the first.
fn print_lines(head: &str, print: Option<&str>) -> Vec<String> {
    let groups = print.map(print_groups).unwrap_or_default();
    let mut lines: Vec<String> = groups
        .chunks(5)
        .enumerate()
        .map(|(at, five)| {
            let head = if at == 0 { head } else { "" };
            format!("{head:<9}{}", five.join(" "))
        })
        .collect();
    if lines.is_empty() {
        lines.push(head.to_owned());
    }
    lines
}

pub fn key_pinned(print: Option<&str>, uid: Option<&str>, since: Option<String>) -> Vec<String> {
    let mut lines = print_lines("fijada", print);
    lines.extend(uid.map(|uid| format!("{:<9}«{uid}»", "")));
    lines.extend(since.map(|since| format!("{:<9}desde el {since}", "")));
    lines
}

pub fn key_new(print: Option<&str>, uid: Option<&str>) -> Vec<String> {
    let mut lines = print_lines("nueva", print);
    lines.extend(uid.map(|uid| format!("{:<9}«{uid}»", "")));
    lines
}

pub fn signed_text(uid: Option<&str>, pinned: Option<&str>) -> String {
    let who = uid.map_or_else(String::new, |uid| format!("«{uid}». "));
    let when = pinned.map_or_else(String::new, |at| format!(" el {at}"));
    format!("{who}Calisto fijó esta clave{when}: una versión nueva tiene que venir firmada con ella, o te lo pregunta.")
}

pub fn update_from(host: &str) -> String {
    format!("Desde {host}.")
}

pub fn update_checked(when: &str) -> String {
    format!("Última comprobación: {when}.")
}

pub fn update_failed(error: &str) -> String {
    let said = service_text(error).unwrap_or_else(|| "no se pudo comprobar".to_owned());
    format!("La última comprobación falló: {said}.")
}

pub fn update_waits(version: Option<&str>) -> String {
    match version {
        Some(v) => format!("La {v} espera tu revisión."),
        None => "Una versión nueva espera tu revisión.".to_owned(),
    }
}

pub fn update_new(version: &str) -> String {
    format!("Hay una versión nueva: {version}. Se instala desde Malaquita.")
}

pub fn today(time: &str) -> String {
    format!("hoy, {time}")
}

pub fn previous_text(version: Option<&str>, size: &str, name: &str) -> String {
    let which = version.map_or_else(|| "la anterior".to_owned(), |v| format!("la {v}"));
    format!("Guardada {which} ({size}), comprimida. Volver a ella tarda unos segundos y se hace desde Malaquita o con «calisto appimage atras {name}».")
}

pub fn tree_mono(tree: &str) -> String {
    format!("{tree} → /app")
}

pub fn content_text(tree: &str, file: &str) -> String {
    format!("{tree} extraídos de su archivo de {file}, que se guarda al lado para poder volver a él. Calisto lo leyó sin ejecutarlo. La app lo ve en /app, solo para leer.")
}

pub fn scanned(when: Option<&str>, detected: Option<&str>) -> String {
    let when = when.map_or_else(String::new, |at| format!(" {at}"));
    match detected {
        Some(what) => format!("Analizado{when} · detectado: {what}."),
        None => format!("Analizado{when} · limpio."),
    }
}

pub fn detected_text(what: Option<&str>) -> String {
    let what = what.map_or_else(|| "algo".to_owned(), |what| format!("«{what}»"));
    format!("Reconoce {what}. Calisto no la abrirá en su perfil: al intentarlo desde el menú te ofrecerá «Abrir sin perfil esta vez».")
}

pub fn icon_mono(path: &str) -> String {
    format!("{path} · sacado de la imagen")
}

pub fn proposes(why: &str) -> String {
    format!("Calisto lo propone: {why}.")
}

pub fn review_title(version: Option<&str>, unsigned: bool) -> String {
    let which = version.map_or_else(|| "La versión nueva".to_owned(), |v| format!("La {v}"));
    if unsigned {
        format!("{which} llega sin firma, y las anteriores venían firmadas")
    } else {
        format!("{which} viene firmada con otra clave")
    }
}

pub fn key_title(name: &str, version: Option<&str>, unsigned: bool) -> String {
    let which = versioned(name, version);
    if unsigned {
        format!("{which} llega sin firma")
    } else {
        format!("{which}: otra clave")
    }
}

pub fn type_name(name: &str) -> String {
    format!("Escribe «{name}» para aceptar")
}

pub fn key_accepted(name: &str, version: Option<&str>, unsigned: bool) -> String {
    let what = if unsigned {
        "versión sin firma aceptada"
    } else {
        "clave nueva aceptada"
    };
    let which = version.map_or_else(String::new, |v| format!(" · instalada la {v}"));
    format!("{name}: {what}{which}")
}

pub fn managed_title(name: &str) -> String {
    format!("{name} es un AppImage")
}

pub fn managed_text(name: &str) -> String {
    format!("Su perfil se quita con el AppImage, desde Malaquita (Instalados) o con «calisto appimage quitar {name}» en una terminal.")
}

pub fn job_line(kind: &str, phase: &str, percent: Option<u64>) -> String {
    let kind = match kind {
        "install" => "Instalando",
        "update" => "Actualizando",
        "rollback" => "Volviendo a la anterior",
        _ => "Trabajando",
    };
    let phase = match phase {
        "download" => "descargando",
        "verify" => "comprobando",
        "extract" => "extrayendo",
        "scan" => "analizando",
        "switch" => "cambiando de versión",
        _ => "en marcha",
    };
    let done = percent.map_or_else(String::new, |p| format!(" · {p} %"));
    format!("{kind}: {phase}{done}")
}

/// Why Calisto refused or failed something of an `AppImage` named `name`, where the client's
/// words would speak of a package or a setting. `x11` is what Calisto says of the own X server now.
pub fn appimage_reason(reason: &Reason, name: &str, x11: X11Support) -> Option<String> {
    let text = match reason {
        Reason::TypedMismatch => {
            return Some(format!(
                "El nombre escrito no es «{name}». No se aceptó nada."
            ))
        }
        Reason::Changed | Reason::ChangedSince => "La descarga que esperaba cambió mientras la mirabas. Vuelve a revisarla; no se aceptó nada.",
        Reason::NotPending => "Esa revisión ya no está pendiente. Nada ha cambiado.",
        Reason::Busy => "Calisto está con otro AppImage. Prueba cuando termine.",
        Reason::Detected => "El antivirus encontró algo en esa versión: no se instaló.",
        Reason::BadSignature => "La firma del archivo no es válida: no se instaló.",
        Reason::ReviewNeeded => "La versión nueva espera tu revisión. No se instaló.",
        Reason::DownloadFailed => "La descarga falló. Nada ha cambiado.",
        Reason::Mismatch => {
            "Lo descargado no coincide con lo que publica su servidor. No se instaló."
        }
        Reason::NoUpdate => "No hay una versión más nueva que instalar.",
        Reason::TooLarge => "El AppImage es demasiado grande para Calisto. No se instaló.",
        Reason::PayloadUnsupported => "Calisto no sabe leer este AppImage. No se instaló.",
        Reason::X11Required => match x11 {
            X11Support::BridgeMissing => {
                "La versión nueva necesita X11 y falta «xwayland-satellite». No se instaló."
            }
            // The programs are there now: the failure is from before.
            X11Support::Ready => "La versión nueva necesita X11 y no se instaló. Vuelve a intentarlo.",
            X11Support::Older | X11Support::Unknown => {
                "La versión nueva necesita X11 y no se puede aislar. No se instaló."
            }
        },
        _ => return None,
    };
    Some(text.to_owned())
}
