//! Bounded decode and scale of one untrusted image file: the wallpaper's
//! decoder (CEL-2-E plan, decision 5), shared since unit IMG of the Cuprita
//! plan with the Rust applications, whose thumbnails come from the same
//! bounds. The shell lays a wallpaper with [`decode_placed`]; an application
//! shows a picture of a folder with [`decode_thumbnail_file`] or, in a
//! grid of one aspect, [`decode_cover_file`], a picture at screen size with
//! [`decode_fitted_file`], an editor's picture at its own size with
//! [`decode_full_file`], and a clipboard image with [`decode_png_thumbnail`].
//!
//! The wallpaper decodes PNG, JPEG and WebP. The three application entry
//! points also decode, in process, the first frame of GIF, BMP, ICO and TIFF
//! (`image` features audited at one pin), and HEIC, HEIF, AVIF and JXL
//! through one bounded `ffmpeg` child ([`external`]).
//!
//! Adapted, not copied, from the halted Qt shell's image validation:
//! `celestina-qt/src/provider_adapter/wallpaper.rs` (`read_validated_source`,
//! `validate_image`, `validate_reader`, `Fingerprint`) at commit
//! `c7fb0b5d8a48ace14d3f7e1184aa4f780d90f413`. Kept: the dimension limits,
//! the `O_NONBLOCK` open followed by `fstat` (a FIFO named like an image
//! cannot block the worker), the size/mtime fingerprint that detects a file
//! changing under the decoder. Changed: the file cap is 128 MiB (was
//! 256 MiB); the stream is decoded from the open descriptor; the error is
//! typed instead of a `String`; the wallpaper does not accept AVIF; the decode is budgeted
//! by memory, not only by dimensions; and the result is scaled here to the
//! output's device size, with EXIF orientation applied while sampling.
//!
//! # Bounds, in the order they are checked
//!
//! The file is hostile input. Every bound is checked before the work it
//! bounds:
//!
//! 1. the target buffer: each side at most [`MAX_TARGET_DIMENSION`] and the
//!    area at most [`MAX_TARGET_PIXELS`] (an 8K output), so the returned
//!    buffer is at most 126.6 MiB;
//! 2. the extension, before any IO;
//! 3. `stat` on the path (a device, FIFO, socket or directory is refused
//!    before it is opened), then an `O_NONBLOCK | O_NOCTTY` open and `fstat`
//!    on the descriptor: a non-empty regular file of at most
//!    [`MAX_FILE_BYTES`];
//! 4. every read goes through a cap at the size `fstat` reported, so a file
//!    that grows after the check is never read past it (the fingerprint then
//!    reports the change);
//! 5. the header: each side at most [`MAX_IMAGE_DIMENSION`], the area at most
//!    [`MAX_SOURCE_PIXELS`], one frame only (animated PNG and WebP are
//!    refused), an 8- or 16-bit colour type, and no lossless WebP coding (see
//!    below);
//! 6. the memory the decoder will need, predicted per format from the header
//!    and the file size, must fit [`MAX_DECODE_BYTES`], and the decoded image
//!    itself [`MAX_DECODED_BYTES`] — both before a pixel is decoded;
//! 7. a panic inside a decoder is caught and becomes
//!    [`DecodeError::Panicked`], so the worker survives it.
//!
//! # Peak memory
//!
//! `N` is the source area in pixels, `F` the file size, `D` the decoded image
//! (`N` × bytes per pixel), `O` the output buffer (≤ 126.6 MiB). The decoders
//! of `image` 0.25.6 need, beyond `D`:
//!
//! | Format | Decoder memory beyond `D` |
//! |---|---|
//! | PNG | ancillary chunks, a decompressed `iCCP` included, bounded by [`PNG_METADATA_BYTES`]; rows and the inflate window < 1 MiB |
//! | JPEG | the whole file (`F`) plus its ICC segments (≤ `F`), plus the coefficient store `2 B × Σ 64·hᵢ·vᵢ·mcuₓ·mcu_y` when the image is progressive or its first scan does not hold every component (≈ 3 N for 4:2:0, 6 N for 4:4:4, 8 N for four components) |
//! | WebP (lossy) | the Y/U/V planes (1.5 N, rounded to macroblocks), the partitions read twice (2 F), and an uncompressed alpha plane (N) |
//!
//! Each prediction plus [`DECODER_SLACK`] (per-row scratch) must fit
//! [`MAX_DECODE_BYTES`] = 320 MiB. After the decode the decoder's memory is
//! gone and the scaler holds `D + O` plus two rows and the filter weights
//! (< 2 MiB). So the documented worst case for any accepted file is
//! **≈ 322 MiB**: `max(320 MiB, D + O) + 2 MiB`, with `D + O` at most
//! 152.6 + 126.6 = 279.2 MiB.
//!
//! What that means at the area budget (40 MP, e.g. 8192 × 4882):
//!
//! - PNG, 8-bit RGBA: `D` = 152.6 MiB; peak ≈ 281 MiB (scaling into an 8K
//!   buffer). 16-bit PNG is accepted while `D` ≤ [`MAX_DECODED_BYTES`]
//!   (20 MP RGBA, 26.6 MP RGB), with the same peak.
//! - JPEG, baseline: `D` = 114.4 MiB (RGB) + 2 F; accepted for files up to
//!   ≈ 95 MiB. Progressive 4:2:0 adds 114.4 MiB (files up to ≈ 37 MiB);
//!   progressive 4:4:4 adds 228.9 MiB, so it is refused at 40 MP and accepted
//!   up to ≈ 33 MP for a 10 MiB file.
//! - WebP, lossy: `D` + 57.4 MiB + 2 F (+ 38.1 MiB with an uncompressed alpha
//!   plane); peak ≤ 320 MiB by the check.
//!
//! **Lossless WebP is refused.** The lossless decoder of `image-webp` 0.2.4
//! builds up to 65 536 Huffman groups of five tables each from a few bytes
//! apiece, whatever the image size: a ~3 MB file can make it allocate more
//! than 1 GiB, and no area or file budget bounds that. This covers `VP8L`
//! images and the losslessly compressed alpha (`ALPH`) most encoders write
//! for translucent lossy WebP.
//!
//! The caller runs this on the wallpaper worker, one file at a time. The
//! budget bounds memory, not time: a progressive JPEG with very many scans
//! still decodes slowly.

pub mod external;

use std::any::Any;
use std::fs::{File, Metadata};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use image::codecs::bmp::BmpDecoder;
use image::codecs::gif::GifDecoder;
use image::codecs::ico::IcoDecoder;
use image::codecs::jpeg::JpegDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::tiff::TiffDecoder;
use image::codecs::webp::WebPDecoder;
use image::error::{DecodingError, ImageFormatHint};
use image::metadata::Orientation;
use image::{ColorType, ImageDecoder, ImageError, ImageFormat, Limits};
use rustix::fs::OFlags;

/// The widest and tallest source image accepted, in pixels.
pub const MAX_IMAGE_DIMENSION: u32 = 8_192;
/// The largest source area accepted, in pixels (40 MP).
pub const MAX_SOURCE_PIXELS: u64 = 40_000_000;
/// The largest decoded image, in bytes: 40 MP of 8-bit RGBA.
pub const MAX_DECODED_BYTES: u64 = 4 * MAX_SOURCE_PIXELS;
/// The most the decode of one file may need, predicted from its header and
/// size before any pixel is decoded (the decoded image included).
pub const MAX_DECODE_BYTES: u64 = 320 * 1024 * 1024;
/// The widest and tallest source a wallpaper or a picture grid's tile accepts
/// ([`decode_placed`], [`decode_tile_file`]).
pub const TILE_MAX_IMAGE_DIMENSION: u32 = 12_288;
/// The largest source area a wallpaper or tile accepts, in pixels (48 MP).
pub const TILE_MAX_SOURCE_PIXELS: u64 = 48_000_000;
/// The largest decoded image a wallpaper or tile accepts, in bytes: 48 MP of 8-bit RGBA.
pub const TILE_MAX_DECODED_BYTES: u64 = 4 * TILE_MAX_SOURCE_PIXELS;
/// The most the decode of one wallpaper or tile may need (384 MiB). `image` 0.25.6's JPEG
/// decoder has no reduced-size mode, so the whole picture is decoded and then
/// scaled: the bound is the wallpaper's plus 64 MiB, for a 6016 x 6016
/// progressive 4:4:4 JPEG (349 MB) and the like.
pub const TILE_MAX_DECODE_BYTES: u64 = 384 * 1024 * 1024;
/// The most a PNG's ancillary chunks (a decompressed `iCCP` profile
/// included) may take; an `iCCP` bomb fails here.
pub const PNG_METADATA_BYTES: u64 = 16 * 1024 * 1024;
/// Per-row decoder scratch counted in every prediction.
pub const DECODER_SLACK: u64 = 16 * 1024 * 1024;
/// The largest file [`decode_icon_file`] reads.
pub const ICON_MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
/// The largest wallpaper file accepted, in bytes.
pub const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
/// The largest source area [`decode_png_thumbnail`] accepts: 16 MP (a 4K
/// screenshot is 8.3 MP). A clipboard image is a selection any client may
/// offer, and its thumbnail is 64 pixels a side; it does not get the
/// wallpaper's budget.
pub const THUMBNAIL_MAX_SOURCE_PIXELS: u64 = 16 * 1024 * 1024;
/// The largest decoded image [`decode_png_thumbnail`] accepts: 64 MiB, 16 MP
/// of 8-bit RGBA (a 16-bit image gets half the area).
pub const THUMBNAIL_MAX_DECODED_BYTES: u64 = 64 * 1024 * 1024;
/// The most the decode of one clipboard image may need: the decoded image,
/// the PNG's ancillary chunks and the decoder's scratch.
pub const THUMBNAIL_MAX_DECODE_BYTES: u64 =
    THUMBNAIL_MAX_DECODED_BYTES + PNG_METADATA_BYTES + DECODER_SLACK;
/// The largest side of a thumbnail or tile buffer, in pixels: what a window
/// can upload as a picture.
pub const TILE_MAX_SIDE: u32 = 2_048;
/// The largest output buffer side, in device pixels.
pub const MAX_TARGET_DIMENSION: u32 = 8_192;
/// The largest output buffer area, in device pixels: an 8K output
/// (7680×4320), so the buffer is at most 126.6 MiB.
pub const MAX_TARGET_PIXELS: u64 = 7_680 * 4_320;
/// The file extensions accepted, compared without case. The content must
/// also be one of these formats; a PNG named `.jpg` is accepted, because
/// every accepted decoder is equally bounded.
pub const EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
/// The file extensions the application entry points ([`decode_thumbnail_file`],
/// [`decode_cover_file`], [`decode_fitted_file`]) accept, compared without
/// case: [`EXTENSIONS`], GIF, BMP, ICO and TIFF in process, and
/// [`external::EXTENSIONS`] through the `ffmpeg` child.
pub const STILL_EXTENSIONS: [&str; 13] = [
    "png", "jpg", "jpeg", "webp", "gif", "bmp", "ico", "tif", "tiff", "heic", "heif", "avif", "jxl",
];
/// The in-process share of [`STILL_EXTENSIONS`].
const IN_PROCESS_STILL_EXTENSIONS: [&str; 9] = [
    "png", "jpg", "jpeg", "webp", "gif", "bmp", "ico", "tif", "tiff",
];
/// The largest PNG an `.ico` entry may hold, in bytes: an icon is at most
/// 256 pixels a side.
const MAX_ICO_PNG_BYTES: u64 = 4 * 1024 * 1024;
/// The colour, opaque, of the bars a [`Placement`] smaller than the buffer
/// leaves around the image, and of the backdrop translucent pixels are composited
/// over: black, so a letterboxed wallpaper reads as the compositor's own
/// empty background.
pub const BAR_RGB: [u8; 3] = [0, 0, 0];

