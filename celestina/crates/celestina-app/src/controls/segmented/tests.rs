use std::{cell::Cell, rc::Rc};

use celestina_paint::{Role, Weight};
use celestina_settings::Appearance;
use celestina_ui::{view, Ink, Key, UiEvent, ViewKind};

use super::{segment_key, segmented, segmented_icons, segmented_tabs, selected_key};
use crate::controls::field::part;
use crate::controls::testing::{
    Bench, Stage, XKB_KEY_LEFT, XKB_KEY_RETURN, XKB_KEY_RIGHT, XKB_KEY_SPACE,
};
use crate::controls::Label;

const OPTIONS: [&str; 3] = ["Small", "Normal", "Large"];

fn key() -> Key {
    Key::named("scale")
}

fn stage(selected: usize) -> Stage {
    Stage::new(move |cx| segmented(key(), &OPTIONS, selected, cx))
}

fn fill_ink(bench: &Bench<Stage>, index: usize) -> Ink {
    match &bench
        .view_of(segment_key(&key(), index))
        .expect("a segment draws its plate")
        .kind
    {
        ViewKind::Draw { parts, .. } => parts[0].ink,
        other => panic!("not a drawing: {other:?}"),
    }
}

fn label_style(bench: &Bench<Stage>, index: usize) -> celestina_paint::TextStyle {
    match &bench
        .view_of(part(segment_key(&key(), index), "label"))
        .expect("a segment has its label")
        .kind
    {
        ViewKind::Text { style, .. } => *style,
        other => panic!("not text: {other:?}"),
    }
}

#[test]
fn segment_keys_are_stable_and_apart() {
    assert_eq!(segment_key(&key(), 1), segment_key(&key(), 1));
    assert_ne!(segment_key(&key(), 0), segment_key(&key(), 1));
    assert_ne!(segment_key(&key(), 0), key());
    assert_ne!(segment_key(&Key::named("other"), 0), segment_key(&key(), 0));
}

#[test]
fn segmented_has_the_token_size() {
    for bench in [Bench::new(stage(0)), Bench::larger(stage(0))] {
        assert_eq!(
            bench.rect(key()).h,
            celestina_paint::Theme::for_window(&Default::default())
                .metrics
                .button
        );
        // The segments sit inside the control, side by side, in order.
        let rects: Vec<_> = (0..3).map(|i| bench.rect(segment_key(&key(), i))).collect();
        for pair in rects.windows(2) {
            assert!(pair[0].x + pair[0].w <= pair[1].x, "{pair:?}");
        }
        let whole = bench.rect(key());
        assert!(rects[0].x > whole.x);
        assert!(rects[2].x + rects[2].w < whole.x + whole.w);
        assert!(rects.iter().all(|r| r.h < whole.h && r.h > 0.0));
    }
}

#[test]
fn segmented_reports_hover_and_press() {
    let mut bench = Bench::new(stage(0));
    let third = segment_key(&key(), 2);
    bench.hover(third);
    assert!(bench.events().contains(&UiEvent::HoverChanged(third, true)));
    bench.advance(120);
    assert_eq!(
        fill_ink(&bench, 2),
        Ink::mixed(Role::SurfaceHover, Role::SurfaceHover, 1.0)
    );
    bench.press(third);
    bench.advance(120);
    assert_eq!(
        fill_ink(&bench, 2),
        Ink::mixed(Role::SurfaceHover, Role::RowPressed, 1.0)
    );
    bench.release(third);
    assert!(bench.events().contains(&UiEvent::Click(third)));
    assert!(!bench
        .events()
        .iter()
        .any(|e| matches!(e, UiEvent::Click(k) if *k != third)));
}

#[test]
fn the_selected_segment_keeps_its_fill_under_the_pointer() {
    let mut bench = Bench::new(stage(1));
    assert_eq!(selected_ink(&bench), Ink::of(Role::SelectedWash));
    assert_eq!(
        bench.rect(selected_key(&key())),
        bench.rect(segment_key(&key(), 1))
    );
    assert_eq!(fill_ink(&bench, 1).alpha, 0.0, "the plate is its child's");
    assert_eq!(label_style(&bench, 1).role, Role::TextHi);
    assert_eq!(label_style(&bench, 1).weight, Weight::Semibold);
    assert_eq!(label_style(&bench, 0).role, Role::TextLo);
    assert_eq!(label_style(&bench, 0).weight, Weight::Regular);
    bench.hover(segment_key(&key(), 1));
    bench.press(segment_key(&key(), 1));
    bench.advance(120);
    assert_eq!(fill_ink(&bench, 1).alpha, 0.0);
    assert_eq!(selected_ink(&bench), Ink::of(Role::SelectedWash));
}

fn selected_ink(bench: &Bench<Stage>) -> Ink {
    match &bench.view_of(selected_key(&key())).expect("the plate").kind {
        ViewKind::Draw { parts, .. } => parts[0].ink,
        other => panic!("not a drawing: {other:?}"),
    }
}

