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
    build(|cx| window::frame(ui, profile, view::col(Key::named("page")).grow(), cx))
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
    let ui = Ui::new(&p);
    let (visible, hidden) = ui.bottom_row(&p);
    assert_eq!((visible.len(), hidden), (5, 6));
    let view = window_of(&ui, &p);
    assert!(texts_of(&view).contains(&"+6".to_owned()));
    // The active space beyond the first five stays visible, so one fewer hides.
    let mut ui = Ui::new(&p);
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
    assert_eq!(rect_of(&tree, k_sidebar()).w, DEFAULT_WIDTH);
    assert_eq!(rect_of(&tree, Key::named("top-row")).h, TOP_ROW);
    assert_eq!(rect_of(&tree, Key::named("address")).h, ADDRESS_HEIGHT);
    assert_eq!(rect_of(&tree, k_tab(TabId(11))).h, TAB_ROW);
    assert_eq!(rect_of(&tree, k_pin(TabId(1))).h, PIN_HEIGHT);
    assert_eq!(rect_of(&tree, k_header()).h, SPACE_HEADER);
    assert_eq!(rect_of(&tree, Key::named("bottom-row")).h, BOTTOM_ROW);
    assert_eq!(rect_of(&tree, k_chip(SpaceId(1))).w, SPACE_CHIP);
    let page = rect_of(&tree, Key::named("page-plate"));
    assert_eq!(page.x, DEFAULT_WIDTH);
    assert_eq!(rect_of(&tree, Key::named("profile-line")).w, PROFILE_LINE);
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
    for s in Shortcut::all() {
        assert!(Shortcut::from_id(s.id).is_some(), "id {}", s.id);
    }
    assert_eq!(Shortcut::all().len(), 14 + 18);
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
        downloads::Row,
        guard::{Sheet, SheetId, SheetKind, ShieldInfo},
        prompts::{PromptId, PromptKind},
        ui::safety::{k_dl_action, SheetButton, SheetChoice},
    };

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
                has_key(&window_of(&ui, &p), crate::ui::safety::k_sheet()),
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

    #[test]
    fn the_shield_menu_asks_the_window() -> Result<(), String> {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        let info = |site: &str| ShieldInfo {
            site: site.into(),
            blocking_off: false,
            dark_off: true,
        };
        ui.set_shield(Some(info("example.org")));
        let shield = UiEvent::Click(crate::ui::address::k_shield());
        let (anchor, items) = dropdown(ui.event(&shield, &mut p))?;
        assert_eq!(anchor, crate::ui::address::k_shield());
        assert_eq!(
            labels(&items),
            ["example.org", copy::SHIELD_BLOCKING, copy::SHIELD_DARK]
        );
        assert_eq!(items[1].kind, MenuItemKind::Choice { current: true });
        assert_eq!(items[2].kind, MenuItemKind::Choice { current: false });
        assert_eq!(ui.menu_picked(1, &mut p), vec![Effect::BlockingOff(true)]);
        ui.event(&shield, &mut p);
        assert_eq!(ui.menu_picked(2, &mut p), vec![Effect::DarkOff(false)]);
        // The page moved on under the open menu: the choice is dropped.
        ui.event(&shield, &mut p);
        ui.set_shield(Some(info("other.example")));
        assert!(ui.menu_picked(1, &mut p).is_empty());
        Ok(())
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
        ui.event(&UiEvent::Click(crate::ui::k_downloads()), &mut p);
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
fn print_has_its_own_shortcut() {
    let mut p = profile(1);
    let mut ui = Ui::new(&p);
    assert_eq!(ui.shortcut(Shortcut::Print, &mut p), vec![Effect::Print]);
    assert!(Shortcut::all()
        .iter()
        .any(|s| s.id == Shortcut::Print.id() && s.ctrl && s.keysym == u32::from(b'p')));
    let mut ids: Vec<u16> = Shortcut::all().iter().map(|s| s.id).collect();
    ids.sort_unstable();
    ids.dedup();
    // Vault has two key combinations on one id.
    assert_eq!(ids.len(), Shortcut::all().len() - 1);
}

mod settings_page {
    use super::*;
    use crate::settings_io::{DownloadsTo, SleepAfter};
    use settings::{
        AddedLine, InstallShown, PackageRow, PackagesShown, PermLine, SubPage, UpdateShown,
        VaultOff, VaultSettingsShown,
    };

    fn opened() -> (Ui, Profile) {
        let mut p = profile(1);
        let mut ui = Ui::new(&p);
        assert_eq!(ui.click(k_settings(), &mut p), vec![Effect::Settings]);
        (ui, p)
    }

    /// BER-3: Ajustes drew as a small card at the plate's corner; it fills
    /// the plate beside the profile's line.
    #[test]
    fn the_page_fills_the_plate() {
        let (ui, p) = opened();
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let page = rect_of(&tree, Key::named("settings-page"));
        let plate = rect_of(&tree, Key::named("page-frame"));
        assert_eq!((page.w, page.h), (plate.w - PROFILE_LINE, plate.h));
        assert!(plate.h > SIZE.1 - 3.0 * window::PAGE_INSET, "{plate:?}");
    }

    fn shown_texts(ui: &Ui, p: &Profile) -> Vec<String> {
        texts_of(&window_of(ui, p))
    }

    fn goes_to(ui: &mut Ui, p: &mut Profile, sub: SubPage) {
        let at = SubPage::ALL.iter().position(|s| *s == sub).unwrap_or(0);
        assert!(ui.click(settings::k_tab(at), p).is_empty());
        assert_eq!(ui.settings_page(), Some(sub));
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

    #[test]
    fn the_gear_opens_general_and_closes_it() {
        let (mut ui, mut p) = opened();
        assert_eq!(ui.settings_page(), Some(SubPage::General));
        has_all(
            &shown_texts(&ui, &p),
            &[
                copy::SETTINGS_GENERAL,
                copy::SETTINGS_VAULT,
                copy::SETTINGS_PACKAGES,
                copy::SETTINGS_IMPORT,
                "Ajustes \u{b7} General",
            ],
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
        goes_to(&mut ui, &mut p, SubPage::Import);
        assert_eq!(
            ui.settings_page(),
            Some(SubPage::Import),
            "its own list keeps it open"
        );
    }

    #[test]
    fn general_shows_the_approved_texts_and_the_engine_notice_only_when_old() {
        let (mut ui, p) = opened();
        let texts = shown_texts(&ui, &p);
        has_all(
            &texts,
            &[
                "BUSCADOR",
                copy::SET_SEARCH,
                "DuckDuckGo",
                "PESTA\u{d1}AS",
                copy::SET_SLEEP_AFTER,
                "15 min",
                "1 h",
                "4 h",
                "nunca",
                "DESCARGAS",
                copy::SET_DOWNLOADS_FOLDER,
                copy::SET_DOWNLOADS_ASK,
                "NAVEGADOR",
                copy::SET_DEFAULT_BROWSER,
                copy::SET_MAKE_DEFAULT,
                copy::SET_DNS,
                copy::DNS_CLOUDFLARE,
            ],
        );
        assert!(!texts.iter().any(|t| t.starts_with("Motor sin actualizar")));
        ui.set_engine_weeks(Some(7));
        ui.set_default_browser(Some(true));
        let texts = shown_texts(&ui, &p);
        has_all(
            &texts,
            &[
                "Motor sin actualizar desde hace 7 semanas",
                copy::SET_IS_DEFAULT,
            ],
        );
        assert!(!texts.contains(&copy::SET_MAKE_DEFAULT.to_owned()));
    }

    #[test]
    fn general_choices_become_effects_and_steer_the_address_bar() {
        let (mut ui, mut p) = opened();
        let sleep = celestina_app::controls::segment_key(&Key::named("settings-sleep"), 3);
        let effects = ui.click(sleep, &mut p);
        let want = crate::settings_io::Settings {
            sleep: SleepAfter::Never,
            ..Default::default()
        };
        assert_eq!(effects, vec![Effect::SettingsChanged(want)]);
        let effects = click(&mut ui, &mut p, "settings-downloads-ask");
        assert!(
            matches!(&effects[..], [Effect::SettingsChanged(s)] if s.downloads == DownloadsTo::Ask)
        );
        let menu = click(&mut ui, &mut p, "settings-engine");
        assert!(
            matches!(&menu[..], [Effect::Menu(_, items)] if items.len() == berilo_core::omnibox::ENGINES.len())
        );
        let effects = ui.menu_picked(1, &mut p);
        assert!(matches!(&effects[..], [Effect::SettingsChanged(s)] if s.engine == "g"));
        assert_eq!(ui.address().engine.keyword, "g");
        assert_eq!(
            click(&mut ui, &mut p, "settings-default-browser"),
            vec![Effect::DefaultBrowser]
        );
    }

    #[test]
    fn the_address_bar_names_the_page() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, SubPage::Packages);
        assert!(shown_texts(&ui, &p).contains(&"Ajustes \u{b7} Paquetes".to_owned()));
    }

    #[test]
    fn the_vault_page_shows_each_state() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, SubPage::Vault);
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
            lock_minutes: 15,
        }));
        has_all(
            &shown_texts(&ui, &p),
            &[
                "Conectada como ana@ejemplo.es",
                copy::SET_VAULT_LOCK_AFTER,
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
    fn disconnect_needs_two_clicks() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, SubPage::Vault);
        ui.set_vault_settings(Some(VaultSettingsShown::Connected {
            email: "ana@ejemplo.es".into(),
            lock_minutes: 15,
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
        goes_to(&mut ui, &mut p, SubPage::General);
        goes_to(&mut ui, &mut p, SubPage::Vault);
        assert!(
            click(&mut ui, &mut p, "settings-vault-disconnect").is_empty(),
            "the first click asks again"
        );
    }

    #[test]
    fn vault_clicks_become_effects() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, SubPage::Vault);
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
            lock_minutes: 15,
        }));
        assert_eq!(
            click(&mut ui, &mut p, "settings-vault-lock-now"),
            vec![Effect::VaultLockNow]
        );
        assert!(matches!(
            &click(&mut ui, &mut p, "settings-vault-lock-after")[..],
            [Effect::Menu(..)]
        ));
        assert_eq!(ui.menu_picked(4, &mut p), vec![Effect::VaultLockAfter(60)]);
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
        goes_to(&mut ui, &mut p, SubPage::Vault);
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
        goes_to(&mut ui, &mut p, SubPage::Packages);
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

    /// The window for `ui`, built for `theme` at `size`.
    fn window_at(ui: &Ui, p: &Profile, theme: &Theme, size: (f32, f32)) -> View {
        let tree = Tree::new(true, theme);
        let look = SurfaceLook {
            theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        ControlSurface::new().build(&look, &tree, Instant::now(), |cx| {
            window::frame(ui, p, view::col(Key::named("page")).grow(), cx)
        })
    }

    #[test]
    fn every_page_fits() {
        use berilo_core::import::Browser;
        use celestina_app::controls::testing::fit::{
            check_fit as check, FitFault, FIT_RADII, FIT_SIZES,
        };
        use celestina_app::modal::DialogSize;

        // Exempt: the settings page's Canvas fill sits in `page-frame`, which
        // clips it to its own 20 px radius; the check measures the fill's
        // square corners, not that clip.
        let check_fit = |build: &dyn Fn(&Theme, (f32, f32)) -> View, size, radius| {
            let mut faults = check(build, size, radius);
            faults.retain(
                |f| !matches!(f, FitFault::InCorner(k, _) if *k == Key::named("settings-page")),
            );
            faults
        };

        let mut p = profile(2);

        let browsing = Ui::new(&p);
        let mut pages = vec![("browser".to_string(), browsing)];
        for sub in SubPage::ALL {
            let (mut ui, mut q) = opened();
            goes_to(&mut ui, &mut q, sub);
            if sub == SubPage::Packages {
                ui.set_packages(packages());
            }
            pages.push((format!("{sub:?}"), ui));
        }

        let mut welcome = Ui::new(&p);
        welcome.show_import(vec![
            found(Browser::Zen, 3, 2, 40),
            found(Browser::Floorp, 0, 1, 5),
        ]);
        let mut space = Ui::new(&p);
        space.click(k_add_space(), &mut p);
        let (mut package, mut q) = opened();
        goes_to(&mut package, &mut q, SubPage::Packages);
        let mut shown = packages();
        shown.install = Some(install(false, true));
        package.set_packages(shown);

        let sheet = DialogSize::Sheet {
            max: super::super::settings::packages::SHEET_MAX,
            inset: super::super::settings::packages::SHEET_INSET,
        };
        let theme = Theme::dark();
        for size in FIT_SIZES {
            for radius in FIT_RADII {
                for (name, ui) in &pages {
                    let build = |theme: &Theme, size| window_at(ui, &p, theme, size);
                    assert_eq!(
                        check_fit(&build, size, radius),
                        vec![],
                        "{name} at {size:?} radius {radius}"
                    );
                }
                for (name, ui, card) in [
                    ("welcome", &welcome, DialogSize::XWide.width(size.0, &theme)),
                    ("space", &space, DialogSize::Wide.width(size.0, &theme)),
                    ("package", &package, sheet.width(size.0, &theme)),
                ] {
                    let build = |theme: &Theme, size| dialog_at(ui, theme, size);
                    assert_eq!(
                        check_fit(&build, size, radius),
                        vec![],
                        "{name} at {size:?} radius {radius}"
                    );
                    let tree = laid_out(dialog_at(ui, &theme, size), size);
                    let seen = rect_of(&tree, Key::named("app-modal-card"));
                    assert_eq!(seen.w, card, "{name} at {size:?}");
                }
            }
        }
    }

    #[test]
    fn the_install_sheet_shows_what_the_package_asks() {
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, SubPage::Packages);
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
        goes_to(&mut ui, &mut p, SubPage::Packages);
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
    fn import_rows_import_again() {
        use berilo_core::import::Browser;
        let (mut ui, mut p) = opened();
        goes_to(&mut ui, &mut p, SubPage::Import);
        has_all(
            &shown_texts(&ui, &p),
            &[
                "DESDE OTROS NAVEGADORES",
                copy::IMPORT_ROW_ZEN,
                copy::IMPORT_ROW_FLOORP,
                copy::SET_IMPORT_AGAIN,
                copy::SET_IMPORT_NOTE,
            ],
        );
        assert_eq!(
            ui.click(Key::indexed("settings-import-again", 0), &mut p),
            vec![Effect::ImportRun(vec![Browser::Zen])]
        );
        assert_eq!(
            ui.click(Key::indexed("settings-import-again", 1), &mut p),
            vec![Effect::ImportRun(vec![Browser::Floorp])]
        );
    }
}