/// JPEG segments read before the frame header is given up on.
const MAX_JPEG_SEGMENTS: usize = 4_096;
/// RIFF chunks of a WebP file inspected before decoding.
const MAX_WEBP_CHUNKS: usize = 64;
/// The longest panic message carried in [`DecodeError::Panicked`].
const MAX_PANIC_CHARS: usize = 256;

/// Where the oriented image lands in the output buffer, in device pixels;
/// anything outside it is the bar colour ([`BAR_RGB`]). The shell computes it
/// from the wallpaper's mode; a thumbnail uses [`Placement::whole`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Placement {
    /// The whole `target_px` buffer: the image is stretched over it.
    #[must_use]
    pub fn whole(target_px: (u32, u32)) -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: target_px.0 as f32,
            h: target_px.1 as f32,
        }
    }

    /// The image scaled to cover the whole `target_px` buffer, centred: the
    /// longer overflow is cropped equally on both sides (the `cover` of CSS).
    #[must_use]
    pub fn cover(image_px: (u32, u32), target_px: (u32, u32)) -> Self {
        let (iw, ih) = (image_px.0.max(1) as f32, image_px.1.max(1) as f32);
        let (tw, th) = (target_px.0 as f32, target_px.1 as f32);
        let scale = (tw / iw).max(th / ih);
        let (w, h) = (iw * scale, ih * scale);
        Self {
            x: (tw - w) / 2.0,
            y: (th - h) / 2.0,
            w,
            h,
        }
    }
}

/// A decoded image: opaque RGBA8, row-major, exactly `width × height`
/// (the requested target, or the fitted size of a thumbnail), ready to
/// upload as one texture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    /// `width * height * 4` bytes; every alpha byte is 255.
    pub rgba: Vec<u8>,
    /// The buffer width in device pixels.
    pub width: u32,
    /// The buffer height in device pixels.
    pub height: u32,
    /// The source's size after its EXIF orientation was applied.
    pub source_px: (u32, u32),
}

/// Why a wallpaper file could not be decoded.
#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    /// The requested buffer is empty or larger than [`MAX_TARGET_DIMENSION`]
    /// or [`MAX_TARGET_PIXELS`].
    #[error("invalid target size {width}x{height}")]
    InvalidTarget { width: u32, height: u32 },
    /// The file name's extension is not one of [`EXTENSIONS`].
    #[error("unsupported file extension: {}", path.display())]
    UnsupportedExtension { path: PathBuf },
    /// The file could not be inspected or opened.
    #[error("cannot open {}", path.display())]
    Open {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// The open file could not be inspected or read.
    #[error("cannot read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// The path is a directory, FIFO, socket or device.
    #[error("not a regular file: {}", path.display())]
    NotRegularFile { path: PathBuf },
    /// The file is empty.
    #[error("empty file: {}", path.display())]
    Empty { path: PathBuf },
    /// The file is larger than [`MAX_FILE_BYTES`].
    #[error("file of {bytes} bytes exceeds {MAX_FILE_BYTES}: {}", path.display())]
    TooLarge { path: PathBuf, bytes: u64 },
    /// The content is not PNG, JPEG or WebP.
    #[error("unsupported image format{}: {}", format.map(|f| format!(" {f:?}")).unwrap_or_default(), path.display())]
    UnsupportedFormat {
        path: PathBuf,
        format: Option<ImageFormat>,
    },
    /// The header declares an empty side or one beyond
    /// [`MAX_IMAGE_DIMENSION`].
    #[error("image {width}x{height} exceeds {MAX_IMAGE_DIMENSION} pixels a side: {}", path.display())]
    Dimensions {
        path: PathBuf,
        width: u32,
        height: u32,
    },
    /// The header declares more than the decode's area bound
    /// ([`MAX_SOURCE_PIXELS`] for a wallpaper, [`THUMBNAIL_MAX_SOURCE_PIXELS`]
    /// for a clipboard thumbnail).
    #[error("image {width}x{height} exceeds {limit} pixels: {}", path.display())]
    TooManyPixels {
        path: PathBuf,
        width: u32,
        height: u32,
        limit: u64,
    },
    /// Decoding would need more than the decode's budget
    /// ([`MAX_DECODE_BYTES`] for a wallpaper, [`THUMBNAIL_MAX_DECODE_BYTES`]
    /// for a clipboard thumbnail), or the decoded image more than its bound
    /// (a 16-bit image of a large area, a progressive JPEG with
    /// full-resolution chroma, ...).
    #[error("decoding needs about {needed} bytes, over the {budget}-byte budget: {}", path.display())]
    OverBudget {
        path: PathBuf,
        needed: u64,
        budget: u64,
    },
    /// The decoder produces a colour type this shell does not scale.
    #[error("unsupported colour type {color:?}: {}", path.display())]
    UnsupportedColor { path: PathBuf, color: ColorType },
    /// The `ffmpeg` child ran past its time budget and was killed.
    #[error("the decoder child ran over {after:?}: {}", path.display())]
    TimedOut { path: PathBuf, after: Duration },
    /// The decode was cancelled and its child killed.
    #[error("decode cancelled: {}", path.display())]
    Cancelled { path: PathBuf },
    /// The `ffmpeg` child failed, or wrote something other than the picture
    /// asked for.
    #[error("the decoder child failed on {}: {detail}", path.display())]
    Child { path: PathBuf, detail: String },
    /// The file holds more than one frame (an animated PNG or WebP).
    #[error("animated images are not wallpapers: {}", path.display())]
    MultiFrame { path: PathBuf },
    /// A coding whose decoder cannot be bounded (lossless WebP).
    #[error("unsupported {feature}: {}", path.display())]
    Unsupported {
        path: PathBuf,
        feature: &'static str,
    },
    /// The decoder refused a limit (dimensions or allocation) itself.
    #[error("image exceeds the decode limits: {}", path.display())]
    Limits {
        path: PathBuf,
        #[source]
        source: ImageError,
    },
    /// The content is malformed or truncated.
    #[error("cannot decode {}", path.display())]
    Decode {
        path: PathBuf,
        #[source]
        source: ImageError,
    },
    /// The file's size or modification time changed while it was decoded.
    #[error("file changed while being decoded: {}", path.display())]
    Changed { path: PathBuf },
    /// A decoder panicked on this file; the worker carries on.
    #[error("the decoder panicked on {}: {message}", path.display())]
    Panicked { path: PathBuf, message: String },
}

/// Decodes the image at `path` (symlinks are followed once) and lays it where
/// `place` puts it (given the image's size after its EXIF orientation) into an
/// opaque RGBA buffer of exactly `target_px` (width, height) device pixels.
/// Downscaling uses Lanczos3, upscaling Catmull-Rom.
///
/// # Errors
///
/// A [`DecodeError`] naming the first bound or check the file failed; no
/// hostile file blocks, none is decoded past its header when the header is
/// out of bounds, and a decoder panic is returned as
/// [`DecodeError::Panicked`].
pub fn decode_placed(
    path: &Path,
    target_px: (u32, u32),
    place: impl FnOnce((u32, u32)) -> Placement,
) -> Result<Decoded, DecodeError> {
    guarded(path, || decode_unguarded(path, target_px, place))
}

/// Decodes the image at `path` into an opaque RGBA buffer of exactly
/// `target_px` that it covers, centred and cropped ([`Placement::cover`]):
/// the tile of a picture grid, whose aspect is the grid's and not the
/// picture's. The source is bounded as a wallpaper is ([`MAX_SOURCE_PIXELS`],
/// [`MAX_DECODE_BYTES`]): a phone photo is over 16 MP, and the grid shows it.
/// A caller that runs several at once should cap them (R5: four), since each
/// may peak at [`MAX_DECODE_BYTES`].
///
/// # Errors
///
/// As [`decode_placed`], and [`DecodeError::InvalidTarget`] for a side of zero
/// or over [`TILE_MAX_SIDE`].
pub fn decode_cover_file(path: &Path, target_px: (u32, u32)) -> Result<Decoded, DecodeError> {
    cover_with(path, target_px, Budget::WALLPAPER)
}

/// As [`decode_cover_file`] with the wider bounds of a tile
/// ([`TILE_MAX_IMAGE_DIMENSION`], [`TILE_MAX_SOURCE_PIXELS`],
/// [`TILE_MAX_DECODE_BYTES`]): a grid of wallpapers shows a picture the
/// wallpaper bounds refuse. The wallpaper's own bounds are unchanged. A caller
/// that runs several at once should cap them: each may peak at
/// [`TILE_MAX_DECODE_BYTES`].
///
/// # Errors
///
/// As [`decode_cover_file`].
pub fn decode_tile_file(path: &Path, target_px: (u32, u32)) -> Result<Decoded, DecodeError> {
    cover_with(path, target_px, Budget::TILE)
}

fn cover_with(path: &Path, target_px: (u32, u32), budget: Budget) -> Result<Decoded, DecodeError> {
    check_tile(target_px)?;
    guarded(path, || {
        if external::is_external(path) {
            return external::decode_cover(path, target_px, external::Budget::STILL);
        }
        let source = read_file(path, budget, Formats::Stills)?;
        let rect = Placement::cover(source.oriented_size(), target_px);
        let rgba = render(&source, rect, target_px).ok_or_else(|| DecodeError::OverBudget {
            path: path.to_owned(),
            needed: u64::from(target_px.0) * u64::from(target_px.1) * 4,
            budget: budget.total,
        })?;
        Ok(Decoded {
            rgba,
            width: target_px.0,
            height: target_px.1,
            source_px: source.oriented_size(),
        })
    })
}

/// Refuses a tile buffer that is empty or has a side over [`TILE_MAX_SIDE`],
/// the most a window can upload.
fn check_tile((width, height): (u32, u32)) -> Result<(), DecodeError> {
    if width == 0 || height == 0 || width > TILE_MAX_SIDE || height > TILE_MAX_SIDE {
        return Err(DecodeError::InvalidTarget { width, height });
    }
    Ok(())
}

/// Decodes the image at `path` into an opaque RGBA thumbnail that fits a
/// square of `max_side` pixels, keeping the aspect ratio and never enlarging.
/// The bounds are the cover's ([`decode_cover_file`]), and the source is
/// scaled straight into the small buffer.
///
/// # Errors
///
/// As [`decode_cover_file`], with `max_side` in place of the buffer's sides.
pub fn decode_thumbnail_file(path: &Path, max_side: u32) -> Result<Decoded, DecodeError> {
    check_tile((max_side, max_side))?;
    guarded(path, || {
        if external::is_external(path) {
            return external::decode(path, (max_side, max_side), external::Budget::STILL);
        }
        let source = read_file(path, Budget::WALLPAPER, Formats::Stills)?;
        let (image_w, image_h) = source.oriented_size();
        let (width, height) = fit_within(image_w, image_h, max_side);
        let rgba = render(&source, Placement::whole((width, height)), (width, height)).ok_or_else(
            || DecodeError::OverBudget {
                path: path.to_owned(),
                needed: u64::from(width) * u64::from(height) * 4,
                budget: MAX_DECODE_BYTES,
            },
        )?;
        Ok(Decoded {
            rgba,
            width,
            height,
            source_px: (image_w, image_h),
        })
    })
}

