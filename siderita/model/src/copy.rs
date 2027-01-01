// language-contract: product-copy
//! The words a person reads in Siderita's window: the one file of product copy
//! (Spanish), from the Qt build's strings unless the approved spec changes
//! them. Every other file is English.

/// The application's name, in the window's title.
pub const APP_NAME: &str = "Siderita";

// Heading of a location and the side panel's section labels.
pub const HEADING_HOME: &str = "Inicio";
pub const HEADING_TRASH: &str = "Papelera";
pub const HEADING_RECENT: &str = "Recientes";
pub const HEADING_SEARCH: &str = "Resultados";
pub const SECTION_PLACES: &str = "Lugares";
pub const SECTION_DEVICES: &str = "Dispositivos";
pub const SECTION_PHONE: &str = "Móvil";
pub const SECTION_FAVORITES: &str = "Favoritos";
pub const SECTION_BOOKMARKS: &str = "Marcadores";
pub const PLACE_HOME: &str = "Inicio";
pub const PLACE_DESKTOP: &str = "Escritorio";
pub const PLACE_DOCUMENTS: &str = "Documentos";
pub const PLACE_DOWNLOADS: &str = "Descargas";
pub const PLACE_MUSIC: &str = "Música";
pub const PLACE_PICTURES: &str = "Imágenes";
pub const PLACE_VIDEOS: &str = "Vídeos";
pub const PLACE_RECENT: &str = "Recientes";
pub const PLACE_TRASH: &str = "Papelera";

/// The label of the eject button of the volume `name`.
pub fn eject(name: &str) -> String {
    format!("Expulsar {name}")
}

/// The trailing text of the devices header: `N ocultos`.
pub fn hidden_count(n: usize) -> String {
    format!("{n} ocultos")
}

// Info panel.
pub const INFO_FOLDER: &str = "Carpeta";
pub const INFO_ITEM: &str = "Elemento";
pub const INFO_SELECTION: &str = "Selección";
pub const INFO_TRASH: &str = "Papelera";
pub const INFO_RECENT: &str = "Recientes";
pub const INFO_SEARCH: &str = "Búsqueda";

pub fn items_count(n: usize) -> String {
    if n == 1 {
        "1 elemento".to_owned()
    } else {
        format!("{n} elementos")
    }
}

pub fn selected_count(n: usize) -> String {
    format!("{n} seleccionados")
}

pub fn direct_size(size: &str) -> String {
    format!("Directo {size}")
}

pub const KIND_FOLDER: &str = "Carpeta";
pub const KIND_FILE: &str = "Archivo";
pub const KIND_SYMLINK: &str = "Enlace simbólico";
pub const KIND_OTHER: &str = "Otro";
/// The short kind of the details column.
pub const TYPE_LINK: &str = "Enlace";

/// Month abbreviations of the compact date, January first.
pub const MONTHS: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

// Details header and the view menu.
pub const COLUMN_NAME: &str = "Nombre";
pub const COLUMN_SIZE: &str = "Tamaño";
pub const COLUMN_DATE: &str = "Fecha";
pub const COLUMN_TYPE: &str = "Tipo";
pub const MENU_VIEW: &str = "Vista";
pub const MENU_SORT: &str = "Ordenar por";
pub const MENU_DIRECTION: &str = "Sentido";
pub const VIEW_GRID: &str = "Cuadrícula";
pub const VIEW_LIST: &str = "Lista";
pub const VIEW_DETAILS: &str = "Detalles";
pub const SORT_MODIFIED: &str = "Fecha de modificación";
pub const SORT_ASCENDING: &str = "Ascendente";
pub const SORT_DESCENDING: &str = "Descendente";

// Capsule and size card.
pub const TIP_SHOW_HIDDEN: &str = "Mostrar elementos ocultos";
pub const TIP_HIDE_HIDDEN: &str = "Ocultar elementos ocultos";
pub const TIP_VIEW_SORT: &str = "Vista y orden";
pub const TIP_SIZES: &str = "Ajustar tamaños";
pub const SIZES_ICONS: &str = "Iconos";
pub const SIZES_TEXT: &str = "Texto";
pub const SIZES_CONTENT: &str = "Contenido";
pub const SIZES_INTERFACE: &str = "Interfaz";
pub const SIZES_SIDEBAR: &str = "Barra lateral";

// Top bar.
pub const PATH_EDIT: &str = "Editar ubicación";
pub const SEARCH_PLACEHOLDER: &str = "Buscar aquí y en subcarpetas";
pub const SEARCH_OPEN: &str = "Buscar";
pub const SEARCH_CLOSE: &str = "Cerrar búsqueda";
pub const SEARCH_FOCUS: &str = "Enfocar búsqueda";
pub const SEARCH_CLEAR: &str = "Limpiar búsqueda";

// Tabs.
pub const TAB_UNKNOWN: &str = "…";
pub const TAB_NEW: &str = "Nueva pestaña";
pub const TAB_CLOSE: &str = "Cerrar pestaña";

// Context headers.
pub const SEARCH_STOP: &str = "Detener la búsqueda";
pub const SEARCH_END: &str = "Cerrar la búsqueda";
pub const BACK: &str = "Volver";
pub const TRASH_EMPTY_ASK: &str = "¿Vaciar? No se puede deshacer";
pub const TRASH_EMPTY: &str = "Vaciar la papelera";
pub const TRASH_EMPTY_NOW: &str = "Vaciar definitivamente";
pub const TRASH_RESTORE_ALL: &str = "Restaurar todo";

pub fn search_running(query: &str) -> String {
    format!("Buscando «{query}»…")
}

pub fn search_done(query: &str, hits: usize, folders: usize) -> String {
    format!("«{query}» · {hits} coincidencias · {folders} carpetas exploradas")
}

