//! The interface's tests: views laid out through the toolkit's control surface, and the state moves driven directly.

use std::time::Instant;

use berilo_core::{Profile, ProfileId, SidebarMode, Space, SpaceId, Tab, TabId};
use celestina_app::{
    controls::testing::{laid_out, rect_of, texts},
    ControlSurface, Key, MenuItemKind, SurfaceLook, ViewCx,
};
use celestina_app_kit::scroll::WHEEL_STEP;
use celestina_paint::Theme;
use celestina_ui::{PointerButton, PointerEvent, PointerPhase, Tree, View};

use super::*;
use crate::copy;

const SIZE: (f32, f32) = (1248.0, 768.0);
/// The sidebar plate's margin at the normal density.
const PLATE_GAP: f32 = 8.0;

/// The menu `effects` open under a control.
fn dropdown(effects: Vec<Effect>) -> Result<(Key, Vec<MenuItem>), String> {
    match effects.into_iter().next() {
        Some(Effect::Dropdown(anchor, items)) => Ok((anchor, items)),
        other => Err(format!("no menu: {other:?}")),
    }
}

fn labels(items: &[MenuItem]) -> Vec<&str> {
    items.iter().map(|i| i.label.as_str()).collect()
}

/// Where `menu_picked` finds the row `label`, the `n`th of that name.
fn index_of(items: &[MenuItem], label: &str, n: usize) -> usize {
    items
        .iter()
        .flat_map(|i| std::iter::once(i).chain(&i.submenu))
        .enumerate()
        .filter(|(_, i)| i.label == label)
        .nth(n)
        .map_or(usize::MAX, |(at, _)| at)
}

fn profile(spaces: u64) -> Profile {
    let mut p = Profile::new(ProfileId("personal".into()), "Personal");
    p.colour = "#8ee0b4".into();
    for s in 1..=spaces {
        let mut space = Space::new(SpaceId(s), format!("space {s}"));
        space.icon = ICONS_FOR_TESTS[(s as usize - 1) % ICONS_FOR_TESTS.len()].into();
        for t in 0..3u64 {
            space
                .tabs
                .push(Tab::new(TabId(s * 10 + t), "https://a.example/page"));
        }
        p.spaces.push(space);
    }
    p
}

const ICONS_FOR_TESTS: [&str; 4] = ["music", "star", "folder", "film"];

fn build(build: impl FnOnce(&ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: SIZE,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), build)
}

fn window_of(ui: &Ui, profile: &Profile) -> View {
    build(|cx| window::frame(ui, profile, view::col(Key::named("page")).grow(), None, cx))
}

fn window_at(ui: &Ui, p: &Profile, theme: &Theme, size: (f32, f32)) -> View {
    let tree = Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx| {
        window::frame(ui, p, view::col(Key::named("page")).grow(), None, cx)
    })
}

fn texts_of(v: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(v, &mut out);
    out
}

fn has_key(v: &View, key: Key) -> bool {
    v.key == key || v.children.iter().any(|c| has_key(c, key))
}

fn pointer(phase: PointerPhase, pos: (f32, f32), button: Option<PointerButton>) -> PointerEvent {
    PointerEvent {
        phase,
        pos,
        button,
        mods: celestina_ui::KeyMods::default(),
        clicks: 1,
    }
}

#[test]
fn overflow_chip_counts_hidden_spaces() {
    let p = profile(11);
    let mut ui = Ui::new(&p);
    ui.width = 320.0;
    let (visible, hidden) = ui.bottom_row(&p);
    assert_eq!((visible.len(), hidden), (5, 6));
    let view = window_of(&ui, &p);
    assert!(texts_of(&view).contains(&"+6".to_owned()));
    // The active space beyond the first five stays visible, so one fewer hides.
    ui.width = 420.0;
    ui.switch_space(SpaceId(9), &p);
    assert_eq!(ui.bottom_row(&p).1, 5);
    assert!(texts_of(&window_of(&ui, &p)).contains(&"+5".to_owned()));
    // With few spaces there is no chip.
    let few = profile(3);
    assert!(!texts_of(&window_of(&Ui::new(&few), &few))
        .iter()
        .any(|t| t.starts_with('+')));
}

#[test]
fn compact_reveals_on_edge() {
    let p = profile(2);
    let mut ui = Ui::new(&p);
    ui.set_mode(SidebarMode::Compact);
    let overlay = Key::named("compact-overlay");
    assert!(!has_key(&window_of(&ui, &p), overlay));
    assert!(!has_key(&window_of(&ui, &p), k_sidebar()));
    assert!(
        !ui.page_pointer(100.0),
        "away from the edge nothing changes"
    );
    assert!(ui.page_pointer(2.0));
    assert!(has_key(&window_of(&ui, &p), overlay));
    assert!(
        !ui.page_pointer(100.0),
        "inside the sidebar's reach it stays"
    );
    assert!(ui.page_pointer(DEFAULT_WIDTH + 40.0));
    assert!(!ui.compact_open());
    // The full sidebar has no edge to reveal.
    ui.set_mode(SidebarMode::Full);
    assert!(!ui.page_pointer(2.0));
}

#[test]
fn profile_switch_keeps_other_state() {
    let a = profile(3);
    let mut b = Profile::new(ProfileId("trabajo".into()), "Trabajo");
    b.spaces.push(Space::new(SpaceId(1), "work"));
    b.spaces[0]
        .tabs
        .push(Tab::new(TabId(1), "https://b.example/"));
    let mut ui = Ui::new(&a);
    ui.note_active(&a, Some(TabId(21)));
    assert_eq!(ui.space(), SpaceId(2));
    ui.toggle_compact();
    let effects = ui.switch_profile(&a, b.id.clone());
    assert_eq!(effects, vec![Effect::SwitchProfile(b.id.clone())]);
    // B starts fresh: its first space and tab, the full sidebar.
    assert_eq!(ui.adopt_profile(&b), vec![Effect::Show(Some(TabId(1)))]);
    assert_eq!((ui.space(), ui.mode()), (SpaceId(1), SidebarMode::Full));
    ui.note_active(&b, Some(TabId(1)));
    // Back to A: its space, tab and compact mode are as it left them.
    ui.switch_profile(&b, a.id.clone());
    assert_eq!(ui.adopt_profile(&a), vec![Effect::Show(Some(TabId(21)))]);
    assert_eq!((ui.space(), ui.mode()), (SpaceId(2), SidebarMode::Compact));
    // And B's was kept apart.
    assert_eq!(ui.saved.get(&b.id).map(|s| s.tab), Some(Some(TabId(1))));
}

/// BER-7: a profile switched to in place showed the visits and the page icons
/// of the profile left, as if both were one browser.
#[test]
fn profile_switch_leaves_visits_and_icons_behind() {
    use berilo_core::{Bookmarks, History, HistoryEntry};
    let a = profile(3);
    let mut b = Profile::new(ProfileId("trabajo".into()), "Trabajo");
    b.spaces.push(Space::new(SpaceId(1), "work"));
    b.spaces[0]
        .tabs
        .push(Tab::new(TabId(1), "https://b.example/"));
    let mut ui = Ui::new(&a);
    ui.set_library(History::default(), Bookmarks::default());
    ui.note_visit(HistoryEntry::new(100, "https://only-a.example/x", "a"));
    ui.favicons
        .arrived(TabId(1), vec![0; 16 * 16 * 4], (16, 16));
    let mut next = 0;
    let mut upload = |_: &[u8], size| {
        next += 1;
        Some(celestina_app::controls::ImageHandle {
            id: celestina_paint::PixmapId(next),
            size,
        })
    };
    let _ = ui.favicons.upload(|_| true, &mut upload);
    assert!(ui.favicons.of(TabId(1)).is_some());
    let hosts = |ui: &Ui, p: &Profile| ui.sites(p).into_iter().map(|s| s.host).collect::<Vec<_>>();
    assert_eq!(hosts(&ui, &a), vec!["only-a.example".to_owned()]);
    ui.switch_profile(&a, b.id.clone());
    ui.adopt_profile(&b);
    ui.set_library(History::default(), Bookmarks::default());
    assert!(hosts(&ui, &b).is_empty(), "B's home lists A's visits");
    assert!(
        ui.favicons.of(TabId(1)).is_none(),
        "B's tab 1 shows A's icon"
    );
    // A switch that fails keeps the profile on screen with its icons.
    ui.favicons
        .arrived(TabId(1), vec![0; 16 * 16 * 4], (16, 16));
    let _ = ui.favicons.upload(|_| true, &mut upload);
    ui.switch_profile(&b, ProfileId("roto".into()));
    ui.adopt_profile(&b);
    assert!(
        ui.favicons.of(TabId(1)).is_some(),
        "a failed switch dropped the icons"
    );
    // A's visits come back with A.
    ui.switch_profile(&b, a.id.clone());
    ui.adopt_profile(&a);
    assert_eq!(hosts(&ui, &a), vec!["only-a.example".to_owned()]);
}

#[test]
fn deleting_a_space_asks_first() {
    let mut p = profile(2);
    let mut ui = Ui::new(&p);
    let confirm = celestina_app_pieces::confirm_key(space_dialog::PREFIX);
    let cancel = celestina_app_pieces::cancel_key(space_dialog::PREFIX);
    assert_eq!(ui.delete_space(SpaceId(1), &p), vec![Effect::OpenDialog]);
    assert_eq!(
        (ui.dialog_focus(), ui.dialog_initial()),
        (Some(cancel), None)
    );
    let shown = build(|cx| window::modal(&ui, cx).unwrap_or_else(|| view::col(Key::named("none"))));
    assert!(texts_of(&shown).contains(&copy::delete_space_title("space 1")));
    assert!(texts_of(&shown).contains(&copy::delete_space_body(3)));
    assert!(ui.click(cancel, &mut p).is_empty());
    assert!(ui.dialog().is_none());
    // The edit dialog's button asks too.
    ui.open_dialog(space_dialog::SpaceDialog::edit(&p, SpaceId(1)));
    let asked = ui.click(k_dialog_delete(), &mut p);
    assert_eq!(asked, vec![Effect::OpenDialog]);
    assert_eq!(
        ui.click(confirm, &mut p),
        vec![Effect::DeleteSpace(SpaceId(1))]
    );
}

#[test]
fn space_dialog_requires_name() {
    let mut p = profile(2);
    let mut ui = Ui::new(&p);
    assert_eq!(ui.click(k_add_space(), &mut p), vec![Effect::OpenDialog]);
    assert!(ui.dialog().is_some());
    assert_eq!(ui.click(k_dialog_ok(), &mut p), vec![Effect::SubmitDialog]);
    assert!(ui.submit_dialog("   ", &mut p).is_empty());
    assert_eq!(p.spaces.len(), 2);
    assert!(ui.dialog().is_some_and(|d| d.missing_name));
    let shown = build(|cx| window::modal(&ui, cx).unwrap_or_else(|| view::col(Key::named("none"))));
    assert!(texts_of(&shown).contains(&copy::NAME_REQUIRED.to_owned()));
    let effects = ui.submit_dialog("  Viajes ", &mut p);
    assert_eq!(p.spaces.len(), 3);
    assert_eq!(p.spaces[2].name, "Viajes");
    assert!(ui.dialog().is_none());
    assert_eq!(ui.space(), SpaceId(3));
    assert_eq!(effects, vec![Effect::Show(None)]);
    // Editing renames and never creates.
    let effects = ui.click(k_header(), &mut p);
    let items = dropdown(effects).map(|m| m.1).unwrap_or_default();
    // The second row of that name is the one under "Editar espacio".
    let edit = index_of(&items, "space 1", 1);
    assert_eq!(ui.menu_picked(edit, &mut p), vec![Effect::OpenDialog]);
    assert_eq!(
        ui.dialog().map(|d| d.initial.clone()),
        Some("space 1".to_owned())
    );
    ui.submit_dialog("Casa", &mut p);
    assert_eq!((p.spaces.len(), p.spaces[0].name.as_str()), (3, "Casa"));
}

#[test]
fn sidebar_measures_follow_the_spec() {
    let mut p = profile(3);
    p.pinned.push(Tab::new(TabId(1), "https://pin.example/"));
    let mut ui = Ui::new(&p);
    ui.note_active(&p, Some(TabId(11)));
    let tree = laid_out(window_of(&ui, &p), SIZE);
    assert_eq!(rect_of(&tree, k_sidebar()).w, DEFAULT_WIDTH - PLATE_GAP);
    assert_eq!(rect_of(&tree, Key::named("top-row")).h, TOP_ROW);
    assert_eq!(rect_of(&tree, Key::named("address")).h, ADDRESS_HEIGHT);
    assert_eq!(rect_of(&tree, k_tab(TabId(11))).h, TAB_ROW);
    assert_eq!(rect_of(&tree, k_pin(TabId(1))).h, PIN_HEIGHT);
    assert_eq!(rect_of(&tree, k_header()).h, SPACE_HEADER);
    assert_eq!(rect_of(&tree, Key::named("bottom-row")).h, BOTTOM_ROW);
    assert_eq!(rect_of(&tree, k_chip(SpaceId(1))).w, SPACE_CHIP);
    let page = rect_of(&tree, Key::named("page-plate"));
    assert_eq!(page.x, DEFAULT_WIDTH);
    // Nothing is drawn between the sidebar and the page.
    assert!(!has_key(&window_of(&ui, &p), Key::named("profile-line")));
}

#[test]
fn dragging_a_tab_reorders_it() {
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    let key = k_tab(TabId(10));
    ui.pointer(
        key,
        &pointer(PointerPhase::Press, (4.0, 4.0), Some(PointerButton::Left)),
        &mut p,
    );
    ui.pointer(
        key,
        &pointer(
            PointerPhase::Drag,
            (4.0, 4.0 + 2.0 * (TAB_ROW + TAB_GAP)),
            Some(PointerButton::Left),
        ),
        &mut p,
    );
    // The slots keep their order while the row is over another one.
    assert_eq!(ui.shown_tabs(&p), vec![TabId(10), TabId(11), TabId(12)]);
    ui.pointer(
        key,
        &pointer(
            PointerPhase::Release,
            (4.0, 80.0),
            Some(PointerButton::Left),
        ),
        &mut p,
    );
    let order: Vec<u64> = p.spaces[0].tabs.iter().map(|t| t.id.0).collect();
    assert_eq!(order, vec![11, 12, 10]);
}

fn drag(ui: &mut Ui, p: &mut Profile, key: Key, phase: PointerPhase, pos: (f32, f32)) {
    ui.pointer(key, &pointer(phase, pos, Some(PointerButton::Left)), p);
}

#[test]
fn a_dragged_row_follows_the_pointer_and_settles_in_its_slot() {
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    let key = k_tab(TabId(10));
    let float = Key::indexed("drag-float", 10);
    let rect = |ui: &Ui, p: &Profile, key| rect_of(&laid_out(window_of(ui, p), SIZE), key);
    let home = rect(&ui, &p, key);
    drag(&mut ui, &mut p, key, PointerPhase::Press, (4.0, 4.0));
    let pitch = TAB_ROW + TAB_GAP;
    for dy in [10.0, 18.0, 30.0, 51.0] {
        drag(&mut ui, &mut p, key, PointerPhase::Drag, (4.0, 4.0 + dy));
        assert_eq!(rect(&ui, &p, float).y, home.y + dy, "1:1 at {dy}");
        // The slot under the captured pointer stays where it was.
        assert_eq!(rect(&ui, &p, key), home);
        // The next row opens the gap past half a row.
        let next = rect(&ui, &p, Key::indexed("tab-plate", 11));
        let moved = if dy > pitch / 2.0 { 0.0 } else { pitch };
        assert_eq!(next.y, home.y + moved, "at {dy}");
    }
    // Past the end it stays in the last slot.
    drag(&mut ui, &mut p, key, PointerPhase::Drag, (4.0, 900.0));
    assert_eq!(rect(&ui, &p, float).y, home.y + 2.0 * pitch);
    drag(
        &mut ui,
        &mut p,
        key,
        PointerPhase::Drag,
        (4.0, 4.0 + pitch + 3.0),
    );
    drag(&mut ui, &mut p, key, PointerPhase::Release, (4.0, 45.0));
    let order: Vec<u64> = p.spaces[0].tabs.iter().map(|t| t.id.0).collect();
    assert_eq!(order, vec![11, 10, 12]);
    assert_eq!(rect(&ui, &p, key).y, home.y + pitch);
    // Under reduced motion it is in its slot at once.
    assert!(!has_key(&window_of(&ui, &p), float));
}

#[test]
fn the_wheel_steps_through_tabs_and_stops_at_the_ends() {
    let p = profile(1);
    let mut ui = Ui::new(&p);
    ui.note_active(&p, Some(TabId(10)));
    let shown = |id| vec![Effect::Show(Some(TabId(id)))];
    assert!(ui.tab_wheel(-1.0, 0.0, &p).is_empty(), "no wrap at the top");
    assert_eq!(ui.tab_wheel(1.0, 0.0, &p), shown(11));
    assert_eq!(ui.tab_wheel(5.0, 0.0, &p), shown(12));
    assert!(ui.tab_wheel(1.0, 0.0, &p).is_empty(), "no wrap at the end");
    // A touchpad's small steps add up to one.
    assert!(ui.tab_wheel(0.0, -WHEEL_STEP * 0.6, &p).is_empty());
    assert_eq!(ui.tab_wheel(0.0, -WHEEL_STEP * 0.6, &p), shown(11));
}

#[test]
fn a_long_list_scrolls_to_the_shown_tab() {
    let mut p = profile(1);
    p.spaces[0]
        .tabs
        .extend((100..130).map(|i| Tab::new(TabId(i), "https://a.example/")));
    let mut ui = Ui::new(&p);
    ui.note_active(&p, Some(TabId(129)));
    let height = rect_of(&laid_out(window_of(&ui, &p), SIZE), list::k_tab_list()).h;
    assert!(ui.follow_height(&p, height));
    let tree = laid_out(window_of(&ui, &p), SIZE);
    let (view, row) = (
        rect_of(&tree, list::k_tab_list()),
        rect_of(&tree, k_tab(TabId(129))),
    );
    assert!(
        (row.y + row.h - (view.y + view.h)).abs() < 1.0,
        "{row:?} {view:?}"
    );
    ui.note_active(&p, Some(TabId(10)));
    assert!(ui.follow_height(&p, height));
    let tree = laid_out(window_of(&ui, &p), SIZE);
    assert_eq!(rect_of(&tree, k_tab(TabId(10))).y, view.y);
}

/// The icon a tab's row draws: a picture, or the globe.
fn has_picture(ui: &Ui, p: &Profile, tab: TabId) -> bool {
    fn picture(v: &View) -> bool {
        matches!(v.kind, celestina_ui::ViewKind::Picture { .. }) || v.children.iter().any(picture)
    }
    fn node(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| node(c, key))
    }
    node(&window_of(ui, p), k_tab(tab)).is_some_and(picture)
}

#[test]
fn a_sleeping_tab_keeps_its_icon_and_a_cached_host_gives_one() {
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    let mut next = 0;
    let mut upload = |_: &[u8], size| {
        next += 1;
        Some(celestina_app::controls::ImageHandle {
            id: celestina_paint::PixmapId(next),
            size,
        })
    };
    ui.favicons
        .arrived(TabId(10), vec![0; 16 * 16 * 4], (16, 16));
    let _ = ui.favicons.upload(|_| true, &mut upload);
    p.spaces[0].tabs[0].state = berilo_core::TabState::Sleeping;
    let _ = ui.favicons.upload(|_| true, &mut upload);
    assert!(has_picture(&ui, &p, TabId(10)));
    // Another tab of the host has none until the cache holds it.
    assert!(!has_picture(&ui, &p, TabId(11)));
    let changed = ui
        .favicons
        .remember(&p.id, "https://a.example/x", &[0; 16], (2, 2));
    assert_eq!(changed.as_deref(), Some("a.example"));
    let _ = ui.favicons.upload_hosts(&p, &mut upload);
    assert!(has_picture(&ui, &p, TabId(11)));
    // Another profile gets none of it.
    let mut other = profile(1);
    other.id = ProfileId("trabajo".into());
    ui.favicons.clear(&other.id);
    // Tab 10's own icon and the host's go back to the window.
    assert_eq!(ui.favicons.upload(|_| true, &mut upload).len(), 2);
    assert!(ui.favicons.upload_hosts(&other, &mut upload).is_empty());
    assert!(!has_picture(&ui, &other, TabId(11)));
}

#[test]
fn a_click_without_movement_shows_the_tab() {
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    let key = k_tab(TabId(11));
    ui.pointer(
        key,
        &pointer(PointerPhase::Press, (4.0, 4.0), Some(PointerButton::Left)),
        &mut p,
    );
    ui.pointer(
        key,
        &pointer(PointerPhase::Drag, (5.0, 5.0), Some(PointerButton::Left)),
        &mut p,
    );
    let effects = ui.pointer(
        key,
        &pointer(PointerPhase::Release, (5.0, 5.0), Some(PointerButton::Left)),
        &mut p,
    );
    assert_eq!(effects, vec![Effect::Show(Some(TabId(11)))]);
}

