//! Link annotations and destinations: /Dest arrays, named destinations
//! (names tree and /Dests), /A GoTo and URI; shared with the outline.

use std::collections::{HashMap, HashSet};

use calcita_core::annot::coords::{to_view, to_view_rect};
use calcita_core::annot::{Point, Rect};
use hayro::hayro_syntax::object::{Dict, Object, ObjectIdentifier, Rect as PdfRect};
use hayro::hayro_syntax::Pdf;

use crate::text::page_box;

/// A hostile page cannot make the list grow past this many annotations.
const MAX_ANNOTS: usize = 20_000;
/// Names-tree nodes visited per lookup.
const MAX_TREE_NODES: usize = 10_000;
/// URLs longer than this are dropped.
const MAX_URI: usize = 8_192;
const SCHEMES: [&str; 3] = ["http", "https", "mailto"];

#[derive(Clone, Debug, PartialEq)]
pub enum LinkTarget {
    /// A page of this document; `at` is the displayed point to scroll to.
    Page { page: usize, at: Option<Point> },
    /// An http, https or mailto URL.
    External(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// Displayed page points: top-left origin, the page's rotation applied.
    pub rect: Rect,
    pub target: LinkTarget,
}

pub(crate) struct Resolver<'a> {
    pdf: &'a Pdf,
    root: Option<Dict<'a>>,
    ids: HashMap<ObjectIdentifier, usize>,
}

impl<'a> Resolver<'a> {
    pub(crate) fn new(pdf: &'a Pdf) -> Self {
        let xref = pdf.xref();
        let ids = pdf
            .pages()
            .iter()
            .enumerate()
            .filter_map(|(index, page)| page.raw().obj_id().map(|id| (id, index)))
            .collect();
        Self {
            pdf,
            root: xref.get::<Dict<'_>>(xref.root_id()),
            ids,
        }
    }

    /// The target of a /Dest value (array, or the name of a destination).
    pub(crate) fn dest(&self, value: Object<'a>) -> Option<LinkTarget> {
        match value {
            Object::Array(_) => self.dest_array(&value),
            Object::Name(name) => self.named(name.as_str().as_bytes()),
            Object::String(text) => self.named(text.as_bytes()),
            _ => None,
        }
    }

