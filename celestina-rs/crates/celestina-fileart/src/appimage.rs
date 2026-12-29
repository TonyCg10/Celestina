//! The `.DirIcon` of a type 2 AppImage: the squashfs appended to its ELF
//! runtime is read in place. The program is never run.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;

use celestina_core::atomic_file;

use crate::squash::{Image, Node};
use crate::{picture, Art, ArtError, MAX_PICTURE_BYTES};

/// The most parts of a link's target walked.
const MAX_PARTS: usize = 32;

pub(crate) fn art(path: &Path, side: u32) -> Result<Option<Art>, ArtError> {
    let file = atomic_file::open_regular(path).map_err(ArtError::File)?;
    Ok(dir_icon(file).and_then(|bytes| picture::icon_file(&bytes, side)))
}

fn dir_icon(file: File) -> Option<Vec<u8>> {
    let start = payload_offset(&file)?;
    let image = Image::open(file, start)?;
    let root = image.root();
    let mut node = image.node(image.lookup(&image.node(root)?, b".DirIcon")?)?;
    // One link, inside the image.
    if let Node::Link(target) = &node {
        node = follow(&image, root, target)?;
    }
    image.read(&node, MAX_PICTURE_BYTES)
}

fn follow(image: &Image, root: u64, target: &[u8]) -> Option<Node> {
    let mut walked = vec![root];
    for (count, part) in target.split(|&byte| byte == b'/').enumerate() {
        if count >= MAX_PARTS {
            return None;
        }
        match part {
            b"" | b"." => {}
            b".." => {
                walked.pop();
                if walked.is_empty() {
                    walked.push(root);
                }
            }
            name => {
                let folder = image.node(*walked.last()?)?;
                walked.push(image.lookup(&folder, name)?);
            }
        }
    }
    image.node(*walked.last()?)
}

/// Where the squashfs starts: right after the ELF's section headers.
fn payload_offset(file: &File) -> Option<u64> {
    let mut head = [0u8; 64];
    file.read_exact_at(&mut head, 0).ok()?;
    // Type 1 AppImages are ISO images and give no picture.
    if !head.starts_with(b"\x7fELF") || head[5] != 1 {
        return None;
    }
    let half = |at: usize| u64::from(u16::from_le_bytes([head[at], head[at + 1]]));
    let (table, size, count) = match head[4] {
        1 => (
            u64::from(u32::from_le_bytes(head[0x20..0x24].try_into().ok()?)),
            half(0x2e),
            half(0x30),
        ),
        2 => (
            u64::from_le_bytes(head[0x28..0x30].try_into().ok()?),
            half(0x3a),
            half(0x3c),
        ),
        _ => return None,
    };
    table.checked_add(size * count)
}
