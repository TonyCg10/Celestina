// language-contract: product-copy
//! The words a person reads in Calcita's window: the one file of product copy
//! (Spanish). Every other file is English.

/// The application's name, in the window's title.
pub const APP_NAME: &str = "Calcita";

/// The empty page's title and its lead.
pub const EMPTY_TITLE: &str = "Sin documento";
pub const EMPTY_LEAD: &str = "Abre un PDF o suéltalo aquí para leerlo.";

/// The empty page: the verb, the recents and their menu.
pub const OPEN: &str = "Abrir…";
pub const KEY_OPEN: &str = "Ctrl+O";
pub const RECENTS: &str = "Recientes";
pub const FORGET_RECENT: &str = "Quitar de recientes";

/// What a file the reader does not open, dropped or chosen, is told.
pub const ONLY_PDF: &str = "Calcita solo abre documentos PDF.";
/// The capsule over the window while a file hovers.
pub const DROP_TO_OPEN: &str = "Suelta el PDF para abrirlo";

/// The file chooser's filter: its name and the patterns it passes.
pub const PDF_FILTER_NAME: &str = "Documentos PDF (*.pdf *.PDF)";

/// The document bar's controls.
pub const ZOOM_OUT: &str = "Alejar";
pub const ZOOM_IN: &str = "Acercar";
pub const FIT_WIDTH: &str = "Ancho";
pub const FIT_PAGE: &str = "Página";
pub const SEARCH: &str = "Buscar";
pub const KEY_SEARCH: &str = "Ctrl+F";
pub const OUTLINE: &str = "Índice";
pub const KEY_OUTLINE: &str = "F9";
pub const READ_DARK: &str = "Lectura oscura";
pub const READ_LIGHT: &str = "Lectura clara";
pub const KEY_READING: &str = "Ctrl+I";
pub const EDIT: &str = "Editar";
pub const KEY_EDIT: &str = "Ctrl+E";
pub const GO_TO_PAGE: &str = "Ir a la página";
pub const READING_OFF: &str = "no disponible al editar";

/// The search card.
pub const SEARCH_PLACEHOLDER: &str = "Buscar en el documento";
pub const NO_RESULTS: &str = "Sin resultados";
pub const RESULT_PREVIOUS: &str = "Resultado anterior";
pub const KEY_RESULT_PREVIOUS: &str = "Shift+F3";
pub const RESULT_NEXT: &str = "Resultado siguiente";
pub const KEY_RESULT_NEXT: &str = "F3";
pub const CLOSE_SEARCH: &str = "Cerrar la búsqueda";
pub const KEY_CLOSE: &str = "Esc";

/// The search card's tally: hit `current` of `total`.
pub fn tally(current: usize, total: usize) -> String {
    format!("{current} de {total}")
}

/// The outline card with no bookmarks.
pub const OUTLINE_EMPTY: &str = "Este documento no tiene índice.";

/// The question before an external link opens.
pub const OPEN_LINK_TITLE: &str = "Abrir enlace externo";
pub const CANCEL: &str = "Cancelar";
pub const OPEN_LINK: &str = "Abrir";

/// The tip over a link to page `page` (1-based).
pub fn link_tip(page: usize) -> String {
    format!("Ir a la página {page}")
}

/// The edit row (E2): the tools, the colours, the sizes and the actions.
pub const EDIT_TOOLS: &str = "Herramientas de edición";
pub const TOOL_SELECT: &str = "Seleccionar";
pub const TOOL_TEXT: &str = "Texto";
pub const TOOL_HIGHLIGHT: &str = "Resaltar";
pub const TOOL_INK: &str = "Dibujar";
pub const SWATCHES: [&str; 6] = ["Azul", "Cian", "Verde", "Violeta", "Coral", "Ámbar"];
pub const TEXT_SIZES: [&str; 3] = ["Texto pequeño", "Texto mediano", "Texto grande"];
pub const STROKE_SIZES: [&str; 3] = ["Trazo fino", "Trazo medio", "Trazo grueso"];
pub const UNDO: &str = "Deshacer";
pub const KEY_UNDO: &str = "Ctrl+Z";
pub const REDO: &str = "Rehacer";
pub const KEY_REDO: &str = "Ctrl+Shift+Z";
pub const DELETE: &str = "Eliminar";
pub const KEY_DELETE: &str = "Supr";
pub const SAVE: &str = "Guardar";
pub const SAVE_BOTH: &str = "Guardar ambas";
pub const SAVE_EDITED_ONLY: &str = "Guardar solo la editada";
pub const DONE: &str = "Listo";
/// The text box's editor card.
pub const TEXT_BOX: &str = "Texto del cuadro";

/// The question before leaving edits unsaved.
pub const UNSAVED_TITLE: &str = "Cambios sin guardar";
pub const UNSAVED_LEAD: &str = "Este documento tiene cambios sin guardar.";
pub const DISCARD: &str = "Descartar";

/// What saving says.
pub const NOTHING_TO_SAVE: &str = "No hay cambios que guardar.";
pub const CHANGED_ON_DISK: &str =
    "El documento cambió fuera de Calcita mientras lo editabas; no se guardó.";
pub const SAVE_INTERRUPTED: &str =
    "El guardado no se completó porque Calcita se reinició; la ventana sigue abierta.";
pub const SAVE_FAILED: &str = "No se pudo guardar el documento editado.";
pub const TRASH_FAILED: &str = "No se pudo mover el original a la papelera; no se reemplazó.";
pub const SAVED_REPLACED: &str = "Guardado. El original está en la papelera.";

/// The original is in the Trash and the edited file stayed as `kept`.
pub fn not_published(kept: &str) -> String {
    format!("El original está en la papelera y el editado quedó como «{kept}».")
}

/// Saved beside the original as `name`.
pub fn saved_as(name: &str) -> String {
    format!("Guardado como «{name}».")
}

/// The password dialog of a protected document.
pub const PASSWORD_TITLE: &str = "Documento protegido";
pub const PASSWORD: &str = "Contraseña";
pub const PASSWORD_OPEN: &str = "Abrir";
pub const WRONG_PASSWORD: &str = "La contraseña no es correcta.";

/// The dialog's lead for the document `name`.
pub fn password_lead(name: &str) -> String {
    format!("«{name}» necesita una contraseña para abrirse.")
}

/// The card of a document that did not open, and its causes.
pub const UNREADABLE_TITLE: &str = "No se pudo abrir el documento";
pub const CLOSE: &str = "Cerrar";
pub const OPEN_OTHER: &str = "Abrir otro…";
pub const CAUSE_MISSING: &str = "El archivo ya no existe.";
pub const CAUSE_UNREADABLE: &str = "No se pudo leer el archivo.";
pub const CAUSE_DAMAGED: &str = "El archivo está dañado o no es un PDF válido.";
pub const CAUSE_STOPPED: &str = "El lector dejó de responder con este documento.";