/// Decodes the image at `path` into an opaque RGBA buffer that fits
/// `max_px` (width, height), keeping the aspect ratio and never enlarging:
/// the picture of a viewer, decoded once at screen size. Each side is at
/// most [`MAX_TARGET_DIMENSION`] and the area at most [`MAX_TARGET_PIXELS`].
/// The source is bounded as a wallpaper is ([`MAX_SOURCE_PIXELS`],
/// [`MAX_DECODE_BYTES`]); an `ffmpeg` child scales a HEIC, AVIF or JXL itself,
/// and its result reports the delivered size as `source_px` (see
/// [`measure_still_file`] for the true size).
///
/// # Errors
///
/// As [`decode_placed`], and [`DecodeError::InvalidTarget`] for an empty or
/// over-large `max_px`.
pub fn decode_fitted_file(path: &Path, max_px: (u32, u32)) -> Result<Decoded, DecodeError> {
    let (max_w, max_h) = max_px;
    if max_w == 0
        || max_h == 0
        || max_w > MAX_TARGET_DIMENSION
        || max_h > MAX_TARGET_DIMENSION
        || u64::from(max_w) * u64::from(max_h) > MAX_TARGET_PIXELS
    {
        return Err(DecodeError::InvalidTarget {
            width: max_w,
            height: max_h,
        });
    }
    guarded(path, || {
        if external::is_external(path) {
            return external::decode(path, max_px, external::Budget::STILL);
        }
        let source = read_file(path, Budget::WALLPAPER, Formats::Stills)?;
        let (image_w, image_h) = source.oriented_size();
        let (width, height) = fit_box(image_w, image_h, max_w, max_h);
        let rgba = render(&source, Placement::whole((width, height)), (width, height)).ok_or_else(
            || DecodeError::OverBudget {
                path: path.to_owned(),
                needed: u64::from(width) * u64::from(height) * 4,
                budget: MAX_DECODE_BYTES,
            },
        )?;
        Ok(Decoded {
            rgba,
            width,
            height,
            source_px: (image_w, image_h),
        })
    })
}

/// Decodes the image at `path` at its own size, oriented, into an opaque RGBA
/// buffer: what an editor redraws. The source is bounded as a wallpaper is
/// ([`MAX_SOURCE_PIXELS`], [`MAX_DECODE_BYTES`]), not by the output-buffer
/// bounds of [`decode_fitted_file`]: the buffer may hold up to
/// [`MAX_DECODED_BYTES`]. `source_px` is `(width, height)` and the true size of
/// the file, a HEIC, AVIF or JXL one included.
///
/// # Errors
///
/// As [`decode_placed`], and [`DecodeError::Dimensions`] for a HEIC, AVIF or
/// JXL still with a side over [`MAX_IMAGE_DIMENSION`].
pub fn decode_full_file(path: &Path) -> Result<Decoded, DecodeError> {
    guarded(path, || {
        if external::is_external(path) {
            let picture = external::decode_whole(path, external::Budget::WHOLE)?;
            if picture.width > MAX_IMAGE_DIMENSION || picture.height > MAX_IMAGE_DIMENSION {
                return Err(DecodeError::Dimensions {
                    path: path.to_owned(),
                    width: picture.width,
                    height: picture.height,
                });
            }
            return Ok(picture);
        }
        let source = read_file(path, Budget::WALLPAPER, Formats::Stills)?;
        let (width, height) = source.oriented_size();
        let rgba = render(&source, Placement::whole((width, height)), (width, height)).ok_or_else(
            || DecodeError::OverBudget {
                path: path.to_owned(),
                needed: u64::from(width) * u64::from(height) * 4,
                budget: MAX_DECODE_BYTES,
            },
        )?;
        Ok(Decoded {
            rgba,
            width,
            height,
            source_px: (width, height),
        })
    })
}

/// The size of the still at `path` after its orientation, true for every
/// format ([`decode_fitted_file`] reports the delivered size for a HEIC,
/// AVIF or JXL, which an `ffmpeg` child scales).
///
/// # Errors
///
/// As [`decode_full_file`].
pub fn measure_still_file(path: &Path) -> Result<(u32, u32), DecodeError> {
    if external::is_external(path) {
        return decode_full_file(path).map(|picture| picture.source_px);
    }
    decode_fitted_file(path, (16, 16)).map(|picture| picture.source_px)
}

/// Runs one decode and turns a decoder panic into [`DecodeError::Panicked`].
fn guarded(
    path: &Path,
    work: impl FnOnce() -> Result<Decoded, DecodeError>,
) -> Result<Decoded, DecodeError> {
    panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|payload| {
        Err(DecodeError::Panicked {
            path: path.to_owned(),
            message: panic_message(payload.as_ref()),
        })
    })
}

/// Decodes the small picture another program names: the header is checked
/// against the thumbnail budget ([`THUMBNAIL_MAX_SOURCE_PIXELS`], far under a
/// wallpaper's) before a pixel is decoded, the file is at most
/// [`ICON_MAX_FILE_BYTES`], and no external child runs. A picture with an alpha
/// channel and no EXIF turn keeps its transparency at its own size; any other
/// is turned upright, scaled to fit `max_side` and opaque.
///
/// # Errors
///
/// [`DecodeError`]; an animated PNG or WebP is refused.
pub fn decode_icon_file(path: &Path, max_side: u32) -> Result<Icon, DecodeError> {
    check_tile((max_side, max_side))?;
    panic::catch_unwind(AssertUnwindSafe(|| icon_file_unguarded(path, max_side))).unwrap_or_else(
        |payload| {
            Err(DecodeError::Panicked {
                path: path.to_owned(),
                message: panic_message(payload.as_ref()),
            })
        },
    )
}

fn icon_file_unguarded(path: &Path, max_side: u32) -> Result<Icon, DecodeError> {
    let (_, fingerprint) = open_regular(path)?;
    if fingerprint.bytes > ICON_MAX_FILE_BYTES {
        return Err(DecodeError::TooLarge {
            path: path.to_owned(),
            bytes: fingerprint.bytes,
        });
    }
    let source = read_file(path, Budget::THUMBNAIL, Formats::Stills)?;
    icon_from(path, &source, max_side)
}

/// Decodes the PNG, JPEG or WebP in `bytes` (a picture embedded in a document
/// or a package) with the rules and bounds of [`decode_icon_file`].
///
/// # Errors
///
/// A [`DecodeError`] naming the first bound or check the bytes failed; lossless
/// WebP and animations are refused. The error carries no byte of the image.
pub fn decode_icon_bytes(bytes: &[u8], max_side: u32) -> Result<Icon, DecodeError> {
    check_tile((max_side, max_side))?;
    let path = Path::new(IN_MEMORY);
    panic::catch_unwind(AssertUnwindSafe(|| {
        if bytes.is_empty() {
            return Err(DecodeError::Empty {
                path: path.to_owned(),
            });
        }
        let source = read_source_from(
            path,
            io::Cursor::new(bytes),
            bytes.len() as u64,
            Formats::Any,
            Budget::THUMBNAIL,
        )?;
        icon_from(path, &source, max_side)
    }))
    .unwrap_or_else(|payload| {
        Err(DecodeError::Panicked {
            path: path.to_owned(),
            message: panic_message(payload.as_ref()),
        })
    })
}

fn icon_from(path: &Path, source: &Source, max_side: u32) -> Result<Icon, DecodeError> {
    if matches!(source.channels, 2 | 4) && source.orientation == Orientation::NoTransforms {
        return Ok(straight_rgba(source));
    }
    let (image_w, image_h) = source.oriented_size();
    let (width, height) = fit_within(image_w, image_h, max_side);
    let rgba =
        render(source, Placement::whole((width, height)), (width, height)).ok_or_else(|| {
            DecodeError::OverBudget {
                path: path.to_owned(),
                needed: u64::from(width) * u64::from(height) * 4,
                budget: THUMBNAIL_MAX_DECODE_BYTES,
            }
        })?;
    Ok(Icon {
        rgba,
        width,
        height,
    })
}

/// What an in-memory image is called in an error: it has no path.
const IN_MEMORY: &str = "<in-memory image>";

/// Decodes the PNG in `bytes` (the clipboard's `image/png`) into an opaque
/// RGBA thumbnail that fits a square of `max_side` pixels, keeping the aspect
/// ratio and never enlarging. Every bound of this module applies: the
/// header's dimensions, the memory budget checked before a pixel is decoded,
/// one frame only, a caught decoder panic; the area and memory bounds are the
/// tighter [`THUMBNAIL_MAX_SOURCE_PIXELS`], [`THUMBNAIL_MAX_DECODED_BYTES`]
/// and [`THUMBNAIL_MAX_DECODE_BYTES`]. Anything that is not a PNG is
/// refused.
///
/// # Errors
///
/// A [`DecodeError`] naming the first bound or check the bytes failed. The
/// error carries no byte of the image.
pub fn decode_png_thumbnail(bytes: &[u8], max_side: u32) -> Result<Decoded, DecodeError> {
    let path = Path::new(IN_MEMORY);
    guarded(path, || thumbnail_unguarded(path, bytes, max_side))
}

/// A small picture with its own transparency: straight (not premultiplied)
/// RGBA8, row-major, exactly `width × height`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    /// `width * height * 4` bytes.
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Decodes the PNG in `bytes` as an icon of at most `max_side` pixels a side,
/// keeping its alpha and never scaling it: what is drawn over a surface that
/// is not black, such as a phone app's icon. Every bound of the thumbnail
/// decode applies, and a PNG that declares a larger side, an EXIF
/// orientation or more than one frame is refused.
///
/// # Errors
///
/// A [`DecodeError`] naming the first bound or check the bytes failed. The
/// error carries no byte of the image.
pub fn decode_png_icon(bytes: &[u8], max_side: u32) -> Result<Icon, DecodeError> {
    let path = Path::new(IN_MEMORY);
    panic::catch_unwind(AssertUnwindSafe(|| icon_unguarded(path, bytes, max_side))).unwrap_or_else(
        |payload| {
            Err(DecodeError::Panicked {
                path: path.to_owned(),
                message: panic_message(payload.as_ref()),
            })
        },
    )
}

fn icon_unguarded(path: &Path, bytes: &[u8], max_side: u32) -> Result<Icon, DecodeError> {
    if max_side == 0 || max_side > MAX_TARGET_DIMENSION {
        return Err(DecodeError::InvalidTarget {
            width: max_side,
            height: max_side,
        });
    }
    if bytes.is_empty() {
        return Err(DecodeError::Empty {
            path: path.to_owned(),
        });
    }
    let source = read_source_from(
        path,
        io::Cursor::new(bytes),
        bytes.len() as u64,
        Formats::PngOnly,
        Budget::THUMBNAIL,
    )?;
    if source.width > max_side
        || source.height > max_side
        || source.orientation != Orientation::NoTransforms
    {
        return Err(DecodeError::Dimensions {
            path: path.to_owned(),
            width: source.width,
            height: source.height,
        });
    }
    let icon = straight_rgba(&source);
    if icon.rgba.len() != source.width as usize * source.height as usize * 4 {
        return Err(DecodeError::Dimensions {
            path: path.to_owned(),
            width: source.width,
            height: source.height,
        });
    }
    Ok(icon)
}

fn thumbnail_unguarded(path: &Path, bytes: &[u8], max_side: u32) -> Result<Decoded, DecodeError> {
    if max_side == 0 || max_side > MAX_TARGET_DIMENSION {
        return Err(DecodeError::InvalidTarget {
            width: max_side,
            height: max_side,
        });
    }
    let len = bytes.len() as u64;
    if len == 0 {
        return Err(DecodeError::Empty {
            path: path.to_owned(),
        });
    }
    if len > MAX_FILE_BYTES {
        return Err(DecodeError::TooLarge {
            path: path.to_owned(),
            bytes: len,
        });
    }
    let source = read_source_from(
        path,
        io::Cursor::new(bytes),
        len,
        Formats::PngOnly,
        Budget::THUMBNAIL,
    )?;
    let (image_w, image_h) = source.oriented_size();
    let (width, height) = fit_within(image_w, image_h, max_side);
    let rgba =
        render(&source, Placement::whole((width, height)), (width, height)).ok_or_else(|| {
            DecodeError::OverBudget {
                path: path.to_owned(),
                needed: u64::from(width) * u64::from(height) * 4,
                budget: THUMBNAIL_MAX_DECODE_BYTES,
            }
        })?;
    Ok(Decoded {
        rgba,
        width,
        height,
        source_px: (image_w, image_h),
    })
}

