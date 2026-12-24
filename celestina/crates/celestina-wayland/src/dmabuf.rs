//! A dmabuf frame another process rendered (a browser engine's GPU process),
//! checked before it reaches EGL: planes, size, format, visible rect, and the
//! `EGL_EXT_image_dma_buf_import` attribute list it becomes.

use std::os::fd::{AsRawFd, BorrowedFd};

/// The longest side a frame may have, px. A frame comes from another process,
/// so its size is input, not a fact (Berilo's threat model, 4.4).
pub const MAX_SIDE: u32 = 16384;

/// The most planes a dmabuf may carry (`EGL_DMA_BUF_PLANE3_*` is the last).
pub const MAX_PLANES: usize = 4;

/// DRM fourcc codes the import accepts: 8-bit RGBA in either byte order, with
/// or without alpha.
pub mod fourcc {
    pub const ARGB8888: u32 = u32::from_le_bytes(*b"AR24");
    pub const XRGB8888: u32 = u32::from_le_bytes(*b"XR24");
    pub const ABGR8888: u32 = u32::from_le_bytes(*b"AB24");
    pub const XBGR8888: u32 = u32::from_le_bytes(*b"XB24");
}

/// `DRM_FORMAT_MOD_INVALID`: the producer gave no modifier; EGL then picks
/// the implicit one.
pub const MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;

const LINUX_DRM_FOURCC_EXT: usize = 0x3271;
const PLANE_FD: [usize; MAX_PLANES] = [0x3272, 0x3275, 0x3278, 0x3440];
const PLANE_OFFSET: [usize; MAX_PLANES] = [0x3273, 0x3276, 0x3279, 0x3441];
const PLANE_PITCH: [usize; MAX_PLANES] = [0x3274, 0x3277, 0x327A, 0x3442];
const PLANE_MOD_LO: [usize; MAX_PLANES] = [0x3443, 0x3445, 0x3447, 0x3449];
const PLANE_MOD_HI: [usize; MAX_PLANES] = [0x3444, 0x3446, 0x3448, 0x344A];
const EGL_WIDTH: usize = 0x3057;
const EGL_HEIGHT: usize = 0x3056;
const EGL_NONE: usize = 0x3038;

/// One plane: its file descriptor, valid while the producer's callback runs.
#[derive(Clone, Copy, Debug)]
pub struct DmabufPlane<'a> {
    pub fd: BorrowedFd<'a>,
    pub offset: u32,
    pub stride: u32,
}

/// A rectangle of the frame in buffer px.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// What a producer hands over for one frame. `width`×`height` is the coded
/// size of the buffer; `visible` the part that is the picture.
#[derive(Clone, Debug)]
pub struct DmabufFrame<'a> {
    pub width: u32,
    pub height: u32,
    pub fourcc: u32,
    pub modifier: u64,
    pub planes: Vec<DmabufPlane<'a>>,
    pub visible: Crop,
}

