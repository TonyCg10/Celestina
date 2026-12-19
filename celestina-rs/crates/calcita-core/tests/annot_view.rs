// language-contract: product-copy
//! The copy the renderer draws: appearances for what other programs left
//! bare, the multiply group fix, the screen equal to the saved file, and
//! encrypted files refused only for edits.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use calcita_core::annot::edit::{self, Base, Edit, EditSet};
use calcita_core::annot::write::apply_to_bytes;
use calcita_core::annot::{view_copy, AnnotError, Rect, Rgb};
use calcita_render::{Document, Limits, PxRect, Raster};
use lopdf::Object;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../calcita/tests/fixtures")
        .join(name)
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("calcita-core-view-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch directory");
        Self(dir)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, bytes).expect("written");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn read(name: &str) -> Vec<u8> {
    std::fs::read(fixture(name)).expect("fixture")
}

/// Same-length replacement, so the cross-reference offsets stay right.
fn swapped(mut bytes: Vec<u8>, from: &str, to: &str) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    let at = bytes
        .windows(from.len())
        .position(|window| window == from.as_bytes())
        .expect("the text is in the fixture");
    bytes[at..at + from.len()].copy_from_slice(to.as_bytes());
    bytes
}

fn draw(bytes: &[u8], page: usize, scale: f32) -> Raster {
    let document = Document::open(Arc::from(bytes), "").expect("opens");
    let (w, h) = document.page_size(page);
    let region = PxRect::new(
        0,
        0,
        ((w * scale).ceil() as u32).min(1024),
        ((h * scale).ceil() as u32).min(1024),
    );
    document
        .render(page, scale, region, &Limits::default())
        .expect("renders")
}

fn count(raster: &Raster, wanted: impl Fn(&[u8]) -> bool) -> usize {
    raster.rgba.chunks_exact(4).filter(|px| wanted(px)).count()
}

fn dark(raster: &Raster) -> usize {
    count(raster, |px| {
        u32::from(px[0]) + u32::from(px[1]) + u32::from(px[2]) < 3 * 128
    })
}

fn inked(raster: &Raster) -> usize {
    count(raster, |px| px[0] < 250 || px[1] < 250 || px[2] < 250)
}

/// One blank 200x200 page with `annotation` as its only annotation.
fn page_with(annotation: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Annots [5 0 R] >>"
            .to_owned(),
        "<< /Length 0 >>\nstream\n\nendstream".to_owned(),
        annotation.to_owned(),
    ];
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
    out
}

#[test]
fn annotations_without_ap_get_one() {
    let scratch = Scratch::new("bare");
    let quads = "/QuadPoints [40 160 160 160 40 140 160 140]";
    let cases = [
        format!("/Subtype /Highlight /Rect [40 140 160 160] {quads} /C [1 0 0]"),
        format!("/Subtype /Underline /Rect [40 140 160 160] {quads} /C [1 0 0]"),
        format!("/Subtype /StrikeOut /Rect [40 140 160 160] {quads} /C [1 0 0]"),
        "/Subtype /Ink /Rect [20 20 180 180] /InkList [[30 30 170 170]] /C [1 0 0] /BS << /W 6 >>"
            .to_owned(),
        "/Subtype /Square /Rect [30 30 170 170] /C [1 0 0] /BS << /W 6 >> /IC [0 0 1]".to_owned(),
        "/Subtype /Circle /Rect [30 30 170 170] /C [1 0 0] /BS << /W 6 /S /D /D [4 2] >> /CA 0.5"
            .to_owned(),
        "/Subtype /Text /Rect [30 30 60 60] /Contents (note)".to_owned(),
        "/Subtype /FreeText /Rect [20 20 180 180] /Contents (Hello) /DA (/Helv 24 Tf 0 0 0 rg)"
            .to_owned(),
    ];
    for annotation in cases {
        let bytes = page_with(&format!("<< /Type /Annot {annotation} /F 4 /P 3 0 R >>"));
        assert_eq!(inked(&draw(&bytes, 0, 1.0)), 0, "{annotation}: bare");
        let path = scratch.write("bare.pdf", &bytes);
        let copy = view_copy(&path, None).expect("copy");
        assert!(
            copy.starts_with(&bytes),
            "{annotation}: the original is a prefix"
        );
        let document = lopdf::Document::load_mem(&copy).expect("parses");
        let drawn = document.get_dictionary((5, 0)).expect("annotation");
        assert!(
            drawn
                .get(b"AP")
                .ok()
                .and_then(|ap| ap.as_dict().ok())
                .is_some_and(|ap| ap.has(b"N")),
            "{annotation}: has an appearance"
        );
        assert!(inked(&draw(&copy, 0, 1.0)) > 100, "{annotation}: drawn");
    }
}

