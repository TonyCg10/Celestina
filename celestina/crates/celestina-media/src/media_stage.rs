//! The media stage: the picture fitted and zoomed over its ambient light,
//! the chrome over it, and the pointer that zooms and pans it.
#![forbid(unsafe_code)]

use celestina_app::{controls::ImageHandle, Rect};
pub use celestina_app_kit::media::{Size, ZoomState};
use celestina_paint::Role;
use celestina_ui::{
    view, CursorShape, DrawPart, DrawShape, Ink, Key, PointerPhase, PointerSpec, UiEvent, View,
};

use crate::media_cell::part;

/// How much of the stage's canvas darkens the ambient light: the Qt look's
/// brightness of -0.30. Token candidate.
const AMBIENT_DIM: f32 = 0.30;

/// The key of the pointer area that takes the stage's wheel, clicks and
/// drags.
pub fn stage_key(stage: Key) -> Key {
    part(stage, "pointer")
}

/// The stage keyed `key`, `view` (width, height) px. `picture` is fitted by
/// `zoom` and, with a `clip` (rect and corner radius, from `GrowFrom`), shows
/// only inside it; `ambient` is the thumbnail spread behind it. `chrome` is
/// laid over the whole stage at `chrome_opacity` (each piece placed by
/// itself: see `media_chrome`), and takes no hit while it is 0.
///
/// The ambient light is the thumbnail stretched over the stage under a 30 %
/// canvas veil, which fades in with the node; the view layer has no blur or
/// saturation filter, so the σ 12 blur and the -0.20 saturation of the Qt
/// look are not drawn.
pub fn media_stage(
    key: Key,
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
                view::picture(part(key, "ambient"), light.id, light.size, 0.0)
                    .size(w, h)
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
        stage = stage.child(picture_layer(key, view, shown, zoom, clip));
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
    view: Size,
    shown: ImageHandle,
    zoom: &ZoomState,
    clip: Option<(Rect, f32)>,
) -> View {
    let size = (shown.size.0 as f32, shown.size.1 as f32);
    let at = zoom.transform(view, size);
    let picture = |origin: (f32, f32)| {
        view::picture(part(key, "picture"), shown.id, shown.size, 0.0)
            .size(at.w, at.h)
            .at_once()
            .absolute(at.x - origin.0, at.y - origin.1)
    };
    match clip {
        None => picture((0.0, 0.0)),
        Some((rect, radius)) => view::col(part(key, "clip"))
            .size(rect.w, rect.h)
            .radius(radius)
            .clip()
            .absolute(rect.x, rect.y)
            .child(picture((rect.x, rect.y))),
    }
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
