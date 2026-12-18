//! Colours and bracket boxes on a tab's editor, with the real grammars.

use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

use celestina_paint::Role;
use celestina_syntax::Grammars;
use celestina_ui::{EditorStyle, MarkKind, TextEditor};

use super::Colouring;

/// Loaded once: a dev build takes about a second.
fn grammars() -> Arc<Grammars> {
    static GRAMMARS: OnceLock<Option<Arc<Grammars>>> = OnceLock::new();
    let loaded = GRAMMARS.get_or_init(|| Grammars::load().ok().map(Arc::new));
    let Some(grammars) = loaded else {
        unreachable!("the compiled-in grammars must load");
    };
    Arc::clone(grammars)
}

fn editor(text: &str) -> TextEditor {
    let mut editor = TextEditor::new();
    editor.set_text(text);
    editor
}

#[test]
fn colours_arrive_after_the_grammar_loads() {
    let editor = editor("fn main() {\n    let x = \"hi\";\n}\n");
    let mut colouring = Colouring::default();
    assert!(
        colouring.roles(0, editor.line(0)).is_empty(),
        "plain before a grammar"
    );
    assert!(colouring.start(&grammars(), "main.rs", &editor));
    assert!(
        colouring.roles(1, editor.line(1)).is_empty(),
        "plain until parsed"
    );
    while colouring.advance(&editor, Duration::from_millis(50)) {}
    let roles = colouring.roles(1, editor.line(1));
    assert!(
        roles.iter().any(|(_, role)| *role == Role::CodeKeyword),
        "{roles:?}"
    );
    assert!(
        roles.iter().any(|(_, role)| *role == Role::CodeString),
        "{roles:?}"
    );
}

#[test]
fn an_unknown_name_stays_plain() {
    let editor = editor("just words\n");
    let mut colouring = Colouring::default();
    assert!(!colouring.start(&grammars(), "notes", &editor));
    assert!(colouring.roles(0, editor.line(0)).is_empty());
}

#[test]
fn brackets_box_beside_the_caret() {
    let mut editor = editor("fn f(a: [u8; 2]) {}\n");
    let mut colouring = Colouring::default();
    colouring.start(&grammars(), "f.rs", &editor);
    while colouring.advance(&editor, Duration::from_millis(50)) {}
    editor.set_cursor((0, 4));
    colouring.brackets(&mut editor);
    let boxed: Vec<_> = editor
        .marks()
        .iter()
        .filter(|mark| mark.kind == MarkKind::Bracket)
        .map(|mark| (mark.line, mark.range.clone()))
        .collect();
    assert_eq!(boxed, vec![(0, 4..5), (0, 15..16)]);
    editor.set_cursor((0, 2));
    colouring.brackets(&mut editor);
    assert!(editor.marks().is_empty());
}

#[test]
fn a_scroll_asks_one_more_frame_for_the_rows_it_brings() {
    // The tick runs over the last layout: the rows a wheel or a jump brings
    // are laid out after it, so it asks for the frame that colours them.
    let text = "// a comment\n".repeat(200);
    let mut editor = editor(&text);
    let mut colouring = Colouring::default();
    assert!(colouring.start(&grammars(), "main.rs", &editor));
    while colouring.advance(&editor, Duration::from_millis(50)) {}
    assert!(
        !colouring.tick(&mut editor),
        "an editor never laid out asks nothing"
    );
    let dirs = celestina_paint::default_font_dirs();
    let Ok(mut text) = celestina_paint::TextSystem::new(&dirs) else {
        unreachable!("Geist in the checkout");
    };
    let style = EditorStyle {
        font_px: 13.0,
        line_height: 1.5,
        wrap: false,
        gutter: true,
    };
    editor.prepare(&mut text, (600.0, 400.0), &style, 1.0);
    assert!(!colouring.tick(&mut editor), "laid out and parsed: done");
    editor.scroll_to(150);
    assert!(
        colouring.tick(&mut editor),
        "the jump's rows wait for a frame"
    );
    editor.prepare(&mut text, (600.0, 400.0), &style, 1.0);
    assert!(editor.visible_lines().contains(&150));
    assert!(!colouring.tick(&mut editor), "and get it");
}
