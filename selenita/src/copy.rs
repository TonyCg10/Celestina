// language-contract: product-copy
//! The words a person reads in Selenita's window: the one file of product
//! copy (Spanish), taken from the Qt build's `qsTr()` strings unless the
//! approved preview changed them.

/// The application's name: the window's title and the top bar's heading.
pub const APP_NAME: &str = "Selenita";

/// The history card's label.
pub const HISTORY: &str = "Historial";

/// The file name's stem of a capture («Captura 2026-12-14 18.06.41.png»).
pub const FILE_STEM: &str = "Captura";

/// What to capture: the names the icons carry for their popups.
pub const TARGET_SCREEN: &str = "Pantalla";
pub const TARGET_WINDOW: &str = "Ventana";
pub const TARGET_REGION: &str = "Región";

/// The keys of the three targets, shown last in each popup.
pub const KEY_TARGETS: [&str; 3] = ["1", "2", "3"];

/// The delay's hourglass, and its four choices (none, then the seconds).
pub const DELAY: &str = "Retraso";
pub const DELAYS: [&str; 4] = ["×", "3", "5", "10"];

/// The outputs line: every output, then each one by its own name.
pub const OUTPUTS: &str = "Pantalla";
pub const ALL_OUTPUTS: &str = "Todas";

/// The two destinations of a picture.
pub const COPY: &str = "Copiar al portapapeles";
pub const SAVE_IN_FOLDER: &str = "Guardar en la carpeta";

/// Why the copy switch is on and fixed for a window.
pub const NIRI_COPIES: &str = "niri copia la ventana al portapapeles";

/// The camera button: its name, the key beside it and why it is off.
pub const CAPTURE: &str = "Capturar";
pub const KEY_ENTER: &str = "Intro";
pub const NO_DESTINATION: &str = "elige un destino";
pub const CAPTURE_UNDER_WAY: &str = "ya hay una captura en curso";

/// The seconds left before a capture, in the top bar.
pub fn seconds_left(left: u32) -> String {
    format!("{left} s")
}

/// The file name's stem of a recording.
pub const RECORDING_STEM: &str = "Grabación";

/// The record button: its name at rest and while recording, its key and why
/// it is off.
pub const RECORD: &str = "Grabar";
pub const STOP: &str = "Detener";
pub const KEY_RECORD: &str = "R";
pub const CANNOT_RECORD: &str = "no se puede grabar";

/// The note beside the record button while the portal waits and while the
/// file is finished.
pub const PORTAL_WAIT: &str = "Elige la pantalla en el diálogo del portal…";
pub const FINISHING: &str = "Terminando el archivo…";

/// The sound switch, and why it is fixed.
pub const SOUND: &str = "Con sonido del sistema";
pub const SOUND_FIXED: &str = "fijo mientras graba";

/// The last recording's line: its button and what the line says to a
/// screen reader. The history's rows use the same button.
pub const OPEN_IN_FLUORITA: &str = "Abrir en Fluorita";

/// The note when the host lacks `element` to record.
pub fn missing(element: &str) -> String {
    format!("Falta «{element}»: instala gst-plugins-good para grabar.")
}

/// The time recorded while paused, in the line and the top bar.
pub fn paused(clock: &str) -> String {
    format!("{clock} · en pausa")
}

/// The last recording's name, as a screen reader hears it.
pub fn last_recording(name: &str) -> String {
    format!("Última grabación: {name}")
}

/// The history's note while there is nothing in it.
pub const NO_CAPTURES: &str = "Aún no hay capturas.";

/// The history rows' buttons: copy a picture, show the file, move it to the
/// trash and the key that does the same on the focused row.
pub const COPY_ENTRY: &str = "Copiar";
pub const SHOW_IN_SIDERITA: &str = "Mostrar en Siderita";
pub const TRASH: &str = "Mover a la papelera";
pub const KEY_TRASH: &str = "Supr";

/// The question before a capture or a recording goes: its title, what
/// happens to the file and the verb.
pub fn delete_title(name: &str) -> String {
    format!("¿Borrar «{name}»?")
}
pub const DELETE_BODY: &str = "Se moverá a la papelera.";
pub const DELETE: &str = "Borrar";

/// The months of a row's date, short.
pub const MONTHS: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

/// When an entry was taken, as a row shows it: «14 dic, 18:06». `month` is
/// 1 to 12.
pub fn taken(day: u32, month: u32, hour: u32, minute: u32) -> String {
    let name = usize::try_from(month.saturating_sub(1))
        .ok()
        .and_then(|at| MONTHS.get(at))
        .copied()
        .unwrap_or_default();
    format!("{day} {name}, {hour:02}:{minute:02}")
}

/// A file's size in the units a person reads, with the decimal comma:
/// «812 KB», «2,4 MB».
pub fn size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    if bytes < KB {
        format!("{bytes} B")
    } else if bytes < MB {
        format!("{} KB", bytes / KB)
    } else {
        // Tenths of a megabyte, rounded as `toFixed(1)` rounds.
        let tenths = (bytes * 10 + MB / 2) / MB;
        format!("{},{} MB", tenths / 10, tenths % 10)
    }
}

/// A row's details line: its size and when it was taken.
pub fn details(size: &str, taken: &str) -> String {
    format!("{size} · {taken}")
}

/// What a screen reader hears for a row: the name, what it is, its size and
/// when it was taken.
pub fn entry_label(name: &str, recording: bool, size: &str, taken: &str) -> String {
    let kind = if recording { RECORDING_STEM } else { FILE_STEM };
    format!("{name}, {kind}, {size}, {taken}")
}

// The corner preview.

/// The corner preview's name, as a screen reader hears the card.
pub const PREVIEW: &str = "Vista previa";

/// The × button: its name in its popup.
pub const CLOSE_PREVIEW: &str = "Cerrar la vista previa";

/// The error line when the file could not be handed to Fluorita and the
/// engine said nothing more (the worker is gone).
pub const EDIT_FAILED: &str = "No se ha podido abrir Fluorita.";

// The screen share's output chooser. Its `Cancelar` is the shared dialogs'.

/// The chooser's title, also its window's.
pub const SHARE_TITLE: &str = "¿Compartir pantalla?";

/// What is being asked.
pub const SHARE_BODY: &str = "Una aplicación quiere ver uno de tus monitores.";

/// The button that shares the chosen monitor.
pub const SHARE: &str = "Compartir";
