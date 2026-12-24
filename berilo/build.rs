//! Gives Berilo's binaries the rpath to the system CEF (/usr/lib/cef).
//! The engine's own link arg reaches only the engine's targets, not a dependent's.
fn main() {
    println!("cargo::rustc-link-arg-bins=-Wl,-rpath,/usr/lib/cef");
}
