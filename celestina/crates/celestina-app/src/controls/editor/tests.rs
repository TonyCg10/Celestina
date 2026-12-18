//! The editor control's tests: clipboard keys with the document's
//! terminators, paste routing, the IME rect and the context menu.

use celestina_ui::{view, EditChange, EditorId, FieldId, Key, UiEvent, View};
use celestina_wayland::{InputEvent, Modifiers};

use super::{editor_menu, text_editor};
use crate::controls::testing::Bench;
use crate::{App, AppCx, ViewCx};

const ED: EditorId = EditorId(3);
const FIELD: FieldId = FieldId(4);

fn editor_key() -> Key {
    Key::named("editor")
}

fn field_key() -> Key {
    Key::named("find")
}

/// A field above an editor whose document ends lines with `newline`.
struct Doc {
    newline: &'static str,
    events: Vec<UiEvent>,
}

impl App for Doc {
    type Message = ();

    fn view(&self, _cx: &ViewCx<'_>) -> View {
        let style = celestina_paint::TextStyle {
            size: 13.0,
            weight: celestina_paint::Weight::Regular,
            tabular: false,
            role: celestina_paint::Role::TextHi,
        };
        view::col(Key::named("page")).size(600.0, 400.0).children([
            view::field(field_key(), FIELD, "", style).width(200.0),
            text_editor(editor_key(), ED, 14.0, true),
        ])
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        self.events.push(ev);
        cx.redraw();
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn editor_newline(&self, _id: EditorId) -> &'static str {
        self.newline
    }
}

const XKB_KEY_LOWER_A: u32 = 0x61;
const XKB_KEY_LOWER_C: u32 = 0x63;
const XKB_KEY_LOWER_V: u32 = 0x76;
const XKB_KEY_LOWER_X: u32 = 0x78;

fn ctrl() -> Modifiers {
    Modifiers {
        ctrl: true,
        ..Modifiers::default()
    }
}

/// The bench with the editor holding `text`, focused, everything selected.
fn selected(text: &str, newline: &'static str) -> Bench<Doc> {
    let mut bench = Bench::new(Doc {
        newline,
        events: Vec::new(),
    });
    bench
        .host_tree_mut()
        .editor_mut(ED)
        .expect("editor")
        .set_text(text);
    bench.click(editor_key());
    assert_eq!(bench.focused(), Some(editor_key()));
    bench.key_with(XKB_KEY_LOWER_A, Some("a"), ctrl());
    bench
}

fn lines(bench: &Bench<Doc>) -> Vec<String> {
    let editor = bench.tree().editor(ED).expect("editor");
    editor.text_lines().map(str::to_owned).collect()
}

#[test]
fn ctrl_c_copies_with_the_document_terminator() {
    let mut bench = selected("a\nb", "\r\n");
    bench.key_with(XKB_KEY_LOWER_C, Some("c"), ctrl());
    assert_eq!(bench.fx.copies, ["a\r\nb"]);
    assert_eq!(lines(&bench), ["a", "b"]);
}

#[test]
fn ctrl_x_cuts_through_the_editor() {
    let mut bench = selected("a\nb", "\n");
    bench.app_mut().events.clear();
    bench.key_with(XKB_KEY_LOWER_X, Some("x"), ctrl());
    assert_eq!(bench.fx.copies, ["a\nb"]);
    assert_eq!(lines(&bench), [""]);
    assert_eq!(bench.app().events, [UiEvent::EditorChanged(ED)]);
    let changes = bench
        .host_tree_mut()
        .editor_mut(ED)
        .expect("editor")
        .take_changes();
    assert_eq!(
        changes,
        [EditChange::Delete {
            from: (0, 0),
            to: (1, 1)
        }]
    );
}

#[test]
fn paste_goes_to_the_editor_not_a_field() {
    let mut bench = selected("", "\n");
    bench.key_with(XKB_KEY_LOWER_V, Some("v"), ctrl());
    assert_eq!(bench.fx.pastes, 1);
    bench.input(InputEvent::Paste("x\r\ny".into()));
    assert_eq!(lines(&bench), ["x", "y"]);
    assert_eq!(bench.tree().field(FIELD).map(|f| f.text()), Some(""));
}

#[test]
fn the_ime_rect_follows_the_cursor() {
    let mut bench = selected("one\ntwo\nthree", "\n");
    let editor = bench.host_tree_mut().editor_mut(ED).expect("editor");
    editor.set_cursor((0, 0));
    bench.prepare_editors();
    bench.place_caret();
    editor_at(&mut bench, (2, 3));
    let rects = &bench.fx.text_input_rects;
    let (first, last) = (rects[rects.len() - 2], rects[rects.len() - 1]);
    assert!(last.y > first.y, "{first:?} then {last:?}");
    assert!(last.x > first.x, "{first:?} then {last:?}");
    let node = bench.rect(editor_key());
    assert!(node.contains(last.x, last.y));
}

fn editor_at(bench: &mut Bench<Doc>, at: (usize, usize)) {
    let editor = bench.host_tree_mut().editor_mut(ED).expect("editor");
    editor.set_cursor(at);
    bench.prepare_editors();
    bench.place_caret();
}

#[test]
fn the_menu_items_follow_the_selection() {
    let labels = ["Cut", "Copy", "Paste", "Select all"];
    let bench = selected("abc", "\n");
    let editor = bench.tree().editor(ED);
    let on: Vec<bool> = editor_menu(editor, labels)
        .iter()
        .map(|i| i.enabled)
        .collect();
    assert_eq!(on, [true, true, true, true]);
    let mut bench = bench;
    bench
        .host_tree_mut()
        .editor_mut(ED)
        .expect("editor")
        .set_cursor((0, 1));
    let editor = bench.tree().editor(ED);
    let items = editor_menu(editor, labels);
    let on: Vec<bool> = items.iter().map(|i| i.enabled).collect();
    assert_eq!(on, [false, false, true, true]);
    assert_eq!(items[3].label, "Select all");
}