/// `source`'s samples as straight RGBA8, in its stored orientation.
fn straight_rgba(source: &Source) -> Icon {
    let (w, h) = (source.width as usize, source.height as usize);
    let step = source.channels * if source.wide { 2 } else { 1 };
    let mut rgba = Vec::with_capacity(w * h * 4);
    for pixel in source.pixels.chunks_exact(step).take(w * h) {
        // Wide samples are native-endian: the high byte is the 8-bit value.
        let sample = |k: usize| {
            if source.wide {
                u16::from_ne_bytes([pixel[2 * k], pixel[2 * k + 1]]).to_be_bytes()[0]
            } else {
                pixel[k]
            }
        };
        let (rgb, alpha) = match source.channels {
            1 => ([sample(0); 3], u8::MAX),
            2 => ([sample(0); 3], sample(1)),
            3 => ([sample(0), sample(1), sample(2)], u8::MAX),
            _ => ([sample(0), sample(1), sample(2)], sample(3)),
        };
        rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
    }
    Icon {
        rgba,
        width: source.width,
        height: source.height,
    }
}

/// `width` × `height` scaled down to fit a square of `max_side`, each side at
/// least one pixel; a smaller image keeps its size.
fn fit_within(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    fit_box(width, height, max_side, max_side)
}

/// `width` × `height` scaled down to fit `max_w` × `max_h`, each side at
/// least one pixel; a smaller image keeps its size.
fn fit_box(width: u32, height: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if width <= max_w && height <= max_h {
        return (width, height);
    }
    let scaled = |side: u32, num: u32, den: u32, cap: u32| {
        let value = (u64::from(side) * u64::from(num) + u64::from(den) / 2) / u64::from(den.max(1));
        u32::try_from(value).unwrap_or(cap).clamp(1, cap)
    };
    // The side that overflows its bound the most is the one that sets the scale.
    if u64::from(max_w) * u64::from(height) <= u64::from(max_h) * u64::from(width) {
        (max_w, scaled(height, max_w, width, max_h))
    } else {
        (scaled(width, max_h, height, max_w), max_h)
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    let text = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("unknown panic");
    text.chars().take(MAX_PANIC_CHARS).collect()
}

fn decode_unguarded(
    path: &Path,
    target_px: (u32, u32),
    place: impl FnOnce((u32, u32)) -> Placement,
) -> Result<Decoded, DecodeError> {
    let (target_w, target_h) = target_px;
    if target_w == 0
        || target_h == 0
        || target_w > MAX_TARGET_DIMENSION
        || target_h > MAX_TARGET_DIMENSION
        || u64::from(target_w) * u64::from(target_h) > MAX_TARGET_PIXELS
    {
        return Err(DecodeError::InvalidTarget {
            width: target_w,
            height: target_h,
        });
    }
    let source = read_file(path, Budget::TILE, Formats::Any)?;
    let rect = place(source.oriented_size());
    let rgba = render(&source, rect, target_px).ok_or_else(|| DecodeError::OverBudget {
        path: path.to_owned(),
        needed: u64::from(target_w) * u64::from(target_h) * 4,
        budget: Budget::TILE.total,
    })?;
    Ok(Decoded {
        rgba,
        width: target_w,
        height: target_h,
        source_px: source.oriented_size(),
    })
}

/// Reads and validates the file at `path`: the extension, the regular-file
/// check, every bound of the module, and the fingerprint before and after.
fn read_file(path: &Path, budget: Budget, formats: Formats) -> Result<Source, DecodeError> {
    let accepted = match formats {
        Formats::Stills => has_extension(path, &IN_PROCESS_STILL_EXTENSIONS),
        _ => has_accepted_extension(path),
    };
    if !accepted {
        return Err(DecodeError::UnsupportedExtension {
            path: path.to_owned(),
        });
    }
    let (file, expected) = open_regular(path)?;
    let source = read_source(path, &file, expected.bytes, formats, budget)?;
    let after = file.metadata().map_err(|source| DecodeError::Read {
        path: path.to_owned(),
        source,
    })?;
    if Fingerprint::from_metadata(&after) != expected {
        return Err(DecodeError::Changed {
            path: path.to_owned(),
        });
    }
    Ok(source)
}

fn has_accepted_extension(path: &Path) -> bool {
    has_extension(path, &EXTENSIONS)
}

fn has_extension(path: &Path, accepted: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| accepted.iter().any(|ok| ok.eq_ignore_ascii_case(ext)))
}

/// Refuses anything but a regular file by `stat` before opening it, opens it
/// without blocking and without taking a controlling terminal, and checks
/// again on the descriptor (the path may have been swapped in between) that
/// it is a non-empty regular file within [`MAX_FILE_BYTES`].
pub fn open_regular(path: &Path) -> Result<(File, Fingerprint), DecodeError> {
    let before = std::fs::metadata(path).map_err(|source| DecodeError::Open {
        path: path.to_owned(),
        source,
    })?;
    if !before.is_file() {
        return Err(DecodeError::NotRegularFile {
            path: path.to_owned(),
        });
    }
    let descriptor = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY,
        rustix::fs::Mode::empty(),
    )
    .map_err(|errno| DecodeError::Open {
        path: path.to_owned(),
        source: io::Error::from(errno),
    })?;
    let file = File::from(descriptor);
    let metadata = file.metadata().map_err(|source| DecodeError::Read {
        path: path.to_owned(),
        source,
    })?;
    if !metadata.is_file() {
        return Err(DecodeError::NotRegularFile {
            path: path.to_owned(),
        });
    }
    let fingerprint = Fingerprint::from_metadata(&metadata);
    if fingerprint.bytes == 0 {
        return Err(DecodeError::Empty {
            path: path.to_owned(),
        });
    }
    if fingerprint.bytes > MAX_FILE_BYTES {
        return Err(DecodeError::TooLarge {
            path: path.to_owned(),
            bytes: fingerprint.bytes,
        });
    }
    Ok((file, fingerprint))
}

/// A reader that ends at `end` bytes whatever the file does later: the
/// decoders need `Seek`, which `Read::take` does not offer.
struct Capped<R> {
    inner: R,
    position: u64,
    end: u64,
}

impl<R: Read> Read for Capped<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.end.saturating_sub(self.position);
        if left == 0 {
            return Ok(0);
        }
        let len = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));
        let read = self.inner.read(&mut buf[..len])?;
        self.position = self.position.saturating_add(read as u64);
        Ok(read)
    }
}

impl<R: Seek> Seek for Capped<R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let position = self.inner.seek(pos)?;
        self.position = position;
        Ok(position)
    }
}

type Reader<'f> = BufReader<Capped<&'f File>>;

/// A decoded source image in its stored orientation, with the EXIF
/// orientation still to apply.
struct Source {
    /// Row-major samples, native-endian for 16-bit types.
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    channels: usize,
    wide: bool,
    orientation: Orientation,
}

fn read_source(
    path: &Path,
    file: &File,
    file_bytes: u64,
    formats: Formats,
    budget: Budget,
) -> Result<Source, DecodeError> {
    let reader: Reader<'_> = BufReader::new(Capped {
        inner: file,
        position: 0,
        end: file_bytes,
    });
    read_source_from(path, reader, file_bytes, formats, budget)
}

/// The area and memory one decode may take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Budget {
    /// The widest and tallest source, in pixels.
    side: u32,
    /// The largest source area, in pixels.
    pixels: u64,
    /// The largest decoded image, in bytes.
    decoded: u64,
    /// The most the whole decode may need, in bytes.
    total: u64,
}

impl Budget {
    /// A wallpaper file.
    const WALLPAPER: Self = Self {
        side: MAX_IMAGE_DIMENSION,
        pixels: MAX_SOURCE_PIXELS,
        decoded: MAX_DECODED_BYTES,
        total: MAX_DECODE_BYTES,
    };
    /// A clipboard image, which any client may offer. Its peak is
    /// [`THUMBNAIL_MAX_DECODE_BYTES`] (96 MiB).
    const THUMBNAIL: Self = Self {
        side: MAX_IMAGE_DIMENSION,
        pixels: THUMBNAIL_MAX_SOURCE_PIXELS,
        decoded: THUMBNAIL_MAX_DECODED_BYTES,
        total: THUMBNAIL_MAX_DECODE_BYTES,
    };
    /// A tile of a picture grid ([`decode_tile_file`]) and the shell's wallpaper
    /// ([`decode_placed`]): both show a picture reduced to a screen or a tile,
    /// whatever its size.
    const TILE: Self = Self {
        side: TILE_MAX_IMAGE_DIMENSION,
        pixels: TILE_MAX_SOURCE_PIXELS,
        decoded: TILE_MAX_DECODED_BYTES,
        total: TILE_MAX_DECODE_BYTES,
    };
}

/// Which formats [`read_source_from`] accepts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Formats {
    /// PNG, JPEG and WebP: a wallpaper file.
    Any,
    /// PNG only: the clipboard's `image/png`.
    PngOnly,
    /// [`Formats::Any`] and GIF, BMP, ICO and TIFF: what an application shows.
    Stills,
}