#[test]
fn dragging_a_chip_reorders_spaces() {
    let mut p = profile(3);
    let mut ui = Ui::new(&p);
    let key = k_chip(SpaceId(1));
    ui.pointer(
        key,
        &pointer(PointerPhase::Press, (4.0, 4.0), Some(PointerButton::Left)),
        &mut p,
    );
    ui.pointer(
        key,
        &pointer(
            PointerPhase::Drag,
            (4.0 + SPACE_CHIP + CHIP_GAP, 4.0),
            Some(PointerButton::Left),
        ),
        &mut p,
    );
    ui.pointer(
        key,
        &pointer(
            PointerPhase::Release,
            (40.0, 4.0),
            Some(PointerButton::Left),
        ),
        &mut p,
    );
    let order: Vec<u64> = p.spaces.iter().map(|s| s.id.0).collect();
    assert_eq!(order, vec![2, 1, 3]);
}

#[test]
fn tab_menu_lists_its_actions_depth_first() {
    let mut p = profile(3);
    let mut ui = Ui::new(&p);
    let key = k_tab(TabId(10));
    let effects = ui.pointer(
        key,
        &pointer(PointerPhase::Press, (4.0, 4.0), Some(PointerButton::Right)),
        &mut p,
    );
    let menu = effects.into_iter().next();
    assert!(matches!(menu, Some(Effect::Menu(..))));
    let (anchor, items) = match menu {
        Some(Effect::Menu(anchor, items)) => (anchor, items),
        _ => return,
    };
    assert_eq!(anchor, key);
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            copy::MENU_CLOSE,
            copy::MENU_SLEEP,
            copy::MENU_DUPLICATE,
            copy::MENU_MOVE_TO_SPACE,
            copy::MENU_PIN
        ]
    );
    // Two other spaces: indices 4 and 5 are the submenu's, 6 pins.
    assert_eq!(ui.menu.as_ref().map(Vec::len), Some(7));
    assert_eq!(ui.menu_picked(5, &mut p), Vec::new());
    assert_eq!(p.space_of(TabId(10)), Some(SpaceId(3)));
}

#[test]
fn closing_the_active_tab_names_its_neighbour() {
    let p = profile(1);
    let mut ui = Ui::new(&p);
    ui.note_active(&p, Some(TabId(11)));
    assert_eq!(
        ui.close_tab(&p, TabId(11)),
        vec![Effect::Close {
            tab: TabId(11),
            next: Some(TabId(12))
        }]
    );
    ui.note_active(&p, Some(TabId(12)));
    assert_eq!(
        ui.close_tab(&p, TabId(12)),
        vec![Effect::Close {
            tab: TabId(12),
            next: Some(TabId(11))
        }]
    );
}

#[test]
fn shortcuts_round_trip_and_switch_spaces() {
    let mut p = profile(3);
    let mut ui = Ui::new(&p);
    for s in Shortcut::all(&Default::default()) {
        assert!(Shortcut::from_id(s.id).is_some(), "id {}", s.id);
    }
    assert_eq!(Shortcut::all(&Default::default()).len(), 20 + 8 + 18);
    assert_eq!(
        ui.shortcut(Shortcut::Space(2), &mut p),
        vec![Effect::Show(Some(TabId(20)))]
    );
    assert_eq!(ui.space(), SpaceId(2));
    ui.shortcut(Shortcut::SpaceNext, &mut p);
    ui.shortcut(Shortcut::SpaceNext, &mut p);
    assert_eq!(ui.space(), SpaceId(1), "next wraps");
    assert_eq!(
        ui.shortcut(Shortcut::Tab(9), &mut p),
        vec![Effect::Show(Some(TabId(12)))]
    );
    ui.note_active(&p, Some(TabId(12)));
    assert_eq!(
        ui.shortcut(Shortcut::NextTab, &mut p),
        vec![Effect::Show(Some(TabId(10)))]
    );
    let new = ui.shortcut(Shortcut::NewTab, &mut p);
    assert_eq!(
        new,
        vec![
            Effect::Show(Some(TabId(33))),
            Effect::FocusAddress(String::new())
        ]
    );
    assert_eq!(p.space_of(TabId(33)), Some(SpaceId(1)));
}

#[test]
fn a_swipe_steps_the_space_and_sleep_can_be_undone() {
    let p = profile(3);
    let mut ui = Ui::new(&p);
    assert!(ui.scroll(30.0, 2.0, &p).is_empty());
    assert!(!ui.scroll(40.0, 2.0, &p).is_empty());
    assert_eq!(ui.space(), SpaceId(2));
    assert!(
        ui.scroll(5.0, 80.0, &p).is_empty(),
        "a vertical scroll is not a swipe"
    );
    let mut p = p;
    ui.set_slept(vec![TabId(10), TabId(11)]);
    let notice = ui.take_notice();
    assert_eq!(
        notice.as_ref().map(|(n, _)| n.text.clone()),
        Some(copy::slept_notice(2))
    );
    assert_eq!(notice.and_then(|(_, a)| a).map(|a| a.id), Some(UNDO_SLEEP));
    assert_eq!(
        ui.event(&UiEvent::NoticeAction(UNDO_SLEEP), &mut p),
        vec![Effect::Wake(vec![TabId(10), TabId(11)])]
    );
    assert!(ui.slept().is_empty());
}

#[test]
fn the_header_opens_the_shared_list_of_spaces() -> Result<(), String> {
    let mut p = profile(2);
    let mut ui = Ui::new(&p);
    let (anchor, items) = dropdown(ui.click(k_header(), &mut p))?;
    assert_eq!(anchor, k_header());
    assert_eq!(
        labels(&items),
        [
            "space 1",
            "space 2",
            "",
            copy::NEW_SPACE,
            "",
            copy::SPACE_EDIT_ANY
        ]
    );
    assert_eq!(items[0].kind, MenuItemKind::Choice { current: true });
    assert_eq!(items[3].key.as_deref(), Some("Ctrl+Alt+N"));
    assert_eq!(labels(&items[5].submenu), ["space 1", "space 2"]);
    ui.menu_picked(1, &mut p);
    assert_eq!(ui.space(), SpaceId(2));
    // The pointer area's left release opens the same list.
    let release = pointer(PointerPhase::Release, (4.0, 4.0), Some(PointerButton::Left));
    dropdown(ui.pointer(k_header(), &release, &mut p))?;
    Ok(())
}

#[test]
fn a_right_click_on_a_chip_or_the_header_opens_that_space_s_menu() -> Result<(), String> {
    let mut p = profile(2);
    let mut ui = Ui::new(&p);
    let right = pointer(PointerPhase::Press, (4.0, 4.0), Some(PointerButton::Right));
    for (key, space) in [(k_chip(SpaceId(2)), SpaceId(2)), (k_header(), SpaceId(1))] {
        let (anchor, items) = dropdown(ui.pointer(key, &right, &mut p))?;
        assert_eq!(anchor, key);
        assert_eq!(
            labels(&items),
            [
                copy::SPACE_EDIT,
                copy::SPACE_SLEEP,
                "",
                copy::MENU_DELETE_SPACE
            ]
        );
        assert_eq!(items[3].kind, MenuItemKind::Destructive);
        assert_eq!(ui.menu_picked(1, &mut p), vec![Effect::SleepSpace(space)]);
    }
    Ok(())
}

#[test]
fn the_profile_chip_opens_the_shared_menu() -> Result<(), String> {
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    let (anchor, items) = dropdown(ui.click(k_profile(), &mut p))?;
    assert_eq!(anchor, k_profile());
    // One profile: nothing to open in another window.
    assert_eq!(
        labels(&items),
        ["Personal", "", copy::NEW_PROFILE, copy::EDIT_PROFILE]
    );
    assert_eq!(items[0].kind, MenuItemKind::Choice { current: true });
    assert!(items[0].swatch.is_some());
    Ok(())
}

#[test]
fn a_press_on_the_page_closes_the_panel_and_the_suggestions() {
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    assert!(!ui.page_pressed());
    ui.click(k_downloads(), &mut p);
    ui.begin_address(&p);
    assert!(ui.page_pressed());
    assert_eq!(ui.panel(), None);
    assert!(!ui.address.editing);
}

#[test]
fn an_empty_space_says_so() {
    let mut p = profile(1);
    p.spaces[0].tabs.clear();
    let ui = Ui::new(&p);
    let t = texts_of(&window_of(&ui, &p));
    assert!(t.contains(&copy::EMPTY_SPACE.to_owned()));
    // Cut short beside the key and the shield, as the approved preview shows.
    assert!(t.iter().any(|s| s.starts_with("Busca")));
}

mod safety_tests {
    use std::path::PathBuf;

    use berilo_core::permissions::Kind;
    use berilo_engine::{CertError, DialogKind, DownloadId, DownloadState, ViewId};

    use super::*;
    use crate::{
        dark::SiteDark,
        downloads::Row,
        guard::{Sheet, SheetId, SheetKind, ShieldInfo},
        prompts::{PromptId, PromptKind},
        safety::{k_dl_action, SheetButton, SheetChoice},
    };
    use berilo_engine::consent::Notice;

    fn sheet(kind: PromptKind, armed: bool) -> Sheet {
        Sheet {
            id: SheetId::Prompt(PromptId(1)),
            site: "example.org".into(),
            kind: SheetKind::Prompt(kind),
            armed,
        }
    }

    fn alert() -> PromptKind {
        PromptKind::Dialog {
            kind: DialogKind::Alert,
            message: "hola".into(),
            default: String::new(),
        }
    }

    #[test]
    fn sheet_accept_is_not_default() {
        let p = profile(1);
        let mut ui = Ui::new(&p);
        let mut p = p;
        ui.set_sheet(Some(sheet(alert(), true)));
        // Enter and Space activate the focused button: that never accepts.
        for button in [
            SheetButton::Allow,
            SheetButton::AllowAlways,
            SheetButton::Submit,
        ] {
            assert!(
                ui.event(&UiEvent::Activate(button.key()), &mut p)
                    .is_empty(),
                "{button:?}"
            );
        }
        // A click does.
        let id = SheetId::Prompt(PromptId(1));
        assert_eq!(
            ui.event(&UiEvent::Click(SheetButton::Allow.key()), &mut p),
            vec![Effect::Sheet(id, SheetChoice::Allow)]
        );
        // Refusing works from the keyboard, and so does Escape.
        assert_eq!(
            ui.event(&UiEvent::Activate(SheetButton::Deny.key()), &mut p),
            vec![Effect::Sheet(id, SheetChoice::Deny)]
        );
        assert_eq!(
            ui.event(&UiEvent::Escape, &mut p),
            vec![Effect::Sheet(id, SheetChoice::Deny)]
        );
    }

    #[test]
    fn background_dialog_marks_tab() {
        let p = profile(1);
        let mut ui = Ui::new(&p);
        let tab = p.spaces[0].tabs[1].id;
        assert!(!has_key(
            &window_of(&ui, &p),
            Key::indexed("tab-waiting", tab.0)
        ));
        assert!(ui.set_waiting([tab].into()));
        assert!(has_key(
            &window_of(&ui, &p),
            Key::indexed("tab-waiting", tab.0)
        ));
        assert!(!ui.set_waiting([tab].into()));
    }