pub fn recent_pill(n: usize) -> String {
    if n == 0 {
        "Recientes  ·  sin elementos".to_owned()
    } else {
        format!("Recientes  ·  {n}")
    }
}

pub fn trash_pill(n: usize) -> String {
    if n == 0 {
        "Papelera  ·  vacía".to_owned()
    } else {
        format!("Papelera  ·  {n}")
    }
}

// Empty states.
pub const EMPTY_FOLDER: &str = "Carpeta vacía";
pub const EMPTY_FOLDER_HINT: &str = "No hay elementos que mostrar.";
pub const EMPTY_SEARCH: &str = "Sin coincidencias";
pub const EMPTY_SEARCH_HINT: &str = "Prueba con otra búsqueda.";

/// A size column of a folder, which has none.
pub const NO_SIZE: &str = "—";

/// The list row's second line: the kind and the size.
pub fn kind_and_size(kind: &str, size: &str) -> String {
    format!("{kind} · {size}")
}

/// The compact date: `28 jul 2026 · 19:51` (`month` is 1 to 12).
pub fn date_compact(day: i64, month: usize, year: i64, hour: i64, minute: i64) -> String {
    let name = MONTHS.get(month.wrapping_sub(1)).copied().unwrap_or("");
    format!("{day} {name} {year} · {hour:02}:{minute:02}")
}

// Reading folders (spec "Notices and errors", E1; `boards3.js` `ERRS`).
/// The loading notice, 500 ms into a read that has not landed.
pub const READING_FOLDER: &str = "Leyendo carpeta…";
/// What the loading notice turns into when its read lands.
pub const FOLDER_READ: &str = "Carpeta leída";
/// A typed location that is empty.
pub const TYPE_A_PATH: &str = "Escribe una ruta de este equipo";

/// The one notice of a folder that could not be read, keyed on the error's
/// kind; `name` is the folder's lossy name.
pub fn read_error(kind: std::io::ErrorKind, name: &str) -> String {
    match kind {
        std::io::ErrorKind::PermissionDenied => format!("No tienes permiso para abrir «{name}»"),
        std::io::ErrorKind::NotFound => format!("«{name}» ya no existe"),
        std::io::ErrorKind::NotADirectory => format!("«{name}» no es una carpeta"),
        _ => format!("No se pudo abrir «{name}»"),
    }
}

// Entry display text (`display.rs`).
pub const ALREADY_HERE_ONE: &str = "El elemento ya está en esta carpeta";
pub const ALREADY_HERE_MANY: &str = "Los elementos ya están en esta carpeta";

/// The batch line of an entry a cross-disk copy finished only in part.
pub fn left_behind(name: &str, count: usize) -> String {
    format!(
        "{name}: {count} elemento(s) añadido(s) o cambiado(s) mientras se copiaba no se movieron y siguen donde estaban"
    )
}

// Launching programs (`apps.rs`, `shell.rs`).
pub const XDG_MIME_REFUSED: &str = "«xdg-mime» no pudo fijar la aplicación predeterminada";
pub const NO_TERMINAL: &str = "No se encontró ninguna terminal (define $TERMINAL)";

pub fn xdg_mime_failed(error: &str) -> String {
    format!("No se pudo ejecutar «xdg-mime»: {error}")
}

pub fn missing_launcher(program: &str) -> String {
    format!("No se encontró «{program}» para abrir el archivo")
}

pub fn unknown_application(id: &str) -> String {
    format!("No se encontró la aplicación «{id}»")
}

pub fn application_without_program(name: &str) -> String {
    format!("«{name}» no indica qué programa ejecutar")
}

pub fn open_failed(error: &str) -> String {
    format!("No se pudo abrir el archivo: {error}")
}

pub fn terminal_failed(error: &str) -> String {
    format!("No se pudo abrir la terminal: {error}")
}

// Menus (`menus.rs`; spec "Menus", batch 2 `dialogs.js`).
pub const MENU_OPEN: &str = "Abrir";
pub const MENU_OPEN_FOLDER: &str = "Abrir carpeta";
pub const MENU_OPEN_IN: &str = "Abrir en";
pub const APP_GRAFITA: &str = "Grafita";
pub const APP_FLUORITA: &str = "Fluorita";
pub const APP_CALCITA: &str = "Calcita";
pub const APP_HEMATITA: &str = "Hematita";
pub const MENU_SEND_PHONE: &str = "Enviar al móvil";
pub const MENU_OPEN_WITH: &str = "Abrir con…";
pub const MENU_OPEN_TAB: &str = "Abrir en pestaña nueva";
pub const MENU_ADD_BOOKMARK: &str = "Añadir a marcadores";
pub const MENU_ADD_FAVORITE: &str = "Añadir a favoritos";
pub const MENU_REMOVE_FAVORITE: &str = "Quitar de favoritos";
pub const MENU_RENAME: &str = "Renombrar";
pub const MENU_COPY: &str = "Copiar";
pub const MENU_CUT: &str = "Cortar";
pub const MENU_TRASH: &str = "Enviar a la papelera";
pub const MENU_EXTRACT: &str = "Extraer aquí";
pub const MENU_COMPRESS: &str = "Comprimir…";
pub const MENU_CHANGE_ICON: &str = "Cambiar icono…";
pub const MENU_ICON_COLOR: &str = "Color del icono";
pub const MENU_PROPERTIES: &str = "Propiedades";
pub const MENU_RESTORE: &str = "Restaurar";
pub const MENU_PURGE: &str = "Borrar permanentemente…";
pub const MENU_NEW_FOLDER: &str = "Nueva carpeta";
pub const MENU_NEW_FILE: &str = "Nuevo archivo";
pub const MENU_PASTE: &str = "Pegar";
pub const MENU_UNDO: &str = "Deshacer";
pub const MENU_SELECT_ALL: &str = "Seleccionar todo";
pub const MENU_TERMINAL: &str = "Abrir terminal aquí";
pub const MENU_FORGET_VIEW: &str = "Olvidar la vista de esta carpeta";
pub const MENU_REFRESH: &str = "Actualizar";
pub const MENU_SHOW_IN_FOLDER: &str = "Mostrar en su carpeta";
pub const MENU_SHOW_HIDDEN_PLACES: &str = "Mostrar lugares ocultos";
pub const MENU_RENAME_VOLUME: &str = "Cambiar nombre";
pub const MENU_FORMAT: &str = "Formatear…";
pub const MENU_HIDE_DEVICE: &str = "Ocultar dispositivo";
pub const MENU_SHOW_HIDDEN_DEVICES: &str = "Mostrar dispositivos ocultos";
pub const MENU_MOVE_UP: &str = "Subir";
pub const MENU_MOVE_DOWN: &str = "Bajar";
pub const MENU_REMOVE_BOOKMARK: &str = "Quitar de marcadores";
pub const ICON_AUTOMATIC: &str = "Automático";
/// The accent swatches' names, in `icons::ACCENT_KEYS` order.
pub const ACCENT_NAMES: [&str; 6] = ["Azul", "Cian", "Verde", "Violeta", "Coral", "Ámbar"];

