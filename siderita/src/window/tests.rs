//! The window's tests: layout and state are pure; the views are built through
//! the real control surface and laid out with the fixed-advance measure.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use celestina_app::{
    controls::testing::{laid_out, rect_of, texts},
    ControlSurface, Key, SurfaceLook, UiEvent, View, ViewCx,
};
use celestina_paint::Theme;
use celestina_ui::{TextFit, Tree, ViewKind};

use super::{
    bar, capsule, card, info,
    layout::{search_width, Layout, LayoutInput},
    side, tabs,
    views::{self, Entry, EntryKind, SortField},
    Location, Window,
};
use crate::copy;

fn build(size: (f32, f32), window: &Window) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        window.view(cx)
    })
}

fn has(tree: &Tree, key: Key) -> bool {
    tree.node_by_key(key).is_some()
}

fn input(size: (f32, f32)) -> LayoutInput {
    LayoutInput {
        size,
        metrics: Theme::dark().metrics,
        tabs: false,
        context: false,
        details: false,
        info_height: 80.0,
        search_expanded: false,
        search_shown: None,
    }
}

fn file(path: &str, size: u64) -> Entry {
    let mut entry = Entry::new(path, EntryKind::File);
    entry.size = size;
    entry
}

fn folder(path: &str) -> Entry {
    Entry::new(path, EntryKind::Folder)
}

#[test]
fn side_panel_hides_under_820() {
    let window = Window::new();
    let narrow = window.layout((819.0, 720.0));
    assert!(narrow.side.is_none() && narrow.info.is_none());
    assert_eq!(narrow.doc.x, 12.0);
    let wide = window.layout((820.0, 720.0));
    assert_eq!(
        wide.side.map(|r| (r.x, r.y, r.w)),
        Some((12.0, 48.0, 220.0))
    );
    // 12 from the bottom edge and under the side panel.
    assert_eq!(wide.info.map(|r| r.y + r.h), Some(720.0 - 12.0));
    assert_eq!(wide.side.map(|r| r.y + r.h + 12.0), wide.info.map(|r| r.y));
    assert_eq!(wide.doc.x, 252.0);
    // The views follow: the panel is in the tree at 1120 and not at 800.
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    assert!(has(&tree, side::panel_key()) && has(&tree, info::key()));
    let tree = laid_out(build((800.0, 720.0), &window), (800.0, 720.0));
    assert!(!has(&tree, side::panel_key()) && !has(&tree, info::key()));
    // The panel's rect in the tree is the layout's.
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    let rect = rect_of(&tree, side::panel_key());
    assert_eq!((rect.x, rect.y, rect.w), (12.0, 48.0, 220.0));
}

#[test]
fn the_pills_sit_under_the_fixed_bar() {
    let layout = Layout::new(input((1120.0, 720.0)));
    assert_eq!(layout.doc.y, 48.0);
    assert_eq!(layout.bar.y - layout.doc.y, 12.0);
    assert_eq!(layout.card.y, layout.doc.y);
    assert_eq!(layout.card.y + layout.card.h, layout.doc.y + layout.doc.h);
    assert_eq!((layout.bar.h, layout.search_pill.h), (36.0, 36.0));
    // The side panel starts under the bar too, and the pills do not move
    // when the list scrolls.
    assert_eq!(layout.side.map(|r| r.y), Some(48.0));
    let window = Window::new();
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    assert_eq!(rect_of(&tree, bar::path_pill_key()).y, 48.0 + 12.0);
}

#[test]
fn title_is_in_the_bar() {
    let window = Window::new();
    let size = (1120.0, 720.0);
    let view = build(size, &window);
    let mut words = Vec::new();
    texts(&view, &mut words);
    // The brand, the title and the count; no upper-case heading node.
    assert!(words.contains(&copy::APP_NAME.to_owned()), "{words:?}");
    assert!(words.contains(&"Inicio".to_owned()), "{words:?}");
    assert!(words.contains(&copy::items_count(0)), "{words:?}");
    assert!(!words.contains(&"INICIO".to_owned()), "{words:?}");
    let tree = laid_out(view, size);
    assert!(!has(&tree, Key::named("siderita-heading-text-Inicio")));
    assert!(has(&tree, Key::named("siderita-heading-title-Inicio")));
    assert!(has(&tree, Key::named("siderita-heading-status")));
    let bar = rect_of(&tree, Key::named("siderita-topbar"));
    assert_eq!((bar.y, bar.h), (0.0, 48.0));
    // Without the side panel the bar carries the title alone.
    let narrow = (800.0, 720.0);
    let mut words = Vec::new();
    texts(&build(narrow, &window), &mut words);
    assert!(words.contains(&"Inicio".to_owned()));
    assert!(!words.contains(&copy::APP_NAME.to_owned()));
}

#[test]
fn sidebar_uses_shared_metrics() {
    use celestina_tokens::generated::control;
    let mut window = Window::new();
    window.side = side::SideData::catalogue(std::path::Path::new("/home/x"));
    let wide = window.layout((1120.0, 720.0));
    let side = wide.side.map(|r| (r.x, r.w));
    assert_eq!(side.map(|(x, w)| x + w), Some(control::SIDEBAR_WIDTH));
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    assert_eq!(
        rect_of(&tree, side::panel_key()).x + rect_of(&tree, side::panel_key()).w,
        control::SIDEBAR_WIDTH
    );
    // A section's label is the shared group label.
    assert!(has(
        &tree,
        Key::named(&format!(
            "siderita-nav-group-{}",
            side::Section::Places as u64
        ))
    ));
}

#[test]
fn crumbs_start_left() {
    let mut window = Window::new();
    window.location = Location::Folder(PathBuf::from("/home/u/docs"));
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    let pill = rect_of(&tree, bar::path_pill_key());
    let first = rect_of(&tree, bar::crumb_key(0));
    assert!(first.x - pill.x <= 16.0, "{first:?} {pill:?}");
}

#[test]
fn search_pill_expands_to_its_rule() {
    assert_eq!(search_width(828.0, false, 36.0), 36.0);
    assert_eq!(search_width(828.0, true, 36.0), 348.0);
    // 360 caps it; W - 188 wins in a narrow bar; the pill's height is the floor.
    assert_eq!(search_width(1000.0, true, 36.0), 360.0);
    assert_eq!(search_width(300.0, true, 36.0), 112.0);
    assert_eq!(search_width(200.0, true, 36.0), 36.0);
    let mut open = input((1120.0, 720.0));
    open.search_expanded = true;
    let layout = Layout::new(open);
    assert_eq!(layout.search_pill.w, 347.0);
    assert_eq!(
        layout.search_pill.x + layout.search_pill.w,
        layout.bar.x + layout.bar.w
    );
    // The path pill takes the rest less 8, never under 180.
    assert_eq!(
        layout.path_pill.w,
        layout.search_pill.x - 8.0 - layout.bar.x
    );
    // The views: collapsed it holds one button, expanded a field and two.
    let mut window = Window::new();
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    assert_eq!(rect_of(&tree, bar::search_pill_key()).w, 36.0);
    assert!(!has(&tree, Key::named("siderita-search-field")));
    window.handle(&UiEvent::Click(bar::search_button_key()));
    assert!(window.search.expanded);
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    assert_eq!(rect_of(&tree, bar::search_pill_key()).w, 347.0);
    assert!(has(&tree, Key::named("siderita-search-field")));
    assert!(has(&tree, bar::search_clear_key()));
    // Escape clears nothing here, so the second one folds it.
    window.handle(&UiEvent::Escape);
    assert!(!window.search.expanded);
}

