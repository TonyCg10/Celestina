//! The file clipboard's two types: round trips, what other file managers
//! write, and a foreign cut read once.

use std::{os::unix::ffi::OsStringExt, path::PathBuf};

use super::*;

fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

#[test]
fn gnome_copied_files_round_trips() {
    let held = paths(&["/home/u/My Music/a.ogg", "/tmp/caf\u{e9} #1"]);
    for cut in [false, true] {
        let offered = offers(&held, cut);
        assert_eq!(offered[0].0, GNOME);
        assert_eq!(offered[1].0, URI_LIST);
        let verb: &[u8] = if cut { b"cut\n" } else { b"copy\n" };
        assert!(offered[0].1.starts_with(verb));
        assert_eq!(decode(GNOME, &offered[0].1), Some((held.clone(), cut)));
        assert_eq!(decode(URI_LIST, &offered[1].1), Some((held.clone(), false)));
    }
    let raw = PathBuf::from(std::ffi::OsString::from_vec(b"/tmp/\xff\xfe".to_vec()));
    let bytes = &offers(std::slice::from_ref(&raw), false)[0].1;
    assert_eq!(decode(GNOME, bytes), Some((vec![raw], false)));
}

#[test]
fn a_uri_list_paste_is_a_copy() {
    let list = b"file:///tmp/a\r\nfile:///tmp/b%20c\r\n";
    assert_eq!(
        decode(URI_LIST, list),
        Some((paths(&["/tmp/a", "/tmp/b c"]), false))
    );
    assert_eq!(decode("text/plain", list), None);
}

#[test]
fn paste_from_another_file_manager() {
    // Nautilus: no trailing newline; Dolphin: a comment and a remote URI.
    let nautilus = b"cut\nfile:///tmp/a\nfile:///tmp/b";
    assert_eq!(
        decode(GNOME, nautilus),
        Some((paths(&["/tmp/a", "/tmp/b"]), true))
    );
    let dolphin = b"# copied\r\nsmb://host/share/x\r\n\r\nfile:///tmp/c\r\n";
    assert_eq!(decode(URI_LIST, dolphin), Some((paths(&["/tmp/c"]), false)));
    // Nothing local in it: nothing to paste.
    assert_eq!(decode(GNOME, b"copy\n"), None);
    assert_eq!(decode(URI_LIST, b"smb://host/x\r\n"), None);
}

#[test]
fn cut_paste_moves_once() {
    let mut intake = Intake::default();
    let cut = b"cut\nfile:///tmp/a\n";
    assert_eq!(intake.take(GNOME, cut), Some((paths(&["/tmp/a"]), true)));
    // The owner still offers it: the second paste finds it spent.
    assert_eq!(intake.take(GNOME, cut), None);
    // A copy is always pasted, and a fresh cut of the same files after it.
    let copy = b"copy\nfile:///tmp/a\n";
    assert!(intake.take(GNOME, copy).is_some());
    assert!(intake.take(GNOME, copy).is_some());
    assert!(intake.take(GNOME, cut).is_some());
}

fn settle_of(sources: &[&str], unmoved: &[&str]) -> CutSettle {
    CutSettle {
        sources: paths(sources),
        unmoved: paths(unmoved),
    }
}

#[test]
fn settle_acts_only_on_the_clipboards_own_cut() {
    let mut own = FileClipboard::default();
    own.set(paths(&["/a", "/b"]), true);
    settle(&mut own, settle_of(&["/a", "/b"], &["/b"]));
    assert_eq!((own.paths(), own.is_cut()), (&paths(&["/b"])[..], true));
    settle(&mut own, settle_of(&["/b"], &[]));
    assert!(!own.has_files());

    // A drop-move of /z while /a is cut, and a newer copy, leave it be.
    let mut other = FileClipboard::default();
    other.set(paths(&["/a"]), true);
    settle(&mut other, settle_of(&["/z"], &[]));
    assert_eq!((other.paths(), other.is_cut()), (&paths(&["/a"])[..], true));
    let mut copied = FileClipboard::default();
    copied.set(paths(&["/a"]), false);
    settle(&mut copied, settle_of(&["/a"], &[]));
    assert_eq!(copied.paths(), &paths(&["/a"])[..]);
}
