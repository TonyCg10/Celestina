//! The document bar, the empty page, the recents, the drop and the chooser,
//! on the host-free bench; stores live in scratch directories.

use std::{
    path::PathBuf,
    time::{Duration, SystemTime},
};

use calcita_core::{
    recent::{Recent, RecentStore},
    zoom::ZoomMode,
};
use celestina_app::{
    controls::{icon_labels, testing::label_in, testing::texts},
    MenuItemKind,
};
use celestina_paint::{IconKey, Role};
use celestina_ui::{Key, UiEvent, View, ViewKind};

use crate::{
    app::{Calcita, Effect, SHORTCUT_MENU, SHORTCUT_OPEN, SHORTCUT_SHIFT_F10},
    bar::{self, BarState, Control},
    copy, empty,
    open::{self, OpenRequest, OPEN_TAG},
    recents::{recent_key, recent_menu_key, SHOWN},
    tests::surface_view,
};

fn state() -> BarState {
    BarState {
        name: "informe.pdf".to_owned(),
        page: 3,
        pages: 10,
        typed: None,
        page_error: None,
        zoom: ZoomMode::FitWidth,
        scale: 1.0,
        search_open: false,
        outline_open: false,
        dark: false,
        editing: false,
    }
}

fn bar_view(state: &BarState, width: f32) -> View {
    surface_view((width, 400.0), |cx| bar::bar(state, cx))
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn keys(view: &View, out: &mut Vec<Key>) {
    out.push(view.key);
    for child in &view.children {
        keys(child, out);
    }
}

fn words(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

fn icon_of(view: &View) -> Option<(IconKey, Option<Role>)> {
    view.children.iter().find_map(|child| match &child.kind {
        ViewKind::Icon { key, tint, .. } => Some((key.clone(), *tint)),
        _ => None,
    })
}

fn fill_of(view: &View) -> Option<Role> {
    match &view.kind {
        ViewKind::Box { fill, .. } => *fill,
        _ => None,
    }
}

#[test]
fn the_bar_has_the_named_controls_in_order() {
    let view = bar_view(&state(), 900.0);
    let mut all = Vec::new();
    keys(&view, &mut all);
    let named: Vec<Key> = all
        .into_iter()
        .filter(|key| bar::ORDER.iter().any(|c| bar::key(*c) == *key))
        .collect();
    let wanted: Vec<Key> = bar::ORDER.iter().map(|c| bar::key(*c)).collect();
    assert_eq!(named, wanted);
    let found = icon_labels(&view);
    assert!(found.unlabelled.is_empty(), "{:?}", found.unlabelled);
    let label = |c| label_in(&view, bar::key(c));
    assert_eq!(
        label(Control::ZoomOut).as_deref(),
        Some("Alejar \u{b7} Ctrl+-")
    );
    assert_eq!(
        label(Control::ZoomIn).as_deref(),
        Some("Acercar \u{b7} Ctrl++")
    );
    assert_eq!(
        label(Control::Search).as_deref(),
        Some("Buscar \u{b7} Ctrl+F")
    );
    assert_eq!(
        label(Control::Outline).as_deref(),
        Some("\u{cd}ndice \u{b7} F9")
    );
    assert_eq!(
        label(Control::Dark).as_deref(),
        Some("Lectura oscura \u{b7} Ctrl+I")
    );
    assert_eq!(
        label(Control::Edit).as_deref(),
        Some("Editar \u{b7} Ctrl+E")
    );
    assert_eq!(
        label(Control::Open).as_deref(),
        Some("Abrir\u{2026} \u{b7} Ctrl+O")
    );
    assert!(words(&view).contains(&"100 %".to_owned()));
    assert!(words(&view).contains(&"3 / 10".to_owned()));
}

#[test]
fn the_name_and_fit_hide_under_760() {
    for (width, shown) in [(759.0, false), (760.0, true)] {
        let view = bar_view(&state(), width);
        assert_eq!(
            find(&view, bar::key(Control::Name)).is_some(),
            shown,
            "{width}"
        );
        assert_eq!(
            find(&view, bar::key(Control::Fit)).is_some(),
            shown,
            "{width}"
        );
        assert!(find(&view, bar::key(Control::Page)).is_some());
        assert!(find(&view, bar::key(Control::Open)).is_some());
        let found = icon_labels(&view);
        assert!(found.unlabelled.is_empty(), "{:?}", found.unlabelled);
    }
}

#[test]
fn the_page_field_takes_the_grammar() {
    assert_eq!(bar::go_to("12", 3, 20), Ok(12));
    assert_eq!(bar::go_to("+3", 3, 20), Ok(6));
    assert_eq!(bar::go_to("-2", 3, 20), Ok(1));
    assert_eq!(bar::go_to("inicio", 7, 20), Ok(1));
    assert_eq!(bar::go_to("fin", 7, 20), Ok(20));
    assert!(bar::go_to("21", 3, 20).is_err());
    assert!(bar::go_to("tres", 3, 20).is_err());
    // While typed in, the field is the input that holds the text.
    let typed = BarState {
        typed: Some("+3".to_owned()),
        ..state()
    };
    let typing = bar_view(&typed, 900.0);
    assert!(find(&typing, bar::page_input_key()).is_some());
    assert!(find(&typing, bar::key(Control::Page)).is_none());
    let wrong = BarState {
        typed: Some("tres".to_owned()),
        page_error: bar::go_to("tres", 3, 10).err(),
        ..state()
    };
    let shown = words(&bar_view(&wrong, 900.0));
    assert!(
        shown
            .iter()
            .any(|w| w.contains("n\u{fa}mero de p\u{e1}gina")),
        "{shown:?}"
    );
    // The zoom capsule walks the core's ladder and ends where it ends.
    assert_eq!(bar::stepped(1.0, true), ZoomMode::Free(1.1));
    assert_eq!(bar::stepped(1.0, false), ZoomMode::Free(0.9));
    assert_eq!(bar::stepped(4.0, true), ZoomMode::Free(4.0));
    let top = BarState {
        scale: 4.0,
        zoom: ZoomMode::Free(4.0),
        ..state()
    };
    let view = bar_view(&top, 900.0);
    assert_eq!(
        find(&view, bar::key(Control::ZoomIn)).map(|b| b.interactive),
        Some(false)
    );
    assert_eq!(
        find(&view, bar::key(Control::ZoomOut)).map(|b| b.interactive),
        Some(true)
    );
}

#[test]
fn toggles_follow_their_state() {
    let off = bar_view(&state(), 900.0);
    for control in [
        Control::Search,
        Control::Outline,
        Control::Dark,
        Control::Edit,
    ] {
        let plate = find(&off, bar::plate_key(control)).and_then(fill_of);
        assert_eq!(plate, None, "{control:?}");
        let button = find(&off, bar::key(control)).and_then(icon_of);
        assert_eq!(
            button.map(|(_, tint)| tint),
            Some(Some(Role::TextHi)),
            "{control:?}"
        );
    }
    let on = BarState {
        search_open: true,
        outline_open: true,
        dark: true,
        editing: true,
        ..state()
    };
    let view = bar_view(&on, 900.0);
    for control in [
        Control::Search,
        Control::Outline,
        Control::Dark,
        Control::Edit,
    ] {
        let plate = find(&view, bar::plate_key(control)).and_then(fill_of);
        assert_eq!(plate, Some(Role::SelectedWash), "{control:?}");
        let button = find(&view, bar::key(control)).and_then(icon_of);
        assert_eq!(
            button.and_then(|(_, tint)| tint),
            Some(Role::AccentLink),
            "{control:?}"
        );
    }
    // The reading toggle names its next state, and is off while editing.
    assert_eq!(
        label_in(&view, bar::key(Control::Dark)).as_deref(),
        Some("Lectura clara \u{b7} no disponible al editar \u{b7} Ctrl+I")
    );
    assert_eq!(
        find(&view, bar::key(Control::Dark)).map(|b| b.interactive),
        Some(false)
    );
    assert_eq!(
        find(&off, bar::key(Control::Dark)).map(|b| b.interactive),
        Some(true)
    );
    assert_eq!(
        find(&view, bar::key(Control::Edit)).map(|b| b.interactive),
        Some(true)
    );
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("calcita-{}-{tag}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// An app whose store, in `dir`, holds `count` recents named `n.pdf`, page `n`.
fn app_with(dir: &std::path::Path, count: usize) -> Calcita {
    let mut store = RecentStore::at(dir.join("recent"));
    for n in 1..=count {
        store.touch(Recent {
            path: PathBuf::from(format!("/docs/deep/folder/{n}.pdf")),
            page: n as u32,
            zoom: ZoomMode::FitWidth,
            opened_at: SystemTime::UNIX_EPOCH + Duration::from_secs(n as u64),
            dark: false,
        });
    }
    Calcita::with_recents(Vec::new(), store)
}

fn window(app: &Calcita) -> View {
    surface_view((480.0, 640.0), |cx| celestina_app::App::view(app, cx))
}

#[test]
fn the_empty_page_lists_recents_up_to_six() {
    let dir = scratch("six");
    let app = app_with(&dir, 8);
    let view = window(&app);
    for at in 0..SHOWN {
        assert!(find(&view, recent_key(at)).is_some(), "row {at}");
    }
    assert!(find(&view, recent_key(SHOWN)).is_none());
    let shown = words(&view);
    // Newest first: the last touched is the first row.
    assert!(shown.iter().any(|w| w == "8.pdf"), "{shown:?}");
    assert!(!shown.iter().any(|w| w == "2.pdf"));
    for word in [
        copy::EMPTY_TITLE,
        copy::EMPTY_LEAD,
        copy::RECENTS,
        copy::APP_NAME,
    ] {
        assert!(shown.iter().any(|w| w.eq_ignore_ascii_case(word)), "{word}");
    }
    let row = find(&view, recent_key(0));
    let glyph = row.and_then(icon_of).map(|(key, _)| key);
    assert_eq!(glyph, Some(IconKey::Semantic("file-text")));
    let page_open = find(&view, empty::page_open_key()).and_then(icon_of);
    assert_eq!(
        page_open.map(|(key, _)| key),
        Some(IconKey::Semantic("folder-open"))
    );
    // No recents: no card.
    let bare = window(&Calcita::new(Vec::new()));
    assert!(find(&bare, recent_key(0)).is_none());
    assert!(find(&bare, Key::named("calcita-recents")).is_none());
    let found = icon_labels(&view);
    assert!(found.unlabelled.is_empty(), "{:?}", found.unlabelled);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_recent_opens_at_its_page() {
    let dir = scratch("page");
    let mut app = app_with(&dir, 3);
    // Row 0 is the newest: `3.pdf`, page 3.
    app.react_event(&UiEvent::Click(recent_key(0)));
    app.react_event(&UiEvent::Activate(recent_key(2)));
    assert_eq!(
        app.requests(),
        [
            OpenRequest {
                path: PathBuf::from("/docs/deep/folder/3.pdf"),
                page: Some(3)
            },
            OpenRequest {
                path: PathBuf::from("/docs/deep/folder/1.pdf"),
                page: Some(1)
            },
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_right_click_on_a_row_opens_its_menu() {
    use celestina_app::controls::{ButtonMask, PointerSpec};
    use celestina_ui::{KeyMods, PointerButton, PointerEvent, PointerPhase};

    let dir = scratch("right");
    let mut app = app_with(&dir, 3);
    let view = window(&app);
    let area = find(&view, recent_menu_key(1));
    assert!(
        matches!(area.map(|a| &a.kind), Some(ViewKind::PointerArea(PointerSpec { buttons, .. })) if *buttons == ButtonMask::RIGHT),
        "{area:?}"
    );
    assert!(area.and_then(|a| find(a, recent_key(1))).is_some());
    let release = |button| {
        UiEvent::Pointer(
            recent_menu_key(1),
            PointerEvent {
                phase: PointerPhase::Release,
                pos: (4.0, 4.0),
                button: Some(button),
                mods: KeyMods::default(),
                clicks: 1,
            },
        )
    };
    assert!(app.react_event(&release(PointerButton::Left)).is_empty());
    let effects = app.react_event(&release(PointerButton::Right));
    let [Effect::OpenMenu { anchor, items }] = effects.as_slice() else {
        unreachable!("{effects:?}");
    };
    assert_eq!(*anchor, recent_key(1));
    assert_eq!(items[0].label, "Quitar de recientes");
    assert_eq!(app.react_menu_picked(0), vec![Effect::Redraw]);
    assert_eq!(app.recents().shown().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_row_menu_forgets_a_recent() {
    let dir = scratch("forget");
    let mut app = app_with(&dir, 3);
    // Nothing focused, or a focus off the rows: no menu.
    assert!(app.react_shortcut(SHORTCUT_MENU, None).is_empty());
    assert!(app
        .react_shortcut(SHORTCUT_SHIFT_F10, Some(empty::open_key()))
        .is_empty());
    for id in [SHORTCUT_MENU, SHORTCUT_SHIFT_F10] {
        let effects = app.react_shortcut(id, Some(recent_key(1)));
        let [Effect::OpenMenu { anchor, items }] = effects.as_slice() else {
            unreachable!("{effects:?}");
        };
        assert_eq!(*anchor, recent_key(1));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "Quitar de recientes");
        assert_eq!(items[0].kind, MenuItemKind::Action);
    }
    assert_eq!(app.react_menu_picked(0), vec![Effect::Redraw]);
    let kept: Vec<_> = app
        .recents()
        .shown()
        .iter()
        .map(|r| r.path.clone())
        .collect();
    assert_eq!(
        kept,
        [
            PathBuf::from("/docs/deep/folder/3.pdf"),
            PathBuf::from("/docs/deep/folder/1.pdf")
        ]
    );
    // The store file was written without the forgotten one.
    let saved = RecentStore::load_from(dir.join("recent")).map(|s| s.entries().len());
    assert_eq!(saved.ok(), Some(2));
    // A pick with no menu open does nothing.
    assert!(app.react_menu_picked(0).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_dropped_pdf_opens_and_a_non_pdf_gives_the_notice() {
    let mut app = Calcita::new(Vec::new());
    let page = empty::page_key();
    assert!(celestina_app::App::accepts_drop(&app, page));
    app.react_event(&UiEvent::DropHover { key: Some(page) });
    let shown = words(&window(&app));
    assert!(shown.contains(&copy::DROP_TO_OPEN.to_owned()), "{shown:?}");
    assert!(find(&window(&app), open::hover_key()).is_some());
    let effects = app.react_event(&UiEvent::Dropped {
        key: page,
        bytes: b"# note\r\nfile:///tmp/a%20b.PDF\r\n".to_vec(),
    });
    assert!(find(&window(&app), open::hover_key()).is_none());
    assert_eq!(app.requested(), [PathBuf::from("/tmp/a b.PDF")]);
    assert!(!effects.iter().any(|e| matches!(e, Effect::Notice(_))));
    let effects = app.react_event(&UiEvent::Dropped {
        key: page,
        bytes: b"file:///tmp/notes.txt\r\nhttps://example.org/x.pdf\r\n".to_vec(),
    });
    assert!(effects.contains(&Effect::Notice(
        "Calcita solo abre documentos PDF.".to_owned()
    )));
    assert_eq!(app.requested().len(), 1);
}

#[test]
fn the_chooser_filters_pdf() {
    assert_eq!(
        open::pdf_filter(),
        ("Documentos PDF (*.pdf *.PDF)", ["*.pdf", "*.PDF"])
    );
    let filter = open::pdf_file_filter();
    assert_eq!(filter.name, "Documentos PDF (*.pdf *.PDF)");
    assert_eq!(filter.globs, ["*.pdf", "*.PDF"]);
    assert!(open::is_pdf(std::path::Path::new("/a/b.pdf")));
    assert!(open::is_pdf(std::path::Path::new("/a/b.PDF")));
    assert!(!open::is_pdf(std::path::Path::new("/a/b.pdf.txt")));
    assert!(!open::is_pdf(std::path::Path::new("/a/pdf")));
    let mut app = Calcita::new(Vec::new());
    assert_eq!(
        app.react_event(&UiEvent::Click(empty::page_open_key())),
        vec![Effect::ChooseOpen]
    );
    assert_eq!(
        app.react_event(&UiEvent::Click(empty::open_key())),
        vec![Effect::ChooseOpen]
    );
    assert_eq!(
        app.react_shortcut(SHORTCUT_OPEN, None),
        vec![Effect::ChooseOpen]
    );
    let effects = app.react_chosen(OPEN_TAG, vec!["/a/x.pdf".into(), "/a/y.odt".into()]);
    assert_eq!(app.requested(), [PathBuf::from("/a/x.pdf")]);
    assert!(effects.contains(&Effect::Notice(copy::ONLY_PDF.to_owned())));
}

#[test]
fn a_dismissed_chooser_does_nothing() {
    let mut app = Calcita::new(Vec::new());
    assert!(app.react_chosen(OPEN_TAG, Vec::new()).is_empty());
    assert!(app.requests().is_empty());
    // Another dialog's answer is not ours.
    assert!(app
        .react_chosen(OPEN_TAG + 1, vec!["/a/x.pdf".into()])
        .is_empty());
    assert!(app.requests().is_empty());
}

#[test]
fn open_button_is_not_stretched() {
    use celestina_app::controls::testing::{laid_out, rect_of};
    let size = (900.0, 640.0);
    let app = Calcita::new(Vec::new());
    let tree = laid_out(
        surface_view(size, |cx| celestina_app::App::view(&app, cx)),
        size,
    );
    let block = rect_of(&tree, Key::named("calcita/state"));
    let open = rect_of(&tree, empty::page_open_key());
    assert!(open.w < block.w, "{open:?} {block:?}");
    assert!(words(&window(&app)).contains(&copy::EMPTY_TITLE.to_owned()));
}

#[test]
fn a_recent_row_fills_its_card() {
    use celestina_app::controls::testing::{laid_out, rect_of};
    let dir = scratch("fill");
    let app = app_with(&dir, 3);
    let size = (900.0, 640.0);
    let tree = laid_out(
        surface_view(size, |cx| celestina_app::App::view(&app, cx)),
        size,
    );
    let area = rect_of(&tree, Key::named("calcita-rows"));
    let row = rect_of(&tree, recent_key(0));
    assert!(area.w > 0.0, "{area:?}");
    assert!((row.w - area.w).abs() < 0.5, "{row:?} {area:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bar_title_is_the_document() {
    let view = bar_view(&state(), 900.0);
    assert!(words(&view).contains(&"informe.pdf".to_owned()));
    assert!(!words(&view).contains(&copy::APP_NAME.to_owned()));
    // No document: the brand alone, no title node.
    let bare = window(&Calcita::new(Vec::new()));
    assert!(words(&bare).contains(&copy::APP_NAME.to_owned()));
    let mut all = Vec::new();
    keys(&bare, &mut all);
    assert!(!all.contains(&Key::named("calcita-heading")));
}
