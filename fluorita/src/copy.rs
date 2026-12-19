// language-contract: product-copy
//! The words a person reads in Fluorita's window: the one file of product copy
//! (Spanish), from the Qt build's strings unless the approved spec changes
//! them. Every other file is English.

use fluorita_core::{MediaKind, SourceRejected};

/// The application's name, in the window's title.
pub const APP_NAME: &str = "Fluorita";

/// The side list: every folder at once, the add verb and its states.
pub const ALL: &str = "Todo";
pub const ADD_FOLDER: &str = "Añadir carpeta…";
pub const CHOOSING_FOLDER: &str = "Eligiendo…";
pub const ADD_FOLDER_TIP: &str = "Elige una carpeta para ver los medios compatibles que contiene";
pub const REMOVE_FOLDER: &str = "Dejar de mostrar esta carpeta";

/// The search field and the button that opens it in a narrow window.
pub const SEARCH: &str = "Buscar";

/// What the content says when it has no cells to show.
pub const NO_FOLDERS_TITLE: &str = "Aún no hay carpetas";
pub const NO_FOLDERS_TEXT: &str =
    "Fluorita enseña las fotos, los vídeos y la música de las carpetas que elijas, y no mira nada más.";
pub const SCAN_ERROR_LINE: &str = "Las carpetas siguen como estaban.";

/// Nothing in `folder` is named like `query`.
pub fn nothing_named(folder: &str, query: &str) -> String {
    format!("Nada en «{folder}» se llama «{query}»")
}

/// The header while a walk is running.
pub const SCANNING: &str = "Explorando tus carpetas…";

/// Why a scan produced nothing. Each names the step that failed.
pub const NO_SOURCES: &str = "No hay carpetas de medios que explorar";
pub const SCANNER_UNAVAILABLE: &str = "No se pudo iniciar el explorador";
pub const SCAN_TIMED_OUT: &str = "La exploración no terminó a tiempo";
pub const SCAN_FAILED: &str = "No se pudo explorar la biblioteca";
pub const SCAN_NOT_STARTED: &str = "No se pudo iniciar la exploración";

/// The folder chooser: what the desktop is asked for, and what to say when it
/// cannot be asked at all.
pub const CHOOSE_FOLDER: &str = "Añadir una carpeta a tu biblioteca";
pub const CHOOSER_UNAVAILABLE: &str = "El escritorio no ofreció un selector de carpetas";
/// A folder was dropped while the chooser was already open: it is not
/// queued, so the person hears it was left out.
pub const CHOOSER_BUSY: &str =
    "El selector de carpetas ya está abierto; suelta la carpeta de nuevo cuando termines";

/// Item actions.
pub const ITEM_GONE: &str = "Ese elemento ya no está en la biblioteca";
pub const TRASH_NOT_STARTED: &str = "No se pudo iniciar el envío a la papelera";
pub const TRASH_FAILED: &str = "No se pudo mover a la papelera";
/// A move into a Trash on another disk copies first; a file that changed
/// while it was being copied is kept where it was rather than deleted
/// half-read, and the person is told it did not go.
pub const TRASH_LEFT_BEHIND: &str =
    "El archivo cambió mientras se copiaba a la papelera y sigue en su carpeta";
pub const FILE_MISSING: &str = "Este archivo no está donde la biblioteca lo vio por última vez";

/// What a cell that is not a picture is named with.
pub const MISSING_IMAGE: &str = "Imagen no encontrada";
pub const MISSING_FILM: &str = "Vídeo no encontrado";
pub const UNREADABLE: &str = "No se puede leer este archivo";

/// The kind, as a word a person reads.
pub const fn kind_noun(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Image => "imagen",
        MediaKind::Video => "vídeo",
        MediaKind::Audio => "audio",
    }
}

/// The unknown buckets. A track with no tags is still the user's music, so it
/// is named rather than hidden.
pub const UNKNOWN_ARTIST: &str = "Sin artista";
pub const UNKNOWN_ALBUM: &str = "Sin álbum";

