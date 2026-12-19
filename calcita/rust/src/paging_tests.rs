//! The page field typed in, the view keys (Ctrl+G, Ctrl+I, zoom and fit) and
//! the keys of the focused pages on the bench, and the shortcut table.

use std::{collections::HashSet, path::PathBuf};

use calcita_core::zoom::ZoomMode;
use celestina_ui::{
    Key, KeyMods, ListKey, PointerButton, PointerEvent, PointerPhase, UiEvent, View, ViewKind,
};

use crate::{
    app,
    bar::{self, BarState, Control, PAGE_FIELD},
    canvas::{self, canvas_key},
    doc::{DocEffect, DocState},
    edit,
    edit_tests::{editing, stroke, Scratch},
    paging,
    tests::surface_view,
};

const LETTER: (f32, f32) = (612.0, 792.0);

fn bench(pages: usize) -> DocState {
    let mut doc = DocState::with_pages(PathBuf::from("informe.pdf"), &vec![LETTER; pages]);
    doc.set_viewport((800.0, 600.0));
    doc
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn key(list_key: ListKey, on: Key) -> UiEvent {
    UiEvent::Key(on, list_key, KeyMods::default())
}

#[test]
fn the_page_field_opens_for_typing_and_goes_on_enter() {
    let mut doc = bench(10);
    let state = |doc: &DocState| -> BarState { doc.bar_state() };
    let shown = surface_view((900.0, 400.0), |cx| bar::bar(&state(&doc), cx));
    assert!(find(&shown, bar::key(Control::Page)).is_some());
    assert!(find(&shown, bar::page_input_key()).is_none());

    // A click opens it: the input, empty, takes the focus.
    assert!(canvas::react(
        &mut doc,
        &UiEvent::Click(bar::key(Control::Page))
    ));
    assert_eq!(doc.typed.as_deref(), Some(""));
    assert_eq!(
        doc.take_effects(),
        [DocEffect::Focus(bar::page_input_key())]
    );
    let typing = surface_view((900.0, 400.0), |cx| bar::bar(&state(&doc), cx));
    let input = find(&typing, bar::page_input_key()).map(|v| &v.kind);
    assert!(
        matches!(input, Some(ViewKind::Field { id, .. }) if *id == PAGE_FIELD),
        "{input:?}"
    );

    // Enter goes and gives the focus back to the pages.
    paging::typed(&mut doc, "+3");
    assert!(canvas::react(
        &mut doc,
        &UiEvent::Activate(bar::page_input_key())
    ));
    assert_eq!(doc.page, 3);
    assert_eq!((doc.typed.clone(), doc.page_error), (None, None));
    assert_eq!(doc.take_effects(), [DocEffect::Focus(canvas_key())]);

    // A wrong page marks the field, which reads "n / N" again.
    assert!(canvas::react(
        &mut doc,
        &UiEvent::Activate(bar::key(Control::Page))
    ));
    paging::typed(&mut doc, "43");
    assert!(canvas::react(
        &mut doc,
        &UiEvent::Activate(bar::page_input_key())
    ));
    assert_eq!(doc.page, 3);
    assert_eq!(doc.typed, None);
    assert!(doc.page_error.is_some());
    // A press elsewhere drops the mark.
    assert!(canvas::react(
        &mut doc,
        &UiEvent::Click(canvas::stage_key())
    ));
    assert_eq!(doc.page_error, None);

    // Escape goes nowhere.
    doc.take_effects();
    assert!(canvas::react(
        &mut doc,
        &UiEvent::Click(bar::key(Control::Page))
    ));
    paging::typed(&mut doc, "fin");
    assert!(canvas::react(&mut doc, &UiEvent::Escape));
    assert_eq!((doc.page, doc.typed.clone()), (3, None));
    assert_eq!(
        doc.take_effects(),
        [
            DocEffect::Focus(bar::page_input_key()),
            DocEffect::Focus(canvas_key())
        ]
    );
}

#[test]
fn ctrl_g_opens_the_page_field_and_empties_it_again() {
    let mut doc = bench(10);
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_GO_TO, None));
    assert_eq!(doc.typed.as_deref(), Some(""));
    paging::typed(&mut doc, "12");
    doc.take_effects();
    // Again while typing: the text goes, as Qt's select-all then typing.
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_GO_TO, None));
    assert_eq!(doc.typed.as_deref(), Some(""));
    assert_eq!(
        doc.take_effects(),
        [
            DocEffect::SetField(PAGE_FIELD, String::new()),
            DocEffect::Focus(bar::page_input_key())
        ]
    );
    // A press on the pages leaves the field.
    let press = UiEvent::Pointer(
        canvas_key(),
        PointerEvent {
            phase: PointerPhase::Press,
            pos: (10.0, 10.0),
            button: Some(PointerButton::Left),
            mods: KeyMods::default(),
            clicks: 1,
        },
    );
    canvas::react(&mut doc, &press);
    assert_eq!(doc.typed, None);
    // No pages: nothing to go to.
    assert!(!canvas::shortcut(
        &mut bench(0),
        canvas::SHORTCUT_GO_TO,
        None
    ));
}

