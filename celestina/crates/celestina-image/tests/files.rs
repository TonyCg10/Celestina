//! `decode_thumbnail_file` on valid and hostile files. Every fixture is
//! generated in a private temporary directory (the lossy WebP the `image`
//! encoders cannot write is embedded as bytes); every hostile case must fail
//! with its typed error and never hang.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use celestina_image::{
    decode_cover_file, decode_fitted_file, decode_full_file, decode_thumbnail_file,
    measure_still_file, DecodeError, Decoded, Placement,
};
use image::{ImageFormat, Rgb, RgbImage};

/// Generous on purpose: the bound is "does not hang", not a benchmark.
const SLOW: Duration = Duration::from_secs(5);

/// A 64×32 lossy WebP (`VP8 `), left half red and right half blue, written
/// by libwebp through Pillow 12.3 (`lossy=True, quality=90`).
const HALVES_WEBP: &[u8] = &[
    0x52, 0x49, 0x46, 0x46, 0x68, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x20,
    0x5c, 0x00, 0x00, 0x00, 0x10, 0x05, 0x00, 0x9d, 0x01, 0x2a, 0x40, 0x00, 0x20, 0x00, 0x3e, 0x31,
    0x16, 0x89, 0x43, 0x22, 0x21, 0x21, 0x16, 0x04, 0x00, 0x20, 0x03, 0x04, 0xb1, 0x80, 0x66, 0x84,
    0xe0, 0x7f, 0x00, 0xfc, 0x40, 0xd8, 0x0c, 0xe0, 0x1f, 0x80, 0x1f, 0xb0, 0x1f, 0xd0, 0x00, 0x32,
    0x8c, 0x34, 0x09, 0x62, 0xc0, 0x00, 0xfe, 0xf7, 0xa2, 0x50, 0x15, 0x27, 0x22, 0x3e, 0xe5, 0xdc,
    0xfe, 0xea, 0xab, 0x8d, 0xff, 0xc2, 0x73, 0x47, 0xdc, 0x9a, 0x4b, 0x5a, 0xf4, 0x95, 0x35, 0xff,
    0x85, 0x87, 0xf0, 0x1b, 0xf1, 0xb4, 0xe8, 0x01, 0x0d, 0x7c, 0x84, 0xa0, 0xe0, 0x00, 0x00, 0x00,
];

/// A private directory, removed when it goes out of scope.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "celestina-image-{}-{}-{nanos}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).expect("create the private directory");
        Self(path)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).expect("write the fixture");
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn encoded(w: u32, h: u32, format: ImageFormat) -> Vec<u8> {
    let image = RgbImage::from_pixel(w, h, Rgb([40, 80, 120]));
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut out, format)
        .expect("encode the fixture");
    out.into_inner()
}

fn timed(path: &Path, max_side: u32) -> Result<Decoded, DecodeError> {
    let start = Instant::now();
    let result = decode_thumbnail_file(path, max_side);
    assert!(
        start.elapsed() < SLOW,
        "{} took {:?}",
        path.display(),
        start.elapsed()
    );
    result
}

#[test]
fn decodes_png_jpeg_webp() {
    let dir = Dir::new();
    let png = dir.file("a.png", &encoded(200, 100, ImageFormat::Png));
    let jpeg = dir.file("b.jpg", &encoded(200, 100, ImageFormat::Jpeg));
    let webp = dir.file("c.webp", HALVES_WEBP);
    for (path, size) in [(png, (200, 100)), (jpeg, (200, 100)), (webp, (64, 32))] {
        let thumb = timed(&path, 32).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(thumb.source_px, size, "{}", path.display());
        assert_eq!(thumb.rgba.len(), (thumb.width * thumb.height * 4) as usize);
        assert!(thumb.rgba.chunks(4).all(|px| px[3] == 255));
    }
}

