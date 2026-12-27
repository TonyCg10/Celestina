//! Drag and drop. Off-screen CEF has no system drag: Berilo takes the drag a
//! page starts and is both its source and its target, in the same view; for
//! files from another app it is only the target. Every drag ends exactly once.
//!
//! Nothing here calls CEF while the shared state is borrowed: a call may come
//! back into a handler.

use std::{os::raw::c_int, path::PathBuf};

use cef::*;

use super::{keys, state};
use crate::seam::{
    drag_image, DragImage, DragOp, EngineEvent, Mods, ViewId, ViewSize, DRAG_FILES_MAX,
};

/// The most bytes of a drag picture copied out of CEF before it is bounded.
const IMAGE_BYTES_MAX: usize = 4096 * 4096 * 4;

/// What a page sees as the dragged file while it is only hovering: nothing
/// that exists, so it learns "files" and the renderer gets access to none.
const HOVER_STAND_IN: &str = "/nonexistent/berilo-drag";

/// The drag under way. The data is the copy CEF's target side holds.
pub struct Drag {
    view: ViewId,
    /// Started by the page, so CEF has a source side to end and Berilo an
    /// event to send; otherwise files from another app.
    page: bool,
    browser: Browser,
    browser_id: i32,
    allowed: DragOperationsMask,
    op: DragOperationsMask,
    /// The pointer's last place in the view.
    at: (c_int, c_int),
}

fn mouse(at: (c_int, c_int), mods: Mods) -> MouseEvent {
    MouseEvent {
        x: at.0,
        y: at.1,
        modifiers: keys::modifier_flags(mods) | keys::flags::LEFT_MOUSE,
    }
}

fn drag_op(mask: DragOperationsMask) -> DragOp {
    type Flag = sys::cef_drag_operations_mask_t;
    let mask: Flag = mask.into();
    let has = |flag: Flag| mask.0 & flag.0 != 0;
    if has(Flag::DRAG_OPERATION_COPY) {
        DragOp::Copy
    } else if has(Flag::DRAG_OPERATION_MOVE) {
        DragOp::Move
    } else if has(Flag::DRAG_OPERATION_LINK) {
        DragOp::Link
    } else {
        DragOp::None
    }
}

/// The picture the renderer gave the drag, as the bitmap CEF holds.
fn picture(data: &DragData, scale: f32) -> Option<DragImage> {
    if data.has_image() == 0 {
        return None;
    }
    let image = data.image()?;
    let size = (
        u32::try_from(image.width()).ok()?,
        u32::try_from(image.height()).ok()?,
    );
    let (mut width, mut height) = (0, 0);
    let bitmap = image.as_bitmap(
        scale,
        ColorType::RGBA_8888,
        AlphaType::POSTMULTIPLIED,
        Some(&mut width),
        Some(&mut height),
    )?;
    let len = bitmap.size();
    if len > IMAGE_BYTES_MAX {
        return None;
    }
    let mut rgba = vec![0; len];
    let copied = bitmap.data(Some(&mut rgba), 0);
    rgba.truncate(copied);
    let pixels = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    let hotspot = data.image_hotspot();
    drag_image(rgba, pixels, size, (hotspot.x, hotspot.y))
}

fn take(wanted: impl FnOnce(&Drag) -> bool) -> Option<Drag> {
    state::with(|s| s.drag.take_if(|d| wanted(d))).flatten()
}

fn ended(view: ViewId) {
    state::with(|s| s.events.push(EngineEvent::DragEnded { view }));
}

/// Ends `drag` with nothing dropped, on each side it has.
fn abandon(drag: Drag) {
    if let Some(host) = drag.browser.host() {
        host.drag_target_drag_leave();
        if drag.page {
            host.drag_source_ended_at(drag.at.0, drag.at.1, DragOperationsMask::default());
            host.drag_source_system_drag_ended();
        }
    }
    if drag.page {
        ended(drag.view);
    }
}

