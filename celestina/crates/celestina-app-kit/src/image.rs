//! A picture the window's painter holds for an app: what a thumbnail or a
//! video player hands the view.

use celestina_paint::PixmapId;

/// A picture uploaded to the window's painter, and its size in pixels (the
/// control covers its tile with it and crops what overflows).
///
/// It is `Copy`: copies are the same picture, and only `ImageCx::release`
/// frees it, once for all of them (a second release is harmless). The id is
/// the window's own: the painter is made once per window and never reused, so
/// a handle is never mistaken for another picture's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageHandle {
    pub id: PixmapId,
    pub size: (u32, u32),
}