/// The sidebar's width, the rail, the handle and the address row (BER-2).
mod sidebar_width {
    use berilo_core::SidebarLayout;
    use celestina_app::Rect;
    use celestina_ui::UiEvent;

    use super::*;
    use crate::ui::{
        rail,
        resize::{Grip, PIN_OUT, RAIL_IN, RAIL_OUT, TO_RAIL},
    };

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
                // On a second line the text has the whole width.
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
            assert_bar_fits(&ui, &p, &format!("long host with sharing at {width}"));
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
    fn the_rail_is_64_px_with_44_px_tiles_and_the_page_after_it() {
        let (ui, p) = railed();
        let tree = laid_out(window_of(&ui, &p), SIZE);
        assert_eq!(rect_of(&tree, k_sidebar()).w, 64.0);
        assert_eq!(rect_of(&tree, Key::named("page-plate")).x, 64.0);
        assert_eq!(rect_of(&tree, Key::named("page-frame")).x, 64.0 + 8.0);
        for key in [
            k_profile(),
            address::k_address(),
            k_pin(TabId(1)),
            k_tab(TabId(11)),
            k_new_tab(),
            k_header(),
        ] {
            assert_eq!(rect_of(&tree, key).w, 44.0, "{key:?}");
        }
        assert_eq!(
            sheets::page_rect(&ui, SIZE).x,
            72.0,
            "sheets measure from the rail's edge"
        );
    }

