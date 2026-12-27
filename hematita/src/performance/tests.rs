//! Rendimiento against the scripted machine: the page's rows woven from real
//! snapshots, its handlers run directly, its view built with the toolkit's
//! control surface and laid out with a fixed-width measure.

use crate::tests::{measure, texts};
use std::time::Instant;

use celestina_app::{ControlSurface, SurfaceLook, UiEvent};
use celestina_paint::{Role, Theme};
use celestina_ui::{KeyMods, ListKey, Tree, View, ViewKind};
use hematita_engine::{
    publish::Kind,
    sampler::{Reason, ReasonKind, Section as Reading, Snapshot},
};

use super::{
    cores,
    graph::{self, Load},
    graph_key, list_key, row_key, size_text, toggle_key, Performance, State,
};
use crate::fake::Script;

/// A page fed `count` scripted snapshots; the last is returned too.
fn fed(count: u64) -> (Performance, Script, Snapshot) {
    let mut script = Script::new();
    let mut page = Performance::new();
    let mut last = script.next_snapshot();
    page.weave(&last);
    for _ in 1..count {
        last = script.next_snapshot();
        page.weave(&last);
    }
    (page, script, last)
}

fn built(page: &Performance, size: (f32, f32)) -> View {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    surface.build(&look, &tree, Instant::now(), |cx| page.page(cx))
}

fn shown(page: &Performance, size: (f32, f32)) -> Vec<String> {
    let mut out = Vec::new();
    texts(&built(page, size), &mut out);
    out
}

fn laid_out(page: &Performance, size: (f32, f32)) -> Tree {
    let mut tree = Tree::new(true, &Theme::dark());
    tree.apply(built(page, size), Instant::now());
    tree.layout_measured(size, measure);
    tree
}

const WINDOW: (f32, f32) = (1000.0, 680.0);

#[test]
fn the_list_shows_cpu_memory_gpu_disks_and_networks_in_order() {
    let (page, _, _) = fed(3);
    let kinds: Vec<Kind> = page.rows().iter().map(|row| row.kind).collect();
    assert_eq!(&kinds[..3], [Kind::Cpu, Kind::Memory, Kind::Gpu]);
    let order = |kind: Kind| match kind {
        Kind::Cpu => 0,
        Kind::Memory => 1,
        Kind::Gpu => 2,
        Kind::Disk => 3,
        Kind::Network => 4,
    };
    assert!(kinds
        .windows(2)
        .all(|pair| order(pair[0]) <= order(pair[1])));
    assert!(kinds.contains(&Kind::Disk) && kinds.contains(&Kind::Network));
    let tree = laid_out(&page, WINDOW);
    for index in 0..page.rows().len() {
        assert!(tree.node_by_key(row_key(index)).is_some(), "row {index}");
    }
}

#[test]
fn a_click_selects_the_detail() {
    let (mut page, _, _) = fed(3);
    assert_eq!(page.selected(), "cpu");
    let handled = page.handle(&UiEvent::Click(row_key(1)));
    assert!(handled.redraw);
    assert_eq!(handled.focus, Some(list_key()));
    assert_eq!(page.selected(), "memory");
    let words = shown(&page, WINDOW);
    assert!(words.contains(&"En uso".to_owned()), "{words:?}");
    assert!(words.contains(&"Intercambio".to_owned()));
}

#[test]
fn the_list_keys_move_the_selection() {
    let (mut page, _, _) = fed(3);
    page.page_viewport_for_test();
    let down = UiEvent::Key(list_key(), ListKey::Down, KeyMods::default());
    assert!(page.handle(&down).redraw);
    // The cursor sat on the selected CPU row: Down lands on the memory row.
    assert_eq!(page.selected(), "memory");
    let end = UiEvent::Key(list_key(), ListKey::End, KeyMods::default());
    page.handle(&end);
    assert_eq!(
        page.selected(),
        page.rows().last().map(|r| r.key.as_str()).unwrap_or("")
    );
}

#[test]
fn the_trace_turns_warning_at_80_and_danger_at_90() {
    assert_eq!(Load::of_percent(79), Load::Normal);
    assert_eq!(Load::of_percent(80), Load::Elevated);
    assert_eq!(Load::of_percent(89), Load::Elevated);
    assert_eq!(Load::of_percent(90), Load::Critical);
    assert_eq!(
        graph::trace_role(Kind::Cpu, Load::Normal),
        Role::GlyphAccentBlue
    );
    assert_eq!(graph::trace_role(Kind::Cpu, Load::Elevated), Role::Warning);
    assert_eq!(
        graph::trace_role(Kind::Memory, Load::Critical),
        Role::Danger
    );
    assert_eq!(graph::kind_role(Kind::Memory), Role::GlyphAccentViolet);
    assert_eq!(graph::kind_role(Kind::Gpu), Role::GlyphAccentCoral);
    assert_eq!(graph::kind_role(Kind::Disk), Role::GlyphAccentAmber);
    assert_eq!(graph::kind_role(Kind::Network), Role::GlyphAccentGreen);
}