#[test]
fn the_webp_keeps_its_two_halves() {
    let dir = Dir::new();
    let thumb = timed(&dir.file("c.webp", HALVES_WEBP), 16).expect("decode");
    let at = |x: u32, y: u32| {
        let i = ((y * thumb.width + x) * 4) as usize;
        [thumb.rgba[i], thumb.rgba[i + 1], thumb.rgba[i + 2]]
    };
    let (left, right) = (
        at(2, thumb.height / 2),
        at(thumb.width - 3, thumb.height / 2),
    );
    assert!(left[0] > 150 && left[2] < 100, "left half is red: {left:?}");
    assert!(
        right[2] > 150 && right[0] < 100,
        "right half is blue: {right:?}"
    );
}

#[test]
fn thumbnail_keeps_aspect_and_fits_max_edge() {
    let dir = Dir::new();
    let wide = dir.file("wide.png", &encoded(400, 100, ImageFormat::Png));
    let tall = dir.file("tall.png", &encoded(100, 400, ImageFormat::Png));
    let small = dir.file("small.png", &encoded(20, 10, ImageFormat::Png));
    assert_eq!(
        timed(&wide, 64).map(|t| (t.width, t.height)).expect("wide"),
        (64, 16)
    );
    assert_eq!(
        timed(&tall, 64).map(|t| (t.width, t.height)).expect("tall"),
        (16, 64)
    );
    // A smaller picture is never enlarged.
    assert_eq!(
        timed(&small, 64)
            .map(|t| (t.width, t.height))
            .expect("small"),
        (20, 10)
    );
}

#[test]
fn an_extreme_aspect_keeps_one_pixel_on_the_short_side() {
    let dir = Dir::new();
    let strip = dir.file("strip.png", &encoded(4_000, 2, ImageFormat::Png));
    let thumb = timed(&strip, 64).expect("strip");
    assert_eq!((thumb.width, thumb.height), (64, 1));
}

#[test]
fn a_target_of_zero_or_over_the_limit_is_refused() {
    let dir = Dir::new();
    let png = dir.file("a.png", &encoded(8, 8, ImageFormat::Png));
    for side in [0, 2_049] {
        assert!(matches!(
            timed(&png, side),
            Err(DecodeError::InvalidTarget { .. })
        ));
    }
}

#[test]
fn refuses_a_non_regular_file() {
    let dir = Dir::new();
    // A directory named like an image.
    let folder = dir.0.join("folder.png");
    fs::create_dir(&folder).expect("mkdir");
    assert!(matches!(
        timed(&folder, 32),
        Err(DecodeError::NotRegularFile { .. })
    ));
    // A FIFO named like an image must not block the caller.
    let fifo = dir.0.join("fifo.png");
    let made = Command::new("mkfifo").arg(&fifo).status();
    if made.is_ok_and(|s| s.success()) {
        assert!(matches!(
            timed(&fifo, 32),
            Err(DecodeError::NotRegularFile { .. })
        ));
    }
    // A missing file and a symlink loop are open errors, not hangs.
    assert!(matches!(
        timed(&dir.0.join("none.png"), 32),
        Err(DecodeError::Open { .. })
    ));
    let (a, b) = (dir.0.join("a-loop.png"), dir.0.join("b-loop.png"));
    std::os::unix::fs::symlink(&b, &a).expect("symlink");
    std::os::unix::fs::symlink(&a, &b).expect("symlink");
    assert!(matches!(timed(&a, 32), Err(DecodeError::Open { .. })));
}

#[test]
fn refuses_an_image_over_the_limits() {
    let dir = Dir::new();
    // A header that declares 9 000 × 1 pixels, over the side bound: the
    // decoder's own limit or ours, a typed error before any pixel.
    let wide = dir.file("wide.png", &encoded(9_000, 1, ImageFormat::Png));
    assert!(matches!(
        timed(&wide, 32),
        Err(DecodeError::Dimensions { .. } | DecodeError::Limits { .. })
    ));
    // An empty file, and a name that is not an image.
    assert!(matches!(
        timed(&dir.file("empty.png", b""), 32),
        Err(DecodeError::Empty { .. })
    ));
    assert!(matches!(
        timed(&dir.file("notes.txt", b"hello"), 32),
        Err(DecodeError::UnsupportedExtension { .. })
    ));
}