#[test]
fn a_new_choice_slides_the_plate_and_changes_the_labels_at_once() {
    use std::{cell::Cell, rc::Rc};
    let selected = Rc::new(Cell::new(0));
    let shared = Rc::clone(&selected);
    let mut bench = Bench::new(Stage::new(move |cx| {
        segmented(key(), &OPTIONS, shared.get(), cx)
    }));
    let from = bench.rect(selected_key(&key()));
    selected.set(2);
    bench.advance(0);
    assert_eq!(label_style(&bench, 2).weight, Weight::Semibold);
    assert_eq!(label_style(&bench, 0).weight, Weight::Regular);
    let to = bench.rect(segment_key(&key(), 2));
    let plate = |bench: &Bench<Stage>| {
        let tree = bench.tree();
        let node = tree.node_by_key(selected_key(&key())).expect("one plate");
        tree.painted_rect(node, bench.now())
    };
    let start = plate(&bench);
    assert!((start.x - from.x).abs() < 0.5, "{start:?} from {from:?}");
    assert!((start.w - from.w).abs() < 0.5, "{start:?} from {from:?}");
    bench.advance(100);
    let mid = plate(&bench);
    assert!(mid.x > from.x && mid.x < to.x, "{mid:?}");
    bench.advance(150);
    let end = plate(&bench);
    assert!(
        (end.x - to.x).abs() < 0.5 && (end.w - to.w).abs() < 0.5,
        "{end:?}"
    );
}

#[test]
fn segmented_is_reachable_and_activated_from_the_keyboard() {
    let mut bench = Bench::new(stage(0));
    bench.tab();
    assert_eq!(bench.focused(), Some(segment_key(&key(), 0)));
    bench.tab();
    assert_eq!(bench.focused(), Some(segment_key(&key(), 1)));
    bench.key(XKB_KEY_RETURN);
    bench.key(XKB_KEY_SPACE);
    assert_eq!(
        bench.events(),
        vec![UiEvent::Activate(segment_key(&key(), 1)); 2]
    );
    let node = bench.view_of(segment_key(&key(), 1)).unwrap();
    assert!(node.ring_outset > 0.0, "the ring goes around the segment");
}

#[test]
fn segmented_does_not_animate_under_reduced_motion() {
    let mut bench = Bench::reduced(stage(0));
    bench.hover(segment_key(&key(), 2));
    assert!(!bench.is_animating());
    assert_eq!(
        fill_ink(&bench, 2),
        Ink::mixed(Role::SurfaceHover, Role::SurfaceHover, 1.0)
    );
    bench.press(segment_key(&key(), 2));
    assert!(!bench.is_animating());
}

#[test]
fn an_empty_segmented_control_keeps_its_height() {
    let bench = Bench::new(Stage::new(|cx| segmented(key(), &[], 0, cx)));
    assert_eq!(
        bench.rect(key()).h,
        celestina_paint::Theme::for_window(&Default::default())
            .metrics
            .button
    );
}

#[test]
fn segmented_arrow_keys_move_the_selection_and_wrap_is_off() {
    let mut bench = Bench::new(stage(0));
    bench.tab();
    assert_eq!(bench.focused(), Some(segment_key(&key(), 0)));
    // Left at the first segment goes nowhere.
    bench.key(XKB_KEY_LEFT);
    assert_eq!(bench.focused(), Some(segment_key(&key(), 0)));
    assert_eq!(bench.events(), vec![]);
    bench.key(XKB_KEY_RIGHT);
    bench.key(XKB_KEY_RIGHT);
    assert_eq!(bench.focused(), Some(segment_key(&key(), 2)));
    // Right at the last one goes nowhere either.
    bench.key(XKB_KEY_RIGHT);
    assert_eq!(bench.focused(), Some(segment_key(&key(), 2)));
    bench.key(XKB_KEY_LEFT);
    assert_eq!(
        bench.events(),
        vec![
            UiEvent::Activate(segment_key(&key(), 1)),
            UiEvent::Activate(segment_key(&key(), 2)),
            UiEvent::Activate(segment_key(&key(), 1)),
        ]
    );
}

const ICONS: [&str; 3] = ["monitor", "app-window", "crop"];

fn icon_stage(selected: usize) -> Stage {
    Stage::new(move |cx| {
        let items = [
            (ICONS[0], Label::new("Screen").key("1")),
            (ICONS[1], Label::new("Window").key("2")),
            (ICONS[2], Label::new("Region").key("3")),
        ];
        segmented_icons(key(), &items, selected, cx)
    })
}

#[test]
fn icon_segments_carry_their_labels() {
    let bench = Bench::new(icon_stage(0));
    for (index, text) in ["Screen · 1", "Window · 2", "Region · 3"]
        .into_iter()
        .enumerate()
    {
        let node = bench
            .view_of(segment_key(&key(), index))
            .expect("a segment");
        assert_eq!(node.label.as_ref().map(|l| l.as_str()), Some(text));
    }
    assert_eq!(
        bench.rect(key()).h,
        celestina_paint::Theme::for_window(&Default::default())
            .metrics
            .button
    );
    // The chosen icon is in the accent, the others in the normal tone.
    let tint = |index: usize| match &bench
        .view_of(part(segment_key(&key(), index), "icon"))
        .expect("a segment draws its icon")
        .kind
    {
        ViewKind::Icon { tint, .. } => *tint,
        other => panic!("not an icon: {other:?}"),
    };
    assert_eq!(tint(0), Some(Role::AccentLink));
    assert_eq!(tint(1), Some(Role::TextHi));
}

