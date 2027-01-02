//! The floating window's place under drags, and its controls laid out at its smallest and largest sizes.

use std::time::Instant;

use celestina_app::{
    controls::testing::{laid_out, rect_of},
    ControlSurface, SurfaceLook,
};
use celestina_paint::{PixmapId, Theme};
use celestina_ui::{Interaction, KeyMods, Tree};
use celestina_wayland::InputEvent;

use super::*;

const SCREEN: (u32, u32) = (1920, 1080);

fn float() -> Float {
    let site = "a-very-long-name-for-a-site-that-must-be-cut.example".to_owned();
    Float::new((ViewId(9), ViewId(1)), LayerId(0), site, (5, 5))
}

/// One frame at the size it has; the place it asked for.
fn frame(f: &mut Float) -> Option<LayerPlace> {
    f.frame(LayerDrawn {
        size: (f.place.w, f.place.h()),
        scale: 1.0,
        screen: Some(SCREEN),
    })
}

fn point(f: &mut Float, phase: PointerPhase, pos: (f32, f32)) {
    let ev = PointerEvent {
        phase,
        pos,
        button: Some(PointerButton::Left),
        mods: KeyMods::default(),
        clicks: 1,
    };
    assert_eq!(f.event(&UiEvent::Pointer(k_area(), ev)), Some(Act::Draw));
}

#[test]
fn it_opens_in_the_corner_at_berilos_size() {
    let spec = Float::layer();
    assert_eq!(spec.size, (480, 270));
    assert_eq!((spec.margins.right, spec.margins.bottom), (16, 16));
    assert_eq!(spec.anchors, Anchoring::BottomRight);
}

#[test]
fn a_drag_waits_for_the_window_to_be_where_it_was_put() {
    let mut f = float();
    assert_eq!(frame(&mut f), None);
    point(&mut f, PointerPhase::Press, (100.0, 100.0));
    point(&mut f, PointerPhase::Drag, (70.0, 90.0));
    let asked = f.place;
    assert_eq!((asked.right, asked.bottom), (46.0, 26.0));
    // Still in the old corner: a motion now says nothing.
    point(&mut f, PointerPhase::Drag, (40.0, 80.0));
    assert_eq!(f.place, asked);
    let place = frame(&mut f).map(|p| (p.margins.right, p.margins.bottom));
    assert_eq!(place, Some((46, 26)));
    point(&mut f, PointerPhase::Drag, (40.0, 80.0));
    assert_eq!(f.place, asked);
    assert_eq!(frame(&mut f), None);
    // There: the pointer rests over the point it took.
    point(&mut f, PointerPhase::Drag, (100.0, 100.0));
    assert_eq!(f.place, asked);
    point(&mut f, PointerPhase::Release, (-5_000.0, -5_000.0));
    assert_eq!(
        (f.place.right, f.place.bottom),
        (1440.0, 810.0),
        "on screen"
    );
    assert!(f.drag.is_none());
}

#[test]
fn a_corner_stretches_it_in_its_shape_up_to_the_limit() {
    let mut f = float();
    frame(&mut f);
    point(&mut f, PointerPhase::Press, (2.0, 2.0));
    point(&mut f, PointerPhase::Drag, (-158.0, 2.0));
    assert_eq!((f.place.w, f.place.h()), (640.0, 360.0));
    assert_eq!((f.place.right, f.place.bottom), (16.0, 16.0));
    frame(&mut f);
    frame(&mut f);
    point(&mut f, PointerPhase::Release, (-9_000.0, -9_000.0));
    assert_eq!((f.place.w, f.place.h()), (960.0, 540.0));
    frame(&mut f);
    frame(&mut f);
    // The lower right one keeps the upper left where it is.
    let left = f.place.right + f.place.w;
    point(&mut f, PointerPhase::Press, (958.0, 538.0));
    point(&mut f, PointerPhase::Drag, (638.0, 538.0));
    assert_eq!((f.place.w, f.place.right + f.place.w), (640.0, left));
}

