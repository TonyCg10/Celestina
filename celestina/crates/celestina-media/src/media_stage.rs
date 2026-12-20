//! The media stage: the picture fitted and zoomed over its ambient light,
//! the chrome over it, and the pointer that zooms and pans it.
#![forbid(unsafe_code)]

use std::hash::{DefaultHasher, Hash, Hasher};

use celestina_app::{controls::ImageHandle, Rect};
pub use celestina_app_kit::media::{Size, ZoomState};
use celestina_paint::Role;
use celestina_ui::{
    view, CursorShape, DrawPart, DrawShape, Ink, Key, PointerPhase, PointerSpec, UiEvent, View,
};

use crate::media_cell::part;

/// The key of the part `name` of the stage keyed `key` showing `item`: a
/// new item's picture and light are new nodes, so they swap in.
fn item_part(key: Key, name: &'static str, item: u64) -> Key {
    let mut hasher = DefaultHasher::new();
    (key, item).hash(&mut hasher);
    Key::indexed(name, hasher.finish())
}

/// How much of the stage's canvas darkens the ambient light: the Qt look's
/// brightness of -0.30. Token candidate.
const AMBIENT_DIM: f32 = 0.30;

/// The key of the pointer area that takes the stage's wheel, clicks and
/// drags.
pub fn stage_key(stage: Key) -> Key {
    part(stage, "pointer")
}

/// The stage keyed `key`, `view` (width, height) px, showing `item` (an id
/// of the file, such as a hash of its path). `picture` is fitted by
/// `zoom` and, with a `clip` (rect and corner radius, from `GrowFrom`), shows
/// only inside it; `ambient` is the thumbnail spread behind it. `chrome` is
/// laid over the whole stage at `chrome_opacity` (each piece placed by
/// itself: see `media_chrome`), and takes no hit while it is 0.
///
/// The ambient light is the thumbnail stretched over the stage under a 30 %
/// canvas veil, which fades in with the node; the view layer has no blur or
/// saturation filter, so the σ 12 blur and the -0.20 saturation of the Qt
/// look are not drawn.
///
/// Another `item` swaps the picture as app content swaps (fade and blur);
/// its light fades without blurring. A sharper picture of the same item (a
/// poster, then the decoded file) replaces it at once.
pub fn media_stage(
    key: Key,
    item: u64,
    view: Size,
    picture: Option<ImageHandle>,
    ambient: Option<ImageHandle>,
    zoom: &ZoomState,
    clip: Option<(Rect, f32)>,
    chrome: Vec<View>,
    chrome_opacity: f32,
) -> View {
    let (w, h) = view;
    let mut stage = view::col(key).size(w, h).fill(Role::Canvas).clip();
    if let Some(light) = ambient {
        stage = stage
            .child(
                view::picture(item_part(key, "ambient", item), light.id, light.size, 0.0)
                    .size(w, h)
                    .blur_now(0.0)
                    .absolute(0.0, 0.0),
            )
            .child(
                view::draw(
                    part(key, "veil"),
                    vec![DrawPart {
                        shape: DrawShape::Plate { radius: 0.0 },
                        ink: Ink::of(Role::Canvas).alpha(AMBIENT_DIM),
                    }],
                )
                .size(w, h)
                .absolute(0.0, 0.0),
            );
    }
    if let Some(shown) = picture {
        stage = stage.child(picture_layer(key, item, view, shown, zoom, clip));
    }
    stage = stage.child(pointer_layer(key, view, zoom));
    let seen = chrome_opacity.is_finite() && chrome_opacity > 0.0;
    stage.child(
        view::col(part(key, "chrome"))
            .size(w, h)
            .absolute(0.0, 0.0)
            .opacity(chrome_opacity)
            .hidden(!seen)
            .children(chrome),
    )
}

fn picture_layer(
    key: Key,
    item: u64,
    view: Size,
    shown: ImageHandle,
    zoom: &ZoomState,
    clip: Option<(Rect, f32)>,
) -> View {
    let size = (shown.size.0 as f32, shown.size.1 as f32);
    let at = zoom.transform(view, size);
    let picture = |origin: (f32, f32)| {
        view::picture(item_part(key, "picture", item), shown.id, shown.size, 0.0)
            .size(at.w, at.h)
            .absolute(at.x - origin.0, at.y - origin.1)
    };
    // Always under the same clip: a picture changing parent as the grow ends
    // would leave and enter again, and the tree would fade it.
    let (rect, radius) = clip.unwrap_or((
        Rect {
            x: 0.0,
            y: 0.0,
            w: view.0,
            h: view.1,
        },
        0.0,
    ));
    view::col(part(key, "clip"))
        .size(rect.w, rect.h)
        .radius(radius)
        .clip()
        .absolute(rect.x, rect.y)
        .child(picture((rect.x, rect.y)))
}

