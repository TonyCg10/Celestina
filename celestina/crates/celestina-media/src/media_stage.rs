//! The media stage: the pictures placed by the caller over a backdrop of
//! ambient light, the chrome over them, and the pointer that zooms and pans.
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

/// One picture of the stage, placed by the caller: `picture` is where the
/// whole picture is (in the stage), `clip` the window it shows through (the
/// cell's rect while it grows), `radius` the clip's corners. `sharp` is the
/// decoded picture over the poster, at its own opacity.
pub struct Layer {
    pub item: u64,
    pub poster: ImageHandle,
    pub sharp: Option<(ImageHandle, f32)>,
    pub clip: Rect,
    pub picture: Rect,
    pub radius: f32,
    pub opacity: f32,
}

/// The ambient light of an item and how much of it shows.
pub struct Light {
    pub item: u64,
    pub handle: ImageHandle,
    pub alpha: f32,
}

/// What the stage shows over the window's content: the backdrop (canvas,
/// ambient lights and veil) at `backdrop` opacity, the pictures, the
/// pointer area and the chrome. It has no fill of its own: the window's
/// content shows through the stage until the backdrop fades in.
///
/// Every layer and the backdrop move on the caller's own clock, so they enter
/// and leave at once ([`View::at_once`]) and take their opacity at once; the
/// view layer has no blur or saturation filter, so the ambient light's σ 12
/// blur is made by the caller on the thumbnail.
pub fn media_stage(
    key: Key,
    view: Size,
    backdrop: f32,
    lights: Vec<Light>,
    layers: Vec<Layer>,
    fit: bool,
    chrome: Vec<View>,
    chrome_opacity: f32,
) -> View {
    let (w, h) = view;
    let mut stage = view::col(key).size(w, h).clip().at_once();
    let shown = backdrop.is_finite() && backdrop > 0.0;
    let mut floor = view::col(part(key, "backdrop"))
        .size(w, h)
        .absolute(0.0, 0.0)
        .at_once()
        .opacity_now(backdrop)
        .hidden(!shown)
        .child(
            view::col(part(key, "canvas"))
                .size(w, h)
                .absolute(0.0, 0.0)
                .fill(Role::Canvas)
                .at_once(),
        );
    for light in lights {
        floor = floor.child(
            view::picture(
                item_part(key, "ambient", light.item),
                light.handle.id,
                light.handle.size,
                0.0,
            )
            .size(w, h)
            .blur_now(0.0)
            .at_once()
            .opacity_now(light.alpha)
            .absolute(0.0, 0.0),
        );
    }
    stage = stage.child(
        floor.child(
            view::draw(
                part(key, "veil"),
                vec![DrawPart {
                    shape: DrawShape::Plate { radius: 0.0 },
                    ink: Ink::of(Role::Canvas).alpha(AMBIENT_DIM),
                }],
            )
            .size(w, h)
            .absolute(0.0, 0.0),
        ),
    );
    for layer in layers {
        stage = stage.child(picture_layer(key, layer));
    }
    stage = stage.child(pointer_layer(key, view, fit));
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

/// A single-file stage on its own canvas: `picture` fitted by `zoom` (the
/// light `ambient` spread behind it under a veil), `chrome` over it at
/// `chrome_opacity`. Another `item` swaps the picture as app content swaps
/// (fade and blur); a sharper picture of the same item replaces it at once.
/// For stages that do not grow from a cell or slide, such as a quick look.
pub fn still_stage(
    key: Key,
    item: u64,
    view: Size,
    picture: Option<ImageHandle>,
    ambient: Option<ImageHandle>,
    zoom: &ZoomState,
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
        let size = (shown.size.0 as f32, shown.size.1 as f32);
        let at = zoom.transform(view, size);
        stage = stage.child(
            view::col(part(key, "clip"))
                .size(w, h)
                .clip()
                .absolute(0.0, 0.0)
                .child(
                    view::picture(item_part(key, "picture", item), shown.id, shown.size, 0.0)
                        .size(at.w, at.h)
                        .absolute(at.x, at.y),
                ),
        );
    }
    stage = stage.child(pointer_layer(key, view, zoom.is_fit()));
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

fn picture_layer(key: Key, layer: Layer) -> View {
    let Layer {
        item,
        poster,
        sharp,
        clip,
        picture,
        radius,
        opacity,
    } = layer;
    let at = |name: &'static str, handle: ImageHandle, alpha: f32| {
        view::picture(item_part(key, name, item), handle.id, handle.size, 0.0)
            .size(picture.w, picture.h)
            .blur_now(0.0)
            .at_once()
            .opacity_now(alpha)
            .absolute(picture.x - clip.x, picture.y - clip.y)
    };
    let mut layer = view::col(item_part(key, "clip", item))
        .size(clip.w, clip.h)
        .radius(radius)
        .clip()
        .at_once()
        .opacity_now(opacity)
        .absolute(clip.x, clip.y)
        .child(at("picture", poster, 1.0));
    if let Some((handle, alpha)) = sharp {
        layer = layer.child(at("sharp", handle, alpha));
    }
    layer
}

