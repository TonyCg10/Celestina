//! Text layer: page text, search hits, selection and copy over the fixtures
//! and small hand-built documents.

use std::path::PathBuf;
use std::sync::Arc;

use calcita_core::annot::coords::{to_view_rect, PageBox, Rotation};
use calcita_core::annot::{Point, Rect};
use calcita_render::{Document, Limits, PageText, PxRect};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../calcita/tests/fixtures")
}

fn bytes(name: &str) -> Arc<[u8]> {
    let path = fixtures().join(name);
    match std::fs::read(&path) {
        Ok(data) => data.into(),
        Err(error) => panic!("{}: {error}", path.display()),
    }
}

fn open_bytes(data: Arc<[u8]>) -> Document {
    match Document::open(data, "") {
        Ok(document) => document,
        Err(error) => panic!("{error}"),
    }
}

fn open(name: &str) -> Document {
    open_bytes(bytes(name))
}

/// One-page document from raw objects; object 1 must be the catalog.
fn pdf(objects: &[String]) -> Arc<[u8]> {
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

fn stream(body: &str) -> String {
    format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len())
}

/// A 595x842 page drawing `content` with font object 5 as /F1.
fn one_page(font: &str, content: &str, extra: &[String]) -> Arc<[u8]> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] \
         /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
            .to_string(),
        stream(content),
        font.to_string(),
    ];
    objects.extend_from_slice(extra);
    pdf(&objects)
}

fn whole(text: &PageText) -> String {
    text.text(0..text.chars.len())
}

fn line_texts(text: &PageText) -> Vec<String> {
    text.lines
        .iter()
        .map(|line| text.text(line.clone()))
        .collect()
}

fn hit_texts(text: &PageText, needle: &str) -> Vec<String> {
    text.find(needle)
        .into_iter()
        .map(|hit| text.text(hit))
        .collect()
}

fn centre(rect: &Rect) -> Point {
    Point {
        x: (rect.x0 + rect.x1) / 2.0,
        y: (rect.y0 + rect.y1) / 2.0,
    }
}

fn contains(rect: &Rect, point: Point) -> bool {
    (rect.x0..=rect.x1).contains(&point.x) && (rect.y0..=rect.y1).contains(&point.y)
}

#[test]
fn text_of_a_known_line_matches() {
    let groff = open("groff-ms-long.pdf");
    let lines = line_texts(&groff.page_text(0));
    assert_eq!(
        lines.first().map(String::as_str),
        Some("Un documento largo para medir: groff -ms con tbl, eqn y pic"),
        "{lines:#?}"
    );

    let outline = open("outline.pdf");
    assert_eq!(
        line_texts(&outline.page_text(0)),
        ["Page one", "Go to the end", "Visit the guide"]
    );
    assert_eq!(whole(&outline.page_text(2)), "Page three");
    assert!(outline.page_text(9).chars.is_empty(), "past the last page");
}

#[test]
fn hits_land_on_rotated_pages() {
    let document = open("rotated.pdf");
    let rotations = [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270];
    for (page, (degrees, rotate)) in [0, 90, 180, 270].into_iter().zip(rotations).enumerate() {
        let text = document.page_text(page);
        let hits = text.find(&format!("rotate {degrees}"));
        assert_eq!(hits.len(), 1, "page {page}: {:?}", whole(&text));
        let rects = text.rects(hits[0].clone());
        assert_eq!(rects.len(), 1, "page {page}");
        let hit = rects[0];

        // The highlight the generator put round the words, in user space.
        let page_box = PageBox {
            x0: 50.0,
            y0: 100.0,
            w: 595.0,
            h: 842.0,
            rotate,
        };
        let expected = to_view_rect(page_box, Rect::new(120.0, 852.0, 230.0, 886.0));
        assert!(
            contains(&expected, centre(&hit)),
            "page {page}: {hit:?} not in {expected:?}"
        );
        let (long, short) = if rotate == Rotation::R0 || rotate == Rotation::R180 {
            (hit.width(), hit.height())
        } else {
            (hit.height(), hit.width())
        };
        assert!(
            long > 90.0 && long < 130.0 && short > 15.0 && short < 35.0,
            "page {page}: {hit:?}"
        );

        // And the renderer put ink there.
        let region = PxRect::new(
            hit.x0.max(0.0) as u32,
            hit.y0.max(0.0) as u32,
            hit.width().ceil() as u32,
            hit.height().ceil() as u32,
        );
        let raster = match document.render(page, 1.0, region, &Limits::default()) {
            Ok(raster) => raster,
            Err(error) => panic!("page {page}: {error}"),
        };
        let dark = raster
            .rgba
            .chunks_exact(4)
            .filter(|px| u32::from(px[0]) + u32::from(px[1]) + u32::from(px[2]) < 3 * 100)
            .count();
        assert!(
            dark * 20 > raster.rgba.len() / 4,
            "page {page}: {dark} dark px under the hit"
        );
    }
}

#[test]
fn copy_text_follows_reading_order() {
    // Drawn bottom up; a 14 pt step is a wrap, a 36 pt step a new paragraph.
    let document = open_bytes(one_page(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        "BT /F1 12 Tf 72 670 Td (Second paragraph) Tj ET\n\
         BT /F1 12 Tf 200 720 Td (brown) Tj ET\n\
         BT /F1 12 Tf 72 706 Td (fox jumps) Tj ET\n\
         BT /F1 12 Tf 72 720 Td (The quick) Tj ET",
        &[],
    ));
    let text = document.page_text(0);
    assert_eq!(
        line_texts(&text),
        ["The quick brown", "fox jumps", "Second paragraph"]
    );
    assert_eq!(whole(&text), "The quick brown fox jumps\nSecond paragraph");
    let lines: Vec<u32> = text.chars.iter().map(|c| c.line).collect();
    assert!(
        lines.windows(2).all(|pair| pair[0] <= pair[1]),
        "chars follow the lines"
    );
}

