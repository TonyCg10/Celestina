//! The skipping script run whole by node on a made-up watch page (`view.mjs`): what it reports, what it jumps over and what an undo gives back.

use std::{error::Error, path::Path, process::Command};

/// Runs one case. Without node it fails.
fn case(name: &str) -> Result<(), Box<dyn Error>> {
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sponsor-{name}.js"));
    std::fs::write(
        &file,
        berilo_sponsor::script(
            "(word) => reports.push(word)",
            "(take) => { globalThis.command = take; }",
        ),
    )?;
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/view.mjs");
    let ran = Command::new("node")
        .arg(cases)
        .arg(&file)
        .arg(name)
        .output()?;
    std::fs::remove_file(&file)?;
    if ran.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&ran.stderr).into())
}

macro_rules! cases {
    ($($name:ident)+) => {
        $(#[test] fn $name() -> Result<(), Box<dyn Error>> { case(stringify!($name)) })+
    };
}

cases! {
    it_reports_the_video_once
    it_skips_and_goes_back
    an_advert_and_another_video_are_left
    another_site_gets_nothing
}
