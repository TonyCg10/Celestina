// language-contract: product-copy
//! The words of the shared dialogs and of the page frame.

pub const CANCEL: &str = "Cancelar";
pub const DISCARD: &str = "Descartar";
pub const SAVE: &str = "Guardar";
pub const SEARCH: &str = "Buscar";
pub const UNSAVED_TITLE: &str = "¿Guardar los cambios?";

/// The body of the unsaved-changes dialog for the document `name`.
pub fn unsaved_body(name: &str) -> String {
    format!("«{name}» tiene cambios sin guardar.")
}