#[test]
fn without_a_screen_it_stays_put() {
    let mut f = float();
    let drawn = LayerDrawn {
        size: SIZE,
        scale: 1.0,
        screen: None,
    };
    f.frame(drawn);
    point(&mut f, PointerPhase::Press, (100.0, 100.0));
    point(&mut f, PointerPhase::Drag, (0.0, 0.0));
    assert_eq!(f.frame(drawn), None);
}

fn built(f: &Float, size: (f32, f32), tree: &Tree) -> View {
    let image = ImageHandle {
        id: PixmapId(1),
        size: (480, 270),
    };
    built_of(f, Some(&image), size, tree)
}

fn built_of(f: &Float, image: Option<&ImageHandle>, size: (f32, f32), tree: &Tree) -> View {
    let theme = Theme::dark();
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, tree, Instant::now(), |cx| f.view(image, cx))
}

#[test]
fn the_controls_come_with_the_pointer() {
    let f = float();
    let mut tree = Tree::new(true, &Theme::dark());
    tree.apply(built(&f, SIZE, &tree), Instant::now());
    tree.layout_measured(SIZE, celestina_app::controls::testing::measure);
    assert!(tree.node_by_key(k_close()).is_none());
    let mut pointer = Interaction::new();
    let mut at = |tree: &mut Tree, ev| {
        pointer.pointer(tree, &ev, Instant::now());
        let view = built(&f, SIZE, tree);
        let keys: Vec<_> = view.children.iter().map(|c| c.key).collect();
        tree.apply(view, Instant::now());
        tree.layout_measured(SIZE, celestina_app::controls::testing::measure);
        assert!(!keys.contains(&k_play()), "the page said nothing");
        keys.contains(&k_close())
    };
    assert!(at(
        &mut tree,
        InputEvent::PointerMotion { x: 200.0, y: 200.0 }
    ));
    let over_close = InputEvent::PointerMotion { x: 460.0, y: 20.0 };
    assert!(at(&mut tree, over_close), "a button under it keeps them");
    assert!(!at(&mut tree, InputEvent::PointerLeave));
}

#[test]
fn a_window_without_a_picture_can_be_left() {
    let mut f = float();
    f.told(FloatState {
        paused: false,
        muted: false,
        at: 1,
        length: 9,
    });
    let view = built_of(&f, None, SIZE, &Tree::new(true, &Theme::dark()));
    let keys: Vec<_> = view.children.iter().map(|c| c.key).collect();
    assert!(keys.contains(&k_close()) && keys.contains(&k_back()));
    assert!(!keys.contains(&k_play()), "nothing to play yet");
}

#[test]
fn the_controls_fit_at_every_size() {
    for w in [MIN_WIDTH, SIZE.0, MAX_WIDTH] {
        let size = (w, (w / SHAPE).round());
        let mut f = float();
        f.told(FloatState {
            paused: true,
            muted: false,
            at: 3_725,
            length: 35_999,
        });
        let view = built(&f, size, &Tree::new(true, &Theme::dark()));
        let tree = laid_out(view, size);
        let of = |key| rect_of(&tree, key);
        for key in [
            k_back(),
            k_close(),
            k_play(),
            k_skip_back(),
            k_skip_forward(),
            k_mute(),
            Key::named("float-site"),
            Key::named("float-track"),
            Key::named("float-time"),
        ] {
            let r = of(key);
            assert!(r.x >= 0.0 && r.y >= 0.0, "{key:?} at {w}");
            assert!(r.x + r.w <= size.0 && r.y + r.h <= size.1, "{key:?} at {w}");
        }
        let (site, close) = (of(Key::named("float-site")), of(k_close()));
        assert!(site.x + site.w <= close.x);
        assert!(of(k_play()).y + PLAY <= of(k_mute()).y);
        let track = of(Key::named("float-track"));
        assert!(track.w > 40.0 && track.x + track.w < of(Key::named("float-time")).x);
    }
}
