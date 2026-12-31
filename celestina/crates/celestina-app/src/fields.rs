//! The window's text fields as a page reads and fills them (`Fields`).

use celestina_ui::FieldId;

use crate::{AppCx, TickCx};

/// The window's text fields, as far as a page reads and fills them: the text
/// lives in the toolkit's tree, which only the window's handlers can reach. It
/// goes with the field's node: a page left and shown again, or a field that
/// comes back under another parent, starts empty, and no `FieldChanged` says
/// so. A page that must keep a text holds its own copy and sets it again.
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

/// Before each frame, so a field the last one replaced gets its text back
/// with no event. A text for a field not shown is not kept for later here.
impl Fields for TickCx<'_> {
    fn text(&self, id: FieldId) -> Option<String> {
        self.field_text(id).map(str::to_owned)
    }

    fn set_text(&mut self, id: FieldId, text: &str) -> bool {
        self.set_field_text(id, text)
    }
}
