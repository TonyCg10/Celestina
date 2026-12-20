// language-contract: allow-non-english
// The tests rename a bookmark to a Spanish name, as the person would.

//! The file keys through the app (shortcut ids and the list's Supr) and the
//! marks written to a temporary config folder: hidden places and volumes,
//! a bookmark renamed in place.

use std::path::{Path, PathBuf};

use celestina_app::UiEvent;
use celestina_ui::{KeyMods, ListKey};

use crate::{
    actions::{dispatch, Action, ActionTarget},
    app::writes::tests::{has, read, scratch, settle, started, tree_at, write, Temp},
    app::Siderita,
    bookmarks, copy,
    dialogs::{confirm_key, Dialog},
    marks, navigation, settings,
    window::{
        side::{self, Section, SideRow, Volume},
        views::{self, Entry, EntryKind},
        Location, Renaming,
    },
};

const WIDE: (f32, f32) = (1400.0, 900.0);

fn delete(app: &mut Siderita, shift: bool) {
    let ev = UiEvent::Key(
        views::list_key(),
        ListKey::Delete,
        KeyMods { shift, ctrl: false },
    );
    app.handle(&ev, std::time::Instant::now());
}

/// A window on `temp/dest` holding `a.txt`, selected.
fn with_a(temp: &Temp) -> (Siderita, std::time::Instant, PathBuf) {
    let a = temp.dir.join("dest/a.txt");
    write(&a, "a");
    let (mut app, now) = started(temp);
    assert!(app.window_mut().select_only(&a));
    (app, now, a)
}

#[test]
fn ctrl_c_and_ctrl_x_fill_the_clipboard_and_ctrl_v_pastes() {
    let temp = scratch("keys-clip");
    let (mut app, now, a) = with_a(&temp);
    app.shortcut_pressed(navigation::COPY, now);
    assert_eq!(app.clipboard_mut().paths(), std::slice::from_ref(&a));
    assert!(!app.clipboard_mut().is_cut());
    app.shortcut_pressed(navigation::CUT, now);
    assert!(app.clipboard_mut().is_cut());
    assert!(app.window().cut.contains(&a), "a cut entry is ghosted");

    let b = temp.dir.join("src/b.txt");
    write(&b, "b");
    app.clipboard_mut().set(vec![b.clone()], false);
    app.shortcut_pressed(navigation::PASTE, now);
    settle(&mut app, now);
    assert_eq!(read(&temp.dir.join("dest/b.txt")), "b");
    assert!(b.exists(), "a copy leaves its source");
}

#[test]
fn ctrl_z_undoes_a_cut_paste() {
    let temp = scratch("keys-undo");
    let (mut app, now) = started(&temp);
    let b = temp.dir.join("src/b.txt");
    write(&b, "b");
    app.clipboard_mut().set(vec![b.clone()], true);
    app.shortcut_pressed(navigation::PASTE, now);
    settle(&mut app, now);
    assert!(!b.exists());
    assert_eq!(app.undo_label(), Some(copy::UNDO_MOVE));
    app.shortcut_pressed(navigation::UNDO, now);
    settle(&mut app, now);
    assert_eq!(read(&b), "b", "undo puts it back");
    assert!(!temp.dir.join("dest/b.txt").exists());
}

#[test]
fn supr_trashes_the_selection_and_shift_supr_in_the_trash_asks_first(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("keys-supr");
    let (mut app, now, a) = with_a(&temp);
    delete(&mut app, true);
    assert!(a.exists(), "Shift+Supr outside the Trash does nothing");
    delete(&mut app, false);
    settle(&mut app, now);
    let trashed = temp.dir.join("xdg/Trash/files/a.txt");
    assert!(!a.exists());
    assert_eq!(read(&trashed), "a");

    let window = app.window_mut();
    window.location = Location::Trash;
    window.entries = vec![Entry::new(trashed.clone(), EntryKind::File)];
    assert!(window.select_only(&trashed));
    delete(&mut app, false);
    assert!(app.dialog_mut().is_none(), "Supr in the Trash does nothing");
    delete(&mut app, true);
    let answer = match app.dialog_mut() {
        Some(Dialog::Purge(d)) => d.press(confirm_key()),
        other => return Err(format!("the purge is asked, not {other:?}").into()),
    };
    assert!(trashed.exists(), "nothing is purged before the answer");
    app.dialog_answered(answer);
    app.perform();
    settle(&mut app, now);
    assert!(!trashed.exists());
    Ok(())
}

#[test]
fn f2_renames_the_entry_in_place_and_escape_cancels() {
    let temp = scratch("keys-f2");
    let (mut app, now, a) = with_a(&temp);
    app.shortcut_pressed(navigation::RENAME, now);
    assert_eq!(app.window().renaming, Some(Renaming::Entry(a.clone())));
    assert!(has(&tree_at(WIDE, app.window()), views::rename_key()));
    app.handle(&UiEvent::Escape, now);
    assert_eq!(app.window().renaming, None);

    app.shortcut_pressed(navigation::RENAME, now);
    app.rename_typed("a.txt");
    settle(&mut app, now);
    assert!(a.exists(), "an unchanged name renames nothing");

    app.shortcut_pressed(navigation::RENAME, now);
    app.rename_typed("c.txt");
    settle(&mut app, now);
    assert!(!a.exists());
    assert_eq!(read(&temp.dir.join("dest/c.txt")), "a");
    assert_eq!(app.undo_label(), Some(copy::UNDO_RENAME));
}

