//! Links the system CEF (/usr/lib/cef) at build time and through the rpath at run time.
fn main() {
    println!("cargo::rustc-link-search=native=/usr/lib/cef");
    println!("cargo::rustc-link-arg=-Wl,-rpath,/usr/lib/cef");
}
