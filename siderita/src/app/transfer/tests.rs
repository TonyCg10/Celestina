// language-contract: allow-non-english
// The capsule's Spanish words are asserted as the person reads them.

//! Clipboard and drag between the window and other apps, on temporary
//! folders and inline workers: what a paste, a drop and the end of a drag
//! write.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use celestina_app::DropAction;

use super::*;
use crate::{
    actions::{dispatch, Action, ActionTarget},
    app::writes::tests::{read, scratch, settle, started, words, write},
    ops::drag::SPRING_AFTER,
};

fn uri(path: &Path) -> String {
    celestina_core::file_uri::from_path(path).unwrap_or_default()
}

fn gnome(verb: &str, path: &Path) -> Vec<u8> {
    format!("{verb}\n{}\n", uri(path)).into_bytes()
}

fn list_of(path: &Path) -> Vec<u8> {
    clipboard::uri_list(&[path.to_path_buf()])
}

#[test]
fn paste_from_another_file_manager() {
    let temp = scratch("xfm");
    let source = temp.dir.join("src/a.txt");
    write(&source, "x");
    let (mut app, now) = started(&temp);
    let bytes = format!("{}\r\n", uri(&source)).into_bytes();
    app.pasted(clipboard::URI_LIST, &bytes);
    settle(&mut app, now);
    assert_eq!(read(&temp.dir.join("dest/a.txt")), "x");
    assert!(source.exists(), "a uri-list paste copies");
}

#[test]
fn cut_paste_moves_once() {
    let temp = scratch("cutx");
    let source = temp.dir.join("src/a.txt");
    write(&source, "x");
    let (mut app, now) = started(&temp);
    let bytes = gnome("cut", &source);
    app.pasted(clipboard::GNOME, &bytes);
    settle(&mut app, now);
    assert_eq!(read(&temp.dir.join("dest/a.txt")), "x");
    assert!(!source.exists(), "another app's cut completes as a move");
    // The owner still offers the cut: the second paste finds it spent.
    write(&source, "y");
    app.pasted(clipboard::GNOME, &bytes);
    settle(&mut app, now);
    assert!(source.exists(), "nothing moved the second time");
    assert_eq!(read(&temp.dir.join("dest/a.txt")), "x");
}

#[test]
fn copy_goes_to_the_system_once() {
    let mut app = Siderita::detached(PathBuf::from("/tmp"));
    assert!(
        app.system_offers().is_none(),
        "an empty clipboard offers none"
    );
    let held = ActionTarget {
        acting: vec![PathBuf::from("/tmp/a b")],
        ..ActionTarget::default()
    };
    let _ = dispatch(&Action::Cut, &held, app.clipboard_mut());
    let offers = app.system_offers().unwrap_or_default();
    assert_eq!(offers.len(), 2);
    assert!(offers[0].1.starts_with(b"cut\n"));
    assert!(
        app.system_offers().is_none(),
        "the same clipboard is offered once"
    );
    app.clipboard_mut().clear();
    assert!(
        app.system_offers().is_none(),
        "a cleared clipboard offers none"
    );
}

#[test]
fn drag_over_a_folder_opens_it_after_800_ms() {
    let temp = scratch("spring");
    let sub = temp.dir.join("dest/sub");
    assert!(fs::create_dir_all(&sub).is_ok());
    let (mut app, now) = started(&temp);
    let key = views::entry_key(&sub);
    app.drop_hover(Some(key), now);
    assert_eq!(app.window().drop_over, Some(DropOver::Folder(sub.clone())));
    app.spring_open(now + SPRING_AFTER - Duration::from_millis(1));
    app.pump(now);
    assert_eq!(app.window().folder_on_screen(), Some(temp.dir.join("dest")));
    app.drop_hover(Some(key), now + Duration::from_millis(500));
    app.spring_open(now + SPRING_AFTER);
    app.pump(now);
    assert_eq!(app.window().folder_on_screen(), Some(sub));
}

#[test]
fn ctrl_drag_copies() {
    let temp = scratch("ctrl");
    let sub = temp.dir.join("dest/sub");
    assert!(fs::create_dir_all(&sub).is_ok());
    let file = temp.dir.join("dest/a.txt");
    write(&file, "x");
    let (mut app, now) = started(&temp);
    let bytes = app.drag_payload(views::entry_key(&file));
    assert_eq!(bytes, Some(list_of(&file)));
    // Ctrl made the compositor choose a copy.
    app.dropped(
        views::entry_key(&sub),
        &list_of(&file),
        Some(DropAction::Copy),
    );
    settle(&mut app, now);
    assert_eq!(read(&sub.join("a.txt")), "x");
    assert!(file.exists());
    // The drop was ours: the end of the drag deletes nothing.
    app.drag_finished(Some(DropAction::Copy));
    assert!(file.exists());
}

