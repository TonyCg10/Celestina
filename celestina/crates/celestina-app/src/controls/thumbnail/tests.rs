use celestina_paint::{PixmapId, Role};
use celestina_tokens::generated::{border, icon, radius};
use celestina_ui::{DrawPart, DrawShape, Ink, Key, UiEvent, View, ViewKind};

use super::*;
use crate::controls::testing::{Bench, Stage, XKB_KEY_RETURN};

const SIZE: (f32, f32) = (132.0, 74.0);

fn key() -> Key {
    Key::named("tile")
}

fn handle() -> ImageHandle {
    ImageHandle {
        id: PixmapId(7),
        size: (1920, 1080),
    }
}

fn stage(image: ThumbState, selected: bool) -> Stage {
    Stage::new(move |cx| thumbnail(key(), image, selected, SIZE, cx))
}

fn parts(view: &View) -> &[DrawPart] {
    match &view.kind {
        ViewKind::Draw { parts, .. } => parts,
        other => panic!("not a drawing: {other:?}"),
    }
}

fn child<'a>(view: &'a View, name: &str) -> Option<&'a View> {
    view.children.iter().find(|c| c.key == Key::named(name))
}

/// The plate's ink now.
fn plate(bench: &Bench<Stage>) -> Ink {
    parts(bench.view_of(key()).expect("the tile shows"))
        .iter()
        .find_map(|p| matches!(p.shape, DrawShape::Plate { .. }).then_some(p.ink))
        .expect("a plate")
}

/// The edge parts of the tile: its hover hairline and its selection ring.
fn edges(bench: &Bench<Stage>) -> Vec<&DrawPart> {
    parts(bench.view_of(key()).expect("the tile shows"))
        .iter()
        .filter(|p| matches!(p.shape, DrawShape::Edge { .. }))
        .collect()
}

fn ring(bench: &Bench<Stage>) -> Option<&DrawPart> {
    edges(bench)
        .into_iter()
        .find(|p| p.ink.role == Role::Accent)
}

#[test]
fn a_tile_is_16_by_9_and_has_the_given_size() {
    assert_eq!(thumbnail_height(132.0), 74.0);
    assert_eq!(thumbnail_height(160.0), 90.0);
    for image in [
        ThumbState::Loading,
        ThumbState::Failed,
        ThumbState::Ready(handle()),
    ] {
        for bench in [
            Bench::new(stage(image, false)),
            Bench::larger(stage(image, false)),
        ] {
            let rect = bench.rect(key());
            assert_eq!((rect.w, rect.h), SIZE, "{image:?}");
        }
    }
}

#[test]
fn loading_shows_the_spinner_state() {
    let mut bench = Bench::new(stage(ThumbState::Loading, false));
    let start = plate(&bench);
    assert_eq!(start.role, Role::ControlPressed);
    assert_eq!(start.toward, Role::ControlFill);
    // It pulses on its own, and the window keeps drawing frames while it does.
    assert!(bench.is_animating());
    bench.advance(1_200);
    let mid = plate(&bench);
    assert!(
        mid.mix > 0.9,
        "half a breath later it is at the far end: {mid:?}"
    );
    bench.advance(1_200);
    assert!(plate(&bench).mix < 0.1, "and back");
    // No picture, no mark.
    let view = bench.view_of(key()).expect("the tile shows");
    assert!(view.children.is_empty());
}

#[test]
fn loading_stands_still_under_reduced_motion() {
    let mut bench = Bench::reduced(stage(ThumbState::Loading, false));
    let start = plate(&bench);
    bench.advance(1_200);
    assert_eq!(plate(&bench), start);
    assert_eq!(start.mix, 0.0);
    assert!(!bench.is_animating());
}

#[test]
fn a_loading_or_failed_tile_takes_no_input_and_no_focus() {
    for image in [ThumbState::Loading, ThumbState::Failed] {
        let mut bench = Bench::new(stage(image, false));
        bench.hover(key());
        bench.click(key());
        bench.key(XKB_KEY_RETURN);
        bench.tab();
        assert_eq!(bench.focused(), None, "{image:?}");
        assert!(bench.events().is_empty(), "{image:?}");
        assert!(
            edges(&bench).is_empty(),
            "{image:?}: no hairline under the pointer"
        );
    }
}

#[test]
fn failed_shows_the_unreadable_state() {
    let bench = Bench::new(stage(ThumbState::Failed, false));
    assert_eq!(plate(&bench), Ink::of(Role::ControlFill));
    let view = bench.view_of(key()).expect("the tile shows");
    let mark = child(view, "unreadable").expect("the unreadable mark");
    match &mark.kind {
        ViewKind::Icon { size, .. } => assert_eq!(*size, icon::MD),
        other => panic!("not an icon: {other:?}"),
    }
    assert!(child(view, "picture").is_none());
    assert!(!bench.is_animating(), "an unreadable tile is at rest");
}

