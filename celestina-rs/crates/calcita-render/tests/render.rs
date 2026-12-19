//! Render core over the committed fixtures and a few generated documents.

use std::path::PathBuf;
use std::sync::Arc;

use calcita_render::{Document, Limits, OpenError, PxRect, Raster, RenderError};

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

fn open(name: &str) -> Document {
    match Document::open(bytes(name), "") {
        Ok(document) => document,
        Err(error) => panic!("{name}: {error}"),
    }
}

fn draw(document: &Document, page: usize, scale: f32, region: PxRect) -> Raster {
    match document.render(page, scale, region, &Limits::default()) {
        Ok(raster) => raster,
        Err(error) => panic!("page {page}: {error}"),
    }
}

fn dark_share(raster: &Raster) -> f64 {
    let dark = raster
        .rgba
        .chunks_exact(4)
        .filter(|px| u32::from(px[0]) + u32::from(px[1]) + u32::from(px[2]) < 3 * 128)
        .count();
    dark as f64 / (raster.rgba.len() / 4) as f64
}

fn fit(size: (f32, f32)) -> PxRect {
    PxRect::new(
        0,
        0,
        (size.0.ceil() as u32).min(1024),
        (size.1.ceil() as u32).min(1024),
    )
}

fn generated(width: u32, height: u32, content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Contents 4 0 R >>"),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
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
fn every_fixture_opens_and_renders() {
    let mut names: Vec<String> = std::fs::read_dir(fixtures())
        .map(|dir| {
            dir.filter_map(Result::ok)
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| name.ends_with(".pdf"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    assert!(names.len() >= 12, "fixtures found: {names:?}");
    for name in &names {
        let password = if name == "encrypted-userpw.pdf" {
            "calcita"
        } else {
            ""
        };
        let document = match Document::open(bytes(name), password) {
            Ok(document) => document,
            Err(error) => panic!("{name}: {error}"),
        };
        assert!(document.page_count() >= 1, "{name}");
        for page in [0, document.page_count() - 1] {
            let region = fit(document.page_size(page));
            let raster = draw(&document, page, 1.0, region);
            assert_eq!(raster.px, (region.w, region.h), "{name}");
            assert_eq!(
                raster.rgba.len(),
                (region.w * region.h * 4) as usize,
                "{name}"
            );
            assert!(
                raster.rgba.chunks_exact(4).all(|px| px[3] == 255),
                "{name}: paper is opaque"
            );
        }
    }
}

#[test]
fn rotated_pages_swap_sides_with_the_rotation() {
    let document = open("rotated.pdf");
    let sizes: Vec<(f32, f32)> = (0..document.page_count())
        .map(|i| document.page_size(i))
        .collect();
    assert_eq!(
        sizes,
        [
            (595.0, 842.0),
            (842.0, 595.0),
            (595.0, 842.0),
            (842.0, 595.0)
        ]
    );
}

#[test]
fn encrypted_needs_a_password_then_opens() {
    for name in ["encrypted-rc4.pdf", "encrypted-aesv2.pdf"] {
        let document = open(name);
        assert_eq!(document.page_count(), 3, "{name}");
        let raster = draw(&document, 0, 1.0, fit(document.page_size(0)));
        assert!(dark_share(&raster) > 0.0005, "{name}: text is drawn");
    }
    assert_eq!(
        Document::open(bytes("encrypted-userpw.pdf"), "").err(),
        Some(OpenError::PasswordRequired)
    );
    match Document::open(bytes("encrypted-userpw.pdf"), "calcita") {
        Ok(document) => {
            let raster = draw(&document, 0, 1.0, fit(document.page_size(0)));
            assert!(dark_share(&raster) > 0.0005);
        }
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn wrong_password_is_named() {
    assert_eq!(
        Document::open(bytes("encrypted-userpw.pdf"), "nope").err(),
        Some(OpenError::WrongPassword)
    );
}

#[test]
fn a_region_equals_the_crop_of_the_whole_page() {
    let document = open("outline.pdf");
    let (width, height) = document.page_size(0);
    let whole = draw(
        &document,
        0,
        1.0,
        PxRect::new(0, 0, width as u32, height as u32),
    );
    let part = PxRect::new(60, 50, 300, 120);
    let tile = draw(&document, 0, 1.0, part);
    let stride = whole.px.0 as usize * 4;
    let mut crop = Vec::new();
    for row in part.y..part.y + part.h {
        let start = row as usize * stride + part.x as usize * 4;
        crop.extend_from_slice(&whole.rgba[start..start + part.w as usize * 4]);
    }
    assert!(dark_share(&tile) > 0.0, "the crop holds ink");
    assert_eq!(tile.rgba, crop);
}

#[test]
fn jbig2_and_scan_fixtures_draw_ink() {
    for name in ["jbig2-mmr.pdf", "scan-like.pdf"] {
        let document = open(name);
        let raster = draw(&document, 0, 1.0, PxRect::new(0, 0, 595, 842));
        let share = dark_share(&raster);
        assert!(share > 0.01, "{name}: dark share {share}");
    }
}

#[test]
fn an_oversized_page_is_clamped() {
    let content = "0 g 0 0 28800 100 re f";
    let document = match Document::open(generated(28_800, 100, content).into(), "") {
        Ok(document) => document,
        Err(error) => panic!("{error}"),
    };
    assert_eq!(document.page_size(0), (28_800.0, 100.0));
    let limits = Limits::default();
    let inside = match document.render(0, 1.0, PxRect::new(14_000, 0, 400, 50), &limits) {
        Ok(raster) => raster,
        Err(error) => panic!("{error}"),
    };
    assert!(
        dark_share(&inside) > 0.99,
        "the shrunk page still holds its ink"
    );
    let beyond = match document.render(0, 1.0, PxRect::new(14_500, 0, 100, 50), &limits) {
        Ok(raster) => raster,
        Err(error) => panic!("{error}"),
    };
    assert_eq!(dark_share(&beyond), 0.0, "nothing past the clamped width");
    assert_eq!(
        document
            .render(0, 1.0, PxRect::new(0, 0, 1025, 10), &limits)
            .err(),
        Some(RenderError::BadRegion)
    );
    assert_eq!(
        document
            .render(0, 0.0, PxRect::new(0, 0, 10, 10), &limits)
            .err(),
        Some(RenderError::BadScale)
    );
    assert_eq!(
        document
            .render(3, 1.0, PxRect::new(0, 0, 10, 10), &limits)
            .err(),
        Some(RenderError::NoSuchPage { index: 3, count: 1 })
    );
}

#[test]
fn damaged_bytes_are_refused_without_panic() {
    let whole = bytes("outline.pdf");
    let mut cases: Vec<Vec<u8>> = vec![Vec::new(), b"%PDF-1.4\n".to_vec()];
    for keep in [20, whole.len() / 3, whole.len() / 2, whole.len() - 40] {
        cases.push(whole[..keep].to_vec());
    }
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut noise = |len: usize| -> Vec<u8> {
        (0..len)
            .map(|_| {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (state >> 33) as u8
            })
            .collect()
    };
    cases.push(noise(4096));
    let mut spoiled = whole.to_vec();
    spoiled.splice(100..200, noise(100));
    cases.push(spoiled);

    for (index, case) in cases.into_iter().enumerate() {
        let random = index == 6;
        match Document::open(case.into(), "") {
            Ok(document) => {
                for page in 0..document.page_count().min(3) {
                    let _ =
                        document.render(page, 1.0, PxRect::new(0, 0, 64, 64), &Limits::default());
                }
            }
            Err(OpenError::Damaged(_)) => {}
            Err(other) => assert!(!random, "case {index}: {other}"),
        }
    }
    assert!(matches!(
        Document::open(Vec::new().into(), ""),
        Err(OpenError::Damaged(_))
    ));
}
