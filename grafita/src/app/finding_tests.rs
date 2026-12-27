//! The find, replace and go-to-line cards on real documents: what opening
//! them leaves alone, what typing and pressing do to the text and the marks.

use celestina_paint::Role;
use celestina_ui::{FieldId, MarkKind, UiEvent, ViewKind};

use super::{
    documents_tests::{scratch, Check, Rig},
    Effect,
};
use crate::{
    find, keys, tabs,
    window_tests::{find as node, window, WIDE},
};

const TEXT: &[u8] = b"alpha beta\ngamma alpha\ndelta\nalpha end\n";

fn rig(name: &str) -> Rig {
    let mut rig = Rig::new(vec![scratch(name, TEXT)]);
    rig.pump();
    rig
}

/// A field's text, as the tree would hold it.
fn typed(rig: &mut Rig, id: FieldId, text: &str) -> Vec<Effect> {
    let texts = |asked: FieldId| (asked == id).then(|| text.to_owned());
    let effects = rig
        .app
        .react_find_event(&UiEvent::FieldChanged(id), &texts)
        .unwrap_or_default();
    rig.settle(effects)
}

fn pressed(rig: &mut Rig, ev: UiEvent, replacement: &str) -> Vec<Effect> {
    let texts = |asked: FieldId| (asked == find::REPLACEMENT).then(|| replacement.to_owned());
    let effects = rig.app.react_find_event(&ev, &texts).unwrap_or_default();
    rig.settle(effects)
}

fn selected(rig: &mut Rig) -> Option<((usize, usize), (usize, usize))> {
    rig.editor().selection()
}

fn words(rig: &Rig) -> Vec<String> {
    let view = window(&rig.app, WIDE);
    let mut out = Vec::new();
    celestina_app::controls::testing::texts(&view, &mut out);
    out
}

#[test]
fn ctrl_f_opens_the_card_without_moving_the_text() -> Check {
    let mut rig = rig("find-open.txt");
    rig.editor().set_cursor((2, 3));
    let before = (rig.editor().cursor(), selected(&mut rig));
    let effects = rig.shortcut(keys::FIND);
    assert!(
        effects.contains(&Effect::Focus(find::pattern_key())),
        "{effects:?}"
    );
    assert_eq!((rig.editor().cursor(), selected(&mut rig)), before);
    let view = window(&rig.app, WIDE);
    assert!(node(&view, find::card_key()).is_some());
    assert!(node(&view, find::replacement_key()).is_none());
    Ok(())
}

#[test]
fn enter_and_shift_enter_step() {
    let mut rig = rig("find-step.txt");
    rig.shortcut(keys::FIND);
    typed(&mut rig, find::PATTERN, "alpha");
    assert_eq!(selected(&mut rig), Some(((0, 0), (0, 5))));
    pressed(&mut rig, UiEvent::Activate(find::pattern_key()), "");
    assert_eq!(selected(&mut rig), Some(((1, 6), (1, 11))));
    rig.shortcut(keys::FIND_PREVIOUS_ENTER);
    assert_eq!(selected(&mut rig), Some(((0, 0), (0, 5))));
    rig.shortcut(keys::FIND_PREVIOUS);
    assert_eq!(selected(&mut rig), Some(((3, 0), (3, 5))));
    assert!(words(&rig).contains(&"3 de 3".to_owned()));
    let marks = rig.editor().marks().to_vec();
    assert_eq!(marks.len(), 3);
    assert_eq!(
        marks
            .iter()
            .filter(|m| m.kind == MarkKind::CurrentMatch)
            .count(),
        1
    );
}

