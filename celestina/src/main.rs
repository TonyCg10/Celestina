//! The `celestina` binary: the shell, its own client and its check.
//!
//! - `celestina [--exit-after S] [--metrics] [--no-blur]` runs the shell:
//!   it claims `org.celestina.Shell` (a second shell exits 0), starts the
//!   providers and runs the loop until a signal, `--exit-after` or `quit`.
//! - `celestina <verb>` forwards the verb to the running shell and exits 0,
//!   or 1 when it could not.
//! - `celestina --check` loads the theme, the fonts and the appearance file
//!   and exits, without a compositor.
//! - `celestina --keybinds-probe PATH` is internal, not in the usage text:
//!   the shell re-executes itself this way to parse niri's config in a child
//!   process (`providers::keybinds`), so a parser crash cannot take it down.
//!
//! Diagnostics go to stderr, filtered by `RUST_LOG` (default `info`).
#![forbid(unsafe_code)]

use std::{
    cell::{OnceCell, RefCell},
    io::IsTerminal,
    process::ExitCode,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use celestina::{
    access::duty::{AccessLauncher, SystemAccessLauncher},
    app::App,
    bubbles::BubblesHandle,
    bus::{self, BusError},
    clipboard::ClipboardDuty,
    command::{self, Mode, Verb, USAGE},
    connectivity::ConnectivityHandle,
    energy::EnergyHandle,
    error_chain,
    glance::GlanceHandle,
    island::clock,
    keyring::duty::{KeyringLauncher, SystemKeyringLauncher},
    launcher::usage::Usage,
    lock::LockHandle,
    media::control::MediaControl,
    message::Message,
    nm_secrets::duty::{NmSecretLauncher, SystemNmSecretLauncher},
    osd::OsdRuntime,
    phone::PhoneHandle,
    polkit::duty::{AgentLauncher, SystemLauncher},
    providers::notifications::NotificationsCommand,
    providers::{
        self,
        settings::ShellSettings,
        wallpaper::{WallpaperCommand, WallpaperEvent},
        Worker,
    },
};
use celestina_paint::{default_font_dirs, TextSystem, Theme};
use celestina_settings::shell_file::Duty;
use celestina_wayland::Config;
use niri_ipc::socket::SOCKET_PATH_ENV;
use tracing_subscriber::EnvFilter;

/// How long the exit waits for each worker.
const JOIN_WAIT: Duration = Duration::from_secs(2);

fn main() -> ExitCode {
    // The internal probe comes first: no logging, no other argument.
    let raw: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if let [flag, path] = raw.as_slice() {
        if flag.as_os_str() == providers::keybinds::PROBE_FLAG {
            return providers::keybinds::probe_main(std::path::Path::new(path));
        }
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .init();
    let args = raw.iter().map(|a| a.to_string_lossy().into_owned());
    match command::parse_args(args) {
        Ok(Mode::Usage) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Mode::Check) => check(),
        Ok(Mode::Client(verb)) => client(verb),
        Ok(Mode::Shell(cfg)) => shell(cfg),
        Err(err) => {
            eprintln!("celestina: {err}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn check() -> ExitCode {
    let theme = Theme::dark();
    if let Err(err) = TextSystem::new(&default_font_dirs()) {
        eprintln!("celestina: {}", error_chain(&err));
        return ExitCode::FAILURE;
    }
    let appearance = celestina_settings::load();
    tracing::info!(
        accent = ?theme.accent,
        reduced_motion = appearance.reduced_motion,
        text_scale = appearance.text_scale.as_str(),
        "check passed: theme, fonts and appearance load"
    );
    // The overview's bindings: the path and what reading it gives (bounded,
    // no session needed, parsed in a probe child as the shell does). Whether
    // the compositor offers wlr_screencopy needs a Wayland connection, which
    // this check never opens.
    let keybinds = providers::keybinds::resolve_path(&providers::keybinds::Env::from_process());
    let state = match providers::keybinds::load_default(&std::sync::atomic::AtomicBool::new(false))
    {
        providers::keybinds::Keybinds::Groups(groups) => format!("{} group(s) read", groups.len()),
        providers::keybinds::Keybinds::Unavailable(why) => format!("unavailable: {why:?}"),
    };
    tracing::info!(
        path = ?keybinds,
        state = %state,
        "check: niri config for the shortcuts overview"
    );
    ExitCode::SUCCESS
}

fn client(verb: Verb) -> ExitCode {
    match bus::send_verb(&verb) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!(
                "celestina: {}: {}",
                verb.words().join(" "),
                error_chain(&err)
            );
            ExitCode::FAILURE
        }
    }
}

fn shell(cfg: Config) -> ExitCode {
    let fonts = match TextSystem::new(&default_font_dirs()) {
        Ok(fonts) => fonts,
        Err(err) => {
            tracing::error!("{}", error_chain(&err));
            return ExitCode::FAILURE;
        }
    };
    let appearance = celestina_settings::load();
    // The one `date +%z` of the run.
    clock::utc_offset();
    if cfg.no_blur {
        tracing::info!("--no-blur: blur regions are not sent (attribution run)");
    }

    let shutdown = Arc::new(AtomicBool::new(false));
    let niri = Rc::new(OnceCell::new());
    let notifications = Rc::new(OnceCell::new());
    let tray = Rc::new(OnceCell::new());
    let fatal = Rc::new(OnceCell::new());
    let own_sender = Rc::new(OnceCell::new());
    let settings = ShellSettings::load();
    let quiet = settings.current().do_not_disturb;
    let progress_idle = settings.current().island.progress_idle_ms;
    let wallpaper = Rc::new(OnceCell::new());
    // The wallpaper state's thumbnails, which the session lock's bundle copies.
    let thumbnails = celestina::wallpaper::thumbnail::ThumbnailStore::default();
    // The look the session lock is started with; the app keeps it current.
    let lock_look = celestina::lock::look::LookStore::default();
    let energy = Rc::new(OnceCell::new());
    let polkit = Rc::new(OnceCell::new());
    let keyring = Rc::new(OnceCell::new());
    let access = Rc::new(OnceCell::new());
    let nm_secrets = Rc::new(OnceCell::new());
    let lock = Rc::new(OnceCell::new());
    let glance = Rc::new(OnceCell::new());
    let places = Rc::new(OnceCell::new());
    let updates = Rc::new(OnceCell::new());
    let restart = Rc::new(OnceCell::new());
    let calisto = Rc::new(OnceCell::new());
    let clipboard = Rc::new(OnceCell::new());
    let connectivity = Rc::new(RefCell::new(None));
    let osd = Rc::new(OnceCell::new());
    let phone = Rc::new(OnceCell::new());
    let bubbles = Rc::new(OnceCell::new());
    let storage = Rc::new(OnceCell::new());
    let media = Rc::new(OnceCell::new());
    let recording = Rc::new(OnceCell::new());
    let session_restore = Rc::new(OnceCell::new());
    let closer: celestina::unresponsive::CloserSlot = Rc::new(OnceCell::new());
    let settings_read = settings.current().clone();
    let settings_protected = settings.is_protected();
    let restore_on = providers::session_restore::enabled_by(&settings);
    let follow_from = settings.follow_from();
    let app = App::new(
        fonts,
        appearance,
        settings,
        Rc::clone(&niri),
        Rc::clone(&notifications),
        Rc::clone(&fatal),
        cfg.metrics,
    )
    .with_launcher(Usage::load(), Rc::clone(&own_sender))
    .with_tray(Rc::clone(&tray))
    .with_wallpaper(Rc::clone(&wallpaper), thumbnails.clone())
    .with_energy(Rc::clone(&energy))
    .with_lock(Rc::clone(&lock), lock_look.clone())
    .with_glance(Rc::clone(&glance))
    .with_places(Rc::clone(&places))
    .with_updates(Rc::clone(&updates))
    .with_restart(Rc::clone(&restart))
    .with_calisto(Rc::clone(&calisto))
    .with_clipboard(Rc::clone(&clipboard))
    .with_connectivity(Rc::clone(&connectivity))
    .with_osd(Rc::clone(&osd))
    .with_phone_and_bubbles(Rc::clone(&phone), Rc::clone(&bubbles))
    .with_storage(Rc::clone(&storage))
    .with_media(Rc::clone(&media))
    .with_recording(Rc::clone(&recording))
    .with_session_restore(Rc::clone(&session_restore))
    .with_polkit(Rc::clone(&polkit))
    .with_keyring(Rc::clone(&keyring))
    .with_access(Rc::clone(&access))
    .with_nm_secrets(Rc::clone(&nm_secrets))
    .with_force_closer(Rc::clone(&closer));
    let mut workers: Vec<Worker> = Vec::new();
    let mut indexer = None;
    let mut follower = None;
    let mut shell_follower = None;
    let result = celestina_wayland::run(cfg.clone(), app, |sender, handle| {
        // The name first: a second shell leaves before it starts anything.
        // Its layer surfaces have no buffer yet, so nothing was shown.
        match bus::claim_and_serve(sender.clone(), &shutdown) {
            Ok(worker) => workers.push(worker),
            Err(BusError::Running) => {
                eprintln!("celestina: the shell is running");
                std::process::exit(0);
            }
            Err(err) => tracing::warn!("no command surface: {}", error_chain(&err)),
        }
        // The force-close worker: the notice of a hung window asks it to end
        // that window's process. Without it a force answers "could not close".
        match celestina::unresponsive::ForceCloser::spawn(&shutdown, sender.clone()) {
            Ok((forcer, worker)) => {
                // The slot is empty: `setup` runs once.
                let _ = closer.set(Box::new(move |key, pid| forcer.request(key, pid)));
                workers.push(worker);
            }
            Err(err) => {
                tracing::warn!(%err, "no force-close worker; a hung window cannot be forced")
            }
        }
        let mut compositor = None;
        match providers::niri::spawn(sender.clone(), &shutdown) {
            Ok((provider, stream, requests)) => {
                // The energy duties' compositor actions use the same queue.
                compositor = Some(provider.requests.clone());
                // The slot is empty: `setup` runs once.
                let _ = niri.set(provider);
                workers.push(stream);
                workers.push(requests);
            }
            Err(err) => tracing::warn!(%err, "no niri provider; the capsule shows its fallback"),
        }
        // The session restore: it keeps the snapshot and, at the first
        // start in this compositor run, starts the last session's
        // applications again (CEL-I-046). A nest forbids it through its
        // variable, and then no worker starts and the slot stays empty.
        let restore_paths = providers::session_restore::allowed_in_env()
            .then(providers::session_restore::Paths::from_env);
        match restore_paths {
            None => {}
            Some(Some(paths)) => match providers::session_restore::spawn(
                paths,
                std::env::var(SOCKET_PATH_ENV).ok(),
                providers::session_restore::current_desktop(),
                restore_on,
                compositor.clone(),
                &shutdown,
            ) {
                Ok((restore, worker)) => {
                    // The slot is empty: `setup` runs once.
                    let _ = session_restore.set(restore);
                    workers.push(worker);
                }
                Err(err) => tracing::warn!(%err, "no session restore worker"),
            },
            Some(None) => tracing::warn!(
                "no state home or runtime directory; the session is not kept nor restored"
            ),
        }
        // Since the cutover (CEL-2-M) every shipped duty is on unless
        // `shell.json` says off, so with a file that chose nothing the idle
        // and night-light workers start here; a protected start (the file
        // exists but could not be read) runs quiet, every duty off, until
        // the follower's first clean read.
        let loop_handle = handle;
        let handle = EnergyHandle::new(sender.clone(), compositor.clone());
        handle.apply(&settings_read);
        // The slot is empty: `setup` runs once.
        let _ = energy.set(handle);
        // The polkit duty: on unless the file says off (and off for a value
        // that is neither: it fails closed), so with a file that chose
        // nothing the loop starts the agent through this launcher now, and
        // live whenever `shell.json` flips the duty. The agent asks polkitd
        // for the session once; while another agent holds it the
        // registration is refused and nothing is forced. With the duty off,
        // as in a protected start, nothing starts, no bus connection is made
        // and nothing is registered.
        // The slot is empty: `setup` runs once.
        let launcher: Box<dyn AgentLauncher> =
            Box::new(SystemLauncher::new(sender.clone(), Arc::clone(&shutdown)));
        let _ = polkit.set(launcher);
        if settings_read.duties.polkit == Duty::On
            && sender
                .send(celestina::message::Message::PolkitApply)
                .is_err()
        {
            tracing::warn!("the loop did not take the polkit duty's start");
        }
        // The keyring duty: off unless the file says on (until its live row
        // passes), so with a file that chose nothing no worker starts, no
        // bus connection is made and `gcr-prompter` serves the daemon as
        // before. Live whenever `shell.json` flips the duty.
        // The slot is empty: `setup` runs once.
        let keyring_launcher: Box<dyn KeyringLauncher> =
            Box::new(SystemKeyringLauncher::new(sender.clone()));
        let _ = keyring.set(keyring_launcher);
        if settings_read.duties.keyring == Duty::On
            && sender
                .send(celestina::message::Message::KeyringApply)
                .is_err()
        {
            tracing::warn!("the loop did not take the keyring duty's start");
        }
        // The access duty: off unless the file says on (until
        // `VAL-CEL-I-071` passes), so with a file that chose nothing the
        // shell holds no portal backend name and gtk's dialog serves.
        // The slot is empty: `setup` runs once.
        let access_launcher: Box<dyn AccessLauncher> =
            Box::new(SystemAccessLauncher::new(sender.clone()));
        let _ = access.set(access_launcher);
        if settings_read.duties.access == Duty::On
            && sender
                .send(celestina::message::Message::AccessApply)
                .is_err()
        {
            tracing::warn!("the loop did not take the access duty's start");
        }
        // The nm_secrets duty: off unless the file says on (until
        // `VAL-CEL-I-072` passes). The slot is empty: `setup` runs once.
        let nm_secrets_launcher: Box<dyn NmSecretLauncher> =
            Box::new(SystemNmSecretLauncher::new(sender.clone()));
        let _ = nm_secrets.set(nm_secrets_launcher);
        if settings_read.duties.nm_secrets == Duty::On
            && sender
                .send(celestina::message::Message::NmAgentApply)
                .is_err()
        {
            tracing::warn!("the loop did not take the nm-secrets duty's start");
        }
        // The session lock: on unless the file says off (and off for a value
        // that is neither: it fails closed), so with a file that chose
        // nothing its workers start here: the supervisor pins the binaries
        // and looks for the PAM service once (a missing one is a warning
        // and a notice, and the lock stays available), and with the binaries
        // pinned the sleep worker holds logind's delay inhibitor. No lock
        // child runs until a verb, the idle chain or a sleep announced by
        // logind (a lid, the power key, `systemctl suspend`) asks. A
        // protected start runs with the duty off, so no worker starts. Its
        // availability is what the idle chain's second step follows; the
        // energy handle is in its slot already.
        let availability = {
            let energy = Rc::clone(&energy);
            Box::new(move |available: bool| {
                if let Some(handle) = energy.get() {
                    handle.set_locker_available(available);
                }
            })
        };
        // The veil before a sleep goes on the compositor's request queue too.
        let handle = LockHandle::new(
            sender.clone(),
            availability,
            thumbnails.clone(),
            lock_look.clone(),
            compositor.clone(),
        );
        handle.apply(&settings_read);
        // The slot is empty: `setup` runs once.
        let _ = lock.set(handle);
        // The system monitor runs only while its piece is placed; the
        // weather runs whenever `shell.json` holds a location (the Island
        // capsule shows it), and never without one.
        let handle = GlanceHandle::new(sender.clone());
        handle.apply(&settings_read);
        // The slot is empty: `setup` runs once.
        let _ = glance.set(handle);
        // The place search asks nothing until the Island's place field gets
        // an Enter; it has no switch of its own.
        match providers::places::spawn(sender.clone(), &shutdown) {
            Ok((provider, worker)) => {
                // The slot is empty: `setup` runs once.
                let _ = places.set(provider);
                workers.push(worker);
            }
            Err(err) => tracing::warn!(%err, "no place search; the weather's place is not found"),
        }
        // The pending updates (CEL-I-043): read-only checks, the first two
        // minutes from now. A nest forbids it through its variable, and then
        // no worker starts, the slot stays empty and the row never appears.
        if providers::updates::allowed_in_env() {
            match providers::updates::spawn(sender.clone(), &shutdown) {
                Ok((provider, worker)) => {
                    // The slot is empty: `setup` runs once.
                    let _ = updates.set(provider);
                    workers.push(worker);
                }
                Err(err) => {
                    tracing::warn!(%err, "no updates worker; pending updates are not counted");
                }
            }
        }
        // A restart pending after a kernel update (CEL-D-050): read-only.
        match providers::restart::spawn(sender.clone(), &shutdown) {
            Ok((provider, worker)) => {
                // The slot is empty: `setup` runs once.
                let _ = restart.set(provider);
                workers.push(worker);
            }
            Err(err) => tracing::warn!(%err, "no restart worker; a new kernel is not told"),
        }
        // Calisto's scan and camera (CEL-D-050): no client while both are off.
        let handle = providers::calisto::CalistoHandle::new(
            calisto_client::CalistoConfig::from_env(),
            sender.clone(),
        );
        handle.apply(&settings_read.island);
        // The slot is empty: `setup` runs once.
        let _ = calisto.set(handle);
        // Turmalina's devices (TUR-1): read-only calls to its daemon. A nest
        // forbids it through its variable.
        if providers::turmalina::allowed_in_env() {
            match providers::turmalina::spawn(sender.clone(), &shutdown) {
                Ok(started) => workers.extend(started),
                Err(err) => tracing::warn!(%err, "no peripherals worker; the piece never shows"),
            }
        }
        // On unless the file says off (and off for a value that is neither,
        // the clipboard failing closed): with the duty off the history file
        // is deleted (by a reaper thread), with it on the worker loads the
        // persisted history on its own thread. A protected start (an
        // unreadable shell.json) is quiet: nothing starts, nothing is
        // recorded and the history file is deleted only when a clean read
        // says off.
        let duty = ClipboardDuty::new(sender.clone());
        duty.apply(&settings_read, settings_protected);
        // The slot is empty: `setup` runs once.
        let _ = clipboard.set(duty);
        // Connectivity has no duty (CEL-2-F, D9): its workers only read, and
        // a piece shows them when the author places it.
        let publisher = sender.clone();
        let handle = ConnectivityHandle::start(move |event| {
            publisher.send(Message::Connectivity(event)).is_ok()
        });
        // The pairing agent registers with BlueZ here and nowhere else: tests
        // never start one. A refusal reaches the app as an event.
        handle.start_pairing(celestina::connectivity::pairing::system_starter());
        // The obex agent follows it: incoming files are asked in the same
        // sheet. With no home directory there is nowhere to put them.
        match celestina::connectivity::obex::Layout::system() {
            Some(layout) => {
                handle.start_obex(celestina::connectivity::obex::system_seams(), layout);
            }
            None => tracing::warn!("no home directory; incoming Bluetooth files are unavailable"),
        }
        // Nothing else holds the slot while `setup` runs.
        match connectivity.try_borrow_mut() {
            Ok(mut slot) => *slot = Some(handle),
            Err(_) => {
                tracing::warn!("the connectivity slot is in use; its workers stop");
                handle.stop();
            }
        }
        // The on-screen display: on unless the file says off; on, its audio
        // and brightness workers run with a flag of their own.
        let runtime = OsdRuntime::new(sender.clone(), loop_handle.clone());
        runtime.apply(&settings_read);
        // The slot is empty: `setup` runs once.
        let _ = osd.set(runtime);
        // The phone and bubbles duties: on unless the file says off as well.
        let handle = PhoneHandle::new(sender.clone());
        handle.apply(&settings_read);
        let _ = phone.set(handle);
        let handle = BubblesHandle::new(sender.clone());
        handle.apply(&settings_read);
        let _ = bubbles.set(handle);
        // The removable storage duty: its worker starts only with the duty on.
        let handle = celestina::storage::StorageHandle::new(sender.clone());
        handle.apply(&settings_read);
        let _ = storage.set(handle);
        // The media duty: its worker starts only with the duty on.
        let control = MediaControl::new(sender.clone());
        control.apply(&settings_read);
        let _ = media.set(control);
        // The recording capsule's watcher: Selenita's state, never a start.
        let post = sender.clone();
        match celestina::recording::watch::spawn(
            move |published| {
                post.send(celestina::message::Message::Recording(published))
                    .is_ok()
            },
            &shutdown,
        ) {
            Ok((handle, threads)) => {
                let _ = recording.set(handle);
                workers.extend(threads);
            }
            Err(err) => {
                tracing::warn!(%err, "no recording watcher; the bar shows no recording capsule")
            }
        }
        match providers::desktop::spawn(sender.clone(), &shutdown) {
            Ok(worker) => indexer = Some(worker),
            Err(err) => tracing::warn!(%err, "no desktop index; the launcher offers nothing"),
        }
        // The slot is empty: `setup` runs once.
        let _ = own_sender.set(sender.clone());
        match providers::notifications::spawn(sender.clone(), &shutdown) {
            Ok((provider, worker)) => {
                // The settings in force at start; the app sends their changes.
                // Queued before the worker serves.
                for command in [
                    NotificationsCommand::SetQuiet(quiet),
                    NotificationsCommand::SetProgressIdle(progress_idle),
                ] {
                    if let Err(command) = provider.send(command) {
                        tracing::warn!(?command, "the notification worker did not take a setting");
                    }
                }
                // The slot is empty: `setup` runs once.
                let _ = notifications.set(provider);
                workers.push(worker);
            }
            Err(err) => {
                tracing::warn!(%err, "no notification server; notifications are not served")
            }
        }
        // The host claims the watcher name only if it is free: with another
        // program holding it, the Tray page says so and nothing else runs.
        match providers::tray::spawn(sender.clone(), &shutdown) {
            Ok((provider, worker)) => {
                let _ = tray.set(provider);
                workers.push(worker);
            }
            Err(err) => tracing::warn!(%err, "no tray host; the Tray page stays empty"),
        }
        // The wallpaper worker; with the duty on, its first scan is asked
        // now, and its answer asks for the outputs already announced.
        match providers::wallpaper::spawn(sender.clone(), &shutdown) {
            Ok((provider, worker)) => {
                if settings_read.duties.wallpaper == Duty::On {
                    let folder = settings_read.wallpaper.folder.clone();
                    if provider
                        .request(WallpaperCommand::Rescan { folder })
                        .is_err()
                    {
                        tracing::warn!("the wallpaper worker did not take its first scan");
                    }
                }
                let _ = wallpaper.set(provider);
                // The outputs were announced before the worker existed, so
                // their first palette was refused: `Ready`, taken once the
                // loop runs, sends it, with the duty off too (a palette a
                // crash left is rewritten).
                if sender
                    .send(Message::Wallpaper(WallpaperEvent::Ready))
                    .is_err()
                {
                    tracing::warn!("the loop did not take the wallpaper worker's start");
                }
                workers.push(worker);
            }
            Err(err) => tracing::warn!(%err, "no wallpaper worker; no wallpaper is painted"),
        }
        // `shell.json` live: the duties, the bar's layout, the energy
        // switches and do-not-disturb follow the file.
        match providers::settings::follow_shell(follow_from, sender.clone()) {
            Ok(watch) => shell_follower = Some(watch),
            Err(err) => {
                tracing::warn!("the shell settings are not followed: {}", error_chain(&err))
            }
        }
        follower = Some(providers::settings::follow_appearance(sender));
    });

    shutdown.store(true, Ordering::Release);
    // Gamma restored, the inhibitor closed, the idle notifications destroyed.
    if let Some(handle) = energy.get() {
        handle.stop();
    }
    if let Some(handle) = glance.get() {
        handle.stop();
    }
    // The history file stays: only the duty being off deletes it.
    if let Some(duty) = clipboard.get() {
        duty.shutdown();
    }
    // The connectivity workers watch a flag of their own: stopped and joined
    // here, each within its bound.
    // The loop has returned: nothing else holds the slot.
    let taken = connectivity
        .try_borrow_mut()
        .ok()
        .and_then(|mut slot| slot.take());
    if let Some(handle) = taken {
        if !handle.stop() {
            tracing::warn!("a connectivity worker did not stop in time; it is left behind");
        }
    }
    // The audio observer's child killed and reaped, the DDC thread joined.
    if let Some(runtime) = osd.get() {
        runtime.stop();
    }
    if let Some(handle) = phone.get() {
        handle.stop();
    }
    if let Some(handle) = bubbles.get() {
        handle.stop();
    }
    if let Some(handle) = storage.get() {
        handle.stop();
    }
    if let Some(control) = media.get() {
        control.stop();
    }
    // The lock's workers stop; a lock that is running is not touched, it
    // outlives the shell.
    if let Some(handle) = lock.get() {
        handle.stop();
    }
    drop(follower);
    drop(shell_follower);
    if let Some(indexer) = indexer {
        indexer.join_within(JOIN_WAIT);
    }
    for worker in workers {
        worker.join_within(JOIN_WAIT);
    }
    if let Some(why) = fatal.get() {
        eprintln!("celestina: {why}");
        return ExitCode::FAILURE;
    }
    match result {
        Ok(report) => {
            tracing::info!(frames = report.frames, "the shell stopped");
            if let Some(summary) = report.metrics {
                println!("{summary}");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            tracing::error!("{}", error_chain(&err));
            ExitCode::FAILURE
        }
    }
}
