//! The greeter's dependency closure against the checked-in allow list (greeter
//! design §6 item 12, as `celestina-lock`'s `closure.rs`), and the names that
//! must never be in it: the greeter links no image decoder, no PAM, no
//! compositor IPC and nothing of the lock.

use std::collections::BTreeSet;
use std::process::Command;

/// Names that are in no closure of the greeter and in no allow list.
const FORBIDDEN: [&str; 6] = [
    "image",
    "pam",
    "pam-sys",
    "niri-ipc",
    "celestina-lock",
    "celestina-lock-verify",
];

fn names(text: &str) -> BTreeSet<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

fn allowed() -> BTreeSet<String> {
    names(include_str!("closure.allow"))
}

fn closure() -> BTreeSet<String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(cargo)
        .args([
            "tree",
            "--offline",
            "--locked",
            "-p",
            "celestina-greeter",
            "-e",
            "normal",
            "--prefix",
            "none",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run cargo tree");
    assert!(
        output.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("utf-8")
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

/// (in the closure but not allowed, allowed but not in the closure).
fn drift(found: &BTreeSet<String>, allowed: &BTreeSet<String>) -> (Vec<String>, Vec<String>) {
    (
        found.difference(allowed).cloned().collect(),
        allowed.difference(found).cloned().collect(),
    )
}

/// The forbidden names present in `set`.
fn forbidden_in(set: &BTreeSet<String>) -> Vec<&'static str> {
    FORBIDDEN
        .into_iter()
        .filter(|name| set.contains(*name))
        .collect()
}

#[test]
fn the_transitive_closure_equals_the_allow_list() {
    let (unexpected, missing) = drift(&closure(), &allowed());
    assert!(
        unexpected.is_empty() && missing.is_empty(),
        "new in the closure: {unexpected:?}; listed but gone: {missing:?}"
    );
}

#[test]
fn no_image_pam_compositor_ipc_or_lock_crate_is_linked() {
    assert_eq!(forbidden_in(&closure()), Vec::<&str>::new());
    assert_eq!(forbidden_in(&allowed()), Vec::<&str>::new());
}

#[test]
fn the_allow_list_names_the_greeter_and_its_domain() {
    let allowed = allowed();
    for name in ["celestina-greeter", "celestina-greetd", "celestina-core"] {
        assert!(allowed.contains(name), "{name}");
    }
}

/// The comparison and the forbidden check report what they should: a crate
/// that appears, a crate that goes, and each forbidden name.
#[test]
fn the_comparison_bites() {
    let allow: BTreeSet<String> = names("# c\na\nb\n");
    let same = names("a\nb\n");
    assert_eq!(drift(&same, &allow), (Vec::new(), Vec::new()));
    let grown = names("a\nb\nimage\n");
    assert_eq!(drift(&grown, &allow).0, vec!["image".to_owned()]);
    let shrunk = names("a\n");
    assert_eq!(drift(&shrunk, &allow).1, vec!["b".to_owned()]);
    for name in FORBIDDEN {
        let set = names(&format!("a\n{name}\n"));
        assert_eq!(forbidden_in(&set), vec![name]);
    }
    assert!(forbidden_in(&names("a\nimage-webp\nlibpam-x\n")).is_empty());
}
