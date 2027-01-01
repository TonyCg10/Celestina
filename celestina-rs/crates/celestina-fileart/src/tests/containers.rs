//! Fixtures built in code for documents, packages and AppImage; PDF and SVG
//! are in `tests/worker.rs`.

use std::io::Write;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::*;

const GREEN: [u8; 4] = [0, 255, 0, 255];

fn zipped(members: &[(&str, &[u8])]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in members {
        zip.start_file(*name, options)?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// A colour survives JPEG and resampling only roughly.
fn near(found: Option<[u8; 4]>, wanted: [u8; 4]) -> bool {
    found.is_some_and(|found| found.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 8))
}

fn jpeg(colour: [u8; 4]) -> Result<Vec<u8>, image::ImageError> {
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(RgbaImage::from_pixel(32, 32, Rgba(colour)))
        .into_rgb8()
        .write_to(&mut bytes, ImageFormat::Jpeg)?;
    Ok(bytes.into_inner())
}

fn webp_lossless(colour: [u8; 4]) -> Result<Vec<u8>, image::ImageError> {
    let mut bytes = Cursor::new(Vec::new());
    RgbaImage::from_pixel(32, 32, Rgba(colour)).write_to(&mut bytes, ImageFormat::WebP)?;
    Ok(bytes.into_inner())
}

#[test]
fn documents_show_their_thumbnail() -> Test {
    let scratch = Scratch::new()?;
    let red = png(32, 32, RED)?;
    let odt = scratch.write("a.odt", &zipped(&[("Thumbnails/thumbnail.png", &red)])?)?;
    assert_eq!(scratch.centre(&odt)?, Some(RED));
    let docx = scratch.write(
        "a.DOCX",
        &zipped(&[("docProps/thumbnail.jpeg", &jpeg(BLUE)?)])?,
    )?;
    assert!(near(scratch.centre(&docx)?, BLUE));
    let bare = scratch.write("b.xlsx", &zipped(&[("xl/workbook.xml", b"<x/>")])?)?;
    assert_eq!(scratch.centre(&bare)?, None);
    Ok(())
}

/// Another crate of the same binary may enable more decoders in `zip`; a
/// thumbnail, made just by opening a folder, never runs them.
#[test]
fn a_member_packed_any_other_way_is_not_decoded() -> Test {
    let scratch = Scratch::new()?;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Bzip2);
    zip.start_file("Thumbnails/thumbnail.png", options)?;
    zip.write_all(&png(32, 32, RED)?)?;
    let odt = scratch.write("a.odt", &zip.finish()?.into_inner())?;
    assert_eq!(scratch.centre(&odt)?, None);
    Ok(())
}

#[test]
fn an_epub_shows_the_cover_its_package_names() -> Test {
    let scratch = Scratch::new()?;
    let container =
        br#"<container><rootfiles><rootfile full-path="OPS/book.opf"/></rootfiles></container>"#;
    let images = [
        ("OPS/img/other one.png", png(16, 16, RED)?),
        ("OPS/img/the cover.png", png(16, 16, BLUE)?),
    ];
    let new_style = r#"<package><manifest>
        <item id="a" href="img/other%20one.png"/>
        <item id="b" href="img/the%20cover.png" properties="nav cover-image"/>
        </manifest></package>"#;
    let old_style = r#"<package><metadata><meta name="cover" content="b"/></metadata><manifest>
        <item id="a" href="img/other%20one.png"/>
        <item id="b" href="./img/../img/the%20cover.png"/>
        </manifest></package>"#;
    for package in [new_style, old_style] {
        let book = zipped(&[
            ("META-INF/container.xml", container),
            ("OPS/book.opf", package.as_bytes()),
            (images[0].0, &images[0].1),
            (images[1].0, &images[1].1),
        ])?;
        let path = scratch.write("a.epub", &book)?;
        assert_eq!(scratch.centre(&path)?, Some(BLUE));
    }
    Ok(())
}