// Key hints at the end of a row (M2).
pub const KEY_OPEN: &str = "Intro";
pub const KEY_MIDDLE_CLICK: &str = "Clic central";
pub const KEY_RENAME: &str = "F2";
pub const KEY_COPY: &str = "Ctrl+C";
pub const KEY_CUT: &str = "Ctrl+X";
pub const KEY_TRASH: &str = "Supr";
pub const KEY_NEW_FOLDER: &str = "Ctrl+Mayús+N";
pub const KEY_PASTE: &str = "Ctrl+V";
pub const KEY_UNDO: &str = "Ctrl+Z";
pub const KEY_SELECT_ALL: &str = "Ctrl+A";
pub const KEY_REFRESH: &str = "F5";
pub const KEY_HIDDEN: &str = "Ctrl+H";

pub fn send_to_phone(name: &str) -> String {
    format!("Enviar a {name}")
}

pub fn rename_many(n: usize) -> String {
    format!("Renombrar {n} elementos…")
}

pub fn copy_many(n: usize) -> String {
    format!("Copiar {n} elementos")
}

pub fn cut_many(n: usize) -> String {
    format!("Cortar {n} elementos")
}

pub fn trash_many(n: usize) -> String {
    format!("Enviar {n} a la papelera")
}

pub fn extract_many(n: usize) -> String {
    format!("Extraer {n} archivos aquí")
}

pub fn compress_many(n: usize) -> String {
    format!("Comprimir {n} elementos…")
}

/// `Ocultar «Descargas»`: the place's name as the side panel shows it.
pub fn hide_place(name: &str) -> String {
    format!("Ocultar «{name}»")
}

// Dialogs (spec "Dialogs"; Qt strings in `siderita-qt-menus-dialogs.md` §2,
// the new lines from the approved batch 2).
pub const DIALOG_CANCEL: &str = "Cancelar";
pub const DIALOG_CLOSE: &str = "Cerrar";
pub const DIALOG_SKIP: &str = "Omitir";
pub const NEW_FOLDER_TITLE: &str = "Nueva carpeta";
pub const NEW_FILE_TITLE: &str = "Nuevo archivo";
/// The approved verb for both new-name dialogs, in place of «Aceptar».
pub const NEW_CREATE: &str = "Crear";
pub const NAME_LABEL: &str = "Nombre";
pub const NAME_SLASH: &str = "El nombre no puede llevar «/»";
pub const NAME_RESERVED: &str = "«.» y «..» están reservados";
pub const NAME_NUL: &str = "El nombre no puede llevar un byte nulo";
pub const NAME_TOO_LONG: &str = "El nombre admite 255 bytes como máximo";

pub fn name_exists(name: &str) -> String {
    format!("«{name}» ya existe en esta carpeta")
}

pub fn batch_title(n: usize) -> String {
    format!("Renombrar {n} elementos")
}

pub const BATCH_FIND: &str = "Buscar";
pub const BATCH_REPLACE: &str = "Reemplazar por";
pub const BATCH_PATTERN: &str = "Patrón, p. ej. foto-##";
pub const BATCH_START: &str = "Empezar en";
pub const BATCH_HELP: &str =
    "El patrón sustituye el nombre y conserva la extensión; # es el número.";
pub const BATCH_CLASH: &str = "Hay nombres repetidos o ya usados (marcados abajo).";
pub const BATCH_RENAME: &str = "Renombrar";

pub fn compress_title(n: usize) -> String {
    if n == 1 {
        "Comprimir".to_owned()
    } else {
        format!("Comprimir {n} elementos")
    }
}

pub const COMPRESS_VERB: &str = "Comprimir";
pub const COMPRESS_NAME_LABEL: &str = "Nombre del archivo";
pub const COMPRESS_FORMAT_ZIP: &str = "ZIP";
pub const COMPRESS_FORMAT_TARGZ: &str = "TAR.GZ";
pub const COMPRESS_HELP_ZIP: &str = "Se abre en cualquier sistema.";
pub const COMPRESS_HELP_TARGZ: &str =
    "Conserva permisos y nombres tal cual; Windows necesita un programa aparte.";
/// The stem of a compressed selection made at the filesystem root.
pub const COMPRESS_ROOT_STEM: &str = "archivos";

/// The name a taken one becomes: `stem (nuevo)`, `stem (nuevo 2)`…
pub fn compress_taken(stem: &str, n: usize) -> String {
    if n <= 1 {
        format!("{stem} (nuevo)")
    } else {
        format!("{stem} (nuevo {n})")
    }
}

