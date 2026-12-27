//! The window's tabs, top bar, new-tab page and closing questions: the view
//! built through the real control surface and laid out with the kit's fixed
//! measure, and the reactions asked directly.

use std::{error::Error, path::PathBuf, time::Instant};

use celestina_app::{
    controls::testing::{laid_out, rect_of, texts},
    App, ControlSurface, SurfaceLook,
};
use celestina_paint::{Role, Theme};
use celestina_ui::{view, Key, Tree, UiEvent, View, ViewKind};

use crate::{
    app::{Effect, Grafita},
    close, keys, start,
    tabs::{close_key, tab_key, tab_node, Strip, Tab},
    topbar::strip_room,
};

type Check = Result<(), Box<dyn Error>>;

pub(crate) const WIDE: (f32, f32) = (900.0, 640.0);

pub(crate) fn surface_view(
    size: (f32, f32),
    build: impl FnOnce(&celestina_app::ViewCx<'_>) -> View,
) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), build)
}

pub(crate) fn window(app: &Grafita, size: (f32, f32)) -> View {
    surface_view(size, |cx| app.view(cx))
}

pub(crate) fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn found(view: &View, key: Key) -> Result<&View, String> {
    find(view, key).ok_or_else(|| format!("no node keyed {key:?}"))
}

