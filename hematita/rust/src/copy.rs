// language-contract: product-copy
//! The words a person reads in Hematita's window: the one file of product copy
//! (Spanish). Every other file is English; sections add their own copy here
//! in their units.

use crate::section::Section;

/// The application's name, in the window's title and the top bar.
pub const APP_NAME: &str = "Hematita";

/// A section's title: the side list, the top bar and the page's marker (the
/// Qt build's tab names).
pub const fn section_title(section: Section) -> &'static str {
    match section {
        Section::Performance => "Rendimiento",
        Section::Processes => "Procesos",
        Section::Applications => "Aplicaciones",
        Section::Sensors => "Sensores",
        Section::Services => "Servicios",
        Section::Storage => "Almacenamiento",
    }
}