    #[test]
    fn a_rail_tab_asks_for_a_beside_label_and_shows_its_cross_on_hover() {
        let (mut ui, p) = railed();
        let tab = k_tab(TabId(12));
        let rest = window_of(&ui, &p);
        assert!(!has_key(&rest, k_close(TabId(12))));
        assert!(node(&rest, tab).is_some_and(|v| v.label.as_ref().is_some_and(|l| l.is_beside())));
        ui.pointer(
            tab,
            &pointer(PointerPhase::Enter, (5.0, 5.0), None),
            &mut p.clone(),
        );
        assert!(has_key(&window_of(&ui, &p), k_close(TabId(12))));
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
    fn the_registrable_domain_is_never_cut_and_subdomains_give_way_from_the_left() {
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
                assert!(shown.contains(&registrable), "{what}: {shown:?}");
            }
        }
    }

    #[test]
    fn the_rail_keeps_the_share_stop_and_the_shield_reachable() {
        let (mut ui, mut p) = railed();
        ui.safety.share_active = true;
        let tree = laid_out(window_of(&ui, &p), SIZE);
        for key in [address::k_share_stop(), address::k_shield()] {
            assert!(rect_of(&tree, key).w > 0.0, "{key:?}");
        }
        // The floating card carries the key and the shield as the bar does.
        ui.click(address::k_address(), &mut p);
        let view = window_of(&ui, &p);
        let card = node(&view, Key::named("rail-address"));
        assert!(card.is_some_and(|c| {
            has_key(c, vault::k_vault_key()) && has_key(c, address::k_shield())
        }));
    }

    #[test]
    fn the_address_floats_beside_the_rail_and_escape_closes_it() {
        let (mut ui, mut p) = railed();
        assert!(!has_key(&window_of(&ui, &p), Key::named("rail-address")));
        ui.click(address::k_address(), &mut p);
        let tree = laid_out(window_of(&ui, &p), SIZE);
        let card = rect_of(&tree, Key::named("rail-address"));
        assert_eq!(
            (card.x, card.w),
            (rail::float_origin().0, rail::FLOAT_WIDTH)
        );
        assert_eq!(card.x, 72.0);
        assert!(tree.node_by_key(address::k_address_field()).is_some());
        assert!(ui.escape());
        assert!(!has_key(&window_of(&ui, &p), Key::named("rail-address")));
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
    let tree = laid_out(build(|cx| window::frame(&ui, &p, page, cx)), SIZE);
    let area = rect_of(&tree, Key::named("page-area"));
    let plate = rect_of(&tree, Key::named("page-frame"));
    let sidebar = rect_of(&tree, k_sidebar());
    // The sidebar took its content's height too (the bar beside it).
    assert_eq!(sidebar.h, SIZE.1);
    assert!(
        area.w > SIZE.0 - sidebar.w - 3.0 * window::PAGE_INSET,
        "{area:?}"
    );
    assert_eq!(area.h, plate.h);
    assert!(plate.h > SIZE.1 - 3.0 * window::PAGE_INSET, "{plate:?}");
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
    use crate::ui::{address, home, suggestions, tabs};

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
        assert!(ui.address().editing && ui.address.in_page);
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
            !has_key(&rail, Key::named("rail-address")),
            "no floating card"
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
        assert!(ui.address.in_page);
        assert!(ui.home_arrived(&p).is_empty(), "once");
        // A home tab: only the field.
        let (mut p, id) = blank();
        let mut ui = home_ui(&p, id, &[]);
        assert_eq!(
            ui.click(k_home(), &mut p),
            vec![Effect::FocusAddress(String::new())]
        );
        assert!(ui.address.in_page);
        let all = Shortcut::all();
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
        assert_eq!(row.w, DEFAULT_WIDTH - 2.0 * SIDE_PAD);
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
        ui.click(home::k_restore(), &mut p);
        assert!(p.settings.home_hidden.is_empty());
    }

    #[test]
    fn the_restore_button_is_dimmed_with_nothing_hidden() -> Result<(), String> {
        let (mut p, id) = blank();
        let mut ui = home_ui(&p, id, &["a.example"]);
        ui.toggle_settings();
        let live = |ui: &Ui, p: &Profile| -> Result<bool, String> {
            let view = window_of(ui, p);
            Ok(find(&view, home::k_restore())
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
    use crate::ui::profile_dialog::{k_profile_colour, DeleteOff};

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
    use crate::ui::home;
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
    fn turning_the_sites_off_leaves_home_with_its_search_field_alone() -> Result<(), String> {
        let (mut p, mut ui) = home_profile();
        assert!(has_key(&window_of(&ui, &p), home::k_site(0)));
        p.settings.home_hidden.push("b.example".into());
        ui.toggle_settings();
        let restore_live = |ui: &Ui, p: &Profile| -> Result<bool, String> {
            Ok(find(&window_of(ui, p), home::k_restore())
                .ok_or("no button")?
                .interactive)
        };
        assert!(restore_live(&ui, &p)?);
        ui.click(home::k_sites_switch(), &mut p);
        assert!(p.settings.hide_home_sites);
        assert!(
            !restore_live(&ui, &p)?,
            "restore stays live with the sites off"
        );
        ui.toggle_settings();
        let view = window_of(&ui, &p);
        assert!(has_key(&view, home::k_search()));
        assert!(!has_key(&view, home::k_site(0)));
        assert!(!texts_of(&view).contains(&copy::HOME_EMPTY_TITLE.to_owned()));
        assert!(ui.sites(&p).is_empty());
        ui.click(home::k_sites_switch(), &mut p);
        assert!(!p.settings.hide_home_sites);
        Ok(())
    }
}

#[test]
fn bytes_use_a_decimal_comma() {
    assert_eq!(crate::copy::bytes(1_200_000_000), "1,2 GB");
    assert_eq!(crate::copy::bytes(744_000_000), "744 MB");
    assert_eq!(crate::copy::bytes(212_000), "212 KB");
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
    let page = rect_of(&tree, crate::window::page_key());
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