/// Empty results, told apart: an empty folder is not an empty library.
pub const EMPTY_FOLDER: &str = "No hay nada compatible en esta carpeta";
pub const EMPTY_LIBRARY: &str = "No hay medios en tus carpetas";

/// A scan that hit a bound says so instead of reading like a full inventory.
pub const TRUNCATED: &str = "(exploración incompleta: se alcanzó un límite)";

/// How many catalogued files were not found this pass.
pub fn missing(count: usize) -> String {
    format!("{count} sin encontrar")
}

pub fn images(count: usize) -> String {
    format!("{count} {}", plural(count, "imagen", "imágenes"))
}

pub fn videos(count: usize) -> String {
    format!("{count} {}", plural(count, "vídeo", "vídeos"))
}

pub fn tracks(count: usize) -> String {
    format!("{count} {}", plural(count, "pista", "pistas"))
}

/// Why the domain refused a chosen folder, in words the person who chose it
/// can act on.
pub const fn rejected(rejection: SourceRejected) -> &'static str {
    match rejection {
        SourceRejected::NotAbsolute => {
            "Esa carpeta no tiene una ruta absoluta, así que no se puede mapear"
        }
        SourceRejected::NoKinds => "Esa carpeta no aportaría nada",
        SourceRejected::Overlapping => "Esa carpeta ya está dentro de otra que mapeaste",
        SourceRejected::DuplicateIdentity => "Esa carpeta choca con otra ya mapeada",
    }
}

/// The stage's chrome: the way back, where the item sits, and its verbs.
pub const BACK: &str = "Volver a la biblioteca";
pub const PREVIOUS: &str = "Anterior";
pub const NEXT: &str = "Siguiente";
pub const ZOOM_IN: &str = "Acercar";
pub const ZOOM_OUT: &str = "Ver la imagen entera";
pub const EDIT: &str = "Editar";
pub const TRIM: &str = "Recortar";
pub const FILE_DATA: &str = "Datos del archivo";
pub const MOVE_TO_TRASH: &str = "Mover a la papelera";

/// "N de M": where the open item sits among its folder's.
pub fn position(index: usize, count: usize) -> String {
    format!("{} de {count}", index + 1)
}

/// The transport's buttons.
pub const PLAY: &str = "Reproducir";
pub const PAUSE: &str = "Pausar";
pub const MUTE: &str = "Silenciar";
pub const UNMUTE: &str = "Activar sonido";
pub const SAVE_FRAME: &str = "Guardar este fotograma";
pub const STREAMS: &str = "Audio, subtítulos y velocidad";

/// The stream menu's sections and fixed rows.
pub const STREAMS_AUDIO: &str = "Audio";
pub const STREAMS_SUBTITLES: &str = "Subtítulos";
pub const NO_SUBTITLES: &str = "Sin subtítulos";
pub const STREAMS_AT_END: &str = "Al terminar";
pub const AT_END_STOP: &str = "Detenerse";
pub const AT_END_FOLDER: &str = "Seguir con la carpeta";
pub const AT_END_REPEAT: &str = "Repetir";
pub const STREAMS_SPEED: &str = "Velocidad";
pub const SPEED_NORMAL: &str = "Normal";

/// A playback rate as the menu writes it: a decimal comma, no trailing
/// zeros, and the multiplication sign.
pub fn speed(rate: f64) -> String {
    let text = format!("{rate:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{}×", text.replace('.', ","))
}

/// What a stream with no title and no language is called: its position.
pub fn stream_position(index: usize) -> String {
    format!("Pista {}", index + 1)
}

