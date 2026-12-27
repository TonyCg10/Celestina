// language-contract: allow-non-english
// The tests find the Spanish rows of the approved menus by their labels.

//! The context menus through the app: what opens under which node, and what
//! a pick does, on temporary folders and an inline scan.

use std::{
    fs,
    path::PathBuf,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use celestina_app::{Key, MenuItem, UiEvent};

use crate::{
    actions::{MarkOp, Request, WriteOp},
    app::Siderita,
    window::{
        bar, capsule, card,
        menu_target::ContextTarget,
        side::{Section, SideData},
        views::{self, Entry},
        Location,
    },
};

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A started window on a temporary folder holding `a.txt`, `b.txt` and `sub`.
fn started() -> (Siderita, Temp) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("siderita-menus-{}-{nanos}", std::process::id()));
    assert!(fs::create_dir_all(dir.join("sub")).is_ok());
    for name in ["a.txt", "b.txt"] {
        assert!(fs::write(dir.join(name), b"x").is_ok());
    }
    let temp = Temp(dir.clone());
    let now = Instant::now();
    let mut app = Siderita::detached(dir.clone());
    app.start(now);
    app.pump(now);
    app.window_mut().side = SideData::catalogue(&dir);
    let _ = app.take_effects();
    (app, temp)
}

fn opened(app: &mut Siderita) -> Option<(Key, Vec<MenuItem>)> {
    app.take_effects().menu
}

fn items_of(app: &mut Siderita) -> Vec<MenuItem> {
    opened(app).map(|(_, items)| items).unwrap_or_default()
}

fn index_of(items: &[MenuItem], label: &str) -> usize {
    items
        .iter()
        .position(|i| i.label == label)
        .unwrap_or(usize::MAX)
}

#[test]
fn right_click_on_an_entry_opens_its_menu_under_it_and_copy_lights_paste(
) -> Result<(), Box<dyn std::error::Error>> {
    let (mut app, temp) = started();
    let a = temp.0.join("a.txt");
    let key = views::entry_key(&a);
    assert!(app.context(key));
    let Some((anchor, items)) = opened(&mut app) else {
        return Err("no menu opened".into());
    };
    assert_eq!(anchor, key);
    assert_eq!(app.window().selected.iter().collect::<Vec<_>>(), [&a]);
    app.picked(index_of(&items, "Copiar"), Instant::now());
    assert_eq!(app.clipboard_mut().paths(), [a]);

    assert!(app.context(card::card_key()));
    let Some((_, items)) = opened(&mut app) else {
        return Err("no menu opened".into());
    };
    assert!(items[index_of(&items, "Pegar")].enabled);
    app.picked(index_of(&items, "Pegar"), Instant::now());
    assert!(matches!(
        app.take_pending().as_slice(),
        [Request::Write(WriteOp::Paste { cut: false, .. })]
    ));
    Ok(())
}

#[test]
fn right_click_on_the_background_opens_the_folder_menu_and_its_picks_act(
) -> Result<(), Box<dyn std::error::Error>> {
    let (mut app, temp) = started();
    assert!(app.context(card::card_key()));
    let Some((anchor, items)) = opened(&mut app) else {
        return Err("no menu opened".into());
    };
    assert_eq!(anchor, card::card_key());
    assert!(!items[index_of(&items, "Pegar")].enabled);

    app.picked(index_of(&items, "Seleccionar todo"), Instant::now());
    assert_eq!(app.window().selected.len(), 3);
    assert!(app.context(card::card_key()));
    let items = items_of(&mut app);
    app.picked(index_of(&items, "Nueva carpeta"), Instant::now());
    assert_eq!(
        app.take_pending(),
        [Request::Write(WriteOp::NewFolder(temp.0.clone()))]
    );
    // A dim row is not a pick.
    assert!(app.context(card::card_key()));
    let items = items_of(&mut app);
    app.picked(index_of(&items, "Pegar"), Instant::now());
    assert!(app.take_pending().is_empty());
    Ok(())
}

