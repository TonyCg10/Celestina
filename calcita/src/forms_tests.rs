//! Form filling and the text box card on the bench, always on copies of the
//! form fixture in scratch dirs.

use std::time::Instant;

use calcita_core::annot::{
    edit::Edit,
    form::{FieldValue, ReadOnly},
    AnnotError,
};
use celestina_paint::Theme;
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, Tree, UiEvent, ViewKind};

use crate::{
    canvas,
    doc::{DocEffect, DocState},
    edit,
    edit_tests::{arm, at, document_view, editing, edits, find, notices, press, release, Scratch},
    forms::{self, Control},
    note,
    tools::Tool,
};

const VIEW: (f32, f32) = (1400.0, 700.0);

fn form(scratch: &Scratch) -> DocState {
    editing(&scratch.copy("form.pdf", "form.pdf"))
}

/// A click at (`x`, `y`) points of page `page`.
fn tap(doc: &mut DocState, page: usize, x: f32, y: f32) {
    let pos = at(doc, page, x, y);
    press(doc, pos);
    release(doc, pos);
}

fn field_named(doc: &DocState, name: &str) -> Option<calcita_core::annot::form::FormField> {
    forms::fields(doc).into_iter().find(|f| f.name.0 == name)
}

fn text_value(doc: &DocState, name: &str) -> Option<String> {
    field_named(doc, name).and_then(|f| f.value)
}

fn active(doc: &DocState) -> Option<(String, usize, Control)> {
    let active = doc.edit.field.as_ref()?;
    let name = forms::fields(doc)
        .into_iter()
        .find(|f| f.id == active.id)?
        .name
        .0;
    Some((name, active.widget, active.control))
}

fn escape(doc: &mut DocState) -> bool {
    canvas::react(doc, &UiEvent::Escape)
}

#[test]
fn a_click_on_a_text_field_edits_it() {
    let scratch = Scratch::new("form-click");
    let mut doc = form(&scratch);
    tap(&mut doc, 0, 100.0, 175.0);
    assert_eq!(active(&doc), Some(("name".to_owned(), 0, Control::Line)));
    let effects = doc.take_effects();
    assert!(effects.contains(&DocEffect::SetField(forms::FORM_FIELD, String::new())));
    assert!(effects.contains(&DocEffect::Focus(forms::field_key())));
    let view = document_view(&doc, VIEW);
    assert!(find(&view, forms::control_key()).is_some());
    assert!(find(&view, forms::field_key()).is_some());
    assert!(find(&view, forms::active_key()).is_some());

    forms::typed(&mut doc, "Ana");
    assert!(escape(&mut doc));
    assert!(doc.edit.field.is_none());
    let id = field_named(&doc, "name").map(|f| f.id);
    assert_eq!(
        edits(&doc),
        vec![Edit::Fill(
            id.unwrap_or(calcita_core::annot::form::FieldId::Walk(0)),
            FieldValue::Text("Ana".to_owned())
        )]
    );
    assert_eq!(text_value(&doc, "name").as_deref(), Some("Ana"));
}

#[test]
fn tab_follows_the_form_order_across_pages() {
    let scratch = Scratch::new("form-tab");
    let mut doc = form(&scratch);
    let mut seen = Vec::new();
    for _ in 0..7 {
        assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_TAB, None));
        seen.push(active(&doc).map(|(name, widget, _)| (name, widget)));
        if seen.len() == 6 {
            assert_eq!(doc.edit.field.as_ref().map(|a| a.page), Some(1));
            assert!(doc.visible_pages().contains(&1), "scrolled to page 1");
        }
    }
    let expected: Vec<Option<(String, usize)>> = [
        ("name", 0),
        ("agree", 0),
        ("address.city", 0),
        ("address.zip", 0),
        ("copy", 0),
        ("copy", 1),
        ("name", 0),
    ]
    .iter()
    .map(|(n, w)| Some(((*n).to_owned(), *w)))
    .collect();
    assert_eq!(seen, expected);
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_BACKTAB, None));
    assert_eq!(
        active(&doc).map(|(n, w, _)| (n, w)),
        Some(("copy".to_owned(), 1))
    );
    // Nothing is filled by moving through the fields.
    assert!(edits(&doc).is_empty());
}

