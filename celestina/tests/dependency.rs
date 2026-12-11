//! The shell depends on `celestina-app` (ADR 0016): the controls and glyph
//! motion of the suite's identity direction come from it, so the normal
//! dependency graph of the `celestina` package must name it.

use std::path::Path;
use std::process::Command;

#[test]
fn the_shell_depends_on_celestina_app() {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let out = Command::new(cargo)
        .args([
            "tree",
            "-p",
            "celestina",
            "--edges",
            "normal",
            "--depth",
            "1",
            "--locked",
        ])
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")))
        .output()
        .expect("cargo runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let tree = String::from_utf8_lossy(&out.stdout);
    assert!(
        tree.lines().any(|line| line.contains("celestina-app v")),
        "celestina-app is not a direct normal dependency of celestina:\n{tree}"
    );
}