pub const PASSWORD_TITLE: &str = "Archivo protegido";
pub const PASSWORD_WRONG_TITLE: &str = "Contraseña incorrecta";
pub const PASSWORD_PLACEHOLDER: &str = "Contraseña";
pub const PASSWORD_EXTRACT: &str = "Extraer";

pub fn password_needed(archive: &str) -> String {
    format!("«{archive}» necesita una contraseña para extraerse.")
}

pub fn password_retry(archive: &str) -> String {
    format!("«{archive}» no se abre con esa contraseña. Inténtalo otra vez.")
}

pub const CONFLICT_TITLE: &str = "Ya existe";
pub const CONFLICT_KEEP_BOTH: &str = "Conservar ambos";
pub const CONFLICT_REPLACE: &str = "Reemplazar";

pub fn conflict_body(name: &str, remaining_after: usize) -> String {
    let base = format!("«{name}» ya existe en esta carpeta.");
    match remaining_after {
        0 => base,
        1 => format!("{base} Queda 1 conflicto después de este."),
        n => format!("{base} Quedan {n} conflictos después de este."),
    }
}

pub fn conflict_all(n: usize) -> String {
    format!("Aplicar a los {n} conflictos")
}

pub const PURGE_TITLE: &str = "¿Borrar para siempre?";
pub const PURGE_VERB: &str = "Borrar";

pub fn purge_body(names: &[String]) -> String {
    match names {
        [one] => format!("«{one}» se borrará y no se podrá recuperar."),
        many => format!(
            "{} elementos se borrarán y no se podrán recuperar.",
            many.len()
        ),
    }
}

pub fn format_title(volume: &str) -> String {
    format!("Formatear «{volume}»")
}

pub fn format_capacity(size: &str) -> String {
    format!("Capacidad: {size}")
}

pub const FORMAT_VERB: &str = "Formatear";
pub const FORMAT_FS_LABEL: &str = "Sistema de archivos";
pub const FORMAT_NAME_LABEL: &str = "Nombre";
pub const FORMAT_QUICK: &str = "Formato rápido";
pub const FORMAT_WHOLE: &str = "Borrar todo el disco y crear una sola partición";
pub const FORMAT_TOO_SMALL: &str = "FAT32 necesita un volumen de al menos 64 MiB";
pub const FORMAT_GONE: &str = "La unidad ya no está conectada";
pub const FORMAT_CHANGED: &str = "La unidad ha cambiado desde que se abrió este diálogo";
pub const FORMAT_HINT_EXFAT: &str = "Compatible con Windows, macOS, TV y cámaras";
pub const FORMAT_HINT_FAT32: &str = "Aparatos antiguos; archivos de hasta 4 GB";
pub const FORMAT_HINT_NTFS: &str = "Para Windows";
pub const FORMAT_HINT_EXT4: &str = "Solo Linux";
pub const FORMAT_HINT_BTRFS: &str = "Solo Linux, con instantáneas";

pub fn format_warning(target: &str, size: &str) -> String {
    format!("Se borrará todo lo que hay en {target} ({size}).")
}

pub fn label_fat_forbidden(bad: char) -> String {
    format!("En FAT32 el nombre no puede llevar «{bad}»")
}

pub fn label_fat_latin(bad: char) -> String {
    format!("En FAT32 el nombre solo admite letras latinas: «{bad}» no cabe")
}

pub const LABEL_FAT_LONG: &str = "En FAT32 el nombre admite 11 caracteres como máximo";
pub const LABEL_EXFAT_LONG: &str = "En exFAT el nombre admite 15 caracteres como máximo";
pub const LABEL_NTFS_LONG: &str = "En NTFS el nombre admite 32 caracteres como máximo";
pub const LABEL_EXT4_LONG: &str = "En ext4 el nombre admite 16 bytes como máximo";
pub const LABEL_BTRFS_LONG: &str = "En btrfs el nombre admite 255 bytes como máximo";

pub const PROP_SIZE: &str = "Tamaño";
pub const PROP_FREE: &str = "Espacio libre";
pub const PROP_FORMAT: &str = "Formato";
pub const PROP_MODIFIED: &str = "Modificado";
pub const PROP_PERMISSIONS: &str = "Permisos";
pub const PROP_LINK: &str = "Enlace a";
pub const PROP_CALCULATING: &str = "Calculando…";
pub const PROP_UNREADABLE_SIZE: &str = "No legible";
pub const PROP_UNAVAILABLE: &str = "No disponible";
pub const PROP_SPECIAL: &str = "Especial";

pub fn free_of(free: &str, total: &str) -> String {
    format!("{free} libres de {total}")
}

pub fn open_with_title(name: &str) -> String {
    format!("Abrir «{name}» con")
}

pub const OPEN_WITH_DEFAULT_BADGE: &str = "predeterminada";
pub const OPEN_WITH_EMPTY: &str = "No hay aplicaciones que declaren este tipo";
pub const OPEN_WITH_LOADING: &str = "Buscando aplicaciones…";
pub const OPEN_WITH_OPEN: &str = "Abrir";
pub const OPEN_WITH_MAKE_DEFAULT: &str = "Predeterminar y abrir";

// The portal's app chooser (SID-AC-1).
pub const CHOOSER_WINDOW_TITLE: &str = "Abrir con";
pub const OPEN_WITH_LAST_BADGE: &str = "la última vez";
pub const CHOOSER_EMPTY: &str = "Ninguna aplicación instalada abre este tipo de archivo.";
pub const CHOOSER_SEARCH_PLACEHOLDER: &str = "Buscar aplicación";
pub const CHOOSER_STORE: &str = "Buscar en la tienda";

pub fn chooser_title_link(host: &str) -> String {
    format!("Abrir {host} con")
}

pub fn chooser_subtitle(description: Option<&str>, content_type: &str) -> String {
    match description {
        Some(description) => format!("{description} · {content_type}"),
        None => content_type.to_owned(),
    }
}

