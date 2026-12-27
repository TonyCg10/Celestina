//! A page's drag in one window: the engine's picture that follows the pointer
//! and whether a drop would be refused.

use celestina_app_kit::image::ImageHandle;
use celestina_ui::{view, Key, View};

use berilo_engine::seam::{DragImage, DragOp, ViewId};

/// How solid the dragged picture is (preview 4A).
const ALPHA: f32 = 0.7;

enum Picture {
    None,
    /// Not uploaded yet.
    Waiting(DragImage),
    Up {
        handle: ImageHandle,
        size: (u32, u32),
        hotspot: (i32, i32),
    },
}

struct Active {
    view: ViewId,
    picture: Picture,
    refused: bool,
}

/// One window's drag, if its page has one under way.
#[derive(Default)]
pub struct Drag {
    /// Over the page area, in its px.
    pointer: (f32, f32),
    active: Option<Active>,
    /// Pictures of drags that ended, still to be freed.
    gone: Vec<ImageHandle>,
}

impl Drag {
    /// The pointer moved over the page area. True while something follows it.
    pub fn moved(&mut self, x: f32, y: f32) -> bool {
        self.pointer = (x, y);
        self.active.is_some()
    }

    pub fn start(&mut self, view: ViewId, image: Option<DragImage>) {
        self.drop_active();
        self.active = Some(Active {
            view,
            picture: image.map_or(Picture::None, Picture::Waiting),
            refused: false,
        });
    }

    /// What a drop would do now; true when it is for this drag.
    pub fn cursor(&mut self, view: ViewId, op: DragOp) -> bool {
        match self.active.as_mut().filter(|a| a.view == view) {
            Some(active) => {
                active.refused = op == DragOp::None;
                true
            }
            None => false,
        }
    }

    /// The drag of `view` is over; true when this window showed it.
    pub fn end(&mut self, view: ViewId) -> bool {
        let shown = self.view() == Some(view);
        if shown {
            self.drop_active();
        }
        shown
    }

    /// The view whose page is being dragged.
    pub fn view(&self) -> Option<ViewId> {
        self.active.as_ref().map(|a| a.view)
    }

    /// Whether the drag is over nothing that takes it.
    pub fn refused(&self) -> bool {
        self.active.as_ref().is_some_and(|a| a.refused)
    }

    /// The view to cancel: its drag cannot go on once another view is in
    /// front or Berilo shows something over the page (`covered`).
    pub fn stale(&self, front: Option<ViewId>, covered: bool) -> Option<ViewId> {
        self.view().filter(|view| covered || Some(*view) != front)
    }

    fn drop_active(&mut self) {
        if let Some(Active {
            picture: Picture::Up { handle, .. },
            ..
        }) = self.active.take()
        {
            self.gone.push(handle);
        }
    }

    /// Uploads a waiting picture with `upload`; the pictures to free.
    pub fn upload(
        &mut self,
        upload: impl FnOnce(&[u8], (u32, u32)) -> Option<ImageHandle>,
    ) -> Vec<ImageHandle> {
        if let Some(active) = self.active.as_mut() {
            if let Picture::Waiting(image) = &active.picture {
                // A picture that cannot be uploaded is not tried again.
                active.picture =
                    upload(&image.rgba, image.pixels).map_or(Picture::None, |handle| Picture::Up {
                        handle,
                        size: image.size,
                        hotspot: image.hotspot,
                    });
            }
        }
        std::mem::take(&mut self.gone)
    }

    /// The picture, as an absolute child of the page area of `front`, which
    /// clips it.
    pub fn view_over(&self, front: Option<ViewId>) -> Option<View> {
        let active = self.active.as_ref().filter(|a| Some(a.view) == front)?;
        let Picture::Up {
            handle,
            size,
            hotspot,
        } = &active.picture
        else {
            return None;
        };
        Some(
            view::image(Key::named("drag-picture"), handle.id, ALPHA)
                .absolute(
                    self.pointer.0 - hotspot.0 as f32,
                    self.pointer.1 - hotspot.1 as f32,
                )
                .size(size.0 as f32, size.1 as f32),
        )
    }
}

#[cfg(test)]
mod tests;