/// The stage's states.
pub const LOADING: &str = "Cargando…";
pub const UNDECODABLE: &str = "El sistema no pudo decodificar esta imagen";
pub const UNKNOWN_KIND: &str = "Fluorita no reconoce este tipo de archivo";
pub const WORKER_NOT_STARTED: &str = "No se pudo iniciar el trabajo en segundo plano";
pub const SURFACE_UNAVAILABLE: &str = "No se pudo preparar la superficie de vídeo";

/// Frames kept from a film: the word their names carry, and what is said.
pub const FRAME_MARKER: &str = "fotograma";
pub const NO_FRAME: &str = "Esto no tiene imagen de la que guardar un fotograma";

pub fn frame_kept(name: &str) -> String {
    format!("Fotograma guardado en {name}")
}

/// The frame pacing overlay (Ctrl+Shift+P) and its report (Ctrl+Shift+S),
/// as the Qt build words them.
pub const NO_REPORT_DIRECTORY: &str = "No hay dónde escribir el informe";
pub const REPORT_NOT_WRITTEN: &str = "No se pudo escribir el informe";

/// The recording so far in one line: the verdict, then its numbers.
pub fn pacing_line(
    summary: &fluorita_core::PacingSummary,
    verdict: fluorita_core::Verdict,
) -> String {
    let word = match verdict {
        fluorita_core::Verdict::TooEarly => "Midiendo…",
        fluorita_core::Verdict::Smooth => "Estable",
        fluorita_core::Verdict::Delayed => "Fotogramas tardíos",
        fluorita_core::Verdict::Dropping => "Perdiendo fotogramas",
    };
    if summary.samples < 2 {
        return word.to_owned();
    }
    let display = summary
        .display_fps
        .map_or_else(|| "?".to_owned(), |value| format!("{value:.1}"));
    format!(
        "{word} · {:.0} perdidos/min · {:.0} tardíos/min · pantalla {display} Hz · {:.0} s",
        summary.dropped_per_minute,
        summary.delayed_per_minute,
        summary.span.as_secs_f64()
    )
}

/// The item menu (the stage's verbs above are shared with it).
pub const PROPERTIES: &str = "Propiedades";

/// The batch bar: the count, its verbs and the way out.
pub const TURN_LEFT: &str = "Girar a la izquierda";
pub const TURN_RIGHT: &str = "Girar a la derecha";
pub const FLIP: &str = "Voltear en horizontal";
pub const FORGET: &str = "Quitar datos personales";
pub const CLEAR_SELECTION: &str = "Dejar de elegir";
pub const STOP: &str = "Detener";
pub const NOTHING_CHOSEN: &str = "No hay nada seleccionado";
pub use fluorita_edit::editor_copy::COPY_MARKER;

/// "1 elegido", "N elegidos".
pub fn chosen(count: usize) -> String {
    if count == 1 {
        "1 elegido".to_owned()
    } else {
        format!("{count} elegidos")
    }
}

/// A run under way: how many items it has dealt with, of how many.
pub fn batch_progress(handled: usize, total: usize) -> String {
    format!("{handled} de {total}")
}

/// What a finished run amounted to. The skipped count is said whenever there
/// is one: a run over a mixed folder that reports only its successes reads as
/// if it had acted on everything.
pub fn batch_outcome(progress: fluorita_core::BatchProgress) -> String {
    let mut parts = Vec::new();
    if progress.done > 0 {
        parts.push(format!("{} cambiados", progress.done));
    }
    if progress.skipped > 0 {
        parts.push(format!("{} sin cambios posibles", progress.skipped));
    }
    if progress.failed > 0 {
        parts.push(format!("{} con error", progress.failed));
    }
    let tally = if parts.is_empty() {
        "sin cambios".to_owned()
    } else {
        parts.join(", ")
    };
    if progress.cancelled {
        format!("Detenido: {tally}")
    } else {
        format!("Hecho: {tally}")
    }
}

/// A drop over the window, and what a drop left alone.
pub const DROP_TO_OPEN: &str = "Suelta para abrir archivos";