pub fn chooser_requester(name: &str) -> String {
    format!("Lo pide {name}")
}

pub fn chooser_no_match(q: &str) -> String {
    format!("Ninguna aplicación coincide con «{q}».")
}

pub const ICON_TITLE: &str = "Elegir icono";
pub const ICON_RESET: &str = "Restablecer";
pub const ICON_FOLDER_DEFAULT: &str = "carpeta";
pub const ICON_FILE_DEFAULT: &str = "archivo";

// File operations (spec "Side panel and info panel", P2; Qt
// `controller/{jobs,fileops,paste}.rs`; batch 2 `extra3.js`).
pub const JOB_COPY: &str = "Copiando…";
pub const JOB_MOVE: &str = "Moviendo…";
pub const JOB_TRASH: &str = "Enviando a la papelera…";
pub const JOB_RESTORE: &str = "Restaurando…";
pub const JOB_PURGE: &str = "Borrando…";
pub const UNDO_RENAME: &str = "Deshacer renombrar";
pub const UNDO_MOVE: &str = "Deshacer mover";
pub const UNDO_TRASH: &str = "Deshacer enviar a la papelera";
pub const JOB_PAUSE: &str = "Pausar";
pub const JOB_RESUME: &str = "Reanudar";
pub const JOB_CANCEL: &str = "Cancelar";
pub const CANCELLED: &str = "Operación cancelada";
pub const PASTE_CANCELLED: &str = "Pegado cancelado";
/// The word a kept-both name carries: `nota (copia).txt`.
pub const KEEP_BOTH_MARKER: &str = "copia";

/// `Copiando… 42 %`: one job's line in the P2 row.
pub fn job_percent(verb: &str, percent: u32) -> String {
    format!("{verb} {percent} %")
}

/// `3 operaciones`.
pub fn jobs_count(n: usize) -> String {
    format!("{n} operaciones")
}

/// A live notice's summary: `Copiando 214 archivos a USB`, from a job's
/// label (`Copiando…`).
pub fn live_summary(label: &str, total: usize, into: Option<&str>) -> String {
    let verb = label.trim_end_matches('…');
    let what = live_entries(total);
    match into {
        Some(folder) => format!("{verb} {what} a {folder}"),
        None => format!("{verb} {what}"),
    }
}

/// The summary of a send to the Trash, whose verb goes around the count.
pub fn live_trash(total: usize) -> String {
    format!("Enviando {} a la papelera", live_entries(total))
}

fn live_entries(n: usize) -> String {
    match n {
        1 => "1 archivo".to_owned(),
        n => format!("{n} archivos"),
    }
}

/// `vacaciones-014.raw · quedan 2 min`, the time rounded up to minutes.
pub fn live_left(name: &str, left: std::time::Duration) -> String {
    let secs = left.as_secs();
    let minutes = secs.div_ceil(60);
    let time = match (secs, minutes) {
        (0..=59, _) => "queda menos de 1 min".to_owned(),
        (_, 1) => "queda 1 min".to_owned(),
        (_, 2..=59) => format!("quedan {minutes} min"),
        _ => format!("quedan {} h {} min", minutes / 60, minutes % 60),
    };
    format!("{name} · {time}")
}

/// `12.4 MiB copiados`.
pub fn copied(size: &str) -> String {
    format!("{size} copiados")
}

/// `3 de 12`: entries done of a batch.
pub fn of_count(done: usize, total: usize) -> String {
    format!("{done} de {total}")
}

pub fn skipped(n: usize) -> String {
    format!("{n} omitidos")
}

/// The first line of a batch where only some writes failed.
pub fn failed_of(failed: usize, total: usize) -> String {
    format!("{failed} de {total} operaciones fallaron")
}

pub fn start_failed(error: &str) -> String {
    format!("No se pudo iniciar la operación: {error}")
}

/// The name a domain error is about, as the person reads it.
fn quoted(path: &std::path::Path) -> String {
    crate::display::display_name(path)
}

/// A write's failure in Spanish, keyed on the domain error (batch 2 `ERRS`);
/// its English text goes to the log only.
pub fn op_error(error: &siderita_ops::OpError) -> String {
    use siderita_ops::{NameError, OpError};
    use std::io::ErrorKind;
    match error {
        OpError::Cancelled => CANCELLED.to_owned(),
        OpError::InvalidName(NameError::Separator) => "Un nombre no puede llevar «/»".to_owned(),
        OpError::InvalidName(NameError::Reserved) => "«.» y «..» no valen como nombre".to_owned(),
        OpError::InvalidName(NameError::Empty) => "El nombre no puede estar vacío".to_owned(),
        OpError::InvalidName(NameError::InteriorNul) => NAME_NUL.to_owned(),
        OpError::AlreadyExists { path } => format!("Ya existe «{}» en el destino", quoted(path)),
        OpError::SourceMissing { path } => format!("«{}» ya no existe", quoted(path)),
        OpError::DestinationInsideSource { source, .. } => {
            format!("No se puede copiar «{}» dentro de sí misma", quoted(source))
        }
        OpError::SourceInsideTarget { source, target } => format!(
            "No se puede reemplazar «{}» por «{}», que está dentro",
            quoted(target),
            quoted(source)
        ),
        OpError::MountPoint { path } => format!(
            "En «{}» hay un disco montado: no se puede enviar a la papelera",
            quoted(path)
        ),
        OpError::UnsupportedFileType { path } => {
            format!("«{}» es de un tipo que Siderita no copia", quoted(path))
        }
        OpError::Io { path, .. } if path.as_os_str().is_empty() => {
            "No se encontró la papelera de este usuario".to_owned()
        }
        OpError::Io { path, kind, .. } => match kind {
            ErrorKind::PermissionDenied => format!("No tienes permiso sobre «{}»", quoted(path)),
            ErrorKind::NotFound => format!("«{}» ya no existe", quoted(path)),
            ErrorKind::StorageFull => format!("No queda espacio para «{}»", quoted(path)),
            ErrorKind::ReadOnlyFilesystem => {
                format!("«{}» está en un disco de solo lectura", quoted(path))
            }
            _ => format!("No se pudo completar la operación con «{}»", quoted(path)),
        },
    }
}

