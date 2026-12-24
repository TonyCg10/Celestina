//! `turmalina`: the peripherals window. Never run it against the real
//! session from a development session: use `TURMALINA_FAKE=1`.

use std::process::ExitCode;

use celestina_app::{args::CommonArgs, mode::Mode, run};
use turmalina::{
    app::{window_options, Message, Turmalina, Workers},
    source::{source_of, VARIABLE},
};

fn main() -> ExitCode {
    let mut words = std::env::args_os().skip(1);
    let common = match CommonArgs::take(&mut words) {
        Ok(common) => common,
        Err(problem) => return usage(&problem.to_string()),
    };
    if let Some(extra) = words.next() {
        return usage(&format!("unexpected argument {}", extra.to_string_lossy()));
    }
    let mode = Mode::from_env(VARIABLE);
    if mode == Mode::Fake {
        eprintln!("turmalina: {VARIABLE}=1, the preview's devices");
    }
    let workers = Workers::new(source_of(mode));
    let app = Turmalina::new(workers.clone());
    let options = window_options(common.exit_after, common.metrics);
    let outcome = run(app, options, move |sender| {
        workers.connect(sender.clone());
        workers.watch();
        // The first read, once the loop can take its answer.
        let _ = sender.send(Message::Started);
    });
    match outcome {
        Ok(summary) => {
            if let Some(summary) = summary {
                eprintln!("{summary}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("turmalina: {error}");
            ExitCode::FAILURE
        }
    }
}

fn usage(problem: &str) -> ExitCode {
    eprintln!("turmalina: {problem}\nusage: turmalina [--exit-after SECONDS] [--metrics]");
    ExitCode::from(2)
}