/// A page's drag, offered by CEF. Taken only while the person holds the left
/// button on that view; `false` makes CEF abort it.
pub(super) fn start(
    browser: &Browser,
    data: &DragData,
    allowed: DragOperationsMask,
    at: (c_int, c_int),
) -> bool {
    let browser_id = browser.identifier();
    let Some((view, size)) = state::with(|s| {
        let held = s.pressed == Some(browser_id);
        s.views
            .get(&browser_id)
            .filter(|v| held && !v.devtools)
            .map(|v| (v.id, v.size))
    })
    .flatten() else {
        return false;
    };
    let Some(host) = browser.host() else {
        return false;
    };
    // The data is read only; the copy is what re-enters the page, without the
    // files a renderer may have named or filled (CEF also refuses contents).
    let Some(mut copy) = ImplDragData::clone(data) else {
        return false;
    };
    copy.clear_filenames();
    copy.reset_file_contents();
    if let Some(old) = take(|_| true) {
        if old.browser_id == browser_id {
            // CEF's source side already follows the new drag: ending the old
            // one there would end this one.
            host.drag_target_drag_leave();
            if old.page {
                ended(old.view);
            }
        } else {
            abandon(old);
        }
    }
    let at = clamped(at, size);
    let image = picture(data, size.scale);
    state::with(|s| {
        s.drag = Some(Drag {
            view,
            page: true,
            browser: browser.clone(),
            browser_id,
            allowed,
            op: DragOperationsMask::default(),
            at,
        });
        s.events.push(EngineEvent::DragStarted { view, image });
    });
    host.drag_target_drag_enter(Some(&mut copy), Some(&mouse(at, Mods::default())), allowed);
    true
}

fn clamped((x, y): (c_int, c_int), size: ViewSize) -> (c_int, c_int) {
    let last = |side: u32| c_int::try_from(side.saturating_sub(1)).unwrap_or(c_int::MAX);
    (x.clamp(0, last(size.width)), y.clamp(0, last(size.height)))
}

/// What a drop would do now, as the page answered.
pub(super) fn update(browser_id: i32, op: DragOperationsMask) {
    state::with(|s| {
        // Over another app's files the compositor owns the cursor.
        let Some(drag) = s
            .drag
            .as_mut()
            .filter(|d| d.page && d.browser_id == browser_id)
        else {
            return;
        };
        drag.op = op;
        let view = drag.view;
        s.events.push(EngineEvent::DragCursor {
            view,
            op: drag_op(op),
        });
    });
}

/// Whether `view` has a drag under way.
pub(super) fn active(view: ViewId) -> bool {
    state::with(|s| s.drag.as_ref().is_some_and(|d| d.view == view)).unwrap_or(false)
}

/// Whether that drag is one its page started.
pub(super) fn of_page(view: ViewId) -> bool {
    state::with(|s| s.drag.as_ref().is_some_and(|d| d.page && d.view == view)).unwrap_or(false)
}

/// Whether `url`, asked for by `browser_id`, would open a file that was
/// dropped there: a drop the page does not take opens nothing.
pub(super) fn opens_dropped(browser_id: i32, url: &str) -> bool {
    let opens = url.starts_with("file:")
        && state::with(|s| s.dropped.contains(&browser_id)).unwrap_or(false);
    if opens {
        tracing::info!("a file address after a drop refused");
    }
    opens
}

fn file_data(paths: &[&str]) -> Option<DragData> {
    let data = drag_data_create()?;
    for path in paths {
        data.add_file(Some(&(*path).into()), None);
    }
    Some(data)
}

/// The size of `browser`'s view, when a drag from another app may enter it.
fn open_to_files(browser_id: i32) -> Option<(ViewId, ViewSize)> {
    state::with(|s| {
        s.views
            .get(&browser_id)
            .filter(|v| !v.devtools)
            .map(|v| (v.id, v.size))
    })
    .flatten()
}

fn inside((x, y): (f32, f32), size: ViewSize) -> Option<(c_int, c_int)> {
    let within = x >= 0.0 && y >= 0.0 && x < size.width as f32 && y < size.height as f32;
    within.then(|| (x.round() as c_int, y.round() as c_int))
}

/// Takes `data` over `browser`'s view as the drag of another app.
fn enter(browser: &Browser, view: ViewId, mut data: DragData, at: (c_int, c_int)) -> bool {
    let Some(host) = browser.host() else {
        return false;
    };
    if let Some(old) = take(|_| true) {
        abandon(old);
    }
    let allowed = DragOperationsMask::from(sys::cef_drag_operations_mask_t::DRAG_OPERATION_COPY);
    state::with(|s| {
        s.drag = Some(Drag {
            view,
            page: false,
            browser: browser.clone(),
            browser_id: browser.identifier(),
            allowed,
            op: DragOperationsMask::default(),
            at,
        });
    });
    host.drag_target_drag_enter(Some(&mut data), Some(&mouse(at, Mods::default())), allowed);
    true
}