#[test]
fn space_toggles_a_checkbox() {
    let scratch = Scratch::new("form-space");
    let mut doc = form(&scratch);
    canvas::shortcut(&mut doc, canvas::SHORTCUT_TAB, None);
    canvas::shortcut(&mut doc, canvas::SHORTCUT_TAB, None);
    assert_eq!(active(&doc), Some(("agree".to_owned(), 0, Control::Check)));
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_SPACE, None));
    let id = field_named(&doc, "agree").map(|f| f.id);
    assert!(matches!(
        edits(&doc).as_slice(),
        [Edit::Fill(got, FieldValue::Checked(true))] if Some(got) == id.as_ref()
    ));
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_SPACE, None));
    assert!(matches!(
        edits(&doc).last(),
        Some(Edit::Fill(_, FieldValue::Checked(false)))
    ));
    // With no checkbox marked, Space pages and fills nothing.
    assert!(escape(&mut doc));
    let fills = edits(&doc).len();
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_SPACE, None));
    assert_eq!(edits(&doc).len(), fills);
    // A click on the box toggles it too.
    tap(&mut doc, 0, 80.0, 242.0);
    assert!(matches!(
        edits(&doc).last(),
        Some(Edit::Fill(_, FieldValue::Checked(true)))
    ));
    assert_eq!(edits(&doc).len(), 3);
}

#[test]
fn a_multi_line_field_uses_the_editor() {
    let scratch = Scratch::new("form-multi");
    let mut doc = form(&scratch);
    tap(&mut doc, 0, 450.0, 170.0);
    assert_eq!(active(&doc), Some(("copy".to_owned(), 0, Control::Lines)));
    let effects = doc.take_effects();
    assert!(effects.contains(&DocEffect::SetEditor(
        forms::FORM_EDITOR,
        "Twice".to_owned()
    )));
    assert!(effects.contains(&DocEffect::Focus(forms::editor_key())));
    let view = document_view(&doc, VIEW);
    assert!(find(&view, forms::editor_key()).is_some());
    assert!(find(&view, forms::field_key()).is_none());
    // The control sits on the widget, scaled with the page.
    let (_, _, w, h) = doc
        .to_view_rect(
            0,
            &calcita_core::annot::Rect::new(400.0, 152.0, 550.0, 202.0),
        )
        .unwrap_or_default();
    let control = find(&view, forms::control_key());
    assert!(control.is_some_and(|c| {
        (c.style.size.width.value() - w).abs() < 0.01
            && (c.style.size.height.value() - h).abs() < 0.01
    }));
    forms::typed(&mut doc, "one\ntwo");
    assert!(escape(&mut doc));
    assert_eq!(text_value(&doc, "copy").as_deref(), Some("one\ntwo"));
}

#[test]
fn a_signature_says_why_it_is_not_filled() {
    let scratch = Scratch::new("form-sign");
    let mut doc = form(&scratch);
    doc.take_effects();
    tap(&mut doc, 0, 400.0, 490.0);
    assert_eq!(notices(&mut doc), vec![ReadOnly::Signature.message_es()]);
    assert!(doc.edit.field.is_none());
    assert!(edits(&doc).is_empty());
}

#[test]
fn a_radio_is_shown_and_refused() {
    let scratch = Scratch::new("form-radio");
    let mut doc = form(&scratch);
    doc.take_effects();
    tap(&mut doc, 0, 80.0, 430.0);
    assert_eq!(notices(&mut doc), vec![ReadOnly::Radio.message_es()]);
    assert!(doc.edit.field.is_none());
    assert!(edits(&doc).is_empty());
    // The two radio widgets are drawn as they are: the page image has them,
    // and no control or box is put over a field that is not filled.
    let radio = field_named(&doc, "choice");
    assert!(radio.is_some_and(|r| r.value.as_deref() == Some("B")));
    assert!(forms::overlays(&doc)
        .iter()
        .all(|v| v.key != forms::active_key()));
}