fn pointer_layer(key: Key, (w, h): Size, zoom: &ZoomState) -> View {
    let cursor = if zoom.is_fit() {
        CursorShape::Default
    } else {
        CursorShape::Grab
    };
    view::pointer_area(
        stage_key(key),
        PointerSpec {
            cursor,
            drag_cursor: Some(CursorShape::Grabbing),
            wheel: true,
            // The stage takes its keys (arrows, Space) through the focus.
            focusable: true,
            ..PointerSpec::default()
        },
    )
    .size(w, h)
    .absolute(0.0, 0.0)
}

/// Feeds the pointer's `ev` for the stage keyed `stage` to `zoom` over a
/// picture of `picture` px in `view`: `Ctrl`+wheel zooms at the pointer, a
/// double click toggles fit and 2× at it, a drag pans a zoomed picture.
/// True when the zoom or the pan changed.
pub fn stage_pointer(
    stage: Key,
    ev: &UiEvent,
    zoom: &mut ZoomState,
    view: Size,
    picture: Size,
) -> bool {
    let UiEvent::Pointer(key, p) = ev else {
        return false;
    };
    if *key != stage_key(stage) {
        return false;
    }
    match p.phase {
        PointerPhase::Wheel { notches, .. } if p.mods.ctrl && notches != 0.0 => {
            let before = (zoom.level, zoom.centre);
            zoom.wheel(-notches, p.pos, view, picture);
            before != (zoom.level, zoom.centre)
        }
        PointerPhase::Press if p.clicks >= 2 => {
            zoom.end_drag();
            zoom.toggle(p.pos, view, picture);
            true
        }
        PointerPhase::Press => {
            zoom.begin_drag(p.pos);
            false
        }
        PointerPhase::Drag => zoom.drag_to(p.pos, view, picture),
        PointerPhase::Release | PointerPhase::Cancel => {
            zoom.end_drag();
            false
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use celestina_paint::{PixmapId, Theme};
    use celestina_ui::Tree;

    use super::*;

    fn handle(id: u32) -> ImageHandle {
        ImageHandle {
            id: PixmapId(id),
            size: (640, 480),
        }
    }

    fn stage_of(item: u64, picture: u32, light: u32) -> View {
        clipped(item, picture, light, None)
    }

    fn clipped(item: u64, picture: u32, light: u32, clip: Option<(Rect, f32)>) -> View {
        let zoom = ZoomState::default();
        let (key, size) = (Key::named("stage"), (800.0, 600.0));
        let (picture, light) = (Some(handle(picture)), Some(handle(light)));
        media_stage(
            key,
            item,
            size,
            picture,
            light,
            &zoom,
            clip,
            Vec::new(),
            0.0,
        )
    }

    #[test]
    fn another_item_swaps_its_picture_and_light_and_a_sharper_one_replaces_it_at_once() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        let stage = Key::named("stage");
        let node = |tree: &Tree, name, item| tree.node_by_key(item_part(stage, name, item));
        tree.apply(stage_of(1, 2, 1), t0);
        // The decoded file after its poster: the same node, still at once.
        let poster = node(&tree, "picture", 1).expect("the poster");
        tree.apply(stage_of(1, 3, 1), ms(10));
        assert_eq!(node(&tree, "picture", 1), Some(poster));
        assert_eq!(tree.effective_opacity(poster, ms(10)), 1.0);
        // The next file: the picture swaps with a blur, the light without.
        tree.apply(stage_of(2, 4, 5), ms(20));
        assert_eq!(tree.blur_of(poster, ms(56)), Some((4.0, true)));
        let old_light = node(&tree, "ambient", 1).expect("the old light");
        assert_eq!(tree.blur_of(old_light, ms(56)), Some((0.0, true)));
        let picture = node(&tree, "picture", 2).expect("the new picture");
        assert_eq!(tree.effective_opacity(picture, ms(20)), 0.0);
        assert_eq!(tree.blur_of(picture, ms(20)), Some((8.0, false)));
        let light = node(&tree, "ambient", 2).expect("the new light");
        assert_eq!(tree.effective_opacity(light, ms(20)), 0.0);
        assert_eq!(tree.blur_of(light, ms(20)), Some((0.0, false)));
        assert_eq!(tree.effective_opacity(light, ms(260)), 1.0);
    }

    #[test]
    fn the_picture_stays_one_node_as_its_grow_ends() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        let growing = Rect {
            x: 100.0,
            y: 80.0,
            w: 200.0,
            h: 150.0,
        };
        tree.apply(clipped(1, 2, 1, Some((growing, 12.0))), t0);
        let key = item_part(Key::named("stage"), "picture", 1);
        let picture = tree.node_by_key(key).expect("the growing picture");
        tree.apply(clipped(1, 2, 1, None), t0);
        assert_eq!(tree.node_by_key(key), Some(picture));
        assert_eq!(tree.effective_opacity(picture, t0), 1.0);
    }
}
