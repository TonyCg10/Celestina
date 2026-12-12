// language-contract: product-copy
//! The words a person reads in Cuprita's window: the one file of product copy
//! (Spanish). Every other file is English; sections add their own copy here
//! in their units.

use cuprita_core::error::AudioError;

use crate::section::Section;

/// The application's name, in the window's title and the top bar.
pub const APP_NAME: &str = "Cuprita";

/// A section's title: the side list, the top bar and the page's marker.
pub const fn section_title(section: Section) -> &'static str {
    match section {
        Section::Network => "Red",
        Section::Bluetooth => "Bluetooth",
        Section::Audio => "Audio",
        Section::Appearance => "Apariencia",
    }
}

// The Audio section (R2).

pub const OUTPUT: &str = "Salida";
pub const INPUT: &str = "Entrada";
pub const APPLICATIONS: &str = "Aplicaciones";
pub const PROFILE: &str = "Perfil";
pub const AUDIO: &str = "Audio";
pub const DEFAULT_DEVICE: &str = "Dispositivo predeterminado";
pub const CARD_PROFILE: &str = "Perfil de la tarjeta";
/// The select's value when there is no device, and the top bar's when no
/// output is the default.
pub const NONE: &str = "Ninguno";
pub const NO_STREAMS: &str = "Ninguna aplicación suena";
pub const READING_AUDIO: &str = "Leyendo el audio…";
pub const RETRY: &str = "Reintentar";
/// The top bar's words after the title when the service cannot be reached.
pub const AUDIO_UNAVAILABLE_STATUS: &str = "No disponible";

/// A volume as the person reads it, with the space before the sign.
pub fn percent_label(percent: u8) -> String {
    format!("{percent} %")
}

/// The title and the detail the error state shows for `error`.
pub fn audio_failure(error: &AudioError) -> (String, String) {
    match error {
        AudioError::Unavailable => (
            "El sonido no está disponible".to_owned(),
            "PipeWire no está en marcha en esta sesión.".to_owned(),
        ),
        other => ("No se pudo leer el audio".to_owned(), other.message_es()),
    }
}