/// Reads the image `reader` holds, `file_bytes` long, through every bound of
/// the module; `path` only names it in errors.
fn read_source_from<R: BufRead + Seek>(
    path: &Path,
    mut reader: R,
    file_bytes: u64,
    formats: Formats,
    budget: Budget,
) -> Result<Source, DecodeError> {
    let read_error = |source: io::Error| DecodeError::Read {
        path: path.to_owned(),
        source,
    };
    let mut head = [0u8; 32];
    let mut filled = 0;
    while filled < head.len() {
        match reader.read(&mut head[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(read_error(error)),
        }
    }
    reader.rewind().map_err(read_error)?;
    let format = image::guess_format(&head[..filled]).ok();
    let decode_error = |source: ImageError| image_error(path, source);
    match format {
        Some(format) if formats == Formats::PngOnly && format != ImageFormat::Png => {
            Err(DecodeError::UnsupportedFormat {
                path: path.to_owned(),
                format: Some(format),
            })
        }
        Some(ImageFormat::Png) => {
            let mut limits = dimension_limits(budget);
            limits.max_alloc = Some(PNG_METADATA_BYTES);
            let decoder = PngDecoder::with_limits(reader, limits).map_err(decode_error)?;
            if decoder.is_apng().map_err(decode_error)? {
                return Err(DecodeError::MultiFrame {
                    path: path.to_owned(),
                });
            }
            read_pixels(path, decoder, PNG_METADATA_BYTES, budget)
        }
        Some(ImageFormat::Jpeg) => {
            let frame = jpeg_frame(path, &mut reader)?;
            check_dimensions(path, frame.width, frame.height, budget)?;
            reader.rewind().map_err(read_error)?;
            let mut decoder = JpegDecoder::new(reader).map_err(decode_error)?;
            decoder
                .set_limits(dimension_limits(budget))
                .map_err(decode_error)?;
            read_pixels(
                path,
                decoder,
                file_bytes
                    .saturating_mul(2)
                    .saturating_add(frame.coefficient_bytes),
                budget,
            )
        }
        Some(ImageFormat::WebP) => {
            let header = webp_header(path, &mut reader)?;
            if header.animated {
                return Err(DecodeError::MultiFrame {
                    path: path.to_owned(),
                });
            }
            if header.lossless {
                return Err(DecodeError::Unsupported {
                    path: path.to_owned(),
                    feature: "lossless WebP coding",
                });
            }
            check_dimensions(path, header.width, header.height, budget)?;
            reader.rewind().map_err(read_error)?;
            let mut decoder = WebPDecoder::new(reader).map_err(decode_error)?;
            if decoder.has_animation() {
                return Err(DecodeError::MultiFrame {
                    path: path.to_owned(),
                });
            }
            decoder
                .set_limits(dimension_limits(budget))
                .map_err(decode_error)?;
            let (width, height) = decoder.dimensions();
            let planes = u64::from(width.div_ceil(16) * 16) * u64::from(height.div_ceil(16) * 16);
            let alpha = if header.alpha {
                u64::from(width) * u64::from(height)
            } else {
                0
            };
            let extra = planes
                .saturating_mul(3)
                .div_ceil(2)
                .saturating_add(file_bytes.saturating_mul(2))
                .saturating_add(alpha);
            read_pixels(path, decoder, extra, budget)
        }
        Some(ImageFormat::Gif) if formats == Formats::Stills => {
            let mut decoder = GifDecoder::new(reader).map_err(decode_error)?;
            let (width, height) = decoder.dimensions();
            check_dimensions(path, width, height, budget)?;
            // The decoder allocates a frame that does not fill the screen
            // apart from the image itself; that frame is capped at the image.
            let image = decoder.total_bytes();
            decoder
                .set_limits(still_limits(budget, image))
                .map_err(decode_error)?;
            read_pixels(path, decoder, image, budget)
        }
        Some(ImageFormat::Bmp) if formats == Formats::Stills => {
            let decoder = BmpDecoder::new(reader).map_err(decode_error)?;
            let (width, height) = decoder.dimensions();
            check_dimensions(path, width, height, budget)?;
            let image = decoder.total_bytes();
            read_pixels(path, decoder, image, budget)
        }
        Some(ImageFormat::Ico) if formats == Formats::Stills => {
            if let Some(png) = ico_png_entry(path, &mut reader, file_bytes)? {
                return read_source_from(
                    path,
                    io::Cursor::new(png.as_slice()),
                    png.len() as u64,
                    Formats::PngOnly,
                    budget,
                );
            }
            reader.rewind().map_err(read_error)?;
            let decoder = IcoDecoder::new(reader).map_err(decode_error)?;
            let (width, height) = decoder.dimensions();
            check_dimensions(path, width, height, budget)?;
            let image = decoder.total_bytes();
            read_pixels(path, decoder, image, budget)
        }
        Some(ImageFormat::Tiff) if formats == Formats::Stills => {
            let mut decoder = TiffDecoder::new(reader).map_err(decode_error)?;
            let (width, height) = decoder.dimensions();
            check_dimensions(path, width, height, budget)?;
            // The decoder holds the decoded image and an intermediate buffer,
            // each at most the image's size, besides the one handed to it.
            let image = decoder.total_bytes();
            decoder
                .set_limits(still_limits(budget, image.saturating_mul(2)))
                .map_err(decode_error)?;
            read_pixels(path, decoder, image.saturating_mul(2), budget)
        }
        format => Err(DecodeError::UnsupportedFormat {
            path: path.to_owned(),
            format,
        }),
    }
}

/// [`dimension_limits`] with the decoder's own allocations capped at `alloc`.
fn still_limits(budget: Budget, alloc: u64) -> Limits {
    let mut limits = dimension_limits(budget);
    limits.max_alloc = Some(alloc);
    limits
}

/// The PNG an `.ico` holds in the entry the `image` decoder would pick (the
/// deepest, then the largest, the later of equals losing), if that entry is
/// PNG-coded: it is decoded here, under the PNG bounds, instead of by the
/// icon decoder, which hands it to the PNG decoder unbounded. `None` for a
/// bitmap entry, which the icon decoder reads (at most 256 pixels a side).
fn ico_png_entry<R: BufRead + Seek>(
    path: &Path,
    reader: &mut R,
    file_bytes: u64,
) -> Result<Option<Vec<u8>>, DecodeError> {
    let bad = |what| malformed(path, ImageFormat::Ico, what);
    let io_bad = |error: io::Error| match error.kind() {
        io::ErrorKind::UnexpectedEof => bad("truncated ICO"),
        _ => DecodeError::Read {
            path: path.to_owned(),
            source: error,
        },
    };
    reader.rewind().map_err(io_bad)?;
    let mut header = [0u8; 6];
    reader.read_exact(&mut header).map_err(io_bad)?;
    let count = usize::from(u16::from_le_bytes([header[4], header[5]]));
    if count == 0 {
        return Err(bad("ICO without entries"));
    }
    let mut table = vec![0u8; count * 16];
    reader.read_exact(&mut table).map_err(io_bad)?;
    let score = |entry: &[u8]| {
        let side = |byte: u8| if byte == 0 { 256 } else { u32::from(byte) };
        (
            u16::from_le_bytes([entry[6], entry[7]]),
            side(entry[0]) * side(entry[1]),
        )
    };
    let mut entries = table.chunks_exact(16);
    let mut best = entries
        .next_back()
        .ok_or_else(|| bad("ICO without entries"))?;
    for entry in entries {
        if score(entry) > score(best) {
            best = entry;
        }
    }
    let length = u64::from(u32::from_le_bytes([best[8], best[9], best[10], best[11]]));
    let offset = u64::from(u32::from_le_bytes([best[12], best[13], best[14], best[15]]));
    if offset.saturating_add(length) > file_bytes {
        return Err(bad("ICO entry beyond the file"));
    }
    reader.seek(SeekFrom::Start(offset)).map_err(io_bad)?;
    if offset.saturating_add(8) > file_bytes {
        return Ok(None);
    }
    let mut signature = [0u8; 8];
    reader.read_exact(&mut signature).map_err(io_bad)?;
    if signature != *b"\x89PNG\r\n\x1a\n" {
        return Ok(None);
    }
    // The icon decoder sniffs the PNG at the offset whatever the entry says
    // it holds, and parses it before it looks at the length.
    if length < 8 {
        return Err(bad("PNG entry shorter than its signature"));
    }
    if length > MAX_ICO_PNG_BYTES {
        return Err(DecodeError::OverBudget {
            path: path.to_owned(),
            needed: length,
            budget: MAX_ICO_PNG_BYTES,
        });
    }
    reader.seek(SeekFrom::Start(offset)).map_err(io_bad)?;
    let mut png = vec![0u8; usize::try_from(length).map_err(|_| bad("ICO entry size"))?];
    reader.read_exact(&mut png).map_err(io_bad)?;
    Ok(Some(png))
}

fn dimension_limits(budget: Budget) -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(budget.side);
    limits.max_image_height = Some(budget.side);
    limits.max_alloc = Some(budget.total);
    limits
}

fn image_error(path: &Path, source: ImageError) -> DecodeError {
    match source {
        ImageError::Limits(_) => DecodeError::Limits {
            path: path.to_owned(),
            source,
        },
        source => DecodeError::Decode {
            path: path.to_owned(),
            source,
        },
    }
}

/// A header the pre-decode parse could not read: the decoder would fail on
/// it too, so it is reported the same way.
fn malformed(path: &Path, format: ImageFormat, what: &'static str) -> DecodeError {
    DecodeError::Decode {
        path: path.to_owned(),
        source: ImageError::Decoding(DecodingError::new(ImageFormatHint::Exact(format), what)),
    }
}

fn check_dimensions(
    path: &Path,
    width: u32,
    height: u32,
    budget: Budget,
) -> Result<(), DecodeError> {
    if width == 0 || height == 0 || width > budget.side || height > budget.side {
        return Err(DecodeError::Dimensions {
            path: path.to_owned(),
            width,
            height,
        });
    }
    if u64::from(width) * u64::from(height) > budget.pixels {
        return Err(DecodeError::TooManyPixels {
            path: path.to_owned(),
            width,
            height,
            limit: budget.pixels,
        });
    }
    Ok(())
}

/// Checks the header against every bound, predicts the decode's memory
/// (`extra` is what the decoder needs beyond the decoded image) and only then
/// decodes the pixels into one buffer.
fn read_pixels<D: ImageDecoder>(
    path: &Path,
    mut decoder: D,
    extra: u64,
    budget: Budget,
) -> Result<Source, DecodeError> {
    let (width, height) = decoder.dimensions();
    check_dimensions(path, width, height, budget)?;
    let color = decoder.color_type();
    let (channels, wide) = match color {
        ColorType::L8 => (1, false),
        ColorType::La8 => (2, false),
        ColorType::Rgb8 => (3, false),
        ColorType::Rgba8 => (4, false),
        ColorType::L16 => (1, true),
        ColorType::La16 => (2, true),
        ColorType::Rgb16 => (3, true),
        ColorType::Rgba16 => (4, true),
        color => {
            return Err(DecodeError::UnsupportedColor {
                path: path.to_owned(),
                color,
            })
        }
    };
    let total = decoder.total_bytes();
    let needed = total.saturating_add(extra).saturating_add(DECODER_SLACK);
    let over = || DecodeError::OverBudget {
        path: path.to_owned(),
        needed,
        budget: budget.total,
    };
    if total > budget.decoded || needed > budget.total {
        return Err(over());
    }
    let len = usize::try_from(total).map_err(|_| over())?;
    let orientation = decoder
        .orientation()
        .map_err(|source| image_error(path, source))?;
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(len).map_err(|_| over())?;
    pixels.resize(len, 0);
    decoder
        .read_image(&mut pixels)
        .map_err(|source| image_error(path, source))?;
    Ok(Source {
        pixels,
        width,
        height,
        channels,
        wide,
        orientation,
    })
}

fn read_u8<R: Read>(reader: &mut R) -> io::Result<u8> {
    let mut byte = [0u8; 1];
    reader.read_exact(&mut byte)?;
    Ok(byte[0])
}

fn read_u16_be<R: Read>(reader: &mut R) -> io::Result<u16> {
    let mut bytes = [0u8; 2];
    reader.read_exact(&mut bytes)?;
    Ok(u16::from_be_bytes(bytes))
}

/// What the JPEG decoder will allocate besides the file and the image.
struct JpegFrame {
    width: u32,
    height: u32,
    /// The whole-image coefficient store (`i16` per sample, padded to MCUs)
    /// when the decoder keeps one: progressive images, and baseline images
    /// whose first scan does not hold every component.
    coefficient_bytes: u64,
}

/// A JPEG start-of-frame header.
struct FrameHeader {
    width: u32,
    height: u32,
    progressive: bool,
    /// Each component's horizontal and vertical sampling factor.
    components: Vec<(u64, u64)>,
}

/// Reads the JPEG markers up to the first scan header: the frame's size and
/// sampling, whether it is progressive, and how many components the first
/// scan holds. Segment payloads other than the frame header are skipped.
fn jpeg_frame<R: BufRead + Seek>(path: &Path, reader: &mut R) -> Result<JpegFrame, DecodeError> {
    let bad = |what| malformed(path, ImageFormat::Jpeg, what);
    let io_bad = |error: io::Error| match error.kind() {
        io::ErrorKind::UnexpectedEof => bad("truncated JPEG header"),
        _ => DecodeError::Read {
            path: path.to_owned(),
            source: error,
        },
    };
    if read_u16_be(reader).map_err(io_bad)? != 0xFFD8 {
        return Err(bad("missing JPEG start of image"));
    }
    let mut frame: Option<FrameHeader> = None;
    for _ in 0..MAX_JPEG_SEGMENTS {
        if read_u8(reader).map_err(io_bad)? != 0xFF {
            return Err(bad("JPEG marker expected"));
        }
        let mut marker = read_u8(reader).map_err(io_bad)?;
        while marker == 0xFF {
            marker = read_u8(reader).map_err(io_bad)?;
        }
        match marker {
            0x01 | 0xD0..=0xD8 => continue,
            0xD9 => return Err(bad("JPEG ends before its first scan")),
            _ => {}
        }
        let length = read_u16_be(reader).map_err(io_bad)?;
        let payload = length
            .checked_sub(2)
            .ok_or_else(|| bad("JPEG segment length"))?;
        let is_frame = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_frame {
            let mut bytes = vec![0u8; usize::from(payload)];
            reader.read_exact(&mut bytes).map_err(io_bad)?;
            let [_, h0, h1, w0, w1, count, rest @ ..] = bytes.as_slice() else {
                return Err(bad("short JPEG frame header"));
            };
            let count = usize::from(*count);
            if count == 0 || rest.len() < count * 3 {
                return Err(bad("JPEG frame components"));
            }
            let components = rest
                .as_chunks::<3>()
                .0
                .iter()
                .take(count)
                .map(|component| (u64::from(component[1] >> 4), u64::from(component[1] & 0x0F)))
                .collect::<Vec<_>>();
            if components
                .iter()
                .any(|&(h, v)| !(1..=4).contains(&h) || !(1..=4).contains(&v))
            {
                return Err(bad("JPEG sampling factors"));
            }
            frame = Some(FrameHeader {
                width: u32::from(u16::from_be_bytes([*w0, *w1])),
                height: u32::from(u16::from_be_bytes([*h0, *h1])),
                progressive: matches!(marker, 0xC2 | 0xC6 | 0xCA | 0xCE),
                components,
            });
        } else if marker == 0xDA {
            let FrameHeader {
                width,
                height,
                progressive,
                components,
            } = frame.ok_or_else(|| bad("JPEG scan before its frame header"))?;
            let in_first_scan = usize::from(read_u8(reader).map_err(io_bad)?);
            let h_max = components.iter().map(|c| c.0).max().unwrap_or(1);
            let v_max = components.iter().map(|c| c.1).max().unwrap_or(1);
            let mcu_x = u64::from(width).div_ceil(8 * h_max);
            let mcu_y = u64::from(height).div_ceil(8 * v_max);
            let coefficient_bytes = if progressive || in_first_scan < components.len() {
                components
                    .iter()
                    .map(|&(h, v)| 2 * 64 * h * v * mcu_x * mcu_y)
                    .sum()
            } else {
                0
            };
            return Ok(JpegFrame {
                width,
                height,
                coefficient_bytes,
            });
        } else {
            reader.seek_relative(i64::from(payload)).map_err(io_bad)?;
        }
    }
    Err(bad("too many JPEG segments before the first scan"))
}

