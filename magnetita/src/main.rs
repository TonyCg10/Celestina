//! `magnetita`: the phone link written in Rust (plan
//! `2026-12-16-magnetita-rust-plan.md`). Never run it against the real
//! session or the real daemon from a development session: use a nested niri
//! with `MAGNETITA_FAKE=1`.

use std::{path::PathBuf, process::ExitCode, sync::Arc};

use celestina_app::{mode::Mode, run, AppError};
use magnetita::{
    app::{window_options, Magnetita, Message, Workers},
    args::Args,
    fake,
    mirror::{
        link::{BusLink, FakeLink, MirrorLink},
        mirror_options, Mirror,
    },
    send::{self, Step},
    source::source_of,
};

fn main() -> ExitCode {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    let args = match Args::parse(std::env::args_os().skip(1), &cwd) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "magnetita: {problem}\nusage: magnetita [--send PATH…] [--mirror] [--pick-app] [--exit-after SECONDS] [--metrics] [--log-sections]"
            );
            return ExitCode::from(2);
        }
    };
    // Only `--send` sends: a file given without it opens the window as usual.
    for ignored in &args.ignored {
        eprintln!(
            "magnetita: ignoring {} (use --send to send it)",
            ignored.display()
        );
    }
    let mode = Mode::from_env(fake::VARIABLE);
    if let Some(request) = &args.send {
        let source = source_of(mode);
        return match send::step(request, &*source) {
            Step::Exit(code) => ExitCode::from(code),
            Step::Choose(chooser) => {
                if let Err(error) =
                    send::run_chooser(chooser, source, args.common.exit_after, args.common.metrics)
                {
                    eprintln!("magnetita: {error}");
                    return ExitCode::FAILURE;
                }
                send::exit_code()
            }
        };
    }
    if mode == Mode::Fake {
        eprintln!("magnetita: {}=1, the scripted phone", fake::VARIABLE);
    }
    let link: Arc<dyn MirrorLink> = match mode {
        Mode::Real => Arc::new(BusLink),
        Mode::Fake => Arc::new(FakeLink::from_env()),
    };
    if args.mirror {
        let app = Mirror::new(link);
        let jobs = app.jobs();
        let options = mirror_options(args.common.exit_after, args.common.metrics);
        return finish(run(app, options, move |sender| jobs.start(sender)));
    }
    let workers = Workers::new(source_of(mode));
    let mirror = Mirror::hosted(link);
    let jobs = mirror.jobs();
    let app = Magnetita::new(workers.clone())
        .logging_sections(args.common.log_sections)
        .picking_app(args.pick_app)
        .hosting_mirror(mirror);
    let options = window_options(false, args.common.exit_after, args.common.metrics);
    let outcome = run(app, options, |sender| {
        workers.connect(sender.clone());
        workers.watch();
        // The first read, once the loop can take its answer.
        let _ = sender.send(Message::Started);
        jobs.start_hosted(move || {
            let sender = sender.clone();
            Box::new(move |message| sender.send(Message::Mirror(message)).is_ok())
        });
    });
    finish(outcome)
}

/// The exit code of a finished loop, with its summary on stderr.
fn finish(outcome: Result<Option<String>, AppError>) -> ExitCode {
    match outcome {
        Ok(summary) => {
            if let Some(summary) = summary {
                eprintln!("{summary}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("magnetita: {error}");
            ExitCode::FAILURE
        }
    }
}
