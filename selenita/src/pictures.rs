//! The pictures Selenita shows small (preview, history), a tall full-page capture included: a PNG over `celestina-image`'s wallpaper bounds is scaled down row by row, and the file is only read.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use celestina_app::pictures::{decode_file, Decoded, Loader};

/// The bounds of `celestina-image`'s wallpaper decode: only a picture over
/// them is scaled here; any other file it refuses stays refused.
const ORDINARY_SIDE: u32 = 8_192;
const ORDINARY_PIXELS: u64 = 40_000_000;

/// The widest and tallest capture read (a row is held whole), its pixels (the
/// work of one decode) and its file.
const MAX_WIDTH: u32 = 16_384;
const MAX_HEIGHT: u32 = 65_536;
const MAX_PIXELS: u64 = 256_000_000;
const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// A loader of up to `decoders` pictures at once that also takes a tall
/// capture.
pub fn loader(decoders: usize) -> Loader {
    Loader::with_decode(decoders, decode)
}

/// `path` covered into `target`, centred and cropped. `None` when it cannot
/// be read within its bounds.
pub fn decode(path: &Path, target: (u32, u32)) -> Option<Decoded> {
    decode_file(path, target).or_else(|| tall(path, target))
}

/// The first and one past the last source pixel of output pixel `index`, of
/// `count` that share `length` pixels starting at `start`.
fn span(index: u32, count: u32, start: f64, length: f64, limit: u32) -> (u32, u32) {
    let edge = |index: u32| start + length * f64::from(index) / f64::from(count);
    let first = (edge(index) as u32).min(limit - 1);
    let end = (edge(index + 1) as u32).clamp(first + 1, limit);
    (first, end)
}

/// A PNG over the wallpaper bounds, box averaged into `target` while it is
/// read, so one row and the small picture are all it holds.
fn tall(path: &Path, (out_w, out_h): (u32, u32)) -> Option<Decoded> {
    // A pipe or a device is refused before it is opened.
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES || out_w == 0 || out_h == 0 {
        return None;
    }
    let mut decoder = png::Decoder::new(BufReader::new(File::open(path).ok()?));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    let (width, height, interlaced) = (info.width, info.height, info.interlaced);
    let pixels = u64::from(width) * u64::from(height);
    let ordinary = width <= ORDINARY_SIDE && height <= ORDINARY_SIDE && pixels <= ORDINARY_PIXELS;
    // An interlaced file's rows are not the picture's rows.
    if ordinary || interlaced || width > MAX_WIDTH || height > MAX_HEIGHT || pixels > MAX_PIXELS {
        return None;
    }
    let channels = reader.output_color_type().0.samples();

    let scale = (f64::from(out_w) / f64::from(width)).max(f64::from(out_h) / f64::from(height));
    let (crop_w, crop_h) = (f64::from(out_w) / scale, f64::from(out_h) / scale);
    let left = (f64::from(width) - crop_w) / 2.0;
    let top = (f64::from(height) - crop_h) / 2.0;
    let columns: Vec<(u32, u32)> = (0..out_w)
        .map(|x| span(x, out_w, left, crop_w, width))
        .collect();

    let mut rgba = Vec::with_capacity(out_w as usize * out_h as usize * 4);
    let mut row: Vec<u8> = Vec::new();
    // The rows read so far; `row` is the last of them.
    let mut read = 0;
    let mut sums = vec![[0u64; 3]; out_w as usize];
    for y in 0..out_h {
        let (first, end) = span(y, out_h, top, crop_h, height);
        sums.fill([0; 3]);
        for wanted in first..end {
            while read <= wanted {
                let next = reader.next_row().ok()??;
                if read >= first {
                    row.clear();
                    row.extend_from_slice(next.data());
                }
                read += 1;
            }
            for (sum, &(from, to)) in sums.iter_mut().zip(&columns) {
                let bytes = row.get(from as usize * channels..to as usize * channels)?;
                for pixel in bytes.chunks_exact(channels) {
                    // Grey or colour, and over black where it is clear.
                    let alpha = match channels {
                        2 | 4 => u64::from(pixel[channels - 1]),
                        _ => 255,
                    };
                    for (index, total) in sum.iter_mut().enumerate() {
                        let value = pixel[if channels < 3 { 0 } else { index }];
                        *total += u64::from(value) * alpha / 255;
                    }
                }
            }
        }
        for (sum, &(from, to)) in sums.iter().zip(&columns) {
            let count = u64::from(to - from) * u64::from(end - first);
            rgba.extend(sum.map(|total| (total / count) as u8));
            rgba.push(255);
        }
    }
    Some(Decoded {
        rgba,
        size: (out_w, out_h),
    })
}

#[cfg(test)]
mod tests {
    use std::io::BufWriter;

    use super::*;

    /// A capture 96 wide and 16 000 tall, red above the middle and blue
    /// below.
    fn write_tall(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let (width, height) = (96u32, 16_000u32);
        let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let pixels: Vec<u8> = (0..height)
            .flat_map(|y| {
                let colour = if y < height / 2 {
                    [255, 0, 0]
                } else {
                    [0, 0, 255]
                };
                std::iter::repeat_n(colour, width as usize)
            })
            .flatten()
            .collect();
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(())
    }

    #[test]
    fn a_tall_capture_is_scaled_and_left_as_it_was() -> Result<(), Box<dyn std::error::Error>> {
        let path = std::env::temp_dir().join(format!("selenita-tall-{}.png", std::process::id()));
        write_tall(&path)?;
        let before = std::fs::read(&path)?;
        assert!(decode_file(&path, (48, 48)).is_none(), "over the bounds");
        let picture = decode(&path, (48, 48)).ok_or("no picture")?;
        assert_eq!(picture.size, (48, 48));
        assert_eq!(picture.rgba.len(), 48 * 48 * 4);
        // The middle of the page, cropped: its top half red, the rest blue.
        assert_eq!(picture.rgba[..4], [255, 0, 0, 255]);
        assert_eq!(picture.rgba[picture.rgba.len() - 4..], [0, 0, 255, 255]);
        assert_eq!(std::fs::read(&path)?, before);
        std::fs::remove_file(&path)?;
        Ok(())
    }
}
