//! A bounded reader of squashfs 4.0 images (little endian; gzip, xz, zstd): it
//! reads the inodes, listings and blocks on the way to one file and no others,
//! so a hostile image costs no more than that path.

use std::fs::File;
use std::io::Read;
use std::os::unix::fs::FileExt;

const MAGIC: &[u8] = b"hsqs";
/// The most a metadata block holds once decompressed.
const METADATA_BYTES: usize = 8192;
/// The longest directory listing scanned.
const MAX_LISTING: usize = 4 * 1024 * 1024;
const MAX_TARGET: usize = 4096;
const XZ_LIMIT_KIB: u32 = 16 * 1024;
const NO_FRAGMENT: u32 = u32::MAX;
const STORED: u32 = 1 << 24;

#[derive(Clone, Copy)]
enum Compression {
    Gzip,
    Xz,
    Zstd,
}

pub(crate) enum Node {
    Folder {
        block: u32,
        offset: u16,
        size: u32,
    },
    File {
        start: u64,
        size: u64,
        fragment: u32,
        within: u32,
        /// Where the list of block sizes continues the inode.
        blocks: (u64, usize),
    },
    Link(Vec<u8>),
}

pub(crate) struct Image {
    file: File,
    start: u64,
    block_size: u32,
    compression: Compression,
    fragments: u32,
    root: u64,
    inode_table: u64,
    directory_table: u64,
    fragment_table: u64,
}

/// A position in a run of metadata blocks.
struct Cursor<'a> {
    image: &'a Image,
    block: Vec<u8>,
    at: usize,
    /// The position of the block in hand and of the one after it.
    here: u64,
    next: u64,
}

impl Cursor<'_> {
    fn load(&mut self) -> Option<()> {
        let head: [u8; 2] = self.image.bytes(self.next)?;
        let head = u16::from_le_bytes(head);
        let length = usize::from(head & 0x7fff);
        if length == 0 || length > METADATA_BYTES {
            return None;
        }
        let mut stored = vec![0; length];
        self.image.fill(&mut stored, self.next.checked_add(2)?)?;
        self.block = if head & 0x8000 == 0 {
            self.image.inflate(&stored, METADATA_BYTES)?
        } else {
            stored
        };
        self.here = self.next;
        self.next = self.next.checked_add(2 + length as u64)?;
        self.at = 0;
        (!self.block.is_empty()).then_some(())
    }

    fn take(&mut self, length: usize) -> Option<Vec<u8>> {
        let mut taken = Vec::new();
        while taken.len() < length {
            if self.at >= self.block.len() {
                self.load()?;
            }
            let step = (length - taken.len()).min(self.block.len() - self.at);
            taken.extend_from_slice(&self.block[self.at..self.at + step]);
            self.at += step;
        }
        Some(taken)
    }

    fn number<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn u16(&mut self) -> Option<u16> {
        self.number().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Option<u32> {
        self.number().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.number().map(u64::from_le_bytes)
    }
}

impl Image {
    pub(crate) fn open(file: File, start: u64) -> Option<Image> {
        let mut head = [0u8; 96];
        file.read_exact_at(&mut head, start).ok()?;
        let word =
            |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let long = |at: usize| u64::from(word(at)) | u64::from(word(at + 4)) << 32;
        let block_size = word(12);
        if &head[..4] != MAGIC
            || head[28] != 4
            || !block_size.is_power_of_two()
            || !(4096..=1024 * 1024).contains(&block_size)
        {
            return None;
        }
        let compression = match head[20] {
            1 => Compression::Gzip,
            4 => Compression::Xz,
            6 => Compression::Zstd,
            _ => return None,
        };
        let table = |at: usize| start.checked_add(long(at));
        Some(Image {
            start,
            block_size,
            compression,
            fragments: word(16),
            root: long(32),
            inode_table: table(64)?,
            directory_table: table(72)?,
            fragment_table: table(80)?,
            file,
        })
    }

    /// The reference of the root folder's inode.
    pub(crate) fn root(&self) -> u64 {
        self.root
    }

    fn fill(&self, buffer: &mut [u8], at: u64) -> Option<()> {
        self.file.read_exact_at(buffer, at).ok()
    }