/// Why a frame was not imported.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ImportError {
    #[error("a dmabuf frame has {0} planes; 1 to 4 are allowed")]
    Planes(usize),
    #[error("a dmabuf frame of {0}×{1} px is outside 1 to 16384 per side")]
    Size(u32, u32),
    #[error("dmabuf format {0:#010x} is not one of AR24, XR24, AB24, XB24")]
    Format(u32),
    #[error("the visible rect {0:?} is not inside the frame")]
    Visible(Crop),
    #[error("EGL lacks {0}")]
    Extension(&'static str),
    #[error("{0} failed")]
    Call(&'static str),
}

impl DmabufFrame<'_> {
    /// Checks everything about the frame that does not need the GPU.
    pub fn validate(&self) -> Result<(), ImportError> {
        if self.planes.is_empty() || self.planes.len() > MAX_PLANES {
            return Err(ImportError::Planes(self.planes.len()));
        }
        let side_ok = |side: u32| (1..=MAX_SIDE).contains(&side);
        if !side_ok(self.width) || !side_ok(self.height) {
            return Err(ImportError::Size(self.width, self.height));
        }
        if ![
            fourcc::ARGB8888,
            fourcc::XRGB8888,
            fourcc::ABGR8888,
            fourcc::XBGR8888,
        ]
        .contains(&self.fourcc)
        {
            return Err(ImportError::Format(self.fourcc));
        }
        let v = self.visible;
        let inside = |start: u32, len: u32, limit: u32| {
            len > 0 && start.checked_add(len).is_some_and(|end| end <= limit)
        };
        if !inside(v.x, v.width, self.width) || !inside(v.y, v.height, self.height) {
            return Err(ImportError::Visible(v));
        }
        Ok(())
    }

    /// The `eglCreateImage(EGL_LINUX_DMA_BUF_EXT)` attributes, `EGL_NONE`
    /// last; the modifier rides on each plane when `with_modifier` and the
    /// producer gave one. Call after [`DmabufFrame::validate`].
    pub fn attributes(&self, with_modifier: bool) -> Vec<usize> {
        let mut attrs = vec![
            EGL_WIDTH,
            self.width as usize,
            EGL_HEIGHT,
            self.height as usize,
            LINUX_DRM_FOURCC_EXT,
            self.fourcc as usize,
        ];
        let modifier = with_modifier && self.modifier != MOD_INVALID;
        for (i, plane) in self.planes.iter().take(MAX_PLANES).enumerate() {
            // An fd is non-negative, so the cast keeps its value.
            attrs.extend_from_slice(&[
                PLANE_FD[i],
                plane.fd.as_raw_fd() as usize,
                PLANE_OFFSET[i],
                plane.offset as usize,
                PLANE_PITCH[i],
                plane.stride as usize,
            ]);
            if modifier {
                attrs.extend_from_slice(&[
                    PLANE_MOD_LO[i],
                    (self.modifier & 0xffff_ffff) as usize,
                    PLANE_MOD_HI[i],
                    (self.modifier >> 32) as usize,
                ]);
            }
        }
        attrs.push(EGL_NONE);
        attrs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::AsFd;

    fn frame<'a>(fd: BorrowedFd<'a>, planes: usize) -> DmabufFrame<'a> {
        DmabufFrame {
            width: 64,
            height: 32,
            fourcc: fourcc::ARGB8888,
            modifier: 0x0200_0000_0008_2305,
            planes: vec![
                DmabufPlane {
                    fd,
                    offset: 0,
                    stride: 256,
                };
                planes
            ],
            visible: Crop {
                x: 0,
                y: 0,
                width: 64,
                height: 32,
            },
        }
    }

    fn null() -> std::fs::File {
        std::fs::File::open("/dev/null").expect("/dev/null opens")
    }

    #[test]
    fn rejects_more_than_four_planes() {
        let file = null();
        assert_eq!(
            frame(file.as_fd(), 5).validate(),
            Err(ImportError::Planes(5))
        );
        assert_eq!(
            frame(file.as_fd(), 0).validate(),
            Err(ImportError::Planes(0))
        );
        assert_eq!(frame(file.as_fd(), 4).validate(), Ok(()));
    }

    #[test]
    fn rejects_zero_size() {
        let file = null();
        let mut f = frame(file.as_fd(), 1);
        f.width = 0;
        assert_eq!(f.validate(), Err(ImportError::Size(0, 32)));
        f.width = MAX_SIDE + 1;
        assert_eq!(f.validate(), Err(ImportError::Size(MAX_SIDE + 1, 32)));
    }

    #[test]
    fn rejects_an_unknown_format() {
        let file = null();
        let mut f = frame(file.as_fd(), 1);
        f.fourcc = u32::from_le_bytes(*b"NV12");
        assert!(matches!(f.validate(), Err(ImportError::Format(_))));
    }

    #[test]
    fn rejects_a_visible_rect_past_the_frame() {
        let file = null();
        let mut f = frame(file.as_fd(), 1);
        f.visible.x = 1;
        assert!(matches!(f.validate(), Err(ImportError::Visible(_))));
        f.visible = Crop {
            x: u32::MAX,
            y: 0,
            width: 2,
            height: 1,
        };
        assert!(matches!(f.validate(), Err(ImportError::Visible(_))));
    }

    #[test]
    fn modifier_rides_on_each_plane_only_when_asked() {
        let file = null();
        let f = frame(file.as_fd(), 2);
        let with = f.attributes(true);
        let without = f.attributes(false);
        assert_eq!(with.last(), Some(&EGL_NONE));
        assert_eq!(with.len(), 6 + 2 * 10 + 1);
        assert_eq!(without.len(), 6 + 2 * 6 + 1);
        let mut invalid = f.clone();
        invalid.modifier = MOD_INVALID;
        assert_eq!(invalid.attributes(true).len(), without.len());
    }
}
