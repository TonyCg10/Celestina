//! Gives the harness binary the rpath to the system CEF (/usr/lib/cef).
fn main() {
    println!("cargo::rustc-link-arg-tests=-Wl,-rpath,/usr/lib/cef");
}