    #[test]
    fn every_sheet_shows_the_site_and_its_buttons() {
        let p = profile(1);
        let mut ui = Ui::new(&p);
        let kinds = [
            (
                PromptKind::Permission {
                    kinds: vec![Kind::Camera, Kind::Microphone],
                },
                vec![copy::PERM_ONCE, copy::PERM_ALWAYS, copy::PERM_BLOCK],
            ),
            (
                PromptKind::Permission {
                    kinds: vec![Kind::ClipboardRead],
                },
                vec![copy::PERM_ONCE, copy::PERM_ALWAYS, copy::PERM_BLOCK],
            ),
            (
                PromptKind::ExternalProtocol {
                    scheme: "steam".into(),
                    url: "steam://x".into(),
                },
                vec![copy::EXT_OPEN, copy::EXT_DENY],
            ),
            (alert(), vec![copy::DIALOG_OK, "hola"]),
            (
                PromptKind::Dialog {
                    kind: DialogKind::Prompt,
                    message: "Nombre".into(),
                    default: "x".into(),
                },
                vec![copy::DIALOG_OK, copy::DIALOG_CANCEL],
            ),
            (
                PromptKind::BeforeUnload { reload: false },
                vec![copy::LEAVE_STAY, copy::LEAVE_GO],
            ),
            (
                PromptKind::Auth {
                    host: "example.org".into(),
                    realm: "zona".into(),
                    proxy: false,
                },
                vec![copy::AUTH_ENTER, copy::AUTH_PASSWORD],
            ),
            (
                PromptKind::Certificate {
                    url: "https://x.test/".into(),
                    error: CertError::Date,
                    may_continue: true,
                },
                vec![copy::CERT_TITLE, copy::CERT_BACK],
            ),
            (
                PromptKind::Phishing {
                    url: "https://x.test/".into(),
                },
                vec![copy::PHISHING_TITLE, copy::CERT_BACK],
            ),
            (
                PromptKind::Insecure {
                    url: "http://x.test/".into(),
                    may_continue: true,
                },
                vec![copy::INSECURE_TITLE, copy::CERT_BACK, copy::CERT_DETAILS],
            ),
            (
                PromptKind::PopupBlocked {
                    url: "https://x.test/".into(),
                },
                vec![copy::POPUP_BLOCKED, copy::POPUP_OPEN_ONCE],
            ),
            (
                PromptKind::Screen,
                vec![copy::SHARE_CHOOSE, copy::SHARE_DENY],
            ),
        ];
        for (kind, wanted) in kinds {
            ui.set_sheet(Some(sheet(kind.clone(), true)));
            let seen = texts_of(&window_of(&ui, &p));
            for text in wanted {
                assert!(
                    seen.iter().any(|t| t.contains(text)),
                    "{kind:?}: {text} in {seen:?}"
                );
            }
            assert!(
                has_key(&window_of(&ui, &p), crate::safety::k_sheet()),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn details_hide_continue_until_asked() {
        let p = profile(1);
        let mut ui = Ui::new(&p);
        let mut p = p;
        let cert = PromptKind::Certificate {
            url: "https://x.test/".into(),
            error: CertError::Name,
            may_continue: true,
        };
        ui.set_sheet(Some(sheet(cert, true)));
        assert!(!texts_of(&window_of(&ui, &p))
            .iter()
            .any(|t| t == copy::CONTINUE_ANYWAY));
        ui.event(&UiEvent::Click(SheetButton::Details.key()), &mut p);
        assert!(texts_of(&window_of(&ui, &p))
            .iter()
            .any(|t| t == copy::CONTINUE_ANYWAY));
        // A final error has no way through at all.
        let fin = PromptKind::Certificate {
            url: "https://x.test/".into(),
            error: CertError::Final(-1),
            may_continue: false,
        };
        ui.set_sheet(Some(sheet(fin, true)));
        ui.event(&UiEvent::Click(SheetButton::Details.key()), &mut p);
        assert!(!texts_of(&window_of(&ui, &p))
            .iter()
            .any(|t| t == copy::CONTINUE_ANYWAY));
    }

    #[test]
    fn a_refused_plain_page_offers_no_way_through() {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        for may_continue in [true, false] {
            let kind = PromptKind::Insecure {
                url: "http://x.test/".into(),
                may_continue,
            };
            let mut sheet = sheet(kind, true);
            sheet.id = SheetId::Prompt(PromptId(u64::from(may_continue) + 40));
            ui.set_sheet(Some(sheet));
            assert_eq!(
                has_key(&window_of(&ui, &p), SheetButton::Details.key()),
                may_continue
            );
            ui.event(&UiEvent::Click(SheetButton::Details.key()), &mut p);
            let seen = texts_of(&window_of(&ui, &p));
            assert_eq!(
                seen.iter().any(|t| t == copy::CONTINUE_ANYWAY),
                may_continue
            );
            assert!(seen.iter().any(|t| t == copy::CERT_BACK));
        }
    }

    #[test]
    fn a_blocked_listed_site_offers_no_way_through() {
        let p = profile(1);
        let mut ui = Ui::new(&p);
        let kind = PromptKind::PhishingBlocked {
            url: "https://x.test/".into(),
        };
        let sheet = sheet(kind, true);
        assert!(sheet.blocks_page());
        ui.set_sheet(Some(sheet));
        let view = window_of(&ui, &p);
        assert!(!has_key(&view, SheetButton::Details.key()));
        let seen = texts_of(&view);
        assert!(seen.iter().any(|t| t == copy::PHISHING_TITLE));
        assert!(seen.iter().any(|t| t == copy::CERT_BACK));
    }

    /// Off, only the imitated name goes: a name out of its script still
    /// shows as punycode.
    #[test]
    fn the_lookalike_setting_takes_its_chip_away() {
        let mut p = profile(1);
        p.spaces[0].tabs[0].url = "https://paypa1.com/".into();
        p.spaces[0].tabs[1].url = "https://xn--pple-43d.com/".into();
        let mut ui = Ui::new(&p);
        let chip = Key::named("address-chip-looks-like");
        for lookalike in [true, false] {
            ui.set_settings_values(crate::prefs::Settings {
                lookalike,
                ..Default::default()
            });
            ui.note_active(&p, Some(p.spaces[0].tabs[0].id));
            assert_eq!(has_key(&window_of(&ui, &p), chip), lookalike);
            ui.note_active(&p, Some(p.spaces[0].tabs[1].id));
            let seen = texts_of(&window_of(&ui, &p));
            assert!(seen.iter().any(|t| t.contains("xn--pple-43d")), "{seen:?}");
        }
    }

    #[test]
    fn an_unarmed_sheet_still_lays_out_its_buttons() {
        let p = profile(1);
        let mut ui = Ui::new(&p);
        ui.set_sheet(Some(sheet(alert(), false)));
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let rect = rect_of(&tree, SheetButton::Allow.key());
        assert!(rect.w > 0.0);
        let sheet = ui.sheet().cloned();
        assert!(sheet.is_some_and(|s| !s.armed));
    }

    fn shield(site: &str, dark: Option<SiteDark>) -> ShieldInfo {
        ShieldInfo {
            site: site.into(),
            blocking_off: false,
            dark,
            dark_setting: SiteDark::Dark,
        }
    }

    fn cookies(notice: Notice) -> Option<shield::Cookies> {
        Some(shield::Cookies {
            site: "example.org".into(),
            notice,
        })
    }

    const NOTICES: [Notice; 6] = [
        Notice::Rejecting,
        Notice::Rejected,
        Notice::NotChecked,
        Notice::Failed { accepted: true },
        Notice::Failed { accepted: false },
        Notice::PayOrAccept,
    ];

    #[test]
    fn a_blocker_off_in_the_settings_is_said_in_the_shield_card() {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        ui.set_shield(Some(shield("example.org", None)));
        let mut values = ui.settings_values().clone();
        values.blocker = false;
        ui.set_settings_values(values);
        let first = ui.click(crate::address::k_shield(), &mut p);
        assert_eq!(first, vec![Effect::FocusKey(shield::k_dark(0))]);
        let view = window_of(&ui, &p);
        assert!(texts_of(&view).contains(&copy::SHIELD_BLOCKING_OFF.to_owned()));
        assert!(!has_key(&view, shield::k_blocking()));
        // No choice of its own: the setting's row is the checked one.
        let checks = |i| has_key(&view, Key::indexed("shield-dark-check", i));
        assert_eq!([0, 1, 2, 3].map(checks), [true, false, false, false]);
        assert!(!has_key(&view, Key::indexed("shield-dark-gives", 0)));
    }

    #[test]
    fn the_shield_card_asks_the_window() {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        ui.set_shield(Some(shield("example.org", Some(SiteDark::Original))));
        let button = crate::address::k_shield();
        let first = ui.click(button, &mut p);
        assert_eq!(first, vec![Effect::FocusKey(shield::k_blocking())]);
        ui.set_engine_weeks(Some(7));
        let view = window_of(&ui, &p);
        let said = texts_of(&view);
        for words in ["example.org", copy::SHIELD_BLOCKING, &copy::engine_old(7)] {
            assert!(said.iter().any(|t| t == words), "{words}");
        }
        assert!(has_key(&view, Key::indexed("shield-dark-gives", 0)));
        assert!(has_key(&view, Key::indexed("shield-dark-check", 3)));
        let mut picks = |key| ui.click(key, &mut p);
        assert_eq!(picks(shield::k_blocking()), [Effect::BlockingOff(true)]);
        let dimmed = Effect::Dark(Some(SiteDark::Dimmed));
        assert_eq!(picks(shield::k_dark(2)), [dimmed]);
        assert_eq!(picks(shield::k_dark(0)), [Effect::Dark(None)]);
        // Escape gives the keyboard back to the button.
        let back = ui.event(&UiEvent::Escape, &mut p);
        assert_eq!((back, ui.panel()), (vec![Effect::FocusKey(button)], None));
        // The page moved on under the open card: it closes.
        ui.click(button, &mut p);
        ui.set_shield(Some(shield("other.example", None)));
        assert_eq!(ui.panel(), None);
    }

    #[test]
    fn the_shield_card_says_what_came_of_the_notice() {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        ui.set_shield(Some(shield("www.example.org", None)));
        ui.click(crate::address::k_shield(), &mut p);
        let dot = Key::named("shield-dot");
        assert!(!has_key(&window_of(&ui, &p), Key::named("shield-cookies")));
        for (notice, title, offers) in [
            (Notice::Rejecting, copy::COOKIES_REJECTING, [false, false]),
            (Notice::Rejected, copy::COOKIES_REJECTED.0, [false, false]),
            (
                Notice::NotChecked,
                copy::COOKIES_NOT_CHECKED.0,
                [false, true],
            ),
            (
                Notice::Failed { accepted: true },
                copy::COOKIES_ACCEPTED_TEXT,
                [true, true],
            ),
            (
                Notice::Failed { accepted: false },
                copy::COOKIES_REFUSED_TEXT,
                [false, true],
            ),
            (Notice::PayOrAccept, copy::COOKIES_PAY.0, [false, false]),
        ] {
            assert!(ui.set_cookies(cookies(notice)));
            let view = window_of(&ui, &p);
            assert!(texts_of(&view).iter().any(|t| t == title), "{notice:?}");
            let rejected = texts_of(&view)
                .iter()
                .any(|t| t == copy::COOKIES_REJECTED.0);
            assert_eq!(rejected, notice == Notice::Rejected);
            let failed = matches!(notice, Notice::Failed { .. });
            assert_eq!(has_key(&view, dot), failed, "{notice:?}");
            let site = || "example.org".to_owned();
            let buttons = [
                (shield::k_clear(), Effect::ClearSite(site())),
                (shield::k_not_here(), Effect::CookiesByHand(site())),
            ];
            for ((key, effect), offered) in buttons.into_iter().zip(offers) {
                assert_eq!(has_key(&view, key), offered, "{notice:?}");
                // A click that comes after the state changed does nothing.
                let wanted = Vec::from_iter(offered.then_some(effect));
                assert_eq!(ui.click(key, &mut p), wanted, "{notice:?}");
            }
        }
    }

    /// The card fits the smallest window with its longest text.
    #[test]
    fn the_shield_card_fits() {
        use celestina_app::controls::testing::fit::{check_fit, FitFault};
        let mut p = profile(1);
        for notice in [None].into_iter().chain(NOTICES.map(Some)) {
            let mut ui = Ui::new(&p);
            let site = "un-subdominio-muy-largo.de-un-sitio-muy-largo.example.org";
            ui.set_shield(Some(shield(site, Some(SiteDark::Original))));
            ui.set_cookies(notice.and_then(cookies));
            ui.set_engine_weeks(Some(7));
            ui.click(crate::address::k_shield(), &mut p);
            let mut faults = check_fit(
                &|theme, size| window_at(&ui, &p, theme, size),
                (crate::MIN_SIZE.0 as f32, crate::MIN_SIZE.1 as f32),
            );
            // The test's page is blank, so a wide window has nothing beside
            // the card.
            faults.retain(|f| {
                !matches!(f, FitFault::At { fault, .. }
                    if matches!(**fault, FitFault::EmptySide { .. }))
            });
            assert!(faults.is_empty(), "{notice:?}: {faults:#?}");
        }
    }

    #[test]
    fn the_shield_card_hangs_under_its_button() {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        ui.set_shield(Some(shield("example.org", None)));
        ui.click(crate::address::k_shield(), &mut p);
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let button = rect_of(&tree, crate::address::k_shield());
        ui.safety.card.at = Some(button);
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let card = rect_of(&tree, safety::k_panel());
        assert!(card.y >= button.y + button.h, "{card:?} {button:?}");
        assert!(card.x >= 0.0 && card.y + card.h <= SIZE.1, "{card:?}");
    }

    #[test]
    fn the_reading_card_fits_and_hangs_in_the_window() {
        use celestina_app::controls::testing::fit::{check_fit, FitFault};

        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        ui.set_reader(Some(true));
        ui.click(crate::reader::k_look(), &mut p);
        let mut faults = check_fit(
            &|theme, size| window_at(&ui, &p, theme, size),
            (crate::MIN_SIZE.0 as f32, crate::MIN_SIZE.1 as f32),
        );
        // The test's page is blank, so a wide window has nothing beside the
        // card.
        faults.retain(|f| {
            !matches!(f, FitFault::At { fault, .. }
                if matches!(**fault, FitFault::EmptySide { .. }))
        });
        assert!(faults.is_empty(), "{faults:#?}");
        // The article gone, so is the card.
        ui.set_reader(Some(false));
        assert_eq!(ui.panel(), None);
    }

    fn row(
        id: u32,
        state: DownloadState,
        class: Option<berilo_core::download::Class>,
        received: u64,
    ) -> Row {
        Row {
            id: DownloadId(id),
            view: ViewId(1),
            name: format!("f{id}.bin"),
            path: PathBuf::from(format!("/tmp/f{id}.bin")),
            mime: String::new(),
            received,
            total: Some(100),
            state,
            class,
            dangerous: false,
            gesture: true,
        }
    }

    #[test]
    fn downloads_panel_lists_rows_with_their_actions_and_the_button_rings() {
        use berilo_core::download::Class;
        let p = profile(1);
        let mut ui = Ui::new(&p);
        let mut p = p;
        let done = DownloadState::Done(PathBuf::from("/tmp/f2.bin"));
        let rows = vec![
            row(1, DownloadState::Running, None, 40),
            row(2, done.clone(), Some(Class::Executable), 100),
            row(3, done, Some(Class::Document), 100),
        ];
        ui.set_downloads(rows, Some(0.4));
        assert!(has_key(&window_of(&ui, &p), Key::named("downloads-icon")));
        ui.event(&UiEvent::Click(crate::k_downloads()), &mut p);
        let view = window_of(&ui, &p);
        let seen = texts_of(&view);
        assert!(seen.iter().any(|t| t == copy::DL_EXECUTABLE), "{seen:?}");
        // An executable offers its folder only; a document opens too.
        assert!(!has_key(
            &view,
            k_dl_action(DownloadId(2), crate::downloads::Action::Open)
        ));
        assert!(has_key(
            &view,
            k_dl_action(DownloadId(2), crate::downloads::Action::ShowInFolder)
        ));
        assert!(has_key(
            &view,
            k_dl_action(DownloadId(3), crate::downloads::Action::Open)
        ));
        assert_eq!(
            ui.event(
                &UiEvent::Click(k_dl_action(DownloadId(1), crate::downloads::Action::Cancel)),
                &mut p
            ),
            vec![Effect::DownloadAction(
                DownloadId(1),
                crate::downloads::Action::Cancel
            )]
        );
        let mut marked = row(
            4,
            DownloadState::Done(PathBuf::from("/tmp/f4.bin")),
            Some(Class::Document),
            100,
        );
        marked.dangerous = true;
        ui.set_downloads(vec![marked], None);
        let view = window_of(&ui, &p);
        assert!(texts_of(&view).iter().any(|t| t == copy::DL_DANGEROUS));
        assert!(!has_key(
            &view,
            k_dl_action(DownloadId(4), crate::downloads::Action::Open)
        ));
        // Nothing downloads: the plain button.
        ui.set_downloads(Vec::new(), None);
        assert!(!has_key(&window_of(&ui, &p), Key::named("downloads-icon")));
    }

    #[test]
    fn a_page_blocking_sheet_is_told_apart() {
        assert!(sheet(alert(), true).blocks_page());
        assert!(!sheet(
            PromptKind::Permission {
                kinds: vec![Kind::Camera]
            },
            true
        )
        .blocks_page());
    }

    #[test]
    fn a_certificate_exception_turns_the_bar_red() {
        let p = profile(1);
        let mut ui = Ui::new(&p);
        ui.note_active(&p, Some(p.spaces[0].tabs[0].id));
        let plain = texts_of(&window_of(&ui, &p));
        assert!(!plain.iter().any(|t| t == copy::NOT_SECURE));
        assert!(ui.set_cert_exception(true));
        // The chip keeps its name, as words or, when the site needs the room,
        // as its mark.
        assert!(has_key(
            &window_of(&ui, &p),
            Key::named("address-chip-insecure")
        ));
    }
}

fn found(
    browser: berilo_core::import::Browser,
    pinned: usize,
    spaces: usize,
    bookmarks: usize,
) -> import::Found {
    import::Found {
        browser,
        pinned,
        spaces,
        bookmarks,
    }
}

fn import_view(ui: &Ui) -> Option<View> {
    ui.import_card()?;
    Some(build(|cx| {
        window::modal(ui, cx).unwrap_or_else(|| view::col(Key::named("none")))
    }))
}

#[test]
fn import_card_lists_what_was_found() -> Result<(), Box<dyn std::error::Error>> {
    use berilo_core::import::Browser;
    let p = profile(1);
    let mut ui = Ui::new(&p);
    ui.show_import(vec![
        found(Browser::Zen, 3, 2, 40),
        found(Browser::Floorp, 0, 1, 5),
    ]);
    let Some(shown) = import_view(&ui) else {
        return Err("no card".into());
    };
    let texts = texts_of(&shown);
    for want in [
        copy::IMPORT_TITLE,
        copy::IMPORT_LINE,
        copy::IMPORT_ROW_ZEN,
        copy::IMPORT_ROW_FLOORP,
        copy::IMPORT_NOTE,
        "3 fijadas \u{b7} 2 espacios \u{b7} 40 marcadores",
        "0 fijadas \u{b7} 1 espacios \u{b7} 5 marcadores",
    ] {
        assert!(texts.contains(&want.to_owned()), "{want}");
    }
    assert!(has_key(&shown, import::k_import_skip()) && has_key(&shown, import::k_import_go()));
    // One browser: one row.
    let mut ui = Ui::new(&p);
    ui.show_import(vec![found(Browser::Floorp, 1, 1, 1)]);
    let texts = texts_of(&import_view(&ui).unwrap_or_else(|| view::col(Key::named("none"))));
    assert!(texts.contains(&copy::IMPORT_ROW_FLOORP.to_owned()));
    assert!(!texts.contains(&copy::IMPORT_ROW_ZEN.to_owned()));
    // None found: no card.
    let mut ui = Ui::new(&p);
    ui.show_import(Vec::new());
    assert!(ui.import_card().is_none());
    assert!(
        build(|cx| if window::modal(&ui, cx).is_none() {
            view::col(Key::named("x"))
        } else {
            view::col(Key::named("y"))
        })
        .key == Key::named("x")
    );
    Ok(())
}

#[test]
fn import_card_skip_closes_and_go_asks_for_the_browsers() {
    use berilo_core::import::Browser;
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    ui.show_import(vec![found(Browser::Zen, 1, 1, 1)]);
    assert!(ui.click(import::k_import_skip(), &mut p).is_empty());
    assert!(ui.import_card().is_none());
    assert_eq!(p, profile(1), "nothing was imported");
    ui.show_import(vec![
        found(Browser::Zen, 1, 1, 1),
        found(Browser::Floorp, 1, 1, 1),
    ]);
    assert_eq!(
        ui.click(import::k_import_go(), &mut p),
        vec![Effect::ImportRun(vec![Browser::Zen, Browser::Floorp])]
    );
    assert!(ui.import_card().is_none());
    ui.show_import(vec![found(Browser::Zen, 1, 1, 1)]);
    assert!(ui.escape());
    assert!(ui.import_card().is_none());
    assert_eq!(ui.request_import(), vec![Effect::ImportScan]);
}

/// What a browser hands over: one pin and one space with the given pages.
fn browsed(space_urls: &[&str]) -> berilo_core::import::Imported {
    let mut space = Space::new(SpaceId(1), "Zen space");
    for (id, url) in (2..).zip(space_urls) {
        space.tabs.push(Tab::new(TabId(id), *url));
    }
    berilo_core::import::Imported {
        profile: ProfileId("personal".into()),
        spaces: vec![space],
        pinned: vec![Tab::new(TabId(1), "https://pinned.example/")],
        bookmarks: Default::default(),
        next_id: 9,
    }
}

#[test]
fn importing_again_adds_only_the_new_pages() {
    let mut p = profile(2);
    let first = ["https://z.example/", "https://y.example/"];
    assert_eq!(import::merge(&mut p, browsed(&first)), 3);
    let once = p.clone();
    assert_eq!(import::merge(&mut p, browsed(&first)), 0);
    assert_eq!(p, once);
    let more = [
        "https://z.example/",
        "https://pinned.example/",
        "https://new.example/",
    ];
    assert_eq!(import::merge(&mut p, browsed(&more)), 1);
    assert_eq!(p.spaces.len(), once.spaces.len());
    let urls: Vec<&str> = p.spaces[2].tabs.iter().map(|t| t.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            "https://z.example/",
            "https://y.example/",
            "https://new.example/"
        ]
    );
}

#[test]
fn importing_bookmarks_again_repeats_nothing() -> Result<(), Box<dyn std::error::Error>> {
    use berilo_core::{bookmarks::Node, Bookmarks};
    let mark = |url: &str| Node::Bookmark {
        title: url.into(),
        url: url.into(),
    };
    let folder = |title: &str, children: Vec<Node>| Node::Folder {
        title: title.into(),
        children,
    };
    let dir = std::env::temp_dir().join(format!("berilo-reimport-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let tree = |extra: &[&str]| {
        let mut work = vec![mark("https://a.example/")];
        work.extend(extra.iter().map(|u| mark(u)));
        Bookmarks {
            roots: vec![
                folder("Menu", vec![folder("Work", work)]),
                // Firefox allows two folders of one name side by side.
                folder("Twin", vec![mark("https://one.example/")]),
                folder("Twin", vec![mark("https://two.example/")]),
                mark("https://loose.example/"),
            ],
        }
    };
    import::store_bookmarks(&dir, tree(&[]))?;
    let path = dir.join("marcadores.json");
    let once = Bookmarks::load(&path)?;
    assert_eq!(once, tree(&[]));
    import::store_bookmarks(&dir, tree(&[]))?;
    assert_eq!(Bookmarks::load(&path)?, once);
    import::store_bookmarks(&dir, tree(&["https://b.example/"]))?;
    assert_eq!(Bookmarks::load(&path)?, tree(&["https://b.example/"]));
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn a_full_bookmark_file_keeps_what_it_had() -> Result<(), Box<dyn std::error::Error>> {
    use berilo_core::{
        bookmarks::{Node, MAX_NODES},
        Bookmarks,
    };
    let mark = |url: String| Node::Bookmark {
        title: String::new(),
        url,
    };
    let menu = |url: &str| Node::Folder {
        title: "Menu".into(),
        children: vec![mark(url.into())],
    };
    let dir = std::env::temp_dir().join(format!("berilo-full-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut roots = vec![menu("https://a.example/")];
    roots.extend((2..MAX_NODES).map(|n| mark(format!("https://{n}.example/"))));
    let full = Bookmarks { roots };
    import::store_bookmarks(&dir, full.clone())?;
    let more = Bookmarks {
        roots: vec![menu("https://new.example/")],
    };
    import::store_bookmarks(&dir, more)?;
    assert_eq!(Bookmarks::load(&dir.join("marcadores.json"))?, full);
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn imported_spaces_and_pins_get_fresh_ids() {
    let mut p = profile(2);
    let mut pin = Tab::new(TabId(1), "https://pinned.example/");
    pin.split_partner = Some(TabId(2));
    let mut space = Space::new(SpaceId(1), "Zen space");
    space.tabs.push(Tab::new(TabId(2), "https://z.example/"));
    space.tabs.push(Tab::new(TabId(3), "https://y.example/"));
    let imported = berilo_core::import::Imported {
        profile: ProfileId("personal".into()),
        spaces: vec![space],
        pinned: vec![pin],
        bookmarks: Default::default(),
        next_id: 4,
    };
    let added = import::merge(&mut p, imported);
    assert_eq!(added, 3);
    assert_eq!(p.spaces.len(), 3);
    assert_eq!(p.spaces[2].id, SpaceId(3));
    assert_eq!(p.spaces[2].name, "Zen space");
    let ids: Vec<u64> = p
        .pinned
        .iter()
        .chain(p.spaces.iter().flat_map(|s| &s.tabs))
        .map(|t| t.id.0)
        .collect();
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(ids.len(), unique.len(), "ids are unique: {ids:?}");
    assert_eq!(
        p.pinned[0].id,
        TabId(23),
        "numbered after the highest id of the profile"
    );
    assert_eq!(p.pinned[0].split_partner, None);
    assert_eq!(p.pinned[0].state, berilo_core::TabState::Sleeping);
    assert_eq!(p.spaces[0].tabs.len(), 3, "the profile's own tabs stay");
}

#[test]
fn ctrl_with_plus_minus_and_zero_zooms_the_page() {
    use berilo_page::zoom::Step;
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    for (keysym, shift, step) in [
        (0x2b, false, Step::In),
        (0x2b, true, Step::In),
        (0x3d, false, Step::In),
        (0xffab, false, Step::In),
        (0x2d, false, Step::Out),
        (0xffad, false, Step::Out),
        (0x30, false, Step::Reset),
        (0xffb0, false, Step::Reset),
    ] {
        let action = Shortcut::all(&Default::default())
            .iter()
            .find(|s| s.keysym == keysym && s.ctrl && s.shift == shift && !s.alt)
            .and_then(|s| Shortcut::from_id(s.id));
        assert_eq!(
            action.map(|a| ui.shortcut(a, &mut p)),
            Some(vec![Effect::Zoom(step)]),
            "{keysym:x}"
        );
    }
}

#[test]
fn print_has_its_own_shortcut() {
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    assert_eq!(ui.shortcut(Shortcut::Print, &mut p), vec![Effect::Print]);
    assert!(Shortcut::all(&Default::default())
        .iter()
        .any(|s| s.id == Shortcut::Print.id() && s.ctrl && s.keysym == u32::from(b'p')));
    let mut ids: Vec<u16> = Shortcut::all(&Default::default())
        .iter()
        .map(|s| s.id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    // Vault has two key combinations on one id; the zoom's three have eight.
    assert_eq!(ids.len(), Shortcut::all(&Default::default()).len() - 1 - 5);
}

mod settings_page {
    use super::*;
    use crate::prefs::{Dns, Section, Settings, SleepAfter, VaultServer};
    use crate::prefs_ui::{self, Event};
    use settings::{
        AddedLine, InstallShown, OwnShown, PackageRow, PackagesShown, PermLine, UpdateShown,
        VaultOff, VaultSettingsShown,
    };

    fn opened() -> (Ui, Profile) {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        assert_eq!(ui.click(k_settings(), &mut p), vec![Effect::Settings]);
        (ui, p)
    }

    /// BER-3: Ajustes drew as a small card at the plate's corner; it fills
    /// the whole plate.
    #[test]
    fn the_page_fills_the_plate() {
        let (ui, p) = opened();
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let page = rect_of(&tree, Key::named("settings-page"));
        let plate = rect_of(&tree, Key::named("page-frame"));
        assert_eq!((page.w, page.h), (plate.w, plate.h));
        assert!(
            plate.h > SIZE.1 - 3.0 * Theme::dark().spacing.sm,
            "{plate:?}"
        );
    }

    fn shown_texts(ui: &Ui, p: &Profile) -> Vec<String> {
        texts_of(&window_of(ui, p))
    }

    fn goes_to(ui: &mut Ui, p: &mut Profile, section: Section) {
        let at = Section::ALL.iter().position(|s| *s == section).unwrap_or(0);
        let effects = ui.click(prefs_ui::k_tab(at), p);
        // The vault page asks what own password there is as it comes up.
        let asked = section == Section::Vault && effects == [Effect::VaultAskOwn];
        assert!(asked || effects.is_empty(), "{effects:?}");
        assert_eq!(ui.settings_page(), Some(section));
    }

    fn has_all(texts: &[String], wanted: &[&str]) {
        for want in wanted {
            assert!(
                texts.iter().any(|t| t == want),
                "missing {want:?} in {texts:?}"
            );
        }
    }

    fn click(ui: &mut Ui, p: &mut Profile, name: &str) -> Vec<Effect> {
        ui.click(Key::named(name), p)
    }

    fn setting(ui: &mut Ui, p: &mut Profile, id: &str) -> Vec<Effect> {
        ui.click(prefs_ui::k_setting(id), p)
    }

    #[test]
    fn the_packages_of_a_profile_go_off_and_on_again() {
        use crate::prefs::LiveId;
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Packages);
        let id = crate::prefs::ALL
            .iter()
            .find(|s| matches!(s.kind, crate::prefs::Kind::Live(_)))
            .map_or("", |s| s.id);
        for on in [false, true] {
            assert_eq!(
                setting(&mut ui, &mut p, id),
                [Effect::SettingsAsk(Box::new(Event::Live(
                    LiveId::ProfilePackages,
                    on
                )))]
            );
            p.settings.packages_off = !on;
        }
    }

    #[test]
    fn escape_closes_the_sheet_in_front_first() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Tabs);
        ui.settings
            .page
            .open_list(crate::prefs::ActionId::NeverSleep);
        ui.ask_link("https://a.example/".into());
        ui.ask_link("https://b.example/".into());
        let shown = texts_of(&build(|cx| {
            window::modal(&ui, cx).unwrap_or_else(|| view::col(Key::named("none")))
        }));
        has_all(&shown, &["https://a.example/", "https://b.example/"]);
        assert!(ui.escape());
        assert!(ui.link.is_empty() && ui.settings.page.over());
        assert!(ui.escape());
        assert!(!ui.settings.page.over());
    }

    #[test]
    fn a_new_tab_with_the_number_of_a_closed_one_starts_afresh() {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        ui.set_settings_values(crate::prefs::Settings {
            new_tab: crate::prefs::NewTab::Blank,
            ..Default::default()
        });
        ui.open_new_tab(&mut p);
        assert_eq!(ui.plain.len(), 1);
        for space in &mut p.spaces {
            space.tabs.pop();
        }
        ui.set_settings_values(crate::prefs::Settings::default());
        ui.open_new_tab(&mut p);
        assert!(ui.plain.is_empty());
    }

    #[test]
    fn the_sites_with_permissions_are_listed_and_taken_back() {
        use berilo_core::permissions::Kind;

        use crate::prompts::{SiteRow, What};
        let row = |site: &str, what, allowed| SiteRow {
            site: site.into(),
            what,
            allowed,
        };
        let rows = [
            row("https://a.example", What::Kind(Kind::Camera), true),
            row("https://a.example", What::Protocol("mailto".into()), false),
            row("http://b.example", What::Kind(Kind::Notifications), true),
        ];
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Permissions);
        ui.set_permission_sites(&rows);
        has_all(&shown_texts(&ui, &p), &["2 sitios"]);
        assert!(ui.open_permission_sites(&rows).is_empty());
        let sheet = || {
            build(|cx| settings::modal(&ui, cx).unwrap_or_else(|| view::col(Key::named("none"))))
        };
        has_all(
            &texts_of(&sheet()),
            &[
                "a.example",
                "C\u{e1}mara \u{b7} Permitir siempre",
                "Abrir enlaces mailto: \u{b7} Bloquear",
                "http://b.example",
                copy::FORGET_ALL,
            ],
        );
        let asks = |event| vec![Effect::SettingsAsk(Box::new(event))];
        let list = crate::prefs::ActionId::PermissionSites;
        assert_eq!(
            ui.click(prefs_ui::k_remove(1), &mut p),
            asks(Event::ListRemove(list, rows[1].key()))
        );
        assert_eq!(
            ui.click(prefs_ui::k_extra(0), &mut p),
            asks(Event::ListExtra(list, 0))
        );
    }

    #[test]
    fn every_row_has_its_words() {
        assert_eq!(
            crate::prefs::check_words(copy::SETTINGS_SECTIONS, copy::SETTINGS_WORDS),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_gear_opens_general_and_closes_it() {
        let (mut ui, mut p) = opened();
        assert_eq!(ui.settings_page(), Some(Section::General));
        has_all(
            &shown_texts(&ui, &p),
            &["General", "Importar", "Ajustes \u{b7} General", "AL ABRIR"],
        );
        assert!(ui.click(k_settings(), &mut p).is_empty());
        assert_eq!(ui.settings_page(), None);
        assert!(!shown_texts(&ui, &p).contains(&"Ajustes \u{b7} General".to_owned()));
    }

    #[test]
    fn escape_and_choosing_a_tab_close_it() {
        let (mut ui, _) = opened();
        assert!(ui.escape());
        assert_eq!(ui.settings_page(), None);
        let (mut ui, mut p) = opened();
        let effects = ui.shortcut(Shortcut::Tab(1), &mut p);
        assert!(effects.iter().any(|e| matches!(e, Effect::Show(_))));
        assert_eq!(ui.settings_page(), None);
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Import);
    }

    #[test]
    fn the_engine_notice_shows_only_when_old_and_the_default_browser_is_said() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Security);
        assert!(!shown_texts(&ui, &p)
            .iter()
            .any(|t| t.starts_with("Motor sin actualizar")));
        ui.set_engine_weeks(Some(7));
        has_all(
            &shown_texts(&ui, &p),
            &["Motor sin actualizar desde hace 7 semanas"],
        );
        goes_to(&mut ui, &mut p, Section::General);
        assert_eq!(
            setting(&mut ui, &mut p, "default_browser"),
            vec![Effect::DefaultBrowser]
        );
        ui.set_default_browser(Some(true));
        has_all(&shown_texts(&ui, &p), &[copy::SET_IS_DEFAULT]);
        assert!(setting(&mut ui, &mut p, "default_browser").is_empty());
    }

    #[test]
    fn a_chosen_engine_steers_the_address_bar() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Search);
        let menu = setting(&mut ui, &mut p, "engine");
        assert!(matches!(&menu[..], [Effect::Menu(_, items)] if items[1].label == "Google"));
        let effects = ui.menu_picked(1, &mut p);
        assert!(matches!(&effects[..], [Effect::SettingsChanged(s)] if s.engine == "g"));
        assert_eq!(ui.address().search.keyword, "g");
        assert_eq!(
            ui.address().search.template,
            "https://www.google.com/search?q={}"
        );
        let mut values = Settings::default();
        assert!(
            crate::prefs::OwnEngine::new("r", "Red", "https://r.example/?s={}")
                .is_some_and(|e| values.add_engine(e))
        );
        values.engine = "r".into();
        ui.set_settings_values(values);
        assert_eq!(ui.address().search.name, "Red");
        assert_eq!(ui.address().search.own.len(), 1);
    }

    #[test]
    fn a_change_becomes_an_effect() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Tabs);
        assert!(matches!(
            &setting(&mut ui, &mut p, "sleep")[..],
            [Effect::Menu(..)]
        ));
        let effects = ui.menu_picked(4, &mut p);
        assert!(
            matches!(&effects[..], [Effect::SettingsChanged(s)] if s.sleep == SleepAfter::Never)
        );
        goes_to(&mut ui, &mut p, Section::Vault);
        setting(&mut ui, &mut p, "vault_lock");
        let effects = ui.menu_picked(4, &mut p);
        assert!(matches!(
            &effects[..],
            [Effect::SettingsChanged(s)] if s.vault_lock.number() == 60
        ));
    }

    #[test]
    fn keyboard_never_accepts_a_lowered_protection() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Privacy);
        setting(&mut ui, &mut p, "dns");
        assert!(ui.menu_picked(4, &mut p).is_empty());
        assert!(ui
            .event(&UiEvent::Activate(prefs_ui::k_change()), &mut p)
            .is_empty());
        assert_eq!(ui.settings_values().dns, Dns::Cloudflare);
        let effects = ui.click(prefs_ui::k_change(), &mut p);
        assert!(matches!(&effects[..], [Effect::SettingsChanged(s)] if s.dns == Dns::System));
    }

    #[test]
    fn escape_cancels_the_question_before_the_page() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Privacy);
        assert!(setting(&mut ui, &mut p, "preload").is_empty());
        assert!(window_modal(&ui).is_some());
        assert!(ui.event(&UiEvent::Escape, &mut p).is_empty());
        assert!(window_modal(&ui).is_none());
        assert_eq!(ui.settings_page(), Some(Section::Privacy));
        assert!(!ui.settings_values().preload);
    }

    fn window_modal(ui: &Ui) -> Option<()> {
        let mut shown = None;
        build(|cx| {
            shown = window::modal(ui, cx).map(|_| ());
            view::col(Key::named("none"))
        });
        shown
    }

    #[test]
    fn a_button_the_window_does_not_run_yet_asks_for_it() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Data);
        assert_eq!(
            setting(&mut ui, &mut p, "clear_history"),
            vec![Effect::SettingsAsk(Box::new(Event::Action(
                crate::prefs::ActionId::ClearHistory
            )))]
        );
    }

    #[test]
    fn the_address_bar_names_the_page() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Packages);
        assert!(shown_texts(&ui, &p).contains(&"Ajustes \u{b7} Paquetes".to_owned()));
    }

    #[test]
    fn the_never_list_is_counted_and_emptied_only_when_it_holds_a_site() -> Result<(), String> {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Vault);
        let key = prefs_ui::k_setting("vault_never");
        for (sites, says) in [(0, "Ninguno"), (2, "2 sitios")] {
            ui.set_vault_never(sites);
            let view = window_of(&ui, &p);
            let live = find(&view, key).ok_or("no button")?.interactive;
            assert_eq!(live, sites > 0);
            has_all(&shown_texts(&ui, &p), &[says]);
        }
        assert_eq!(
            ui.click(key, &mut p),
            vec![Effect::SettingsAsk(Box::new(prefs_ui::Event::Action(
                crate::prefs::ActionId::VaultNever
            )))]
        );
        Ok(())
    }

    #[test]
    fn the_vault_page_shows_each_state() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Vault);
        has_all(
            &shown_texts(&ui, &p),
            &[
                "BITWARDEN",
                copy::SET_VAULT_EMAIL,
                copy::SET_VAULT_NOTE,
                copy::SET_VAULT_CONNECT,
            ],
        );
        ui.set_vault_settings(Some(VaultSettingsShown::Connected {
            email: "ana@ejemplo.es".into(),
            own: None,
        }));
        has_all(
            &shown_texts(&ui, &p),
            &[
                "Conectada como ana@ejemplo.es",
                "Bloquear tras",
                "15 min",
                copy::SET_VAULT_LOCK_NOW,
                "DESCONECTAR",
                copy::SET_VAULT_DISCONNECT_LINE,
                copy::SET_VAULT_DISCONNECT,
            ],
        );
        for (kind, line) in [
            (VaultOff::Missing, copy::SET_VAULT_OFF_MISSING),
            (VaultOff::Version, copy::SET_VAULT_OFF_VERSION),
            (VaultOff::Config, copy::SET_VAULT_OFF_CONFIG),
            (VaultOff::Server, copy::SET_VAULT_OFF_SERVER),
        ] {
            ui.set_vault_settings(Some(VaultSettingsShown::Off(kind)));
            let texts = shown_texts(&ui, &p);
            has_all(&texts, &[line]);
            assert_eq!(
                texts.contains(&copy::SET_VAULT_RESET.to_owned()),
                kind == VaultOff::Config
            );
        }
        assert_eq!(
            click(&mut ui, &mut p, "settings-vault-reset"),
            vec![Effect::VaultReset]
        );
    }

    #[test]
    fn the_own_password_row_offers_what_can_be_done() {
        use berilo_vault_io::{control::OwnNotice, items::OwnKind, rbw::Failure};

        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Vault);
        let shown = |kind, open| {
            Some(VaultSettingsShown::Connected {
                email: "ana@ejemplo.es".into(),
                own: Some(OwnShown {
                    kind,
                    open,
                    busy: false,
                    notice: None,
                }),
            })
        };
        ui.set_vault_settings(shown(OwnKind::None, true));
        let texts = shown_texts(&ui, &p);
        has_all(
            &texts,
            &[
                "DESBLOQUEO",
                copy::SET_VAULT_OWN,
                copy::SET_VAULT_OWN_CREATE,
                "Pedir la maestra al abrir Berilo",
            ],
        );
        assert!(!texts.contains(&copy::SET_VAULT_OWN_REMOVE.to_owned()));
        assert_eq!(
            click(&mut ui, &mut p, "settings-vault-own-set"),
            vec![Effect::VaultOwnSet]
        );
        ui.set_vault_settings(shown(OwnKind::Disk, false));
        has_all(
            &shown_texts(&ui, &p),
            &[
                copy::SET_VAULT_OWN_CHANGE,
                copy::SET_VAULT_OWN_REMOVE,
                copy::SET_VAULT_OWN_LOCKED,
            ],
        );
        assert!(click(&mut ui, &mut p, "settings-vault-own-set").is_empty());
        assert_eq!(
            click(&mut ui, &mut p, "settings-vault-own-remove"),
            vec![Effect::VaultOwnRemove]
        );
        for (notice, line) in [
            (OwnNotice::Dropped, copy::SET_VAULT_OWN_DROPPED),
            (
                OwnNotice::NotSet(Failure::OwnTooShort),
                copy::vault_own_not_set(Failure::OwnTooShort),
            ),
            (OwnNotice::NotRemoved, copy::SET_VAULT_OWN_NOT_REMOVED),
        ] {
            let mut told = shown(OwnKind::None, true);
            if let Some(VaultSettingsShown::Connected { own: Some(own), .. }) = &mut told {
                own.notice = Some(notice);
            }
            assert!(ui.set_vault_settings(told));
            has_all(&shown_texts(&ui, &p), &[line]);
        }
    }

    #[test]
    fn disconnect_needs_two_clicks() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Vault);
        ui.set_vault_settings(Some(VaultSettingsShown::Connected {
            email: "ana@ejemplo.es".into(),
            own: None,
        }));
        assert!(click(&mut ui, &mut p, "settings-vault-disconnect").is_empty());
        assert!(shown_texts(&ui, &p).contains(&copy::SET_VAULT_DISCONNECT_CONFIRM.to_owned()));
        assert_eq!(
            click(&mut ui, &mut p, "settings-vault-disconnect"),
            vec![Effect::VaultDisconnect]
        );
        assert!(!shown_texts(&ui, &p).contains(&copy::SET_VAULT_DISCONNECT_CONFIRM.to_owned()));
        // Leaving the page or the connection drops the pending confirm.
        assert!(click(&mut ui, &mut p, "settings-vault-disconnect").is_empty());
        goes_to(&mut ui, &mut p, Section::General);
        goes_to(&mut ui, &mut p, Section::Vault);
        assert!(
            click(&mut ui, &mut p, "settings-vault-disconnect").is_empty(),
            "the first click asks again"
        );
    }

    #[test]
    fn a_server_change_asks_anew_before_it_disconnects() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Vault);
        ui.set_vault_settings(Some(VaultSettingsShown::Connected {
            email: "ana@ejemplo.es".into(),
            own: None,
        }));
        assert!(click(&mut ui, &mut p, "settings-vault-disconnect").is_empty());
        // An imported copy changes the server between the two clicks.
        let values = Settings {
            vault_server: VaultServer::Own,
            vault_url: "https://vault.example".into(),
            ..Settings::default()
        };
        let effects = ui.adopt_settings(values);
        assert!(matches!(effects.as_slice(), [Effect::SettingsChanged(_)]));
        ui.set_vault_settings(Some(VaultSettingsShown::Off(VaultOff::Server)));
        assert!(click(&mut ui, &mut p, "settings-vault-disconnect").is_empty());
        assert_eq!(
            click(&mut ui, &mut p, "settings-vault-disconnect"),
            vec![Effect::VaultDisconnect]
        );
        ui.set_vault_settings(None);
        assert!(shown_texts(&ui, &p).contains(&copy::vault_note("https://vault.example")));
    }

    #[test]
    fn vault_clicks_become_effects() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Vault);
        assert_eq!(
            click(&mut ui, &mut p, "settings-vault-connect"),
            vec![Effect::ReadVaultEmail]
        );
        assert!(ui.vault_connect("sin arroba").is_empty());
        assert!(shown_texts(&ui, &p).contains(&copy::SET_VAULT_EMAIL_INVALID.to_owned()));
        assert_eq!(
            ui.vault_connect(" ana@ejemplo.es "),
            vec![Effect::VaultConnect("ana@ejemplo.es".into())]
        );
        ui.set_vault_settings(Some(VaultSettingsShown::Connected {
            email: "ana@ejemplo.es".into(),
            own: None,
        }));
        assert_eq!(
            click(&mut ui, &mut p, "settings-vault-lock-now"),
            vec![Effect::VaultLockNow]
        );
    }

    #[test]
    fn the_vault_menu_hangs_over_the_window_and_asks_to_close() {
        use super::super::vault::{MenuShown, Page, Screen, VaultClick};

        let mut p = profile(2);
        let mut ui = Ui::new(&p);
        ui.open_vault();
        ui.set_vault(
            Some(MenuShown {
                screen: Screen::Locked,
                page: Page::Locked,
                site: "banco.example".into(),
                busy: false,
                offline: false,
                managed: true,
                writable: false,
                notice: None,
                ask: None,
            }),
            false,
        );
        let size = (1280.0, 600.0);
        let theme = Theme::dark().windowed();
        let tree =
            celestina_app::controls::testing::laid_out(window_at(&ui, &p, &theme, size), size);
        let menu = celestina_app::controls::testing::rect_of(&tree, safety::k_panel());
        assert!(menu.w > 0.0 && menu.x + menu.w <= size.0 && menu.y + menu.h <= size.1);
        assert_eq!(
            ui.event(&UiEvent::Escape, &mut p),
            vec![Effect::Vault(VaultClick::Close)],
            "the window decides: a changed form asks first"
        );
        assert_eq!(
            ui.shortcut(Shortcut::Vault, &mut p),
            vec![Effect::Vault(VaultClick::Toggle)]
        );
        assert!(!ui.vault_asking());
    }

    #[test]
    fn the_email_draft_fills_the_field_once() {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        ui.set_vault_settings(Some(VaultSettingsShown::NotSetUp {
            email_draft: "ana@ejemplo.es".into(),
        }));
        ui.click(k_settings(), &mut p);
        assert_eq!(ui.take_email_fill(), None);
        goes_to(&mut ui, &mut p, Section::Vault);
        assert_eq!(ui.take_email_fill().as_deref(), Some("ana@ejemplo.es"));
        assert_eq!(ui.take_email_fill(), None);
    }

    fn packages() -> PackagesShown {
        let row = |id: &str, name: &str, detail: &str| PackageRow {
            id: id.into(),
            name: name.into(),
            detail: detail.into(),
        };
        PackagesShown {
            house: vec![row(
                "casa-1",
                "Ampliador de im\u{e1}genes",
                "Todos los sitios \u{b7} Personal y Trabajo",
            )],
            user: vec![row(
                "lectura",
                "Lectura limpia 1.3",
                "maria.dev \u{b7} 3 sitios \u{b7} solo en Personal",
            )],
            install: None,
            update: None,
        }
    }

    fn install(from_house: bool, styles_only: bool) -> InstallShown {
        InstallShown {
            name: "Lectura limpia".into(),
            version: "1.3".into(),
            source: "De un archivo: ~/Descargas/lectura-limpia-1.3.zip \u{b7} autor: maria.dev"
                .into(),
            from_house,
            styles_only,
            sites: vec![
                "elpais.com".into(),
                "eldiario.es".into(),
                "*.medium.com".into(),
            ],
            can: vec![
                PermLine {
                    icon: "eye",
                    title: "Leer y cambiar esas p\u{e1}ginas".into(),
                    detail: "Todo lo que ves en ellas".into(),
                    risky: false,
                },
                PermLine {
                    icon: "globe",
                    title: "Pedir datos a otro servidor".into(),
                    detail: "api.lectura-limpia.net".into(),
                    risky: true,
                },
            ],
            cannot: "Ver la b\u{f3}veda, tus otras pesta\u{f1}as, otros perfiles.".into(),
            profile: "Personal".into(),
        }
    }

    fn install_texts(ui: &Ui) -> Vec<String> {
        build(|cx| window::modal(ui, cx).unwrap_or_else(|| view::col(Key::named("none"))))
            .children
            .iter()
            .fold(Vec::new(), |mut out, c| {
                texts(c, &mut out);
                out
            })
    }

    #[test]
    fn the_packages_page_lists_and_asks() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Packages);
        ui.set_packages(packages());
        has_all(
            &shown_texts(&ui, &p),
            &[
                copy::PKG_INSTALL_FILE,
                copy::PKG_LOAD_FOLDER,
                "DE LA CASA",
                "Ampliador de im\u{e1}genes",
                "INSTALADOS POR TI",
                "Lectura limpia 1.3",
                "maria.dev \u{b7} 3 sitios \u{b7} solo en Personal",
            ],
        );
        assert_eq!(
            click(&mut ui, &mut p, "settings-pkg-file"),
            vec![Effect::PackageInstallFile]
        );
        assert_eq!(
            click(&mut ui, &mut p, "settings-pkg-folder"),
            vec![Effect::PackageInstallFolder]
        );
        assert_eq!(
            ui.click(Key::indexed("settings-pkg-remove", 0), &mut p),
            vec![Effect::PackageRemove("lectura".into())]
        );
        assert!(ui
            .click(Key::indexed("settings-pkg-remove", 1), &mut p)
            .is_empty());
    }

    /// The modal layer for whatever dialog `ui` shows, built for `theme` at `size`.
    fn dialog_at(ui: &Ui, theme: &Theme, size: (f32, f32)) -> View {
        let tree = Tree::new(true, theme);
        let look = SurfaceLook {
            theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        let content = ControlSurface::new().build(&look, &tree, Instant::now(), |cx| {
            window::modal(ui, cx).unwrap_or_else(|| view::col(Key::named("none")))
        });
        celestina_app::controls::testing::fit::dialog(content, size, theme)
    }

    fn lowered_settings() -> Settings {
        let mut values = Settings::default();
        for row in crate::prefs::ALL {
            if let (Some(set), Some(at), None) = (row.set, row.risky.first(), row.kept) {
                let value = match row.kind {
                    crate::prefs::Kind::Switch => crate::prefs::Value::Switch(*at == 1),
                    _ => crate::prefs::Value::Choice(*at),
                };
                set(&mut values, value);
            }
        }
        assert!(crate::prefs::lowered(&values).len() > 10);
        values
    }

    /// The window for `ui`, built for `theme` at `size`.
    fn rules_shown() -> crate::web::translate_rules::Shown {
        use crate::web::translate_rules::{Models, RuleRow, Shown};
        use berilo_translate::Lang;
        let (en, es) = (Lang::ENGLISH, Lang::SPANISH);
        let rule = |from, to, models| RuleRow { from, to, models };
        Shown {
            always: vec![
                rule(en, es, Models::Waiting),
                rule(es, en, Models::ThroughEnglish),
            ],
            never: vec![en],
            kept: berilo_translate::catalogue::models()
                .iter()
                .take(2)
                .map(|model| (model, false))
                .collect(),
            dialog: None,
        }
    }

    #[test]
    fn the_translation_rows_wait_for_pages_that_can_be_translated() {
        let (mut ui, p) = opened();
        let mut words = copy::SETTINGS_WORDS.iter();
        let add = words.find(|w| w.id == "translate_never");
        let add = add.map_or("", |w| w.title);
        assert!(!add.is_empty());
        let has = |ui: &Ui, text: &str| shown_texts(ui, &p).iter().any(|t| t == text);
        assert!(!has(&ui, add));
        ui.settings_search(add);
        assert!(!has(&ui, add), "the search finds no row that is not there");
        ui.settings_search("");
        ui.set_translation(Some(crate::web::translate_rules::Shown::default()));
        assert!(has(&ui, copy::RULES_NONE) && has(&ui, copy::RULES_NONE_NOTE));
        assert!(has(&ui, copy::KEPT_NONE) && has(&ui, copy::KEPT_NONE_NOTE));
        ui.set_translation(Some(rules_shown()));
        assert!(has(&ui, copy::RULE_WAITS) && has(&ui, copy::RULE_THROUGH) && has(&ui, add));
        assert!(!has(&ui, copy::RULES_NONE) && !has(&ui, copy::KEPT_NONE_NOTE));
        assert!(has(&ui, copy::KEPT_ENGINE) && has(&ui, &copy::language_title("es")));
    }

    #[test]
    fn every_page_fits() {
        use crate::MIN_SIZE;
        use berilo_core::import::Browser;
        use celestina_app::controls::testing::fit::{check_fit, FitFault, FIT_SIZES};
        use celestina_app::modal::DialogSize;

        // Exempt: the settings page's Canvas fill sits in `page-frame`, which
        // clips it to its own radius; the check measures the fill's square
        // corners, not that clip.
        let faults = |build: &dyn Fn(&Theme, (f32, f32)) -> View| {
            let mut faults = check_fit(build, (MIN_SIZE.0 as f32, MIN_SIZE.1 as f32));
            faults.retain(|f| {
                !matches!(f, FitFault::At { fault, .. }
                    if matches!(**fault, FitFault::InCorner(k, _) if k == Key::named("settings-page")))
            });
            faults
        };

        let mut p = profile(2);

        let browsing = Ui::new(&p);
        let mut pages = vec![("browser".to_string(), browsing)];
        for section in Section::ALL {
            let (mut ui, mut q) = opened();
            goes_to(&mut ui, &mut q, section);
            if section == Section::Packages {
                ui.set_packages(packages());
            }
            // Lowered rows: the summary, the dots and the risk lines.
            if section == Section::General {
                pages.push((format!("{section:?} plain"), ui));
                let (mut low, _) = opened();
                low.set_settings_values(lowered_settings());
                ui = low;
            }
            pages.push((format!("{section:?}"), ui));
        }
        for section in [Section::Privacy, Section::Permissions, Section::Vault] {
            let (mut ui, mut q) = opened();
            ui.set_settings_values(lowered_settings());
            goes_to(&mut ui, &mut q, section);
            pages.push((format!("{section:?} lowered"), ui));
        }
        let (mut hits, _) = opened();
        hits.settings_search("sin");
        pages.push(("search".to_owned(), hits));

        let (mut ruled, _) = opened();
        ruled.set_translation(Some(rules_shown()));
        pages.push(("General with rules".to_owned(), ruled));

        let (mut bare, _) = opened();
        bare.set_translation(Some(crate::web::translate_rules::Shown::default()));
        pages.push(("General without rules".to_owned(), bare));

        let (mut ask, mut q) = opened();
        goes_to(&mut ask, &mut q, Section::Privacy);
        setting(&mut ask, &mut q, "preload");
        let (mut typed, mut q) = opened();
        goes_to(&mut typed, &mut q, Section::Privacy);
        setting(&mut typed, &mut q, "dns");
        typed.menu_picked(3, &mut q);
        let (mut listed, mut q) = opened();
        goes_to(&mut listed, &mut q, Section::Search);
        setting(&mut listed, &mut q, "own_engines");
        let list_sheet = DialogSize::Sheet {
            max: prefs_ui::SHEET_MAX,
            inset: prefs_ui::SHEET_INSET,
        };

        let mut welcome = Ui::new(&p);
        welcome.show_import(vec![
            found(Browser::Zen, 3, 2, 40),
            found(Browser::Floorp, 0, 1, 5),
        ]);
        let mut space = Ui::new(&p);
        space.click(k_add_space(), &mut p);
        let (mut package, mut q) = opened();
        goes_to(&mut package, &mut q, Section::Packages);
        let mut shown = packages();
        shown.install = Some(install(false, true));
        package.set_packages(shown);

        let sheet = DialogSize::Sheet {
            max: super::super::settings::packages::SHEET_MAX,
            inset: super::super::settings::packages::SHEET_INSET,
        };
        let mut ask_delete = Ui::new(&p);
        ask_delete.delete_space(SpaceId(1), &p);
        let mut gallery = Ui::new(&p);
        let list: Vec<String> = (0..40)
            .map(|i| format!("[\"https://a.example/{i}.jpg\",4000,2667]"))
            .collect();
        let found = berilo_gallery::parse(&format!("[{}]", list.join(",")), "https://a.example/");
        let view = berilo_engine::ViewId(1);
        gallery
            .web
            .gallery
            .search(view, "a.example".to_owned(), true);
        gallery
            .web
            .gallery
            .listed(view, berilo_gallery::Choice::new(found));
        let grid = DialogSize::Sheet {
            max: (920.0, 560.0),
            inset: (48.0, 48.0),
        };

        for (name, ui) in &pages {
            let build = |theme: &Theme, size| window_at(ui, &p, theme, size);
            assert_eq!(faults(&build), vec![], "{name}");
        }
        let captured = |card| {
            let mut ui = Ui::new(&p);
            ui.web.capture.card = Some(card);
            ui
        };
        let cut = captured(crate::web::capture::Card::Cut {
            shot: berilo_engine::world::Captured::fake(16_000, 41_200),
            capped: true,
        });
        let unopened = captured(crate::web::capture::Card::NoSelenita {
            folder: "/home/someone/a/rather/long/pictures/folder/Capturas".into(),
        });
        let theme = Theme::dark();
        let size = FIT_SIZES[0];
        let wide = DialogSize::Wide.width(size.0, &theme);
        for (name, ui, card) in [
            ("welcome", &welcome, DialogSize::XWide.width(size.0, &theme)),
            ("space", &space, wide),
            ("delete space", &ask_delete, 360.0),
            ("package", &package, sheet.width(size.0, &theme)),
            ("ask", &ask, wide),
            ("text", &typed, wide),
            ("list", &listed, list_sheet.width(size.0, &theme)),
            ("gallery", &gallery, grid.width(size.0, &theme)),
            ("capture cut", &cut, wide),
            ("capture without selenita", &unopened, wide),
        ] {
            let build = |theme: &Theme, size| dialog_at(ui, theme, size);
            assert_eq!(faults(&build), vec![], "{name}");
            let tree = laid_out(dialog_at(ui, &theme, size), size);
            let seen = rect_of(&tree, Key::named("app-modal-card"));
            assert_eq!(seen.w, card, "{name}");
        }
    }

    #[test]
    fn the_install_sheet_shows_what_the_package_asks() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Packages);
        let mut shown = packages();
        shown.install = Some(install(false, false));
        ui.set_packages(shown.clone());
        let texts = install_texts(&ui);
        has_all(
            &texts,
            &[
                "Instalar \u{ab}Lectura limpia\u{bb} 1.3",
                copy::PKG_NOT_HOUSE,
                "SITIOS",
                "Se ejecuta en 3 sitios",
                "elpais.com, eldiario.es, *.medium.com",
                "PUEDE",
                "Pedir datos a otro servidor",
                "NO PUEDE",
                copy::PKG_CANCEL,
                "Instalar en Personal",
            ],
        );
        assert!(!texts.contains(&copy::PKG_STYLES_ONLY.to_owned()));
        shown.install = Some(install(true, true));
        ui.set_packages(shown);
        let texts = install_texts(&ui);
        assert!(texts.contains(&copy::PKG_STYLES_ONLY.to_owned()));
        assert!(!texts.contains(&copy::PKG_NOT_HOUSE.to_owned()));
        assert_eq!(
            click(&mut ui, &mut p, "settings-pkg-confirm"),
            vec![Effect::PackageConfirm]
        );
        assert_eq!(
            click(&mut ui, &mut p, "settings-pkg-cancel"),
            vec![Effect::PackageCancel]
        );
        assert_eq!(
            ui.event(&UiEvent::Escape, &mut p),
            vec![Effect::PackageCancel]
        );
    }

    #[test]
    fn the_update_notice_offers_both_ways() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Packages);
        let mut shown = packages();
        shown.update = Some(UpdateShown {
            name: "Lectura limpia".into(),
            old: "1.3".into(),
            new: "1.4".into(),
            added: vec![
                AddedLine {
                    text: "+ Sitio nuevo: *.substack.com".into(),
                    risky: false,
                },
                AddedLine {
                    text: "+ Pedir datos a otro servidor: cdn.lectura-limpia.net".into(),
                    risky: true,
                },
            ],
        });
        ui.set_packages(shown);
        has_all(
            &shown_texts(&ui, &p),
            &[
                "Lectura limpia: la 1.4 pide permisos nuevos",
                "Sigue activa la 1.3 hasta que decidas",
                "+ Sitio nuevo: *.substack.com",
                "Quedarme con la 1.3",
                "Actualizar a la 1.4",
            ],
        );
        assert_eq!(
            click(&mut ui, &mut p, "settings-pkg-keep"),
            vec![Effect::PackageKeepOld]
        );
        assert_eq!(
            click(&mut ui, &mut p, "settings-pkg-update"),
            vec![Effect::PackageUpdate]
        );
    }

    #[test]
    fn the_import_row_brings_both_browsers_again() {
        use berilo_core::import::Browser;
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, Section::Import);
        has_all(
            &shown_texts(&ui, &p),
            &[
                "DESDE OTROS NAVEGADORES",
                "Importar otra vez",
                "Zen y Floorp",
            ],
        );
        assert_eq!(
            setting(&mut ui, &mut p, "import_browsers"),
            vec![Effect::ImportRun(vec![Browser::Zen, Browser::Floorp])]
        );
    }

    /// Two windows of one Berilo: the second takes the values the first
    /// records, and names the new keys in its own menus and rows.
    #[test]
    fn a_recorded_combination_names_itself_in_every_window() {
        use crate::prefs::ShortcutId;
        let ((mut ui, mut p), (mut other, mut q)) = (opened(), opened());
        goes_to(&mut ui, &mut p, Section::Shortcuts);
        assert_eq!(
            ui.record_key(u32::from(b'k'), [true, false, false, false]),
            None
        );
        let row = prefs_ui::k_setting("key_new_space");
        assert!(ui.event(&UiEvent::Click(row), &mut p).is_empty());
        let words = &copy::SETTINGS_TEXTS;
        has_all(&shown_texts(&ui, &p), &[words.recording]);
        ui.record_key(u32::from(b't'), [true, false, false, false]);
        let taken = (words.taken_key)("Pesta\u{f1}a nueva");
        has_all(&shown_texts(&ui, &p), &[&taken]);
        let effects = ui
            .record_key(u32::from(b'e'), [true, true, false, false])
            .unwrap_or_default();
        assert!(matches!(&effects[..], [Effect::SettingsChanged(_)]));
        for effect in effects {
            if let Effect::SettingsChanged(values) = effect {
                other.set_settings_values(*values);
            }
        }
        let chosen = format!("Ctrl+{}+E", copy::KEY_NAMES.shift);
        for ui in [&ui, &other] {
            assert_eq!(
                ui.key_label(ShortcutId::NewSpace).as_deref(),
                Some(chosen.as_str())
            );
        }
        let effects = other.click(k_header(), &mut q);
        let keys: Vec<_> = effects
            .iter()
            .filter_map(|e| match e {
                Effect::Dropdown(_, items) => Some(items),
                _ => None,
            })
            .flatten()
            .filter_map(|i| i.key.as_deref())
            .collect();
        assert_eq!(keys, [chosen.as_str()]);
        has_all(
            &shown_texts(&ui, &p),
            &[copy::KEY_NAMES.shift, "E", words.reset_all],
        );
    }

    #[test]
    fn a_click_elsewhere_or_leaving_the_page_ends_a_recording() {
        let (mut ui, mut p) = opened();
        let held = [true, false, false, false];
        for away in [address::k_address(), k_settings()] {
            if ui.settings_page().is_none() {
                ui.click(k_settings(), &mut p);
            }
            goes_to(&mut ui, &mut p, Section::Shortcuts);
            ui.event(&UiEvent::Click(prefs_ui::k_setting("key_print")), &mut p);
            ui.event(&UiEvent::Click(away), &mut p);
            assert_eq!(ui.record_key(u32::from(b'k'), held), None, "{away:?}");
        }
    }
}