#[test]
fn fill_joins_the_undo_stack() {
    let scratch = Scratch::new("form-undo");
    let mut doc = form(&scratch);
    tap(&mut doc, 0, 100.0, 175.0);
    forms::typed(&mut doc, "Ana");
    // Tab commits and goes on.
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_TAB, None));
    assert_eq!(text_value(&doc, "name").as_deref(), Some("Ana"));
    assert!(edit::has_changes(&doc));
    assert!(edit::undo(&mut doc));
    assert_eq!(text_value(&doc, "name"), None);
    assert!(edit::redo(&mut doc));
    assert_eq!(text_value(&doc, "name").as_deref(), Some("Ana"));
    // Fill is a revision of the page, as any edit.
    assert!(doc.edit.revision() > 0);
}

/// The card's laid-out height, with a text that wraps at seven px a letter.
fn card_height(doc: &DocState) -> f32 {
    let Some(card) = note::card_view(doc) else {
        return 0.0;
    };
    let mut tree = Tree::new(false, &Theme::dark());
    let root = view::col(Key::named("root"))
        .size(VIEW.0, VIEW.1)
        .child(card);
    tree.apply(root, Instant::now());
    tree.layout_measured(VIEW, |text, _, width| {
        let full = 7.0 * text.chars().count() as f32;
        let lines = width.map_or(1.0, |w| (full / w.max(1.0)).ceil().max(1.0));
        (width.map_or(full, |w| full.min(w)), 18.0 * lines)
    });
    tree.node_by_key(edit::card_key())
        .map_or(0.0, |id| tree.rect(id).h)
}

#[test]
fn a_note_wraps_at_the_box_width() {
    let scratch = Scratch::new("note-wrap");
    let mut doc = editing(&scratch.copy("three-pages.pdf", "carta.pdf"));
    arm(&mut doc, Tool::Text);
    tap(&mut doc, 0, 100.0, 100.0);
    assert!(doc.edit.card.is_some());
    let width = note::wrap_width(&doc);
    assert!(width.is_some_and(|w| w > 0.0));
    let width = width.unwrap_or_default();

    let short = document_view(&doc, VIEW);
    let card = find(&short, edit::card_key());
    assert!(card.is_some_and(|c| {
        matches!(c.style.size.width.value(), w if (w - (width + 2.0 * spacing::XS)).abs() < 0.01)
    }));
    let editor = find(&short, edit::card_editor_key());
    assert!(editor.is_some_and(|e| matches!(&e.kind, ViewKind::Editor { style, .. } if style.wrap)));
    let short_h = card_height(&doc);

    edit::card_typed(
        &mut doc,
        &"a rather long sentence that does not fit on one line ".repeat(8),
    );
    let long_h = card_height(&doc);
    assert!(long_h > short_h, "{long_h} > {short_h}");
    // The card commits on an outside click.
    let card_id = doc.edit.card.as_ref().map(|c| c.id.clone());
    arm(&mut doc, Tool::Select);
    assert!(doc.edit.card.is_none());
    let reopened = card_id.is_some_and(|id| edit::open_card(&mut doc, &id, false));
    assert!(reopened);
    edit::card_typed(&mut doc, "other");
    tap(&mut doc, 0, 300.0, 400.0);
    assert!(doc.edit.card.is_none());
    assert!(matches!(
        edits(&doc).as_slice(),
        [_, Edit::SetText(_, first), Edit::SetText(_, last)]
            if first.starts_with("a rather") && last == "other"
    ));
}

#[test]
fn a_character_outside_winansi_is_refused_with_the_text() {
    let scratch = Scratch::new("form-winansi");
    let mut doc = form(&scratch);
    tap(&mut doc, 0, 100.0, 175.0);
    doc.take_effects();
    forms::typed(&mut doc, "snow ☃");
    assert!(escape(&mut doc));
    assert_eq!(
        notices(&mut doc),
        vec![AnnotError::Unencodable('☃').message_es()]
    );
    assert!(doc.edit.field.is_some(), "the control stays for a fix");
    assert!(edits(&doc).is_empty());
    forms::typed(&mut doc, "snow");
    assert!(escape(&mut doc));
    assert_eq!(text_value(&doc, "name").as_deref(), Some("snow"));
}