#[test]
fn the_view_keys_zoom_fit_and_turn_the_reading_mode() {
    let mut doc = bench(4);
    let base = doc.scale();
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_ZOOM_IN, None));
    assert_eq!(doc.zoom, bar::stepped(base, true));
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_ZOOM_OUT, None));
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_ZOOM_OUT, None));
    assert!(doc.scale() < base);
    // Ctrl+0 is the Qt build's setZoom(1): a factor of one.
    assert!(canvas::shortcut(
        &mut doc,
        canvas::SHORTCUT_ACTUAL_SIZE,
        None
    ));
    assert_eq!(doc.zoom, ZoomMode::Free(1.0));
    assert!((doc.scale() - 1.0).abs() < 1e-4);
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_FIT_WIDTH, None));
    assert_eq!(doc.zoom, ZoomMode::FitWidth);
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_FIT_PAGE, None));
    assert_eq!(doc.zoom, ZoomMode::FitPage);
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_READING, None));
    assert!(doc.dark);
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_READING, None));
    assert!(!doc.dark);
}

#[test]
fn ctrl_i_does_nothing_while_editing() {
    let scratch = Scratch::new("reading-key");
    let mut doc = editing(&scratch.copy("three-pages.pdf", "carta.pdf"));
    assert!(!canvas::shortcut(&mut doc, canvas::SHORTCUT_READING, None));
    assert!(!doc.dark);
}

#[test]
fn the_focused_pages_take_the_paging_keys() {
    let mut doc = bench(10);
    let on = canvas_key();
    assert!(canvas::react(&mut doc, &key(ListKey::PageDown, on)));
    assert_eq!(doc.page, 1);
    assert!(canvas::react(&mut doc, &UiEvent::Activate(on)));
    assert_eq!(doc.page, 2);
    assert!(canvas::react(&mut doc, &key(ListKey::PageUp, on)));
    assert_eq!(doc.page, 1);
    assert!(canvas::react(&mut doc, &key(ListKey::End, on)));
    assert_eq!(doc.page, 9);
    assert!(!canvas::react(&mut doc, &key(ListKey::PageDown, on)));
    assert!(!canvas::react(&mut doc, &UiEvent::Activate(on)));
    // A focused button leaves them to the pages too.
    assert!(canvas::react(
        &mut doc,
        &key(ListKey::Home, bar::key(Control::ZoomIn))
    ));
    assert_eq!(doc.page, 0);
    assert!(!canvas::react(&mut doc, &key(ListKey::PageUp, on)));
    // The arrows are not paging keys.
    assert!(!canvas::react(&mut doc, &key(ListKey::Down, on)));
    assert_eq!(doc.page, 0);
}

#[test]
fn delete_on_the_focused_pages_deletes_the_selected_mark() {
    let scratch = Scratch::new("delete-key");
    let mut doc = editing(&scratch.copy("three-pages.pdf", "carta.pdf"));
    let base = edit::shown(&doc).len();
    stroke(&mut doc);
    doc.edit.selected = edit::shown(&doc).last().map(|a| a.id.clone());
    assert!(canvas::react(&mut doc, &key(ListKey::Delete, canvas_key())));
    assert_eq!(edit::shown(&doc).len(), base);
    assert!(!canvas::react(
        &mut doc,
        &key(ListKey::Delete, canvas_key())
    ));
}

#[test]
fn the_window_keys_are_registered_once_and_none_takes_typing() {
    let all = app::shortcuts();
    let mut seen = HashSet::new();
    for s in &all {
        assert!(seen.insert((s.keysym, s.ctrl, s.shift, s.alt)), "{s:?}");
    }
    let has = |id, keysym: char, shift| {
        all.iter()
            .any(|s| s.id == id && s.keysym == keysym as u32 && s.ctrl && s.shift == shift)
    };
    assert!(has(canvas::SHORTCUT_GO_TO, 'g', false));
    assert!(has(canvas::SHORTCUT_READING, 'i', false));
    assert!(has(canvas::SHORTCUT_ZOOM_IN, '+', false));
    assert!(has(canvas::SHORTCUT_ZOOM_IN, '+', true));
    assert!(has(canvas::SHORTCUT_ZOOM_IN, '=', false));
    assert!(has(canvas::SHORTCUT_ZOOM_OUT, '-', false));
    assert!(has(canvas::SHORTCUT_ACTUAL_SIZE, '0', false));
    assert!(has(canvas::SHORTCUT_FIT_WIDTH, '1', false));
    assert!(has(canvas::SHORTCUT_FIT_PAGE, '2', false));
    assert!(has(app::SHORTCUT_OPEN, 'o', false));
    // Without Ctrl: the function keys, Shift+Enter, Menu and Shift+F10, and
    // the keys `claims` leaves to a focused control; never a letter or Enter.
    let leave_to_controls = [0xff09, 0xff50, 0xff57, 0xff55, 0xff56, 0x20];
    for s in all.iter().filter(|s| !s.ctrl) {
        assert!(
            s.keysym >= 0xff00 || s.keysym == 0xfe20 || s.keysym == 0x20,
            "{s:?}"
        );
        assert!(![0xffff, 0xff0d].contains(&s.keysym) || s.shift, "{s:?}");
        if leave_to_controls.contains(&s.keysym) {
            assert!(!canvas::claims(None, s.id, None, false), "{s:?}");
        }
    }
    for id in [
        canvas::SHORTCUT_TAB,
        canvas::SHORTCUT_BACKTAB,
        canvas::SHORTCUT_SPACE,
        canvas::SHORTCUT_SHIFT_SPACE,
        canvas::SHORTCUT_HOME,
        canvas::SHORTCUT_END,
        canvas::SHORTCUT_PAGE_UP,
        canvas::SHORTCUT_PAGE_DOWN,
    ] {
        assert!(all.iter().any(|s| s.id == id), "{id} is registered");
    }
    assert!(!all.iter().any(|s| s.id == canvas::SHORTCUT_DELETE));
}