/// The sidebar's width, the rail, the handle and the address row (BER-2).
mod sidebar_width {
    use berilo_core::SidebarLayout;
    use celestina_app::Rect;
    use celestina_ui::UiEvent;

    use super::*;
    use crate::{
        rail,
        resize::{Grip, PIN_OUT, RAIL_IN, RAIL_OUT, TO_RAIL},
    };

    fn themed(density: celestina_tokens::Density) -> Theme {
        Theme::with_look(
            &celestina_paint::MaterialStyle::default(),
            density,
            celestina_tokens::Roundness::default(),
        )
    }

    fn laid_at(theme: &Theme, ui: &Ui, p: &Profile) -> Tree {
        laid_out(view_at(theme, ui, p), SIZE)
    }

    fn view_at(theme: &Theme, ui: &Ui, p: &Profile) -> View {
        let tree = Tree::new(true, theme);
        let look = SurfaceLook {
            theme,
            size: SIZE,
            text_scale: 1.0,
            reduced_motion: true,
        };
        ControlSurface::new().build(&look, &tree, Instant::now(), |cx| {
            window::frame(ui, p, view::col(Key::named("page")).grow(), None, cx)
        })
    }

    #[test]
    fn the_bars_text_room_never_passes_what_the_plate_leaves() {
        for density in celestina_tokens::Density::ALL {
            for width in [240u16, 276, 420] {
                let theme = themed(density);
                let (p, id) = page_tab("http://a.long-registrable-name.example/");
                let mut ui = at_width(&p, width);
                ui.note_active(&p, Some(id));
                let tree = laid_at(&theme, &ui, &p);
                let plate = rect_of(&tree, address::k_address());
                let room = address::text_room(ui.inner_width(&theme), 2, &theme);
                // Lead glyph, two buttons, and the four gaps between the bar's
                // children.
                let left = plate.w
                    - 2.0 * theme.spacing.md
                    - 18.0
                    - 2.0 * address::BUTTON
                    - 4.0 * theme.spacing.sm;
                assert!(
                    room <= left + 0.5,
                    "{density:?} at {width}: room {room} of {left}"
                );
            }
        }
    }