#[test]
fn details_header_sorts() {
    let mut window = Window::new();
    window.mode = views::ViewMode::Details;
    window.entries = vec![
        file("/tmp/b.txt", 300),
        file("/tmp/a.txt", 900),
        folder("/tmp/dir"),
        file("/tmp/c.txt", 100),
    ];
    let names = |w: &Window| w.listed().iter().map(|e| e.name()).collect::<Vec<_>>();
    // Folders first, then by name.
    assert_eq!(names(&window), ["dir", "a.txt", "b.txt", "c.txt"]);
    let layout = window.layout((1120.0, 720.0));
    assert_eq!(layout.details.map(|r| r.h), Some(29.0));
    let view = build((1120.0, 720.0), &window);
    let mut found = Vec::new();
    texts(&view, &mut found);
    for label in SortField::ALL.map(SortField::label) {
        assert!(found.iter().any(|t| t == label), "no header {label}");
    }
    // A click on the size cell orders by size, a second one reverses it.
    window.handle(&UiEvent::Click(views::header_key(SortField::Size)));
    assert_eq!(names(&window), ["dir", "c.txt", "b.txt", "a.txt"]);
    window.handle(&UiEvent::Click(views::header_key(SortField::Size)));
    assert_eq!(names(&window), ["dir", "a.txt", "b.txt", "c.txt"]);
    assert!(!window.sort.ascending);
    // Another cell starts ascending.
    window.handle(&UiEvent::Click(views::header_key(SortField::Name)));
    assert!(window.sort.ascending && window.sort.field == SortField::Name);
    // The list view has no header.
    window.mode = views::ViewMode::List;
    assert!(window.layout((1120.0, 720.0)).details.is_none());
    // The view menu reaches the same state.
    let items = capsule::view_menu(window.mode, window.sort);
    assert_eq!(items.len(), 11);
    window.menu_picked(7);
    assert_eq!(window.sort.field, SortField::Date);
    window.menu_picked(10);
    assert!(!window.sort.ascending);
    window.menu_picked(3);
    assert_eq!(window.mode, views::ViewMode::Details);
}

#[test]
fn the_info_panel_follows_the_selection() {
    let mut window = Window::new();
    let mut note = file("/tmp/notas.md", 1_468_006);
    note.modified = Some(1_785_268_260);
    let mut gone = file("/tmp/viejo.txt", 12);
    gone.deleted = Some(1_785_268_260);
    window.entries = vec![note, file("/tmp/b", 10), folder("/tmp/dir")];
    window.location = Location::Folder(PathBuf::from("/tmp"));
    // Nothing selected: the count, and the direct size once counted.
    let none = window.info();
    assert_eq!(none.heading, "Carpeta");
    assert_eq!(none.primary, "3 elementos");
    assert!(none.lines.is_empty());
    window.direct_size = Some(1_288_490_189);
    assert_eq!(window.info().lines, ["Directo 1.2 GiB"]);
    // One selected.
    window.select_only(&PathBuf::from("/tmp/notas.md"));
    let one = window.info();
    assert_eq!(one.heading, "Elemento");
    assert_eq!(one.primary, "notas.md");
    assert_eq!(
        one.lines,
        [
            copy::KIND_FILE,
            "1.4 MiB",
            &copy::date_compact(28, 7, 2026, 19, 51)
        ]
    );
    // A folder has no size line.
    window.select_only(&PathBuf::from("/tmp/dir"));
    assert_eq!(window.info().lines, ["Carpeta"]);
    // Several.
    window.selected.insert(PathBuf::from("/tmp/b"));
    let many = window.info();
    assert_eq!(many.heading, copy::INFO_SELECTION);
    assert_eq!(many.primary, "2 seleccionados");
    assert!(many.lines.is_empty());
    // Locations name the heading when nothing is selected, and the trash
    // shows the deletion date.
    window.selected.clear();
    for (location, heading) in [
        (Location::Trash, "Papelera"),
        (Location::Recent, "Recientes"),
        (Location::Search { query: "a".into() }, copy::INFO_SEARCH),
    ] {
        window.location = location;
        assert_eq!(window.info().heading, heading);
        assert!(window.info().lines.is_empty(), "no direct size here");
    }
    window.location = Location::Trash;
    window.entries = vec![gone];
    window.select_only(&PathBuf::from("/tmp/viejo.txt"));
    assert_eq!(
        window.info().lines[2],
        copy::date_compact(28, 7, 2026, 19, 51)
    );
    // One entry reads as `1 elemento`.
    window.selected.clear();
    assert_eq!(window.info().primary, "1 elemento");
    // The panel is taller with more lines, and its view shows them.
    assert!(info::height(3) > info::height(0));
    window.select_only(&PathBuf::from("/tmp/viejo.txt"));
    let view = build((1120.0, 720.0), &window);
    let mut found = Vec::new();
    texts(&view, &mut found);
    assert!(found.iter().any(|t| t == "ELEMENTO"));
    assert!(found.iter().any(|t| t == "viejo.txt"));
}

#[test]
fn tabs_show_from_two() {
    let mut window = Window::new();
    assert!(!tabs::visible(1) && tabs::visible(2));
    assert!(window.layout((1120.0, 720.0)).tabs.is_none());
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    assert!(!has(&tree, tabs::strip_key()));
    let before = window.layout((1120.0, 720.0)).card.y;
    window.handle(&UiEvent::Click(tabs::new_key()));
    assert_eq!(window.tabs.len(), 2);
    let layout = window.layout((1120.0, 720.0));
    assert_eq!(layout.tabs.map(|r| r.h), Some(36.0));
    assert_eq!(layout.tabs.map(|r| r.y), Some(layout.bar.y + 36.0 + 8.0));
    // The list moves down by 8 + 36.
    assert_eq!(layout.card.y, before);
    assert_eq!(
        layout.list.y,
        Layout::new(input((1120.0, 720.0))).list.y + 8.0 + 36.0
    );
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    assert!(has(&tree, tabs::strip_key()) && has(&tree, tabs::tab_key(1)));
    assert!(has(&tree, tabs::close_key(0)) && has(&tree, tabs::new_key()));
    // Chips are 110 to 200 wide.
    assert_eq!(tabs::chip_width(828.0, 2), 200.0);
    assert_eq!(tabs::chip_width(300.0, 4), 110.0);
    // Closing back to one hides the strip.
    window.handle(&UiEvent::Click(tabs::close_key(1)));
    assert!(window.layout((1120.0, 720.0)).tabs.is_none());
    // The context header pushes the list down by 8 + 40 and shows the
    // pill the location asks for.
    window.location = Location::Recent;
    let recent = window.layout((1120.0, 720.0));
    assert_eq!(recent.context.map(|r| r.h), Some(40.0));
    let pill = card::context(&window.location, 0, Default::default(), false);
    assert_eq!(pill.map(|c| c.text), Some(copy::recent_pill(0)));
}

