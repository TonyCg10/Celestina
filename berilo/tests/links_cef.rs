//! The installed binary must find libcef.so without LD_LIBRARY_PATH (rpath to /usr/lib/cef).
use std::error::Error;
use std::process::Command;

#[test]
fn the_browser_finds_the_system_cef_on_its_own() -> Result<(), Box<dyn Error>> {
    let out = Command::new("ldd")
        .arg(env!("CARGO_BIN_EXE_berilo"))
        .env_remove("LD_LIBRARY_PATH")
        .output()?;
    let text = String::from_utf8(out.stdout)?;
    assert!(
        text.contains("libcef.so => /usr/lib/cef/libcef.so"),
        "libcef.so does not resolve to /usr/lib/cef:\n{text}"
    );
    Ok(())
}