    fn bytes<const N: usize>(&self, at: u64) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        self.fill(&mut bytes, at)?;
        Some(bytes)
    }

    fn inflate(&self, stored: &[u8], cap: usize) -> Option<Vec<u8>> {
        let limit = cap as u64 + 1;
        let mut out = Vec::new();
        match self.compression {
            Compression::Gzip => flate2::read::ZlibDecoder::new(stored)
                .take(limit)
                .read_to_end(&mut out),
            Compression::Xz => lzma_rust2::XzReader::new_mem_limit(stored, false, XZ_LIMIT_KIB)
                .take(limit)
                .read_to_end(&mut out),
            Compression::Zstd => ruzstd::decoding::StreamingDecoder::new(stored)
                .ok()?
                .take(limit)
                .read_to_end(&mut out),
        }
        .ok()?;
        (out.len() <= cap).then_some(out)
    }

    fn cursor(&self, block: u64, offset: usize) -> Option<Cursor<'_>> {
        let mut cursor = Cursor {
            image: self,
            block: Vec::new(),
            at: 0,
            here: block,
            next: block,
        };
        cursor.load()?;
        if offset > cursor.block.len() {
            return None;
        }
        cursor.at = offset;
        Some(cursor)
    }

    pub(crate) fn node(&self, reference: u64) -> Option<Node> {
        let block = self.inode_table.checked_add(reference >> 16)?;
        let mut inode = self.cursor(block, (reference & 0xffff) as usize)?;
        let kind = inode.u16()?;
        inode.take(14)?;
        match kind {
            1 => {
                let block = inode.u32()?;
                inode.u32()?;
                let size = u32::from(inode.u16()?);
                let offset = inode.u16()?;
                Some(Node::Folder {
                    block,
                    offset,
                    size,
                })
            }
            8 => {
                inode.u32()?;
                let size = inode.u32()?;
                let block = inode.u32()?;
                inode.take(6)?;
                let offset = inode.u16()?;
                Some(Node::Folder {
                    block,
                    offset,
                    size,
                })
            }
            2 => {
                let start = u64::from(inode.u32()?);
                let fragment = inode.u32()?;
                let within = inode.u32()?;
                let size = u64::from(inode.u32()?);
                Some(Node::File {
                    start,
                    size,
                    fragment,
                    within,
                    blocks: (inode.here, inode.at),
                })
            }
            9 => {
                let start = inode.u64()?;
                let size = inode.u64()?;
                inode.take(12)?;
                let fragment = inode.u32()?;
                let within = inode.u32()?;
                inode.u32()?;
                Some(Node::File {
                    start,
                    size,
                    fragment,
                    within,
                    blocks: (inode.here, inode.at),
                })
            }
            3 | 10 => {
                inode.u32()?;
                let length = usize::try_from(inode.u32()?).ok()?;
                if length > MAX_TARGET {
                    return None;
                }
                inode.take(length).map(Node::Link)
            }
            _ => None,
        }
    }

    /// The reference of the entry `name` of a folder.
    pub(crate) fn lookup(&self, folder: &Node, name: &[u8]) -> Option<u64> {
        let &Node::Folder {
            block,
            offset,
            size,
        } = folder
        else {
            return None;
        };
        // The stored size counts 3 bytes that are not there.
        let length = usize::try_from(size).ok()?.checked_sub(3)?;
        if length == 0 || length > MAX_LISTING {
            return None;
        }
        let block = self.directory_table.checked_add(u64::from(block))?;
        let mut listing = self.cursor(block, usize::from(offset))?;
        let mut read = 0;
        while read < length {
            let count = listing.u32()?;
            let inodes = listing.u32()?;
            listing.u32()?;
            read += 12;
            if count >= 256 {
                return None;
            }
            for _ in 0..=count {
                let at = listing.u16()?;
                listing.take(4)?;
                let letters = usize::from(listing.u16()?) + 1;
                let found = listing.take(letters)?;
                read += 8 + letters;
                if found == name {
                    return Some(u64::from(inodes) << 16 | u64::from(at));
                }
            }
        }
        None
    }

    /// A file's content; `None` when it is not a file or is over `cap`.
    pub(crate) fn read(&self, node: &Node, cap: u64) -> Option<Vec<u8>> {
        let &Node::File {
            start,
            size,
            fragment,
            within,
            blocks,
        } = node
        else {
            return None;
        };
        if size > cap {
            return None;
        }
        let size = usize::try_from(size).ok()?;
        let block_size = self.block_size as usize;
        let whole = if fragment == NO_FRAGMENT {
            size.div_ceil(block_size)
        } else {
            size / block_size
        };
        let mut sizes = self.cursor(blocks.0, blocks.1)?;
        let mut at = self.start.checked_add(start)?;
        let mut content = Vec::new();
        for _ in 0..whole {
            let stored = sizes.u32()?;
            let expected = block_size.min(size - content.len());
            if stored == 0 {
                content.resize(content.len() + expected, 0);
                continue;
            }
            let block = self.block(at, stored)?;
            if block.len() != expected {
                return None;
            }
            content.extend_from_slice(&block);
            at = at.checked_add(u64::from(stored & (STORED - 1)))?;
        }
        if content.len() < size {
            if fragment >= self.fragments {
                return None;
            }
            // Fragment entries are 16 bytes, 512 to a metadata block, and the
            // table lists where those blocks are.
            let pointer = self
                .fragment_table
                .checked_add(u64::from(fragment / 512) * 8)?;
            let table = self
                .start
                .checked_add(u64::from_le_bytes(self.bytes(pointer)?))?;
            let mut entry = self.cursor(table, (fragment % 512) as usize * 16)?;
            let place = self.start.checked_add(entry.u64()?)?;
            let block = self.block(place, entry.u32()?)?;
            let from = usize::try_from(within).ok()?;
            content.extend_from_slice(block.get(from..from.checked_add(size - content.len())?)?);
        }
        Some(content)
    }

    /// One data or fragment block, its size word saying whether it is stored as
    /// it is.
    fn block(&self, at: u64, word: u32) -> Option<Vec<u8>> {
        let length = (word & (STORED - 1)) as usize;
        if length > self.block_size as usize {
            return None;
        }
        let mut stored = vec![0; length];
        self.fill(&mut stored, at)?;
        if word & STORED == 0 {
            self.inflate(&stored, self.block_size as usize)
        } else {
            Some(stored)
        }
    }
}