#[test]
fn ready_draws_the_image_scaled_to_fit() {
    let bench = Bench::new(stage(ThumbState::Ready(handle()), false));
    let view = bench.view_of(key()).expect("the tile shows");
    let picture = child(view, "picture").expect("the picture");
    // The painter covers the tile with the uploaded picture, cropping what
    // overflows, at the tile's corner radius.
    assert_eq!(
        picture.kind,
        ViewKind::Picture {
            id: PixmapId(7),
            size: (1920, 1080),
            radius: radius::SM,
        }
    );
    let rect = bench.rect(Key::named("picture"));
    assert_eq!((rect.w, rect.h), SIZE);
    assert!(picture.at_once, "it replaces the pulse with no fade");
    assert!(!bench.is_animating());
}

#[test]
fn a_ready_tile_is_a_control() {
    let mut bench = Bench::new(stage(ThumbState::Ready(handle()), false));
    bench.click(key());
    assert!(bench.events().contains(&UiEvent::Click(key())));
    let mut bench = Bench::new(stage(ThumbState::Ready(handle()), false));
    bench.tab();
    assert_eq!(bench.focused(), Some(key()));
    bench.key(XKB_KEY_RETURN);
    assert_eq!(bench.events(), [UiEvent::Activate(key())]);
}

#[test]
fn hover_draws_a_hairline_just_outside_the_tile() {
    let mut bench = Bench::new(stage(ThumbState::Ready(handle()), false));
    let at_rest = edges(&bench);
    assert_eq!(at_rest.len(), 1);
    assert_eq!(at_rest[0].ink.alpha, 0.0);
    bench.hover(key());
    bench.advance(200);
    let hovered = edges(&bench);
    assert_eq!(hovered[0].ink.role, Role::HairlineControlHover);
    assert_eq!(hovered[0].ink.alpha, 1.0);
    match hovered[0].shape {
        DrawShape::Edge { rect, width, .. } => {
            assert_eq!(width, border::HAIRLINE);
            assert_eq!((rect.x, rect.y), (-border::HAIRLINE, -border::HAIRLINE));
            assert_eq!(rect.w, SIZE.0 + 2.0 * border::HAIRLINE);
        }
        ref other => panic!("not an edge: {other:?}"),
    }
}

#[test]
fn selected_state_draws_the_accent_ring() {
    let bench = Bench::new(stage(ThumbState::Ready(handle()), true));
    let ring = ring(&bench).expect("the accent ring");
    // 1 px of air, then the focus width, outside the tile.
    let outer = border::FOCUS + 1.0;
    match ring.shape {
        DrawShape::Edge {
            rect,
            radius: r,
            width,
        } => {
            assert_eq!(width, border::FOCUS);
            assert_eq!((rect.x, rect.y), (-outer, -outer));
            assert_eq!(
                (rect.w, rect.h),
                (SIZE.0 + 2.0 * outer, SIZE.1 + 2.0 * outer)
            );
            assert_eq!(r, radius::SM + outer);
        }
        ref other => panic!("not an edge: {other:?}"),
    }
    // And the badge: an accent disc with the check, at the lower right.
    let view = bench.view_of(key()).expect("the tile shows");
    let badge = child(view, "badge").expect("the badge");
    let rect = bench.rect(Key::named("badge"));
    let tile = bench.rect(key());
    assert_eq!((rect.w, rect.h), (20.0, 20.0));
    assert_eq!(rect.x + rect.w, tile.x + tile.w - 6.0);
    assert_eq!(rect.y + rect.h, tile.y + tile.h - 6.0);
    assert_eq!(parts(badge)[0].ink, Ink::of(Role::Accent));
    assert_eq!(parts(badge)[1].ink, Ink::of(Role::AccentInk));
}

#[test]
fn a_tile_that_is_not_chosen_has_no_ring_and_no_badge() {
    let bench = Bench::new(stage(ThumbState::Ready(handle()), false));
    assert!(ring(&bench).is_none());
    let view = bench.view_of(key()).expect("the tile shows");
    assert!(child(view, "badge").is_none());
}

#[test]
fn a_chosen_tile_still_loading_shows_its_ring() {
    let bench = Bench::new(stage(ThumbState::Loading, true));
    assert!(ring(&bench).is_some());
    let view = bench.view_of(key()).expect("the tile shows");
    assert!(child(view, "badge").is_some());
}

#[test]
fn a_new_choice_fades_its_ring_and_badge_in_over_100_ms() {
    use std::{cell::Cell, rc::Rc};
    let chosen = Rc::new(Cell::new(false));
    let shared = Rc::clone(&chosen);
    let mut bench = Bench::new(Stage::new(move |cx| {
        thumbnail(key(), ThumbState::Ready(handle()), shared.get(), SIZE, cx)
    }));
    assert!(ring(&bench).is_none());
    chosen.set(true);
    bench.advance(0);
    bench.advance(50);
    let alpha = ring(&bench).expect("the ring on its way").ink.alpha;
    assert!(alpha > 0.0 && alpha < 1.0, "{alpha}");
    let view = bench.view_of(key()).expect("the tile shows");
    let badge = child(view, "badge").expect("the badge on its way").opacity;
    assert!(badge > 0.0 && badge < 1.0, "{badge}");
    bench.advance(100);
    assert_eq!(ring(&bench).expect("the ring").ink.alpha, 1.0);
    chosen.set(false);
    bench.advance(0);
    bench.advance(100);
    assert!(ring(&bench).is_none());
}