// Archives (Qt `controller/archive.rs`).
pub const JOB_EXTRACT: &str = "Extrayendo…";
pub const JOB_COMPRESS: &str = "Comprimiendo…";
/// The word a freed extraction folder name carries.
pub const EXTRACT_MARKER: &str = "extraído";
pub const ARCHIVE_NAME_INVALID: &str = "Nombre de archivo no válido";
const PASSWORD_SKIPPED: &str = "hace falta la contraseña";

/// The read-out of an extraction, with the total when it is known.
pub fn extracted(moved: &str, expected: Option<&str>) -> String {
    match expected {
        Some(total) => format!("{moved} de {total} extraídos"),
        None => format!("{moved} extraídos"),
    }
}

pub fn compressed(moved: &str) -> String {
    format!("{moved} comprimidos")
}

/// One failure line of an archive: the entry, then the reason.
pub fn archive_line(name: &str, reason: &str) -> String {
    format!("{name}: {reason}")
}

pub fn password_skipped(name: &str) -> String {
    archive_line(name, PASSWORD_SKIPPED)
}

/// The block that lists the members an extraction left out.
pub fn members_left_out(lines: &[String]) -> String {
    format!(
        "{} entrada(s) del archivo no se extrajeron:\n{}",
        lines.len(),
        lines.join("\n")
    )
}

/// The line for a member the extraction left out.
pub fn left_out(name: &std::path::Path, reason: siderita_archive::SkipReason) -> String {
    use siderita_archive::SkipReason;
    let why = match reason {
        SkipReason::UnsupportedKind => {
            "no es un fichero, una carpeta ni un enlace, y no se inventa"
        }
        SkipReason::SymlinkWithoutTarget => "es un enlace sin destino guardado",
    };
    format!("{}: {why}", name.display())
}

/// An archive failure in Spanish, keyed on the domain error; its English
/// text goes to the log only.
pub fn archive_error(error: &siderita_archive::ArchiveError) -> String {
    use siderita_archive::ArchiveError;
    match error {
        ArchiveError::UnsupportedFormat { .. } => {
            "no es un archivo comprimido que Siderita sepa abrir".to_owned()
        }
        ArchiveError::NotWritable { format } => format!("Siderita no crea archivos {format}"),
        ArchiveError::Malformed { .. } => "está dañado o incompleto".to_owned(),
        ArchiveError::UnsupportedMethod { .. } => {
            "usa un método de compresión o cifrado que Siderita no admite".to_owned()
        }
        ArchiveError::UnsafeMember { name } => format!(
            "contiene una entrada que se escribiría fuera del destino «{name}»; no se ha extraído nada"
        ),
        ArchiveError::NonUtf8Name { name } => format!(
            "«{}» tiene un nombre que un zip no puede guardar tal cual; usa TAR.GZ para conservarlo",
            name.display()
        ),
        ArchiveError::NothingToCompress => "no hay nada que comprimir".to_owned(),
        ArchiveError::PasswordRequired { .. } => {
            "está protegido con contraseña y no se ha dado ninguna".to_owned()
        }
        ArchiveError::WrongPassword { .. } => "la contraseña no es correcta".to_owned(),
        ArchiveError::ToolMissing { format, tool } => {
            format!("para abrir archivos {format} hace falta {tool}, que no está instalado")
        }
        ArchiveError::Op(error) => op_error(error),
    }
}

// Devices, the Trash and the search (chunk 13). Notices of disk work are not
// operations (spec "Notices and errors").
pub const MOUNTING: &str = "Montando…";
pub const UNMOUNTING: &str = "Desmontando…";
pub const RENAMING_VOLUME: &str = "Cambiando el nombre…";
pub const FORMATTING: &str = "Formateando…";
pub const MOUNTED: &str = "Disco montado";
pub const UNMOUNTED: &str = "Disco desmontado";
pub const VOLUME_RENAMED: &str = "Nombre cambiado";
pub const VOLUME_FORMATTED: &str = "Disco formateado";
pub const VOLUME_GONE: &str = "El dispositivo ya no está conectado";
pub const VOLUME_SYSTEM: &str = "Siderita no modifica los discos del sistema";
pub const VOLUME_FS_UNKNOWN: &str = "Sistema de archivos no admitido";
pub const VOLUME_BUSY: &str = "Ya hay otra operación de disco en curso";
pub const READING_TRASH: &str = "Leyendo la papelera…";
pub const READING_RECENT: &str = "Leyendo Recientes…";
pub const SEARCH_HERE: &str = "En esta carpeta";
pub const SEARCH_DEEPER: &str = "En subcarpetas";

/// The context pill of a search that was stopped by the person.
pub fn search_stopped(query: &str, hits: usize, folders: usize) -> String {
    format!("«{query}» · {hits} coincidencias · búsqueda detenida ({folders} carpetas)")
}

/// The context pill of a search that reached its cap.
pub fn search_capped(query: &str, hits: usize, folders: usize) -> String {
    format!("«{query}» · {hits}+ coincidencias · detenida en el límite ({folders} carpetas)")
}

/// Where a trashed entry came from, for the row's second line; a record a
/// restore will refuse says why instead (never that record's path as a place
/// the entry would go back to).
pub fn trash_origin(entry: &siderita_ops::TrashEntry) -> String {
    use siderita_ops::Unrestorable;
    match entry.unrestorable {
        None => entry.original.to_string_lossy().into_owned(),
        Some(Unrestorable::ClimbsOut | Unrestorable::OutsideVolume) => {
            "No se puede restaurar: su registro apunta fuera de su volumen".to_owned()
        }
        Some(Unrestorable::Relative) => {
            "No se puede restaurar: su registro no dice de dónde vino".to_owned()
        }
    }
}

