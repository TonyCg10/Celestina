//! `pirita`: the Windows games and programs centre. The window opens here;
//! never run it against the real session from a development session.

use std::process::ExitCode;

use celestina_app::{activation::Handoff, run};
use pirita::{
    activation::{self, Ask},
    app::{window_options, Message, Pirita},
    args::{Args, Mode},
};

fn main() -> ExitCode {
    // A child asked to draw a PDF or SVG does that and exits, before anything
    // else exists.
    celestina_fileart::worker::run_if_asked();
    match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => match args.mode {
            Mode::Window => window(&args, Ask::Window),
            Mode::Console => window(&args, Ask::Console),
            Mode::Program(ref id) => window(&args, Ask::Program(id.clone())),
            Mode::Run(id) => pirita::run::main(id),
            Mode::Over(ref id) => pirita::over::main(id.clone(), &args.common),
        },
        Err(problem) => {
            eprintln!(
                "pirita: {problem}\nusage: pirita [--consola | --run ID | --sobre ID | --programa ID] [--exit-after SECONDS] [--metrics]"
            );
            ExitCode::from(2)
        }
    }
}

fn window(args: &Args, ask: Ask) -> ExitCode {
    // Claim the name before any window exists: a second launch hands over to
    // the first and exits 0 here.
    let raise: Handoff<Message> = Handoff::new();
    let owner = activation::claim(&raise, &ask);
    let options = window_options(args.common.exit_after, args.common.metrics);
    let page = match &ask {
        Ask::Program(id) => Some(id.clone()),
        _ => None,
    };
    let app = Pirita::from_env()
        .starting_in_console(ask == Ask::Console)
        .starting_on(page);
    let posts = app.posts();
    let outcome = run(app, options, |sender| {
        raise.connect_sender(sender.clone());
        posts.connect(sender.clone());
        let _ = sender.send(Message::Start);
        // Requests that arrived before the loop ran are delivered now.
        if let Some(owner) = &owner {
            owner.attach();
        }
    });
    match outcome {
        Ok(summary) => {
            if let Some(summary) = summary {
                eprintln!("{summary}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("pirita: {error}");
            ExitCode::FAILURE
        }
    }
}
