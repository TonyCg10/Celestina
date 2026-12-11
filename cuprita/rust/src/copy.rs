// language-contract: product-copy
//! The words a person reads in Cuprita's window: the one file of product copy
//! (Spanish). Every other file is English; sections add their own copy here
//! in their units.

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