#[test]
fn a_truncated_file_is_an_error_not_a_panic() {
    let dir = Dir::new();
    for (name, bytes) in [
        ("t.png", encoded(64, 64, ImageFormat::Png)),
        ("t.jpg", encoded(64, 64, ImageFormat::Jpeg)),
        ("t.webp", HALVES_WEBP.to_vec()),
    ] {
        let cut = bytes.len() / 2;
        let path = dir.file(name, &bytes[..cut]);
        assert!(timed(&path, 32).is_err(), "{name} cut in half decoded");
    }
}

#[test]
fn garbage_with_an_image_name_is_an_error() {
    let dir = Dir::new();
    let path = dir.file("junk.png", &[0xAB; 4096]);
    assert!(timed(&path, 32).is_err());
}

/// Thirds of 30 × 30 pixels, side by side: red, green, blue.
fn thirds() -> Vec<u8> {
    let image = RgbImage::from_fn(90, 30, |x, _| match x / 30 {
        0 => Rgb([255, 0, 0]),
        1 => Rgb([0, 255, 0]),
        _ => Rgb([0, 0, 255]),
    });
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut out, ImageFormat::Png)
        .expect("encode the fixture");
    out.into_inner()
}

#[test]
fn cover_fills_the_tile_and_crops_the_centre() {
    let dir = Dir::new();
    let path = dir.file("thirds.png", &thirds());
    let tile = decode_cover_file(&path, (30, 30)).expect("cover");
    assert_eq!((tile.width, tile.height), (30, 30));
    assert_eq!(tile.source_px, (90, 30));
    // The tile holds the middle third and nothing of the other two.
    assert!(
        tile.rgba.chunks(4).all(|px| px == [0, 255, 0, 255]),
        "not all green"
    );
    // A wider tile of the same aspect as the picture shows all three.
    let whole = decode_cover_file(&path, (90, 30)).expect("cover");
    let px = |x: usize| &whole.rgba[x * 4..x * 4 + 4];
    assert_eq!(px(5), [255, 0, 0, 255]);
    assert_eq!(px(45), [0, 255, 0, 255]);
    assert_eq!(px(85), [0, 0, 255, 255]);
}

#[test]
fn cover_refuses_what_the_thumbnail_refuses() {
    let dir = Dir::new();
    assert!(matches!(
        decode_cover_file(&dir.file("a.png", &thirds()), (0, 9)),
        Err(DecodeError::InvalidTarget { .. })
    ));
    assert!(matches!(
        decode_cover_file(&dir.0.join("folder.png"), (16, 9)),
        Err(DecodeError::Open { .. })
    ));
    assert!(decode_cover_file(&dir.file("t.png", &thirds()[..40]), (16, 9)).is_err());
}

#[test]
fn the_cover_placement_is_centred() {
    let p = Placement::cover((200, 100), (50, 50));
    assert_eq!((p.x, p.y, p.w, p.h), (-25.0, 0.0, 100.0, 50.0));
    let p = Placement::cover((100, 200), (50, 50));
    assert_eq!((p.x, p.y, p.w, p.h), (0.0, -25.0, 50.0, 100.0));
}

/// An 8×4 picture of `px` in `format`; GIF is paletted, so the first of two
/// frames is `px` and the second blue.
fn still(format: ImageFormat, px: [u8; 3]) -> Vec<u8> {
    let image = RgbImage::from_pixel(8, 4, Rgb(px));
    let mut out = Cursor::new(Vec::new());
    if format == ImageFormat::Gif {
        let frame = |px: [u8; 3]| {
            image::Frame::new(
                image::DynamicImage::ImageRgb8(RgbImage::from_pixel(8, 4, Rgb(px))).to_rgba8(),
            )
        };
        image::codecs::gif::GifEncoder::new(&mut out)
            .encode_frames(vec![frame(px), frame([0, 0, 255])])
            .expect("encode the gif");
    } else {
        image::DynamicImage::ImageRgb8(image)
            .write_to(&mut out, format)
            .expect("encode the fixture");
    }
    out.into_inner()
}