/// What the RIFF chunks of a WebP file say before it is decoded.
struct WebpHeader {
    width: u32,
    height: u32,
    animated: bool,
    /// A `VP8L` image or a losslessly compressed `ALPH` plane.
    lossless: bool,
    /// An uncompressed alpha plane the decoder holds whole.
    alpha: bool,
}

fn webp_header<R: BufRead + Seek>(path: &Path, reader: &mut R) -> Result<WebpHeader, DecodeError> {
    let bad = |what| malformed(path, ImageFormat::WebP, what);
    let io_bad = |error: io::Error| match error.kind() {
        io::ErrorKind::UnexpectedEof => bad("truncated WebP header"),
        _ => DecodeError::Read {
            path: path.to_owned(),
            source: error,
        },
    };
    let mut riff = [0u8; 12];
    reader.read_exact(&mut riff).map_err(io_bad)?;
    if &riff[..4] != b"RIFF" || &riff[8..] != b"WEBP" {
        return Err(bad("not a RIFF WebP file"));
    }
    let mut header = WebpHeader {
        width: 0,
        height: 0,
        animated: false,
        lossless: false,
        alpha: false,
    };
    for _ in 0..MAX_WEBP_CHUNKS {
        let mut chunk = [0u8; 8];
        match reader.read_exact(&mut chunk) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(io_bad(error)),
        }
        let size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        let start = reader.stream_position().map_err(io_bad)?;
        match &chunk[..4] {
            b"VP8X" => {
                let mut bytes = [0u8; 10];
                reader.read_exact(&mut bytes).map_err(io_bad)?;
                header.animated |= bytes[0] & 0x02 != 0;
                header.width = 1 + u32::from_le_bytes([bytes[4], bytes[5], bytes[6], 0]);
                header.height = 1 + u32::from_le_bytes([bytes[7], bytes[8], bytes[9], 0]);
            }
            b"VP8 " => {
                let mut bytes = [0u8; 10];
                reader.read_exact(&mut bytes).map_err(io_bad)?;
                if header.width == 0 {
                    header.width = u32::from(u16::from_le_bytes([bytes[6], bytes[7]]) & 0x3FFF);
                    header.height = u32::from(u16::from_le_bytes([bytes[8], bytes[9]]) & 0x3FFF);
                }
            }
            b"VP8L" => header.lossless = true,
            b"ANIM" | b"ANMF" => header.animated = true,
            b"ALPH" => match read_u8(reader).map_err(io_bad)? & 0x03 {
                0 => header.alpha = true,
                _ => header.lossless = true,
            },
            _ => {}
        }
        let next = start
            .saturating_add(u64::from(size))
            .saturating_add(u64::from(size & 1));
        reader.seek(SeekFrom::Start(next)).map_err(io_bad)?;
    }
    Ok(header)
}

impl Source {
    fn transposed(&self) -> bool {
        matches!(
            self.orientation,
            Orientation::Rotate90
                | Orientation::Rotate270
                | Orientation::Rotate90FlipH
                | Orientation::Rotate270FlipH
        )
    }

    /// The size once the orientation is applied.
    fn oriented_size(&self) -> (u32, u32) {
        if self.transposed() {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }

    /// The stored pixel index of oriented `(x, y)` is `base + x·dx + y·dy`.
    fn walk(&self) -> (i64, i64, i64) {
        let w = i64::from(self.width);
        let last_row = (i64::from(self.height) - 1) * w;
        let last_col = w - 1;
        match self.orientation {
            Orientation::NoTransforms => (0, 1, w),
            Orientation::Rotate90 => (last_row, -w, 1),
            Orientation::Rotate180 => (last_row + last_col, -1, -w),
            Orientation::Rotate270 => (last_col, w, -1),
            Orientation::FlipHorizontal => (last_col, -1, w),
            Orientation::FlipVertical => (last_row, 1, -w),
            Orientation::Rotate90FlipH => (0, w, 1),
            Orientation::Rotate270FlipH => (last_row + last_col, -w, -1),
        }
    }

    /// Fills `out` with the oriented row `y` from column `x0`, composited
    /// over [`BAR_RGB`], as RGB in `0.0..=255.0`.
    fn read_row(&self, y: u32, x0: u32, out: &mut [[f32; 3]]) {
        let (base, dx, dy) = self.walk();
        let row = base + i64::from(y) * dy;
        let bytes_per_sample = if self.wide { 2 } else { 1 };
        let stride = self.channels * bytes_per_sample;
        let bar = BAR_RGB.map(f32::from);
        for (i, slot) in out.iter_mut().enumerate() {
            let x = i64::from(x0) + i as i64;
            let start = usize::try_from(row + x * dx).unwrap_or(usize::MAX);
            let Some(pixel) = start
                .checked_mul(stride)
                .and_then(|at| self.pixels.get(at..at + stride))
            else {
                *slot = bar;
                continue;
            };
            let sample = |k: usize| -> f32 {
                if self.wide {
                    f32::from(u16::from_ne_bytes([pixel[2 * k], pixel[2 * k + 1]]))
                        * (255.0 / 65_535.0)
                } else {
                    f32::from(pixel[k])
                }
            };
            let (rgb, alpha) = match self.channels {
                1 => ([sample(0); 3], 255.0),
                2 => ([sample(0); 3], sample(1)),
                3 => ([sample(0), sample(1), sample(2)], 255.0),
                _ => ([sample(0), sample(1), sample(2)], sample(3)),
            };
            let a = alpha / 255.0;
            *slot = [
                rgb[0] * a + bar[0] * (1.0 - a),
                rgb[1] * a + bar[1] * (1.0 - a),
                rgb[2] * a + bar[2] * (1.0 - a),
            ];
        }
    }
}

/// The source samples one destination pixel reads along one axis.
#[derive(Debug, Clone, PartialEq)]
struct Taps {
    first: u32,
    weights: Vec<f32>,
}

fn lanczos3(x: f64) -> f64 {
    let sinc = |t: f64| {
        if t == 0.0 {
            1.0
        } else {
            let pt = std::f64::consts::PI * t;
            pt.sin() / pt
        }
    };
    if x.abs() < 3.0 {
        sinc(x) * sinc(x / 3.0)
    } else {
        0.0
    }
}

/// The cubic with B = 0, C = 0.5.
fn catmull_rom(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        1.5 * x * x * x - 2.5 * x * x + 1.0
    } else if x < 2.0 {
        -0.5 * x * x * x + 2.5 * x * x - 4.0 * x + 2.0
    } else {
        0.0
    }
}

/// Rounds a placement edge to whole device pixels: the start to the nearest
/// pixel, the length to at least one.
fn span(start: f32, length: f32) -> (i64, u32) {
    (start.round() as i64, length.round().max(1.0) as u32)
}

/// For each of `dst` destination pixels, the source taps when the pixel lies
/// inside the image's span (`span_start`, `span_len`) and `None` (a bar)
/// otherwise. The total number of weights is about `6·src + 5·dst`.
fn axis(src: u32, span_start: i64, span_len: u32, dst: u32) -> Vec<Option<Taps>> {
    let downscale = span_len < src;
    let (kernel, radius): (fn(f64) -> f64, f64) = if downscale {
        (lanczos3, 3.0)
    } else {
        (catmull_rom, 2.0)
    };
    let ratio = f64::from(src) / f64::from(span_len.max(1));
    let scale = ratio.max(1.0);
    let support = radius * scale;
    let last = f64::from(src.max(1) - 1);
    (0..dst)
        .map(|t| {
            let rel = i64::from(t) - span_start;
            if rel < 0 || rel >= i64::from(span_len) {
                return None;
            }
            let centre = (rel as f64 + 0.5) * ratio - 0.5;
            let lo = (centre - support).ceil().clamp(0.0, last);
            let hi = (centre + support).floor().clamp(lo, last);
            let mut weights = Vec::with_capacity((hi - lo) as usize + 1);
            let mut index = lo;
            while index <= hi {
                weights.push(kernel((index - centre) / scale));
                index += 1.0;
            }
            let sum: f64 = weights.iter().sum();
            if sum.abs() < 1e-9 {
                return Some(Taps {
                    first: centre.round().clamp(0.0, last) as u32,
                    weights: vec![1.0],
                });
            }
            Some(Taps {
                first: lo as u32,
                weights: weights.into_iter().map(|w| (w / sum) as f32).collect(),
            })
        })
        .collect()
}

fn to_byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// Lays the oriented source onto a `target_px` buffer where `rect` puts it, sampling row by row: one vertically filtered row of the visible
/// source columns at a time, so nothing but the output, two rows and the
/// weights is ever allocated. `None` when the output buffer cannot be
/// allocated.
fn render(source: &Source, rect: Placement, target_px: (u32, u32)) -> Option<Vec<u8>> {
    let (target_w, target_h) = target_px;
    let (image_w, image_h) = source.oriented_size();
    let (x0, width) = span(rect.x, rect.w);
    let (y0, height) = span(rect.y, rect.h);
    let columns = axis(image_w, x0, width, target_w);
    let rows = axis(image_h, y0, height, target_h);

    let first = columns.iter().flatten().map(|t| t.first).min();
    let last = columns
        .iter()
        .flatten()
        .map(|t| t.first + t.weights.len() as u32 - 1)
        .max();
    let len = usize::try_from(u64::from(target_w) * u64::from(target_h) * 4).ok()?;
    let mut out = Vec::new();
    out.try_reserve_exact(len).ok()?;
    let [bar_r, bar_g, bar_b] = BAR_RGB;
    let bar = [bar_r, bar_g, bar_b, u8::MAX];
    let (Some(c0), Some(c1)) = (first, last) else {
        for _ in 0..u64::from(target_w) * u64::from(target_h) {
            out.extend_from_slice(&bar);
        }
        return Some(out);
    };
    let visible = (c1 - c0 + 1) as usize;
    let mut line = vec![[0f32; 3]; visible];
    let mut row = vec![[0f32; 3]; visible];
    for vertical in &rows {
        let Some(vertical) = vertical else {
            for _ in 0..target_w {
                out.extend_from_slice(&bar);
            }
            continue;
        };
        line.iter_mut().for_each(|p| *p = [0.0; 3]);
        for (k, &weight) in vertical.weights.iter().enumerate() {
            source.read_row(vertical.first + k as u32, c0, &mut row);
            for (acc, px) in line.iter_mut().zip(&row) {
                acc[0] += weight * px[0];
                acc[1] += weight * px[1];
                acc[2] += weight * px[2];
            }
        }
        for horizontal in &columns {
            let Some(horizontal) = horizontal else {
                out.extend_from_slice(&bar);
                continue;
            };
            let start = (horizontal.first - c0) as usize;
            let mut rgb = [0f32; 3];
            for (px, &weight) in line[start..].iter().zip(&horizontal.weights) {
                rgb[0] += weight * px[0];
                rgb[1] += weight * px[1];
                rgb[2] += weight * px[2];
            }
            out.extend_from_slice(&[to_byte(rgb[0]), to_byte(rgb[1]), to_byte(rgb[2]), u8::MAX]);
        }
    }
    Some(out)
}

