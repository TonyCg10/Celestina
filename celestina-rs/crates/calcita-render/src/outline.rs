//! The document outline (bookmarks) as a flat list with nesting depth.

use std::collections::HashSet;

use hayro::hayro_syntax::object::{Dict, ObjectIdentifier, String as PdfString};
use hayro::hayro_syntax::Pdf;

use crate::links::{LinkTarget, Resolver};

const MAX_DEPTH: u8 = 16;
const MAX_ITEMS: usize = 5_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineItem {
    pub title: String,
    /// 0 for a top-level bookmark, at most 16.
    pub depth: u8,
    /// Zero-based page of the bookmark's destination, when it has one here.
    pub page: Option<usize>,
}

struct Walk<'a> {
    resolver: Resolver<'a>,
    items: Vec<OutlineItem>,
    seen: HashSet<ObjectIdentifier>,
}

impl<'a> Walk<'a> {
    fn siblings(&mut self, first: Option<Dict<'a>>, depth: u8) {
        let mut current = first;
        while let Some(node) = current {
            if self.items.len() >= MAX_ITEMS {
                return;
            }
            if node.obj_id().is_some_and(|id| !self.seen.insert(id)) {
                return;
            }
            let title = node
                .get::<PdfString<'_>>(b"Title")
                .map(|text| decode(text.as_bytes()))
                .unwrap_or_default();
            let page = match self.resolver.of_item(&node) {
                Some(LinkTarget::Page { page, .. }) => Some(page),
                _ => None,
            };
            self.items.push(OutlineItem { title, depth, page });
            if depth < MAX_DEPTH {
                self.siblings(node.get::<Dict<'_>>(b"First"), depth + 1);
            }
            current = node.get::<Dict<'_>>(b"Next");
        }
    }
}

pub(crate) fn read(pdf: &Pdf) -> Vec<OutlineItem> {
    let xref = pdf.xref();
    let Some(root) = xref.get::<Dict<'_>>(xref.root_id()) else {
        return Vec::new();
    };
    let Some(outlines) = root.get::<Dict<'_>>(b"Outlines") else {
        return Vec::new();
    };
    let mut walk = Walk {
        resolver: Resolver::new(pdf),
        items: Vec::new(),
        seen: HashSet::new(),
    };
    walk.siblings(outlines.get::<Dict<'_>>(b"First"), 0);
    walk.items
}

/// A PDF text string: UTF-16BE or UTF-8 behind a byte-order mark, else
/// PDFDocEncoding, read as Latin-1 (they differ only in rarely used marks).
fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else {
        bytes.iter().map(|&byte| char::from(byte)).collect()
    }
}
