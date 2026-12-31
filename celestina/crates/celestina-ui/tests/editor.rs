//! The multi-line editor through the public API: keys, IME, pointer,
//! reported changes, the gutter and what a keystroke costs in a large text.

use std::{
    sync::{Mutex, MutexGuard, OnceLock},
    time::Instant,
};

use celestina_paint::{default_font_dirs, TextSystem, Theme};
use celestina_ui::{
    view, EditChange, EditorId, EditorStyle, Interaction, Key, Tree, UiEvent, View, BTN_LEFT,
};
use celestina_wayland::{InputEvent, Modifiers};

const AVAILABLE: (f32, f32) = (900.0, 640.0);
const ED: EditorId = EditorId(1);

const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_BACKSPACE: u32 = 0xff08;
const XKB_KEY_RIGHT: u32 = 0xff53;

fn system() -> MutexGuard<'static, TextSystem> {
    static SYSTEM: OnceLock<Mutex<TextSystem>> = OnceLock::new();
    let lock = SYSTEM.get_or_init(|| {
        Mutex::new(TextSystem::new(&default_font_dirs()).expect("Geist in the checkout"))
    });
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn style(wrap: bool) -> EditorStyle {
    EditorStyle {
        font_px: 14.0,
        line_height: 1.54,
        wrap,
        gutter: true,
    }
}

fn editor_key() -> Key {
    Key::named("editor")
}

fn page(width: f32, wrap: bool) -> View {
    view::col(Key::named("page"))
        .padding(10.0)
        .children([view::editor(editor_key(), ED, style(wrap)).size(width, 400.0)])
}

fn key_event(keysym: u32, utf8: Option<&str>, modifiers: Modifiers) -> InputEvent {
    InputEvent::Key {
        keysym,
        code: 0,
        utf8: utf8.map(str::to_owned),
        modifiers,
        pressed: true,
        serial: 1,
    }
}

fn plain(keysym: u32) -> InputEvent {
    key_event(keysym, None, Modifiers::default())
}

fn ctrl() -> Modifiers {
    Modifiers {
        ctrl: true,
        ..Modifiers::default()
    }
}

fn typed(s: &str) -> InputEvent {
    key_event(0x61, Some(s), Modifiers::default())
}

/// The editor holding `text`, laid out and focused by Tab.
fn focused(text: &str, width: f32, wrap: bool) -> (Tree, Interaction) {
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(page(width, wrap), Instant::now());
    tree.editor_mut(ED).expect("editor").set_text(text);
    tree.layout(AVAILABLE, &mut system(), 1.0);
    let mut ia = Interaction::new();
    ia.key(&mut tree, &plain(XKB_KEY_TAB));
    assert_eq!(tree.highlight().focused, tree.node_by_key(editor_key()));
    (tree, ia)
}

fn relayout(tree: &mut Tree) {
    tree.layout(AVAILABLE, &mut system(), 1.0);
}

fn lines(tree: &Tree) -> Vec<String> {
    let editor = tree.editor(ED).expect("editor");
    editor.text_lines().map(str::to_owned).collect()
}

fn cursor(tree: &Tree) -> (usize, usize) {
    tree.editor(ED).expect("editor").cursor()
}

fn changes(tree: &mut Tree) -> Vec<EditChange> {
    tree.editor_mut(ED).expect("editor").take_changes()
}

#[test]
fn typing_reaches_the_focused_editor() {
    let (mut tree, mut ia) = focused("", 600.0, true);
    assert_eq!(
        ia.key(&mut tree, &typed("h")),
        vec![UiEvent::EditorChanged(ED)]
    );
    ia.key(&mut tree, &plain(XKB_KEY_RETURN));
    ia.key(&mut tree, &typed("i"));
    assert_eq!(lines(&tree), ["h", "i"]);
    assert!(ia.editor_consumes(&tree, &typed("x")));
    // Escape and Ctrl+Tab are the surface's.
    assert!(!ia.editor_consumes(&tree, &plain(0xff1b)));
    assert!(!ia.editor_consumes(&tree, &key_event(XKB_KEY_TAB, None, ctrl())));
}

#[test]
fn backspace_removes_a_grapheme() {
    let (mut tree, mut ia) = focused("ae\u{301}", 600.0, true);
    tree.editor_mut(ED).expect("editor").set_cursor((0, 4));
    ia.key(&mut tree, &plain(XKB_KEY_BACKSPACE));
    assert_eq!(lines(&tree), ["a"]);
    assert_eq!(
        changes(&mut tree),
        vec![EditChange::Delete {
            from: (0, 1),
            to: (0, 4)
        }]
    );
}