#[test]
fn hidden_entries_dim_and_cut_entries_italic() {
    let hidden = file("/tmp/.oculto", 1);
    let plain = file("/tmp/visible", 1);
    assert_eq!(views::row_look(&plain, false).opacity, 1.0);
    assert_eq!(views::row_look(&hidden, false).opacity, 0.5);
    let cut = views::row_look(&plain, true);
    assert_eq!((cut.opacity, cut.italic), (0.4, true));
    assert!(!views::row_look(&hidden, false).italic);
    assert_eq!(views::row_look(&hidden, true).opacity, 0.4);
    // Hidden entries are not listed until the toggle is on, then dimmed.
    let mut window = Window::new();
    window.entries = vec![hidden.clone(), plain.clone()];
    window.cut.insert(PathBuf::from("/tmp/visible"));
    assert_eq!(window.listed().len(), 1);
    window.handle(&UiEvent::Click(capsule::hidden_key()));
    assert!(window.show_hidden);
    assert_eq!(window.listed().len(), 2);
    let view = build((1120.0, 720.0), &window);
    let opacity_of = |key: Key| {
        fn find(view: &View, key: Key) -> Option<f32> {
            if view.key == key {
                return Some(view.opacity);
            }
            view.children.iter().find_map(|c| find(c, key))
        }
        find(&view, key)
    };
    assert_eq!(opacity_of(views::slot_key(&hidden.path)), Some(0.5));
    assert_eq!(opacity_of(views::slot_key(&plain.path)), Some(0.4));
    // The capsule's toggle follows: `eye` while hidden ones are shown.
    assert!(window.show_hidden);
}

#[test]
fn sizes_and_dates_use_todays_formats() {
    assert_eq!(views::format_size(812), "812 B");
    assert_eq!(views::format_size(1_468_006), "1.4 MiB");
    assert_eq!(views::format_size(0), "0 B");
    assert_eq!(views::format_date(1_785_268_260, 0), "2026-07-28 19:51");
    assert_eq!(
        views::format_date_compact(1_785_268_260, 3600),
        copy::date_compact(28, 7, 2026, 20, 51)
    );
}

#[test]
fn every_icon_control_of_the_window_has_a_label() {
    use celestina_app::controls::icon_labels;
    let mut window = Window::new();
    window.tabs.push(tabs::Tab::default());
    window.mode = views::ViewMode::Details;
    window.size_card_open = true;
    window.search.expanded = true;
    window.side = side::SideData::catalogue(std::path::Path::new("/home/x"));
    window.side.volumes.push(side::Volume {
        row: side::SideRow {
            label: "Datos".to_owned(),
            icon: "hard-drive",
            target: Location::Folder(PathBuf::from("/mnt/datos")),
        },
        mounted: true,
        device: "/dev/sdb1".to_owned(),
        system: false,
        can_label: true,
    });
    window.entries = vec![file("/tmp/a", 1), folder("/tmp/b")];
    for location in [Location::Home, Location::Trash, Location::Recent] {
        window.location = location;
        let found = icon_labels(&build((1120.0, 720.0), &window));
        assert!(
            found.unlabelled.is_empty(),
            "unlabelled: {:?}",
            found.unlabelled
        );
        assert!(found.labelled > 6);
    }
}

#[test]
fn the_search_waits_220_ms_before_it_becomes_a_query() {
    let mut pill = bar::SearchPill::default();
    let start = Instant::now();
    pill.edit("abc".to_owned(), start);
    assert!(pill.pending());
    assert_eq!(pill.take_due(start + Duration::from_millis(219)), None);
    assert_eq!(
        pill.take_due(start + Duration::from_millis(220)),
        Some("abc".to_owned())
    );
    assert!(!pill.pending());
    // A newer edit restarts the wait; emptying the field cancels it.
    pill.edit("a".to_owned(), start);
    pill.edit("ab".to_owned(), start + Duration::from_millis(200));
    assert_eq!(pill.take_due(start + Duration::from_millis(300)), None);
    pill.edit(String::new(), start + Duration::from_millis(310));
    assert!(!pill.pending());
}

#[test]
fn the_side_panel_scrolls_over_its_rows() {
    let mut window = Window::new();
    window.side = side::SideData::catalogue(std::path::Path::new("/home/x"));
    let row = side::row_key(side::Section::Places, 0);
    assert!(side::owns(&window.side, row));
    assert!(!side::owns(&window.side, Key::named("elsewhere")));
    let before = window.scroll().offset();
    window.handle(&UiEvent::Scroll(row, 0.0, 80.0));
    // The list did not take it.
    assert_eq!(window.scroll().offset(), before);
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    assert!(has(&tree, side::scroll_key()));
}

fn files(count: usize) -> Vec<Entry> {
    (0..count)
        .map(|i| file(&format!("/tmp/f{i:02}"), 1))
        .collect()
}

fn key_event(key: celestina_ui::ListKey) -> UiEvent {
    UiEvent::Key(views::list_key(), key, celestina_ui::KeyMods::default())
}

fn grid_window(count: usize) -> Window {
    let mut window = Window::new();
    window.mode = views::ViewMode::Grid;
    window.entries = files(count);
    window.size.set((1120.0, 720.0));
    window
}

fn pointer(phase: celestina_ui::PointerPhase, pos: (f32, f32), ctrl: bool) -> UiEvent {
    UiEvent::Pointer(
        views::background_key(),
        celestina_ui::PointerEvent {
            phase,
            pos,
            button: Some(celestina_ui::PointerButton::Left),
            mods: celestina_ui::KeyMods { shift: false, ctrl },
            clicks: 1,
        },
    )
}

