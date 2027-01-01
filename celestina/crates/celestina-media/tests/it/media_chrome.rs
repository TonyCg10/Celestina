//! The chrome capsules, arrows and filmstrip: scrim and ink, and the ring on
//! the current frame.

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    Key, View,
};
use celestina_media::media_chrome::{
    arrow_at, current_ring, filmstrip, frames_in, media_arrow, media_button, media_capsule, Dir,
    CAPSULE_HEIGHT, FRAME,
};
use celestina_paint::{PixmapId, Role, Theme};
use celestina_ui::ViewKind;

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|c| find(c, key))
}

fn tints(view: &View, out: &mut Vec<Option<Role>>) {
    if let ViewKind::Icon { tint, .. } = &view.kind {
        out.push(*tint);
    }
    for c in &view.children {
        tints(c, out);
    }
}

fn fill_of(view: &View) -> Option<Role> {
    match &view.kind {
        ViewKind::Box { fill, .. } => *fill,
        _ => None,
    }
}

fn frames(n: u64) -> Vec<(Key, ThumbState)> {
    (0..n)
        .map(|i| {
            let handle = ImageHandle {
                id: PixmapId(i as u32 + 1),
                size: (200, 100),
            };
            (Key::indexed("frame", i), ThumbState::Ready(handle))
        })
        .collect()
}

#[test]
fn chrome_is_liquid_glass_with_no_fill_of_its_own() {
    let capsule = media_capsule(
        Key::named("capsule"),
        vec![
            media_button(Key::named("zoom"), "zoom-in", "Zoom", false),
            media_button(Key::named("zoomed"), "zoom-in", "Zoom", true),
        ],
    );
    assert_eq!((fill_of(&capsule), capsule.liquid), (None, true));
    assert_eq!(capsule.style.size.height.value(), CAPSULE_HEIGHT);
    let mut ink = Vec::new();
    tints(&capsule, &mut ink);
    assert_eq!(ink, [Some(Role::MediaScrimInk), Some(Role::AccentLink)]);
    let on = find(&capsule, Key::named("zoomed")).expect("the button");
    let ViewKind::Draw { parts, .. } = &on.children[0].kind else {
        panic!("the plate of a switched on button")
    };
    let roles: Vec<Role> = parts.iter().map(|p| p.ink.role).collect();
    assert_eq!(roles, [Role::MediaScrim, Role::BadgeAccentFill]);

    let arrow = media_arrow(Key::named("next"), Dir::Right, "Next");
    assert_eq!((fill_of(&arrow), arrow.liquid), (None, true));
    let mut ink = Vec::new();
    tints(&arrow, &mut ink);
    assert_eq!(ink, [Some(Role::MediaScrimInk)]);
    let strip = filmstrip(&Theme::dark(), Key::named("strip"), &frames(2), 0);
    assert_eq!((fill_of(&strip), strip.liquid), (None, true));
}

#[test]
fn arrows_sit_16_px_in_from_each_side_centred() {
    assert_eq!(arrow_at((1000.0, 700.0), Dir::Left), (16.0, 330.0));
    assert_eq!(arrow_at((1000.0, 700.0), Dir::Right), (944.0, 330.0));
}

#[test]
fn a_narrow_stage_fits_fewer_frames() {
    assert_eq!(frames_in(420.0), 4);
    assert_eq!(frames_in(900.0), 11);
    assert_eq!(frames_in(10.0), 1);
}

#[test]
fn filmstrip_marks_the_current_frame() {
    let items = frames(5);
    let strip = filmstrip(&Theme::dark(), Key::named("strip"), &items, 2);
    for (i, (key, _)) in items.iter().enumerate() {
        let frame = find(&strip, *key).expect("a frame");
        assert_eq!(frame.style.size.width.value(), FRAME.0);
        assert_eq!(frame.style.size.height.value(), FRAME.1);
        assert_eq!(find(frame, current_ring(*key)).is_some(), i == 2, "{i}");
    }
}

#[test]
fn the_current_frame_wears_the_shared_selection() {
    let strip = filmstrip(&Theme::dark(), Key::named("strip"), &frames(3), 1);
    let (key, _) = frames(3)[1];
    let mark = find(&strip, current_ring(key)).expect("the mark");
    let ViewKind::Draw { parts, .. } = &mark.kind else {
        panic!("not a drawing")
    };
    let roles: Vec<Role> = parts.iter().map(|p| p.ink.role).collect();
    assert_eq!(roles, [Role::SelectedWash, Role::SelectedBar]);
}