#[test]
fn arrow_keys_move_the_icon_segment() {
    let mut bench = Bench::new(icon_stage(0));
    bench.tab();
    assert_eq!(bench.focused(), Some(segment_key(&key(), 0)));
    bench.key(XKB_KEY_LEFT);
    assert_eq!(bench.events(), vec![]);
    bench.key(XKB_KEY_RIGHT);
    bench.key(XKB_KEY_RIGHT);
    bench.key(XKB_KEY_RIGHT);
    bench.key(XKB_KEY_LEFT);
    bench.key(XKB_KEY_RETURN);
    assert_eq!(
        bench.events(),
        vec![
            UiEvent::Activate(segment_key(&key(), 1)),
            UiEvent::Activate(segment_key(&key(), 2)),
            UiEvent::Activate(segment_key(&key(), 1)),
            UiEvent::Activate(segment_key(&key(), 1)),
        ]
    );
}

/// A control centred in a row as wide as `width` says.
fn wide_stage(selected: Rc<Cell<usize>>, width: Rc<Cell<f32>>) -> Stage {
    Stage::new(move |cx| {
        // Centred, so the segments move when the window widens.
        let mut wide = view::row(Key::named("wide"))
            .width(width.get())
            .child(segmented(key(), &OPTIONS, selected.get(), cx));
        wide.style.justify_content = taffy::JustifyContent::CENTER;
        wide
    })
}

fn plate_offset(bench: &Bench<Stage>) -> (f32, f32) {
    let tree = bench.tree();
    let node = tree.node_by_key(selected_key(&key())).expect("one plate");
    tree.offset(node, bench.now())
}

#[test]
fn segmented_plate_stays_on_resize() {
    let (selected, width) = (Rc::new(Cell::new(1)), Rc::new(Cell::new(400.0)));
    let mut bench = Bench::sized(
        wide_stage(Rc::clone(&selected), Rc::clone(&width)),
        Appearance::default(),
        (400.0, 200.0),
    );
    width.set(600.0);
    bench.resize((600.0, 200.0));
    assert_eq!(plate_offset(&bench), (0.0, 0.0));
}

#[test]
fn segmented_choice_during_resize_slides_once() {
    let (selected, width) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(400.0)));
    let mut bench = Bench::sized(
        wide_stage(Rc::clone(&selected), Rc::clone(&width)),
        Appearance::default(),
        (400.0, 200.0),
    );
    let from = bench.rect(selected_key(&key())).x;
    selected.set(2);
    width.set(600.0);
    bench.resize((600.0, 200.0));
    let to = bench.rect(selected_key(&key())).x;
    let (x, _) = plate_offset(&bench);
    assert!((x - (from - to)).abs() < 0.5, "{x} vs {}", from - to);
    bench.advance(200);
    assert_eq!(plate_offset(&bench), (0.0, 0.0));
}

#[test]
fn segments_wash_without_bar() {
    let bench = Bench::new(stage(1));
    let plate = bench
        .view_of(selected_key(&key()))
        .expect("the selected plate");
    let ViewKind::Draw { parts, .. } = &plate.kind else {
        panic!("the plate is a drawing");
    };
    assert_eq!(parts.len(), 1, "no bar");
    assert_eq!(parts[0].ink, Ink::of(Role::SelectedWash));
    assert!(plate.children.is_empty());
}

#[test]
fn tab_segments_share_a_plate_and_carry_icon_and_label() {
    let bench = Bench::new(Stage::new(|cx| {
        let items = [
            (ICONS[0], "Screen"),
            (ICONS[1], "A longer one"),
            (ICONS[2], "R"),
        ];
        view::col(Key::named("wide"))
            .width(400.0)
            .child(segmented_tabs(key(), &items, 1, cx))
    }));
    let rects: Vec<_> = (0..3).map(|i| bench.rect(segment_key(&key(), i))).collect();
    assert!(
        rects.iter().all(|r| (r.w - rects[0].w).abs() <= 1.0),
        "{rects:?}"
    );
    let whole = bench.rect(key());
    assert!(
        rects[2].x + rects[2].w > whole.x + whole.w - 8.0,
        "{rects:?}"
    );
    for index in 0..3 {
        let own = segment_key(&key(), index);
        let icon = bench.rect(part(own, "icon"));
        let label = bench.rect(part(own, "label"));
        assert!(icon.x + icon.w <= label.x, "{index}");
    }
    let control = bench.view_of(key());
    assert!(control.is_some_and(|control| control.glass_plate));
    assert_eq!(bench.rect(selected_key(&key())), rects[1]);
}