#[test]
fn word_motion_goes_to_the_next_start() {
    let (mut tree, mut ia) = focused("foo bar, baz\nqux", 600.0, true);
    tree.editor_mut(ED).expect("editor").set_cursor((0, 1));
    let right = key_event(XKB_KEY_RIGHT, None, ctrl());
    let mut seen = Vec::new();
    for _ in 0..4 {
        ia.key(&mut tree, &right);
        seen.push(cursor(&tree));
    }
    assert_eq!(seen, [(0, 4), (0, 9), (0, 12), (1, 0)]);
}

#[test]
fn a_cursor_inside_a_char_is_moved_to_its_start() {
    let (mut tree, _) = focused("a\u{f1}b", 600.0, true);
    let editor = tree.editor_mut(ED).expect("editor");
    editor.set_cursor((0, 2));
    assert_eq!(editor.cursor(), (0, 1));
    editor.set_cursor((7, 99));
    assert_eq!(editor.cursor(), (0, 4));
}

#[test]
fn preedit_stays_out_of_history() {
    let (mut tree, mut ia) = focused("", 600.0, true);
    let preedit = InputEvent::Preedit {
        text: "ka".into(),
        cursor: 2,
    };
    assert_eq!(
        ia.key(&mut tree, &preedit),
        vec![UiEvent::EditorChanged(ED)]
    );
    assert_eq!(lines(&tree), ["ka"]);
    assert_eq!(
        tree.editor(ED).expect("editor").preedit_range(),
        Some((0, 0..2))
    );
    assert!(changes(&mut tree).is_empty());
    ia.key(&mut tree, &InputEvent::CommitText("\u{304b}".into()));
    assert_eq!(lines(&tree), ["\u{304b}"]);
    assert_eq!(
        changes(&mut tree),
        vec![EditChange::Insert {
            at: (0, 0),
            text: "\u{304b}".into()
        }]
    );
}

/// A press and release at window (`x`, `y`).
fn click(tree: &mut Tree, ia: &mut Interaction, (x, y): (f32, f32), now: Instant) {
    let press = InputEvent::PointerPress {
        x,
        y,
        button: BTN_LEFT,
        serial: 1,
    };
    let release = InputEvent::PointerRelease {
        x,
        y,
        button: BTN_LEFT,
        serial: 2,
    };
    ia.pointer(tree, &press, now);
    ia.pointer(tree, &release, now);
}

#[test]
fn double_and_triple_click_select_word_and_line() {
    let (mut tree, mut ia) = focused("foo bar\nbaz", 600.0, true);
    tree.editor_mut(ED).expect("editor").set_cursor((0, 5));
    relayout(&mut tree);
    let caret = tree
        .editor(ED)
        .expect("editor")
        .cursor_rect()
        .expect("caret on screen");
    let node = tree.node_by_key(editor_key()).expect("node");
    let origin = tree.rect(node);
    let at = (origin.x + caret.x + 1.0, origin.y + caret.y + caret.h / 2.0);
    let now = Instant::now();
    click(&mut tree, &mut ia, at, now);
    assert_eq!(cursor(&tree), (0, 5));
    click(&mut tree, &mut ia, at, now);
    assert_eq!(
        tree.editor(ED).expect("editor").selection(),
        Some(((0, 4), (0, 7)))
    );
    click(&mut tree, &mut ia, at, now);
    assert_eq!(
        tree.editor(ED).expect("editor").selection(),
        Some(((0, 0), (1, 0)))
    );
}

#[test]
fn selected_text_uses_the_given_newline() {
    let (mut tree, mut ia) = focused("a\nb", 600.0, true);
    ia.key(&mut tree, &key_event(0x61, Some("a"), ctrl()));
    let editor = tree.editor(ED).expect("editor");
    assert_eq!(editor.selected_text("\r\n").as_deref(), Some("a\r\nb"));
    assert_eq!(editor.selected_text("\n").as_deref(), Some("a\nb"));
}

#[test]
fn changes_are_reported_in_line_coordinates() {
    let (mut tree, mut ia) = focused("ab\ncd", 600.0, true);
    tree.editor_mut(ED).expect("editor").set_cursor((1, 1));
    ia.key(&mut tree, &plain(XKB_KEY_RETURN));
    tree.editor_mut(ED).expect("editor").select((0, 1), (1, 1));
    ia.key(&mut tree, &typed("Z"));
    assert_eq!(
        changes(&mut tree),
        vec![
            EditChange::Insert {
                at: (1, 1),
                text: "\n".into()
            },
            EditChange::Delete {
                from: (0, 1),
                to: (1, 1)
            },
            EditChange::Insert {
                at: (0, 1),
                text: "Z".into()
            },
        ]
    );
    assert_eq!(lines(&tree), ["aZ", "d"]);
}

