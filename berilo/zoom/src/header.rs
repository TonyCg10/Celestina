//! A picture's size by its file header (PNG, JPEG, GIF, WebP), read before anything decodes it. The bytes are hostile.

/// What the first bytes of an answer say it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Header {
    /// A picture and its stored size; a JPEG may be shown on its side.
    Sized(u32, u32),
    /// A container (AVIF, HEIC) whose header does not bound what its decoder
    /// allocates: never decoded.
    Unbounded,
    /// No picture a page is likely to show.
    Other,
}

fn be16(bytes: &[u8], at: usize) -> Option<u32> {
    let two = bytes.get(at..at.checked_add(2)?)?;
    Some(two.iter().fold(0, |n, b| n << 8 | u32::from(*b)))
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(be16(bytes, at)? << 16 | be16(bytes, at.checked_add(2)?)?)
}

fn le16(bytes: &[u8], at: usize) -> Option<u32> {
    be16(bytes, at).map(|n| (n & 0xff) << 8 | n >> 8)
}

fn le24(bytes: &[u8], at: usize) -> Option<u32> {
    let high = bytes.get(at.checked_add(2)?)?;
    Some(le16(bytes, at)? | u32::from(*high) << 16)
}

fn png(bytes: &[u8]) -> Option<(u32, u32)> {
    (bytes.get(12..16)? == b"IHDR").then_some(())?;
    Some((be32(bytes, 16)?, be32(bytes, 20)?))
}

/// The first frame header; the segments before it are stepped over by their
/// length, so a thumbnail inside one is not read.
fn jpeg(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        let mark = *bytes.get(at + 1)?;
        match mark {
            0xff => at += 1,
            0x01 | 0xd0..=0xd7 => at += 2,
            0xc4 | 0xc8 | 0xcc | 0x02..=0xbf | 0xdb..=0xfe => {
                let length = usize::try_from(be16(bytes, at + 2)?).ok()?;
                at += 2 + length.max(2);
            }
            0xc0..=0xcf => return Some((be16(bytes, at + 7)?, be16(bytes, at + 5)?)),
            _ => return None,
        }
    }
}

/// The larger of the screen and the first frame: a decoder makes room for a
/// frame that does not fit.
fn gif(bytes: &[u8]) -> Option<(u32, u32)> {
    let table = |flags: u8| match flags & 0x80 {
        0 => 0,
        _ => 3usize << ((flags & 7) + 1),
    };
    let screen = (le16(bytes, 6)?, le16(bytes, 8)?);
    let mut at = 13 + table(*bytes.get(10)?);
    loop {
        match *bytes.get(at)? {
            0x2c => {
                let right = le16(bytes, at + 1)? + le16(bytes, at + 5)?;
                let bottom = le16(bytes, at + 3)? + le16(bytes, at + 7)?;
                return Some((screen.0.max(right), screen.1.max(bottom)));
            }
            0x21 => {
                at += 2;
                while *bytes.get(at)? != 0 {
                    at += 1 + usize::from(bytes[at]);
                }
                at += 1;
            }
            _ => return None,
        }
    }
}

fn webp(bytes: &[u8]) -> Option<(u32, u32)> {
    match bytes.get(12..16)? {
        b"VP8X" => Some((1 + le24(bytes, 24)?, 1 + le24(bytes, 27)?)),
        b"VP8 " => {
            (bytes.get(23..26)? == [0x9d, 0x01, 0x2a]).then_some(())?;
            Some((le16(bytes, 26)? & 0x3fff, le16(bytes, 28)? & 0x3fff))
        }
        b"VP8L" => {
            (*bytes.get(20)? == 0x2f).then_some(())?;
            let bits = le16(bytes, 21)? | le16(bytes, 23)? << 16;
            Some((1 + (bits & 0x3fff), 1 + (bits >> 14 & 0x3fff)))
        }
        _ => None,
    }
}

/// Reads what `bytes` are.
pub fn header(bytes: &[u8]) -> Header {
    if bytes.get(4..8) == Some(b"ftyp") {
        return Header::Unbounded;
    }
    let size = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(bytes)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        jpeg(bytes)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        gif(bytes)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        webp(bytes)
    } else {
        None
    };
    match size {
        Some((w, h)) if w > 0 && h > 0 => Header::Sized(w, h),
        _ => Header::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_of(w: u32, h: u32) -> Vec<u8> {
        let mut file = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        file.extend(w.to_be_bytes());
        file.extend(h.to_be_bytes());
        file
    }

    #[test]
    fn each_kind_of_file_gives_its_size() {
        assert_eq!(header(&png_of(800, 70_000)), Header::Sized(800, 70_000));
        // An APP1 that holds another frame header, a fill byte, then a
        // progressive frame of 640 × 360.
        let jpeg = b"\xff\xd8\xff\xe1\x00\x0b\xff\xc0\x00\x0b\x08\x00\x01\x00\x01\xff\xff\xc2\x00\x11\x08\x01\x68\x02\x80\x03";
        assert_eq!(header(jpeg), Header::Sized(640, 360));
        // A screen of 2 × 2, no table, an extension, a frame of 300 × 1 at 4.
        let gif = b"GIF89a\x02\0\x02\0\0\0\0\x21\xf9\x04\0\0\0\0\0\x2c\x04\0\0\0\x2c\x01\x01\0\0";
        assert_eq!(header(gif), Header::Sized(304, 2));
        let lossy = b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0\0\0\0\x9d\x01\x2a\x80\x02\x68\x01";
        assert_eq!(header(lossy), Header::Sized(640, 360));
        let lossless = b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2f\x7f\xc2\x59\x00";
        assert_eq!(header(lossless), Header::Sized(640, 360));
        let extended = b"RIFF\0\0\0\0WEBPVP8X\0\0\0\0\0\0\0\0\x7f\x02\0\x67\x01\0";
        assert_eq!(header(extended), Header::Sized(640, 360));
        assert_eq!(header(b"\0\0\0\x1cftypavif"), Header::Unbounded);
    }

    #[test]
    fn what_is_cut_or_no_picture_has_no_size() {
        for bytes in [
            &b""[..],
            b"<!doctype html>",
            b"<svg xmlns='http://www.w3.org/2000/svg'/>",
            b"\xff\xd8",
            b"\xff\xd8\xff\xd9",
            b"\xff\xd8\xff\xe1\xff\xff\0",
            b"GIF89a\x02\0\x02\0\xf7\0\0",
            b"GIF89a\x02\0\x02\0\0\0\0\x21\xf9\xff",
            b"RIFF\0\0\0\0WEBPVP8X",
            b"RIFF\0\0\0\0WEBPALPH\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
        ] {
            assert_eq!(header(bytes), Header::Other, "{bytes:?}");
        }
        assert_eq!(header(&png_of(0, 4)), Header::Other);
        assert_eq!(header(&png_of(4, 4)[..20]), Header::Other);
    }
}