fn close(px: &[u8], want: [u8; 3]) -> bool {
    px.iter().zip(want).all(|(&a, b)| a.abs_diff(b) <= 40)
}

#[test]
fn gif_bmp_ico_tiff_decode_first_frame() {
    let dir = Dir::new();
    let want = [255, 0, 0];
    for (name, format) in [
        ("a.gif", ImageFormat::Gif),
        ("b.bmp", ImageFormat::Bmp),
        ("c.ico", ImageFormat::Ico),
        ("d.tif", ImageFormat::Tiff),
        ("e.TIFF", ImageFormat::Tiff),
    ] {
        let path = dir.file(name, &still(format, want));
        let thumb = timed(&path, 64).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((thumb.width, thumb.height), (8, 4), "{name}");
        assert!(
            close(&thumb.rgba[..3], want),
            "{name}: {:?}",
            &thumb.rgba[..4]
        );
        let fitted =
            decode_fitted_file(&path, (100, 100)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((fitted.width, fitted.height), (8, 4), "{name}");
        assert_eq!(fitted.rgba.len(), 8 * 4 * 4, "{name}");
        let cover = decode_cover_file(&path, (16, 16)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((cover.width, cover.height), (16, 16), "{name}");
    }
}

#[test]
fn an_ico_holding_a_bitmap_decodes() {
    // One 2×2 32-bit entry: the bottom row red, the top row blue (bottom-up).
    let mut dib = Vec::new();
    for value in [40u32, 2, 4, 1 | (32 << 16), 0, 0, 0, 0, 0, 0] {
        dib.extend_from_slice(&value.to_le_bytes());
    }
    dib.extend_from_slice(&[
        0, 0, 255, 255, 0, 0, 255, 255, 255, 0, 0, 255, 255, 0, 0, 255,
    ]);
    dib.extend_from_slice(&[0; 8]);
    let mut ico = vec![0, 0, 1, 0, 1, 0, 2, 2, 0, 0, 1, 0, 32, 0];
    ico.extend_from_slice(&(dib.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&dib);
    let dir = Dir::new();
    let thumb = timed(&dir.file("bmp.ico", &ico), 64).expect("decode");
    assert_eq!((thumb.width, thumb.height), (2, 2));
    assert!(
        close(&thumb.rgba[..3], [0, 0, 255]),
        "{:?}",
        &thumb.rgba[..4]
    );
}

#[test]
fn hostile_gif_and_bmp_headers_fail_fast() {
    let dir = Dir::new();
    let mut gif = b"GIF89a".to_vec();
    gif.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0x3B]);
    let mut bmp = b"BM".to_vec();
    for value in [
        70_000u32,
        0,
        54,
        40,
        60_000,
        60_000,
        1 | (24 << 16),
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        bmp.extend_from_slice(&value.to_le_bytes());
    }
    for (name, bytes) in [("g.gif", gif), ("b.bmp", bmp)] {
        let path = dir.file(name, &bytes);
        assert!(timed(&path, 64).is_err(), "{name}");
        assert!(decode_fitted_file(&path, (64, 64)).is_err(), "{name}");
    }
}

#[test]
fn fitted_keeps_aspect_never_enlarges_and_checks_the_target() {
    let dir = Dir::new();
    let wide = dir.file("wide.png", &encoded(400, 100, ImageFormat::Png));
    let size = |max| decode_fitted_file(&wide, max).map(|d| (d.width, d.height));
    assert_eq!(size((100, 100)).expect("width-limited"), (100, 25));
    assert_eq!(size((300, 10)).expect("height-limited"), (40, 10));
    assert_eq!(size((900, 900)).expect("never enlarged"), (400, 100));
    for max in [(0, 10), (10, 0), (8_193, 10), (8_192, 8_192)] {
        assert!(
            matches!(size(max), Err(DecodeError::InvalidTarget { .. })),
            "{max:?}"
        );
    }
    // The wallpaper's decoder still takes only its three formats.
    let gif = dir.file("a.gif", &still(ImageFormat::Gif, [255, 0, 0]));
    assert!(celestina_image::decode_placed(&gif, (8, 4), Placement::whole).is_err());
}

/// A grey PNG of `w`×`h`: a large picture that stays small on disk.
fn grey_png(w: u32, h: u32) -> Vec<u8> {
    let image = image::GrayImage::from_pixel(w, h, image::Luma([90]));
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageLuma8(image)
        .write_to(&mut out, ImageFormat::Png)
        .expect("encode the fixture");
    out.into_inner()
}

#[test]
fn a_photo_over_16_mp_still_gets_a_thumbnail_and_a_cover() {
    // 4100 x 4100 is 16.8 MP: a phone photo is bigger, and the grid shows it.
    let dir = Dir::new();
    let path = dir.file("big.png", &grey_png(4_100, 4_100));
    let thumb = decode_thumbnail_file(&path, 64).expect("thumbnail");
    assert_eq!((thumb.width, thumb.height), (64, 64));
    assert_eq!(thumb.source_px, (4_100, 4_100));
    let cover = decode_cover_file(&path, (320, 180)).expect("cover");
    assert_eq!((cover.width, cover.height), (320, 180));
}

#[test]
fn a_png_in_an_ico_entry_is_never_sniffed_past_its_declared_length() {
    // The entry declares 0 bytes but points at a PNG: the icon decoder would
    // read the PNG anyway, outside the PNG bounds.
    let png = encoded(4, 4, ImageFormat::Png);
    for declared in [0u32, 3, 7] {
        let mut ico = vec![0, 0, 1, 0, 1, 0, 4, 4, 0, 0, 1, 0, 32, 0];
        ico.extend_from_slice(&declared.to_le_bytes());
        ico.extend_from_slice(&22u32.to_le_bytes());
        ico.extend_from_slice(&png);
        let dir = Dir::new();
        let path = dir.file("short.ico", &ico);
        let error = decode_thumbnail_file(&path, 64).expect_err("refused");
        assert!(
            format!("{error:?}").contains("PNG entry shorter than its signature"),
            "declared length {declared}: refused by the module, not the icon decoder: {error:?}"
        );
    }
}

#[test]
fn a_full_decode_keeps_every_pixel_and_goes_past_the_output_buffer_bound() {
    let dir = Dir::new();
    // 6000 x 5600 is 33.6 MP: a fitted target of that size is refused
    // (over an 8K output), the editor's own-size read is not.
    let path = dir.file("big.png", &grey_png(6_000, 5_600));
    assert!(matches!(
        decode_fitted_file(&path, (6_000, 5_600)),
        Err(DecodeError::InvalidTarget { .. })
    ));
    let full = decode_full_file(&path).expect("full");
    assert_eq!((full.width, full.height), (6_000, 5_600));
    assert_eq!(full.source_px, (6_000, 5_600));
    assert_eq!(full.rgba.len(), 6_000 * 5_600 * 4);
    assert_eq!(&full.rgba[..4], [90, 90, 90, 255]);
    assert_eq!(measure_still_file(&path).expect("size"), (6_000, 5_600));

    // Every pixel is the file's: no resampling at the identity.
    let mut image = RgbImage::new(5, 3);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        *pixel = Rgb([(x * 50) as u8, (y * 90) as u8, ((x + y) * 20) as u8]);
    }
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image.clone())
        .write_to(&mut png, ImageFormat::Png)
        .expect("encode");
    let full = decode_full_file(&dir.file("p.png", &png.into_inner())).expect("full");
    for (x, y, pixel) in image.enumerate_pixels() {
        let at = ((y * 5 + x) * 4) as usize;
        assert_eq!(&full.rgba[at..at + 4], [pixel[0], pixel[1], pixel[2], 255]);
    }
}