    #[test]
    fn the_cards_under_the_address_bar_start_below_it() {
        for density in celestina_tokens::Density::ALL {
            let theme = themed(density);
            let (p, id) = page_tab("https://github.com/");
            let mut ui = at_width(&p, 276);
            ui.note_active(&p, Some(id));
            let bar = rect_of(&laid_at(&theme, &ui, &p), address::k_address());
            for (what, (x, y)) in [
                ("suggestions", address::card_origin(&ui, SIZE.0, &theme)),
                ("sheets", sheets::anchor(&ui, SIZE.0, &theme)),
            ] {
                assert!(x >= bar.x - 0.5, "{density:?} {what}: x {x} of {bar:?}");
                assert!(y >= bar.y + bar.h, "{density:?} {what}: y {y} of {bar:?}");
            }
        }
    }

    #[test]
    fn a_pages_list_is_drawn_where_the_engine_puts_it_and_never_past_the_page() {
        let popup = window::popup_picture(
            celestina_paint::PixmapId(7),
            (200, 600),
            (120, -20, 100, 300),
        );
        let area = view::raw_area(Key::named("page"))
            .size(400.0, 200.0)
            .clip()
            .child(popup);
        let tree = laid_out(area, SIZE);
        let rect = rect_of(&tree, Key::named("page-popup"));
        assert_eq!(
            (rect.x, rect.y, rect.w, rect.h),
            (120.0, -20.0, 100.0, 300.0)
        );
    }

    #[test]
    fn the_bar_stays_one_line_and_keeps_the_sites_end() {
        for density in celestina_tokens::Density::ALL {
            for scale in [0.9, 1.0, 1.3] {
                let theme = themed(density).scaled(scale);
                let (p, id) = page_tab("http://secure-bank.accounts-check.example/");
                let mut ui = at_width(&p, 240);
                ui.note_active(&p, Some(id));
                ui.safety.share_active = true;
                let what = format!("{density:?} at {scale}");
                let tree = laid_at(&theme, &ui, &p);
                let bar = rect_of(&tree, address::k_address());
                assert_eq!(bar.h, ADDRESS_HEIGHT, "{what}");
                assert!(tree.node_by_key(vault::k_vault_key()).is_none(), "{what}");
                let shield = rect_of(&tree, address::k_shield());
                assert!(inside(shield, bar), "{what}: {shield:?} {bar:?}");
                let shown = texts_of(&view_at(&theme, &ui, &p));
                assert!(
                    shown
                        .iter()
                        .any(|t| t.starts_with('\u{2026}') && t.ends_with("ample")),
                    "{what}: {shown:?}"
                );
            }
        }
    }

    #[test]
    fn the_settings_button_stays_in_a_narrow_sidebar() {
        for roundness in celestina_tokens::Roundness::ALL {
            let theme = Theme::with_look(
                &celestina_paint::MaterialStyle::default(),
                celestina_tokens::Density::default(),
                roundness,
            );
            for width in 240u16..=420 {
                let p = profile(14);
                let mut ui = at_width(&p, width);
                ui.space = p.spaces[8].id;
                let tree = laid_at(&theme, &ui, &p);
                let (column, button) = (rect_of(&tree, k_sidebar()), rect_of(&tree, k_settings()));
                assert!(
                    inside(button, column) && button.w >= 32.0,
                    "{roundness:?} {width}: {button:?} {column:?}"
                );
                assert!(ui.shown_chips(&p).contains(&ui.space), "{width}");
            }
        }
    }

    #[test]
    fn the_rails_tiles_are_not_cut_by_its_list() {
        for density in celestina_tokens::Density::ALL {
            let (ui, p) = railed();
            let tree = laid_at(&themed(density), &ui, &p);
            let list = rect_of(&tree, list::k_tab_list());
            let tile = rect_of(&tree, k_tab(TabId(11)));
            assert!(
                tile.x >= list.x && tile.x + tile.w <= list.x + list.w,
                "{density:?}: {tile:?} in {list:?}"
            );
        }
    }

