//! The rejecting script run whole by node on made-up notices (`notices.mjs`): what it clicks, what it refuses and what it reports.

use std::{error::Error, path::Path, process::Command, sync::OnceLock};

/// Runs one case. Without node it fails: a guard nobody ran is no guard.
fn case(name: &str) -> Result<(), Box<dyn Error>> {
    static SCRIPT: OnceLock<String> = OnceLock::new();
    let script = SCRIPT.get_or_init(|| {
        berilo_consent::script("(word) => reports.push(word)", "(take) => ears.push(take)")
    });
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("notices-{name}.js"));
    std::fs::write(&file, script)?;
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/notices.mjs");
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
    an_accept_click_is_refused
    a_rejecting_text_is_pressed
    the_reject_button_goes_first
    a_bare_button_of_a_page_is_left
    save_with_a_toggle_on_is_refused
    a_save_with_every_toggle_off_is_sent
    done_is_not_a_result
    pay_wall_is_left
    ad_frames_get_no_script
    nothing_runs_before_berilo_says_so
    a_stop_ends_the_run
}