fn pointer_layer(key: Key, (w, h): Size, fit: bool) -> View {
    let cursor = if fit {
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

    fn rect(x: f32) -> Rect {
        Rect {
            x,
            y: 0.0,
            w: 800.0,
            h: 600.0,
        }
    }

    fn layer(item: u64, x: f32, sharp: Option<u32>) -> Layer {
        Layer {
            item,
            poster: handle(item as u32),
            sharp: sharp.map(|id| (handle(id), 1.0)),
            clip: rect(x),
            picture: rect(x),
            radius: 0.0,
            opacity: 1.0,
        }
    }

    fn stage_of(layers: Vec<Layer>, backdrop: f32) -> View {
        let lights = layers
            .iter()
            .map(|l| Light {
                item: l.item,
                handle: handle(9),
                alpha: 1.0,
            })
            .collect();
        media_stage(
            Key::named("stage"),
            (800.0, 600.0),
            backdrop,
            lights,
            layers,
            true,
            Vec::new(),
            0.0,
        )
    }

    fn node(tree: &Tree, name: &'static str, item: u64) -> Option<celestina_ui::NodeId> {
        tree.node_by_key(item_part(Key::named("stage"), name, item))
    }

    #[test]
    fn a_neighbour_enters_at_once_even_as_another_leaves() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.apply(stage_of(vec![layer(1, 0.0, None)], 1.0), t0);
        tree.apply(
            stage_of(vec![layer(1, -400.0, None), layer(2, 400.0, None)], 1.0),
            ms(10),
        );
        let (old, new) = (node(&tree, "clip", 1), node(&tree, "clip", 2));
        let new = new.expect("the neighbour");
        assert_eq!(tree.effective_opacity(new, ms(10)), 1.0);
        assert_eq!(tree.blur_of(new, ms(10)), Some((0.0, false)));
        // The one that goes on its way leaves without a fade or a blur.
        tree.apply(stage_of(vec![layer(2, 0.0, None)], 1.0), ms(300));
        let old = old.expect("the first one");
        assert_eq!(tree.effective_opacity(old, ms(300)), 0.0);
        assert_eq!(tree.effective_opacity(new, ms(300)), 1.0);
    }

    #[test]
    fn the_sharp_picture_is_a_node_over_the_poster_and_the_backdrop_hides_at_zero() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.apply(stage_of(vec![layer(1, 0.0, None)], 0.0), t0);
        let poster = node(&tree, "picture", 1).expect("the poster");
        assert!(node(&tree, "sharp", 1).is_none());
        tree.apply(stage_of(vec![layer(1, 0.0, Some(7))], 0.5), t0);
        assert_eq!(node(&tree, "picture", 1), Some(poster));
        let sharp = node(&tree, "sharp", 1).expect("the sharp picture");
        assert_eq!(tree.effective_opacity(sharp, t0), 1.0);
        let backdrop = tree.node_by_key(part(Key::named("stage"), "backdrop"));
        assert_eq!(tree.effective_opacity(backdrop.expect("floor"), t0), 0.5);
    }
}