#[test]
fn an_unplugged_disk_reads_unavailable() {
    let (mut page, mut script, _) = fed(3);
    let mut snapshot = script.next_snapshot();
    snapshot.disks[0].rate = Reading::Unavailable(Reason {
        kind: ReasonKind::Unreadable,
        path: "/sys/block/gone/stat".to_owned(),
    });
    page.weave(&snapshot);
    let disk = page
        .rows()
        .iter()
        .position(|row| row.kind == Kind::Disk)
        .unwrap_or(0);
    assert!(matches!(page.rows()[disk].state, State::Unavailable(_)));
    assert_eq!(Performance::value_of(&page.rows()[disk]), "No disponible");
    // The others keep updating.
    assert_eq!(page.rows()[0].state, State::Ready);
    assert!(
        page.rows()
            .iter()
            .filter(|r| r.state == State::Ready)
            .count()
            > 3
    );
    // Its detail says why and draws an empty plate, no facts.
    page.handle(&UiEvent::Click(row_key(disk)));
    let words = shown(&page, WINDOW);
    assert!(
        words.contains(&"No se pudo leer /sys/block/gone/stat".to_owned()),
        "{words:?}"
    );
    assert!(page.rows()[disk].history.is_empty());
}

#[test]
fn a_selected_resource_that_vanishes_falls_back_to_the_first() {
    let (mut page, mut script, _) = fed(3);
    let disk = page
        .rows()
        .iter()
        .position(|row| row.kind == Kind::Disk)
        .unwrap_or(0);
    page.handle(&UiEvent::Click(row_key(disk)));
    let mut snapshot = script.next_snapshot();
    snapshot.disks.clear();
    page.weave(&snapshot);
    assert_eq!(page.selected(), "cpu");
}

#[test]
fn the_core_grid_toggle_shows_one_cell_per_core() {
    let (mut page, _, snapshot) = fed(4);
    let Reading::Available(Some(cpu)) = &snapshot.cpu else {
        unreachable!("the script reads a processor");
    };
    let count = cpu.core_percents.len();
    assert!(count > 1);
    assert!(!page.shows_cores());
    let tree = laid_out(&page, WINDOW);
    assert!(tree.node_by_key(graph_key()).is_some());
    assert!(tree.node_by_key(cores::cell_key(0)).is_none());
    assert!(page.handle(&UiEvent::Click(toggle_key())).redraw);
    assert!(page.shows_cores());
    let tree = laid_out(&page, WINDOW);
    assert!(tree.node_by_key(graph_key()).is_none());
    for index in 0..count {
        assert!(
            tree.node_by_key(cores::cell_key(index)).is_some(),
            "core {index}"
        );
    }
    assert!(tree.node_by_key(cores::cell_key(count)).is_none());
    // Only the processor has the toggle.
    page.handle(&UiEvent::Click(row_key(1)));
    assert!(laid_out(&page, WINDOW).node_by_key(toggle_key()).is_none());
}

#[test]
fn the_graph_keeps_60_samples() {
    let (page, _, _) = fed(100);
    for row in page.rows() {
        assert_eq!(row.history.len(), 60, "{}", row.key);
    }
    // 59 steps, so 59 cubics after the first move.
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: WINDOW,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), |_| {
        graph::scrolled(
            &theme,
            graph_key(),
            &page.rows()[0].history,
            Kind::Cpu,
            Load::Normal,
            (300.0, 100.0),
            0.0,
        )
    });
    assert_eq!(trace_parts(&view), 2, "area and curve over the plate");
}

/// The parts of the drawing inside the graph's clip box.
fn trace_parts(view: &View) -> usize {
    view.children
        .iter()
        .flat_map(|clip| &clip.children)
        .map(|trace| match &trace.kind {
            ViewKind::Draw { parts, .. } => parts.len(),
            _ => 0,
        })
        .sum()
}

#[test]
fn a_graph_with_fewer_than_two_samples_draws_the_plate_only() {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: WINDOW,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), |_| {
        graph::scrolled(
            &theme,
            graph_key(),
            &[0.5],
            Kind::Disk,
            Load::Normal,
            (96.0, 34.0),
            0.0,
        )
    });
    assert!(view.children.is_empty(), "the plate alone");
}

