//! Outline and links over the outline fixture and small hand-built documents.

use std::path::PathBuf;
use std::sync::Arc;

use calcita_core::annot::coords::{to_view_rect, PageBox, Rotation};
use calcita_core::annot::{Point, Rect};
use calcita_render::{Document, LinkTarget, OutlineItem};

fn fixture(name: &str) -> Arc<[u8]> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../calcita/tests/fixtures")
        .join(name);
    match std::fs::read(&path) {
        Ok(data) => data.into(),
        Err(error) => panic!("{}: {error}", path.display()),
    }
}

fn open(data: Arc<[u8]>) -> Document {
    match Document::open(data, "") {
        Ok(document) => document,
        Err(error) => panic!("{error}"),
    }
}

/// Document from raw objects; object 1 must be the catalog.
fn pdf(objects: &[&str]) -> Arc<[u8]> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{body}\nendobj\n", index + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for offset in offsets {
        out.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .bytes(),
    );
    out.into()
}

fn item(title: &str, depth: u8, page: Option<usize>) -> OutlineItem {
    OutlineItem {
        title: title.into(),
        depth,
        page,
    }
}

const PAGE: &str = "/Type /Page /Parent 2 0 R /MediaBox [0 0 200 100]";

/// Catalog `extra`, two pages (3, 4) and the page-1 annotation list given.
fn two_pages(extra: &str, annots: &str, more: &[&str]) -> Arc<[u8]> {
    let catalog = format!("<< /Type /Catalog /Pages 2 0 R {extra} >>");
    let first = format!("<< {PAGE} /Annots [{annots}] >>");
    let second = format!("<< {PAGE} >>");
    let mut objects = vec![
        catalog.as_str(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        first.as_str(),
        second.as_str(),
    ];
    objects.extend_from_slice(more);
    pdf(&objects)
}

#[test]
fn outline_fixture_lists_its_bookmarks_in_order() {
    let document = open(fixture("outline.pdf"));
    assert_eq!(
        document.outline(),
        vec![
            item("Introduction", 0, Some(0)),
            item("Chapter two", 0, Some(1))
        ]
    );
    let links = document.links(0);
    assert_eq!(links.len(), 2);
    assert_eq!(
        links[0].target,
        LinkTarget::Page {
            page: 2,
            at: Some(Point { x: 0.0, y: 0.0 })
        }
    );
    assert_eq!(
        links[1].target,
        LinkTarget::External("https://example.org/guide".into())
    );
    assert!(document.links(1).is_empty());
    assert!(document.links(99).is_empty());
}

#[test]
fn depth_comes_from_nesting() {
    // 5 root, 6 child of 5 (with a UTF-16 title), 7 grandchild, 8 sibling of 5.
    let document = open(two_pages(
        "/Outlines 5 0 R",
        "",
        &[
            "<< /Type /Outlines /First 6 0 R /Last 9 0 R >>",
            "<< /Title (Top) /First 7 0 R /Next 9 0 R /Dest [3 0 R /Fit] >>",
            "<< /Title <FEFF00C100E9> /First 8 0 R /Dest [4 0 R /XYZ 0 100 0] >>",
            "<< /Title (Deep) >>",
            "<< /Title (Next) /A << /S /GoTo /D [4 0 R /Fit] >> >>",
        ],
    ));
    assert_eq!(
        document.outline(),
        vec![
            item("Top", 0, Some(0)),
            item("\u{c1}\u{e9}", 1, Some(1)),
            item("Deep", 2, None),
            item("Next", 0, Some(1)),
        ]
    );
}

#[test]
fn an_outline_cycle_terminates() {
    // 6 -> Next 7 -> Next 6, and 7's First points back at 6.
    let document = open(two_pages(
        "/Outlines 5 0 R",
        "",
        &[
            "<< /Type /Outlines /First 6 0 R >>",
            "<< /Title (A) /Next 7 0 R >>",
            "<< /Title (B) /Next 6 0 R /First 6 0 R >>",
        ],
    ));
    assert_eq!(
        document.outline(),
        vec![item("A", 0, None), item("B", 0, None)]
    );
}

#[test]
fn a_very_deep_outline_is_cut_at_sixteen_levels() {
    let mut objects = vec!["<< /Type /Outlines /First 6 0 R >>".to_string()];
    for level in 0..40 {
        objects.push(format!("<< /Title (L{level}) /First {} 0 R >>", level + 7));
    }
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let items = open(two_pages("/Outlines 5 0 R", "", &refs)).outline();
    assert_eq!(items.len(), 17);
    assert_eq!(items.last().map(|i| i.depth), Some(16));
}

#[test]
fn links_resolve_named_destinations() {
    let by_dests = "<< /Type /Annot /Subtype /Link /Rect [0 0 10 10] /Dest /Chap >>";
    let by_tree = "<< /Type /Annot /Subtype /Link /Rect [0 0 10 10] /Dest (Deep) >>";
    let by_action = "<< /Type /Annot /Subtype /Link /Rect [0 0 10 10] \
        /A << /S /GoTo /D (Deep) >> >>";
    let unknown = "<< /Type /Annot /Subtype /Link /Rect [0 0 10 10] /Dest (Nope) >>";
    let document = open(two_pages(
        "/Dests 5 0 R /Names << /Dests 6 0 R >>",
        "7 0 R 8 0 R 9 0 R 10 0 R",
        &[
            "<< /Chap [4 0 R /XYZ 20 80 0] >>",
            "<< /Kids [11 0 R] >>",
            by_dests,
            by_tree,
            by_action,
            unknown,
            "<< /Names [(Deep) << /D [4 0 R /FitH 30] >>] /Limits [(A) (Z)] >>",
        ],
    ));
    let links = document.links(0);
    assert_eq!(links.len(), 3, "the unknown name is dropped");
    assert_eq!(
        links[0].target,
        LinkTarget::Page {
            page: 1,
            at: Some(Point { x: 20.0, y: 20.0 })
        }
    );
    let deep = LinkTarget::Page {
        page: 1,
        at: Some(Point { x: 0.0, y: 70.0 }),
    };
    assert_eq!(links[1].target, deep);
    assert_eq!(links[2].target, deep);
}

#[test]
fn a_names_tree_cycle_terminates() {
    let link = "<< /Type /Annot /Subtype /Link /Rect [0 0 10 10] /Dest (X) >>";
    let document = open(two_pages(
        "/Names << /Dests 6 0 R >>",
        "5 0 R",
        &[link, "<< /Kids [6 0 R 7 0 R] >>", "<< /Kids [6 0 R] >>"],
    ));
    assert!(document.links(0).is_empty());
}

#[test]
fn external_schemes_are_filtered() {
    let uris = [
        "(https://example.org/a)",
        "(HTTP://example.org)",
        "(mailto:a@example.org)",
        "(javascript:alert\\(1\\))",
        "(file:///etc/passwd)",
        "(ftp://example.org)",
        "(example.org/relative)",
        "(data:text/html,hi)",
    ];
    let annots: Vec<String> = uris
        .iter()
        .map(|uri| {
            format!(
                "<< /Type /Annot /Subtype /Link /Rect [0 0 10 10] \
                 /A << /S /URI /URI {uri} >> >>"
            )
        })
        .collect();
    let refs: Vec<&str> = annots.iter().map(String::as_str).collect();
    let list: Vec<String> = (0..uris.len()).map(|i| format!("{} 0 R", i + 5)).collect();
    let document = open(two_pages("", &list.join(" "), &refs));
    let found: Vec<LinkTarget> = document.links(0).into_iter().map(|l| l.target).collect();
    assert_eq!(
        found,
        vec![
            LinkTarget::External("https://example.org/a".into()),
            LinkTarget::External("HTTP://example.org".into()),
            LinkTarget::External("mailto:a@example.org".into()),
        ]
    );
}

#[test]
fn a_link_on_a_rotated_page_has_its_view_rect() {
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Rotate 90 /Annots [4 0 R] >>";
    let link = "<< /Type /Annot /Subtype /Link /Rect [10 20 50 40] \
        /A << /S /URI /URI (https://example.org) >> >>";
    let document = open(pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        page,
        link,
    ]));
    let frame = PageBox {
        x0: 0.0,
        y0: 0.0,
        w: 200.0,
        h: 100.0,
        rotate: Rotation::R90,
    };
    let expected = to_view_rect(frame, Rect::new(10.0, 20.0, 50.0, 40.0));
    let links = document.links(0);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].rect, expected);
    // Rotated a quarter turn, the page shows 100 wide and 200 tall.
    assert!(links[0].rect.x1 <= 100.0 && links[0].rect.y1 <= 200.0);
    assert_ne!(links[0].rect, Rect::new(10.0, 60.0, 50.0, 80.0));
}

#[test]
fn repeated_kids_do_not_hide_a_name() {
    let link = "<< /Type /Annot /Subtype /Link /Rect [0 0 10 10] /Dest (Deep) >>";
    let repeated = format!("<< /Kids [{}] >>", "7 0 R ".repeat(5000));
    let document = open(two_pages(
        "/Names << /Dests 6 0 R >>",
        "5 0 R",
        &[
            link,
            &repeated,
            "<< /Names [(Deep) [4 0 R /Fit]] /Limits [(A) (Z)] >>",
        ],
    ));
    assert_eq!(document.links(0).len(), 1);
}
