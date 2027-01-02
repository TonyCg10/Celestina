//! `berilo`: the browser. CEF's helper processes run this same binary first;
//! never run it against the real session from a development session.

use std::{path::PathBuf, process::ExitCode, sync::Arc};

use berilo::{
    args::{Args, Mode},
    host::PumpClock,
    prefs::{Start, WindowSize},
    session_io::Opening,
    tabs::Lifecycle,
    window::{watch_phones, window_options, Browser, Message, PumpLink, MIN_SIZE, OPEN_SIZE},
};
use berilo_engine::{
    cef::{harden_process, run_subprocess, CefEngine, StartOptions},
    Engine, ViewSize,
};

/// `~/.local/share/berilo` (or under `XDG_DATA_HOME`).
fn data_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
        })?;
    Some(base.join("berilo"))
}

fn main() -> ExitCode {
    // Every renderer builds its scriptlet engine from what its browsers carry.
    berilo_engine::cef::page_rules::set_page_scripts(Box::new(
        berilo::blocker::page::PageEngine::default(),
    ));
    if let Some(code) = run_subprocess() {
        return ExitCode::from(u8::try_from(code).unwrap_or(1));
    }
    harden_process();
    // Without a subscriber the engine's records go nowhere (BER-3).
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(tracing::Level::INFO)
        .without_time()
        .init();
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "berilo: {problem}\nusage: berilo [URL...] [--perfil ID] [--ventana-nueva] [--exit-after SECONDS] [--metrics]"
            );
            return ExitCode::from(2);
        }
    };
    let new_window = args.new_window;
    let Mode::Window { profile, urls } = args.mode;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    // One Berilo per user: a later launch hands its addresses over.
    if !new_window
        && runtime
            .as_deref()
            .is_some_and(|r| berilo::instance::hand_over(r, &urls))
    {
        return ExitCode::SUCCESS;
    }
    let Some(data) = data_dir() else {
        eprintln!("berilo: neither XDG_DATA_HOME nor HOME is set");
        return ExitCode::from(1);
    };
    let link = PumpLink::default();
    let wake = link.clone();
    let mut engine = match CefEngine::start(StartOptions {
        root: data.join("cef"),
        cpu_frames: std::env::var_os("BERILO_CPU_FRAMES").is_some_and(|v| v == "1"),
        pump: Arc::new(move |delay| wake.wake(delay)),
    }) {
        Ok(engine) => engine,
        Err(error) => {
            eprintln!("berilo: {error}");
            return ExitCode::from(1);
        }
    };
    let settings = berilo::prefs::load(&data);
    // A preference the engine refuses stops the start: no page loads with
    // less protection than the settings say.
    let policy = berilo::guard::engine_policy(&settings.settings, None);
    if let Err(error) = berilo_engine::Engine::set_policy(&mut engine, &policy) {
        eprintln!("berilo: {error}");
        return ExitCode::from(1);
    }
    let lists = data.join("listas");
    let config = berilo::blocker::Config::from(&settings.settings);
    let blocker = berilo::blocker::install(&mut engine, lists.clone(), config);
    let profile_id = profile.unwrap_or_else(|| "personal".to_owned());
    let session = match engine.data_session(&data.join("cef").join(&profile_id)) {
        Ok(session) => session,
        Err(error) => {
            eprintln!("berilo: {error}");
            return ExitCode::from(1);
        }
    };
    let urls = urls
        .iter()
        .filter_map(|u| berilo_core::omnibox::outside_url(u, true))
        .collect();
    let opening = match settings.settings.start {
        Start::Resume => Opening::Resume,
        Start::Pinned => Opening::Pinned,
        Start::Home => Opening::Home,
    };
    let remember = settings.settings.window_size == WindowSize::Remember;
    let start = berilo::session_io::start(
        &data,
        &profile_id,
        urls,
        berilo::copy::DEFAULT_SPACE,
        opening,
    );
    let size = ViewSize {
        width: 1,
        height: 1,
        scale: 1.0,
    };
    let mut browser = Browser::new(
        engine,
        Lifecycle::new(session, size),
        start.profile,
        data.clone(),
    );
    browser.keep_session(start.layout, start.first_start, start.size);
    browser.know_profiles(&berilo_profiles::registry::list(&data));
    browser.use_settings(settings);
    browser.refresh_lists(lists, blocker);
    if let Some(first) = start.active_tab {
        browser.activate(first);
    }
    let mut options = window_options(args.common.exit_after, args.common.metrics);
    options.size = berilo::session_io::window_size(start.size, remember, OPEN_SIZE, MIN_SIZE);
    let nonces = browser.nonces();
    let outcome = celestina_app::run(browser, options, |sender| {
        link.connect(sender.clone());
        if let Some(runtime) = &runtime {
            let opens = sender.clone();
            if let Err(error) = berilo::instance::listen(runtime, nonces, move |url| {
                opens.send(Message::Open(url)).is_ok()
            }) {
                eprintln!("berilo: no single-instance channel, the vault cannot prompt: {error}");
            }
        }
        let _ = sender.send(Message::Link(sender.clone()));
        watch_phones(sender.clone());
        let pumps = sender.clone();
        match PumpClock::start(move || pumps.send(Message::Pump).is_ok()) {
            Ok(clock) => {
                let _ = sender.send(Message::Clock(clock));
            }
            Err(error) => eprintln!("berilo: the pump clock did not start: {error}"),
        }
        // CEF's wakes before the loop ran were dropped: pump once now.
        let _ = sender.send(Message::Schedule(0));
    });
    match outcome {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("berilo: {error}");
            ExitCode::from(1)
        }
    }
}
