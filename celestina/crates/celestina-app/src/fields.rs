//! The window's text fields as a page reads and fills them (`Fields`).

use celestina_ui::FieldId;

use crate::AppCx;

/// The window's text fields, as far as a page reads and fills them: the text
/// lives in the toolkit's tree, which only the window's handlers can reach.
pub trait Fields {
    /// The text of the field `id`, as typed so far; `None` while no frame
    /// has shown the field.
    fn text(&self, id: FieldId) -> Option<String>;

    /// Replaces the text of the field `id`; false while no frame has shown
    /// it.
    fn set_text(&mut self, id: FieldId, text: &str) -> bool;
}

impl Fields for AppCx<'_> {
    fn text(&self, id: FieldId) -> Option<String> {
        self.field_text(id).map(str::to_owned)
    }

    fn set_text(&mut self, id: FieldId, text: &str) -> bool {
        self.set_field_text(id, text)
    }
}