#[test]
fn grid_cursor_moves_in_2d() {
    use celestina_ui::ListKey::{Down, End, Home, Left, Right, Up};
    let mut window = grid_window(40);
    let width = window.layout((1120.0, 720.0)).list.w;
    let cols = views::GRID.columns(width);
    assert!(cols > 2, "a 1120 px window holds several columns");
    let at = |window: &Window| {
        window
            .cursor_path()
            .map(|p| p.to_string_lossy().into_owned())
    };
    let name = |i: usize| Some(format!("/tmp/f{i:02}"));

    window.handle(&key_event(Down));
    assert_eq!(at(&window), name(0));
    window.handle(&key_event(Right));
    assert_eq!(at(&window), name(1));
    window.handle(&key_event(Down));
    assert_eq!(at(&window), name(1 + cols), "Down moves a whole row");
    window.handle(&key_event(Left));
    assert_eq!(at(&window), name(cols));
    window.handle(&key_event(Up));
    assert_eq!(at(&window), name(0));
    // Up from the first row stays; the selection follows the cursor.
    let stay = window.handle(&key_event(Up));
    assert!(!stay.redraw);
    assert_eq!(window.selected.len(), 1);
    window.handle(&key_event(End));
    assert_eq!(at(&window), name(39));
    window.handle(&key_event(Home));
    assert_eq!(at(&window), name(0));
}

#[test]
fn a_grid_name_takes_two_lines_and_is_cut_in_the_middle() {
    let view = build((900.0, 720.0), &grid_window(1));
    let fit = find(&view, Key::named("siderita-cell-name")).map(|node| match &node.kind {
        ViewKind::Text { fit, .. } => *fit,
        _ => TextFit::Natural,
    });
    assert_eq!(fit, Some(TextFit::WrapMiddle { max_lines: 2 }));
}

#[test]
fn the_grid_lists_cells_and_a_blank_row_for_the_capsule() {
    let window = grid_window(7);
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    let width = window.layout((1120.0, 720.0)).list.w;
    let layout = views::GRID;
    let cols = layout.columns(width);
    let size = layout.cell_size(width);
    assert_eq!(
        size.1,
        (size.0 * 132.0 / 104.0).round(),
        "cells keep their 104 ÷ 132 shape as the width stretches"
    );
    assert!(size.0 >= 104.0);
    let first = rect_of(&tree, views::slot_key(&PathBuf::from("/tmp/f00")));
    let next = rect_of(&tree, views::slot_key(&PathBuf::from("/tmp/f01")));
    assert_eq!((first.w, first.h), size);
    assert_eq!(next.x - first.x, size.0);
    if 7 > cols {
        let below = rect_of(
            &tree,
            views::slot_key(&PathBuf::from(format!("/tmp/f{:02}", cols))),
        );
        assert_eq!(below.y - first.y, size.1);
    }
    // The background area sits in the list's scroll area, under its rows.
    assert!(has(&tree, views::background_key()));
}

#[test]
fn grid_fills_the_row() {
    for width in [900.0_f32, 1100.0, 1700.0, 2400.0] {
        let cols = views::GRID.columns(width);
        let size = views::GRID.cell_size(width);
        assert!(size.0 <= 144.0, "{width}: {size:?}");
        let short = width - cols as f32 * size.0;
        // Held at the maximum only at two columns; otherwise the floor to a
        // whole pixel leaves under one pixel per column.
        assert!(
            short < cols as f32 || size.0 == 144.0,
            "{width}: {cols} cells of {} leave {short}",
            size.0
        );
    }
}

#[test]
fn tile_scales_with_the_cell() {
    assert_eq!(views::cell_tile(104.0), (72.0, 54.0));
    assert_eq!(views::cell_tile(144.0), (100.0, 75.0));
    let window = grid_window(3);
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    let width = window.layout((1120.0, 720.0)).list.w;
    let cell = views::GRID.cell_size(width);
    let tile = rect_of(&tree, Key::named("siderita-cell-tile"));
    let side = views::cell_tile(cell.0).0;
    assert!(cell.0 > 104.0, "{cell:?}");
    assert_eq!((tile.w, tile.h), (side, side));
}

#[test]
fn band_over_the_grid_selects_and_a_plain_click_clears() {
    use celestina_ui::PointerPhase::{Drag, Press, Release};
    let mut window = grid_window(40);
    let width = window.layout((1120.0, 720.0)).list.w;
    let size = views::GRID.cell_size(width);
    // From the second row's blank margin, across the first two cells.
    let start = (size.0 * 0.5, size.1 + 2.0);
    window.handle(&pointer(Press, start, false));
    window.handle(&pointer(Drag, (start.0 + 2.0, start.1 + 1.0), false));
    assert!(window.selected.is_empty(), "under 4 px it is still a click");
    window.handle(&pointer(Drag, (size.0 * 1.5, 40.0), false));
    let names: Vec<_> = window
        .selected
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    assert!(names.contains(&"/tmp/f00".to_owned()) && names.contains(&"/tmp/f01".to_owned()));
    window.handle(&pointer(Release, (size.0 * 1.5, 40.0), false));
    assert!(window.band.is_none() && !window.selected.is_empty());
    // A press and release with no drag clears the selection ...
    window.handle(&pointer(Press, (1.0, 1.0), false));
    window.handle(&pointer(Release, (1.0, 1.0), false));
    assert!(window.selected.is_empty());
    // ... but not with Ctrl held.
    window.select_only(&PathBuf::from("/tmp/f03"));
    window.handle(&pointer(Press, (1.0, 1.0), true));
    window.handle(&pointer(Release, (1.0, 1.0), true));
    assert_eq!(window.selected.len(), 1);
}

#[test]
fn a_press_that_starts_a_band_gives_the_keys_to_the_list() {
    use celestina_ui::PointerPhase::Press;
    let mut window = grid_window(40);
    let press = window.handle(&pointer(Press, (1.0, 1.0), false));
    assert!(press.focus_list, "Supr and F2 act on what the band selects");
}