#[test]
fn no_match_marks_the_field_and_disables_steps() -> Check {
    let mut rig = rig("find-none.txt");
    rig.shortcut(keys::FIND);
    typed(&mut rig, find::PATTERN, "zzz");
    assert!(words(&rig).contains(&"Sin coincidencias".to_owned()));
    let view = window(&rig.app, WIDE);
    for key in [find::next_key(), find::previous_key()] {
        let button = node(&view, key).ok_or("no step button")?;
        assert!(!button.interactive);
    }
    typed(&mut rig, find::PATTERN, "alpha");
    let view = window(&rig.app, WIDE);
    let next = node(&view, find::next_key()).ok_or("no next")?;
    assert!(next.interactive);
    Ok(())
}

#[test]
fn ctrl_h_shows_the_replace_row() {
    let mut rig = rig("find-replace.txt");
    let effects = rig.shortcut(keys::REPLACE);
    assert!(effects.contains(&Effect::Focus(find::replacement_key())));
    let view = window(&rig.app, WIDE);
    assert!(node(&view, find::replacement_key()).is_some());
    assert!(node(&view, find::replace_all_key()).is_some());
    rig.shortcut(keys::REPLACE);
    let view = window(&rig.app, WIDE);
    assert!(node(&view, find::replacement_key()).is_none());
}

#[test]
fn replace_one_takes_the_next_match() {
    let mut rig = rig("find-one.txt");
    rig.shortcut(keys::REPLACE);
    typed(&mut rig, find::PATTERN, "alpha");
    pressed(&mut rig, UiEvent::Click(find::replace_one_key()), "ZZ");
    assert_eq!(rig.text(), "ZZ beta\ngamma alpha\ndelta\nalpha end\n");
    assert_eq!(selected(&mut rig), Some(((1, 6), (1, 11))));
}

#[test]
fn replace_all_is_one_undo_step() {
    let mut rig = rig("find-all.txt");
    rig.shortcut(keys::REPLACE);
    typed(&mut rig, find::PATTERN, "alpha");
    pressed(&mut rig, UiEvent::Click(find::replace_all_key()), "ZZ");
    assert_eq!(rig.text(), "ZZ beta\ngamma ZZ\ndelta\nZZ end\n");
    rig.shortcut(keys::UNDO);
    assert_eq!(rig.text(), "alpha beta\ngamma alpha\ndelta\nalpha end\n");
}

#[test]
fn ctrl_g_goes_to_the_line() {
    let mut rig = rig("find-line.txt");
    let effects = rig.shortcut(keys::GO_TO_LINE);
    assert!(effects.contains(&Effect::Focus(find::line_key())));
    let view = window(&rig.app, WIDE);
    assert!(node(&view, find::line_card_key()).is_some());
    typed(&mut rig, find::LINE, "3");
    let effects = pressed(&mut rig, UiEvent::Activate(find::line_key()), "");
    assert_eq!(rig.editor().cursor(), (2, 0));
    assert!(effects.contains(&Effect::Focus(tabs::editor_key(rig.current()))));
    let view = window(&rig.app, WIDE);
    assert!(node(&view, find::line_card_key()).is_none());
}

#[test]
fn escape_returns_focus_to_the_text() {
    let mut rig = rig("find-escape.txt");
    rig.shortcut(keys::FIND);
    typed(&mut rig, find::PATTERN, "alpha");
    let effects = pressed(&mut rig, UiEvent::Escape, "");
    assert!(effects.contains(&Effect::Focus(tabs::editor_key(rig.current()))));
    let view = window(&rig.app, WIDE);
    assert!(node(&view, find::card_key()).is_none());
    assert!(rig.editor().marks().is_empty());
}

#[test]
fn the_cards_hide_the_text_under_them() {
    let mut rig = rig("find-opaque.txt");
    for (shortcut, card) in [
        (keys::FIND, find::card_key()),
        (keys::GO_TO_LINE, find::line_card_key()),
    ] {
        rig.shortcut(shortcut);
        let view = window(&rig.app, WIDE);
        let kind = node(&view, card).map(|card| card.kind.clone());
        assert!(
            matches!(
                kind,
                Some(ViewKind::Box {
                    fill: Some(Role::CompositorGlassFallback),
                    stroke: Some(Role::HairlineFloating),
                    ..
                })
            ),
            "{kind:?}"
        );
    }
}

