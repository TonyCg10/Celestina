//! Pictures kept inside ZIP files: document thumbnails (ODF, Office), EPUB
//! covers, the first page of a comic and an APK's launcher icon. Members are
//! read into memory, bounded; nothing is extracted to disk.

use std::cell::Cell;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::rc::Rc;

use celestina_core::atomic_file;
use resvg::usvg::roxmltree;
use zip::{CompressionMethod, ZipArchive};

use crate::{picture, Art, ArtError, MAX_PICTURE_BYTES};

/// Compressed bytes read for one member: a stream may spend any number of
/// them on nothing.
const MAX_MEMBER_READ: u64 = 2 * MAX_PICTURE_BYTES;
/// Bytes read to open an archive: it bounds the central directory.
const MAX_DIRECTORY_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ENTRIES: usize = 65_536;
/// The largest EPUB package description read.
const MAX_XML_BYTES: u64 = 2 * 1024 * 1024;
/// Launcher icons of an APK tried before giving up.
const MAX_CANDIDATES: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Container {
    OpenDocument,
    Office,
    Epub,
    Comic,
    Apk,
}

/// A reader that fails once it has read what it was allowed.
struct Budgeted<R> {
    inner: R,
    left: Rc<Cell<u64>>,
}

impl<R: Read> Read for Budgeted<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buffer)?;
        let left = self.left.get().checked_sub(read as u64);
        self.left
            .set(left.ok_or_else(|| io::Error::other("the archive's directory is too large"))?);
        Ok(read)
    }
}

impl<R: Seek> Seek for Budgeted<R> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.inner.seek(position)
    }
}

struct Archive {
    zip: ZipArchive<BufReader<Budgeted<std::fs::File>>>,
    left: Rc<Cell<u64>>,
}

pub(crate) fn art(path: &Path, side: u32, container: Container) -> Result<Option<Art>, ArtError> {
    let left = Rc::new(Cell::new(MAX_DIRECTORY_BYTES));
    let file = Budgeted {
        inner: atomic_file::open_regular(path).map_err(ArtError::File)?,
        left: Rc::clone(&left),
    };
    let Ok(zip) = ZipArchive::new(BufReader::new(file)) else {
        return Ok(None);
    };
    if zip.len() > MAX_ENTRIES {
        return Ok(None);
    }
    let mut zip = Archive { zip, left };
    let names: &[&str] = match container {
        Container::OpenDocument => &["Thumbnails/thumbnail.png"],
        Container::Office => &["docProps/thumbnail.png", "docProps/thumbnail.jpeg"],
        Container::Epub => return Ok(epub(&mut zip, side)),
        Container::Comic => return Ok(comic(&mut zip, side)),
        Container::Apk => return Ok(apk(&mut zip, side)),
    };
    Ok(names.iter().find_map(|name| shown(&mut zip, name, side)))
}

/// A member's bytes; `None` when missing, encrypted, damaged, over `cap` or
/// neither stored nor deflated: a crate built beside this one may give `zip`
/// more decoders, and opening a folder must not reach them.
fn member(archive: &mut Archive, name: &str, cap: u64) -> Option<Vec<u8>> {
    archive.left.set(MAX_MEMBER_READ);
    let entry = archive.zip.by_name(name).ok()?;
    if !matches!(
        entry.compression(),
        CompressionMethod::Stored | CompressionMethod::Deflated
    ) {
        return None;
    }
    let mut bytes = Vec::new();
    entry.take(cap + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= cap).then_some(bytes)
}

fn shown(zip: &mut Archive, name: &str, side: u32) -> Option<Art> {
    picture::embedded(&member(zip, name, MAX_PICTURE_BYTES)?, side)
}

fn has_extension(name: &str, extensions: &[&str]) -> bool {
    Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|found| extensions.iter().any(|one| found.eq_ignore_ascii_case(one)))
}