/// Another app's files are over `browser`'s view at `(x, y)`.
pub(super) fn files_over(browser: &Browser, x: f32, y: f32) {
    let Some((view, size)) = open_to_files(browser.identifier()) else {
        return;
    };
    if active(view) {
        if !of_page(view) {
            over(view, x, y, Mods::default());
        }
    } else if let (Some(at), Some(data)) = (inside((x, y), size), file_data(&[HOVER_STAND_IN])) {
        enter(browser, view, data, at);
    }
}

/// The person dropped `paths` on `browser`'s view at `(x, y)`.
pub(super) fn files_drop(browser: &Browser, paths: &[PathBuf], x: f32, y: f32) {
    let browser_id = browser.identifier();
    let Some((view, size)) = open_to_files(browser_id) else {
        return;
    };
    cancel(view);
    // CEF takes paths as text: a name that is not UTF-8 would name another file.
    let named: Vec<&str> = paths
        .iter()
        .filter_map(|path| path.to_str())
        .take(DRAG_FILES_MAX)
        .collect();
    let Some(at) = inside((x, y), size).filter(|_| !named.is_empty()) else {
        return;
    };
    let Some(data) = file_data(&named) else {
        return;
    };
    // Before the page can act on it: an untaken drop must not open the file.
    state::with(|s| s.dropped.insert(browser_id));
    if !enter(browser, view, data, at) {
        return;
    }
    let Some(drag) = take(|d| d.view == view) else {
        return;
    };
    if let Some(host) = drag.browser.host() {
        let event = mouse(at, Mods::default());
        host.drag_target_drag_over(Some(&event), drag.allowed);
        host.drag_target_drop(Some(&event));
    }
}

/// Moves `view`'s drag to `(x, y)` and tells the page; a place outside the
/// view cancels it. The drag, when it goes on.
fn moved(view: ViewId, x: f32, y: f32, mods: Mods) -> Option<(BrowserHost, MouseEvent)> {
    let at = (x.round() as c_int, y.round() as c_int);
    let (browser, allowed, inside) = state::with(|s| {
        let drag = s.drag.as_mut().filter(|d| d.view == view)?;
        let size = s.views.get(&drag.browser_id)?.size;
        let inside = x >= 0.0 && y >= 0.0 && x < size.width as f32 && y < size.height as f32;
        if inside {
            drag.at = at;
        }
        Some((drag.browser.clone(), drag.allowed, inside))
    })
    .flatten()?;
    if !inside {
        cancel(view);
        return None;
    }
    let host = browser.host()?;
    let event = mouse(at, mods);
    host.drag_target_drag_over(Some(&event), allowed);
    Some((host, event))
}

/// [`moved`] for a caller that only moves.
pub(super) fn over(view: ViewId, x: f32, y: f32, mods: Mods) {
    moved(view, x, y, mods);
}

/// Drops `view`'s drag at `(x, y)`: the page's `drop`, then its `dragend`.
pub(super) fn release(view: ViewId, x: f32, y: f32, mods: Mods) {
    let Some((host, event)) = moved(view, x, y, mods) else {
        return;
    };
    let Some(drag) = take(|d| d.view == view) else {
        return;
    };
    host.drag_target_drop(Some(&event));
    host.drag_source_ended_at(event.x, event.y, drag.op);
    host.drag_source_system_drag_ended();
    ended(view);
}

/// Cancels the drag of `view`, if it has one.
pub(super) fn cancel(view: ViewId) {
    if let Some(drag) = take(|d| d.view == view) {
        abandon(drag);
    }
}

/// The same by browser, for CEF's handlers.
pub(super) fn cancel_browser(browser_id: i32) {
    if let Some(drag) = take(|d| d.browser_id == browser_id) {
        abandon(drag);
    }
}

/// The browser is gone: its drag ends with nobody left to tell in CEF.
pub(super) fn forget(browser_id: i32) {
    state::with(|s| {
        if s.pressed == Some(browser_id) {
            s.pressed = None;
        }
        s.dropped.remove(&browser_id);
    });
    if let Some(drag) = take(|d| d.browser_id == browser_id).filter(|d| d.page) {
        ended(drag.view);
    }
}