/// The start page, a document, each card, the conflict banner and the close
/// question, at every window size and radius.
#[test]
fn every_page_fits() -> Check {
    use std::time::Instant;

    use celestina_app::{
        controls::testing::fit::{check_fit, dialog, FitFault},
        App, ControlSurface, SurfaceLook,
    };
    use celestina_paint::Theme;
    use celestina_ui::{view, Key, Tree};

    let mut start = Rig::new(Vec::new());
    start.app.set_recents(
        (0..10)
            .map(|i| format!("/home/x/Documentos/notas-{i}.txt").into())
            .collect(),
    );
    let mut refused = Rig::new(Vec::new());
    refused.app.set_refusal(Some("x no es texto".to_owned()));
    let mut text = rig("fit-text.txt");
    let mut finding = rig("fit-find.txt");
    finding.shortcut(keys::FIND);
    let mut replacing = rig("fit-replace.txt");
    replacing.shortcut(keys::REPLACE);
    let mut line = rig("fit-line.txt");
    line.shortcut(keys::GO_TO_LINE);
    let path = scratch("fit-conflict.txt", b"mine\n");
    let mut conflict = Rig::new(vec![path.clone()]);
    conflict.pump();
    conflict.type_text("x");
    std::fs::write(&path, b"someone else's longer text\n")?;
    conflict.shortcut(keys::SAVE);
    conflict.pump();
    let mut closing = rig("fit-close.txt");
    let id = closing.current();
    closing.app.set_dirty(id, true);
    closing.event(UiEvent::Click(tabs::close_key(id)));
    assert_eq!(closing.app.asking(), Some(id));
    text.type_text("one more line\n");

    let min = crate::app::window_options(None, false)
        .min_size
        .map_or((0.0, 0.0), |(w, h)| (w as f32, h as f32));
    let empty = Rig::new(Vec::new());
    let rigs = [
        ("empty", &empty, false),
        ("start", &start, false),
        ("refused", &refused, false),
        ("text", &text, false),
        ("find", &finding, false),
        ("replace", &replacing, false),
        ("line", &line, false),
        ("conflict", &conflict, false),
        ("close", &closing, true),
    ];
    for (name, rig, modal) in rigs {
        let build = |theme: &Theme, size: (f32, f32)| {
            let tree = Tree::new(true, theme);
            let look = SurfaceLook {
                theme,
                size,
                text_scale: 1.0,
                reduced_motion: true,
            };
            let surface = ControlSurface::new();
            if modal {
                let card = surface.build(&look, &tree, Instant::now(), |cx| {
                    rig.app
                        .modal(cx)
                        .unwrap_or_else(|| view::col(Key::named("none")))
                });
                dialog(card, size, theme)
            } else {
                surface.build(&look, &tree, Instant::now(), |cx| rig.app.view(cx))
            }
        };
        // The editor's text area runs edge to edge under the bar and over the
        // status line; its text is inset, and the window clips its own corners.
        // The current tab's bar is cut to the tab's round corners, which the
        // check does not see.
        let bar = celestina_app_kit::selection::bar_key(Key::named("chosen"));
        let editor = tabs::editor_key(rig.current());
        let faults: Vec<_> = check_fit(&build, min)
            .into_iter()
            .filter(|fault| {
                let FitFault::At {
                    radius,
                    scale,
                    fault,
                    ..
                } = fault
                else {
                    return true;
                };
                let FitFault::InCorner(key, _) = **fault else {
                    return true;
                };
                // The status line's two ends pass an arc wider than any
                // window has by under a pixel, with the largest text.
                let status = *radius > 32.0
                    && *scale > 1.0
                    && ["grafita-status-caret", "grafita-status-zoom"]
                        .map(Key::named)
                        .contains(&key);
                key != editor && key != bar && !status
            })
            .collect();
        assert_eq!(faults, vec![], "{name}");
    }
    Ok(())
}
