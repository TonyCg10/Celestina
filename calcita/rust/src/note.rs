//! The text box card: an editor as wide as the box that wraps where the box
//! does, and tall enough for the wrapped lines.

use calcita_core::annot::Kind;
use celestina_app::controls::{text_editor, EDITOR_LINE_HEIGHT};
use celestina_paint::Role;
use celestina_tokens::generated::{radius, spacing};
use celestina_ui::{view, View};

use crate::{
    copy,
    doc::DocState,
    edit::{self, card_editor_key, card_key},
};

/// A glyph's average advance, in ems: the view has no text measure, so lines
/// are counted from it.
const GLYPH_EM: f32 = 0.55;

/// The width the card's editor wraps at: the box's displayed width, px.
pub fn wrap_width(doc: &DocState) -> Option<f32> {
    let card = doc.edit.card.as_ref()?;
    let annotation = edit::shown(doc).into_iter().find(|a| a.id == card.id)?;
    let rect = edit::view_rect(doc, &annotation)?;
    let (_, _, w, _) = doc.to_view_rect(card.page, &rect)?;
    Some(w)
}

/// The lines `text` takes in `width` px at `font` px: words break at spaces,
/// a word wider than the line breaks where it must.
pub fn lines(text: &str, width: f32, font: f32) -> usize {
    let per_line = ((width / (GLYPH_EM * font.max(1.0))).floor() as usize).max(1);
    text.split('\n')
        .map(|paragraph| {
            let (mut rows, mut used) = (1, 0);
            for (index, word) in paragraph.split(' ').enumerate() {
                let len = word.chars().count();
                let gap = usize::from(index > 0);
                if used + gap + len <= per_line {
                    used += gap + len;
                    continue;
                }
                if used > 0 {
                    rows += 1;
                }
                rows += len.saturating_sub(1) / per_line;
                used = if len == 0 {
                    0
                } else {
                    (len - 1) % per_line + 1
                };
            }
            rows
        })
        .sum::<usize>()
        .max(1)
}

/// The card over the text box being edited: the editor, as wide as the box
/// and set at its size, so it wraps where the box does.
pub fn card_view(doc: &DocState) -> Option<View> {
    let card = doc.edit.card.as_ref()?;
    let annotation = edit::shown(doc).into_iter().find(|a| a.id == card.id)?;
    let Kind::Text { size_pt, .. } = annotation.kind else {
        return None;
    };
    let rect = edit::view_rect(doc, &annotation)?;
    let (x, y, w, _) = doc.to_view_rect(card.page, &rect)?;
    let font = size_pt as f32 * doc.scale();
    let rows = lines(&card.draft, w, font) as f32 + 1.0;
    let height = font * EDITOR_LINE_HEIGHT * rows + 2.0 * spacing::SM;
    Some(
        view::col(card_key())
            .fill(Role::Card)
            .stroke(Role::Accent)
            .radius(radius::SM)
            .padding(spacing::XS)
            .absolute(x - spacing::XS, y - spacing::XS)
            .size(w + 2.0 * spacing::XS, height)
            .label(copy::TEXT_BOX)
            .child(text_editor(
                card_editor_key(),
                edit::CARD_EDITOR,
                font,
                true,
            )),
    )
}