// Quick look (Space).
pub const QL_LABEL: &str = "Vista previa";
pub const QL_HINT_FILE: &str = "Espacio o Esc para cerrar   ·   ↑ ↓ para navegar";
pub const QL_HINT_FOLDER: &str = "Espacio o Esc para cerrar · ↑ ↓ para navegar · Tab, flechas y Retroceso dentro del mapa · Ctrl+Intro para ir";
pub const QL_NONE: &str = "Sin vista previa";
pub const QL_FOLDER: &str = "Carpeta";
pub const QL_EDIT: &str = "Editar";
pub const QL_OPENING: &str = "Abriendo…";
pub const QL_ENDED: &str = "Terminado";
pub const QL_PLAY: &str = "Reproducir";
pub const QL_PAUSE: &str = "Pausar";
pub const QL_MUTE: &str = "Silenciar";
pub const QL_UNMUTE: &str = "Activar sonido";
pub const QL_STREAMS: &str = "Audio, subtítulos y velocidad";
pub const QL_STREAMS_AUDIO: &str = "Audio";
pub const QL_STREAMS_SUBTITLES: &str = "Subtítulos";
pub const QL_NO_SUBTITLES: &str = "Sin subtítulos";

/// What a stream with no title and no language is called: its position.
pub fn ql_stream_position(index: usize) -> String {
    format!("Pista {}", index + 1)
}
pub const QL_NOT_STARTED: &str = "No se pudo iniciar la reproducción";
pub const QL_SURFACE: &str = "No se pudo preparar la superficie de vídeo";

// Folder usage in the quick look and the folder properties.
pub const USAGE_GO: &str = "Ir a la carpeta";
pub const USAGE_HEMATITA: &str = "Abrir en Hematita";
pub const USAGE_HEMATITA_FAILED: &str = "No se pudo abrir Hematita";
pub const USAGE_LIST: &str = "Contenido por tamaño";
pub const USAGE_EMPTY: &str = "Carpeta vacía";
pub const USAGE_CALCULATING: &str = "Calculando…";
pub const USAGE_FAIL_NOT_FOLDER: &str = "No es una carpeta";
pub const USAGE_FAIL_TOO_MANY: &str = "Tiene demasiadas entradas para analizarla aquí";
pub const USAGE_FAIL_START: &str = "No se pudo empezar el análisis";
pub const USAGE_FAIL_READ: &str = "No se puede leer esta carpeta";
pub const PROP_CONTENT: &str = "Contenido";
pub const PROP_LARGEST: &str = "LO QUE MÁS OCUPA";

/// The folder's `Contenido` row.
pub fn prop_content(files: &str, folders: &str, size: &str) -> String {
    format!("{files} archivos · {folders} carpetas · {size}")
}

/// The merged remainder of a folder's rows: `otros (3)`.
pub fn usage_others(count: u64) -> String {
    format!("otros ({count})")
}

/// The totals line while the walk runs.
pub fn usage_scanning(entries: &str, size: &str) -> String {
    format!("Calculando… {entries} entradas · {size}")
}

/// The totals line of an analysed folder; the unreadable and other-device
/// counts only when there are some.
pub fn usage_totals(
    size: &str,
    files: &str,
    folders: &str,
    unreadable: Option<&str>,
    other_devices: Option<&str>,
) -> String {
    let mut line = format!("{size} · {files} archivos · {folders} carpetas");
    if let Some(n) = unreadable {
        line.push_str(&format!(" · {n} no legibles"));
    }
    if let Some(n) = other_devices {
        line.push_str(&format!(" · {n} en otros dispositivos"));
    }
    line
}

/// A share as the list prints it: `12,3 %`, `<1 %` under a half percent.
pub fn usage_percent(share: f32) -> String {
    if share > 0.0 && share < 0.005 {
        "<1 %".to_owned()
    } else {
        format!("{:.1} %", share * 100.0).replace('.', ",")
    }
}

// The embedded editor.
pub const ED_UNDO: &str = "Deshacer";
pub const ED_REDO: &str = "Rehacer";
pub const ED_CLOSE: &str = "Cerrar";
pub const ED_SAVE: &str = "Guardar";
pub const ED_CANCEL: &str = "Cancelar";
pub const ED_DISCARD: &str = "Descartar";
pub const ED_BUSY: &str = "Trabajando…";
pub const ED_SAVED: &str = "Guardado";
pub const ED_SAVED_UNSYNCED: &str = "Guardado, pero la carpeta no pudo sincronizarse";
pub const ED_UNSAVED: &str = "Sin guardar";
pub const ED_WORKER_FAILED: &str = "No se pudo iniciar el editor";

/// `Editar notas.md`, the sheet's accessible name.
pub fn ed_label(name: &str) -> String {
    format!("Editar {name}")
}

/// `Ln 5, Col 44`.
pub fn ed_caret(line: usize, column: usize) -> String {
    format!("Ln {line}, Col {column}")
}

/// The question of a guarded close.
pub fn ed_unsaved(name: &str) -> String {
    format!("«{name}» tiene cambios sin guardar.")
}

/// Why a file is not opened in the editor, after its name.
pub const fn ed_declined(reason: grafita_core::session::DeclineReason) -> &'static str {
    use grafita_core::session::DeclineReason;
    match reason {
        DeclineReason::NotText => "este archivo no es texto",
        DeclineReason::UnsupportedEncoding => {
            "este texto usa una codificación que aún no se puede editar sin perder sus bytes"
        }
        DeclineReason::Unreadable => "no se pudo leer este archivo",
    }
}