#[test]
fn a_comic_shows_its_first_page_by_name() -> Test {
    let scratch = Scratch::new()?;
    let book = zipped(&[
        ("pages/02.png", &png(16, 16, BLUE)?),
        ("__MACOSX/00.png", &png(16, 16, BLUE)?),
        ("pages/.00.png", &png(16, 16, BLUE)?),
        ("pages/01.png", &png(16, 16, RED)?),
        ("info.txt", b"x"),
    ])?;
    let path = scratch.write("a.cbz", &book)?;
    assert_eq!(scratch.centre(&path)?, Some(RED));
    Ok(())
}

#[test]
fn a_package_shows_its_densest_whole_launcher_icon() -> Test {
    let scratch = Scratch::new()?;
    let red = png(16, 16, RED)?;
    let blue = png(16, 16, BLUE)?;
    let green = png(16, 16, GREEN)?;
    let package = zipped(&[
        ("res/mipmap-mdpi-v4/ic_launcher.png", &red),
        ("res/mipmap-xxhdpi-v4/ic_launcher.png", &blue),
        // Denser, but a layer or a different icon altogether.
        ("res/mipmap-xxxhdpi-v4/ic_launcher_foreground.png", &green),
        ("res/mipmap-xxxhdpi-v4/ic_launcher_background.png", &green),
        // The densest of all, in the coding no decoder here accepts.
        (
            "res/mipmap-xxxhdpi-v4/ic_launcher.webp",
            &webp_lossless(GREEN)?,
        ),
        ("res/drawable-xxxhdpi/banner.png", &green),
    ])?;
    let path = scratch.write("a.apk", &package)?;
    assert_eq!(scratch.centre(&path)?, Some(BLUE));

    let layers = zipped(&[
        ("res/mipmap-hdpi/ic_launcher_foreground.png", &green),
        ("res/mipmap-hdpi/ic_launcher_background.png", &red),
    ])?;
    let path = scratch.write("b.apk", &layers)?;
    assert_eq!(scratch.centre(&path)?, Some(GREEN));
    Ok(())
}

#[derive(Clone, Copy)]
enum Pack {
    Stored,
    Gzip,
    Xz,
    Zstd,
}

impl Pack {
    fn id(self) -> u16 {
        match self {
            Pack::Stored | Pack::Gzip => 1,
            Pack::Xz => 4,
            Pack::Zstd => 6,
        }
    }

    /// The bytes and whether they are compressed.
    fn pack(self, bytes: &[u8]) -> std::io::Result<(Vec<u8>, bool)> {
        Ok(match self {
            Pack::Stored => (bytes.to_vec(), false),
            Pack::Gzip => {
                let mut out =
                    flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                out.write_all(bytes)?;
                (out.finish()?, true)
            }
            Pack::Xz => {
                let mut out =
                    lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(1))?;
                out.write_all(bytes)?;
                (out.finish()?, true)
            }
            Pack::Zstd => (
                ruzstd::encoding::compress_to_vec(
                    bytes,
                    ruzstd::encoding::CompressionLevel::Fastest,
                ),
                true,
            ),
        })
    }

    fn metadata(self, bytes: &[u8]) -> std::io::Result<Vec<u8>> {
        let (body, packed) = self.pack(bytes)?;
        let head = body.len() as u16 | if packed { 0 } else { 0x8000 };
        let mut block = head.to_le_bytes().to_vec();
        block.extend(body);
        Ok(block)
    }
}