    /// The target of an /A action: GoTo or URI; every other kind is dropped.
    pub(crate) fn action(&self, action: &Dict<'a>) -> Option<LinkTarget> {
        let kind = action.get::<hayro::hayro_syntax::object::Name<'_>>(b"S")?;
        match kind.as_str() {
            "GoTo" => self.dest(action.get::<Object<'_>>(b"D")?),
            "URI" => {
                let uri = action.get::<hayro::hayro_syntax::object::String<'_>>(b"URI")?;
                allowed_url(uri.as_bytes()).map(LinkTarget::External)
            }
            _ => None,
        }
    }

    /// `/Dest` or else `/A` of an annotation or bookmark.
    pub(crate) fn of_item(&self, item: &Dict<'a>) -> Option<LinkTarget> {
        match item.get::<Object<'_>>(b"Dest") {
            Some(dest) => self.dest(dest),
            None => self.action(&item.get::<Dict<'_>>(b"A")?),
        }
    }

    fn named(&self, key: &[u8]) -> Option<LinkTarget> {
        let root = self.root.as_ref()?;
        let found = root
            .get::<Dict<'_>>(b"Dests")
            .and_then(|dests| dests.get::<Object<'_>>(key))
            .or_else(|| {
                let tree = root.get::<Dict<'_>>(b"Names")?.get::<Dict<'_>>(b"Dests")?;
                tree_lookup(tree, key)
            })?;
        match found {
            Object::Dict(dict) => self.dest_array(&dict.get::<Object<'_>>(b"D")?),
            other => self.dest_array(&other),
        }
    }

    fn dest_array(&self, value: &Object<'a>) -> Option<LinkTarget> {
        let Object::Array(array) = value else {
            return None;
        };
        let mut items = array.iter::<Object<'_>>();
        let Object::Dict(page_dict) = items.next()? else {
            return None;
        };
        let index = *self.ids.get(&page_dict.obj_id()?)?;
        let kind = match items.next() {
            Some(Object::Name(name)) => name.as_str().to_owned(),
            _ => String::new(),
        };
        let mut n = items.map(|item| match item {
            Object::Number(number) => Some(number.as_f64()),
            _ => None,
        });
        let (a, b, _, d) = (
            n.next().flatten(),
            n.next().flatten(),
            n.next().flatten(),
            n.next().flatten(),
        );
        let (left, top) = match kind.as_str() {
            "XYZ" => (a, b),
            "FitH" | "FitBH" => (None, a),
            "FitV" | "FitBV" => (a, None),
            "FitR" => (a, d),
            _ => (None, None),
        };
        let at = if left.is_none() && top.is_none() {
            None
        } else {
            let pages = self.pdf.pages();
            let page = page_box(pages.get(index)?);
            let point = Point {
                x: left.unwrap_or(page.x0),
                y: top.unwrap_or(page.y0 + page.h),
            };
            Some(to_view(page, point)).filter(|p| p.x.is_finite() && p.y.is_finite())
        };
        Some(LinkTarget::Page { page: index, at })
    }
}

fn tree_lookup<'a>(root: Dict<'a>, key: &[u8]) -> Option<Object<'a>> {
    let mut seen = HashSet::new();
    seen.extend(root.obj_id());
    let mut stack = vec![root];
    let mut budget = MAX_TREE_NODES;
    while let Some(node) = stack.pop() {
        budget = budget.checked_sub(1)?;
        if let Some(names) = node.get::<hayro::hayro_syntax::object::Array<'_>>(b"Names") {
            let mut items = names.iter::<Object<'_>>();
            while let (Some(name), Some(value)) = (items.next(), items.next()) {
                if matches!(&name, Object::String(text) if text.as_bytes() == key) {
                    return Some(value);
                }
            }
        }
        if let Some(kids) = node.get::<hayro::hayro_syntax::object::Array<'_>>(b"Kids") {
            // Dedup when pushing: repeated Kids must not grow the stack.
            for kid in kids.iter::<Dict<'_>>().take(MAX_TREE_NODES) {
                if stack.len() >= MAX_TREE_NODES || kid.obj_id().is_some_and(|id| !seen.insert(id))
                {
                    continue;
                }
                stack.push(kid);
            }
        }
    }
    None
}

/// The URL when its scheme is http, https or mailto.
fn allowed_url(bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_URI {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?.trim();
    if text.chars().any(char::is_control) {
        return None;
    }
    let (scheme, _) = text.split_once(':')?;
    SCHEMES
        .iter()
        .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
        .then(|| text.to_owned())
}

pub(crate) fn read(pdf: &Pdf, index: usize) -> Vec<Link> {
    let pages = pdf.pages();
    let Some(page) = pages.get(index) else {
        return Vec::new();
    };
    let Some(annots) = page
        .raw()
        .get::<hayro::hayro_syntax::object::Array<'_>>(b"Annots")
    else {
        return Vec::new();
    };
    let resolver = Resolver::new(pdf);
    let frame = page_box(page);
    let mut links = Vec::new();
    for annot in annots.iter::<Dict<'_>>().take(MAX_ANNOTS) {
        let is_link = annot
            .get::<hayro::hayro_syntax::object::Name<'_>>(b"Subtype")
            .is_some_and(|name| name.as_str() == "Link");
        if !is_link {
            continue;
        }
        let (Some(rect), Some(target)) = (annot.get::<PdfRect>(b"Rect"), resolver.of_item(&annot))
        else {
            continue;
        };
        let user = Rect::new(
            rect.x0.min(rect.x1),
            rect.y0.min(rect.y1),
            rect.x0.max(rect.x1),
            rect.y0.max(rect.y1),
        );
        let view = to_view_rect(frame, user);
        if [view.x0, view.y0, view.x1, view.y1]
            .iter()
            .all(|v| v.is_finite())
        {
            links.push(Link { rect: view, target });
        }
    }
    links
}
