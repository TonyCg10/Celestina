//! The reading script run whole by node on made-up pages (`view.mjs`): when it offers the button, what of an article it draws and how it gives the page back.

use std::{error::Error, path::Path, process::Command};

/// Runs one case. Without node it fails: a sanitiser nobody ran is none.
fn case(name: &str) -> Result<(), Box<dyn Error>> {
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("reader-{name}.js"));
    std::fs::write(
        &file,
        berilo_reader::script(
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
    button_only_with_an_article
    a_page_its_script_draws_is_looked_at_again
    handlers_and_scripts_are_stripped
    leaving_restores_the_page
}