enum Entry<'a> {
    Link(&'a str),
    File(&'a [u8]),
    Folder(Vec<(&'a str, Entry<'a>)>),
}

#[derive(Default)]
struct Squash {
    data: Vec<u8>,
    inodes: Vec<u8>,
    listings: Vec<u8>,
    fragments: Vec<(u64, u32)>,
}

impl Squash {
    /// Writes `entry` and gives its inode type and offset.
    fn add(&mut self, entry: &Entry<'_>, pack: Pack) -> std::io::Result<(u16, u16)> {
        let mut body = Vec::new();
        let kind: u16 = match entry {
            Entry::Link(target) => {
                body.extend(1u32.to_le_bytes());
                body.extend((target.len() as u32).to_le_bytes());
                body.extend(target.as_bytes());
                3
            }
            Entry::File(content) => {
                // Whole blocks of 4096, the tail in a fragment.
                let start = 96 + self.data.len() as u32;
                let mut sizes = Vec::new();
                let mut chunks = content.chunks_exact(4096);
                for chunk in &mut chunks {
                    sizes.extend(self.block(chunk, pack)?.to_le_bytes());
                }
                let mut fragment = u32::MAX;
                if !chunks.remainder().is_empty() {
                    let at = 96 + self.data.len() as u64;
                    let size = self.block(chunks.remainder(), pack)?;
                    fragment = self.fragments.len() as u32;
                    self.fragments.push((at, size));
                }
                for word in [start, fragment, 0, content.len() as u32] {
                    body.extend(word.to_le_bytes());
                }
                body.extend(sizes);
                2
            }
            Entry::Folder(entries) => {
                let mut listing = Vec::new();
                for (name, child) in entries {
                    let (kind, offset) = self.add(child, pack)?;
                    for word in [0u32, 0, 1] {
                        listing.extend(word.to_le_bytes());
                    }
                    for half in [offset, 0, kind, name.len() as u16 - 1] {
                        listing.extend(half.to_le_bytes());
                    }
                    listing.extend(name.as_bytes());
                }
                let offset = self.listings.len() as u16;
                body.extend(0u32.to_le_bytes());
                body.extend(2u32.to_le_bytes());
                body.extend((listing.len() as u16 + 3).to_le_bytes());
                body.extend(offset.to_le_bytes());
                body.extend(1u32.to_le_bytes());
                self.listings.extend(listing);
                1
            }
        };
        let offset = self.inodes.len() as u16;
        self.inodes.extend(kind.to_le_bytes());
        self.inodes.extend([0; 14]);
        self.inodes.extend(body);
        Ok((kind, offset))
    }

    /// Appends a data block, giving its size word.
    fn block(&mut self, bytes: &[u8], pack: Pack) -> std::io::Result<u32> {
        // As mksquashfs does: stored as it is unless it shrinks.
        let (mut body, mut packed) = pack.pack(bytes)?;
        if body.len() >= bytes.len() {
            (body, packed) = (bytes.to_vec(), false);
        }
        let size = body.len() as u32 | if packed { 0 } else { 1 << 24 };
        self.data.extend(body);
        Ok(size)
    }
}

fn squashfs(root: Vec<(&str, Entry<'_>)>, pack: Pack) -> std::io::Result<Vec<u8>> {
    let mut built = Squash::default();
    let (_, root) = built.add(&Entry::Folder(root), pack)?;
    let inode_table = 96 + built.data.len() as u64;
    let mut tail = pack.metadata(&built.inodes)?;
    let directory_table = inode_table + tail.len() as u64;
    tail.extend(pack.metadata(&built.listings)?);
    let entries_at = inode_table + tail.len() as u64;
    let mut entries = Vec::new();
    for (at, size) in &built.fragments {
        entries.extend(at.to_le_bytes());
        entries.extend(size.to_le_bytes());
        entries.extend([0; 4]);
    }
    if !entries.is_empty() {
        tail.extend(pack.metadata(&entries)?);
    }
    let fragment_table = inode_table + tail.len() as u64;
    tail.extend(entries_at.to_le_bytes());

    let mut file = b"hsqs".to_vec();
    for word in [0, 0, 4096, built.fragments.len() as u32] {
        file.extend(word.to_le_bytes());
    }
    for half in [pack.id(), 12, 0, 0, 4, 0] {
        file.extend(half.to_le_bytes());
    }
    let end = inode_table + tail.len() as u64;
    for long in [
        u64::from(root),
        end,
        0,
        0,
        inode_table,
        directory_table,
        fragment_table,
        0,
    ] {
        file.extend(long.to_le_bytes());
    }
    file.extend(built.data);
    file.extend(tail);
    Ok(file)
}

/// An ELF header with no sections, the image right after it.
fn app_image(payload: &[u8]) -> Vec<u8> {
    let mut file = vec![0u8; 64];
    file[..6].copy_from_slice(b"\x7fELF\x02\x01");
    file[8..11].copy_from_slice(b"AI\x02");
    file[0x28..0x30].copy_from_slice(&64u64.to_le_bytes());
    file[0x3a..0x3c].copy_from_slice(&64u16.to_le_bytes());
    file.extend_from_slice(payload);
    file
}

/// A picture too noisy to compress, over several blocks.
fn noisy() -> Result<Vec<u8>, image::ImageError> {
    let mut bytes = Cursor::new(Vec::new());
    let mut state = 7u32;
    RgbaImage::from_fn(96, 96, |x, y| {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        if (32..64).contains(&x) && (32..64).contains(&y) {
            Rgba(BLUE)
        } else {
            Rgba([
                (state >> 8) as u8,
                (state >> 16) as u8,
                (state >> 24) as u8,
                255,
            ])
        }
    })
    .write_to(&mut bytes, ImageFormat::Png)?;
    Ok(bytes.into_inner())
}

#[test]
fn an_appimage_shows_its_dir_icon_in_every_compression() -> Test {
    let scratch = Scratch::new()?;
    let icon = noisy()?;
    assert!(icon.len() > 8192);
    let small = png(16, 16, RED)?;
    for pack in [Pack::Stored, Pack::Gzip, Pack::Xz, Pack::Zstd] {
        let image = squashfs(vec![(".DirIcon", Entry::File(&icon))], pack)?;
        let path = scratch.write("a.AppImage", &app_image(&image))?;
        assert_eq!(scratch.centre(&path)?, Some(BLUE), "{}", pack.id());

        let linked = squashfs(
            vec![
                (".DirIcon", Entry::Link("usr/./../usr/app.png")),
                ("usr", Entry::Folder(vec![("app.png", Entry::File(&small))])),
            ],
            pack,
        )?;
        let path = scratch.write("b.appimage", &app_image(&linked))?;
        assert_eq!(scratch.centre(&path)?, Some(RED));
    }
    Ok(())
}

#[test]
fn an_appimage_follows_one_link_and_stays_inside() -> Test {
    let scratch = Scratch::new()?;
    let small = png(16, 16, RED)?;
    let outside = scratch.write("outside.png", &small)?;
    let outside = outside.display().to_string();
    for root in [
        vec![
            (".DirIcon", Entry::Link("a.png")),
            ("a.png", Entry::Link("b.png")),
            ("b.png", Entry::File(&small)),
        ],
        vec![(".DirIcon", Entry::Link(&outside))],
        vec![(".DirIcon", Entry::Link(".DirIcon"))],
        vec![("app.png", Entry::File(&small))],
    ] {
        let image = squashfs(root, Pack::Stored)?;
        let path = scratch.write("a.AppImage", &app_image(&image))?;
        assert_eq!(scratch.centre(&path)?, None);
    }
    Ok(())
}

#[test]
fn malformed_containers_give_nothing_and_never_panic() -> Test {
    let scratch = Scratch::new()?;
    let red = png(16, 16, RED)?;
    let zip = zipped(&[("Thumbnails/thumbnail.png", &red)])?;
    let image = app_image(&squashfs(
        vec![
            (".DirIcon", Entry::Link("a.png")),
            ("a.png", Entry::File(&red)),
        ],
        Pack::Stored,
    )?);
    for (name, whole) in [("a.odt", zip), ("a.AppImage", image)] {
        for length in 0..whole.len() {
            let path = scratch.write(name, &whole[..length])?;
            let _ = scratch.art(&path, 16)?;
        }
        for at in (0..whole.len().saturating_sub(4)).step_by(2) {
            for value in [[0xf0, 0xff, 0xff, 0xff], [0; 4]] {
                let mut lying = whole.clone();
                lying[at..at + 4].copy_from_slice(&value);
                let path = scratch.write(name, &lying)?;
                let _ = scratch.art(&path, 16)?;
            }
        }
        let garbage = scratch.write(name, &[0x5a; 512])?;
        assert_eq!(scratch.art(&garbage, 16)?, None, "{name}");
    }
    Ok(())
}
