//! PDF and SVG through the drawing child, asked for by a binary that has the
//! hook (`src/bin/fileart-probe.rs`); this test process has none.

use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use image::{ImageFormat, Rgba, RgbaImage};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

type Test = Result<(), Box<dyn std::error::Error>>;

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const SIDE: usize = 64;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> std::io::Result<Scratch> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "fileart-worker-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Scratch(dir))
    }

    fn write(&self, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        let path = self.0.join(name);
        fs::write(&path, bytes)?;
        Ok(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The pixels the probe prints; `None` when the file gives no picture.
fn drawn(path: &Path) -> Result<Option<Vec<u8>>, Box<dyn std::error::Error>> {
    let run = Command::new(env!("CARGO_BIN_EXE_fileart-probe"))
        .arg(path)
        .output()?;
    match run.status.code() {
        Some(0) if run.stdout.len() == SIDE * SIDE * 4 => Ok(Some(run.stdout)),
        Some(1) => Ok(None),
        code => Err(format!("the probe ended with {code:?}").into()),
    }
}

fn pixel(picture: &[u8], x: usize, y: usize) -> &[u8] {
    &picture[(y * SIDE + x) * 4..][..4]
}

fn centre(path: &Path) -> Result<Option<Vec<u8>>, Box<dyn std::error::Error>> {
    Ok(drawn(path)?.map(|picture| pixel(&picture, SIDE / 2, SIDE / 2).to_vec()))
}

/// A one-page PDF, half as wide as tall, filled with red.
fn pdf() -> Vec<u8> {
    let content = "1 0 0 rg 0 0 100 200 re f";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 200] /Contents 4 0 R >>".to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut file = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(file.len());
        file.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let table = file.len();
    file.push_str("xref\n0 5\n0000000000 65535 f \n");
    for offset in offsets {
        file.push_str(&format!("{offset:010} 00000 n \n"));
    }
    file.push_str(&format!(
        "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n"
    ));
    file.into_bytes()
}

fn svg(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\">{body}</svg>"
    )
}

fn blue() -> String {
    svg("<rect width=\"16\" height=\"16\" fill=\"#0000ff\"/>")
}

fn png() -> Result<Vec<u8>, image::ImageError> {
    let mut bytes = Cursor::new(Vec::new());
    RgbaImage::from_pixel(16, 16, Rgba(RED)).write_to(&mut bytes, ImageFormat::Png)?;
    Ok(bytes.into_inner())
}

/// A launcher whose icon is the SVG `body`.
fn launcher(scratch: &Scratch, body: &str) -> std::io::Result<PathBuf> {
    let icon = scratch.write("icon.svg", body.as_bytes())?;
    let entry = format!(
        "[Desktop Entry]\nType=Application\nIcon={}\n",
        icon.display()
    );
    scratch.write("a.desktop", entry.as_bytes())
}

/// An EPUB whose cover is the SVG `cover`.
fn epub(scratch: &Scratch, cover: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in [
        (
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="a.opf"/></rootfiles></container>"#,
        ),
        (
            "a.opf",
            r#"<package><manifest><item id="c" properties="cover-image" href="c.svg"/></manifest></package>"#,
        ),
        ("c.svg", cover),
    ] {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(body.as_bytes())?;
    }
    Ok(scratch.write("a.epub", &zip.finish()?.into_inner())?)
}

#[test]
fn a_pdf_shows_its_first_page() -> Test {
    let scratch = Scratch::new()?;
    let path = scratch.write("a.pdf", &pdf())?;
    let page = drawn(&path)?.ok_or("no art")?;
    assert_eq!(pixel(&page, SIDE / 2, SIDE / 2), RED);
    // The sides stay clear.
    assert_eq!(pixel(&page, 0, SIDE / 2), [0; 4]);
    let large = scratch.write("big.pdf", b"")?;
    fs::File::options()
        .write(true)
        .open(&large)?
        .set_len(64 * 1024 * 1024 + 1)?;
    assert_eq!(drawn(&large)?, None);
    Ok(())
}

#[test]
fn a_broken_pdf_gives_nothing() -> Test {
    let scratch = Scratch::new()?;
    let whole = pdf();
    for length in (0..whole.len()).step_by(37) {
        let path = scratch.write("a.pdf", &whole[..length])?;
        drawn(&path)?;
    }
    let path = scratch.write("a.pdf", &[0x5a; 512])?;
    assert_eq!(drawn(&path)?, None);
    Ok(())
}

#[test]
fn svg_is_drawn_from_an_icon_file_and_from_inside_a_zip() -> Test {
    let scratch = Scratch::new()?;
    assert_eq!(centre(&launcher(&scratch, &blue())?)?, Some(BLUE.to_vec()));
    assert_eq!(centre(&epub(&scratch, &blue())?)?, Some(BLUE.to_vec()));
    Ok(())
}

#[test]
fn an_svg_loads_nothing_from_outside() -> Test {
    let scratch = Scratch::new()?;
    let outside = scratch.write("secret.png", &png()?)?;
    let body = svg(&format!(
        "<image href=\"{}\" width=\"16\" height=\"16\"/>",
        outside.display()
    ));
    // Nothing is left to see, so there is no picture.
    assert_eq!(drawn(&launcher(&scratch, &body)?)?, None);
    Ok(())
}

#[test]
fn a_hostile_svg_costs_only_the_child() -> Test {
    let scratch = Scratch::new()?;
    // Deep enough to overflow a stack.
    let nested = svg(&format!(
        "{}<rect width=\"9\" height=\"9\"/>{}",
        "<svg width=\"16\" height=\"16\">".repeat(5000),
        "</svg>".repeat(5000)
    ));
    assert_eq!(drawn(&epub(&scratch, &nested)?)?, None);
    // Octaves without end: only the deadline stops this one.
    let slow = svg(
        "<filter id=\"f\"><feTurbulence numOctaves=\"1000000000\" baseFrequency=\"0.1\"/></filter>\
         <rect width=\"16\" height=\"16\" filter=\"url(#f)\"/>",
    );
    let started = Instant::now();
    assert_eq!(drawn(&launcher(&scratch, &slow)?)?, None);
    assert!(started.elapsed() < Duration::from_secs(20));
    Ok(())
}
