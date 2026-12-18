//! `grafita-rust`: the text editor written in Rust (plan
//! `2026-12-18-grafita-rust-plan.md`). Never run it against the real session
//! from a development session: use a nested niri.

use std::{
    process::ExitCode,
    sync::{Arc, Mutex},
};

use celestina_app::{activation::Handoff, run, Sender};
use celestina_core::CancellationToken;
use celestina_syntax::Grammars;
use grafita_core::recent;
use grafita_rust::{
    activation,
    app::{window_options, Grafita, Message, Poster},
    args::Args,
    preferences::Settings,
};

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "grafita-rust: {problem}\nusage: grafita-rust [--exit-after SECONDS] [--metrics] [FILE|URI…]"
            );
            return ExitCode::from(2);
        }
    };
    // Absolute paths, so a running window they are handed to reads the same
    // files whatever its own working directory.
    let paths: Vec<_> = args
        .paths
        .iter()
        .map(|path| std::path::absolute(path).unwrap_or_else(|_| path.clone()))
        .collect();
    // Claim the name before any window exists: a second launch hands its
    // paths over to the first and exits 0 here.
    let raise: Handoff<Message> = Handoff::new();
    let owner = activation::claim(&raise, &paths);

    // Workers start before the loop does; what they post before it runs is
    // dropped, which only happens to a window that never opened.
    let loop_sender: Arc<Mutex<Option<Sender<Message>>>> = Arc::default();
    let slot = Arc::clone(&loop_sender);
    let post: Poster = Arc::new(move |message| {
        if let Some(sender) = slot.lock().ok().as_ref().and_then(|held| held.as_ref()) {
            // A loop that is gone has nobody to tell.
            let _ = sender.send(message);
        }
    });
    let app = Grafita::with(
        paths,
        Arc::clone(&post),
        Settings::load(),
        recent::storage(),
    );
    let options = window_options(args.common.exit_after, args.common.metrics);
    let outcome = run(app, options, |sender| {
        if let Ok(mut held) = loop_sender.lock() {
            *held = Some(sender.clone());
        }
        // Off the loop: the grammars take a while to build, and the recent
        // list checks each file still exists.
        let spawned = std::thread::Builder::new()
            .name("grafita-start".to_owned())
            .spawn(move || {
                if let Some(store) = recent::storage() {
                    post(Message::Recents(recent::list(
                        &store,
                        &CancellationToken::new(),
                    )));
                }
                match Grammars::load() {
                    Ok(grammars) => post(Message::Grammars(Arc::new(grammars))),
                    Err(error) => eprintln!("grafita-rust: no syntax colours: {error}"),
                }
            });
        if let Err(error) = spawned {
            eprintln!("grafita-rust: no syntax colours or recents: {error}");
        }
        raise.connect_sender(sender);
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
            eprintln!("grafita-rust: {error}");
            ExitCode::FAILURE
        }
    }
}
