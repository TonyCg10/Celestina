//! `fluorita-rust`: the media library and player written in Rust (plan
//! `2026-12-18-fluorita-rust-plan.md`). Never run it against the real session
//! from a development session: use a nested niri.

use std::process::ExitCode;

use celestina_app::{activation::Handoff, run};
use fluorita_rust::{
    activation,
    app::{window_options, EditPost, Fluorita, Message},
    args::Args,
};

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "fluorita-rust: {problem}\nusage: fluorita-rust [--exit-after SECONDS] [--metrics] [--edit FILE | FILE|URI]"
            );
            return ExitCode::from(2);
        }
    };
    // Absolute paths, so a running window they are handed to reads the same
    // files whatever its own working directory.
    let absolute =
        |path: &std::path::PathBuf| std::path::absolute(path).unwrap_or_else(|_| path.clone());
    let paths: Vec<_> = args.paths.iter().map(absolute).collect();
    let edit = args.edit.as_ref().map(absolute);
    // Claim the name before any window exists: a second launch hands its
    // files over to the first and exits 0 here.
    let raise: Handoff<Message> = Handoff::new();
    let edits = activation::EditInbox::new();
    let owner = match &edit {
        Some(path) => activation::claim_for_edit(&raise, &edits, path),
        None => activation::claim(&raise, &edits, &paths),
    };
    let app = Fluorita::new(paths, edit);
    let edit_posts = app.edit_posts();
    let app_hidden = app.starts_hidden();
    let offscreen = app.offscreen();
    let posts = app.posts();
    let stage_posts = app.stage_posts();
    let batch_posts = app.batch_posts();
    let dialog_posts = app.dialog_posts();
    let mut options = window_options(args.common.exit_after, args.common.metrics);
    // `--edit` starts with the editor only; the library shows when asked for.
    options.start_hidden = app_hidden;
    let outcome = run(app, options, |sender| {
        raise.connect_sender(sender.clone());
        edits.connect_sender(sender.clone());
        // Workers answer in the library's events; the loop gets them wrapped.
        let to_loop = sender.clone();
        posts.connect_with(move || {
            let sender = to_loop.clone();
            Box::new(move |event| sender.send(Message::Library(event)).is_ok())
        });
        // The stage's decodes and the player's sessions likewise.
        let to_loop = sender.clone();
        stage_posts.connect_with(move || {
            let sender = to_loop.clone();
            Box::new(move |post| sender.send(Message::Stage(post)).is_ok())
        });
        // A batch run's progress and a dialog's workers likewise.
        let to_loop = sender.clone();
        batch_posts.connect_with(move || {
            let sender = to_loop.clone();
            Box::new(move |post| sender.send(Message::Batch(post)).is_ok())
        });
        let to_loop = sender.clone();
        dialog_posts.connect_with(move || {
            let sender = to_loop.clone();
            Box::new(move |post| sender.send(Message::Dialog(post)).is_ok())
        });
        // The editors' workers, and the save that waits for a frame.
        let to_loop = sender.clone();
        edit_posts.connect_with(move || {
            let sender = to_loop.clone();
            Box::new(move |post| sender.send(Message::EditPost(post)).is_ok())
        });
        let to_loop = sender.clone();
        offscreen.set_wake(std::sync::Arc::new(move || {
            let _ = to_loop.send(Message::EditPost(EditPost::Wake));
        }));
        // The first walk starts once there is a loop to answer it.
        let _ = sender.send(Message::Started);
        // Requests that arrived before the loop ran are delivered now.
        if let Some(owner) = &owner {
            owner.attach();
        }
    });
    fluorita_rust::adopt::shutdown(std::time::Duration::from_secs(2));
    match outcome {
        Ok(summary) => {
            if let Some(summary) = summary {
                eprintln!("{summary}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("fluorita-rust: {error}");
            ExitCode::FAILURE
        }
    }
}
