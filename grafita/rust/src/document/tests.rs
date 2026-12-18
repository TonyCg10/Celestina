//! A tab's document against a real worker on scratch files.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use celestina_ui::{EditChange, TextEditor};
use grafita_core::Completion;

use super::{utf16_to_pos, Document, Reaction};

type Inbox = Arc<Mutex<Vec<Completion>>>;

fn document() -> (Document, Inbox) {
    let inbox: Inbox = Arc::default();
    let sink = Arc::clone(&inbox);
    let post = Arc::new(move |completion| {
        if let Ok(mut held) = sink.lock() {
            held.push(completion);
        }
    });
    (Document::with_recent(post, None), inbox)
}

/// Waits for the worker's next answer.
fn next(inbox: &Inbox) -> Completion {
    let started = Instant::now();
    loop {
        if let Some(completion) = inbox
            .lock()
            .ok()
            .and_then(|mut held| (!held.is_empty()).then(|| held.remove(0)))
        {
            return completion;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the worker never answered"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Feeds answers until the session has nothing in flight.
fn settle(doc: &mut Document, editor: &mut TextEditor, inbox: &Inbox) -> Vec<Reaction> {
    let mut reactions = Vec::new();
    while doc.state().busy {
        reactions.extend(doc.receive(next(inbox), editor));
    }
    reactions
}

fn text(editor: &TextEditor) -> String {
    editor.text_lines().collect::<Vec<_>>().join("\n")
}

fn scratch(name: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("grafita-rust-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).ok();
    let path = dir.join(name);
    std::fs::write(&path, bytes).ok();
    path
}

#[test]
fn edits_reach_the_core_in_order() {
    let (mut doc, _inbox) = document();
    let mut editor = TextEditor::new();
    doc.new_document(&mut editor);
    editor.insert("ab");
    editor.insert("\n");
    editor.insert("c");
    let changes = editor.take_changes();
    doc.edited(&changes, &mut editor);
    assert_eq!(doc.session().display_text(), "ab\nc");
    assert!(doc.state().dirty);
}

#[test]
fn undo_mirrors_the_core_change() {
    let (mut doc, _inbox) = document();
    let mut editor = TextEditor::new();
    doc.new_document(&mut editor);
    editor.insert("one");
    let changes = editor.take_changes();
    doc.edited(&changes, &mut editor);
    editor.insert(" two");
    let changes = editor.take_changes();
    doc.edited(&changes, &mut editor);
    doc.undo(&mut editor);
    assert_eq!(text(&editor), doc.session().display_text());
    assert!(
        editor.take_changes().is_empty(),
        "a mirrored undo is not an edit"
    );
    doc.redo(&mut editor);
    assert_eq!(text(&editor), "one two");
}

#[test]
fn a_stale_open_is_ignored() {
    let first = scratch("first.txt", b"first\n");
    let second = scratch("second.txt", b"second\n");
    let (mut doc, inbox) = document();
    let mut editor = TextEditor::new();
    doc.open(&first, &mut editor);
    let stale = next(&inbox);
    doc.open(&second, &mut editor);
    assert!(settle(&mut doc, &mut editor, &inbox).contains(&Reaction::Replaced));
    assert!(doc.receive(stale, &mut editor).is_empty());
    assert_eq!(text(&editor), "second\n");
}

#[test]
fn utf16_offsets_land_on_byte_columns() {
    let (mut doc, _inbox) = document();
    let mut editor = TextEditor::new();
    doc.new_document(&mut editor);
    editor.insert("a\u{f1}b\n\u{1f600}c");
    let changes = editor.take_changes();
    doc.edited(&changes, &mut editor);
    // "a", "\u{f1}", "b", "\n", then a surrogate pair.
    assert_eq!(utf16_to_pos(doc.session(), &editor, 2), (0, 3));
    assert_eq!(utf16_to_pos(doc.session(), &editor, 4), (1, 0));
    assert_eq!(utf16_to_pos(doc.session(), &editor, 6), (1, 4));
    assert_eq!(utf16_to_pos(doc.session(), &editor, 99), (1, 5));
}

#[test]
fn undo_of_a_multi_line_replacement_puts_the_lines_back() {
    let (mut doc, _inbox) = document();
    let mut editor = TextEditor::new();
    doc.new_document(&mut editor);
    for typed in ["one\ntwo\nthree", "\nfour"] {
        editor.insert(typed);
        let changes = editor.take_changes();
        doc.edited(&changes, &mut editor);
    }
    editor.select((0, 1), (2, 2));
    editor.insert("X");
    let changes = editor.take_changes();
    doc.edited(&changes, &mut editor);
    assert_eq!(text(&editor), "oXree\nfour");
    doc.undo(&mut editor);
    assert_eq!(text(&editor), "one\ntwo\nthree\nfour");
    assert_eq!(text(&editor), doc.session().display_text());
    doc.redo(&mut editor);
    assert_eq!(text(&editor), "oXree\nfour");
    assert_eq!(text(&editor), doc.session().display_text());
}

#[test]
fn undo_in_a_crlf_file_without_a_last_break_mirrors_the_core() {
    let (mut doc, inbox) = document();
    let mut editor = TextEditor::new();
    let path = scratch("crlf.txt", b"one\r\ntwo\r\nthree");
    doc.open(&path, &mut editor);
    settle(&mut doc, &mut editor, &inbox);
    assert_eq!(text(&editor), "one\ntwo\nthree");
    // Two edits in one batch, then an empty replacement span.
    editor.select((1, 0), (2, 5));
    editor.insert("");
    editor.set_cursor((0, 3));
    editor.insert(" and");
    let changes = editor.take_changes();
    doc.edited(&changes, &mut editor);
    assert_eq!(text(&editor), doc.session().display_text());
    doc.undo(&mut editor);
    assert_eq!(text(&editor), doc.session().display_text());
    doc.undo(&mut editor);
    assert_eq!(text(&editor), doc.session().display_text());
    doc.redo(&mut editor);
    assert_eq!(text(&editor), doc.session().display_text());
}

#[test]
fn a_refused_edit_after_another_still_retakes_the_text() {
    let (mut doc, _inbox) = document();
    let mut editor = TextEditor::new();
    doc.new_document(&mut editor);
    for _ in 0..2 {
        let past = vec![EditChange::Insert {
            at: (9, 0),
            text: "x".to_owned(),
        }];
        let reactions = doc.edited(&past, &mut editor);
        assert!(reactions.iter().any(|r| matches!(r, Reaction::Replaced)));
    }
}