#[test]
fn a_press_outside_the_name_field_is_asked_for_while_it_is_open() {
    let temp = scratch("keys-f2-outside");
    let (mut app, now, _a) = with_a(&temp);
    assert!(!celestina_app::App::dismissable(&app).contains(&views::rename_key()));
    app.shortcut_pressed(navigation::RENAME, now);
    assert!(celestina_app::App::dismissable(&app).contains(&views::rename_key()));
    app.rename_typed("");
    assert!(!celestina_app::App::dismissable(&app).contains(&views::rename_key()));
}

#[test]
fn enter_on_a_non_utf8_name_renames_nothing() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let temp = scratch("keys-latin1");
    let latin1 = temp
        .dir
        .join("dest")
        .join(OsString::from_vec(b"caf\xe9".to_vec()));
    assert!(std::fs::write(&latin1, "x").is_ok());
    let (mut app, now) = started(&temp);
    app.window_mut().renaming = Some(Renaming::Entry(latin1.clone()));
    let seeded = latin1
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    app.rename_typed(&seeded);
    settle(&mut app, now);
    assert!(latin1.exists(), "the field's own text is no rename");
}

/// A window on `temp/dest` writing its marks to `temp/config`.
fn configured(temp: &Temp) -> (Siderita, std::time::Instant, PathBuf) {
    let (mut app, now) = started(temp);
    let dir = temp.dir.join("config");
    app.set_config_dir(dir.clone());
    app.window_mut().side = marks::load_in(&temp.dir.join("dest"), &dir);
    (app, now, dir)
}

fn act(app: &mut Siderita, action: Action, target: ActionTarget) {
    let request = dispatch(&action, &target, app.clipboard_mut());
    app.pending.push(request);
    app.perform();
}

fn stored(dir: &Path) -> settings::Settings {
    settings::load_from(&settings::file_in(dir))
}

fn place_labels(app: &Siderita) -> Vec<String> {
    app.window()
        .side
        .places
        .iter()
        .map(|p| p.label.clone())
        .collect()
}

#[test]
fn a_hidden_place_is_saved_and_all_come_back() {
    let temp = scratch("keys-places");
    let (mut app, now, dir) = configured(&temp);
    let home = ActionTarget {
        index: Some(0),
        ..ActionTarget::default()
    };
    act(&mut app, Action::HidePlace, home);
    settle(&mut app, now);
    assert_eq!(stored(&dir).hidden_places, ["HOME"]);
    assert!(!place_labels(&app).contains(&copy::PLACE_HOME.to_owned()));
    assert_eq!(app.window().side.hidden_places, 1);

    act(&mut app, Action::ShowHiddenPlaces, ActionTarget::default());
    settle(&mut app, now);
    assert!(stored(&dir).hidden_places.is_empty());
    assert_eq!(place_labels(&app)[0], copy::PLACE_HOME);
    assert_eq!(app.window().side.hidden_places, 0);
}

#[test]
fn a_hidden_volume_is_saved_and_shown_again() {
    let temp = scratch("keys-volumes");
    let (mut app, now, dir) = configured(&temp);
    app.window_mut().side.volumes.push(Volume {
        row: SideRow {
            label: "Datos".to_owned(),
            icon: "hard-drive",
            target: Location::Folder(PathBuf::from("/mnt/datos")),
        },
        mounted: true,
        device: "/dev/sdb1".to_owned(),
        system: false,
        can_label: true,
    });
    let datos = ActionTarget {
        device: Some("Datos".to_owned()),
        ..ActionTarget::default()
    };
    act(&mut app, Action::HideVolume, datos);
    settle(&mut app, now);
    assert!(app.window().side.volumes.is_empty());
    assert_eq!(stored(&dir).hidden_devices, ["Datos"]);
    assert_eq!(app.window().side.hidden_devices, 1);

    act(&mut app, Action::ShowHiddenVolumes, ActionTarget::default());
    settle(&mut app, now);
    assert!(stored(&dir).hidden_devices.is_empty());
    assert_eq!(app.window().side.hidden_devices, 0);
}

#[test]
fn a_bookmark_is_renamed_in_its_row() {
    let temp = scratch("keys-bookmark");
    let dir = temp.dir.join("config");
    let saved = bookmarks::save_to(
        &bookmarks::file_in(&dir),
        &[bookmarks::Bookmark {
            name: "src".to_owned(),
            path: crate::pathkey::encode(&temp.dir.join("src")),
        }],
    );
    assert!(saved.is_ok());
    let (mut app, now, dir) = configured(&temp);
    assert!(
        app.rename_focused(Some(side::row_key(Section::Bookmarks, 0))),
        "F2 on a focused bookmark edits it"
    );
    app.handle(&UiEvent::Escape, now);

    let first = ActionTarget {
        index: Some(0),
        ..ActionTarget::default()
    };
    act(&mut app, Action::RenameMark, first);
    assert_eq!(app.window().renaming, Some(Renaming::Bookmark(0)));
    assert!(has(&tree_at(WIDE, app.window()), side::rename_key()));
    app.rename_typed("Proyectos");
    settle(&mut app, now);
    assert_eq!(app.window().renaming, None);
    assert_eq!(app.window().side.bookmarks[0].label, "Proyectos");
    let list = bookmarks::load_from(&bookmarks::file_in(&dir));
    assert_eq!(list[0].name, "Proyectos");
}

#[test]
fn marks_wait_while_no_config_folder_is_set() {
    let temp = scratch("keys-noconfig");
    let (mut app, _) = started(&temp);
    act(&mut app, Action::ShowHiddenPlaces, ActionTarget::default());
    assert_eq!(app.take_pending().len(), 1);
}