#[test]
fn shift_drop_moves() {
    let temp = scratch("shift");
    let source = temp.dir.join("src/a.txt");
    write(&source, "x");
    let (mut app, now) = started(&temp);
    let card = views::background_key();
    app.dropped(card, &list_of(&source), Some(DropAction::Copy));
    settle(&mut app, now);
    assert!(source.exists(), "a plain drop from another app copies");
    assert_eq!(read(&temp.dir.join("dest/a.txt")), "x");
    let other = temp.dir.join("src/b.txt");
    write(&other, "y");
    app.dropped(card, &list_of(&other), Some(DropAction::Move));
    settle(&mut app, now);
    assert!(!other.exists(), "Shift moved it");
    assert_eq!(read(&temp.dir.join("dest/b.txt")), "y");
}

#[test]
fn a_folder_dropped_on_the_side_becomes_a_bookmark() {
    let temp = scratch("side");
    let folder = temp.dir.join("src");
    let file = temp.dir.join("src/a.txt");
    write(&file, "x");
    let (mut app, _) = started(&temp);
    let mut bytes = list_of(&folder);
    bytes.extend(list_of(&file));
    app.dropped(side::panel_key(), &bytes, Some(DropAction::Copy));
    assert_eq!(
        app.pending,
        vec![Request::Marks(MarkOp::AddBookmark(folder))],
        "the folder, not the file"
    );
}

#[test]
fn a_drag_out_moved_leaves_the_move_to_the_target() {
    let temp = scratch("out");
    let file = temp.dir.join("dest/a.txt");
    write(&file, "x");
    let (mut app, now) = started(&temp);
    assert!(app.drag_payload(views::entry_key(&file)).is_some());
    app.drag_finished(Some(DropAction::Move));
    settle(&mut app, now);
    assert!(
        file.exists(),
        "the target moves the file; the source keeps it"
    );
    assert!(app.pending.is_empty(), "nothing is trashed or deleted");
}

#[test]
fn a_drop_on_no_target_in_the_window_does_nothing() {
    let temp = scratch("nowhere");
    let file = temp.dir.join("dest/a.txt");
    write(&file, "x");
    let (mut app, now) = started(&temp);
    assert!(app.drag_payload(views::entry_key(&file)).is_some());
    app.dropped(
        Key::named("sid-nowhere"),
        &list_of(&file),
        Some(DropAction::Move),
    );
    app.drag_finished(Some(DropAction::Move));
    settle(&mut app, now);
    assert!(file.exists());
    assert!(app.pending.is_empty());
}

#[test]
fn a_cancelled_drag_keeps_the_source() {
    let temp = scratch("kept");
    let file = temp.dir.join("dest/a.txt");
    write(&file, "x");
    let (mut app, now) = started(&temp);
    for end in [None, Some(DropAction::Copy)] {
        assert!(app.drag_payload(views::entry_key(&file)).is_some());
        app.drag_finished(end);
        settle(&mut app, now);
        assert!(file.exists(), "{end:?} keeps the source");
    }
}

#[test]
fn hovering_a_drop_shows_the_capsule_target() {
    let temp = scratch("capsule");
    let sub = temp.dir.join("dest/target-folder");
    assert!(fs::create_dir_all(&sub).is_ok());
    let (mut app, now) = started(&temp);
    let shown = |app: &Siderita| {
        words((1120.0, 720.0), app.window())
            .iter()
            .any(|w| w.contains("Suelta") && w.contains("target-folder"))
    };
    assert!(!shown(&app));
    // Another app's drag names no count until it drops: the folder only.
    app.drop_hover(Some(views::entry_key(&sub)), now);
    assert!(shown(&app));
    assert_eq!(
        app.window().drop_note.as_deref(),
        Some("Suelta aquí, en «target-folder»")
    );
    app.drop_hover(None, now);
    assert!(!shown(&app));
}

#[test]
fn a_menu_paste_reads_the_system_clipboard() {
    let mut app = Siderita::detached(PathBuf::from("/tmp"));
    assert!(!app.paste_from_system(&Action::Paste), "no foreign files");
    app.transfer.foreign = true;
    assert!(!app.paste_from_system(&Action::Copy));
    assert!(app.paste_from_system(&Action::Paste));
    assert!(app.transfer.paste_asked);
}