#[test]
fn right_click_on_a_place_opens_its_menu_and_a_tab_follows(
) -> Result<(), Box<dyn std::error::Error>> {
    let (mut app, temp) = started();
    let key = crate::window::side::row_key(Section::Places, 1);
    assert_eq!(
        app.window().context_target(key),
        Some(ContextTarget::Row(Section::Places, 1))
    );
    assert!(app.context(key));
    let Some((anchor, items)) = opened(&mut app) else {
        return Err("no menu opened".into());
    };
    assert_eq!(anchor, key);
    assert_eq!(items[0].label, "Abrir en pestaña nueva");
    assert_eq!(items[1].label, "Ocultar «Escritorio»");
    let tabs = app.window().tabs.len();
    app.picked(0, Instant::now());
    assert_eq!(app.window().tabs.len(), tabs + 1);
    drop(temp);
    Ok(())
}

#[test]
fn right_click_on_a_crumb_offers_bookmark_for_that_folder() -> Result<(), Box<dyn std::error::Error>>
{
    let (mut app, temp) = started();
    let last = bar::crumbs(&app.window().location).len() - 1;
    let key = bar::crumb_key(last);
    assert!(app.context(key));
    let Some((anchor, items)) = opened(&mut app) else {
        return Err("no menu opened".into());
    };
    assert_eq!(anchor, key);
    app.picked(index_of(&items, "Añadir a marcadores"), Instant::now());
    assert_eq!(
        app.take_pending(),
        [Request::Marks(MarkOp::AddBookmark(temp.0.clone()))]
    );
    Ok(())
}

#[test]
fn trash_restore_acts_on_the_selection_when_the_click_is_in_it() {
    let (mut app, temp) = started();
    let (a, b) = (temp.0.join("a.txt"), temp.0.join("b.txt"));
    let window = app.window_mut();
    window.location = Location::Trash;
    window.entries = vec![
        Entry::new(a.clone(), views::EntryKind::File),
        Entry::new(b.clone(), views::EntryKind::File),
    ];
    window.selected = [a.clone(), b.clone()].into_iter().collect();
    assert!(app.context(views::entry_key(&b)));
    let items = items_of(&mut app);
    app.picked(index_of(&items, "Restaurar"), Instant::now());
    assert_eq!(
        app.take_pending(),
        [Request::Write(WriteOp::Restore(vec![a.clone(), b.clone()]))]
    );
    // Clicking an entry outside the selection acts on it alone.
    app.window_mut().selected = [a.clone()].into_iter().collect();
    assert!(app.context(views::entry_key(&b)));
    let items = items_of(&mut app);
    app.picked(index_of(&items, "Borrar permanentemente…"), Instant::now());
    assert_eq!(
        app.take_pending(),
        [Request::Write(WriteOp::Purge(vec![b]))]
    );
}

#[test]
fn a_menu_left_open_does_not_swallow_the_view_menus_pick() -> Result<(), Box<dyn std::error::Error>>
{
    let (mut app, temp) = started();
    assert!(app.context(views::entry_key(&temp.0.join("a.txt"))));
    let _ = opened(&mut app);
    app.handle(&UiEvent::Click(capsule::view_key()), Instant::now());
    let Some((anchor, _)) = opened(&mut app) else {
        return Err("no view menu".into());
    };
    assert_eq!(anchor, capsule::view_key());
    let before = app.window().mode;
    app.picked(3, Instant::now());
    assert_ne!(app.window().mode, before);
    assert!(app.clipboard_mut().paths().is_empty());
    Ok(())
}

#[test]
fn a_node_without_a_menu_opens_none() {
    let (mut app, _temp) = started();
    assert!(!app.context(Key::named("nothing")));
    assert!(opened(&mut app).is_none());
}

