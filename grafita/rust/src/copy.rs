// language-contract: product-copy
//! The words a person reads in Grafita's window: the one file of product copy
//! (Spanish), from the Qt build's strings unless the approved spec changes
//! them. Every other file is English.

use grafita_core::{document::Conflict, session::DeclineReason, Failure, OpenRefusal, SaveRefusal};

/// The application's name, in the window's title.
pub const APP_NAME: &str = "Grafita";

/// The title of a tab with no file yet.
pub const UNTITLED: &str = "Sin título";

pub const NEW_TAB: &str = "Pestaña nueva";
pub const CLOSE: &str = "Cerrar";
pub const UNDO: &str = "Deshacer";
pub const REDO: &str = "Rehacer";
pub const FIND: &str = "Buscar";
pub const SAVE: &str = "Guardar";
pub const SAVING: &str = "Guardando…";

pub const KEY_NEW_TAB: &str = "Ctrl+T";
pub const KEY_CLOSE: &str = "Ctrl+W";
pub const KEY_UNDO: &str = "Ctrl+Z";
pub const KEY_REDO: &str = "Ctrl+Shift+Z";
pub const KEY_FIND: &str = "Ctrl+F";
pub const KEY_SAVE: &str = "Ctrl+S";
pub const KEY_PREVIOUS: &str = "Shift+F3";
pub const KEY_NEXT: &str = "F3";
pub const KEY_REPLACE: &str = "Ctrl+H";

/// The find card and the go-to-line card.
pub const FIND_PLACEHOLDER: &str = "Buscar";
pub const MATCH_CASE: &str = "Distinguir mayúsculas";
pub const WHOLE_WORD: &str = "Solo palabras completas";
pub const PREVIOUS: &str = "Anterior";
pub const NEXT: &str = "Siguiente";
pub const SHOW_REPLACE: &str = "Mostrar reemplazo";
pub const HIDE_REPLACE: &str = "Ocultar reemplazo";
pub const REPLACE_PLACEHOLDER: &str = "Reemplazar por";
pub const REPLACE_ONE: &str = "Reemplazar esta coincidencia";
pub const REPLACE_ALL: &str = "Reemplazar todas";
pub const NO_MATCHES: &str = "Sin coincidencias";
pub const LINE_PLACEHOLDER: &str = "Línea";
pub const GO_TO_LINE: &str = "Ir a la línea";

/// «N de M» of the selected match, or only «M» while none is selected.
pub fn tally(index: Option<usize>, total: usize) -> String {
    match index {
        Some(index) => format!("{} de {total}", index + 1),
        None => total.to_string(),
    }
}

/// The new-tab page.
pub const LEAD: &str = "Grafita abre un documento de texto.";
pub const OPEN_FILE: &str = "Abrir archivo…";
pub const NEW_DOCUMENT: &str = "Documento nuevo";
pub const RECENTS: &str = "Recientes";

/// The status line.
pub const BUSY: &str = "Trabajando…";

/// «Ln N, Col N» of the caret.
pub fn caret(line: usize, column: usize) -> String {
    format!("Ln {line}, Col {column}")
}

/// The text size against the default: «110 %», with a no-break space.
pub fn zoom(percent: u32) -> String {
    format!("{percent}\u{a0}%")
}

/// The dialog of a tab closed with unsaved changes.
pub const UNSAVED_TITLE: &str = "Cambios sin guardar";
pub const CANCEL: &str = "Cancelar";
pub const DISCARD: &str = "Descartar";

/// «NAME» has unsaved changes.
pub fn unsaved_text(name: &str) -> String {
    format!("«{name}» tiene cambios sin guardar.")
}

// Document messages, as the Qt build words them (`grafita/src/session.rs`).

/// A path that was offered but is not editable here, after its file name.
pub const fn decline_text(reason: DeclineReason) -> &'static str {
    match reason {
        DeclineReason::NotText => "no es texto, así que Grafita no puede editarlo",
        DeclineReason::UnsupportedEncoding => {
            "usa una codificación que Grafita aún no puede editar sin perder sus bytes"
        }
        DeclineReason::Unreadable => "no se pudo leer",
    }
}

pub fn failure_text(failure: &Failure) -> String {
    match failure {
        Failure::Open(refusal) => open_refusal_text(refusal).to_owned(),
        Failure::Save(refusal) => save_refusal_text(refusal),
        Failure::Edit(_) => "El editor se resincronizó con el documento".to_owned(),
    }
}

const fn open_refusal_text(refusal: &OpenRefusal) -> &'static str {
    match refusal {
        OpenRefusal::NotText { .. } => "Este archivo no es texto",
        OpenRefusal::UnsupportedEncoding { .. } => {
            "Este texto usa una codificación que Grafita aún no puede editar sin perder sus bytes"
        }
        OpenRefusal::TooLarge { .. } => "Este archivo es demasiado grande para Grafita",
        OpenRefusal::ChangedWhileReading { .. } => {
            "El archivo cambió mientras se leía; inténtalo otra vez"
        }
        OpenRefusal::NotImportable { .. } => {
            "Este archivo es un contenedor que Grafita no puede editar"
        }
        OpenRefusal::Cancelled => "",
        OpenRefusal::Io { .. } => "No se pudo leer el archivo",
    }
}

fn save_refusal_text(refusal: &SaveRefusal) -> String {
    match refusal {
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
    }
}

/// The banner over a document whose file changed under it.
pub const fn conflict_text(conflict: &Conflict) -> &'static str {
    match conflict {
        Conflict::ChangedUnderneath => "Otro programa cambió este archivo desde que se abrió",
        Conflict::Retargeted { .. } => "La ruta ahora lleva a otro archivo",
        Conflict::Missing => "El archivo ya no existe",
    }
}

/// The status line after a save.
pub const SAVED: &str = "Guardado";
pub const SAVED_UNSYNCED: &str = "Guardado, pero la carpeta no pudo sincronizarse";

/// The document worker's thread could not start; the system's reason follows.
pub const WORKER_FAILED: &str = "No se pudo iniciar Grafita";

/// The notice after a drop that held something other than local files.
pub fn drop_ignored(count: usize) -> String {
    format!("Solo se abren archivos locales: {count} elemento(s) ignorado(s)")
}

/// The capsule over the window while files hover over it.
pub const DROP_TO_OPEN: &str = "Suelta para abrir";
