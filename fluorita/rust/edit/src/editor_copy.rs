// language-contract: product-copy
//! The words the image editor shows: the Qt editor's strings, and the spec's
//! new ones (the written save verbs, the crop caption, the close question).
//! The marker exempts the literals here and nothing else.

use celestina_core::atomic_file::WriteError;
use fluorita_core::{EditClass, EditRejected};
use fluorita_engine::{EngineError, Saved};

/// The word a copy made by a batch or a metadata write is named with.
pub const COPY_MARKER: &str = "editado";
pub const NOT_EDITABLE: &str = "Este archivo no se puede editar";
pub const UNREADABLE_KEY: &str = "Fluorita no pudo interpretar la ruta de este elemento";
pub const NOTHING_TO_SAVE: &str = "No hay cambios que guardar";

/// The window's title: the verb and the file's name.
pub fn window_title(name: &str) -> String {
    format!("Editar — {name}")
}

pub const UNDO: &str = "Deshacer";
pub const REDO: &str = "Rehacer";
pub const SAVE_EDITED: &str = "Guardar solo la editada";
pub const SAVE_BOTH: &str = "Guardar ambas";
pub const CLOSE: &str = "Cerrar";
pub const SAVING: &str = "Guardando…";
pub const KEEP_EDITING: &str = "Seguir editando";

pub const TURN_LEFT: &str = "Girar a la izquierda";
pub const TURN_RIGHT: &str = "Girar a la derecha";
pub const FLIP_HORIZONTAL: &str = "Voltear en horizontal";
pub const FLIP_VERTICAL: &str = "Voltear en vertical";
pub const CROP: &str = "Recortar";
pub const TEXT: &str = "Texto";
pub const STROKE: &str = "Trazo";
pub const LINE: &str = "Línea";
pub const ARROW: &str = "Flecha";
pub const RECTANGLE: &str = "Rectángulo";
pub const ELLIPSE: &str = "Elipse";
pub const HIGHLIGHT: &str = "Resaltar";
pub const REDACT: &str = "Ocultar";
pub const ZOOM_IN: &str = "Acercar";
pub const ZOOM_FIT: &str = "Ver la imagen entera";
pub const INK: &str = "Color del trazo";

/// The text dialog.
pub const TEXT_PLACEHOLDER: &str = "Escribe aquí";
pub const TEXT_CANCEL: &str = "Cancelar";
pub const TEXT_PLACE: &str = "Colocar";

/// The close question.
pub const UNSAVED_TITLE: &str = "Cambios sin guardar";
pub const UNSAVED_IMAGE: &str = "Esta imagen tiene cambios sin guardar.";
pub const DISCARD: &str = "Descartar";

pub const LOSSLESS: &str = "Sin pérdida";
pub const NEW_IMAGE: &str = "Imagen nueva";

pub fn class_label(class: EditClass) -> &'static str {
    match class {
        EditClass::Lossless => LOSSLESS,
        EditClass::Raster => NEW_IMAGE,
    }
}

/// The top bar's line: the canvas and what saving makes of it.
pub fn measures(width: u32, height: u32, class: EditClass) -> String {
    format!("{width} × {height} · {}", class_label(class))
}

/// The caption of a crop being dragged.
pub fn crop_caption(width: u32, height: u32) -> String {
    format!("{width} × {height} · suelta para recortar · Esc cancela")
}

pub fn container_change(extension: &str) -> String {
    format!("Se guardará como {}", extension.to_uppercase())
}

/// The saved page's accessible name for the result.
pub fn saved_result(name: &str) -> String {
    format!("Resultado guardado: {name}")
}

pub fn saved(saved: &Saved, remembered: bool) -> String {
    let name = fluorita_core::displayed_name(&saved.written);
    match (saved.trashed_original.is_some(), remembered) {
        (true, _) => format!("Guardado en {name}; el original está en la papelera"),
        (false, true) => format!("Guardado en {name}"),
        (false, false) => format!("Guardado en {name}, pero se abrirá sin capas"),
    }
}

/// What a failed save says. The Trash case is the one the engine cannot word
/// on its own: the result *is* on disk and only the original stayed put.
pub fn failure(error: &EngineError) -> String {
    match error {
        EngineError::Trash { .. } => {
            "Se guardó el resultado, pero el original sigue donde estaba".to_owned()
        }
        EngineError::NotReplaced { .. } => {
            "No se pudo enviar el original a la papelera, así que no se cambió nada".to_owned()
        }
        EngineError::Landing {
            source: WriteError::TargetExists { .. },
            ..
        } => "Apareció otro archivo con ese nombre; no se ha sobrescrito".to_owned(),
        other => other.user_message(),
    }
}

pub fn rejected(rejected: EditRejected) -> &'static str {
    match rejected {
        EditRejected::NotEditable => NOT_EDITABLE,
        EditRejected::OperationNotAdmitted(_) => "Esta imagen no admite esa operación",
        EditRejected::InvalidGeometry => "Esa forma no es válida",
        EditRejected::OutsideCanvas => "Eso queda fuera de la imagen",
        EditRejected::CanvasTooLarge { .. } => "La imagen resultante sería demasiado grande",
        EditRejected::EmptyCanvas => "No quedaría nada de la imagen",
        EditRejected::TooManyObjects => "Hay demasiados elementos en esta imagen",
        EditRejected::StrokeTooLong => "Ese trazo es demasiado largo",
        EditRejected::TextTooLong => "Ese texto es demasiado largo",
        EditRejected::HistoryFull => "No caben más cambios sin guardar",
        EditRejected::UnknownObject => "Ese elemento ya no está",
    }
}