#[test]
fn a_ligature_is_found_as_letters() {
    // Code 1 is the glyph `fi` (Unicode U+FB01 by its name); code 2 is `fl`,
    // mapped to the two letters by a ToUnicode cmap.
    let cmap = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
                /CMapName /Ligatures def 1 begincodespacerange <00> <FF> endcodespacerange\n\
                1 beginbfchar <02> <0066006C> endbfchar\n\
                endcmap CMapName currentdict /CMap defineresource pop end end";
    let document = open_bytes(one_page(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
         /Encoding << /Differences [1 /fi 2 /fl] >> /ToUnicode 6 0 R >>",
        "BT /F1 12 Tf 72 720 Td (\\001rst \\002ow) Tj ET",
        &[stream(cmap)],
    ));
    let text = document.page_text(0);
    assert_eq!(whole(&text), "first flow");
    assert_eq!(hit_texts(&text, "first"), ["first"]);
    assert_eq!(hit_texts(&text, "FLOW"), ["flow"]);
    assert_eq!(
        text.chars[0].rect, text.chars[1].rect,
        "f and i share the glyph's box"
    );
    assert_ne!(text.chars[1].rect, text.chars[2].rect);
}

#[test]
fn select_between_two_points_covers_the_lines() {
    let document = open("outline.pdf");
    let text = document.page_text(0);
    // From just inside the P of "Page one" (24 pt at y 760) to the end of
    // "Visit" (14 pt at y 660, ending near x 98.4); view y = 842 - user y.
    let range = text.select(Point { x: 73.0, y: 75.0 }, Point { x: 99.0, y: 178.0 });
    assert_eq!(text.text(range.clone()), "Page one\nGo to the end\nVisit");
    let rects = text.rects(range.clone());
    assert_eq!(rects.len(), 3, "{rects:?}");
    assert!(
        rects[0].y1 < rects[1].y0 && rects[1].y1 < rects[2].y0,
        "top down: {rects:?}"
    );
    assert!((rects[2].x1 - 98.4).abs() < 1.0, "{rects:?}");

    // The same pair in reverse gives the same range.
    assert_eq!(
        text.select(Point { x: 99.0, y: 178.0 }, Point { x: 73.0, y: 75.0 }),
        range
    );
    // Past the end of a line takes its last character.
    let tail = text.select(Point { x: 73.0, y: 135.0 }, Point { x: 400.0, y: 135.0 });
    assert_eq!(text.text(tail), "Go to the end");
}

#[test]
fn word_and_line_pick_by_point() {
    let document = open("outline.pdf");
    let text = document.page_text(0);
    // Inside "the" of "Go to the end" (14 pt at y 700, x 110.1 to 129.6).
    let point = Point { x: 118.0, y: 138.0 };
    let word = text.word_at(point).map(|range| text.text(range));
    assert_eq!(word.as_deref(), Some("the"));
    let line = text.line_at(point).map(|range| text.text(range));
    assert_eq!(line.as_deref(), Some("Go to the end"));

    let margin = Point { x: 500.0, y: 400.0 };
    assert_eq!(text.word_at(margin), None);
    assert_eq!(text.line_at(margin), None);
}

#[test]
fn a_font_without_unicode_gives_char_codes_not_a_panic() {
    // Glyph names no table knows and no ToUnicode: the codes stand in.
    let document = open_bytes(one_page(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
         /Encoding << /Differences [65 /zzfoo /zzbar] >> >>",
        "BT /F1 12 Tf 72 720 Td (AB) Tj ET",
        &[],
    ));
    assert_eq!(whole(&document.page_text(0)), "AB");

    // Every fixture page reads without a panic.
    let mut names: Vec<String> = std::fs::read_dir(fixtures())
        .map(|dir| {
            dir.filter_map(Result::ok)
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| name.ends_with(".pdf"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    for name in &names {
        let password = if name == "encrypted-userpw.pdf" {
            "calcita"
        } else {
            ""
        };
        let Ok(document) = Document::open(bytes(name), password) else {
            panic!("{name} does not open");
        };
        for page in 0..document.page_count().min(20) {
            let text = document.page_text(page);
            let covered: usize = text.lines.iter().map(|line| line.len()).sum();
            assert_eq!(
                covered,
                text.chars.len(),
                "{name} page {page}: lines cover the chars"
            );
        }
    }
}

#[test]
fn find_is_case_insensitive() {
    let groff = open("groff-ms-long.pdf");
    let text = groff.page_text(0);
    let upper = text.find("GROFF -MS CON TBL");
    assert_eq!(upper.len(), 1);
    assert_eq!(upper, text.find("groff -ms con tbl"));
    assert_eq!(text.text(upper[0].clone()), "groff -ms con tbl");

    let outline = open("outline.pdf");
    let text = outline.page_text(0);
    assert_eq!(hit_texts(&text, "PAGE ONE"), ["Page one"]);
    assert_eq!(hit_texts(&text, "the"), ["the", "the"]);
    assert!(text.find("").is_empty());
    assert!(text.find("absent").is_empty());
}