#[test]
fn the_gutter_numbers_logical_lines() {
    let long = "word ".repeat(60);
    let (tree, _) = focused(&format!("{long}\nshort"), 300.0, true);
    let rows = tree.editor(ED).expect("editor").visible_rows();
    let numbered: Vec<usize> = rows.iter().filter(|r| r.row == 0).map(|r| r.line).collect();
    assert_eq!(numbered, [0, 1]);
    assert!(rows.iter().filter(|r| r.line == 0).count() > 1);
}

#[test]
fn typing_cost_does_not_grow_with_the_file() {
    let line = "fn main() { let value = compute(42); println!(\"{value}\"); } // a comment\n";
    let text = line.repeat(50 * 1024 * 1024 / line.len());
    let (mut tree, mut ia) = focused(&text, 600.0, true);
    let editor = tree.editor_mut(ED).expect("editor");
    editor.set_cursor((140_000, 3));
    relayout(&mut tree);
    let before = tree.editor(ED).expect("editor").laid_out();
    ia.key(&mut tree, &typed("x"));
    relayout(&mut tree);
    let after = tree.editor(ED).expect("editor").laid_out();
    assert_eq!(after - before, 1, "one keystroke lays out one line");
}

#[test]
fn set_text_keeps_the_controls_of_the_text() {
    let (mut tree, mut ia) = focused("a\u{1b}b", 600.0, true);
    assert_eq!(lines(&tree), ["a\u{1b}b"]);
    ia.key(&mut tree, &typed("c"));
    assert_eq!(lines(&tree), ["ca\u{1b}b"]);
}

/// What a compositor that sends `wl_keyboard.key` before `modifiers` (smithay
/// at Melibea's pin) gives: each key carries the modifiers from before it.
fn stale(keysym: u32, pressed: bool, ctrl_before: bool) -> InputEvent {
    InputEvent::Key {
        keysym,
        code: 0,
        utf8: None,
        modifiers: Modifiers {
            ctrl: ctrl_before,
            ..Modifiers::default()
        },
        pressed,
        serial: 1,
    }
}

const XKB_KEY_CONTROL_L: u32 = 0xffe3;

#[test]
fn ctrl_follows_its_own_key_whatever_path_takes_the_others() {
    let (mut tree, mut ia) = focused("uno\ndos\n", 400.0, false);
    let editor = tree.node_by_key(editor_key()).expect("editor");
    let r = tree.rect(editor);
    let wheel = InputEvent::Axis {
        x: r.x + r.w / 2.0,
        y: r.y + 20.0,
        horizontal: 0.0,
        vertical: 15.0,
        notches: 1.0,
    };
    let now = Instant::now();
    let sized = |tree: &mut Tree, ia: &mut Interaction| {
        ia.pointer(tree, &wheel, now)
            .contains(&UiEvent::Scroll(editor_key(), 0.0, 15.0))
    };
    // Every key passes `note_key`; a shortcut (Ctrl+F) stops there.
    let both = |tree: &mut Tree, ia: &mut Interaction, ev: InputEvent| {
        ia.note_key(tree, &ev);
        ia.key(tree, &ev);
    };
    both(&mut tree, &mut ia, stale(XKB_KEY_CONTROL_L, true, false));
    assert!(sized(&mut tree, &mut ia), "Ctrl held: the text size");
    ia.note_key(&mut tree, &stale(0x66, true, true));
    both(&mut tree, &mut ia, stale(0x66, false, true));
    both(&mut tree, &mut ia, stale(XKB_KEY_CONTROL_L, false, true));
    assert!(!sized(&mut tree, &mut ia), "Ctrl let go: the text scrolls");
    both(&mut tree, &mut ia, stale(XKB_KEY_CONTROL_L, true, false));
    ia.note_key(&mut tree, &InputEvent::FocusLost);
    assert!(
        !sized(&mut tree, &mut ia),
        "the keyboard left: Ctrl's release goes to another window"
    );
}

#[test]
fn an_editor_under_a_leaving_node_is_not_the_one_named() {
    let window = |name: &str| {
        view::col(Key::named("window")).child(view::col(Key::named(name)).child(page(300.0, false)))
    };
    let now = Instant::now();
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(window("old"), now);
    if let Some(editor) = tree.editor_mut(ED) {
        editor.set_text("old");
    }
    tree.apply(window("new"), now);
    assert_eq!(tree.editor(ED).map(|e| e.line(0)), Some(""));
    tree.apply(view::col(Key::named("window")), now);
    assert!(tree.editor(ED).is_none());
}
