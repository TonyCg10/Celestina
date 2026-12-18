//! The gallery of `celestina-app`: its body lives in `celestina-gallery`
//! (the crate-size cap); the smoke phase `appwindow` builds this example.
#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    celestina_gallery::main()
}