#[test]
fn a_foreign_ap_is_untouched() {
    let path = fixture("annotated.pdf");
    let original = read("annotated.pdf");
    assert_eq!(view_copy(&path, None).expect("copy"), original);
}

#[test]
fn multiply_group_highlight_shows_the_text() {
    let scratch = Scratch::new("group");
    let grouped = read("highlight-group-multiply.pdf");
    let plain = swapped(
        grouped.clone(),
        "/Group << /S /Transparency /CS /DeviceRGB >>",
        &" ".repeat("/Group << /S /Transparency /CS /DeviceRGB >>".len()),
    );
    let path = scratch.write("group.pdf", &grouped);
    let copy = view_copy(&path, None).expect("copy");
    let document = lopdf::Document::load_mem(&copy).expect("parses");
    let form = document
        .get_object((8, 0))
        .and_then(Object::as_stream)
        .expect("the appearance");
    assert!(!form.dict.has(b"Group"), "no group in the copy");
    let hidden = dark(&draw(&grouped, 0, 2.0));
    let shown = dark(&draw(&copy, 0, 2.0));
    assert_eq!(shown, dark(&draw(&plain, 0, 2.0)), "as without the group");
    assert!(shown > hidden, "the text shows ({shown} against {hidden})");
}

#[test]
fn the_screen_equals_the_saved_file() {
    let path = fixture("annotated.pdf");
    let base = Base::read(&path).expect("base");
    let page = base.boxes[0];
    let mut edits = EditSet::new();
    let highlight = edit::highlight(
        page,
        0,
        &[Rect::new(72.0, 300.0, 300.0, 330.0)],
        Rgb { r: 0, g: 200, b: 0 },
    )
    .expect("highlight");
    edits.push(&base, Edit::Add(highlight)).expect("added");
    let existing = base
        .annotations
        .iter()
        .find(|annotation| matches!(annotation.kind, calcita_core::annot::Kind::Ink { .. }))
        .expect("ink")
        .id
        .clone();
    edits
        .push(
            &base,
            Edit::Move(existing, Rect::new(300.0, 300.0, 450.0, 420.0)),
        )
        .expect("moved");
    let saved = apply_to_bytes(&path, &edits).expect("saved");
    let screen = view_copy(&path, Some(&edits)).expect("copy");
    let (saved, screen) = (draw(&saved, 0, 1.5), draw(&screen, 0, 1.5));
    assert_eq!(saved.px, screen.px);
    assert!(saved.rgba == screen.rgba, "the same pixels");
}

#[test]
fn widgets_without_appearance_are_stamped() {
    let scratch = Scratch::new("widget");
    let bare = swapped(
        read("form.pdf"),
        "/AP << /N 23 0 R >>",
        "/AQ << /N 23 0 R >>",
    );
    let path = scratch.write("bare.pdf", &bare);
    let copy = view_copy(&path, None).expect("copy");
    let document = lopdf::Document::load_mem(&copy).expect("parses");
    let widget = document.get_dictionary((21, 0)).expect("widget");
    assert!(widget.has(b"AP"), "the widget has an appearance now");
    assert!(
        dark(&draw(&copy, 1, 2.0)) > dark(&draw(&bare, 1, 2.0)),
        "its text shows"
    );
}

#[test]
fn encrypted_is_refused_for_edits_only() {
    let path = fixture("encrypted-aesv2.pdf");
    assert_eq!(
        view_copy(&path, None).expect("as it is"),
        read("encrypted-aesv2.pdf")
    );
    let refused = view_copy(&path, Some(&EditSet::new()));
    assert!(matches!(refused, Err(AnnotError::Encrypted)), "{refused:?}");
}

#[test]
fn a_bare_free_text_follows_its_opacity() {
    let scratch = Scratch::new("freetext-ca");
    let ink = |extra: &str| {
        let bytes = page_with(&format!(
            "<< /Type /Annot /Subtype /FreeText /Rect [20 20 180 180] /Contents (Hello) \
             /DA (/Helv 48 Tf 0 0 0 rg) {extra} /F 4 /P 3 0 R >>"
        ));
        let path = scratch.write("ca.pdf", &bytes);
        let copy = view_copy(&path, None).expect("copy");
        let raster = draw(&copy, 0, 1.0);
        raster
            .rgba
            .chunks_exact(4)
            .map(|px| 255 - usize::from(px[0]))
            .sum::<usize>()
    };
    let (solid, half) = (ink(""), ink("/CA 0.5"));
    assert!(solid > 1000, "drawn ({solid})");
    assert!(half * 10 < solid * 7, "lighter ({half} against {solid})");
}