fn right_press(key: Key) -> UiEvent {
    use celestina_ui::{KeyMods, PointerButton, PointerEvent, PointerPhase};
    UiEvent::Pointer(
        key,
        PointerEvent {
            phase: PointerPhase::Press,
            pos: (5.0, 5.0),
            button: Some(PointerButton::Right),
            mods: KeyMods::default(),
            clicks: 1,
        },
    )
}

#[test]
fn right_click_opens_the_context_menu() -> Result<(), Box<dyn std::error::Error>> {
    let (mut app, temp) = started();
    let now = Instant::now();
    let a = temp.0.join("a.txt");
    // The row's area names its entry; the list's area names the folder.
    app.handle(&right_press(views::slot_key(&a)), now);
    let (anchor, items) = opened(&mut app).ok_or("the row opens its menu")?;
    assert_eq!(anchor, views::entry_key(&a));
    assert!(!items.is_empty());
    app.handle(&right_press(views::background_key()), now);
    let (anchor, _) = opened(&mut app).ok_or("the list opens the folder's menu")?;
    assert_eq!(anchor, card::card_key());
    Ok(())
}

#[test]
fn a_middle_click_on_a_folder_opens_it_in_a_background_tab() -> std::io::Result<()> {
    let (mut app, temp) = started();
    let dir = temp.0.join("dir");
    std::fs::create_dir_all(&dir)?;
    let window = app.window_mut();
    window.entries = vec![
        Entry::new(dir.clone(), views::EntryKind::Folder),
        Entry::new(temp.0.join("a.txt"), views::EntryKind::File),
    ];
    app.handle(
        &UiEvent::MiddleClick(views::entry_key(&temp.0.join("a.txt"))),
        Instant::now(),
    );
    assert_eq!(app.window_mut().tabs.len(), 1, "a file opens no tab");
    app.handle(
        &UiEvent::MiddleClick(views::entry_key(&dir)),
        Instant::now(),
    );
    let window = app.window_mut();
    assert_eq!(window.tabs.len(), 2);
    assert_eq!(window.active_tab, 0, "the tab opens behind");
    Ok(())
}

#[test]
fn a_middle_click_opens_a_sidebar_folder_behind_and_closes_a_tab() {
    let (mut app, temp) = started();
    let now = Instant::now();
    app.window_mut().side.places = vec![crate::window::side::SideRow {
        label: "sub".into(),
        icon: "folder",
        target: Location::Folder(temp.0.join("sub")),
    }];
    let place = crate::window::side::row_key(crate::window::side::Section::Places, 0);
    app.handle(&UiEvent::MiddleClick(place), now);
    assert_eq!(app.window_mut().tabs.len(), 2);
    assert_eq!(app.window_mut().active_tab, 0, "the tab opens behind");
    let second = crate::window::tabs::tab_key(1);
    app.handle(&UiEvent::MiddleClick(second), now);
    assert_eq!(app.window_mut().tabs.len(), 1);
    app.handle(&UiEvent::MiddleClick(crate::window::tabs::tab_key(0)), now);
    assert_eq!(app.window_mut().tabs.len(), 1, "the last tab stays");
}

#[test]
fn ctrl_a_selects_every_entry_but_leaves_a_text_field_its_own() {
    use celestina_app::App;
    let (mut app, temp) = started();
    let paths = [temp.0.join("a.txt"), temp.0.join("b.txt")];
    app.window_mut().entries = paths
        .iter()
        .map(|p| Entry::new(p.clone(), views::EntryKind::File))
        .collect();
    let id = crate::navigation::SELECT_ALL;
    assert!(app.claims_shortcut(id, None, None, false));
    assert!(
        !app.claims_shortcut(id, None, None, true),
        "a field selects its text"
    );
    app.shortcut_pressed(id, Instant::now());
    let selected = &app.window_mut().selected;
    assert!(paths.iter().all(|p| selected.contains(p)), "{selected:?}");
}