#[test]
fn the_band_scrolls_the_grid_past_the_edge() {
    use celestina_ui::PointerPhase::{Drag, Press};
    let mut window = grid_window(200);
    let area = window.layout((1120.0, 720.0)).list;
    window.handle(&pointer(Press, (1.0, 1.0), false));
    window.handle(&pointer(Drag, (60.0, area.h + 20.0), false));
    assert!(window.band.as_ref().is_some_and(|b| b.live()));
    let before = window.selected.len();
    assert!(window.band_scrolled(), "past the bottom edge it scrolls");
    assert!(window.selected.len() >= before);
    window.handle(&pointer(Drag, (60.0, area.h / 2.0), false));
    assert!(!window.band_scrolled(), "inside the card it does not");
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

#[test]
fn the_background_area_lies_between_the_wheel_catcher_and_the_rows() {
    // The catcher is interactive and, drawn last, would take every press no
    // row takes: the band's area has to come after it and before the rows.
    for mode in [views::ViewMode::List, views::ViewMode::Grid] {
        let mut window = Window::new();
        window.mode = mode;
        window.entries = files(5);
        let root = build((1120.0, 720.0), &window);
        let scroll = find(&root, views::list_key());
        let order: Vec<Key> = scroll
            .map(|v| v.children.iter().map(|c| c.key).collect())
            .unwrap_or_default();
        assert_eq!(order.get(1), Some(&views::background_key()), "{mode:?}");
        assert_eq!(
            order.first(),
            Some(&celestina_app::wheel_key(views::list_key()))
        );
    }
}

fn selected_names(window: &Window) -> Vec<String> {
    window
        .selected
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

const CTRL: celestina_ui::KeyMods = celestina_ui::KeyMods {
    shift: false,
    ctrl: true,
};
const SHIFT: celestina_ui::KeyMods = celestina_ui::KeyMods {
    shift: true,
    ctrl: false,
};

#[test]
fn ctrl_click_toggles() {
    for mode in [views::ViewMode::List, views::ViewMode::Grid] {
        let mut window = grid_window(10);
        window.mode = mode;
        let path = |i: usize| PathBuf::from(format!("/tmp/f{i:02}"));
        window.click_entry(&path(2), celestina_ui::KeyMods::default());
        window.click_entry(&path(5), CTRL);
        assert_eq!(
            selected_names(&window),
            ["/tmp/f02", "/tmp/f05"],
            "{mode:?}"
        );
        window.click_entry(&path(2), CTRL);
        assert_eq!(selected_names(&window), ["/tmp/f05"], "{mode:?}");
        assert_eq!(window.cursor_path(), Some(path(2)));
        // A plain click goes back to one.
        window.click_entry(&path(7), celestina_ui::KeyMods::default());
        assert_eq!(selected_names(&window), ["/tmp/f07"]);
    }
}

#[test]
fn shift_click_selects_the_range() {
    for mode in [views::ViewMode::List, views::ViewMode::Grid] {
        let mut window = grid_window(10);
        window.mode = mode;
        let path = |i: usize| PathBuf::from(format!("/tmp/f{i:02}"));
        window.click_entry(&path(6), celestina_ui::KeyMods::default());
        window.click_entry(&path(3), SHIFT);
        assert_eq!(
            selected_names(&window),
            ["/tmp/f03", "/tmp/f04", "/tmp/f05", "/tmp/f06"],
            "{mode:?}"
        );
        // The anchor stays: another Shift click re-ranges from f06.
        window.click_entry(&path(8), SHIFT);
        assert_eq!(
            selected_names(&window),
            ["/tmp/f06", "/tmp/f07", "/tmp/f08"]
        );
        // Ctrl and Shift add the range to what is there.
        window.click_entry(&path(0), CTRL);
        window.click_entry(
            &path(2),
            celestina_ui::KeyMods {
                shift: true,
                ctrl: true,
            },
        );
        assert_eq!(
            selected_names(&window),
            ["/tmp/f00", "/tmp/f01", "/tmp/f02", "/tmp/f06", "/tmp/f07", "/tmp/f08"]
        );
    }
}

#[test]
fn the_grid_footer_is_the_capsules_room_and_no_more() {
    let window = grid_window(40);
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    let width = window.layout((1120.0, 720.0)).list.w;
    let layout = views::GRID;
    let (cols, size) = (layout.columns(width), layout.cell_size(width));
    let first = rect_of(&tree, views::slot_key(&PathBuf::from("/tmp/f00")));
    // Only the rows in view are built, so the footer sits after the spacer
    // that stands for the rows below: content = rows * 132 + 60.
    let footer = rect_of(&tree, Key::named("siderita-grid-footer"));
    assert_eq!(footer.h, super::layout::footer(36.0));
    assert_eq!(footer.y - first.y, (40usize.div_ceil(cols)) as f32 * size.1);
}

#[test]
fn a_double_click_opens_an_entry_and_a_click_focuses_the_list() {
    let mut window = grid_window(3);
    window.entries.push(folder("/tmp/dir"));
    let t0 = Instant::now();
    let key = views::entry_key(std::path::Path::new("/tmp/dir"));
    window.now = Some(t0);
    let first = window.handle(&UiEvent::Click(key));
    assert!(first.focus_list && first.go.is_none());
    window.now = Some(t0 + Duration::from_millis(200));
    let second = window.handle(&UiEvent::Click(key));
    assert!(second.focus_list);
    assert!(
        matches!(second.go, Some(super::Go::To(ref p)) if p == std::path::Path::new("/tmp/dir"))
    );
    // A file opens instead.
    let key = views::entry_key(std::path::Path::new("/tmp/f01"));
    window.now = Some(t0 + Duration::from_secs(2));
    window.handle(&UiEvent::Click(key));
    window.now = Some(t0 + Duration::from_millis(2100));
    let opened = window.handle(&UiEvent::Click(key));
    assert_eq!(opened.open, Some(PathBuf::from("/tmp/f01")));
}

#[test]
fn the_side_panel_owns_the_wheel_between_its_rows() {
    let window = Window::new();
    assert!(side::owns(&window.side, side::scroll_key()));
    assert!(side::owns(
        &window.side,
        celestina_app::wheel_key(side::scroll_key())
    ));
}

#[test]
fn a_cursor_past_a_shrunk_listing_comes_back_to_its_last_entry() {
    for mode in [views::ViewMode::List, views::ViewMode::Grid] {
        let mut window = grid_window(5);
        window.mode = mode;
        window.handle(&key_event(celestina_ui::ListKey::End));
        window.entries.pop();
        window.clamp_cursors();
        assert_eq!(
            window.cursor_path(),
            Some(PathBuf::from("/tmp/f03")),
            "{mode:?}"
        );
    }
}

#[test]
fn notices_sit_in_the_card_above_the_capsule() {
    let layout = Window::new().layout((1120.0, 720.0));
    let area = super::layout::notice_area(&layout);
    assert!(area.x >= layout.capsule.x + layout.capsule.w);
    assert!(area.y + area.h <= layout.capsule.y);
    assert!(area.x + area.w <= layout.card.x + layout.card.w);
}

#[test]
fn favourites_wear_a_star_and_names_order_naturally() {
    let mut window = Window::new();
    window.entries = vec![folder("/tmp/Folder 10"), folder("/tmp/Folder 2")];
    window.side.favorites = vec![side::SideRow {
        label: "Folder 10".into(),
        icon: "star",
        target: Location::Folder(PathBuf::from("/tmp/Folder 10")),
    }];
    assert!(window
        .favorite_paths()
        .contains(std::path::Path::new("/tmp/Folder 10")));
    let names: Vec<String> = window.listed().iter().map(|e| e.name()).collect();
    assert_eq!(names, ["Folder 2", "Folder 10"]);
    window.size.set((1120.0, 720.0));
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    assert!(has(&tree, Key::named("siderita-star")));
}

#[test]
fn a_press_on_the_zoom_button_leaves_the_size_card_to_its_click() {
    let mut window = Window::new();
    window.tabs.push(tabs::Tab::default());
    window.size_card_open = true;
    window.pressed_outside(capsule::card_key(), &[capsule::zoom_key()]);
    assert!(window.size_card_open, "the press leaves it open");
    window.handle(&UiEvent::Click(capsule::zoom_key()));
    assert!(!window.size_card_open, "the click closes it");
    window.size_card_open = true;
    window.pressed_outside(capsule::card_key(), &[]);
    assert!(!window.size_card_open, "a press elsewhere closes it");
}

fn job(id: u64, share: Option<f32>) -> info::JobRow {
    info::JobRow {
        id,
        icon: "copy",
        verb: copy::JOB_COPY.to_owned(),
        name: "a.txt".to_owned(),
        detail: "3 de 12".to_owned(),
        share,
        paused: false,
    }
}

#[test]
fn the_job_card_is_a_menu_with_a_header_nobody_presses() {
    let mut window = Window::new();
    window.jobs = vec![job(1, Some(0.4))];
    window.open_pill = Some(super::pills::Pill::Job(1));
    let view = build((1120.0, 720.0), &window);
    let Some(card) = find(&view, super::pills::key(super::pills::Pill::Job(1))) else {
        unreachable!("the card");
    };
    assert!(!card.interactive && card.label.is_none());
    // Its glass swallows presses, with no plate and no label.
    let Some(glass) = find(&view, Key::named("siderita-job-glass")) else {
        unreachable!("the glass under the rows");
    };
    assert!(glass.label.is_none() && !glass.focusable);
    let Some(pause) = find(&view, info::pause_key(1)) else {
        unreachable!("pause");
    };
    let Some(cancel) = find(&view, info::cancel_key(1)) else {
        unreachable!("cancel");
    };
    for row in [pause, cancel] {
        assert!(row.interactive && row.focusable);
    }
    let Some(header) = find(&view, Key::indexed("siderita-job-header", 1)) else {
        unreachable!("header");
    };
    assert!(!header.interactive && !header.focusable);
    // The card is as tall as the menu it holds: padding 6, header, 9, two rows.
    let jobs = &window.jobs;
    let tree = laid_out(view, (1120.0, 720.0));
    let rect = rect_of(&tree, info::callout_key());
    assert_eq!(rect.h, info::callout_height(jobs));
    let rows = rect_of(&tree, info::pause_key(1));
    assert_eq!(rows.h, 38.0);
    assert_eq!(
        info::row_keys(jobs),
        vec![info::pause_key(1), info::cancel_key(1)]
    );
    // Two jobs: a block each, a separator between them.
    window.jobs = vec![job(1, None), job(2, Some(0.5))];
    window.open_pill = Some(super::pills::Pill::Count);
    let two = info::callout_height(&window.jobs);
    let one_a = info::callout_height(&window.jobs[..1]);
    let one_b = info::callout_height(&window.jobs[1..]);
    assert_eq!(two, one_a + one_b - 12.0 + 9.0);
}

#[test]
fn what_enters_over_the_content_fades_in() {
    let mut window = Window::new();
    window.tabs.push(tabs::Tab::new(1));
    window.drop_over = Some(card::DropOver::Card);
    window.drop_note = Some("Soltar".to_owned());
    window.jobs = vec![job(1, Some(0.4))];
    let view = build((1120.0, 720.0), &window);
    for key in [
        Key::named("siderita-drop-capsule"),
        tabs::strip_key(),
        super::pills::key(super::pills::Pill::Job(1)),
    ] {
        assert!(find(&view, key).is_some_and(|v| v.fades_in), "{key:?}");
    }
    // The list sits in a container keyed by folder and view mode.
    window.navigate(Location::Folder(PathBuf::from("/tmp/a")));
    window.entries = files(2);
    let first = build((1120.0, 720.0), &window);
    window.navigate(Location::Folder(PathBuf::from("/tmp/b")));
    let second = build((1120.0, 720.0), &window);
    let list_parent = |view: &View| {
        view.children
            .iter()
            .find(|c| find(c, views::list_key()).is_some() && c.key != views::list_key())
            .map(|c| c.key)
    };
    assert!(list_parent(&first).is_some());
    assert_ne!(list_parent(&first), list_parent(&second));
}

#[test]
fn the_search_pill_clips_and_keeps_its_box_while_its_contents_leave() {
    let mut window = Window::new();
    window.search.expanded = true;
    let view = build((1120.0, 720.0), &window);
    let Some(pill) = find(&view, bar::search_pill_key()) else {
        unreachable!("pill");
    };
    assert!(pill.clip);
    let Some(field) = find(&view, bar::search_field_key()) else {
        unreachable!("field");
    };
    assert!(field.fades_in && !field.at_once);
    // The box shrinks only once the contents had their 72 ms.
    let t0 = Instant::now();
    let mut hold = bar::SearchHold::default();
    hold.step(true, t0, Duration::from_millis(40));
    assert!(hold.open_width(true));
    assert!(hold.step(
        false,
        t0 + Duration::from_millis(1),
        Duration::from_millis(40)
    ));
    assert!(hold.open_width(false));
    assert!(!hold.step(
        false,
        t0 + Duration::from_millis(80),
        Duration::from_millis(40)
    ));
    assert!(!hold.open_width(false));
}

#[test]
fn empty_part_of_the_path_pill_edits_the_path() {
    let mut window = Window::new();
    window.location = Location::Folder(PathBuf::from("/home/u/docs"));
    window.handle(&UiEvent::Click(bar::path_pill_key()));
    assert!(window.editing_path);
}

#[test]
fn an_open_job_card_never_covers_the_pills_beside_it() {
    use super::pills::{key, Pill};
    let mut window = Window::new();
    window.jobs = vec![job(1, Some(0.4)), job(2, Some(0.5)), job(3, None)];
    let size = (1120.0, 720.0);
    let closed = laid_out(build(size, &window), size);
    window.open_pill = Some(Pill::Job(1));
    let tree = laid_out(build(size, &window), size);
    let card = rect_of(&tree, key(Pill::Job(1)));
    assert!(card.w > 200.0);
    for id in [2, 3] {
        let beside = rect_of(&tree, key(Pill::Job(id)));
        assert!(beside.x + beside.w + 8.0 <= card.x + 0.01, "pill {id}");
    }
    // Opening a pill moves nothing to its right.
    window.open_pill = Some(Pill::Job(3));
    let tree = laid_out(build(size, &window), size);
    assert_eq!(
        rect_of(&tree, key(Pill::Job(1))).x,
        rect_of(&closed, key(Pill::Job(1))).x
    );
}

#[test]
fn a_slow_click_on_the_only_selected_entry_asks_for_a_rename() {
    let mut window = grid_window(10);
    let path = PathBuf::from("/tmp/f03");
    let click = |window: &mut Window, at: Instant| {
        window.now = Some(at);
        window.handle(&UiEvent::Click(views::entry_key(&path)))
    };
    let start = Instant::now();
    assert_eq!(
        click(&mut window, start).slow_click,
        None,
        "the click that selects only selects"
    );
    let second = click(&mut window, start + Duration::from_millis(900));
    assert_eq!(second.slow_click, Some(path.clone()));
    assert!(
        second.open.is_none() && second.go.is_none(),
        "it opens nothing"
    );

    // A second click inside the double-click time opens and asks nothing.
    let mut window = grid_window(10);
    click(&mut window, start);
    let double = click(&mut window, start + Duration::from_millis(150));
    assert_eq!(double.slow_click, None);
    assert!(double.open.is_some(), "a double click still opens");

    // Another entry selected, or Ctrl held, asks nothing.
    let mut window = grid_window(10);
    window.click_entry(&PathBuf::from("/tmp/f01"), celestina_ui::KeyMods::default());
    assert_eq!(click(&mut window, start).slow_click, None);
    window.held = CTRL;
    assert_eq!(
        click(&mut window, start + Duration::from_secs(2)).slow_click,
        None
    );
}

#[test]
fn the_side_panel_the_info_card_and_the_list_card_are_plates() {
    let window = Window::new();
    let tree = laid_out(build((1120.0, 720.0), &window), (1120.0, 720.0));
    let plates = tree.plates(Instant::now());
    let radius = Theme::dark().radius_lg;
    for key in [side::panel_key(), info::key(), card::card_key()] {
        let rect = rect_of(&tree, key);
        assert!(
            plates.iter().any(|(r, rad)| *r == rect && *rad == radius),
            "{key:?} is a plate of the window radius"
        );
    }
}

#[test]
fn group_header_chevron_and_label_share_a_line() -> Result<(), String> {
    let window = Window::new();
    let layout = window.layout((1120.0, 720.0));
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (1120.0, 720.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        let frame = super::Frame::new(cx, &layout);
        let header = side::header(
            &frame,
            side::Section::Places,
            false,
            &side::SideData::default(),
        );
        celestina_ui::view::col(Key::named("root"))
            .width(216.0)
            .child(header)
    });
    let tree = laid_out(view, (1120.0, 720.0));
    let chevron = tree
        .node_by_key(Key::named("siderita-side-chevron"))
        .ok_or("no chevron")?;
    let text = tree
        .node_by_key(Key::named("siderita-nav-group-0-text"))
        .ok_or("no label text")?;
    let centre = |r: celestina_app::Rect| r.y + r.h / 2.0;
    let (chevron, text) = (centre(tree.rect(chevron)), centre(tree.rect(text)));
    assert!(
        (chevron - text).abs() <= 0.5,
        "chevron {chevron} text {text}"
    );
    Ok(())
}

/// `body` built through the real control surface for `theme` at `size`.
fn surface(theme: &Theme, size: (f32, f32), body: impl FnOnce(&ViewCx<'_>) -> View) -> View {
    let tree = Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), body)
}