pub fn dropped_ignored(count: usize) -> String {
    format!("Solo se abren archivos locales: {count} elemento(s) ignorado(s)")
}

/// The dialogs: their shared verbs and the rows of the properties.
pub const CLOSE: &str = "Cerrar";
pub const REPLACE: &str = "Reemplazar";
pub const SAVE_COPY: &str = "Guardar una copia";
pub const CHOOSE_COVER: &str = "Elegir portada…";
pub const ROW_KIND: &str = "Tipo";
pub const ROW_FOLDER: &str = "Carpeta";
pub const ROW_SIZE: &str = "Tamaño";
pub const ROW_MEASURES: &str = "Medidas";
pub const ROW_MODIFIED: &str = "Modificado";
pub const ROW_DURATION: &str = "Duración";
pub const ROW_LOCATION: &str = "Ubicación";

/// "640 × 480".
pub fn measures(width: u32, height: u32) -> String {
    format!("{width} × {height}")
}

/// The file data dialog: the audio fields, the photograph's facts and what a
/// write or a refusal says.
pub const FIELD_TITLE: &str = "Título";
pub const FIELD_ARTIST: &str = "Artista";
pub const FIELD_ALBUM: &str = "Álbum";
pub const FIELD_ALBUM_ARTIST: &str = "Artista del álbum";
pub const CARRIES: &str = "Esta imagen lleva";
pub const CARRIES_NOTHING: &str = "Nada que quitar";
pub const NO_METADATA: &str = "Este archivo no lleva datos que Fluorita pueda mostrar";
pub const NOTHING_CARRIED: &str = "Esta imagen no lleva nada que quitar";
pub const READ_ONLY_CONTAINER: &str =
    "Fluorita puede leer las etiquetas de este formato, pero todavía no escribirlas sin recomprimir el audio";
pub const COVER_NOT_READ: &str = "No se pudo leer esa portada";

pub const fn private_fact(fact: fluorita_core::PrivateFact) -> (&'static str, &'static str) {
    match fact {
        fluorita_core::PrivateFact::Location => ("pin", "Dónde se hizo"),
        fluorita_core::PrivateFact::Camera => ("camera", "Con qué se hizo"),
        fluorita_core::PrivateFact::Timestamp => ("calendar", "Cuándo se hizo"),
    }
}

pub fn metadata_rejected(rejected: fluorita_core::MetadataRejected) -> &'static str {
    use fluorita_core::MetadataRejected as Rejected;
    match rejected {
        Rejected::NotSupported => NO_METADATA,
        Rejected::ReadOnlyContainer => READ_ONLY_CONTAINER,
        Rejected::ValueTooLong => "Ese valor es demasiado largo",
        Rejected::ValueNotPrintable => "Ese valor lleva caracteres que la etiqueta no admite",
        Rejected::NothingRequested => "No hay cambios que guardar",
        Rejected::NoChange => "El archivo ya dice eso",
        Rejected::CoverTooLarge => "Esa portada es demasiado grande",
        Rejected::CoverNotAnImage => "Eso no es una imagen que se pueda incrustar",
    }
}

/// A metadata write that landed.
pub fn written(name: &str, original_in_trash: bool) -> String {
    if original_in_trash {
        format!("Guardado en {name}; el original está en la papelera")
    } else {
        format!("Guardado en {name}")
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 { one } else { many }.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_agree_with_their_noun() {
        assert_eq!(images(1), "1 imagen");
        assert_eq!(images(0), "0 imágenes");
        assert_eq!(videos(2), "2 vídeos");
        assert_eq!(tracks(1), "1 pista");
        assert_eq!(missing(3), "3 sin encontrar");
    }

    #[test]
    fn only_exactly_one_takes_the_singular() {
        assert_eq!(plural(1, "uno", "varios"), "uno");
        assert_eq!(plural(0, "uno", "varios"), "varios");
        assert_eq!(plural(2, "uno", "varios"), "varios");
    }
}
