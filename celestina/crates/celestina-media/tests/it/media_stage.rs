//! The stage's layers, its clip and what its pointer does to the zoom.

use celestina_app::{controls::ImageHandle, Key, Rect, UiEvent, View};
use celestina_app_kit::media::ZoomState;
use celestina_media::media_stage::{media_stage, stage_key, stage_pointer, Layer, Light};
use celestina_paint::PixmapId;
use celestina_ui::{KeyMods, PointerButton, PointerEvent, PointerPhase, ViewKind};

const VIEW: (f32, f32) = (800.0, 600.0);
const PICTURE: (f32, f32) = (400.0, 300.0);

fn handle(id: u32) -> ImageHandle {
    ImageHandle {
        id: PixmapId(id),
        size: (400, 300),
    }
}

fn pictures(view: &View, out: &mut Vec<PixmapId>) {
    if let ViewKind::Picture { id, .. } = &view.kind {
        out.push(*id);
    }
    for c in &view.children {
        pictures(c, out);
    }
}

fn stage(clip: Option<(Rect, f32)>, opacity: f32) -> View {
    let (clip, radius) = clip.unwrap_or((Rect::whole(VIEW), 0.0));
    let layer = Layer {
        item: 0,
        poster: handle(2),
        sharp: None,
        clip,
        picture: Rect::whole(VIEW),
        radius,
        opacity: 1.0,
    };
    let light = Light {
        item: 0,
        handle: handle(1),
        alpha: 1.0,
    };
    media_stage(
        Key::named("stage"),
        VIEW,
        1.0,
        vec![light],
        vec![layer],
        true,
        vec![celestina_ui::view::col(Key::named("chrome-piece"))],
        opacity,
    )
}

#[test]
fn ambient_sits_under_the_picture() {
    let mut ids = Vec::new();
    pictures(&stage(None, 1.0), &mut ids);
    assert_eq!(ids, [PixmapId(1), PixmapId(2)]);
}

#[test]
fn chrome_takes_no_hit_while_it_is_faded_out() {
    let hidden = |v: &View| {
        v.children.iter().any(|c| {
            c.children
                .iter()
                .any(|g| g.key == Key::named("chrome-piece"))
                && c.style.display == taffy::Display::None
        })
    };
    assert!(!hidden(&stage(None, 1.0)));
    assert!(hidden(&stage(None, 0.0)));
}

#[test]
fn a_clip_wraps_the_picture_with_its_radius() {
    let rect = Rect {
        x: 100.0,
        y: 80.0,
        w: 170.0,
        h: 170.0,
    };
    let view = stage(Some((rect, 12.0)), 1.0);
    let clip = view
        .children
        .iter()
        .find(|c| c.clip && c.style.size.width.value() == 170.0)
        .expect("the clip");
    assert!(matches!(clip.kind, ViewKind::Box { radius, .. } if radius == 12.0));
}

fn pointer(phase: PointerPhase, pos: (f32, f32), ctrl: bool, clicks: u8) -> UiEvent {
    UiEvent::Pointer(
        stage_key(Key::named("stage")),
        PointerEvent {
            phase,
            pos,
            button: Some(PointerButton::Left),
            mods: KeyMods { shift: false, ctrl },
            clicks,
        },
    )
}

#[test]
fn ctrl_wheel_zooms_and_a_plain_wheel_does_not() {
    let mut zoom = ZoomState::default();
    let wheel = |ctrl| {
        pointer(
            PointerPhase::Wheel {
                dx: 0.0,
                dy: -15.0,
                notches: -1.0,
            },
            (400.0, 300.0),
            ctrl,
            0,
        )
    };
    let key = Key::named("stage");
    assert!(!stage_pointer(key, &wheel(false), &mut zoom, VIEW, PICTURE));
    assert!(zoom.is_fit());
    assert!(stage_pointer(key, &wheel(true), &mut zoom, VIEW, PICTURE));
    assert!(zoom.level > 1.0);
}

#[test]
fn a_double_click_toggles_and_a_drag_pans_a_zoomed_picture() {
    let key = Key::named("stage");
    let mut zoom = ZoomState::default();
    let drag = |from: (f32, f32), to: (f32, f32), zoom: &mut ZoomState| {
        stage_pointer(
            key,
            &pointer(PointerPhase::Press, from, false, 1),
            zoom,
            VIEW,
            PICTURE,
        );
        let moved = stage_pointer(
            key,
            &pointer(PointerPhase::Drag, to, false, 1),
            zoom,
            VIEW,
            PICTURE,
        );
        stage_pointer(
            key,
            &pointer(PointerPhase::Release, to, false, 1),
            zoom,
            VIEW,
            PICTURE,
        );
        moved
    };
    assert!(
        !drag((300.0, 300.0), (200.0, 300.0), &mut zoom),
        "no pan at fit"
    );
    assert!(stage_pointer(
        key,
        &pointer(PointerPhase::Press, (400.0, 300.0), false, 2),
        &mut zoom,
        VIEW,
        PICTURE
    ));
    assert_eq!(zoom.level, 2.0);
    let before = zoom.transform(VIEW, PICTURE);
    assert!(drag((300.0, 300.0), (250.0, 300.0), &mut zoom));
    assert_eq!(zoom.transform(VIEW, PICTURE).x, before.x - 50.0);
}