fn fixture_window(location: Location, mode: views::ViewMode, entries: usize) -> Window {
    let mut window = Window::new();
    window.tabs.push(tabs::Tab::default());
    window.tabs.push(tabs::Tab::new(2));
    window.mode = mode;
    window.location = location;
    window.side = side::SideData::catalogue(std::path::Path::new("/home/x"));
    window.entries = (0..entries)
        .map(|i| {
            if i % 4 == 0 {
                folder(&format!("/home/x/carpeta{i:02}"))
            } else {
                file(&format!("/home/x/archivo{i:02}.txt"), 1000 * i as u64)
            }
        })
        .collect();
    window.holds_listing = true;
    window.home = Some(PathBuf::from("/home/x"));
    window
}

#[test]
fn columns_and_the_search_button_fit_at_every_density() {
    use celestina_tokens::{Density, Roundness};
    let at = Location::Folder(PathBuf::from("/home/x"));
    let window = fixture_window(at, views::ViewMode::Details, 6);
    let size = (820.0, 600.0);
    for density in Density::ALL {
        let theme = Theme::with_look(&Default::default(), density, Roundness::Current);
        let tree = laid_out(surface(&theme, size, |cx| window.view(cx)), size);
        let card = rect_of(&tree, card::card_key());
        let header = rect_of(&tree, views::header_key(SortField::Name));
        let last = rect_of(&tree, views::header_key(SortField::Type));
        assert!(header.w >= 60.0, "{density:?} {header:?}");
        assert!(last.x + last.w <= card.x + card.w, "{last:?} {card:?}");
        let pill = rect_of(&tree, bar::search_pill_key());
        let button = rect_of(&tree, bar::search_button_key());
        assert!(button.h <= pill.h, "{density:?} {button:?} {pill:?}");
    }
}