    #[test]
    fn the_sites_end_survives_the_port_and_every_mark() {
        let measure = |size: f32| move |text: &str| berilo_core::site_width::of(text, size);
        for density in celestina_tokens::Density::ALL {
            for scale in [1.0, 1.3] {
                for url in ["http://example.com/", "http://example.com:65535/"] {
                    for width in [240u16, 248] {
                        let theme = themed(density).scaled(scale);
                        let (p, id) = page_tab(url);
                        let mut ui = at_width(&p, width);
                        ui.note_active(&p, Some(id));
                        ui.safety.share_active = true;
                        ui.web.floating = Some(id);
                        ui.web.translate = vec![(id, true)];
                        ui.set_recording([(id, true)].into());
                        let what = format!("{url} {density:?} {scale} {width}");
                        let size = theme.type_scale.body;
                        let width_of = measure(size);
                        let mut tree = Tree::new(true, &theme);
                        tree.apply(view_at(&theme, &ui, &p), Instant::now());
                        tree.layout_measured(SIZE, |text, _, _| (width_of(text), 16.0));
                        let label = rect_of(&tree, Key::named("address-text"));
                        let site = rect_of(&tree, Key::named("address-site"));
                        assert!(
                            site.x + site.w <= label.x + label.w + 0.5,
                            "{what}: {site:?} cut by {label:?}"
                        );
                        let shown = texts_of(&view_at(&theme, &ui, &p));
                        assert!(
                            shown.iter().any(|t| t.ends_with("com") && t.len() > 3),
                            "{what}: {shown:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_floating_video_lights_its_own_tabs_button_alone() {
        let (p, id) = page_tab("https://example.com/");
        let mut ui = at_width(&p, 276);
        ui.note_active(&p, Some(id));
        let key = address::k_float();
        ui.web.floating = Some(TabId(id.0 + 1));
        assert!(node(&window_of(&ui, &p), key).is_none());
        ui.web.floating = Some(id);
        assert!(node(&window_of(&ui, &p), key).is_some());
        let mut p = p;
        let effects = ui.event(&UiEvent::Click(key), &mut p);
        assert_eq!(effects, vec![Effect::BringFloat]);
        // At rest again, a video that plays offers the same button.
        ui.web.floating = None;
        assert!(node(&window_of(&ui, &p), key).is_none());
        ui.web.floatable = true;
        assert!(node(&window_of(&ui, &p), key).is_some());
        let effects = ui.event(&UiEvent::Click(key), &mut p);
        assert_eq!(effects, vec![Effect::FloatVideo]);
    }

    #[test]
    fn a_page_that_can_be_translated_has_its_button_in_its_own_tab() {
        let (mut p, id) = page_tab("https://example.com/");
        let mut ui = at_width(&p, 276);
        ui.note_active(&p, Some(id));
        let key = translate::k_translate();
        ui.web.translate = vec![(TabId(id.0 + 1), false)];
        assert!(node(&window_of(&ui, &p), key).is_none());
        ui.web.translate = vec![(id, false)];
        assert!(node(&window_of(&ui, &p), key).is_some());
        let effects = ui.event(&UiEvent::Click(key), &mut p);
        assert_eq!(effects, vec![Effect::TranslateCard]);
    }

    #[test]
    fn a_long_subdomain_never_cuts_the_site() {
        let theme = Theme::dark();
        for width in [240u16, 276, 420] {
            let (p, id) = page_tab("http://wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww.evil.com/");
            let mut ui = at_width(&p, width);
            ui.note_active(&p, Some(id));
            let mut tree = Tree::new(true, &theme);
            tree.apply(window_of(&ui, &p), Instant::now());
            // Glyphs wider than the bar's guess for the subdomain.
            let wide = |c| if c == 'w' { 12.0 } else { 5.0 };
            tree.layout_measured(SIZE, |text, _, _| (text.chars().map(wide).sum(), 16.0));
            let label = rect_of(&tree, Key::named("address-text"));
            let site = rect_of(&tree, Key::named("address-site"));
            assert!(
                site.x + site.w <= label.x + label.w,
                "{width}: {site:?} cut by {label:?}"
            );
        }
    }

    fn node(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| node(c, key))
    }

    fn inside(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x - 0.5
            && inner.y >= outer.y - 0.5
            && inner.x + inner.w <= outer.x + outer.w + 0.5
            && inner.y + inner.h <= outer.y + outer.h + 0.5
    }

    fn at_width(p: &Profile, width: u16) -> Ui {
        let mut ui = Ui::new(p);
        ui.set_layout(SidebarLayout {
            width,
            ..SidebarLayout::default()
        });
        ui
    }

    fn page_tab(url: &str) -> (Profile, TabId) {
        let mut p = profile(1);
        p.spaces[0].tabs[0].url = url.to_owned();
        let id = p.spaces[0].tabs[0].id;
        (p, id)
    }

    /// The bar's buttons lie inside its plate and the text stops before them.
    fn assert_bar_fits(ui: &Ui, p: &Profile, what: &str) {
        let tree = laid_out(window_of(ui, p), SIZE);
        let plate = rect_of(&tree, address::k_address());
        let mut first = f32::MAX;
        let mut band = (f32::MAX, f32::MIN);
        for key in [
            address::k_shield(),
            vault::k_vault_key(),
            address::k_share_stop(),
        ] {
            if tree.node_by_key(key).is_none() {
                continue;
            }
            let r = rect_of(&tree, key);
            assert!(inside(r, plate), "{what}: {key:?} {r:?} leaves {plate:?}");
            first = first.min(r.x);
            band = (band.0.min(r.y), band.1.max(r.y + r.h));
        }
        for key in [Key::named("address-text")] {
            if tree.node_by_key(key).is_some() {
                let r = rect_of(&tree, key);
                let beside = r.y < band.1 && r.y + r.h > band.0;
                assert!(
                    !beside || r.x + r.w <= first + 0.5,
                    "{what}: text {r:?} runs past {first}"
                );
            }
        }
    }

    #[test]
    fn the_address_buttons_stay_inside_the_field_at_every_width() {
        let long =
            "https://an-extraordinarily-long-subdomain.of-a-rather-long-hostname.example.org/x";
        for width in [240u16, 276, 420] {
            let (p, id) = page_tab(long);
            let mut ui = at_width(&p, width);
            ui.note_active(&p, Some(id));
            assert_bar_fits(&ui, &p, &format!("long host at {width}"));
            ui.safety.share_active = true;
            ui.set_recording([(id, true)].into());
            assert!(has_key(&window_of(&ui, &p), address::k_recording()));
            assert_bar_fits(&ui, &p, &format!("sharing and recording at {width}"));
            let (plain, id) = page_tab("http://example.org/");
            let mut ui = at_width(&plain, width);
            ui.note_active(&plain, Some(id));
            ui.set_cert_exception(true);
            ui.safety.share_active = true;
            assert_bar_fits(&ui, &plain, &format!("insecure and excepted at {width}"));
            let (blank, _) = page_tab("about:blank");
            let mut ui = at_width(&blank, width);
            ui.note_active(&blank, None);
            assert_bar_fits(&ui, &blank, &format!("placeholder at {width}"));
            ui.click(k_settings(), &mut blank.clone());
            assert_bar_fits(&ui, &blank, &format!("settings title at {width}"));
        }
    }

    fn press(clicks: u8) -> PointerEvent {
        PointerEvent {
            clicks,
            ..pointer(PointerPhase::Press, (4.0, 10.0), Some(PointerButton::Left))
        }
    }

    /// Press on `grip`'s handle, drag `dx` px, and (when `release`) let go.
    fn drag(ui: &mut Ui, p: &mut Profile, grip: Grip, dx: f32, release: bool) {
        let key = grip.key();
        let moves = [
            (PointerPhase::Press, 4.0),
            (PointerPhase::Drag, 4.0 + dx),
            (PointerPhase::Release, 4.0 + dx),
        ];
        for (phase, x) in moves.into_iter().take(if release { 3 } else { 2 }) {
            let ev = if phase == PointerPhase::Press {
                press(1)
            } else {
                pointer(phase, (x, 10.0), Some(PointerButton::Left))
            };
            ui.event(&UiEvent::Pointer(key, ev), p);
        }
    }

    #[test]
    fn dragging_the_handle_sets_the_width_inside_its_range() {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        drag(&mut ui, &mut p, Grip::Full, 50.0, true);
        assert_eq!((ui.width(), ui.mode()), (326.0, SidebarMode::Full));
        drag(&mut ui, &mut p, Grip::Full, 900.0, true);
        assert_eq!(ui.width(), 420.0);
        drag(&mut ui, &mut p, Grip::Full, -20.0, true);
        assert_eq!(ui.width(), 400.0);
        // While dragging, the width follows at once and is clamped.
        drag(&mut ui, &mut p, Grip::Full, 900.0, false);
        assert_eq!(ui.width(), 420.0);
        ui.event(
            &UiEvent::Pointer(
                Grip::Full.key(),
                pointer(PointerPhase::Cancel, (0.0, 0.0), None),
            ),
            &mut p,
        );
        assert_eq!(ui.width(), 400.0);
        drag(&mut ui, &mut p, Grip::Full, -60.0, true);
        assert_eq!(ui.width(), 340.0);
    }

    #[test]
    fn the_full_sidebar_turns_into_the_rail_past_60_px_below_240() {
        let mut p = profile(1);
        // 276 - 96 = 180: exactly 60 below 240 is not past it.
        let mut ui = Ui::new(&p);
        drag(&mut ui, &mut p, Grip::Full, -(36.0 + TO_RAIL), false);
        assert!(!ui.rail_pending());
        assert_eq!(ui.width(), 240.0);
        ui.event(
            &UiEvent::Pointer(
                Grip::Full.key(),
                pointer(PointerPhase::Cancel, (0.0, 0.0), None),
            ),
            &mut p,
        );
        drag(&mut ui, &mut p, Grip::Full, -(36.0 + TO_RAIL) - 0.5, false);
        assert!(ui.rail_pending());
        assert_eq!(ui.width(), 240.0, "the width stays at 240 while past it");
        ui.event(
            &UiEvent::Pointer(
                Grip::Full.key(),
                pointer(PointerPhase::Release, (0.0, 0.0), Some(PointerButton::Left)),
            ),
            &mut p,
        );
        assert_eq!((ui.mode(), ui.width()), (SidebarMode::Rail, 276.0));
        // Just short of it releases back to the full sidebar.
        let mut ui = Ui::new(&p);
        drag(&mut ui, &mut p, Grip::Full, -(36.0 + TO_RAIL), true);
        assert_eq!(ui.mode(), SidebarMode::Full);
        // A cancelled drag puts the width back.
        let mut ui = Ui::new(&p);
        drag(&mut ui, &mut p, Grip::Full, 60.0, false);
        ui.event(
            &UiEvent::Pointer(
                Grip::Full.key(),
                pointer(PointerPhase::Cancel, (0.0, 0.0), None),
            ),
            &mut p,
        );
        assert_eq!(ui.width(), 276.0);
    }

    #[test]
    fn the_rail_opens_out_or_hides_past_its_thresholds() {
        let mut p = profile(1);
        let mut ui = at_width(&p, 330);
        ui.set_mode(SidebarMode::Rail);
        drag(&mut ui, &mut p, Grip::Rail, RAIL_OUT, true);
        assert_eq!(ui.mode(), SidebarMode::Rail);
        drag(&mut ui, &mut p, Grip::Rail, RAIL_OUT + 1.0, true);
        assert_eq!((ui.mode(), ui.width()), (SidebarMode::Full, 330.0));
        ui.set_mode(SidebarMode::Rail);
        drag(&mut ui, &mut p, Grip::Rail, -RAIL_IN, true);
        assert_eq!(ui.mode(), SidebarMode::Rail);
        drag(&mut ui, &mut p, Grip::Rail, -RAIL_IN - 1.0, true);
        assert_eq!(ui.mode(), SidebarMode::Compact);
        // Ctrl+Alt+S brings back the rail it left.
        ui.toggle_compact();
        assert_eq!(ui.mode(), SidebarMode::Rail);
    }

    #[test]
    fn the_overlays_handle_pins_the_full_sidebar_past_40_px() {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        ui.set_mode(SidebarMode::Compact);
        drag(&mut ui, &mut p, Grip::Overlay, PIN_OUT, true);
        assert_eq!(ui.mode(), SidebarMode::Compact);
        drag(&mut ui, &mut p, Grip::Overlay, PIN_OUT + 1.0, true);
        assert_eq!(ui.mode(), SidebarMode::Full);
    }

    #[test]
    fn a_double_click_on_the_handle_resets_the_width() {
        let mut p = profile(1);
        let mut ui = at_width(&p, 400);
        ui.event(&UiEvent::Pointer(Grip::Full.key(), press(2)), &mut p);
        assert_eq!(ui.width(), 276.0);
        assert_eq!(ui.layout().width, 276);
    }

    #[test]
    fn ctrl_alt_s_goes_to_compact_from_the_rail_and_back() {
        let p = profile(1);
        let mut ui = Ui::new(&p);
        ui.set_mode(SidebarMode::Rail);
        ui.toggle_compact();
        assert_eq!(ui.mode(), SidebarMode::Compact);
        ui.toggle_compact();
        assert_eq!(ui.mode(), SidebarMode::Rail);
        ui.set_mode(SidebarMode::Full);
        ui.toggle_compact();
        ui.toggle_compact();
        assert_eq!(ui.mode(), SidebarMode::Full);
    }

    #[test]
    fn a_profile_keeps_its_width_and_modes() {
        let a = profile(1);
        let mut b = Profile::new(ProfileId("trabajo".into()), "Trabajo");
        b.spaces.push(Space::new(SpaceId(1), "work"));
        let mut ui = at_width(&a, 380);
        ui.set_mode(SidebarMode::Rail);
        ui.toggle_compact();
        ui.switch_profile(&a, b.id.clone());
        ui.adopt_profile(&b);
        assert_eq!((ui.mode(), ui.width()), (SidebarMode::Full, 276.0));
        ui.switch_profile(&b, a.id.clone());
        ui.adopt_profile(&a);
        assert_eq!((ui.mode(), ui.width()), (SidebarMode::Compact, 380.0));
        ui.toggle_compact();
        assert_eq!(ui.mode(), SidebarMode::Rail);
    }

    fn railed() -> (Ui, Profile) {
        let mut p = profile(2);
        p.pinned.push(Tab::new(TabId(1), "https://pin.example/"));
        let mut ui = Ui::new(&p);
        ui.note_active(&p, Some(TabId(11)));
        ui.set_mode(SidebarMode::Rail);
        (ui, p)
    }

    #[test]
    fn the_rail_is_as_wide_as_the_bar_and_the_page_comes_after_both() {
        let (ui, p) = railed();
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let column = rect_of(&tree, k_sidebar());
        assert_eq!(
            (column.x, column.y, column.w, column.h),
            (0.0, 0.0, 48.0, SIZE.1)
        );
        for key in [k_profile(), k_pin(TabId(1)), k_tab(TabId(11)), k_new_tab()] {
            assert_eq!(rect_of(&tree, key).w, 36.0, "{key:?}");
        }
        let page = sheets::page_rect(&ui, SIZE, &Theme::dark());
        assert_eq!(
            (page.x, page.y, page.w, page.h),
            (48.0, 48.0, SIZE.0 - 48.0, SIZE.1 - 48.0),
            "sheets measure from the frame"
        );
    }

    #[test]
    fn the_column_keeps_the_tabs_and_the_bar_holds_the_rest_in_order() -> Result<(), String> {
        let (mut ui, p) = railed();
        ui.safety.share_active = true;
        let view = window_of(&ui, &p);
        let column = node(&view, k_sidebar()).ok_or("no column")?;
        let bar = node(&view, Key::named("frame-bar")).ok_or("no bar")?;
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let rect = rect_of(&tree, Key::named("frame-bar"));
        assert_eq!(
            (rect.x, rect.y, rect.w, rect.h),
            (48.0, 0.0, SIZE.0 - 48.0, 48.0)
        );
        for key in [k_profile(), k_pin(TabId(1)), k_tab(TabId(11)), k_new_tab()] {
            assert!(has_key(column, key) && !has_key(bar, key), "{key:?}");
        }
        let order = [
            k_header(),
            k_back(),
            k_forward(),
            k_reload(),
            k_home(),
            address::k_address(),
            address::k_share_stop(),
            k_downloads(),
            k_settings(),
        ];
        let mut after = rect.x;
        for key in order {
            assert!(has_key(bar, key) && !has_key(column, key), "{key:?}");
            let item = rect_of(&tree, key);
            assert!(inside(item, rect) && item.x >= after, "{key:?} {item:?}");
            after = item.x + item.w;
        }
        let field = node(bar, address::k_address()).ok_or("no address")?;
        for key in [vault::k_vault_key(), address::k_shield()] {
            assert!(has_key(field, key), "{key:?}");
        }
        assert!(!has_key(field, address::k_share_stop()));
        let frame = rect_of(&tree, Key::named("page-frame"));
        assert_eq!((frame.x, frame.y), (48.0, 48.0));
        let page = rect_of(&tree, Key::named("page"));
        assert_eq!(
            (page.x + page.w, page.y, page.y + page.h),
            (SIZE.0, 48.0, SIZE.1),
            "flush under the bar"
        );
        Ok(())
    }

    #[test]
    fn a_column_on_the_right_mirrors_the_frame() {
        let (mut ui, p) = railed();
        ui.set_settings_values(crate::prefs::Settings {
            sidebar_side: crate::prefs::Side::Right,
            ..Default::default()
        });
        let tree = laid_out(window_of(&ui, &p), SIZE);
        assert_eq!(rect_of(&tree, k_sidebar()).x, SIZE.0 - 48.0);
        assert_eq!(rect_of(&tree, Key::named("frame-bar")).x, 0.0);
        let corner = rect_of(&tree, Key::named("frame-corner"));
        assert_eq!((corner.x, corner.y), (SIZE.0 - 66.0, 48.0));
        let page = rect_of(&tree, Key::named("page"));
        assert_eq!((page.x, page.x + page.w), (0.0, SIZE.0 - 48.0));
        let (x, width) = rail::address_span(&ui, SIZE.0);
        let field = rect_of(&tree, address::k_address());
        assert!((field.x - x).abs() <= 1.0 && field.w == width, "{field:?}");
    }

    #[test]
    fn cards_hang_under_the_bar() {
        for sharing in [false, true] {
            let (mut ui, mut p) = railed();
            ui.safety.share_active = sharing;
            let theme = Theme::dark();
            let tree = laid_out(window_of(&ui, &p), SIZE);
            let field = rect_of(&tree, address::k_address());
            let (x, width) = rail::address_span(&ui, SIZE.0);
            assert!((field.x - x).abs() <= 1.0 && field.w == width, "{field:?}");
            for (what, (x, y)) in [
                ("suggestions", address::card_origin(&ui, SIZE.0, &theme)),
                ("sheets", sheets::anchor(&ui, SIZE.0, &theme)),
            ] {
                assert!((x - field.x).abs() <= 1.0 && y == 52.0, "{what}: {x} {y}");
            }
            ui.click(k_downloads(), &mut p);
            let tree = laid_out(window_of(&ui, &p), SIZE);
            let panel = rect_of(&tree, safety::k_panel());
            assert_eq!((panel.x + panel.w, panel.y), (SIZE.0 - 8.0, 52.0));
        }
    }

    #[test]
    fn the_reload_glyph_turns_while_its_reload_runs() {
        let (mut ui, p) = railed();
        ui.note_active(&p, Some(TabId(11)));
        let spin = Key::named("reload-spin");
        assert!(!has_key(&window_of(&ui, &p), spin));
        ui.web
            .loading
            .reload(11, berilo_engine::ViewId(1), Instant::now());
        assert!(has_key(&window_of(&ui, &p), spin));
        ui.note_active(&p, Some(TabId(1)));
        assert!(!has_key(&window_of(&ui, &p), spin), "another tab in front");
    }

    #[test]
    fn the_column_says_where_each_block_starts() {
        let (ui, p) = railed();
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let top = |key| rect_of(&tree, key).y;
        let pins = Key::named("rail-line-pinned");
        let tabs = Key::named("rail-line-tabs");
        assert!(top(k_profile()) < top(pins) && top(pins) < top(k_pin(TabId(1))));
        assert!(top(k_pin(TabId(1))) < top(tabs) && top(tabs) < top(k_tab(TabId(11))));
        let (mut ui, mut p) = railed();
        p.pinned.clear();
        ui.note_active(&p, Some(TabId(11)));
        let view = window_of(&ui, &p);
        assert!(!has_key(&view, pins) && has_key(&view, tabs));
    }

    #[test]
    fn the_bar_and_the_column_follow_the_chosen_order() {
        use crate::prefs::{BarItem, ColumnItem, Settings};
        let (mut ui, mut p) = railed();
        ui.set_settings_values(Settings {
            bar_order: vec![
                BarItem::Downloads,
                BarItem::Address,
                BarItem::Settings,
                BarItem::Home,
                BarItem::Reload,
                BarItem::Forward,
                BarItem::Back,
                BarItem::Space,
            ],
            column_order: vec![
                ColumnItem::NewTab,
                ColumnItem::Tabs,
                ColumnItem::Pinned,
                ColumnItem::Profile,
            ],
            ..Default::default()
        });
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let x = |key| rect_of(&tree, key).x;
        assert!(x(k_downloads()) < x(address::k_address()));
        assert!(x(address::k_address()) < x(k_settings()) && x(k_settings()) < x(k_home()));
        assert!(x(k_back()) < x(k_header()));
        let y = |key| rect_of(&tree, key).y;
        assert!(y(k_new_tab()) < y(k_tab(TabId(11))));
        assert!(y(k_tab(TabId(11))) < y(k_pin(TabId(1))));
        assert!(y(k_pin(TabId(1))) < y(k_profile()));
        let (at, width) = rail::address_span(&ui, SIZE.0);
        let field = rect_of(&tree, address::k_address());
        assert!((field.x - at).abs() <= 1.0 && field.w == width, "{field:?}");
        ui.click(k_downloads(), &mut p);
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let button = rect_of(&tree, k_downloads());
        assert_eq!(rect_of(&tree, safety::k_panel()).x, button.x);
    }

    #[test]
    fn a_hover_wash_is_as_big_as_its_element_and_no_bigger() {
        let (ui, p) = railed();
        let tree = laid_out(window_of(&ui, &p), SIZE);
        for (wash, element) in [("wash-tile", k_pin(TabId(1))), ("wash-space", k_header())] {
            let (wash, element) = (rect_of(&tree, Key::named(wash)), rect_of(&tree, element));
            assert_eq!(
                (wash.x, wash.y, wash.w, wash.h),
                (element.x, element.y, element.w, element.h)
            );
        }
    }

    #[test]
    fn the_profile_and_new_tab_are_not_lifted_twice() {
        let (ui, p) = railed();
        let view = window_of(&ui, &p);
        for key in [k_profile(), k_new_tab()] {
            let kind = node(&view, key).map(|v| &v.kind);
            assert!(matches!(kind, Some(celestina_ui::ViewKind::Draw { .. })));
        }
    }

    #[test]
    fn the_titled_sidebar_header_shows_the_pointer_over_it() {
        let (mut ui, mut p) = railed();
        ui.set_mode(SidebarMode::Full);
        for (phase, over) in [(PointerPhase::Enter, true), (PointerPhase::Leave, false)] {
            ui.pointer(k_header(), &pointer(phase, (5.0, 5.0), None), &mut p);
            let view = window_of(&ui, &p);
            let plate = node(&view, Key::named("space-header-plate"));
            let filled = plate.is_some_and(|v| {
                matches!(v.kind, celestina_ui::ViewKind::Box { fill: Some(_), .. })
            });
            assert_eq!(filled, over, "{phase:?}");
        }
    }

    #[test]
    fn a_wide_bar_keeps_the_old_thickness_with_44_px_elements() {
        let (mut ui, p) = railed();
        ui.set_settings_values(crate::prefs::Settings {
            bar_thickness: crate::prefs::BarThickness::Wide,
            ..Default::default()
        });
        let tree = laid_out(window_of(&ui, &p), SIZE);
        assert_eq!(rect_of(&tree, k_sidebar()).w, 64.0);
        assert_eq!(rect_of(&tree, Key::named("frame-bar")).h, 64.0);
        let elements = [
            k_profile(),
            k_pin(TabId(1)),
            k_tab(TabId(11)),
            k_new_tab(),
            k_back(),
            k_reload(),
            k_downloads(),
            k_settings(),
            address::k_address(),
        ];
        for key in elements {
            assert_eq!(rect_of(&tree, key).h, 44.0, "{key:?}");
        }
        assert_eq!(rect_of(&tree, k_header()).h, 44.0);
    }

    #[test]
    fn only_the_icon_column_has_the_frame() {
        for mode in [SidebarMode::Full, SidebarMode::Compact] {
            let (mut ui, p) = railed();
            ui.set_mode(mode);
            let view = window_of(&ui, &p);
            assert!(!has_key(&view, Key::named("frame-bar")), "{mode:?}");
            assert!(!has_key(&view, Key::named("frame-corner")), "{mode:?}");
        }
    }

    #[test]
    fn the_space_selector_shows_the_pointer_over_it() {
        let (mut ui, mut p) = railed();
        for (phase, over) in [(PointerPhase::Enter, true), (PointerPhase::Leave, false)] {
            ui.pointer(k_header(), &pointer(phase, (5.0, 5.0), None), &mut p);
            assert_eq!(ui.hover == Some(k_header()), over, "{phase:?}");
        }
    }

    #[test]
    fn a_rail_tab_asks_for_a_beside_label_and_has_no_cross() {
        let (mut ui, p) = railed();
        let tab = k_tab(TabId(12));
        let rest = window_of(&ui, &p);
        assert!(!has_key(&rest, k_close(TabId(12))));
        // The preview card takes the label's place while it is on.
        assert!(node(&rest, tab).is_some_and(|v| v.label.is_none()));
        let mut off = ui.settings_values().clone();
        off.tab_preview = false;
        ui.set_settings_values(off);
        let bare = window_of(&ui, &p);
        assert!(node(&bare, tab).is_some_and(|v| v.label.as_ref().is_some_and(|l| l.is_beside())));
        ui.pointer(
            tab,
            &pointer(PointerPhase::Enter, (5.0, 5.0), None),
            &mut p.clone(),
        );
        assert!(!has_key(&window_of(&ui, &p), k_close(TabId(12))));
        // Middle click closes it.
        let effects = ui.pointer(
            tab,
            &pointer(PointerPhase::Press, (5.0, 5.0), Some(PointerButton::Middle)),
            &mut p.clone(),
        );
        assert!(matches!(
            effects.first(),
            Some(Effect::Close { tab: TabId(12), .. })
        ));
    }

    #[test]
    fn the_registrable_domain_keeps_its_end_and_subdomains_give_way_from_the_left() {
        let hosts = [
            "http://docs.a-very-long-subdomain-chain.of-many-labels.github.com/",
            "http://github.com/",
            "http://a.long-registrable-name.example/",
        ];
        for url in hosts {
            for width in [240u16, 276, 420] {
                let (p, id) = page_tab(url);
                let mut ui = at_width(&p, width);
                ui.note_active(&p, Some(id));
                ui.set_cert_exception(true);
                let what = format!("{url} at {width}");
                assert_bar_fits(&ui, &p, &what);
                let tree = laid_out(window_of(&ui, &p), SIZE);
                let plate = rect_of(&tree, address::k_address());
                let site = rect_of(&tree, Key::named("address-site"));
                assert!(
                    inside(site, plate),
                    "{what}: site {site:?} leaves {plate:?}"
                );
                let shown = texts_of(&window_of(&ui, &p));
                let domain = url.trim_start_matches("http://").trim_end_matches('/');
                let domain: Vec<&str> = domain.rsplitn(3, '.').collect();
                let registrable = format!("{}.{}", domain[1], domain[0]);
                // Whole, or cut on the left when it is wider than the bar.
                let kept = |t: &String| {
                    *t == registrable
                        || t.strip_prefix('\u{2026}')
                            .is_some_and(|end| !end.is_empty() && registrable.ends_with(end))
                };
                assert!(shown.iter().any(kept), "{what}: {shown:?}");
            }
        }
    }

    #[test]
    fn the_address_is_edited_in_the_top_bar_and_escape_ends_it() -> Result<(), String> {
        let (mut ui, mut p) = railed();
        ui.click(address::k_address(), &mut p);
        let view = window_of(&ui, &p);
        let bar = node(&view, Key::named("frame-bar")).ok_or("no bar")?;
        for key in [
            address::k_address_field(),
            vault::k_vault_key(),
            address::k_shield(),
        ] {
            assert!(has_key(bar, key), "{key:?}");
        }
        assert!(ui.escape());
        assert!(!has_key(&window_of(&ui, &p), address::k_address_field()));
        Ok(())
    }
}

/// BER-3: the engine's area filled no width (0 × 266), so every page was
/// drawn 1 px wide and nothing showed, and the sidebar stopped at its
/// content's height.
#[test]
fn page_area_fills_the_plate() {
    let p = profile(2);
    let ui = Ui::new(&p);
    let page = view::raw_area(Key::named("page-area")).grow();
    let tree = laid_out(build(|cx| window::frame(&ui, &p, page, None, cx)), SIZE);
    let area = rect_of(&tree, Key::named("page-area"));
    let plate = rect_of(&tree, Key::named("page-frame"));
    let sidebar = rect_of(&tree, k_sidebar());
    // The sidebar's plate is as tall as the window allows.
    assert_eq!(sidebar.h, SIZE.1 - 2.0 * PLATE_GAP);
    assert!(
        area.w > SIZE.0 - sidebar.w - 4.0 * Theme::dark().spacing.sm,
        "{area:?}"
    );
    assert_eq!(area.h, plate.h);
    assert!(
        plate.h > SIZE.1 - 3.0 * Theme::dark().spacing.sm,
        "{plate:?}"
    );
}

fn find(v: &View, key: Key) -> Option<&View> {
    if v.key == key {
        return Some(v);
    }
    v.children.iter().find_map(|c| find(c, key))
}

/// The panels the window draws itself are the suite's liquid.
#[test]
fn the_downloads_panel_is_the_liquid_card() -> Result<(), String> {
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    ui.click(k_downloads(), &mut p);
    let view = window_of(&ui, &p);
    let card = find(&view, safety::k_panel()).ok_or("no panel")?;
    assert!(matches!(
        card.kind,
        celestina_ui::ViewKind::Box { haze: true, .. }
    ));
    assert!(card.frosted);
    Ok(())
}

/// BER-3: the "+" sat at the left of its hover circle.
#[test]
fn the_new_space_icon_is_centred_in_its_circle() {
    let p = profile(2);
    let ui = Ui::new(&p);
    let tree = laid_out(window_of(&ui, &p), SIZE);
    let circle = rect_of(&tree, k_add_space());
    let icon = rect_of(&tree, Key::named("add-icon"));
    assert_eq!(icon.x + icon.w / 2.0, circle.x + circle.w / 2.0);
    assert_eq!(icon.y + icon.h / 2.0, circle.y + circle.h / 2.0);
}

/// BER-3: Back and Forward stayed live with no history to walk.
#[test]
fn back_and_forward_follow_the_history() -> Result<(), String> {
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    let live = |ui: &Ui, p: &Profile, key: Key| -> Result<bool, String> {
        let view = window_of(ui, p);
        Ok(find(&view, key).ok_or("no button")?.interactive)
    };
    assert!(!live(&ui, &p, k_back())? && !live(&ui, &p, k_forward())?);
    assert!(ui.click(k_back(), &mut p).is_empty());
    assert!(ui.set_history(true, false));
    assert!(!ui.set_history(true, false));
    assert!(live(&ui, &p, k_back())? && !live(&ui, &p, k_forward())?);
    assert_eq!(ui.click(k_back(), &mut p), vec![Effect::Back]);
    assert!(ui.click(k_forward(), &mut p).is_empty());
    ui.mode = SidebarMode::Rail;
    assert!(live(&ui, &p, k_back())?);
    Ok(())
}

/// BER-3: a tab row showed the globe even once its page had an icon.
#[test]
fn a_tab_shows_its_page_icon_once_it_arrived() -> Result<(), String> {
    use celestina_app::controls::ImageHandle;
    use celestina_ui::ViewKind;
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    let _ = ui.click(k_new_tab(), &mut p);
    let tab = p.spaces[0].tabs.last().map(|t| t.id).ok_or("no tab")?;
    fn url_of(p: &mut Profile, tab: TabId) -> Option<&mut String> {
        p.spaces
            .iter_mut()
            .flat_map(|s| s.tabs.iter_mut())
            .find(|t| t.id == tab)
            .map(|t| &mut t.url)
    }
    *url_of(&mut p, tab).ok_or("no tab")? = "https://a.example/".to_owned();
    let icon_of = |ui: &Ui, p: &Profile| -> Result<bool, String> {
        let view = window_of(ui, p);
        let row = find(&view, k_tab(tab)).ok_or("no row")?;
        let icon = find(row, Key::named("tab-icon")).ok_or("no icon")?;
        Ok(matches!(icon.kind, ViewKind::Picture { .. }))
    };
    assert!(!icon_of(&ui, &p)?, "the globe before any icon");
    let mut next = 0;
    let mut upload = |_: &[u8], size| {
        next += 1;
        Some(ImageHandle {
            id: celestina_paint::PixmapId(next),
            size,
        })
    };
    let live = |t| t == tab;
    ui.favicons.arrived(tab, vec![0; 16 * 16 * 4], (16, 16));
    assert!(ui.favicons.upload(live, &mut upload).is_empty());
    assert!(icon_of(&ui, &p)?);
    // A newer icon replaces the old one, which is released.
    ui.favicons.arrived(tab, vec![0; 16 * 16 * 4], (16, 16));
    let released = ui.favicons.upload(live, &mut upload);
    assert_eq!(released.iter().map(|i| i.id.0).collect::<Vec<_>>(), vec![1]);
    // A page with no icon brings the globe back and releases the old one.
    ui.favicons.forget(tab);
    assert!(!icon_of(&ui, &p)?);
    let released = ui.favicons.upload(live, &mut upload);
    assert_eq!(released.iter().map(|i| i.id.0).collect::<Vec<_>>(), vec![2]);
    ui.favicons.arrived(tab, vec![0; 16 * 16 * 4], (16, 16));
    assert!(ui.favicons.upload(live, &mut upload).is_empty());
    // Home shows its own glyph, not the icon of the page before it.
    let before = std::mem::replace(
        url_of(&mut p, tab).ok_or("no tab")?,
        "about:blank".to_owned(),
    );
    assert!(!icon_of(&ui, &p)?, "the home glyph on the home page");
    *url_of(&mut p, tab).ok_or("no tab")? = before;
    // A closed tab's icon is released too.
    let released = ui.favicons.upload(|_| false, &mut upload);
    assert_eq!(released.iter().map(|i| i.id.0).collect::<Vec<_>>(), vec![3]);
    assert!(ui.favicons.of(tab).is_none());
    Ok(())
}

/// BER-6: the home page, its button and the sites it hides.
mod home_page {
    use berilo_core::{Bookmarks, History, HistoryEntry};
    use celestina_app::Rect;
    use celestina_ui::ListKey;

    use super::*;
    use crate::{address, home, suggestions, tabs};

    fn blank() -> (Profile, TabId) {
        let mut p = profile(1);
        p.spaces[0].tabs[0].url = "about:blank".to_owned();
        let id = p.spaces[0].tabs[0].id;
        (p, id)
    }

    fn home_ui(p: &Profile, id: TabId, hosts: &[&str]) -> Ui {
        let mut ui = Ui::new(p);
        ui.note_active(p, Some(id));
        ui.set_library(History::default(), Bookmarks::default());
        for (n, host) in hosts.iter().enumerate() {
            let mut e = HistoryEntry::new(100 + n as u64, format!("https://{host}/x"), "t");
            e.visits = 10 - n as u32;
            ui.note_visit(e);
        }
        ui
    }

    fn inside(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x - 0.5
            && inner.y >= outer.y - 0.5
            && inner.x + inner.w <= outer.x + outer.w + 0.5
            && inner.y + inner.h <= outer.y + outer.h + 0.5
    }

    /// Class: a layer placed on a whole box fills a further ancestor when the box is not positioned.
    #[test]
    fn the_state_layers_of_both_searches_stay_in_their_box() {
        let (p, id) = blank();
        let ui = home_ui(&p, id, &[]);
        let tree = laid_out(window_of(&ui, &p), SIZE);
        for key in [home::k_search(), address::k_address()] {
            for layer in ["wash", "edge"] {
                let layer = Key::named(&format!("{key:?}/{layer}"));
                assert_eq!(rect_of(&tree, layer), rect_of(&tree, key));
            }
        }
    }

    #[test]
    fn a_blank_front_tab_draws_home_and_a_web_tab_the_page() {
        let (mut p, id) = blank();
        let ui = home_ui(&p, id, &["a.example", "b.example"]);
        let view = window_of(&ui, &p);
        assert!(has_key(&view, home::k_search()));
        assert!(has_key(&view, home::k_site(0)) && has_key(&view, home::k_site(1)));
        assert!(!has_key(&view, home::k_site(2)));
        assert!(!has_key(&view, Key::named("page")));
        // Ajustes open wins over home.
        let mut open = home_ui(&p, id, &["a.example"]);
        open.toggle_settings();
        assert!(!has_key(&window_of(&open, &p), home::k_search()));
        // A web page shows the engine's area.
        p.spaces[0].tabs[0].url = "https://a.example/page".to_owned();
        let web = window_of(&ui, &p);
        assert!(!has_key(&web, home::k_search()));
        assert!(has_key(&web, Key::named("page")));
    }

    #[test]
    fn skeletons_show_until_the_library_arrives() {
        let (p, id) = blank();
        let mut ui = Ui::new(&p);
        ui.note_active(&p, Some(id));
        let view = window_of(&ui, &p);
        let skeletons = (0..8)
            .filter(|i| has_key(&view, Key::indexed("home-skeleton", *i)))
            .count();
        assert_eq!(skeletons, 8);
        assert!(!has_key(&view, home::k_site(0)));
        ui.set_library(History::default(), Bookmarks::default());
        assert!(!has_key(
            &window_of(&ui, &p),
            Key::indexed("home-skeleton", 0)
        ));
    }

    #[test]
    fn a_profile_without_history_says_so() {
        let (p, id) = blank();
        let ui = home_ui(&p, id, &[]);
        let texts = texts_of(&window_of(&ui, &p));
        assert!(texts.iter().any(|t| t == copy::HOME_EMPTY_TITLE));
        assert!(texts.iter().any(|t| t == copy::HOME_EMPTY_HINT));
    }

    #[test]
    fn a_new_tab_edits_in_the_page_and_the_sidebar_bar_rests() -> Result<(), String> {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        ui.note_active(&p, Some(TabId(10)));
        ui.set_library(History::default(), Bookmarks::default());
        let effects = ui.new_tab(&mut p);
        let tab = p.spaces[0].tabs.last().map(|t| t.id).ok_or("no tab")?;
        assert_eq!(
            effects,
            vec![Effect::Show(Some(tab)), Effect::FocusAddress(String::new())]
        );
        assert!(ui.address().editing && ui.address.place == crate::address::AddressPlace::Home);
        ui.note_active(&p, Some(tab));
        let view = window_of(&ui, &p);
        let field_in = |root: Key| -> Result<bool, String> {
            Ok(has_key(
                find(&view, root).ok_or("no root")?,
                address::k_address_field(),
            ))
        };
        assert!(field_in(home::k_search())?, "the field is in the page");
        assert!(!field_in(k_sidebar())?, "the sidebar's bar stays at rest");
        ui.mode = SidebarMode::Rail;
        let rail = window_of(&ui, &p);
        assert!(
            !has_key(
                find(&rail, Key::named("frame-bar")).ok_or("no bar")?,
                address::k_address_field()
            ),
            "the top bar stays at rest"
        );
        assert!(has_key(&rail, address::k_address_field()));
        Ok(())
    }

    #[test]
    fn the_home_button_and_alt_home_go_home() -> Result<(), String> {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        // No tab: a new tab.
        let effects = ui.click(k_home(), &mut p);
        assert!(matches!(
            &effects[..],
            [Effect::Show(Some(_)), Effect::FocusAddress(_)]
        ));
        // A web tab: about:blank in it.
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        ui.note_active(&p, Some(TabId(10)));
        assert_eq!(
            ui.click(k_home(), &mut p),
            vec![Effect::Navigate("about:blank".into())]
        );
        assert_eq!(
            ui.shortcut(Shortcut::Home, &mut p),
            vec![Effect::Navigate("about:blank".into())]
        );
        // The field takes the focus once the engine shows the blank page.
        assert!(ui.home_arrived(&p).is_empty());
        for tab in p.spaces.iter_mut().flat_map(|s| &mut s.tabs) {
            if tab.id == TabId(10) {
                tab.url = "about:blank".into();
            }
        }
        assert_eq!(
            ui.home_arrived(&p),
            vec![Effect::FocusAddress(String::new())]
        );
        assert!(ui.address.place == crate::address::AddressPlace::Home);
        assert!(ui.home_arrived(&p).is_empty(), "once");
        // A home tab: only the field.
        let (mut p, id) = blank();
        let mut ui = home_ui(&p, id, &[]);
        assert_eq!(
            ui.click(k_home(), &mut p),
            vec![Effect::FocusAddress(String::new())]
        );
        assert!(ui.address.place == crate::address::AddressPlace::Home);
        let all = Shortcut::all(&Default::default());
        let alt_home = all
            .iter()
            .find(|s| s.id == Shortcut::Home.id())
            .ok_or("no combo")?;
        assert!(alt_home.alt && !alt_home.ctrl && alt_home.keysym == 0xff50);
        assert_eq!(Shortcut::from_id(38), Some(Shortcut::Home));
        Ok(())
    }

    #[test]
    fn the_top_row_with_the_button_stays_inside_its_width() {
        let mut p = profile(1);
        p.name = "A profile with a very long name".to_owned();
        let ui = Ui::new(&p);
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let row = rect_of(&tree, Key::named("top-row"));
        assert_eq!(row.w, DEFAULT_WIDTH - PLATE_GAP - 2.0 * SIDE_PAD);
        let mut last_right = row.x;
        for key in [k_profile(), k_back(), k_forward(), k_reload(), k_home()] {
            let r = rect_of(&tree, key);
            assert!(inside(r, row), "{key:?} {r:?} leaves {row:?}");
            assert!(r.x >= last_right - 0.5, "{key:?} overlaps the one before");
            if key != k_profile() {
                assert_eq!(r.w, 32.0, "{key:?} was squeezed");
            }
            last_right = r.x + r.w;
        }
    }

    #[test]
    fn a_blank_tab_is_called_inicio_and_draws_the_home_glyph() -> Result<(), String> {
        let (p, id) = blank();
        let ui = home_ui(&p, id, &[]);
        let tab = p.tab(id).ok_or("no tab")?;
        assert_eq!(tabs::title_of(tab), copy::HOME);
        let view = window_of(&ui, &p);
        let row = find(&view, k_tab(id)).ok_or("no row")?;
        let icon = find(row, Key::named("tab-icon")).ok_or("no icon")?;
        assert!(format!("{:?}", icon.kind).contains("go-home"));
        assert!(texts_of(row).iter().any(|t| t == copy::HOME));
        Ok(())
    }

    #[test]
    fn hiding_a_site_fills_the_row_and_undo_and_restore_bring_it_back() {
        let (mut p, id) = blank();
        let hosts: Vec<String> = (0..9).map(|i| format!("s{i}.example")).collect();
        let refs: Vec<&str> = hosts.iter().map(String::as_str).collect();
        let mut ui = home_ui(&p, id, &refs);
        assert_eq!(ui.sites(&p).len(), 8);
        assert!(ui.click(home::k_hide(0), &mut p).is_empty());
        assert_eq!(p.settings.home_hidden, ["s0.example"]);
        let sites = ui.sites(&p);
        assert_eq!(sites.len(), 8);
        assert_eq!(sites[0].host, "s1.example");
        assert_eq!(sites[7].host, "s8.example", "the next site filled in");
        let posted = ui.outbox.as_ref().map(|(n, _)| n.text.as_str());
        assert_eq!(posted, Some(copy::HOME_REMOVED));
        assert_eq!(
            ui.take_notice().and_then(|(_, a)| a).map(|a| a.id),
            Some(UNDO_HIDE)
        );
        ui.event(&UiEvent::NoticeAction(UNDO_HIDE), &mut p);
        assert!(p.settings.home_hidden.is_empty());
        assert_eq!(ui.sites(&p)[0].host, "s0.example");
        // Two hidden, then Ajustes' button empties the list.
        ui.click(home::k_hide(0), &mut p);
        ui.click(home::k_hide(0), &mut p);
        assert_eq!(p.settings.home_hidden.len(), 2);
        ui.toggle_settings();
        ui.click(crate::prefs_ui::k_tab(3), &mut p);
        assert_eq!(
            ui.click(crate::prefs_ui::k_setting("home_restore"), &mut p),
            vec![Effect::SettingsAsk(Box::new(
                crate::prefs_ui::Event::Action(crate::prefs::ActionId::HomeRestore)
            ))]
        );
    }

    #[test]
    fn the_restore_button_is_dimmed_with_nothing_hidden() -> Result<(), String> {
        let (mut p, id) = blank();
        let mut ui = home_ui(&p, id, &["a.example"]);
        ui.toggle_settings();
        ui.click(crate::prefs_ui::k_tab(3), &mut p);
        let live = |ui: &Ui, p: &Profile| -> Result<bool, String> {
            let view = window_of(ui, p);
            Ok(find(&view, crate::prefs_ui::k_setting("home_restore"))
                .ok_or("no button")?
                .interactive)
        };
        assert!(!live(&ui, &p)?);
        p.settings.home_hidden.push("a.example".into());
        assert!(live(&ui, &p)?);
        Ok(())
    }

    #[test]
    fn a_tile_opens_its_site_and_a_middle_click_opens_it_in_a_new_tab() {
        let (mut p, id) = blank();
        let mut ui = home_ui(&p, id, &["a.example"]);
        assert_eq!(
            ui.click(home::k_site(0), &mut p),
            vec![Effect::Navigate("https://a.example/".into())]
        );
        let tabs = p.spaces[0].tabs.len();
        let effects = ui.event(&UiEvent::MiddleClick(home::k_site(0)), &mut p);
        assert!(matches!(&effects[..], [Effect::Show(Some(_))]));
        assert_eq!(p.spaces[0].tabs.len(), tabs + 1);
        assert_eq!(
            p.spaces[0].tabs.last().map(|t| t.url.as_str()),
            Some("https://a.example/")
        );
    }

    #[test]
    fn delete_hides_the_focused_tile_and_arrows_move_over_the_grid() {
        let (mut p, id) = blank();
        let hosts: Vec<String> = (0..6).map(|i| format!("s{i}.example")).collect();
        let refs: Vec<&str> = hosts.iter().map(String::as_str).collect();
        let mut ui = home_ui(&p, id, &refs);
        let key = |k| UiEvent::Key(home::k_site(1), k, celestina_ui::KeyMods::default());
        assert_eq!(
            ui.event(&key(ListKey::Right), &mut p),
            vec![Effect::FocusKey(home::k_site(2))]
        );
        assert_eq!(
            ui.event(&key(ListKey::Down), &mut p),
            vec![Effect::FocusKey(home::k_site(5))]
        );
        assert_eq!(
            ui.event(&key(ListKey::Up), &mut p),
            vec![Effect::FocusKey(home::k_search())]
        );
        ui.event(&key(ListKey::Delete), &mut p);
        assert_eq!(p.settings.home_hidden, ["s1.example"]);
    }

    #[test]
    fn suggestions_hang_under_the_home_field_as_wide_as_it() -> Result<(), String> {
        let (mut p, id) = blank();
        let mut ui = home_ui(&p, id, &["a.example"]);
        ui.click(home::k_search(), &mut p);
        ui.address_typed("fresas", &p);
        assert!(ui.suggestions_open());
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let field = rect_of(&tree, home::k_search());
        let card = rect_of(&tree, Key::named("suggestions"));
        assert_eq!(field.w, 560.0);
        assert_eq!(card.w, field.w);
        assert_eq!(card.x, field.x);
        assert_eq!(card.y, field.y + field.h + 8.0);
        assert_ne!(card.w, suggestions::WIDTH);
        Ok(())
    }
}

mod profile_dialog_tests {
    use super::*;
    use crate::profile_dialog::{k_profile_colour, DeleteOff};

    fn entry(id: &str, name: &str, colour: &str, elsewhere: bool) -> ProfileEntry {
        ProfileEntry {
            id: ProfileId(id.into()),
            name: name.into(),
            colour: colour.into(),
            elsewhere,
        }
    }

    /// `personal` is this window's; `work` is free; `shared` is open elsewhere.
    fn setup() -> (Profile, Ui) {
        let p = profile(1);
        let mut ui = Ui::new(&p);
        ui.set_profiles(vec![
            entry("personal", "Personal", "#8ee0b4", false),
            entry("work", "Work", "#6cabff", false),
            entry("shared", "Shared", "#f7b27f", true),
        ]);
        (p, ui)
    }

    /// Picks profile `row` under "Editar perfil" in the chip's menu.
    fn edit(ui: &mut Ui, p: &mut Profile, row: usize) -> Vec<Effect> {
        let items = dropdown(ui.click(k_profile(), p))
            .map(|m| m.1)
            .unwrap_or_default();
        let name = ui.profiles[row].name.clone();
        ui.menu_picked(index_of(&items, &name, 1), p)
    }

    fn new_profile(ui: &mut Ui, p: &mut Profile) -> Vec<Effect> {
        let items = dropdown(ui.click(k_profile(), p))
            .map(|m| m.1)
            .unwrap_or_default();
        ui.menu_picked(index_of(&items, copy::NEW_PROFILE, 0), p)
    }

    fn modal_texts(ui: &Ui) -> Vec<String> {
        let shown =
            build(|cx| window::modal(ui, cx).unwrap_or_else(|| view::col(Key::named("none"))));
        texts_of(&shown)
    }

    #[test]
    fn new_profile_opens_the_dialog_with_the_first_free_colour() {
        let (mut p, mut ui) = setup();
        assert_eq!(new_profile(&mut ui, &mut p), vec![Effect::OpenDialog]);
        // Blue and green are taken: the third colour is the first free one.
        assert_eq!(ui.profile_dialog().map(|d| d.colour), Some(2));
        assert_eq!(ui.profile_dialog().map(|d| d.editing.clone()), Some(None));
        assert_eq!(ui.dialog_initial(), Some(String::new()));
        let t = modal_texts(&ui);
        assert!(t.contains(&copy::NEW_PROFILE.to_owned()));
        assert!(!t.contains(&copy::DELETE_PROFILE.to_owned()));
        // A swatch click picks another colour.
        ui.click(k_profile_colour(4), &mut p);
        assert_eq!(ui.profile_dialog().map(|d| d.colour), Some(4));
    }

    #[test]
    fn the_menu_edits_a_profile_and_opens_another_in_a_window() -> Result<(), String> {
        let (mut p, mut ui) = setup();
        let (_, items) = dropdown(ui.click(k_profile(), &mut p))?;
        let window = index_of(&items, "Work", 2);
        assert_eq!(
            ui.menu_picked(window, &mut p),
            vec![Effect::NewWindow(ProfileId("work".into()))]
        );
        assert_eq!(edit(&mut ui, &mut p, 1), vec![Effect::OpenDialog]);
        let dialog = ui.profile_dialog().ok_or("no dialog")?;
        assert_eq!(dialog.editing, Some(ProfileId("work".into())));
        assert_eq!(dialog.colour, 0);
        assert_eq!(ui.dialog_initial(), Some("Work".to_owned()));
        assert!(modal_texts(&ui).contains(&copy::EDIT_PROFILE.to_owned()));
        Ok(())
    }

    #[test]
    fn an_edit_keeps_a_colour_off_the_palette() {
        let (mut p, mut ui) = setup();
        if let Some(entry) = ui.profiles.get_mut(1) {
            entry.colour = "#ff00aa".into();
        }
        edit(&mut ui, &mut p, 1);
        let effects = ui.submit_profile_dialog("Work");
        assert_eq!(
            effects,
            vec![Effect::EditProfile {
                id: ProfileId("work".into()),
                name: "Work".into(),
                colour: "#ff00aa".into(),
            }]
        );
    }

    #[test]
    fn delete_is_off_with_the_reason_for_an_open_profile() {
        let (mut p, mut ui) = setup();
        for (row, why, reason) in [
            (0, DeleteOff::Here, copy::DELETE_OFF_HERE),
            (2, DeleteOff::Elsewhere, copy::DELETE_OFF_ELSEWHERE),
        ] {
            edit(&mut ui, &mut p, row);
            assert_eq!(ui.profile_dialog().and_then(|d| d.delete_off), Some(why));
            assert!(modal_texts(&ui).contains(&reason.to_owned()));
            assert!(ui.click(k_dialog_delete(), &mut p).is_empty());
            assert!(ui.profile_dialog().is_some_and(|d| !d.confirm));
            ui.escape();
        }
        // A profile nobody shows can be deleted: no reason line, the confirm opens.
        edit(&mut ui, &mut p, 1);
        let t = modal_texts(&ui);
        assert!(!t.contains(&copy::DELETE_OFF_HERE.to_owned()));
        assert!(!t.contains(&copy::DELETE_OFF_ELSEWHERE.to_owned()));
        assert_eq!(
            ui.click(k_dialog_delete(), &mut p),
            vec![Effect::OpenDialog]
        );
        assert!(ui.profile_dialog().is_some_and(|d| d.confirm));
    }

    #[test]
    fn a_click_in_the_name_field_keeps_the_dialog_open() {
        let (mut p, mut ui) = setup();
        edit(&mut ui, &mut p, 1);
        let click = UiEvent::Click(k_dialog_name());
        assert!(ui.event(&click, &mut p).is_empty());
        assert!(ui.profile_dialog().is_some());
        // Enter in the field still submits.
        assert_eq!(
            ui.event(&UiEvent::Activate(k_dialog_name()), &mut p),
            vec![Effect::SubmitDialog]
        );
        ui.escape();
        ui.click(k_add_space(), &mut p);
        assert!(ui.event(&click, &mut p).is_empty());
        assert!(ui.dialog().is_some());
        assert_eq!(
            ui.event(&UiEvent::Activate(k_dialog_name()), &mut p),
            vec![Effect::SubmitDialog]
        );
    }

    #[test]
    fn the_confirm_starts_on_cancel_and_enter_cancels() {
        let (mut p, mut ui) = setup();
        edit(&mut ui, &mut p, 1);
        assert_eq!(ui.dialog_focus(), None);
        ui.click(k_dialog_delete(), &mut p);
        assert_eq!(ui.dialog_focus(), Some(k_dialog_cancel()));
        assert_eq!(ui.dialog_initial(), None);
        let t = modal_texts(&ui);
        assert!(t.contains(&copy::delete_title("Work")));
        assert!(t.contains(&copy::DELETE_LEAD.to_owned()));
        assert!(t.contains(&copy::DELETE_KEPT.to_owned()));
        for line in copy::DELETE_LOST {
            assert!(t.contains(&line.to_owned()));
        }
        // Enter on the focused «Cancelar» closes without deleting.
        let effects = ui.event(&UiEvent::Activate(k_dialog_cancel()), &mut p);
        assert!(effects.is_empty() && ui.profile_dialog().is_none());
        // Escape cancels too.
        edit(&mut ui, &mut p, 1);
        ui.click(k_dialog_delete(), &mut p);
        ui.event(&UiEvent::Escape, &mut p);
        assert!(ui.profile_dialog().is_none());
        // Only the delete button deletes.
        edit(&mut ui, &mut p, 1);
        ui.click(k_dialog_delete(), &mut p);
        assert_eq!(
            ui.click(k_dialog_delete(), &mut p),
            vec![Effect::DeleteProfile(ProfileId("work".into()))]
        );
        assert!(ui.profile_dialog().is_none());
    }

    #[test]
    fn a_duplicate_name_keeps_the_dialog_open_with_its_error() {
        let (mut p, mut ui) = setup();
        new_profile(&mut ui, &mut p);
        assert!(ui.submit_dialog("   ", &mut p).is_empty());
        assert!(modal_texts(&ui).contains(&copy::NAME_MISSING.to_owned()));
        assert!(ui.submit_dialog(" wORK ", &mut p).is_empty());
        assert!(ui.profile_dialog().is_some());
        assert!(modal_texts(&ui).contains(&copy::name_taken("Work")));
        assert_eq!(
            ui.submit_dialog(" Fresh ", &mut p),
            vec![Effect::CreateProfile {
                name: "Fresh".into(),
                colour: "#f3cf8e".into()
            }]
        );
        assert!(ui.profile_dialog().is_none());
        // Editing may keep its own name.
        edit(&mut ui, &mut p, 1);
        ui.click(k_profile_colour(3), &mut p);
        assert_eq!(
            ui.submit_dialog("WORK", &mut p),
            vec![Effect::EditProfile {
                id: ProfileId("work".into()),
                name: "WORK".into(),
                colour: "#f7b27f".into()
            }]
        );
    }
}

/// BER-7: the home page's sites can be turned off.
mod home_sites {
    use super::*;
    use crate::home;
    use berilo_core::{Bookmarks, History, HistoryEntry};

    fn home_profile() -> (Profile, Ui) {
        let mut p = profile(1);
        p.spaces[0].tabs[0].url = "about:blank".to_owned();
        let mut ui = Ui::new(&p);
        ui.note_active(&p, Some(p.spaces[0].tabs[0].id));
        ui.set_library(History::default(), Bookmarks::default());
        ui.note_visit(HistoryEntry::new(1, "https://a.example/x", "a"));
        (p, ui)
    }

    #[test]
    fn turning_the_sites_off_leaves_home_with_its_search_field_alone() {
        let (p, mut ui) = home_profile();
        assert!(has_key(&window_of(&ui, &p), home::k_site(0)));
        ui.set_settings_values(crate::prefs::Settings {
            home_sites: false,
            ..Default::default()
        });
        let view = window_of(&ui, &p);
        assert!(has_key(&view, home::k_search()));
        assert!(!has_key(&view, home::k_site(0)));
        assert!(!texts_of(&view).contains(&copy::HOME_EMPTY_TITLE.to_owned()));
        assert!(ui.sites(&p).is_empty());
    }
}

#[test]
fn bytes_use_a_decimal_comma() {
    assert_eq!(crate::copy::bytes(1_200_000_000), "1,2 GB");
    assert_eq!(crate::copy::bytes(744_000_000), "744 MB");
    assert_eq!(crate::copy::bytes(212_000), "212 KB");
    let progress = crate::copy::dl_live_progress;
    assert_eq!(progress(1_100_000_000, 2_900_000_000), "1,1 de 2,9 GB");
    assert_eq!(progress(744_000_000, 2_900_000_000), "744 MB de 2,9 GB");
}

/// BER-10: a press on a panel's own text went to the page under it.
#[test]
fn a_panel_over_the_page_keeps_the_pointer() -> Result<(), String> {
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    ui.click(k_downloads(), &mut p);
    let tree = laid_out(window_of(&ui, &p), SIZE);
    let panel = rect_of(&tree, safety::k_panel());
    let now = std::time::Instant::now() + std::time::Duration::from_secs(1);
    let page = rect_of(&tree, crate::page_key());
    let mut over_page = 0;
    for x in [
        panel.x + 3.0,
        panel.x + panel.w / 2.0,
        panel.x + panel.w - 3.0,
    ] {
        for y in [
            panel.y + 3.0,
            panel.y + panel.h / 2.0,
            panel.y + panel.h - 3.0,
        ] {
            over_page += usize::from(page.contains(x, y));
            assert_eq!(tree.raw_area_at(x, y, now), None, "at {x},{y}");
        }
    }
    assert!(over_page > 0, "the panel lies over the page");
    Ok(())
}

mod behaviour {
    use super::*;
    use crate::prefs::{
        AfterClose, CompactDelay, Density, HomeCount, NewTab, PinColumns, Settings, Side,
        SuggestCount,
    };

    fn set(ui: &mut Ui, change: impl FnOnce(&mut Settings)) {
        let mut values = Settings::default();
        change(&mut values);
        ui.set_settings_values(values);
    }

    fn opened() -> (Ui, Profile) {
        let p = profile(2);
        let mut ui = Ui::new(&p);
        ui.note_active(&p, Some(TabId(10)));
        (ui, p)
    }

    fn url_of(p: &Profile, effects: &[Effect]) -> String {
        match effects.first() {
            Some(Effect::Show(Some(id))) => p.tab(*id).map(|t| t.url.clone()).unwrap_or_default(),
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn a_new_tab_shows_what_is_set() {
        for (new_tab, url, home) in [
            (NewTab::Home, "about:blank", true),
            (NewTab::Blank, "about:blank", false),
            (NewTab::Address, "https://mine.example/", false),
        ] {
            let (mut ui, mut p) = opened();
            set(&mut ui, |s| {
                s.new_tab = new_tab;
                s.new_tab_address = "https://mine.example/".into();
            });
            let effects = ui.new_tab(&mut p);
            assert_eq!(url_of(&p, &effects), url, "{new_tab:?}");
            let Some(Effect::Show(Some(id))) = effects.first() else {
                return;
            };
            ui.note_active(&p, Some(*id));
            assert_eq!(ui.is_home(&p), home, "{new_tab:?}");
        }
    }

    #[test]
    fn closing_returns_to_the_last_shown_tab_only_when_set() {
        for (after_close, next) in [(AfterClose::Neighbour, 12), (AfterClose::LastUsed, 10)] {
            let (mut ui, p) = opened();
            set(&mut ui, |s| s.after_close = after_close);
            ui.note_active(&p, Some(TabId(11)));
            assert_eq!(
                ui.close_tab(&p, TabId(11)),
                vec![Effect::Close {
                    tab: TabId(11),
                    next: Some(TabId(next))
                }]
            );
        }
    }

    #[test]
    fn the_wheel_and_the_swipe_do_nothing_when_off() {
        let (mut ui, p) = opened();
        assert!(!ui.tab_wheel(1.0, 0.0, &p).is_empty());
        assert!(!ui.scroll(400.0, 0.0, &p).is_empty());
        set(&mut ui, |s| {
            s.wheel_tabs = false;
            s.swipe_spaces = false;
        });
        assert!(ui.tab_wheel(1.0, 0.0, &p).is_empty());
        assert!(ui.scroll(400.0, 0.0, &p).is_empty());
    }

    #[test]
    fn the_sidebar_and_its_edge_move_to_the_right() {
        let (mut ui, p) = opened();
        for side in [Side::Left, Side::Right] {
            set(&mut ui, |s| s.sidebar_side = side);
            let tree = laid_out(window_of(&ui, &p), SIZE);
            let bar = rect_of(&tree, k_sidebar());
            let page = rect_of(&tree, Key::named("page-frame"));
            assert_eq!(bar.x > page.x, side == Side::Right, "{bar:?} {page:?}");
        }
        ui.set_mode(SidebarMode::Compact);
        ui.page_width = 1000.0;
        assert!(!ui.page_pointer(2.0));
        assert!(ui.page_pointer(998.0));
        let tree = laid_out(window_of(&ui, &p), SIZE);
        assert!(rect_of(&tree, Key::named("compact-overlay")).x > SIZE.0 / 2.0);
    }

    #[test]
    fn density_and_pin_columns_shape_the_sidebar() {
        let (mut ui, mut p) = opened();
        for id in [10, 11, 12] {
            p.pin_tab(TabId(id));
        }
        p.pin_tab(TabId(20));
        for (density, height, columns) in [
            (Density::Normal, 36.0, PinColumns::Five),
            (Density::Compact, 30.0, PinColumns::Three),
        ] {
            set(&mut ui, |s| {
                s.density = density;
                s.pin_columns = columns;
            });
            assert_eq!(ui.tab_row_height(), height);
            let tree = laid_out(window_of(&ui, &p), SIZE);
            let first = rect_of(&tree, k_pin(TabId(10)));
            let last = rect_of(&tree, k_pin(TabId(20)));
            assert_eq!(first.y == last.y, columns == PinColumns::Five);
            assert_eq!(first.h, ui.pin_height());
        }
    }

    #[test]
    fn the_compact_sidebar_takes_the_set_time_to_come_in() {
        let (mut ui, _p) = opened();
        set(&mut ui, |s| s.compact_delay = CompactDelay::None);
        ui.set_mode(SidebarMode::Compact);
        ui.page_pointer(1.0);
        assert_eq!(
            compact::slide_time(&ui, std::time::Duration::ZERO),
            std::time::Duration::ZERO
        );
    }

    #[test]
    fn home_lists_as_many_sites_as_set() {
        use berilo_core::HistoryEntry;
        let (mut ui, p) = opened();
        for n in 0..20 {
            ui.note_visit(HistoryEntry::new(
                100 + n,
                format!("https://s{n}.example/"),
                format!("s{n}"),
            ));
        }
        for count in [HomeCount::Four, HomeCount::Twelve] {
            set(&mut ui, |s| s.home_count = count);
            assert_eq!(ui.sites(&p).len(), count.number());
        }
        set(&mut ui, |s| s.home_sites = false);
        assert!(ui.sites(&p).is_empty());
    }

    #[test]
    fn suggestions_follow_the_sources_and_the_total() {
        let (mut ui, mut p) = opened();
        for n in 0..12u64 {
            p.spaces[0].tabs.push(Tab::new(
                TabId(100 + n),
                format!("https://word{n}.example/"),
            ));
        }
        let rows = |ui: &mut Ui| {
            ui.begin_editing(String::new(), crate::address::AddressPlace::Home);
            ui.address_typed("word", &p);
            ui.address().items().len()
        };
        set(&mut ui, |s| s.suggest_count = SuggestCount::Five);
        assert_eq!(rows(&mut ui), 3);
        set(&mut ui, |s| s.suggest_count = SuggestCount::Twelve);
        assert_eq!(rows(&mut ui), 6);
        set(&mut ui, |s| s.suggest_tabs = false);
        assert_eq!(rows(&mut ui), 1);
    }

    #[test]
    fn a_link_waits_for_a_profile() {
        let (mut ui, mut p) = opened();
        ui.profiles = vec![ProfileEntry {
            id: ProfileId("trabajo".into()),
            name: "Trabajo".into(),
            colour: "#8ee0b4".into(),
            elsewhere: false,
        }];
        ui.ask_link("https://a.example/x".into());
        let sheet =
            build(|cx| window::modal(&ui, cx).unwrap_or_else(|| view::col(Key::named("none"))));
        let texts = texts_of(&sheet);
        assert!(texts.contains(&copy::LINK_TITLE.to_owned()) && texts.contains(&"Trabajo".into()));
        assert_eq!(
            ui.click(Key::indexed("link-profile", 0), &mut p),
            vec![Effect::OpenLinks(ProfileId("trabajo".into()))]
        );
        assert_eq!(ui.take_links(), ["https://a.example/x"]);
    }
}
