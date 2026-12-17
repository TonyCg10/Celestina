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

/// What the app has for a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbState {
    /// The worker has not answered: a pulsing placeholder.
    Loading,
    /// The picture is uploaded.
    Ready(ImageHandle),
    /// The file could not be decoded: an unreadable mark.
    Failed,
}

/// What uploads a decoded picture to a window's painter (`ImageCx` in
/// `celestina-app`): `None` when the painter refuses it.
pub trait Upload {
    fn upload(&mut self, rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle>;
}