/// The size and modification time of a file, compared before and after the
/// decode to detect a file replaced or rewritten under the decoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    pub bytes: u64,
    modified_ns: Option<u128>,
}

impl Fingerprint {
    fn from_metadata(metadata: &Metadata) -> Self {
        let modified_ns = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_nanos());
        Self {
            bytes: metadata.len(),
            modified_ns,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four wallpaper modes, as the shell lays them (the shell owns the
    /// rule; the tests re-state it so this crate depends on nothing of the
    /// suite).
    #[derive(Clone, Copy)]
    enum Mode {
        Fill,
        Fit,
        Stretch,
        Center,
    }

    /// [`render`] with the placement `mode` gives on `target_px`.
    fn render_mode(source: &Source, mode: Mode, target_px: (u32, u32)) -> Option<Vec<u8>> {
        let (iw, ih) = {
            let (w, h) = source.oriented_size();
            (w as f32, h as f32)
        };
        let (tw, th) = (target_px.0 as f32, target_px.1 as f32);
        let centred = |w: f32, h: f32| Placement {
            x: (tw - w) / 2.0,
            y: (th - h) / 2.0,
            w,
            h,
        };
        let (scale_x, scale_y) = (tw / iw, th / ih);
        let rect = match mode {
            Mode::Stretch => Placement::whole(target_px),
            Mode::Center => centred(iw, ih),
            Mode::Fill => {
                let scale = scale_x.max(scale_y);
                centred(iw * scale, ih * scale)
            }
            Mode::Fit => {
                let scale = scale_x.min(scale_y);
                centred(iw * scale, ih * scale)
            }
        };
        render(source, rect, target_px)
    }

    const MODES: [Mode; 4] = [Mode::Fill, Mode::Fit, Mode::Stretch, Mode::Center];

    /// An 8-bit RGBA source from a pixel function, stored as given.
    fn rgba(w: u32, h: u32, orientation: Orientation, f: impl Fn(u32, u32) -> [u8; 4]) -> Source {
        let mut pixels = Vec::new();
        for y in 0..h {
            for x in 0..w {
                pixels.extend_from_slice(&f(x, y));
            }
        }
        Source {
            pixels,
            width: w,
            height: h,
            channels: 4,
            wide: false,
            orientation,
        }
    }

    fn solid(w: u32, h: u32, px: [u8; 4]) -> Source {
        rgba(w, h, Orientation::NoTransforms, |_, _| px)
    }

    fn at(out: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * width + x) * 4) as usize;
        [out[i], out[i + 1], out[i + 2], out[i + 3]]
    }

    #[test]
    fn extensions_are_compared_without_case_and_need_a_dot() {
        assert!(has_accepted_extension(Path::new("/w/a.PNG")));
        assert!(has_accepted_extension(Path::new("/w/a.jpeg")));
        assert!(has_accepted_extension(Path::new("/w/a.WebP")));
        assert!(!has_accepted_extension(Path::new("/w/png")));
        assert!(!has_accepted_extension(Path::new("/w/a.gif")));
        assert!(!has_accepted_extension(Path::new("/w/a.avif")));
    }

    #[test]
    fn translucent_pixels_are_composited_over_the_bar_colour() {
        let out =
            render_mode(&solid(1, 1, [255, 255, 255, 0]), Mode::Center, (1, 1)).expect("render");
        assert_eq!(at(&out, 1, 0, 0), [0, 0, 0, 255]);
        let out =
            render_mode(&solid(1, 1, [255, 255, 255, 128]), Mode::Center, (1, 1)).expect("render");
        assert_eq!(at(&out, 1, 0, 0), [128, 128, 128, 255]);
    }

    #[test]
    fn every_mode_returns_exactly_the_target() {
        let shapes = [(40, 20), (20, 40), (30, 30), (8, 1), (1, 8)];
        let targets = [(16, 9), (9, 16), (10, 10), (1, 1)];
        for (sw, sh) in shapes {
            let source = solid(sw, sh, [200, 10, 10, 255]);
            for target in targets {
                for mode in MODES {
                    let out = render_mode(&source, mode, target).expect("render");
                    assert_eq!(out.len(), (target.0 * target.1 * 4) as usize);
                    assert!(out.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
                }
            }
        }
    }

    #[test]
    fn fit_leaves_bars_and_fill_does_not() {
        let source = solid(40, 20, [200, 10, 10, 255]);
        let fitted = render_mode(&source, Mode::Fit, (20, 20)).expect("render");
        assert_eq!(at(&fitted, 20, 10, 0), [0, 0, 0, 255]);
        assert_eq!(at(&fitted, 20, 10, 10)[0], 200);
        let filled = render_mode(&source, Mode::Fill, (20, 20)).expect("render");
        assert!(filled.as_chunks::<4>().0.iter().all(|p| p[0] > 150));
    }

    #[test]
    fn center_copies_one_to_one_and_clips() {
        let source = rgba(4, 4, Orientation::NoTransforms, |x, y| {
            [x as u8 * 10, y as u8 * 10, 9, 255]
        });
        let out = render_mode(&source, Mode::Center, (8, 2)).expect("render");
        assert_eq!(at(&out, 8, 0, 0), [0, 0, 0, 255]);
        // Offset (2, -1): output (3, 1) is source (1, 2), unblurred.
        assert_eq!(at(&out, 8, 3, 1), [10, 20, 9, 255]);
        assert_eq!(at(&out, 8, 6, 1), [0, 0, 0, 255]);
    }

    #[test]
    fn center_rounds_a_half_pixel_offset_instead_of_blurring() {
        // (4 - 3) / 2 = 0.5: rounded to a whole pixel, so the copy is exact.
        let source = rgba(3, 1, Orientation::NoTransforms, |x, _| {
            [x as u8 * 100, 0, 0, 255]
        });
        let out = render_mode(&source, Mode::Center, (4, 1)).expect("render");
        let reds: Vec<u8> = out.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
        assert_eq!(reds, vec![0, 0, 100, 200]);
    }

    #[test]
    fn every_orientation_matches_the_reference_transform() {
        // A 3x2 image whose pixels are all distinct, against image's own
        // `apply_orientation`.
        let f = |x: u32, y: u32| [(x * 40) as u8, (y * 90) as u8, 7, 255];
        for orientation in [
            Orientation::NoTransforms,
            Orientation::Rotate90,
            Orientation::Rotate180,
            Orientation::Rotate270,
            Orientation::FlipHorizontal,
            Orientation::FlipVertical,
            Orientation::Rotate90FlipH,
            Orientation::Rotate270FlipH,
        ] {
            let source = rgba(3, 2, orientation, f);
            let mut reference =
                image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(3, 2, |x, y| {
                    image::Rgba(f(x, y))
                }));
            reference.apply_orientation(orientation);
            let (w, h) = source.oriented_size();
            assert_eq!(
                (w, h),
                (reference.width(), reference.height()),
                "{orientation:?}"
            );
            let out = render_mode(&source, Mode::Stretch, (w, h)).expect("render");
            assert_eq!(out, reference.to_rgba8().into_raw(), "{orientation:?}");
        }
    }

    #[test]
    fn a_rotated_translucent_source_is_flattened_and_turned() {
        // Left column opaque red, right column half-transparent white;
        // rotated 90° clockwise the left column becomes the top row.
        let source = rgba(2, 1, Orientation::Rotate90, |x, _| {
            if x == 0 {
                [255, 0, 0, 255]
            } else {
                [255, 255, 255, 128]
            }
        });
        assert_eq!(source.oriented_size(), (1, 2));
        let out = render_mode(&source, Mode::Stretch, (1, 2)).expect("render");
        assert_eq!(at(&out, 1, 0, 0), [255, 0, 0, 255]);
        assert_eq!(at(&out, 1, 0, 1), [128, 128, 128, 255]);
    }

    #[test]
    fn sixteen_bit_samples_are_scaled_to_eight() {
        let mut pixels = Vec::new();
        for value in [65_535u16, 0, 32_896] {
            pixels.extend_from_slice(&value.to_ne_bytes());
        }
        let source = Source {
            pixels,
            width: 1,
            height: 1,
            channels: 3,
            wide: true,
            orientation: Orientation::NoTransforms,
        };
        let out = render_mode(&source, Mode::Stretch, (1, 1)).expect("render");
        assert_eq!(at(&out, 1, 0, 0), [255, 0, 128, 255]);
    }

    #[test]
    fn the_weights_stay_bounded_for_extreme_ratios() {
        for (src, span_len, dst) in [(8_192, 1, 1), (1, 8_192, 8_192), (8_192, 16_384, 8_192)] {
            let taps = axis(src, 0, span_len, dst);
            let total: usize = taps.iter().flatten().map(|t| t.weights.len()).sum();
            assert!(
                total <= 6 * src as usize + 5 * dst as usize + 8,
                "{src} {span_len} {dst}: {total}"
            );
            for t in taps.iter().flatten() {
                let sum: f32 = t.weights.iter().sum();
                assert!((sum - 1.0).abs() < 1e-3);
                assert!(t.first as usize + t.weights.len() <= src as usize);
            }
        }
    }

    #[test]
    fn a_panic_payload_becomes_a_bounded_message() {
        let payload: Box<dyn Any + Send> = Box::new("x".repeat(10_000));
        assert_eq!(
            panic_message(payload.as_ref()).chars().count(),
            MAX_PANIC_CHARS
        );
        let payload: Box<dyn Any + Send> = Box::new("boom");
        assert_eq!(panic_message(payload.as_ref()), "boom");
        let payload: Box<dyn Any + Send> = Box::new(7u8);
        assert_eq!(panic_message(payload.as_ref()), "unknown panic");
    }

    // ---- In-memory PNG thumbnails (the clipboard's images).

