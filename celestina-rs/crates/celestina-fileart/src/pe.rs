//! The icon inside a Windows program (PE resource section, `.exe` and `.dll`),
//! read by seeking: headers, the resource tree and one image, never the file.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use celestina_core::atomic_file;

use crate::picture::{self, IconImage};
use crate::{Art, ArtError};

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
/// The high bit of a directory entry: a name, or a subdirectory.
const HIGH: u32 = 1 << 31;
const MAX_SECTIONS: u16 = 96;
const MAX_ENTRIES: usize = 4096;
const MAX_GROUP_BYTES: u32 = 64 * 1024;
const MAX_ICON_BYTES: u32 = 4 * 1024 * 1024;
const MAX_TRIES: usize = 4;

struct Section {
    address: u32,
    size: u32,
    offset: u32,
}

struct Pe {
    file: File,
    sections: Vec<Section>,
    /// Where the resource tree starts; its offsets are relative to it.
    resources: u64,
}

pub(crate) fn art(path: &Path, side: u32) -> Result<Option<Art>, ArtError> {
    let file = atomic_file::open_regular(path).map_err(ArtError::File)?;
    match icon(file, side) {
        Ok(art) => Ok(art),
        // A header that points past the end is a file without a picture.
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn bytes_at(file: &mut File, at: u64, length: usize) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at))?;
    let mut bytes = vec![0; length];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn u16_of(bytes: &[u8], at: usize) -> u16 {
    bytes
        .get(at..at + 2)
        .and_then(|b| b.try_into().ok())
        .map_or(0, u16::from_le_bytes)
}

fn u32_of(bytes: &[u8], at: usize) -> u32 {
    bytes
        .get(at..at + 4)
        .and_then(|b| b.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

impl Pe {
    /// `None` for a file that is not a PE with resources.
    fn open(mut file: File) -> io::Result<Option<Pe>> {
        let dos = bytes_at(&mut file, 0, 0x40)?;
        if !dos.starts_with(b"MZ") {
            return Ok(None);
        }
        let header = u64::from(u32_of(&dos, 0x3c));
        let coff = bytes_at(&mut file, header, 24)?;
        if !coff.starts_with(b"PE\0\0") {
            return Ok(None);
        }
        let count = u16_of(&coff, 6).min(MAX_SECTIONS);
        let optional_size = u16_of(&coff, 20);
        let optional = bytes_at(&mut file, header + 24, usize::from(optional_size))?;
        let directories = match u16_of(&optional, 0) {
            0x10b => 96,
            0x20b => 112,
            _ => return Ok(None),
        };
        // The resource table is the third data directory.
        if u32_of(&optional, directories - 4) < 3 {
            return Ok(None);
        }
        let resource_address = u32_of(&optional, directories + 16);
        let table = bytes_at(
            &mut file,
            header + 24 + u64::from(optional_size),
            usize::from(count) * 40,
        )?;
        let sections: Vec<Section> = table
            .chunks_exact(40)
            .map(|row| Section {
                address: u32_of(row, 12),
                size: u32_of(row, 16),
                offset: u32_of(row, 20),
            })
            .collect();
        let Some(resources) = offset_of(&sections, resource_address) else {
            return Ok(None);
        };
        Ok(Some(Pe {
            file,
            sections,
            resources,
        }))
    }

    /// The `(id, target)` entries of the directory at `at` within the tree.
    fn directory(&mut self, at: u32) -> io::Result<Vec<(u32, u32)>> {
        let start = self.resources + u64::from(at);
        let head = bytes_at(&mut self.file, start, 16)?;
        let count = usize::from(u16_of(&head, 12)) + usize::from(u16_of(&head, 14));
        let table = bytes_at(&mut self.file, start + 16, count.min(MAX_ENTRIES) * 8)?;
        Ok(table
            .chunks_exact(8)
            .map(|row| (u32_of(row, 0), u32_of(row, 4)))
            .collect())
    }

    /// The bytes of a resource given its name-level target: the first
    /// language. Two levels at most, so a tree that loops ends here.
    fn data(&mut self, target: u32, limit: u32) -> io::Result<Option<Vec<u8>>> {
        let leaf = if target & HIGH == 0 {
            target
        } else {
            match self.directory(target & !HIGH)?.first() {
                Some(&(_, leaf)) if leaf & HIGH == 0 => leaf,
                _ => return Ok(None),
            }
        };
        let entry = bytes_at(&mut self.file, self.resources + u64::from(leaf), 16)?;
        let (address, size) = (u32_of(&entry, 0), u32_of(&entry, 4));
        match offset_of(&self.sections, address) {
            Some(offset) if size <= limit => {
                bytes_at(&mut self.file, offset, size as usize).map(Some)
            }
            _ => Ok(None),
        }
    }
}

fn offset_of(sections: &[Section], address: u32) -> Option<u64> {
    sections.iter().find_map(|section| {
        let inside = address.checked_sub(section.address)?;
        (inside < section.size).then(|| u64::from(section.offset) + u64::from(inside))
    })
}

/// The largest image of the first icon group, which is the one Windows shows
/// for a program.
fn icon(file: File, side: u32) -> io::Result<Option<Art>> {
    let Some(mut pe) = Pe::open(file)? else {
        return Ok(None);
    };
    let types = pe.directory(0)?;
    let subtree = |wanted: u32| {
        types
            .iter()
            .find(|(id, target)| *id == wanted && target & HIGH != 0)
            .map(|(_, target)| target & !HIGH)
    };
    let (Some(groups), Some(icons)) = (subtree(RT_GROUP_ICON), subtree(RT_ICON)) else {
        return Ok(None);
    };
    let Some(&(_, group)) = pe.directory(groups)?.first() else {
        return Ok(None);
    };
    let Some(group) = pe.data(group, MAX_GROUP_BYTES)? else {
        return Ok(None);
    };
    let count = usize::from(u16_of(&group, 4));
    let mut entries: Vec<([u8; 8], u32)> = group
        .get(6..)
        .unwrap_or_default()
        .chunks_exact(14)
        .take(count)
        .filter_map(|row| Some((row[..8].try_into().ok()?, u32::from(u16_of(row, 12)))))
        .collect();
    entries.sort_by_key(|(head, _)| std::cmp::Reverse(picture::rank(head)));
    let images = pe.directory(icons)?;
    for (head, id) in entries.into_iter().take(MAX_TRIES) {
        let Some(&(_, target)) = images.iter().find(|(own, _)| *own == id) else {
            continue;
        };
        let Some(data) = pe.data(target, MAX_ICON_BYTES)? else {
            continue;
        };
        if let Some(art) = picture::from_icon(&IconImage { head, data: &data }, side) {
            return Ok(Some(art));
        }
    }
    Ok(None)
}
