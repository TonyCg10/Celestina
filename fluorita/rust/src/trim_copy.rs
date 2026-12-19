// language-contract: product-copy
//! The words of the video trim: clocks, the kept span, the saving and the
//! close question, and what a trim's outcome says. The marker exempts the
//! literals here and nothing else.

use std::time::Duration;

use fluorita_engine::Landed;

use crate::{editor_copy, trim::run::Failure};

pub const START: &str = "Inicio";
pub const END: &str = "Final";
pub const PLAY: &str = "Reproducir el tramo";
pub const PAUSE: &str = "Pausar";
pub const SAVING: &str = "Recortando…";
pub const CANCEL: &str = "Cancelar";
pub const UNSAVED_VIDEO: &str = "Este vídeo tiene cambios sin guardar.";
pub const TRACK: &str = "Recorte";
pub const START_HANDLE: &str = "Inicio del recorte";
pub const END_HANDLE: &str = "Final del recorte";
pub const HANDLE_HINT: &str = "Flechas: un fotograma; con Mayúsculas, un segundo";

/// `m:ss,mmm`: minutes unbounded, a comma before the milliseconds.
pub fn clock(time: Duration) -> String {
    let millis = time.as_millis();
    let minutes = millis / 60_000;
    let seconds = (millis / 1000) % 60;
    format!("{minutes}:{seconds:02},{:03}", millis % 1000)
}

/// The middle of the clocks row.
pub fn kept(span: Duration) -> String {
    format!("Se conserva {} · Vídeo nuevo", clock(span))
}

/// The top bar's line after the name.
pub fn measures(length: Duration, frames_per_second: Option<u32>) -> String {
    let whole = length.as_secs();
    let clock = format!("{}:{:02}", whole / 60, whole % 60);
    match frames_per_second {
        Some(rate) => format!("Vídeo · {clock} · {rate} fps"),
        None => format!("Vídeo · {clock}"),
    }
}

/// What a landed trim says.
pub fn saved(landed: &Landed) -> String {
    let name = fluorita_core::displayed_name(&landed.written);
    if landed.trashed_original.is_some() {
        format!("Guardado en {name}; el original está en la papelera")
    } else {
        format!("Guardado en {name}")
    }
}

/// What a film's trim will leave behind, said before it is saved: the
/// container, by the picture editor's own sentence, and the streams beyond
/// the main video and one audio. Empty when it keeps everything.
pub fn notice(container_changes: bool, left_out: usize) -> String {
    let mut parts = Vec::new();
    if container_changes {
        parts.push(editor_copy::container_change("mp4"));
    }
    match left_out {
        0 => {}
        1 => parts.push("Se quita 1 pista: solo se guardan el vídeo y un audio".to_owned()),
        many => parts.push(format!(
            "Se quitan {many} pistas: solo se guardan el vídeo y un audio"
        )),
    }
    parts.join(" · ")
}

/// What a trim that did not land says.
pub(crate) fn failure(failure: &Failure) -> String {
    match failure {
        Failure::Trim(error) => error.message_es(),
        Failure::Land(error) => editor_copy::failure(error),
    }
}

/// The developer's account of a failure, for the log: never shown.
pub(crate) fn detail(failure: &Failure) -> String {
    match failure {
        Failure::Trim(error) => error.to_string(),
        Failure::Land(error) => error.to_string(),
    }
}