pub(crate) fn words(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

/// How far the bar's ends sit from the window's edge in the default theme.
fn bar_inset() -> f32 {
    celestina_app_kit::size::corner_inset(Theme::dark().metrics.radius.window)
}

fn files(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

fn named(name: &str) -> Key {
    Key::named(name)
}

fn order(app: &Grafita) -> Vec<String> {
    app.tabs().iter().map(Tab::title).collect()
}

#[test]
fn the_top_bar_holds_tabs_then_actions() -> Check {
    let app = Grafita::new(files(&["/tmp/a.txt", "/tmp/b.txt"]));
    let view = window(&app, WIDE);
    let bar = found(&view, named("grafita-topbar"))?;
    let keys_in_order: Vec<Key> = bar.children.iter().map(|child| child.key).collect();
    assert_eq!(
        keys_in_order,
        [
            "grafita-tabs",
            "grafita-new-tab",
            "grafita-divider",
            "grafita-undo",
            "grafita-redo",
            "grafita-find",
            "grafita-save",
        ]
        .map(named)
    );
    let tree = laid_out(view.clone(), WIDE);
    let strip = rect_of(&tree, named("grafita-tabs"));
    assert_eq!(
        (strip.x, strip.h),
        (bar_inset(), Theme::dark().control.capsule_height)
    );
    assert_eq!(rect_of(&tree, named("grafita-topbar")).h, 48.0);
    assert_eq!(rect_of(&tree, named("grafita-divider")).h, 18.0);
    assert_eq!(rect_of(&tree, named("grafita-divider")).w, 1.0);
    assert!(rect_of(&tree, named("grafita-new-tab")).x >= strip.x + strip.w);
    let label = |name: &str| found(&view, named(name)).map(|n| n.label.clone());
    let text = |name: &str| label(name).map(|l| l.map(|l| l.as_str().to_owned()));
    assert_eq!(
        text("grafita-new-tab")?.as_deref(),
        Some("Pesta\u{f1}a nueva \u{b7} Ctrl+T")
    );
    assert_eq!(
        text("grafita-undo")?.as_deref(),
        Some("Deshacer \u{b7} Ctrl+Z")
    );
    assert_eq!(
        text("grafita-redo")?.as_deref(),
        Some("Rehacer \u{b7} Ctrl+Shift+Z")
    );
    assert_eq!(
        text("grafita-find")?.as_deref(),
        Some("Buscar \u{b7} Ctrl+F")
    );
    assert_eq!(
        text("grafita-save")?.as_deref(),
        Some("Guardar \u{b7} Ctrl+S")
    );
    Ok(())
}

#[test]
fn a_dirty_tab_shows_a_dot_and_x_on_hover() -> Check {
    let mut tab = Tab::new(1, Some("/tmp/a.txt".into()));
    tab.dirty = true;
    let at_rest = tab_node(&Theme::dark(), &tab, true, false, 200.0);
    assert!(find(&at_rest, named("dot")).is_some());
    assert!(find(&at_rest, close_key(1)).is_none());
    let hovered = tab_node(&Theme::dark(), &tab, true, true, 200.0);
    assert!(find(&hovered, named("dot")).is_none());
    assert!(found(&hovered, close_key(1))?.interactive);
    // A clean tab: the x on the current one and under the pointer, an empty
    // slot otherwise.
    tab.dirty = false;
    assert!(find(
        &tab_node(&Theme::dark(), &tab, true, false, 200.0),
        close_key(1)
    )
    .is_some());
    assert!(find(
        &tab_node(&Theme::dark(), &tab, false, true, 200.0),
        close_key(1)
    )
    .is_some());
    let idle = tab_node(&Theme::dark(), &tab, false, false, 200.0);
    assert!(find(&idle, close_key(1)).is_none() && find(&idle, named("dot")).is_none());
    assert_eq!(found(&idle, named("slot"))?.children.len(), 0);
    // The tooltip of a tab is its path.
    assert_eq!(
        idle.label
            .as_ref()
            .map(|l| l.as_str().to_owned())
            .as_deref(),
        Some("/tmp/a.txt")
    );
    Ok(())
}

#[test]
fn tabs_shrink_to_72_and_scroll() -> Check {
    assert_eq!(Strip::of(2, 600.0, 4.0).tab_width, 220.0);
    let crowded = Strip::of(20, 700.0, 4.0);
    assert_eq!(crowded.tab_width, 72.0);
    assert!(crowded.content > crowded.viewport && crowded.max_offset() > 0.0);

    let names: Vec<String> = (0..12).map(|i| format!("/tmp/f{i}.txt")).collect();
    let mut app = Grafita::new(names.iter().map(PathBuf::from).collect());
    let size = (700.0, 640.0);
    let tree = laid_out(window(&app, size), size);
    let strip = rect_of(&tree, named("grafita-tabs"));
    assert_eq!(
        strip.w,
        strip_room(
            700.0,
            bar_inset(),
            8.0,
            Theme::dark().control.capsule_height
        )
    );
    assert_eq!(rect_of(&tree, tab_key(1)).w, 72.0);
    // The last tab is active and was brought into view.
    let last = rect_of(&tree, tab_key(12));
    assert!((last.x + last.w - (strip.x + strip.w)).abs() < 0.5);

    // A wheel over a tab scrolls the strip back, and only as far as it goes.
    app.react_event(&UiEvent::Scroll(tab_key(5), 0.0, -100000.0));
    let tree = laid_out(window(&app, size), size);
    assert!((rect_of(&tree, tab_key(1)).x - strip.x).abs() < 0.5);
    app.react_event(&UiEvent::Scroll(tab_key(5), 0.0, 100000.0));
    let tree = laid_out(window(&app, size), size);
    let last = rect_of(&tree, tab_key(12));
    assert!((last.x + last.w - (strip.x + strip.w)).abs() < 0.5);
    Ok(())
}

#[test]
fn drag_reorders_tabs() {
    let mut app = Grafita::new(files(&["/tmp/a.txt", "/tmp/b.txt", "/tmp/c.txt"]));
    assert!(!app.accepts_drop(tab_key(3)));
    let started = app.react_event(&UiEvent::DragStart(tab_key(1)));
    assert!(matches!(
        started.as_slice(),
        [Effect::StartDrag { key, .. }] if *key == tab_key(1)
    ));
    assert!(app.accepts_drop(tab_key(3)));
    app.react_event(&UiEvent::Dropped {
        key: tab_key(3),
        bytes: Vec::new(),
    });
    assert_eq!(order(&app), ["b.txt", "c.txt", "a.txt"]);
    // The active tab is still the one that was active.
    assert_eq!(app.active(), 1);
    assert!(!app.accepts_drop(tab_key(3)));
    // A drag that ends elsewhere changes nothing.
    app.react_event(&UiEvent::DragStart(tab_key(2)));
    app.react_event(&UiEvent::DragEnded {
        key: tab_key(2),
        dropped: false,
    });
    assert!(!app.accepts_drop(tab_key(1)));
    assert_eq!(order(&app), ["b.txt", "c.txt", "a.txt"]);
}

#[test]
fn middle_click_closes_a_tab() {
    let mut app = Grafita::new(files(&["/tmp/a.txt", "/tmp/b.txt"]));
    app.react_event(&UiEvent::MiddleClick(tab_key(1)));
    assert_eq!(order(&app), ["b.txt"]);
    // A dirty one asks first.
    app.set_dirty(2, true);
    app.react_event(&UiEvent::MiddleClick(tab_key(2)));
    assert_eq!(order(&app), ["b.txt"]);
    assert_eq!(app.asking(), Some(2));
    // The last tab left is replaced by the new-tab page.
    app.react_event(&UiEvent::Click(close::discard_key()));
    assert_eq!(order(&app), ["Sin t\u{ed}tulo"]);
    assert!(!app.tabs().iter().any(|tab| tab.document));
}

#[test]
fn ctrl_tab_cycles() {
    let table = keys::shortcuts();
    let has = |id, keysym, shift| {
        table
            .iter()
            .any(|s| s.id == id && s.keysym == keysym && s.ctrl && s.shift == shift && !s.alt)
    };
    assert!(has(keys::NEXT_TAB, 0xff09, false));
    assert!(has(keys::PREVIOUS_TAB, 0xfe20, true));
    let mut app = Grafita::new(files(&["/tmp/a.txt", "/tmp/b.txt", "/tmp/c.txt"]));
    assert_eq!(app.active(), 2);
    app.react_shortcut(keys::NEXT_TAB);
    assert_eq!(app.active(), 0);
    app.react_shortcut(keys::PREVIOUS_TAB);
    assert_eq!(app.active(), 2);
    app.react_shortcut(keys::NEW_TAB);
    assert_eq!((app.tabs().len(), app.active()), (4, 3));
}

/// A folder of the system's temporary files, removed when it goes.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> std::io::Result<Scratch> {
        let dir = std::env::temp_dir().join(format!("grafita-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_new_tab_page_lists_existing_recents() -> Check {
    let scratch = Scratch::new("recents")?;
    let there = scratch.0.join("there.txt");
    std::fs::write(&there, "x")?;
    let gone = scratch.0.join("gone.txt");
    let store = scratch.0.join("recent");
    std::fs::write(&store, format!("{}\n{}\n", gone.display(), there.display()))?;
    let mut app = Grafita::new(Vec::new());
    app.set_recents(grafita_core::recent::list(
        &store,
        &celestina_core::CancellationToken::new(),
    ));
    assert_eq!(app.recents(), std::slice::from_ref(&there));
    let view = window(&app, WIDE);
    let shown = words(&view);
    for expected in [
        "Grafita abre un documento de texto.",
        "Abrir archivo\u{2026}",
        "Documento nuevo",
        "RECIENTES",
        "there.txt",
    ] {
        assert!(
            shown.iter().any(|t| t.eq_ignore_ascii_case(expected)),
            "{expected:?} missing from {shown:?}"
        );
    }
    assert!(!shown.iter().any(|t| t == "gone.txt"));
    assert!(find(&view, start::recent_key(0)).is_some());
    // A click on the row opens the file in this very tab.
    app.react_event(&UiEvent::Click(start::recent_key(0)));
    assert_eq!(app.tabs().len(), 1);
    assert_eq!(app.tabs()[0].path.as_ref(), Some(&there));
    assert!(app.tabs()[0].document);
    Ok(())
}

#[test]
fn no_recents_no_card() {
    let app = Grafita::new(Vec::new());
    let view = window(&app, WIDE);
    assert!(find(&view, named("grafita-start-card")).is_none());
    assert!(!words(&view)
        .iter()
        .any(|t| t.eq_ignore_ascii_case("recientes")));
    // A refused file shows its words under the verbs.
    let mut refused = Grafita::new(Vec::new());
    refused.set_refusal(Some("x no es texto".to_owned()));
    let view = window(&refused, WIDE);
    assert!(words(&view).contains(&"x no es texto".to_owned()));
}

#[test]
fn closing_a_dirty_tab_asks() -> Check {
    let mut app = Grafita::new(files(&["/tmp/a.txt", "/tmp/b.txt"]));
    app.set_dirty(1, true);
    assert!(
        surface_view(WIDE, |cx| app
            .modal(cx)
            .unwrap_or_else(|| view::col(named("none"))))
        .key == named("none")
    );
    app.react_event(&UiEvent::Click(close_key(1)));
    assert_eq!(app.asking(), Some(1));
    assert_eq!(app.tabs().len(), 2);
    let dialog = surface_view(WIDE, |cx| {
        app.modal(cx).unwrap_or_else(|| view::col(named("none")))
    });
    let shown = words(&dialog);
    for expected in [
        "\u{bf}Guardar los cambios?",
        "\u{ab}a.txt\u{bb} tiene cambios sin guardar.",
        "Cancelar",
        "Descartar",
        "Guardar",
    ] {
        assert!(
            shown.iter().any(|t| t == expected),
            "{expected:?} in {shown:?}"
        );
    }
    // Cancel keeps the tab; the scrim and Escape do the same.
    app.react_event(&UiEvent::Click(close::cancel_key()));
    assert_eq!((app.asking(), app.tabs().len()), (None, 2));
    app.react_event(&UiEvent::Click(close_key(1)));
    app.react_dismissed();
    assert_eq!((app.asking(), app.tabs().len()), (None, 2));
    // Save of a tab with a file saves it, and the tab closes when the save
    // ends.
    app.react_event(&UiEvent::Click(close_key(1)));
    let saving = app.react_event(&UiEvent::Click(close::save_key()));
    assert!(saving.contains(&Effect::Save(1)));
    assert_eq!(app.tabs().len(), 2);
    app.finish_save(1, true);
    assert_eq!(order(&app), ["b.txt"]);
    // Discard closes at once.
    app.set_dirty(2, true);
    app.react_event(&UiEvent::Click(close_key(2)));
    app.react_event(&UiEvent::Click(close::discard_key()));
    assert_eq!(app.asking(), None);
    assert!(!app.tabs().iter().any(|tab| tab.path.is_some()));
    Ok(())
}

#[test]
fn a_dismissed_chooser_stops_the_quit() {
    let mut app = Grafita::new(files(&["/tmp/a.txt"]));
    app.react_shortcut(keys::NEW_TAB);
    app.react_shortcut(keys::NEW_TAB);
    // One tab with a file and two with text and no file.
    app.set_dirty(1, true);
    app.set_dirty(2, true);
    app.set_dirty(3, true);
    let asked = app.react_close_requested();
    assert!(!asked.contains(&Effect::Quit));
    assert_eq!(app.asking(), Some(1));
    // The first is discarded; the second asks for a file.
    app.react_event(&UiEvent::Click(close::discard_key()));
    assert_eq!(app.asking(), Some(2));
    let chooser = app.react_event(&UiEvent::Click(close::save_key()));
    assert!(matches!(
        chooser.as_slice(),
        [Effect::ChooseSave { tab: 2, .. }, Effect::Redraw]
    ));
    // The chooser is dismissed: no quit, no further question, nothing closes.
    let dismissed = app.react_chosen(2, Vec::new());
    assert!(!dismissed.contains(&Effect::Quit));
    assert_eq!((app.asking(), app.tabs().len()), (None, 2));
    // A later quit starts over.
    app.react_close_requested();
    assert_eq!(app.asking(), Some(2));
    app.react_event(&UiEvent::Click(close::save_key()));
    let chosen = app.react_chosen(2, files(&["/tmp/new.txt"]));
    // The session saves to the chosen file and names the tab when it answers.
    assert!(chosen.contains(&Effect::SaveAs(2, PathBuf::from("/tmp/new.txt"))));
    // Saving to the chosen file is the save: none is asked for again.
    assert!(!chosen
        .iter()
        .any(|effect| matches!(effect, Effect::Save(_))));
    // The save ends: the tab closes and the next dirty one is asked about.
    app.finish_save(2, true);
    assert_eq!(app.asking(), Some(3));
    app.react_event(&UiEvent::Click(close::discard_key()));
    assert_eq!(app.asking(), None);
}

#[test]
fn quitting_with_nothing_unsaved_quits() {
    let mut app = Grafita::new(files(&["/tmp/a.txt"]));
    assert!(app.react_close_requested().contains(&Effect::Quit));
    app.set_dirty(1, true);
    let ask = app.react_close_requested();
    assert!(!ask.contains(&Effect::Quit));
    let done = app.react_event(&UiEvent::Click(close::discard_key()));
    assert!(done.contains(&Effect::Quit));
}

#[test]
fn save_is_off_when_clean_or_saving() -> Check {
    let mut app = Grafita::new(files(&["/tmp/a.txt"]));
    let save = |app: &Grafita| -> Result<(bool, String, Option<Role>), String> {
        let view = window(app, WIDE);
        let node = found(&view, named("grafita-save"))?;
        let label = node.label.as_ref().map(|l| l.as_str().to_owned());
        let tint = match &node.children.first().map(|c| &c.kind) {
            Some(ViewKind::Icon { tint, .. }) => *tint,
            _ => None,
        };
        Ok((node.interactive, label.unwrap_or_default(), tint))
    };
    let (on, label, tint) = save(&app)?;
    assert!(!on && label.starts_with("Guardar") && tint != Some(Role::AccentLink));
    assert!(app.react_shortcut(keys::SAVE).is_empty());
    app.set_dirty(1, true);
    let (on, _, tint) = save(&app)?;
    assert!(on && tint == Some(Role::AccentLink));
    assert_eq!(app.react_shortcut(keys::SAVE), [Effect::Save(1)]);
    app.set_saving(1, true);
    let (on, label, _) = save(&app)?;
    assert!(!on && label.starts_with("Guardando\u{2026}"));
    assert!(app.react_shortcut(keys::SAVE).is_empty());
    Ok(())
}

#[test]
fn the_page_that_asked_takes_the_opened_file() {
    let mut app = Grafita::new(Vec::new());
    app.react_shortcut(keys::NEW_TAB);
    assert_eq!(app.tabs().len(), 2);
    // The second page is in front when the dialog the first one asked for answers.
    app.react_chosen(crate::app::OPEN_TAG | 1, files(&["/tmp/picked.txt"]));
    let first = app
        .tabs()
        .first()
        .map(|tab| (tab.document, tab.path.clone()));
    assert_eq!(first, Some((true, Some(PathBuf::from("/tmp/picked.txt")))));
    assert_eq!(app.tabs().len(), 2);
}

#[test]
fn the_cards_over_the_text_fade_in() {
    use crate::{banner, drop, find};
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: WIDE,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let surface = ControlSurface::new();
    let banner = surface.build(&look, &tree, Instant::now(), |cx| banner::view(cx, "x"));
    assert!(banner.fades_in);
    let wash = surface.build(&look, &tree, Instant::now(), drop::hover_view);
    assert!(wash.fades_in);
    let line = surface.build(&look, &tree, Instant::now(), |cx| {
        find::line_view(cx, &find::Find::default())
    });
    assert!(line.fades_in);
}

#[test]
fn revealing_a_tab_glides_the_strip_over_180_ms() {
    use std::time::Duration;
    let names: Vec<String> = (0..12).map(|i| format!("/tmp/f{i}.txt")).collect();
    let mut app = Grafita::new(names.iter().map(PathBuf::from).collect());
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (700.0, 640.0),
        text_scale: 1.0,
        reduced_motion: false,
    };
    let surface = ControlSurface::new();
    let size = (700.0, 640.0);
    let left = |view: View| rect_of(&laid_out(view, size), tab_key(1)).x;
    let t0 = Instant::now();
    let first = surface.build(&look, &tree, t0, |cx| app.view(cx));
    app.react_event(&UiEvent::Scroll(tab_key(5), 0.0, -100000.0));
    let started = surface.build(&look, &tree, t0, |cx| app.view(cx));
    let half = surface.build(&look, &tree, t0 + Duration::from_millis(90), |cx| {
        app.view(cx)
    });
    let done = surface.build(&look, &tree, t0 + Duration::from_millis(400), |cx| {
        app.view(cx)
    });
    let (first, started, half, done) = (left(first), left(started), left(half), left(done));
    let home = rect_of(&laid_out(window(&app, size), size), named("grafita-tabs")).x;
    assert!(first < home, "the last tab was brought into view");
    assert_eq!(started, first, "the scroll starts from where the strip was");
    assert!(half > first && half < done, "{first} {half} {done}");
    assert!((done - home).abs() < 0.5, "and lands at the start");
}

#[test]
fn a_new_tab_appears_at_once() {
    use std::time::Duration;
    let mut app = Grafita::new(Vec::new());
    let theme = Theme::dark();
    let mut tree = Tree::new(true, &theme);
    tree.swap_by_fading();
    let look = SurfaceLook {
        theme: &theme,
        size: WIDE,
        text_scale: 1.0,
        reduced_motion: false,
    };
    let surface = ControlSurface::new();
    let t0 = Instant::now();
    let first = surface.build(&look, &tree, t0, |cx| app.view(cx));
    tree.apply(first, t0);
    app.react_event(&UiEvent::Click(Key::named("grafita-new-tab")));
    let Some(id) = app.tabs().last().map(|t| t.id) else {
        unreachable!("a second tab");
    };
    let second = surface.build(&look, &tree, t0, |cx| app.view(cx));
    tree.apply(second, t0);
    let Some(node) = tree.node_by_key(tab_key(id)) else {
        unreachable!("the new tab");
    };
    let shown = tree.effective_opacity(node, t0 + Duration::from_millis(20));
    assert_eq!(
        shown, 1.0,
        "the old tab's x leaves at once, so nothing fades"
    );
}

#[test]
fn welcome_has_title_lead_and_two_actions() {
    let app = Grafita::new(Vec::new());
    let view = window(&app, WIDE);
    let shown = words(&view);
    for expected in ["Sin documento", "Grafita abre un documento de texto."] {
        assert!(
            shown.iter().any(|t| t == expected),
            "{expected:?} in {shown:?}"
        );
    }
    let open = find(&view, start::open_key());
    let new = find(&view, start::new_key());
    assert!(open.is_some() && new.is_some());
    assert!(find(&view, named("grafita-start/state")).is_some());
    assert!(find(&view, named("grafita-start-actions")).is_some());
}

#[test]
fn unsaved_answers_keep_their_meaning() {
    use crate::close::Answer;
    for (key, answer) in [
        (close::cancel_key(), Answer::Cancel),
        (close::discard_key(), Answer::Discard),
        (close::save_key(), Answer::Save),
    ] {
        assert_eq!(Answer::of(key), Some(answer));
    }
    let mut app = Grafita::new(files(&["/tmp/a.txt", "/tmp/b.txt"]));
    assert_eq!(app.modal_focus(), None);
    app.set_dirty(1, true);
    app.set_dirty(2, true);
    app.react_close_requested();
    assert_eq!(app.modal_focus(), Some(close::save_key()));
    let dialog = surface_view(WIDE, |cx| {
        app.modal(cx).unwrap_or_else(|| view::col(named("none")))
    });
    for key in [close::cancel_key(), close::discard_key(), close::save_key()] {
        assert!(find(&dialog, key).is_some(), "{key:?}");
    }
    // The next question opens on Save again.
    let next = app.react_event(&UiEvent::Click(close::discard_key()));
    assert_eq!(app.asking(), Some(2));
    assert!(next.contains(&Effect::Focus(close::save_key())));
}

#[test]
fn the_editor_sits_on_a_plate() {
    let app = Grafita::new(files(&["/tmp/a.txt"]));
    let tree = laid_out(window(&app, WIDE), WIDE);
    let theme = Theme::dark();
    let plate = rect_of(&tree, crate::app::plate_key());
    let editor = rect_of(&tree, crate::tabs::editor_key(1));
    let margin = theme.metrics.window_margin;
    let pad = theme.metrics.plate_padding;
    let end = celestina_app::page::content_end(&theme);
    assert_eq!((plate.x, plate.x + plate.w), (margin, WIDE.0 - end));
    assert!(
        (editor.x - (plate.x + pad)).abs() < 0.5 && editor.y >= plate.y + pad - 0.5,
        "{editor:?} {plate:?}"
    );
    assert!(editor.x + editor.w <= plate.x + plate.w - pad + 0.5);
    // The plate ends above the status line, a margin from the bottom of the page.
    let status = rect_of(&tree, Key::named("grafita-status"));
    assert!(
        plate.y + plate.h + margin <= status.y + 0.5,
        "{plate:?} {status:?}"
    );
}

#[test]
fn a_tab_switch_keeps_the_editor_node() {
    let mut app = Grafita::new(files(&["/tmp/a.txt", "/tmp/b.txt"]));
    let editors = [crate::tabs::editor_key(1), crate::tabs::editor_key(2)];
    let holds = |app: &Grafita| {
        let view = window(app, WIDE);
        let plate = find(&view, crate::app::plate_key()).cloned();
        editors.map(|key| plate.as_ref().is_some_and(|p| find(p, key).is_some()))
    };
    assert_eq!(holds(&app), [true, true]);
    app.react_event(&UiEvent::Click(tab_key(1)));
    assert_eq!(holds(&app), [true, true]);
    app.react_event(&UiEvent::Click(tab_key(2)));
    assert_eq!(holds(&app), [true, true]);
    // The new-tab page hides the plate, with its editors still inside.
    app.react_event(&UiEvent::Click(Key::named("grafita-new-tab")));
    assert_eq!(holds(&app), [true, true]);
}

#[test]
fn strip_room_counts_the_new_buttons() {
    let (inset, gap) = (17.0, 8.0);
    let narrow = strip_room(700.0, inset, gap, 36.0);
    assert_eq!(narrow, 700.0 - 2.0 * inset - 5.0 * 36.0 - 1.0 - 6.0 * gap);
    assert_eq!(strip_room(700.0, inset, gap, 32.0) - narrow, 5.0 * 4.0);
    assert_eq!(strip_room(100.0, inset, gap, 36.0), 0.0);
}
