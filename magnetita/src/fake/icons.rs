//! The scripted phone's app icons: tiny generated PNGs (a gradient rounded
//! square with a white shape), no third-party art. Some apps have none, so a
//! screenshot shows an icon beside an initial.

/// The icon side the real phone sends at.
const SIDE: u32 = 96;
const CORNER: f32 = 22.0;

#[derive(Clone, Copy)]
enum Shape {
    Disc,
    Ring,
    Bars,
    Diamond,
    Play,
}

/// The script's icons: package, top colour, bottom colour, shape. Packages
/// not here have no icon.
const ICONS: [(&str, [u8; 3], [u8; 3], Shape); 7] = [
    (
        "com.whatsapp",
        [0x4c, 0xd9, 0x64],
        [0x12, 0x8c, 0x4a],
        Shape::Disc,
    ),
    (
        "com.instagram.android",
        [0xf5, 0x85, 0x29],
        [0xc1, 0x35, 0x84],
        Shape::Ring,
    ),
    (
        "com.google.android.gm",
        [0xea, 0x43, 0x35],
        [0xb3, 0x1b, 0x1b],
        Shape::Diamond,
    ),
    (
        "com.spotify.music",
        [0x1e, 0xd7, 0x60],
        [0x0e, 0x7a, 0x38],
        Shape::Bars,
    ),
    (
        "com.google.android.apps.maps",
        [0x4a, 0x90, 0xe2],
        [0x1c, 0x5f, 0xb8],
        Shape::Diamond,
    ),
    (
        "com.android.chrome",
        [0xfb, 0xbc, 0x05],
        [0xe0, 0x6c, 0x00],
        Shape::Ring,
    ),
    (
        "com.google.android.youtube",
        [0xff, 0x4e, 0x45],
        [0xc4, 0x14, 0x14],
        Shape::Play,
    ),
];

/// The version the script reports for every icon.
pub const VERSION: u64 = 1;

/// The PNG of `package`'s icon, when the script gives it one.
pub fn png_of(package: &str) -> Option<Vec<u8>> {
    let (_, top, bottom, shape) = ICONS.iter().find(|(name, ..)| *name == package)?;
    Some(encode(&paint(*top, *bottom, *shape)))
}

/// Straight RGBA, `SIDE` × `SIDE`.
fn paint(top: [u8; 3], bottom: [u8; 3], shape: Shape) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    let half = SIDE as f32 / 2.0;
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (px, py) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
            let t = y as f32 / (SIDE - 1) as f32;
            let mix = |k: usize| f32::from(top[k]) * (1.0 - t) + f32::from(bottom[k]) * t;
            let ink = glyph(shape, px, py);
            let channel = |k: usize| mix(k) * (1.0 - ink) + 255.0 * ink;
            let coverage = (0.5 - rounded_box(px, py, half - 1.0, CORNER)).clamp(0.0, 1.0);
            rgba.extend_from_slice(&[
                channel(0).round() as u8,
                channel(1).round() as u8,
                channel(2).round() as u8,
                (coverage * 255.0).round() as u8,
            ]);
        }
    }
    rgba
}

/// The signed distance to a rounded square of half side `half`.
fn rounded_box(x: f32, y: f32, half: f32, radius: f32) -> f32 {
    let (qx, qy) = (x.abs() - (half - radius), y.abs() - (half - radius));
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

/// How much white the shape adds at `(x, y)` from the centre, 0 to 1.
fn glyph(shape: Shape, x: f32, y: f32) -> f32 {
    let edge = |d: f32| (0.5 - d).clamp(0.0, 1.0);
    match shape {
        Shape::Disc => edge(x.hypot(y) - 24.0),
        Shape::Ring => edge((x.hypot(y) - 24.0).abs() - 6.0),
        Shape::Bars => {
            let bar = |centre: f32, half_height: f32| {
                edge(((x - centre).abs() - 5.0).max(y.abs() - half_height))
            };
            bar(-16.0, 14.0).max(bar(0.0, 24.0)).max(bar(16.0, 18.0))
        }
        Shape::Diamond => edge((x.abs() + y.abs() - 28.0) * 0.7),
        Shape::Play => edge(((-x - 14.0).max(x * 0.5 + y.abs() - 6.0)).max(-1.0) * 0.8),
    }
}

/// A PNG of straight RGBA with stored (uncompressed) deflate blocks: the
/// pictures are tiny, and no encoder is a dependency of the window.
fn encode(rgba: &[u8]) -> Vec<u8> {
    let row = (SIDE * 4) as usize;
    let mut raw = Vec::with_capacity(rgba.len() + SIDE as usize);
    for line in rgba.chunks(row) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(0xffff).collect();
    for (at, block) in blocks.iter().enumerate() {
        let last = at + 1 == blocks.len();
        zlib.push(u8::from(last));
        zlib.extend_from_slice(&(block.len() as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut header = Vec::new();
    header.extend_from_slice(&SIDE.to_be_bytes());
    header.extend_from_slice(&SIDE.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    png
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let from = png.len();
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    let crc = crc32(&png[from..]);
    png.extend_from_slice(&crc.to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in data {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scripted_icons_decode_and_the_others_are_absent() {
        for (package, ..) in ICONS {
            let png = png_of(package).unwrap_or_default();
            let icon = celestina_image::decode_png_icon(&png, 96);
            assert!(icon.is_ok(), "{package}");
            let Ok(icon) = icon else { continue };
            assert_eq!((icon.width, icon.height), (96, 96));
            // The corner is transparent, the middle is not.
            assert_eq!(icon.rgba[3], 0, "{package}");
            let middle = ((48 * 96 + 48) * 4 + 3) as usize;
            assert_eq!(icon.rgba[middle], 255, "{package}");
            assert!(png.len() <= 64 * 1024, "{package}");
        }
        assert!(png_of("com.android.settings").is_none());
        assert!(png_of("org.example.gestor").is_none());
    }
}
