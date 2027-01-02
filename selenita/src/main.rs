//! `selenita`: the suite's capture and recording tool (plan
//! `2026-12-14-selenita-rust-plan.md`).
//! Never run it against the real session from a development session: use a
//! nested niri with `SELENITA_FAKE=1`.

use std::process::ExitCode;

use celestina_app::{activation::Handoff, material_style, mode::Mode, run};
use celestina_paint::Theme;
use celestina_settings::material::load_material;
use selenita::{
    app::{self, Message, Selenita, FAKE_VARIABLE},
    args::Args,
    bus::{self, Inbox},
    choose,
};
use selenita_engine::{capture::Worker, flags::Launch, record};

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "selenita: {problem}\nusage: selenita [--screenshot screen|window|region] [--record] [--record-focused] [--stop] [--open-capture PATH] [--exit-after SECONDS] [--metrics] [--log-sections]"
            );
            return ExitCode::from(2);
        }
    };
    // The portal's output chooser comes before anything else: it claims no bus
    // name, and a focused recording's request answers with no window.
    if args.launch == Launch::PickOutput {
        return choose::run(args.common.exit_after, args.common.metrics);
    }
    // `--stop` never opens a window: it asks the running instance, and with
    // none to answer it touches the stop file the recording worker watches.
    if args.launch == Launch::Stop {
        match bus::send(&bus::Request::StopRecording) {
            Ok(true) => return ExitCode::SUCCESS,
            Ok(false) => {}
            Err(error) => eprintln!("selenita: the running instance did not answer: {error}"),
        }
        return match app::stop_without_instance() {
            Ok(_) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("selenita: {error}");
                ExitCode::FAILURE
            }
        };
    }
    // A key binding's request goes to the running instance when there is
    // one; otherwise this launch becomes the instance and does it itself.
    if app::meeting(args.launch.clone()) == app::Meeting::Forward
        && app::forward(args.launch.clone())
    {
        return ExitCode::SUCCESS;
    }
    // Claim the name before any window exists: a second launch hands over to
    // the first and exits 0 inside `claim`.
    let raise: Handoff<Message> = Handoff::new();
    let inbox = Inbox::default();
    let (owner, publisher) = app::claim(&raise, inbox.clone());

    let mode = Mode::from_env(FAKE_VARIABLE);
    if mode == Mode::Fake {
        eprintln!("selenita: {FAKE_VARIABLE}=1, the engine's fakes");
    }
    // A key binding's region selector runs before any frame: the accent comes
    // from the stored material, read before the loop starts.
    let material = material_style(&load_material());
    let accent = Theme::with_look(&material, Default::default(), Default::default()).accent;
    let app = Selenita::new(mode)
        .accented(accent)
        .logging_sections(args.common.log_sections)
        .launched(args.launch.clone())
        .publishing(publisher);
    let queue = app.capture_queue();
    let pictures = app.picture_wake();
    let record_queue = app.record_queue();
    let options = app::window_options(
        args.launch.clone(),
        args.common.exit_after,
        args.common.metrics,
    );
    let launch = args.launch;
    let outcome = run(app, options, |sender| {
        raise.connect_sender(sender.clone());
        let asked = sender.clone();
        inbox.connect(move |request| {
            // A loop that is gone has nobody to ask.
            let _ = asked.send(Message::Bus(request));
        });
        // A thumbnail decoded wakes the loop, whose next frame uploads it.
        let decoded = sender.clone();
        pictures.connect(move || {
            let _ = decoded.send(Message::Pictures);
        });
        // The engine's capture worker reports to the loop; the fakes run
        // under `SELENITA_FAKE=1`.
        let reports = sender.clone();
        if let Some(worker) = Worker::start(mode == Mode::Fake, move |report| {
            // A loop that is gone has nobody to tell.
            let _ = reports.send(Message::Capture(report));
        }) {
            queue.connect(worker);
        } else {
            eprintln!("selenita: the capture worker did not start");
        }
        // The recording worker, the same way.
        let reports = sender.clone();
        if let Some(worker) = record::Worker::start(mode == Mode::Fake, move |report| {
            let _ = reports.send(Message::Record(report));
        }) {
            record_queue.connect(worker);
        } else {
            eprintln!("selenita: the recording worker did not start");
        }
        // This launch's own request, once the loop can take it.
        if launch != Launch::Window {
            let _ = sender.send(Message::Launch(launch));
        }
        // Requests that arrived before the loop ran are delivered now.
        if let Some(owner) = &owner {
            owner.attach();
        }
    });
    // The name goes first, so a launch meanwhile becomes a fresh instance;
    // then a recording under way is finished, within its deadline.
    if let Some(owner) = &owner {
        app::release(owner);
    }
    record::quit(record::QUIT_DEADLINE);
    match outcome {
        Ok(summary) => {
            if let Some(summary) = summary {
                eprintln!("{summary}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("selenita: {error}");
            ExitCode::FAILURE
        }
    }
}
