//! Decoding of icon bytes found in untrusted files, onto [`crate::Art`]'s square.

use std::io::Cursor;

use image::{imageops::FilterType, ImageFormat, ImageReader, Limits, RgbaImage};

use crate::worker::{self, Job};
use crate::Art;

const MAX_DIMENSION: u32 = 4096;
const MAX_DECODE_BYTES: u64 = 64 * 1024 * 1024;
/// The most entries of an icon directory looked at.
const MAX_ICONS: usize = 64;
/// The largest SVG rasterized.
pub(crate) const MAX_SVG_BYTES: usize = 4 * 1024 * 1024;

/// One image of an icon group: its ICO directory fields and its bytes.
pub(crate) struct IconImage<'a> {
    /// `width, height, colors, reserved, planes, bit count`, as both ICO and
    /// PE group entries start.
    pub head: [u8; 8],
    pub data: &'a [u8],
}

/// Larger first, then deeper colour; a stored 0 means 256.
pub(crate) fn rank(head: &[u8; 8]) -> (u32, u16) {
    let side = |byte: u8| if byte == 0 { 256 } else { u32::from(byte) };
    (
        side(head[0]) * side(head[1]),
        u16::from_le_bytes([head[6], head[7]]),
    )
}

/// PNG or ICO bytes, decoded within bounds.
pub(crate) fn from_bytes(bytes: &[u8], side: u32) -> Option<Art> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    // Other features may be on in the build: WebP and JPEG go through the
    // guarded decoder instead.
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Ico)) {
        return None;
    }
    reader.limits(limits);
    square(reader.decode().ok()?.into_rgba8(), side)
}

/// One icon image (a DIB with its mask, or a PNG) as a file of its own.
pub(crate) fn from_icon(icon: &IconImage<'_>, side: u32) -> Option<Art> {
    // The ICO decoder refuses a PNG member that is not RGBA8.
    if icon.data.starts_with(b"\x89PNG") {
        return from_bytes(icon.data, side);
    }
    let length = u32::try_from(icon.data.len()).ok()?;
    let mut file = vec![0, 0, 1, 0, 1, 0];
    file.extend_from_slice(&icon.head);
    file.extend_from_slice(&length.to_le_bytes());
    file.extend_from_slice(&22u32.to_le_bytes());
    file.extend_from_slice(icon.data);
    from_bytes(&file, side)
}

/// The largest image of an `.ico` file that decodes.
pub(crate) fn from_ico(bytes: &[u8], side: u32) -> Option<Art> {
    if !bytes.starts_with(&[0, 0, 1, 0]) {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([*bytes.get(4)?, *bytes.get(5)?]));
    let mut images = Vec::new();
    for index in 0..count.min(MAX_ICONS) {
        let Some(entry) = bytes.get(6 + index * 16..22 + index * 16) else {
            break;
        };
        let head: [u8; 8] = entry[..8].try_into().ok()?;
        let length = u32::from_le_bytes(entry[8..12].try_into().ok()?);
        let start = u32::from_le_bytes(entry[12..16].try_into().ok()?);
        let data = usize::try_from(start)
            .ok()
            .zip(usize::try_from(length).ok())
            .and_then(|(start, length)| bytes.get(start..start.checked_add(length)?));
        if let Some(data) = data {
            images.push(IconImage { head, data });
        }
    }
    images.sort_by_key(|image| std::cmp::Reverse(rank(&image.head)));
    images.iter().find_map(|image| from_icon(image, side))
}

/// An icon file whose name does not say what it is: SVG, ICO, WebP or PNG.
pub(crate) fn icon_file(bytes: &[u8], side: u32) -> Option<Art> {
    if is_svg(bytes) {
        svg(bytes, side)
    } else if bytes.starts_with(&[0, 0, 1, 0]) {
        from_ico(bytes, side)
    } else if bytes.starts_with(b"RIFF") {
        embedded(bytes, side)
    } else {
        from_bytes(bytes, side)
    }
}

/// A picture embedded in a document or package: SVG, or PNG, JPEG and WebP
/// through the suite's guarded decoder.
pub(crate) fn embedded(bytes: &[u8], side: u32) -> Option<Art> {
    if is_svg(bytes) {
        return svg(bytes, side);
    }
    let icon = celestina_image::decode_icon_bytes(bytes, side).ok()?;
    square(
        RgbaImage::from_raw(icon.width, icon.height, icon.rgba)?,
        side,
    )
}

fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    let text = head.strip_prefix(b"\xef\xbb\xbf").unwrap_or(head);
    text.trim_ascii_start().starts_with(b"<") && text.windows(4).any(|window| window == b"<svg")
}

/// A vector picture, drawn by a child process.
fn svg(bytes: &[u8], side: u32) -> Option<Art> {
    if bytes.len() > MAX_SVG_BYTES {
        return None;
    }
    worker::draw(Job::Svg(bytes), side)
}

/// The vector picture filling the square. Nothing it refers to is loaded, and
/// compressed SVG (unbounded once inflated) is refused by [`is_svg`]. Only the
/// child of [`worker`] calls this.
pub(crate) fn rasterize(bytes: &[u8], side: u32) -> Option<Art> {
    use resvg::{tiny_skia, usvg};

    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_data(bytes, &options).ok()?;
    let size = tree.size();
    let scale = side as f32 / size.width().max(size.height());
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(
        (side as f32 - size.width() * scale) / 2.0,
        (side as f32 - size.height() * scale) / 2.0,
    );
    let mut canvas = tiny_skia::Pixmap::new(side, side)?;
    resvg::render(&tree, transform, &mut canvas.as_mut());
    let rgba = canvas
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let straight = pixel.demultiply();
            [
                straight.red(),
                straight.green(),
                straight.blue(),
                straight.alpha(),
            ]
        })
        .collect();
    visible(Art { rgba, side })
}

/// A picture with nothing to see is no picture.
pub(crate) fn visible(art: Art) -> Option<Art> {
    art.rgba
        .chunks_exact(4)
        .any(|pixel| pixel[3] != 0)
        .then_some(art)
}

/// The picture centred on the square, shrunk to fit and never enlarged.
pub(crate) fn square(picture: RgbaImage, side: u32) -> Option<Art> {
    let (width, height) = picture.dimensions();
    let longest = width.max(height);
    if width == 0 || height == 0 {
        return None;
    }
    let picture = if longest > side {
        let fit = |length: u32| {
            u32::try_from(u64::from(length) * u64::from(side) / u64::from(longest))
                .unwrap_or(side)
                .max(1)
        };
        image::imageops::resize(&picture, fit(width), fit(height), FilterType::Triangle)
    } else {
        picture
    };
    let mut canvas = RgbaImage::new(side, side);
    image::imageops::replace(
        &mut canvas,
        &picture,
        i64::from((side - picture.width()) / 2),
        i64::from((side - picture.height()) / 2),
    );
    visible(Art {
        rgba: canvas.into_raw(),
        side,
    })
}