/// The first picture by name, past the hidden files archivers add.
fn comic(zip: &mut Archive, side: u32) -> Option<Art> {
    let first = zip
        .zip
        .file_names()
        .filter(|name| has_extension(name, &["png", "jpg", "jpeg", "webp"]))
        .filter(|name| {
            !name
                .split('/')
                .any(|part| part.starts_with('.') || part == "__MACOSX")
        })
        .min_by_key(|name| (name.to_lowercase(), (*name).to_owned()))?
        .to_owned();
    shown(zip, &first, side)
}

fn epub(zip: &mut Archive, side: u32) -> Option<Art> {
    let container = member(zip, "META-INF/container.xml", MAX_XML_BYTES)?;
    let container = roxmltree::Document::parse(std::str::from_utf8(&container).ok()?).ok()?;
    let package_name = container
        .descendants()
        .find(|node| node.tag_name().name() == "rootfile")?
        .attribute("full-path")?
        .to_owned();
    let package = member(zip, &package_name, MAX_XML_BYTES)?;
    let package = roxmltree::Document::parse(std::str::from_utf8(&package).ok()?).ok()?;
    let items = || {
        package
            .descendants()
            .filter(|node| node.tag_name().name() == "item")
    };
    let item = items()
        .find(|item| {
            item.attribute("properties")
                .is_some_and(|list| list.split_whitespace().any(|one| one == "cover-image"))
        })
        .or_else(|| {
            let id = package
                .descendants()
                .find(|node| {
                    node.tag_name().name() == "meta" && node.attribute("name") == Some("cover")
                })?
                .attribute("content")?;
            items().find(|item| item.attribute("id") == Some(id))
        })?;
    let base = package_name.rsplit_once('/').map_or("", |(base, _)| base);
    let cover = resolve(base, item.attribute("href")?)?;
    shown(zip, &cover, side)
}

/// The member `href` names from the folder `base`, percent escapes undone.
fn resolve(base: &str, href: &str) -> Option<String> {
    let href = href.split(['#', '?']).next()?;
    let mut bytes = Vec::with_capacity(href.len());
    let mut rest = href.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let escaped = (byte == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match escaped {
            Some(value) => {
                bytes.push(value);
                rest = &tail[2..];
            }
            None => {
                bytes.push(byte);
                rest = tail;
            }
        }
    }
    let href = String::from_utf8(bytes).ok()?;
    let mut parts: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    for part in href.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// The launcher icon: the whole icon before an adaptive foreground layer, then
/// the densest, then the heaviest.
fn apk(zip: &mut Archive, side: u32) -> Option<Art> {
    let mut found: Vec<(u8, u8, String)> = zip
        .zip
        .file_names()
        .filter_map(|name| {
            let (folder, file) = name.strip_prefix("res/")?.split_once('/')?;
            let kind = folder.split('-').next()?;
            if !matches!(kind, "mipmap" | "drawable")
                || file.contains('/')
                || !has_extension(file, &["png", "webp"])
            {
                return None;
            }
            let stem = file.split('.').next()?;
            let rest = stem.strip_prefix("ic_launcher")?;
            if rest.contains("background") || rest.contains("monochrome") {
                return None;
            }
            let whole = u8::from(!rest.contains("foreground"));
            Some((whole, density(folder), name.to_owned()))
        })
        .collect();
    found.sort_by_cached_key(|(whole, density, name)| {
        zip.left.set(MAX_MEMBER_READ);
        let size = zip
            .zip
            .index_for_name(name)
            .and_then(|index| zip.zip.by_index_raw(index).ok().map(|entry| entry.size()));
        std::cmp::Reverse((*whole, *density, size))
    });
    found
        .iter()
        .take(MAX_CANDIDATES)
        .find_map(|(_, _, name)| shown(zip, name, side))
}

fn density(folder: &str) -> u8 {
    let qualifiers = ["ldpi", "mdpi", "hdpi", "xhdpi", "xxhdpi", "xxxhdpi"];
    folder
        .split('-')
        .find_map(|part| qualifiers.iter().position(|one| *one == part))
        .map_or(0, |at| at as u8 + 1)
}