#[test]
fn long_names_keep_their_extension() {
    let name = "informe-trimestral-de-ventas-definitivo-revisado-otra-vez.odt";
    let mut window = Window::new();
    window.entries = vec![file(&format!("/home/x/{name}"), 1)];
    let size = (720.0, 600.0);
    let view = build(size, &window);
    let cut = find(&view, Key::named("siderita-row-name")).map(|node| match &node.kind {
        ViewKind::Text { fit, .. } => *fit,
        _ => TextFit::Natural,
    });
    assert_eq!(cut, Some(TextFit::Middle));
}

#[test]
fn every_page_fits() {
    use celestina_app::controls::testing::fit::{check_fit, starts_at_title, FIT_SIZES};
    use views::ViewMode::{Details, Grid, List};

    let folder_at = || Location::Folder(PathBuf::from("/home/x"));
    let mut open_size_card = fixture_window(folder_at(), List, 12);
    open_size_card.size_card_open = true;
    let mut searching = fixture_window(
        Location::Search {
            query: "file".to_owned(),
        },
        List,
        12,
    );
    searching.search.expanded = true;
    let mut trashing = fixture_window(Location::Trash, Details, 6);
    trashing.trash_confirming = true;
    let pages = [
        ("home", fixture_window(Location::Home, List, 12)),
        ("list", fixture_window(folder_at(), List, 12)),
        ("details", fixture_window(folder_at(), Details, 12)),
        ("grid", fixture_window(folder_at(), Grid, 40)),
        ("empty", fixture_window(folder_at(), List, 0)),
        ("empty grid", fixture_window(folder_at(), Grid, 0)),
        ("recent", fixture_window(Location::Recent, List, 12)),
        ("trash", trashing),
        ("search", searching),
        ("size card", open_size_card),
    ];

    use crate::actions::{DialogOp, Request, WriteOp};
    use crate::dialogs::{ConflictDialog, Dialog, Facts, PasswordDialog};
    let dir = PathBuf::from("/home/x");
    let paths = vec![dir.join("a.txt"), dir.join("b.txt")];
    let facts = Facts::default();
    let asked = |request| Dialog::from_request(request, &facts).ok();
    let dialogs: Vec<(&str, Option<Dialog>)> = vec![
        (
            "new folder",
            asked(Request::Write(WriteOp::NewFolder(dir.clone()))),
        ),
        (
            "new file",
            asked(Request::Write(WriteOp::NewFile(dir.clone()))),
        ),
        (
            "purge",
            asked(Request::Write(WriteOp::Purge(paths.clone()))),
        ),
        (
            "batch",
            asked(Request::Dialog(DialogOp::BatchRename(paths.clone()))),
        ),
        (
            "compress",
            asked(Request::Dialog(DialogOp::Compress(paths.clone()))),
        ),
        (
            "open with",
            asked(Request::Dialog(DialogOp::OpenWith(dir.join("a.txt")))),
        ),
        (
            "icon",
            asked(Request::Dialog(DialogOp::ChangeIcon(dir.join("a.txt")))),
        ),
        (
            "properties",
            asked(Request::Dialog(DialogOp::Properties(paths))),
        ),
        (
            "conflict",
            Some(Dialog::Conflict(ConflictDialog::new("a.txt", 3))),
        ),
        (
            "password",
            Some(Dialog::Password(PasswordDialog::new(dir.join("z.zip")))),
        ),
    ];

    let min = (crate::app::MIN_SIZE.0 as f32, crate::app::MIN_SIZE.1 as f32);
    for (name, window) in &pages {
        // Under 820 px the side panel is gone and the card starts at the
        // window margin.
        for size in FIT_SIZES.into_iter().filter(|s| s.0 >= 820.0) {
            let tree = laid_out(surface(&Theme::dark(), size, |cx| window.view(cx)), size);
            let at = starts_at_title(&tree, card::card_key(), size.0);
            assert_eq!(at, None, "{name} at {size:?}");
        }
        let build = |theme: &Theme, size| surface(theme, size, |cx| window.view(cx));
        assert_eq!(check_fit(&build, min), vec![], "{name}");
    }
    for (name, dialog) in &dialogs {
        assert!(dialog.is_some(), "the {name} dialog did not open");
        let Some(dialog) = dialog else { continue };
        let build = |theme: &Theme, size| {
            let body = surface(theme, size, |cx| dialog.view(cx));
            celestina_app::controls::testing::fit::dialog(body, size, theme)
        };
        assert_eq!(check_fit(&build, min), vec![], "{name} dialog");
    }
}

