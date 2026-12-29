//! Test helper: a binary with the drawing hook, printing the pixels of the
//! picture of the file named (exit 1 for none, 2 for an error).

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    celestina_fileart::worker::run_if_asked();
    let Some(path) = std::env::args_os().nth(1) else {
        return ExitCode::from(2);
    };
    match celestina_fileart::art(Path::new(&path), 64) {
        Ok(Some(art)) => match std::io::stdout().write_all(&art.rgba) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::from(2),
        },
        Ok(None) => ExitCode::from(1),
        Err(_) => ExitCode::from(2),
    }
}
