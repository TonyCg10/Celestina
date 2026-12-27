//! The text box card: an editor as wide as the box that wraps where the box
//! does, and tall enough for the wrapped lines.

use calcita_core::annot::Kind;
use celestina_app::controls::{text_editor, EDITOR_LINE_HEIGHT};
use celestina_paint::{Role, TextStyle, Weight, LINE_HEIGHT};
use celestina_tokens::generated::material::layout;
use celestina_ui::{view, Key, View, GUTTER_PAD};
use taffy::LengthPercentageAuto;

use crate::{
    canvas, copy,
    doc::DocState,
    edit::{self, card_editor_key, card_key},
};

/// The width the card's editor wraps at: the box's displayed width, px.
pub fn wrap_width(doc: &DocState) -> Option<f32> {
    let card = doc.edit.card.as_ref()?;
    let annotation = edit::shown(doc).into_iter().find(|a| a.id == card.id)?;
    let rect = edit::view_rect(doc, &annotation)?;
    let (_, _, w, _) = doc.to_view_rect(card.page, &rect)?;
    Some(w)
}

/// An invisible copy of the draft that gives the card its height: font and
/// wrap width scaled by the editor's line height over a text's, so it wraps
/// where the editor does and each of its lines is as tall as the editor's.
fn sizer(draft: &str, font: f32, width: f32) -> View {
    let scale = EDITOR_LINE_HEIGHT / LINE_HEIGHT;
    // The gutter the editor keeps left and its inset right; a digit of the
    // line number is under an em.
    // style: allow the editor's own fixed inset, mirrored
    let text = (width - GUTTER_PAD - layout::INSET - font).max(font);
    view::text(
        sizer_key(),
        // One line more, to type into.
        &format!("{draft}\nx"),
        TextStyle {
            size: font * scale,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        },
    )
    .wrap()
    .max_width(text * scale)
    .opacity(0.0)
}

pub fn sizer_key() -> Key {
    Key::named("calcita-edit-card-sizer")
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
    let metrics = doc.metrics.get();
    let (xs, sm) = (metrics.spacing.xs, metrics.spacing.sm);
    let mut editor = text_editor(card_editor_key(), edit::CARD_EDITOR, font, true).absolute(xs, xs);
    editor.style.inset.right = LengthPercentageAuto::length(xs);
    editor.style.inset.bottom = LengthPercentageAuto::length(xs);
    Some(
        canvas::opaque(view::col(card_key()))
            .stroke(Role::Accent)
            .radius(metrics.radius.sm)
            .padding_xy(xs, sm)
            .absolute(x - xs, y - xs)
            .width(w + 2.0 * xs)
            .clip()
            .label(copy::TEXT_BOX)
            .child(sizer(&card.draft, font, w))
            .child(editor),
    )
}