#[test]
fn the_window_keys_page_without_a_click_and_leave_typing_alone() {
    let mut doc = bench(10);
    let (on, field) = (canvas_key(), Some(crate::search::field_key()));
    let claims = |doc: &DocState, id, focused, text| canvas::claims(Some(doc), id, focused, text);
    for id in [
        canvas::SHORTCUT_SPACE,
        canvas::SHORTCUT_SHIFT_SPACE,
        canvas::SHORTCUT_HOME,
        canvas::SHORTCUT_END,
        canvas::SHORTCUT_PAGE_UP,
        canvas::SHORTCUT_PAGE_DOWN,
    ] {
        assert!(claims(&doc, id, None, false), "{id}: nothing focused");
        assert!(claims(&doc, id, Some(on), false), "{id}: pages focused");
        assert!(!claims(&doc, id, field, true), "{id}: a field types");
        assert!(!claims(&doc, id, Some(bar::key(Control::ZoomIn)), false));
        assert!(!claims(&doc, id, Some(crate::outline::list_key()), false));
    }
    assert!(!canvas::claims(None, canvas::SHORTCUT_SPACE, None, false));
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_SPACE, None));
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_PAGE_DOWN, None));
    assert_eq!(doc.page, 2);
    assert!(canvas::shortcut(
        &mut doc,
        canvas::SHORTCUT_SHIFT_SPACE,
        None
    ));
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_PAGE_UP, None));
    assert_eq!(doc.page, 0);
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_END, None));
    assert_eq!(doc.page, 9);
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_HOME, None));
    assert_eq!(doc.page, 0);
    // Ctrl+C is the field's own while a field has the focus.
    assert!(canvas::claims(
        Some(&doc),
        canvas::SHORTCUT_COPY,
        Some(on),
        false
    ));
    assert!(!canvas::claims(
        Some(&doc),
        canvas::SHORTCUT_COPY,
        field,
        true
    ));
    assert!(canvas::claims(
        Some(&doc),
        canvas::SHORTCUT_FIND,
        field,
        true
    ));
}

#[test]
fn tab_is_the_forms_only_while_filling_one() {
    let scratch = Scratch::new("tab-claim");
    let doc = bench(3);
    let tab = |d: &DocState, focused| canvas::claims(Some(d), canvas::SHORTCUT_TAB, focused, false);
    assert!(!tab(&doc, None), "not editing: Tab walks the controls");
    let doc = editing(&scratch.copy("form.pdf", "form.pdf"));
    assert!(tab(&doc, None));
    assert!(tab(&doc, Some(canvas_key())));
    assert!(tab(&doc, Some(crate::forms::field_key())));
    assert!(!tab(&doc, Some(bar::key(Control::ZoomIn))));
    assert!(!tab(&doc, Some(crate::search::field_key())));
    assert!(!canvas::claims(None, canvas::SHORTCUT_BACKTAB, None, false));
}

#[test]
fn the_pages_tell_enter_from_shift_space() {
    let mut doc = bench(10);
    assert!(paging::activate_by(&mut doc, Some((0x20, false))));
    assert_eq!(doc.page, 1);
    assert!(paging::activate_by(&mut doc, Some((0x20, true))));
    assert_eq!(doc.page, 0);
    // Enter pages nowhere.
    assert!(!paging::activate_by(&mut doc, Some((0xff0d, false))));
    assert_eq!(doc.page, 0);
    assert!(paging::activate_by(&mut doc, None));
    assert_eq!(doc.page, 1);
}

#[test]
fn undo_and_shift_enter_leave_the_fields_alone() {
    let doc = bench(2);
    let field = Some(crate::search::field_key());
    for id in [canvas::SHORTCUT_UNDO, canvas::SHORTCUT_REDO] {
        assert!(canvas::claims(Some(&doc), id, None, false));
        assert!(!canvas::claims(Some(&doc), id, field, true));
    }
    let enter = canvas::SHORTCUT_PREVIOUS_ENTER;
    assert!(canvas::claims(Some(&doc), enter, field, true));
    assert!(!canvas::claims(Some(&doc), enter, None, true));
    assert!(!canvas::claims(
        Some(&doc),
        enter,
        Some(canvas_key()),
        false
    ));
}