    fn png_of(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(w, h, image::Rgba(px));
        let mut out = io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut out, ImageFormat::Png)
            .expect("encode a png");
        out.into_inner()
    }

    #[test]
    fn a_large_png_becomes_a_thumbnail_that_keeps_its_aspect() {
        let thumb = decode_png_thumbnail(&png_of(400, 200, [10, 20, 30, 255]), 64).expect("decode");
        assert_eq!((thumb.width, thumb.height), (64, 32));
        assert_eq!(thumb.source_px, (400, 200));
        assert_eq!(thumb.rgba.len(), 64 * 32 * 4);
        assert_eq!(at(&thumb.rgba, thumb.width, 5, 5), [10, 20, 30, 255]);
        let tall = decode_png_thumbnail(&png_of(100, 1000, [1, 2, 3, 255]), 64).expect("decode");
        assert_eq!((tall.width, tall.height), (6, 64));
    }

    #[test]
    fn an_icon_keeps_its_transparency_and_its_size() {
        let icon = decode_png_icon(&png_of(10, 7, [9, 8, 7, 0]), 96).expect("decode");
        assert_eq!((icon.width, icon.height), (10, 7));
        assert_eq!(at(&icon.rgba, icon.width, 3, 3), [9, 8, 7, 0]);
        let half = decode_png_icon(&png_of(4, 4, [200, 100, 50, 128]), 96).expect("decode");
        assert_eq!(at(&half.rgba, half.width, 1, 1), [200, 100, 50, 128]);
    }

    #[test]
    fn an_icon_over_the_side_or_not_a_png_is_refused() {
        assert!(matches!(
            decode_png_icon(&png_of(97, 8, [0, 0, 0, 255]), 96),
            Err(DecodeError::Dimensions { .. })
        ));
        assert!(matches!(
            decode_png_icon(&[], 96),
            Err(DecodeError::Empty { .. })
        ));
        assert!(decode_png_icon(b"GIF89a not an image", 96).is_err());
        let png = png_of(8, 8, [0, 0, 0, 255]);
        assert!(decode_png_icon(&png[..png.len() / 2], 96).is_err());
    }

    #[test]
    fn a_small_png_is_not_enlarged() {
        let thumb = decode_png_thumbnail(&png_of(10, 7, [9, 9, 9, 255]), 64).expect("decode");
        assert_eq!((thumb.width, thumb.height), (10, 7));
    }

    #[test]
    fn fit_within_never_returns_an_empty_or_oversized_side() {
        for (w, h) in [(1, 8_192), (8_192, 1), (8_192, 8_192), (65, 64), (64, 65)] {
            let (fw, fh) = fit_within(w, h, 64);
            assert!((1..=64).contains(&fw) && (1..=64).contains(&fh), "{w}x{h}");
        }
    }

    #[test]
    fn the_thumbnail_entry_refuses_what_is_not_a_bounded_png() {
        let png = png_of(8, 8, [0, 0, 0, 255]);
        assert!(matches!(
            decode_png_thumbnail(&png, 0),
            Err(DecodeError::InvalidTarget { .. })
        ));
        assert!(matches!(
            decode_png_thumbnail(&[], 64),
            Err(DecodeError::Empty { .. })
        ));
        assert!(decode_png_thumbnail(b"GIF89a not an image", 64).is_err());
        // A PNG cut short is malformed, not a panic and not a hang.
        assert!(decode_png_thumbnail(&png[..png.len() / 2], 64).is_err());
        // A JPEG decodes elsewhere but is not an `image/png`.
        let mut jpeg = io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(8, 8, image::Rgb([1, 2, 3])))
            .write_to(&mut jpeg, ImageFormat::Jpeg)
            .expect("encode a jpeg");
        assert!(matches!(
            decode_png_thumbnail(&jpeg.into_inner(), 64),
            Err(DecodeError::UnsupportedFormat { .. })
        ));
    }

    /// The CRC-32 of the PNG specification (ISO 3309, polynomial
    /// 0xEDB88320), so a test can rewrite a chunk and keep it valid.
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFF_u32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    /// A real PNG whose IHDR is rewritten to claim `width` x `height` at
    /// `depth` bits per channel, with a correct CRC, so the decoder reads the
    /// header as valid and only a bound can refuse it. The pixel data that
    /// would follow is not there.
    fn png_claiming(width: u32, height: u32, depth: u8) -> Vec<u8> {
        let mut png = png_of(2, 2, [0, 0, 0, 255]);
        // Signature (8), IHDR length (4) and type (4), then the 13 bytes of
        // data and the CRC over type and data.
        assert_eq!(&png[12..16], b"IHDR");
        png[16..20].copy_from_slice(&width.to_be_bytes());
        png[20..24].copy_from_slice(&height.to_be_bytes());
        png[24] = depth;
        let crc = crc32(&png[12..29]);
        png[29..33].copy_from_slice(&crc.to_be_bytes());
        png
    }

    #[test]
    fn the_test_crc_is_the_png_one() {
        // The IHDR of the unmodified image carries the encoder's CRC.
        let png = png_of(2, 2, [0, 0, 0, 255]);
        assert_eq!(crc32(&png[12..29]).to_be_bytes(), png[29..33]);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn a_png_header_over_the_dimension_bound_is_refused_before_decoding() {
        let error =
            decode_png_thumbnail(&png_claiming(60_000, 60_000, 8), 64).expect_err("refused");
        assert!(
            matches!(
                error,
                DecodeError::Dimensions { .. } | DecodeError::Limits { .. }
            ),
            "a bound, not a decode failure: {error:?}"
        );
    }

    #[test]
    fn a_clipboard_png_gets_the_thumbnail_budget_not_the_wallpapers() {
        // 4097 x 4097 is 16.8 MP: within a wallpaper's 40 MP, over 16 MP.
        let error = decode_png_thumbnail(&png_claiming(4_097, 4_097, 8), 64).expect_err("refused");
        assert!(
            matches!(
                error,
                DecodeError::TooManyPixels {
                    limit: THUMBNAIL_MAX_SOURCE_PIXELS,
                    ..
                }
            ),
            "{error:?}"
        );
        // 3000 x 3000 at 16 bits is 72 MB decoded: within the area, over
        // the 64 MiB the thumbnail may decode.
        let error = decode_png_thumbnail(&png_claiming(3_000, 3_000, 16), 64).expect_err("refused");
        assert!(
            matches!(
                error,
                DecodeError::OverBudget {
                    budget: THUMBNAIL_MAX_DECODE_BYTES,
                    ..
                }
            ),
            "{error:?}"
        );
        assert_eq!(THUMBNAIL_MAX_DECODED_BYTES, 4 * THUMBNAIL_MAX_SOURCE_PIXELS);
    }

    /// A private file holding `bytes`, named `name`.
    fn file_of(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("celestina-image-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("write");
        path
    }

    #[test]
    fn a_folder_picture_gets_the_wallpaper_budget() {
        // 4097 x 4097 is 16.8 MP: over a clipboard image's bound, within a
        // phone photo's; the decode starts (and fails on the empty body).
        let path = file_of("over.png", &png_claiming(4_097, 4_097, 8));
        for error in [
            decode_cover_file(&path, (320, 180)).expect_err("truncated"),
            decode_thumbnail_file(&path, 64).expect_err("truncated"),
        ] {
            assert!(
                !matches!(error, DecodeError::TooManyPixels { .. }),
                "{error:?}"
            );
        }
        // 7000 x 6000 is 42 MP: over the wallpaper's area.
        let path = file_of("huge.png", &png_claiming(7_000, 6_000, 8));
        for error in [
            decode_cover_file(&path, (320, 180)).expect_err("refused"),
            decode_thumbnail_file(&path, 64).expect_err("refused"),
            decode_full_file(&path).expect_err("refused"),
        ] {
            assert!(
                matches!(
                    error,
                    DecodeError::TooManyPixels {
                        limit: MAX_SOURCE_PIXELS,
                        ..
                    }
                ),
                "{error:?}"
            );
        }
        // 6000 x 6000 at 16 bits: within the area, over the decoded bound.
        let path = file_of("wide.png", &png_claiming(6_000, 6_000, 16));
        let error = decode_cover_file(&path, (320, 180)).expect_err("refused");
        assert!(matches!(error, DecodeError::OverBudget { .. }), "{error:?}");
    }

    #[test]
    fn a_tile_decodes_a_jpeg_over_the_wallpaper_side_bound() {
        let mut jpeg = io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            9_000,
            300,
            image::Rgb([10, 90, 200]),
        ))
        .write_to(&mut jpeg, ImageFormat::Jpeg)
        .expect("encode a jpeg");
        let path = file_of("wide.jpg", &jpeg.into_inner());
        let error = decode_cover_file(&path, (320, 180)).expect_err("refused");
        assert!(matches!(error, DecodeError::Dimensions { .. }), "{error:?}");
        let tile = decode_tile_file(&path, (320, 180)).expect("a tile");
        assert_eq!((tile.width, tile.height), (320, 180));
        assert_eq!(tile.source_px, (9_000, 300));
        // The bound is still there, only further out.
        let mut jpeg = io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            TILE_MAX_IMAGE_DIMENSION + 1,
            8,
            image::Rgb([0, 0, 0]),
        ))
        .write_to(&mut jpeg, ImageFormat::Jpeg)
        .expect("encode a jpeg");
        let path = file_of("wider.jpg", &jpeg.into_inner());
        let error = decode_tile_file(&path, (320, 180)).expect_err("refused");
        assert!(matches!(error, DecodeError::Dimensions { .. }), "{error:?}");
    }

    #[test]
    fn a_tile_takes_an_area_and_memory_the_wallpaper_refuses() {
        // 7000 x 6000 is 42 MP: over the wallpaper's area, within a tile's.
        let path = file_of("tile-area.png", &png_claiming(7_000, 6_000, 8));
        let error = decode_tile_file(&path, (320, 180)).expect_err("truncated");
        assert!(
            !matches!(error, DecodeError::TooManyPixels { .. }),
            "{error:?}"
        );
        // 5000 x 4200 at 16 bits is 168 MB decoded: over the wallpaper's
        // decoded bound (160 MB), within a tile's (192 MB).
        let path = file_of("tile-memory.png", &png_claiming(5_000, 4_200, 16));
        let error = decode_cover_file(&path, (320, 180)).expect_err("refused");
        assert!(matches!(error, DecodeError::OverBudget { .. }), "{error:?}");
        let error = decode_tile_file(&path, (320, 180)).expect_err("truncated");
        assert!(
            !matches!(error, DecodeError::OverBudget { .. }),
            "{error:?}"
        );
        // Past the tile's area, still refused.
        let path = file_of("tile-huge.png", &png_claiming(8_000, 6_100, 8));
        let error = decode_tile_file(&path, (320, 180)).expect_err("refused");
        assert!(
            matches!(
                error,
                DecodeError::TooManyPixels {
                    limit: TILE_MAX_SOURCE_PIXELS,
                    ..
                }
            ),
            "{error:?}"
        );
    }

    #[test]
    fn the_wallpaper_path_takes_the_two_large_cases() {
        // Over the side bound the wallpaper used to have: a real JPEG.
        let mut jpeg = io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            9_000,
            300,
            image::Rgb([10, 90, 200]),
        ))
        .write_to(&mut jpeg, ImageFormat::Jpeg)
        .expect("encode a jpeg");
        let path = file_of("wall-wide.jpg", &jpeg.into_inner());
        let wall = decode_placed(&path, (160, 90), Placement::whole).expect("a wallpaper");
        assert_eq!((wall.width, wall.height), (160, 90));
        assert_eq!(wall.source_px, (9_000, 300));
        // Over the memory bound it used to have: 168 MB decoded passes the
        // header checks and fails only on the empty body.
        let path = file_of("wall-memory.png", &png_claiming(5_000, 4_200, 16));
        let error = decode_placed(&path, (160, 90), Placement::whole).expect_err("truncated");
        assert!(
            !matches!(error, DecodeError::OverBudget { .. }),
            "{error:?}"
        );
        // The bounds are still there.
        let path = file_of("wall-huge.png", &png_claiming(8_000, 6_100, 8));
        let error = decode_placed(&path, (160, 90), Placement::whole).expect_err("refused");
        assert!(
            matches!(error, DecodeError::TooManyPixels { .. }),
            "{error:?}"
        );
    }

    #[test]
    fn a_tile_buffer_over_what_a_window_uploads_is_refused() {
        let path = file_of("any.png", &png_claiming(8, 8, 8));
        assert_eq!(TILE_MAX_SIDE, 2_048);
        for target in [(0, 9), (9, 0), (2_049, 9), (9, 2_049)] {
            let error = decode_cover_file(&path, target).expect_err("refused");
            assert!(
                matches!(error, DecodeError::InvalidTarget { .. }),
                "{target:?}"
            );
        }
        for side in [0, 2_049] {
            let error = decode_thumbnail_file(&path, side).expect_err("refused");
            assert!(matches!(error, DecodeError::InvalidTarget { .. }), "{side}");
        }
    }
}