#[test]
fn the_side_mark_is_one_marker_that_travels() {
    let mut window = Window::new();
    window.side.bookmarks = vec![side::bookmark_row(std::path::Path::new("/tmp"))];
    window.location = Location::Folder(PathBuf::from("/tmp"));
    let view = build((1120.0, 720.0), &window);
    let mark = find(&view, Key::named("siderita-side-mark"));
    assert!(mark.is_some_and(|mark| mark.slides && mark.at_once));
}

/// Frames until the pictures of `window`'s wants are ready, over a stand-in
/// loader.
fn ready_pictures(window: &mut Window) {
    use celestina_app::{
        controls::{ImageHandle, ThumbState},
        pictures::{Decoded, Loader},
    };
    window.pictures =
        siderita_parts::thumbnails::Pictures::with_loader(Loader::with_decode(1, |_, _| {
            Some(Decoded {
                rgba: vec![255; 4],
                size: (1, 1),
            })
        }));
    let wants = window.wants();
    window.pictures.sync(&wants);
    let until = Instant::now() + std::time::Duration::from_secs(5);
    while wants
        .iter()
        .any(|want| matches!(window.pictures.state(want.key), ThumbState::Loading))
        && Instant::now() < until
    {
        window.pictures.poll_with(|_, size| {
            Some(ImageHandle {
                id: celestina_paint::PixmapId(7),
                size,
            })
        });
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn art_window(mode: views::ViewMode) -> Window {
    let mut window = fixture_window(Location::Folder(PathBuf::from("/home/x")), mode, 0);
    window.entries = ["game.exe", "report.pdf", "photo.png", "notes.txt"]
        .iter()
        .map(|name| file(&format!("/home/x/{name}"), 10))
        .chain([folder("/home/x/bare")])
        .collect();
    window.size.set((1120.0, 720.0));
    window
}

#[test]
fn files_with_a_picture_of_their_own_are_wanted_in_grid_and_list() {
    let names = |window: &Window| {
        let mut names: Vec<String> = window
            .wants()
            .iter()
            .filter_map(|want| want.path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    assert_eq!(
        names(&art_window(views::ViewMode::Grid)),
        ["game.exe", "photo.png", "report.pdf"]
    );
    for mode in [views::ViewMode::List, views::ViewMode::Details] {
        assert_eq!(names(&art_window(mode)), ["game.exe", "report.pdf"]);
    }
}

#[test]
fn a_document_picture_carries_its_tag_in_the_grid_only() {
    use celestina_app::controls::testing::{fit::check_fit, texts};
    let shown = |window: &Window| {
        let mut out = Vec::new();
        let view = surface(&Theme::dark(), (1120.0, 720.0), |cx| window.view(cx));
        texts(&view, &mut out);
        out
    };
    let min = (crate::app::MIN_SIZE.0 as f32, crate::app::MIN_SIZE.1 as f32);
    for (mode, tags) in [(views::ViewMode::Grid, 1), (views::ViewMode::List, 0)] {
        let mut window = art_window(mode);
        assert!(!shown(&window).iter().any(|text| text == "PDF"));
        ready_pictures(&mut window);
        let found = shown(&window).iter().filter(|text| *text == "PDF").count();
        assert_eq!(found, tags, "{mode:?}");
        let build = |theme: &Theme, size| surface(theme, size, |cx| window.view(cx));
        assert_eq!(check_fit(&build, min), vec![], "{mode:?}");
    }
}

#[test]
fn typing_selects_the_name_and_scrolls_to_it() {
    for mode in [views::ViewMode::List, views::ViewMode::Grid] {
        let mut window = grid_window(200);
        window.mode = mode;
        window.entries.push(file("/tmp/zeta", 1));
        window.handle(&key_event(celestina_ui::ListKey::Char('z')));
        assert_eq!(
            window.selected,
            [PathBuf::from("/tmp/zeta")].into(),
            "{mode:?}"
        );
        window.scroll_mut().tick(Instant::now(), true);
        assert!(window.scroll().offset() > 0.0, "{mode:?}");
    }
}