/// The line over the page after a refused open, edit or save.
pub fn ed_failure(failure: &grafita_core::session::Failure) -> String {
    use grafita_core::{open::OpenRefusal, save::SaveRefusal, session::Failure};
    match failure {
        Failure::Open(refusal) => match refusal {
            OpenRefusal::NotText { .. } => "Este archivo no es texto".to_owned(),
            OpenRefusal::UnsupportedEncoding { .. } => {
                "Este texto usa una codificación que aún no se puede editar sin perder sus bytes"
                    .to_owned()
            }
            OpenRefusal::TooLarge { .. } => {
                "Este archivo es demasiado grande para el editor integrado".to_owned()
            }
            OpenRefusal::ChangedWhileReading { .. } => {
                "El archivo cambió mientras se leía; inténtalo otra vez".to_owned()
            }
            OpenRefusal::NotImportable { .. } => {
                "Este archivo es un contenedor que Grafita no puede editar".to_owned()
            }
            OpenRefusal::Cancelled => String::new(),
            OpenRefusal::Io { .. } => "No se pudo leer el archivo".to_owned(),
        },
        Failure::Save(refusal) => match refusal {
            SaveRefusal::Retargeted { .. } => {
                "La ruta ahora lleva a otro archivo; no se ha escrito nada".to_owned()
            }
            SaveRefusal::ChangedUnderneath { .. } => {
                "El archivo cambió en disco desde que se abrió; no se ha escrito nada".to_owned()
            }
            SaveRefusal::TargetMissing { .. } => {
                "El archivo ya no existe; no se ha escrito nada".to_owned()
            }
            SaveRefusal::MetadataNotReproducible { source } => {
                format!("No se guardó para no perder metadatos del original: {source}")
            }
            SaveRefusal::Unrepresentable { source } => format!(
                "«{}» no existe en {}; no se ha escrito nada",
                source.character,
                source.encoding.label()
            ),
            SaveRefusal::StructureChanged { detail } => {
                format!("El texto ya no encaja en el documento original: {detail}")
            }
            SaveRefusal::Cancelled => String::new(),
            SaveRefusal::Io { .. } => "No se pudo escribir el archivo".to_owned(),
        },
        Failure::Edit(_) => "El editor se resincronizó con el documento".to_owned(),
    }
}

/// The banner over a document whose file changed under it.
pub const fn ed_conflict(conflict: &grafita_core::document::Conflict) -> &'static str {
    use grafita_core::document::Conflict;
    match conflict {
        Conflict::ChangedUnderneath => "Otro programa cambió este archivo desde que se abrió",
        Conflict::Retargeted { .. } => "La ruta ahora lleva a otro archivo",
        Conflict::Missing => "El archivo ya no existe",
    }
}

// The phone's media dialog (Alt+M).
pub const PH_DEFAULT_NAME: &str = "Móvil";
pub const PH_CONNECTED: &str = "Conectado";
pub const PH_DISCONNECTED: &str = "Desconectado";
pub const PH_NOTHING: &str = "Nada reproduciéndose";
pub const PH_PREVIOUS: &str = "Anterior";
pub const PH_PLAY: &str = "Reproducir";
pub const PH_PAUSE: &str = "Pausar";
pub const PH_NEXT: &str = "Siguiente";
pub const PH_RING: &str = "Sonar";
pub const PH_RING_HELP: &str = "Hacer sonar el móvil para encontrarlo";
pub const PH_CLOSE: &str = "Cerrar";

/// `Multimedia de Pixel 8`, the dialog's accessible name.
pub fn ph_label(name: &str) -> String {
    format!("Multimedia de {name}")
}

/// The capsule while a drag hovers a folder or the list. The count is known
/// only for a drag out of this window; another app's names none until it
/// drops.
pub fn drop_here(name: &str, count: Option<usize>) -> String {
    match count {
        Some(1) => format!("Suelta 1 elemento en «{name}»"),
        Some(n) => format!("Suelta {n} elementos en «{name}»"),
        None => format!("Suelta aquí, en «{name}»"),
    }
}

/// The capsule while a drag hovers the side panel; the name is known for a
/// single folder dragged from this window.
pub fn drop_bookmark(name: Option<&str>) -> String {
    match name {
        Some(name) => format!("Añadir «{name}» a Marcadores"),
        None => "Suelta una carpeta para añadirla a Marcadores".to_owned(),
    }
}

// The portal file chooser's window.
pub const PICK_TITLE_OPEN: &str = "Abrir archivo";
pub const PICK_TITLE_SAVE: &str = "Guardar archivo";
pub const PICK_ACCEPT_OPEN: &str = "Abrir";
pub const PICK_ACCEPT_SAVE: &str = "Guardar";
pub const PICK_ACCEPT_FOLDER: &str = "Elegir carpeta";
pub const PICK_FILTER_ALL: &str = "Todos los archivos";
pub const PICK_FILTER_HELP: &str = "Filtrar tipos de archivo";
pub const PICK_NAME_HINT: &str = "Nombre del archivo";
pub const PICK_LOADING: &str = "Cargando…";
pub const PICK_ERROR_TITLE: &str = "No se pudo abrir esta ubicación";
pub const PICK_HIDDEN_ONLY: &str = "Sólo hay elementos ocultos";
pub const PICK_HIDDEN_ONLY_HINT: &str = "Activa Ocultos para mostrarlos.";
pub const PICK_FILTER_EMPTY: &str = "No hay archivos para este filtro";
pub const PICK_EMPTY: &str = "Esta carpeta está vacía";
pub const PICK_VIEW_TO_GRID: &str = "Ver como cuadrícula";
pub const PICK_VIEW_TO_LIST: &str = "Ver como lista";

pub fn pick_selected(count: usize) -> String {
    format!("{count} seleccionados")
}

pub fn pick_exists_body(name: &str) -> String {
    format!("«{name}» ya existe en esta carpeta. Se reemplazará su contenido.")
}