#[test]
fn sizes_read_in_binary_units() {
    assert_eq!(size_text(0.0), "0 B");
    assert_eq!(size_text(1536.0), "2 KiB");
    assert_eq!(size_text(1_572_864.0), "1,5 MiB");
    assert_eq!(size_text(f64::NAN), "0 B");
    assert_eq!(cores::columns(480.0, 8), 3);
    assert_eq!(cores::columns(10.0, 8), 1);
    assert_eq!(cores::columns(2000.0, 4), 4);
}

fn trace_extent(shift: f32) -> (f32, f32) {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: WINDOW,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let samples: Vec<f32> = (0..60).map(|n| (n % 7) as f32 / 7.0).collect();
    let view = surface.build(&look, &tree, Instant::now(), |_| {
        graph::scrolled(
            &theme,
            graph_key(),
            &samples,
            Kind::Cpu,
            Load::Normal,
            (300.0, 100.0),
            shift,
        )
    });
    let clip = &view.children[0];
    assert!(clip.clip, "what runs past the inset is cut");
    // Half a stroke of room above and below: a flat curve at 0 keeps its width.
    let xs = celestina_tokens::generated::spacing::XS;
    assert_eq!(
        clip.style.size.height,
        taffy::Dimension::length(100.0 - 2.0 * xs + 2.0)
    );
    assert_eq!(
        clip.style.inset.top,
        taffy::LengthPercentageAuto::length(xs - 1.0)
    );
    let ViewKind::Draw { parts, .. } = &clip.children[0].kind else {
        unreachable!("the trace is a drawing");
    };
    let celestina_ui::DrawShape::Line { path, .. } = &parts[1].shape else {
        unreachable!("the curve is a line");
    };
    let bounds = path.bounds();
    let Some(bounds) = bounds else {
        unreachable!("the curve has points");
    };
    (bounds.x, bounds.x + bounds.w)
}

#[test]
fn a_fresh_sample_runs_in_from_the_right_edge() {
    let (rest_left, rest_right) = trace_extent(0.0);
    let (run_left, run_right) = trace_extent(1.0);
    assert!(
        rest_left.abs() < 0.01,
        "at rest the curve starts at the inset"
    );
    assert!(
        run_right > rest_right + 4.0,
        "just in, the newest sample waits outside"
    );
    assert!(
        run_left.abs() < 0.01,
        "the left is filled from the first sample"
    );
    assert!(trace_extent(f32::NAN).1 <= rest_right + 0.01);
}

#[test]
fn the_one_graph_and_the_cores_have_their_own_root_keys() {
    assert_ne!(graph_key(), cores::grid_key());
}

#[test]
fn the_resource_list_and_the_detail_are_plates() {
    let (page, _, _) = fed(2);
    let tree = laid_out(&page, WINDOW);
    let plates = tree.plates(Instant::now());
    let radius = Theme::dark().radius_lg;
    assert!(
        plates.len() >= 2 && plates.iter().all(|(_, r)| *r == radius),
        "{plates:?}"
    );
}

#[test]
fn graph_is_bounded() {
    let (page, _, _) = fed(3);
    // Wide enough for the ratio to pass the ceiling: 360 high.
    let tree = laid_out(&page, (4000.0, 1600.0));
    let id = tree.node_by_key(graph_key());
    assert_eq!(id.map(|id| tree.rect(id).h), Some(360.0));
    // A narrower detail gets the ratio of its width, never under the floor.
    let tree = laid_out(&page, (1400.0, 1000.0));
    let h = tree.node_by_key(graph_key()).map(|id| tree.rect(id).h);
    assert!(h.is_some_and(|h| (200.0..=360.0).contains(&h)), "{h:?}");
}

#[test]
fn details_are_rows_in_two_columns() {
    let (page, _, _) = fed(3);
    let tree = laid_out(&page, WINDOW);
    let rect = |id: u64| {
        tree.node_by_key(celestina_ui::Key::indexed("hematita-fact-row", id))
            .map(|n| tree.rect(n))
    };
    // The CPU's three facts: two down the left, one on the right.
    let first = rect(0);
    let second = rect(1);
    let third = rect(2);
    assert!(first.is_some() && second.is_some() && third.is_some());
    let (Some(first), Some(second), Some(third)) = (first, second, third) else {
        return;
    };
    assert_eq!(first.x, second.x);
    assert!(second.y > first.y);
    assert!(third.x > first.x);
    assert_eq!(third.y, first.y);
}
