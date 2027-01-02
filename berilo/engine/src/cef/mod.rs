//! The engine over CEF: the start gate (threat model 4.1), the process
//! handlers with the switch list (4.2), one request context per profile
//! (4.5), views drawn off-screen into dmabuf pictures, and input.

mod autoplay;
mod bridge_cef;
mod capture;
pub mod cdp;
pub mod client;
mod confined;
pub mod downloads;
mod drag;
pub mod fetch;
pub mod filters;
pub mod keys;
pub mod page_rules;
mod page_script;
mod policy;
mod popups;
pub mod pump;
mod region;
mod requests;
mod resolver;
mod samples;
mod share;
mod site_data;
mod state;
pub mod switches;
mod translator;
pub mod version;
mod world;

use std::{
    collections::{BTreeMap, HashMap},
    ffi::{c_char, CString},
    num::NonZeroU32,
    os::raw::c_int,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, OnceLock},
    time::Instant,
};

use berilo_translate::{Batch, BatchId, Model, Route};
use berilo_world::CaptureError;
use cef::*;
use celestina_wayland::egl::GlHandle;

use crate::policy::Policy;
use crate::seam::{
    Answer, Button, CdpCall, DataSession, DragStep, EditCommand, Engine, EngineError, EngineEvent,
    InputEvent, ModelFiles, Mods, RequestId, ViewId, ViewSize,
};

/// The first `items` strings of a list CEF lends a handler. Read through a
/// borrowed view: `CefStringList::clone` copies the opaque handle, not the
/// list, and the copy reads as empty.
pub(crate) fn strings(list: Option<&mut CefStringList>, items: usize) -> Vec<String> {
    let Some(list) = list else { return Vec::new() };
    // Dropping the view frees nothing.
    let raw: *mut sys::_cef_string_list_t = list.into();
    CefStringList::from(raw).into_iter().take(items).collect()
}

/// Called from any CEF thread with the delay CEF asks the pump to run after.
pub type PumpWaker = Arc<dyn Fn(i64) + Send + Sync>;

static PUMP_WAKER: OnceLock<PumpWaker> = OnceLock::new();
static EXTRA_SWITCHES: OnceLock<Vec<(String, Option<String>)>> = OnceLock::new();

/// How Berilo starts the engine.
pub struct StartOptions {
    /// The folder every profile's folder sits in (CEF's root cache path).
    pub root: PathBuf,
    /// Frames through `OnPaint` instead of dmabufs (`BERILO_CPU_FRAMES=1`).
    pub cpu_frames: bool,
    pub pump: PumpWaker,
}

/// The process's argument vector as CEF's `MainArgs` holds it.
struct Argv {
    _strings: Vec<CString>,
    pointers: Vec<*const c_char>,
}

impl Argv {
    fn new(words: impl IntoIterator<Item = String>) -> Self {
        let strings: Vec<CString> = words
            .into_iter()
            .filter_map(|w| CString::new(w).ok())
            .collect();
        let pointers = strings.iter().map(|s| s.as_ptr()).collect();
        Self {
            _strings: strings,
            pointers,
        }
    }

    fn main_args(&mut self) -> MainArgs {
        MainArgs {
            argc: c_int::try_from(self.pointers.len()).unwrap_or(0),
            argv: self.pointers.as_mut_ptr().cast(),
        }
    }
}

wrap_browser_process_handler! {
    struct BrowserProcess;

    impl BrowserProcessHandler {
        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            if let Some(wake) = PUMP_WAKER.get() {
                wake(delay_ms);
            }
        }

        fn on_before_child_process_launch(&self, command_line: Option<&mut CommandLine>) {
            if let Some(line) = command_line {
                autoplay::child_launch(line);
            }
        }

        fn on_already_running_app_relaunch(
            &self,
            _command_line: Option<&mut CommandLine>,
            _current_directory: Option<&CefString>,
        ) -> c_int {
            // Chromium's process singleton socket relays any local process's
            // command line here. Berilo's single instance is its own
            // (`celestina-core` activation, peer checked): this one is
            // ignored, never turned into a window or a URL.
            1
        }
    }
}

wrap_request_context_handler! {
    struct ContextReady {
        ready: Arc<std::sync::atomic::AtomicBool>,
    }

    impl RequestContextHandler {
        fn on_request_context_initialized(&self, _request_context: Option<&mut RequestContext>) {
            self.ready.store(true, std::sync::atomic::Ordering::Release);
        }
    }
}

/// How long a new profile's request context may take to initialise.
const CONTEXT_READY_WITHIN: std::time::Duration = std::time::Duration::from_secs(5);

wrap_app! {
    struct BeriloApp;

    impl App {
        fn on_before_command_line_processing(
            &self,
            process_type: Option<&CefStringUtf16>,
            command_line: Option<&mut CommandLine>,
        ) {
            let Some(line) = command_line else { return };
            if process_type.is_some_and(|p| !p.to_string().is_empty()) {
                return;
            }
            for (name, value) in switches::PRODUCTION {
                match value {
                    Some(value) => line.append_switch_with_value(Some(&(*name).into()), Some(&(*value).into())),
                    None => line.append_switch(Some(&(*name).into())),
                }
            }
            for (name, value) in EXTRA_SWITCHES.get().map(Vec::as_slice).unwrap_or_default() {
                match value {
                    Some(value) => line.append_switch_with_value(Some(&name.as_str().into()), Some(&value.as_str().into())),
                    None => line.append_switch(Some(&name.as_str().into())),
                }
            }
        }

        fn browser_process_handler(&self) -> Option<cef::BrowserProcessHandler> {
            Some(BrowserProcess::new())
        }

        fn render_process_handler(&self) -> Option<cef::RenderProcessHandler> {
            Some(RenderSide::new())
        }
    }
}

wrap_render_process_handler! {
    struct RenderSide;

    impl RenderProcessHandler {
        fn on_context_created(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            let Some(context) = context else { return };
            if confined::is_confined(browser.as_deref()) {
                confined::context_created(context);
                return;
            }
            let (decided, script) = frame
                .as_deref()
                .map_or((page_rules::PageScript::Nothing, None), page_rules::decide);
            if let Some(frame) = frame.as_deref() {
                bridge_cef::context_created(frame, context, decided);
            }
            let code: CefString = page_script::WEBAUTHN_REFUSED.into();
            let mut retval = None;
            let mut exception = None;
            // Runs before any script of the page; a failure leaves WebAuthn
            // to hang, which threat model 5.5 accepts.
            context.eval(Some(&code), None, 0, Some(&mut retval), Some(&mut exception));
            autoplay::context_created(context);
            // Last, so the bridge and the guards above keep the natives.
            if let Some(script) = script {
                page_rules::run(context, &script);
            }
        }

        fn on_browser_created(
            &self,
            browser: Option<&mut Browser>,
            extra_info: Option<&mut DictionaryValue>,
        ) {
            confined::browser_created(browser.as_deref(), extra_info.as_deref());
            page_rules::browser_created(extra_info.as_deref());
            autoplay::browser_created(extra_info.as_deref());
        }

        fn on_context_released(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            if confined::is_confined(browser.as_deref()) {
                confined::context_released(context);
                return;
            }
            if let Some(frame) = frame.as_deref() {
                bridge_cef::context_released(frame);
            }
        }

        fn on_process_message_received(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            if confined::is_confined(browser.as_deref()) {
                if let (Some(frame), Some(message)) = (frame.as_deref(), message.as_deref()) {
                    confined::received(frame, message);
                }
                return 1;
            }
            match (frame.as_deref(), message.as_deref()) {
                (Some(frame), Some(message)) => c_int::from(
                    share::deliver(frame, message)
                        || autoplay::received(frame, message)
                        || page_rules::received(frame, message)
                        || bridge_cef::deliver(frame, message),
                ),
                _ => 0,
            }
        }
    }
}

/// Run first thing in `main`: a CEF helper process (renderer, GPU, utility)
/// runs here and returns its exit code; the browser process gets `None`.
pub fn run_subprocess() -> Option<i32> {
    // Declares the API version the bindings use; every CEF call needs it
    // first, in helpers too.
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let words: Vec<String> = std::env::args().collect();
    if !words.iter().any(|w| w.starts_with("--type=")) {
        return None;
    }
    let mut argv = Argv::new(words);
    let args = argv.main_args();
    let mut app = BeriloApp::new();
    Some(execute_process(
        Some(&args),
        Some(&mut app),
        std::ptr::null_mut(),
    ))
}

/// Start gate steps 1 and 2, before any thread: no core files, and the
/// variables that would weaken or log the engine removed.
pub fn harden_process() {
    let _ = rustix::process::setrlimit(
        rustix::process::Resource::Core,
        rustix::process::Rlimit {
            current: Some(0),
            maximum: Some(0),
        },
    );
    for name in switches::SCRUBBED_ENV {
        // SAFETY: called by `main` before any thread starts (step 1 of the
        // gate), so no other thread reads the environment concurrently.
        unsafe { std::env::remove_var(name) };
    }
}

/// Whether the namespace sandbox can start (4.1 step 4).
pub fn sandbox_available() -> Result<(), EngineError> {
    match std::fs::read_to_string("/proc/sys/kernel/unprivileged_userns_clone") {
        Ok(value) if value.trim() == "1" => return Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        _ => {}
    }
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    match std::fs::metadata("/usr/lib/cef/chrome-sandbox") {
        Ok(meta) if meta.uid() == 0 && meta.permissions().mode() & 0o7777 == 0o4755 => Ok(()),
        _ => Err(EngineError::Sandbox(
            "user namespaces are off and chrome-sandbox is not setuid root".to_owned(),
        )),
    }
}

/// The installed library's API hash and commit.
pub fn installed_version() -> version::Installed {
    let read = |entry: c_int| {
        let text = api_hash(sys::CEF_API_VERSION_LAST, entry);
        if text.is_null() {
            return String::new();
        }
        // SAFETY: `cef_api_hash` returns a NUL-terminated string the library
        // owns for its lifetime; it is copied at once.
        unsafe { std::ffi::CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    };
    version::Installed {
        api_hash: read(0),
        commit: read(2),
    }
}

/// An off-screen view's window: dmabuf frames unless `cpu_frames`.
fn window_info(cpu_frames: bool) -> WindowInfo {
    WindowInfo {
        windowless_rendering_enabled: 1,
        shared_texture_enabled: c_int::from(!cpu_frames),
        ..Default::default()
    }
}

fn browser_settings(frame_rate: u32) -> BrowserSettings {
    BrowserSettings {
        windowless_frame_rate: policy::frame_rate(frame_rate),
        background_color: 0xffff_ffff,
        ..Default::default()
    }
}

/// One live view.
struct LiveView {
    browser: Browser,
    browser_id: i32,
    hidden: bool,
    _observer: Option<Registration>,
}

/// The engine over CEF. Lives on the UI thread; `Drop` shuts CEF down.
pub struct CefEngine {
    sessions: Vec<(PathBuf, RequestContext)>,
    views: HashMap<ViewId, LiveView>,
    /// Inspected view to its DevTools view.
    devtools: HashMap<ViewId, ViewId>,
    next_view: u64,
    next_call: u32,
    policy: Policy,
    /// The folder of every profile's engine data.
    root: PathBuf,
    pump: pump::Pump,
    cpu_frames: bool,
    /// Pointer buttons held, as CEF's event flags.
    held: u32,
    sandbox: Sandbox,
    /// Decodes the vault's site icons ([`CefEngine::fetch_icon`]).
    decoder: Option<Browser>,
    /// Finds the originals of pictures ([`Engine::resolve`]).
    resolver: Option<confined::View>,
    /// Decodes the pictures the zoom compares ([`Engine::sample`]).
    sampler: Option<confined::View>,
    /// Scripts asked for ([`Engine::world`]) for views CEF has not made yet.
    early_scripts: HashMap<ViewId, Vec<berilo_world::Script>>,
    /// Translates ([`Engine::translate`]).
    translator: Option<confined::View>,
    /// How long it stays open with nothing to do.
    translator_idle: std::time::Duration,
}

/// The sandbox probe as the engine runs it (4.1 step 6): one hidden view on
/// `about:blank` at start, then a probe off the UI thread after each new
/// view. Until the first probe passed, views stay on `about:blank`.
struct Sandbox {
    results: mpsc::Receiver<Result<(), crate::probe::ProbeError>>,
    sender: mpsc::Sender<Result<(), crate::probe::ProbeError>>,
    proven: bool,
    failed: Option<String>,
    /// The hidden view, closed once the first probe passed.
    blank: Option<Browser>,
    /// Views asked for before the first probe passed: no browser exists for
    /// them yet, so nothing of theirs loads, shows or is stored.
    pending: HashMap<ViewId, Waiting>,
}

struct Waiting {
    session: DataSession,
    url: String,
    size: ViewSize,
}

/// How long a probe waits for a confined renderer (4.1 step 6).
const PROBE_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

/// Probes the renderers under this process until all are confined or
/// `PROBE_WITHIN` passed, on a thread of its own (it reads `/proc`);
/// `log_helpers` logs the other helpers' seccomp once (4.1 step 7).
fn spawn_probe(sender: mpsc::Sender<Result<(), crate::probe::ProbeError>>, log_helpers: bool) {
    let report = sender.clone();
    let started = std::thread::Builder::new()
        .name("berilo-sandbox-probe".to_owned())
        .spawn(move || {
            let pid = std::process::id();
            let result = std::fs::read_link("/proc/self/exe")
                .map_err(|_| crate::probe::ProbeError::Unreadable("/proc/self/exe".to_owned()))
                .and_then(|helper| {
                    let until = Instant::now() + PROBE_WITHIN;
                    loop {
                        match crate::probe::probe(pid, &helper) {
                            Ok(_) => return Ok(()),
                            Err(err) if Instant::now() >= until => return Err(err),
                            Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
                        }
                    }
                });
            if log_helpers && result.is_ok() {
                for (helper, seccomp) in crate::probe::other_helpers(pid) {
                    tracing::info!(helper, ?seccomp, "a helper outside the renderer sandbox");
                }
            }
            let _ = sender.send(result);
        });
    if started.is_err() {
        // No probe is a failed probe.
        let _ = report.send(Err(crate::probe::ProbeError::Unreadable(
            "the probe thread".to_owned(),
        )));
    }
}

impl CefEngine {
    /// The view goes to another document: its shot is given up.
    fn leave_shot(&self, view: ViewId) {
        if let Some(live) = self.views.get(&view) {
            capture::abort(live.browser_id, Some(CaptureError::Interrupted), false);
        }
    }

    /// Creates the browser of a view that waited for the first probe.
    fn open(
        &mut self,
        id: ViewId,
        session: &DataSession,
        url: &str,
        size: ViewSize,
    ) -> Result<(), EngineError> {
        let context = self.context(session).ok_or(EngineError::View)?;
        self.create(id, (session.index, context), url, size)
    }

    fn create(
        &mut self,
        id: ViewId,
        (session, mut context): (usize, RequestContext),
        url: &str,
        size: ViewSize,
    ) -> Result<(), EngineError> {
        let window_info = window_info(self.cpu_frames);
        let settings = browser_settings(self.policy.frame_rate);
        let mut client = client::new_client(0);
        // The view must be known before CEF asks its size during creation.
        let placeholder = -(i32::try_from(id.0).unwrap_or(i32::MAX));
        state::with(|s| {
            s.views.insert(
                placeholder,
                state::ViewState {
                    id,
                    size,
                    page: state::Pictures::default(),
                    popup: state::Pictures::default(),
                    popup_rect: None,
                    url: String::new(),
                    session: Some(session),
                    devtools: false,
                },
            )
        });
        state::with(|s| s.early = Some(Vec::new()));
        let mut extra_info = autoplay::extra_info(page_rules::extra_info());
        let browser = browser_host_create_browser_sync(
            Some(&window_info),
            Some(&mut client),
            Some(&url.into()),
            Some(&settings),
            extra_info.as_mut(),
            Some(&mut context),
        );
        let Some(browser) = browser else {
            state::with(|s| s.views.remove(&placeholder));
            requests::created();
            return Err(EngineError::View);
        };
        let browser_id = browser.identifier();
        filters::register(browser_id, id);
        state::with(|s| {
            if let Some(view) = s.views.remove(&placeholder) {
                s.views.insert(browser_id, view);
            }
        });
        requests::created();
        let observer = browser.host().and_then(|h| {
            h.add_dev_tools_message_observer(Some(&mut client::DevToolsResults::new()))
        });
        if let Some(host) = browser.host() {
            host.was_resized();
        }
        self.views.insert(
            id,
            LiveView {
                browser,
                browser_id,
                hidden: false,
                _observer: observer,
            },
        );
        self.run_early_scripts(id);
        Ok(())
    }

    fn run_early_scripts(&mut self, view: ViewId) {
        for script in self.early_scripts.remove(&view).unwrap_or_default() {
            self.world(view, &script);
        }
    }

    /// The start gate (4.1 steps 3 to 5) and `CefInitialize`. Call after
    /// [`run_subprocess`] returned `None` and [`harden_process`].
    pub fn start(options: StartOptions) -> Result<Self, EngineError> {
        Self::start_with(options, Vec::new())
    }

    /// [`CefEngine::start`] with extra browser switches, for the security
    /// harness only: the production binary never builds this list.
    #[cfg(feature = "harness")]
    pub fn start_for_harness(
        options: StartOptions,
        extra: Vec<(String, Option<String>)>,
    ) -> Result<Self, EngineError> {
        Self::start_with(options, extra)
    }

    fn start_with(
        options: StartOptions,
        extra: Vec<(String, Option<String>)>,
    ) -> Result<Self, EngineError> {
        let installed = installed_version();
        version::check(&installed).map_err(|system| EngineError::Mismatch {
            expected: version::EXPECTED_VERSION.to_owned(),
            system,
        })?;
        sandbox_available()?;
        let _ = PUMP_WAKER.set(options.pump);
        let _ = EXTRA_SWITCHES.set(extra);
        std::fs::create_dir_all(&options.root)
            .map_err(|e| EngineError::Profile(e.kind().to_string()))?;
        let root = options
            .root
            .to_str()
            .ok_or_else(|| EngineError::Profile("not UTF-8".to_owned()))?;
        let settings = Settings {
            no_sandbox: 0,
            windowless_rendering_enabled: 1,
            external_message_pump: 1,
            multi_threaded_message_loop: 0,
            command_line_args_disabled: 1,
            remote_debugging_port: 0,
            log_severity: LogSeverity::DISABLE,
            persist_session_cookies: 1,
            resources_dir_path: "/usr/lib/cef".into(),
            locales_dir_path: "/usr/lib/cef/locales".into(),
            root_cache_path: root.into(),
            ..Default::default()
        };
        // Only argv[0]: Berilo's own words never reach Chromium (4.1 step 5).
        let mut argv = Argv::new(std::env::args().take(1));
        let args = argv.main_args();
        let mut app = BeriloApp::new();
        if initialize(
            Some(&args),
            Some(&settings),
            Some(&mut app),
            std::ptr::null_mut(),
        ) != 1
        {
            return Err(EngineError::Start("CefInitialize".to_owned()));
        }
        // Before anything loads: from here on no proxy of the environment.
        let start_policy = Policy::default();
        policy::apply_global(&start_policy)?;
        // The probe's view: no profile (an in-memory context), no state
        // entry, so it reports nothing and every request it makes is denied.
        let blank = browser_host_create_browser_sync(
            Some(&window_info(options.cpu_frames)),
            Some(&mut client::new_client(0)),
            Some(&"about:blank".into()),
            Some(&browser_settings(Policy::default().frame_rate)),
            None,
            None,
        );
        let (sender, results) = mpsc::channel();
        match &blank {
            Some(browser) => {
                if let Some(host) = browser.host() {
                    host.was_hidden(1);
                }
                spawn_probe(sender.clone(), true);
            }
            None => {
                let _ = sender.send(Err(crate::probe::ProbeError::NoRenderer));
            }
        }
        Ok(Self {
            sessions: Vec::new(),
            views: HashMap::new(),
            devtools: HashMap::new(),
            next_view: 1,
            next_call: 1,
            policy: start_policy,
            root: options.root.clone(),
            pump: pump::Pump::default(),
            cpu_frames: {
                state::with(|s| s.cpu_frames = options.cpu_frames);
                options.cpu_frames
            },
            held: 0,
            sandbox: Sandbox {
                results,
                sender,
                proven: false,
                failed: None,
                blank,
                pending: HashMap::new(),
            },
            decoder: None,
            resolver: None,
            sampler: None,
            early_scripts: HashMap::new(),
            translator: None,
            translator_idle: translator::IDLE,
        })
    }

    /// Whether the start probe passed and none failed since (4.1 step 6).
    pub fn sandbox_proven(&self) -> bool {
        self.sandbox.proven && self.sandbox.failed.is_none()
    }

    /// Takes the probes' results: the first pass loads the views that wait
    /// on `about:blank`; any failure closes every view for good. A probe that
    /// found no renderer because no view is left is not a failure.
    fn sandbox_results(&mut self) {
        while let Ok(result) = self.sandbox.results.try_recv() {
            match result {
                Ok(()) if self.sandbox.failed.is_none() => {
                    if !self.sandbox.proven {
                        self.sandbox.proven = true;
                        if let Some(host) = self.sandbox.blank.take().and_then(|b| b.host()) {
                            host.close_browser(1);
                        }
                        let mut waiting: Vec<_> = std::mem::take(&mut self.sandbox.pending)
                            .into_iter()
                            .collect();
                        waiting.sort_by_key(|(view, _)| view.0);
                        for (view, w) in waiting {
                            if self.open(view, &w.session, &w.url, w.size).is_err() {
                                state::with(|s| s.events.push(EngineEvent::Closed { view }));
                            }
                        }
                    }
                }
                Ok(()) => {}
                Err(crate::probe::ProbeError::NoRenderer)
                    if self.sandbox.proven && self.views.is_empty() => {}
                Err(err) => self.sandbox_failed(err.to_string()),
            }
        }
    }

    fn sandbox_failed(&mut self, reason: String) {
        if self.sandbox.failed.is_some() {
            return;
        }
        tracing::error!(%reason, "the sandbox probe failed; every view closes");
        self.sandbox.failed = Some(reason.clone());
        if let Some(host) = self.decoder.take().and_then(|b| b.host()) {
            host.close_browser(1);
        }
        self.close_resolver();
        self.close_sampler();
        self.end_translator();
        // Waiting views have no browser to report their close.
        for view in std::mem::take(&mut self.sandbox.pending).into_keys() {
            state::with(|s| s.events.push(EngineEvent::Closed { view }));
        }
        if let Some(host) = self.sandbox.blank.take().and_then(|b| b.host()) {
            host.close_browser(1);
        }
        let views: Vec<ViewId> = self.views.keys().copied().collect();
        for view in views {
            self.close(view);
        }
        state::with(|s| s.events.push(EngineEvent::SandboxFailed { reason }));
    }

    /// Whether the top frame of `view` committed past a certificate error;
    /// true in every tab of the profile once one tab passed the host (5.4).
    pub fn cert_error(&self, view: ViewId) -> bool {
        let Some(browser) = self.views.get(&view).map(|v| v.browser_id) else {
            return false;
        };
        state::with(|s| s.cert_errors.contains(&browser)).unwrap_or(true)
    }

    /// The identifier of the frame that has the keyboard in `view`, if one
    /// does; [`CefEngine::bridge_send`] with no frame targets it.
    pub fn focused_frame(&self, view: ViewId) -> Option<String> {
        let frame = self.views.get(&view)?.browser.focused_frame()?;
        Some(CefString::from(&frame.identifier()).to_string())
    }

    /// Empties every grant Chromium stored for the askable permission kinds
    /// in `session` (5.3): Berilo's file is the only memory. Runs when a
    /// profile opens and after every prompt answer.
    pub fn reset_grants(&mut self, session: &DataSession) -> bool {
        self.context(session)
            .is_some_and(|context| requests::reset_grants(&context))
    }

    /// Stores a grant the way an accepted prompt does, for the harness.
    #[cfg(feature = "harness")]
    pub fn grant_for_harness(&mut self, session: &DataSession, origin: &str) {
        if let Some(context) = self.context(session) {
            let origin: CefString = origin.into();
            context.set_content_setting(
                Some(&origin),
                Some(&origin),
                ContentSettingTypes::MEDIASTREAM_CAMERA,
                ContentSettingValues::ALLOW,
            );
        }
    }

    /// Whether Chromium holds a camera grant for `origin`, for the harness.
    #[cfg(feature = "harness")]
    pub fn granted_for_harness(&self, session: &DataSession, origin: &str) -> bool {
        self.context(session).is_some_and(|context| {
            let origin: CefString = origin.into();
            context.content_setting(
                Some(&origin),
                Some(&origin),
                ContentSettingTypes::MEDIASTREAM_CAMERA,
            ) == ContentSettingValues::ALLOW
        })
    }

    fn context(&self, session: &DataSession) -> Option<RequestContext> {
        self.sessions
            .get(session.index)
            .filter(|(dir, _)| *dir == session.dir)
            .map(|(_, context)| context.clone())
    }

    /// The blocker run on every subresource (IO thread) and the phishing
    /// check run on every top-level navigation (5.7); set once.
    pub fn set_filters(
        &mut self,
        resources: filters::ResourceFilter,
        navigations: filters::NavigationFilter,
    ) {
        filters::set_resource_filter(resources);
        filters::set_navigation_filter(navigations);
    }

    /// Where new browsers take their scriptlet rules and shield from (5.7);
    /// set once.
    pub fn set_page_source(&mut self, source: Arc<dyn page_rules::PageSource>) {
        page_rules::set_page_source(source);
    }

    /// Forgets every certificate error the person passed (5.4): a tab left
    /// the host or closed.
    pub fn clear_cert_exceptions(&mut self) {
        for (_, context) in &self.sessions {
            context.clear_certificate_exceptions(None);
        }
    }

    /// CEF 158 has no off-screen DevTools: it ignores `windowless` and opens a
    /// native Chrome window that never draws here (8.1). Nothing calls this.
    ///
    /// Opens DevTools for `inspected` in an off-screen view of its own (8.1):
    /// in process, no port or pipe. The view is usable once CEF created it
    /// (its first frame); it closes with the inspected view. One per view.
    pub fn open_devtools(
        &mut self,
        inspected: ViewId,
        size: ViewSize,
    ) -> Result<ViewId, EngineError> {
        if let Some(open) = self.devtools.get(&inspected) {
            return Ok(*open);
        }
        if let Some(reason) = &self.sandbox.failed {
            return Err(EngineError::Sandbox(reason.clone()));
        }
        let host = self
            .views
            .get(&inspected)
            .and_then(|v| v.browser.host())
            .ok_or(EngineError::View)?;
        let id = ViewId(self.next_view);
        self.next_view += 1;
        let placeholder = -(i32::try_from(id.0).unwrap_or(i32::MAX));
        state::with(|s| {
            s.views.insert(
                placeholder,
                state::ViewState {
                    id,
                    size,
                    page: state::Pictures::default(),
                    popup: state::Pictures::default(),
                    popup_rect: None,
                    url: String::new(),
                    session: None,
                    devtools: true,
                },
            )
        });
        let window_info = WindowInfo {
            windowless_rendering_enabled: 1,
            shared_texture_enabled: c_int::from(!self.cpu_frames),
            runtime_style: RuntimeStyle::ALLOY,
            ..Default::default()
        };
        let settings = browser_settings(self.policy.frame_rate);
        let mut client = client::new_client(placeholder);
        host.show_dev_tools(Some(&window_info), Some(&mut client), Some(&settings), None);
        self.devtools.insert(inspected, id);
        Ok(id)
    }

    /// Runs a package's script in a frame of the view (6.2): main world, the
    /// page's own origin; `source` names it in DevTools.
    pub fn run_script(&mut self, view: ViewId, frame: &str, source: &str, code: &str) {
        let Some(live) = self.views.get(&view) else {
            return;
        };
        if let Some(frame) = live.browser.frame_by_identifier(Some(&frame.into())) {
            frame.execute_java_script(Some(&code.into()), Some(&source.into()), 1);
        }
    }

    /// One screen-share frame (RGBA, at most 1920×1080) to a frame of the
    /// view; false when it was dropped (the last one is still in flight).
    pub fn share_frame(
        &mut self,
        view: ViewId,
        frame: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> bool {
        self.views
            .get(&view)
            .is_some_and(|live| share::send(&live.browser, frame, width, height, rgba))
    }

    /// The view's share ended: no frame stays in flight.
    pub fn share_ended(&mut self, view: ViewId) {
        if let Some(live) = self.views.get(&view) {
            share::ended(live.browser.identifier());
        }
    }

    /// Sends Berilo's `kind` with a JSON `payload` to a frame's bridge
    /// script: with `frame` `None`, the focused frame (6.3: a paste goes
    /// where the caret is), else the main frame.
    pub fn bridge_send(&mut self, view: ViewId, frame: Option<&str>, kind: &str, payload: &str) {
        if let Some(live) = self.views.get(&view) {
            bridge_cef::send(&live.browser, frame, kind, payload);
        }
    }

    /// Fetches `url` outside any page: GET, no cookies or cache, at most
    /// `max` bytes, cancelled after `timeout`. The answer comes as
    /// `EngineEvent::Fetched`.
    pub fn fetch(
        &mut self,
        url: &str,
        max: usize,
        timeout: std::time::Duration,
    ) -> crate::seam::FetchId {
        fetch::start(url, max, timeout)
    }

    /// [`CefEngine::fetch`] that follows redirects of the address's own
    /// origin only (SponsorBlock, threat model 6.10).
    pub fn fetch_pinned(
        &mut self,
        url: &str,
        max: usize,
        timeout: std::time::Duration,
    ) -> crate::seam::FetchId {
        fetch::pinned(url, max, timeout)
    }

    /// Fetches a file of the translation catalogue like [`CefEngine::fetch`]:
    /// from its one host, redirects included, and at most its size. Its bytes
    /// are not checked here. Progress comes as `EngineEvent::FetchProgress`.
    pub fn fetch_model(&mut self, file: &berilo_translate::File) -> crate::seam::FetchId {
        fetch::model(file)
    }

    /// Stops a fetch, which then answers nothing.
    pub fn stop_fetch(&mut self, id: crate::seam::FetchId) {
        fetch::stop(id);
    }

    /// Fetches a vault item's site icon like [`CefEngine::fetch`], but with
    /// redirects of its own origin only and at most 64 KiB, and has a
    /// renderer decode it. The answer comes as `EngineEvent::Icon`; nothing
    /// of it is written to disk.
    pub fn fetch_icon(&mut self, url: &str) -> crate::seam::FetchId {
        let decoder = self.icon_decoder();
        fetch::icon(url, decoder)
    }

    /// The hidden blank view whose renderer decodes the site icons, made at
    /// the first one. It is of no profile, so no page shares its process and
    /// none can read which sites the vault holds. None until the sandbox is
    /// proven.
    fn icon_decoder(&mut self) -> Option<BrowserHost> {
        if !self.sandbox_proven() {
            return None;
        }
        if self.decoder.is_none() {
            self.decoder = browser_host_create_browser_sync(
                Some(&window_info(self.cpu_frames)),
                Some(&mut client::new_client(0)),
                Some(&"about:blank".into()),
                Some(&browser_settings(self.policy.frame_rate)),
                None,
                None,
            );
            if let Some(host) = self.decoder.as_ref().and_then(Browser::host) {
                host.was_hidden(1);
            }
            spawn_probe(self.sandbox.sender.clone(), false);
        }
        self.decoder.as_ref().and_then(Browser::host)
    }

    /// Berilo's malware check for downloads (5.6); set once.
    pub fn set_download_filter(&mut self, filter: downloads::DownloadFilter) {
        downloads::set_filter(filter);
    }

    /// The shared GL context frames are imported on (from `App::video`).
    pub fn set_gl(&mut self, gl: &GlHandle) {
        state::with(|s| s.gl = Some(gl.clone()));
    }

    /// CEF asked for work after `delay_ms` (the [`PumpWaker`]'s value,
    /// forwarded to the UI thread).
    pub fn schedule(&mut self, now: Instant, delay_ms: i64) {
        self.pump.schedule(now, delay_ms);
    }

    /// When the loop must wake to run [`CefEngine::pump`].
    pub fn pump_deadline(&self) -> Option<Instant> {
        self.pump.deadline()
    }

    /// Runs CEF's work if it is due; `true` when it ran.
    pub fn pump(&mut self, now: Instant) -> bool {
        self.pump.run_if_due(now, do_message_loop_work)
    }

    /// A view's GPU picture: texture, size and a generation that changes when
    /// the texture is a new one.
    pub fn picture(&self, view: ViewId, popup: bool) -> Option<(NonZeroU32, (u32, u32), u64)> {
        let browser = self.views.get(&view)?.browser_id;
        state::with(|s| {
            let v = s.views.get(&browser)?;
            state::texture(if popup { &v.popup } else { &v.page })
        })
        .flatten()
    }

    /// A view's last CPU frame (RGBA), taken.
    pub fn take_cpu_frame(&mut self, view: ViewId, popup: bool) -> Option<(Vec<u8>, (u32, u32))> {
        let browser = self.views.get(&view)?.browser_id;
        state::with(|s| {
            let v = s.views.get_mut(&browser)?;
            if popup { &mut v.popup } else { &mut v.page }.cpu.take()
        })
        .flatten()
    }

    /// Frames received for a view so far (page, popup).
    pub fn frames(&self, view: ViewId) -> (u64, u64) {
        let Some(browser) = self.views.get(&view).map(|v| v.browser_id) else {
            return (0, 0);
        };
        state::with(|s| {
            s.views
                .get(&browser)
                .map(|v| (v.page.frames, v.popup.frames))
        })
        .flatten()
        .unwrap_or((0, 0))
    }

    /// The committed URL of a view's top frame.
    pub fn url(&self, view: ViewId) -> Option<String> {
        let browser = self.views.get(&view)?.browser_id;
        state::with(|s| s.views.get(&browser).map(|v| v.url.clone())).flatten()
    }

    fn host(&self, view: ViewId) -> Option<BrowserHost> {
        self.views.get(&view)?.browser.host()
    }

    fn mouse(x: f32, y: f32, modifiers: u32) -> MouseEvent {
        MouseEvent {
            x: x.round() as c_int,
            y: y.round() as c_int,
            modifiers,
        }
    }

    fn button_flag(button: Button) -> u32 {
        match button {
            Button::Left => keys::flags::LEFT_MOUSE,
            Button::Middle => keys::flags::MIDDLE_MOUSE,
            Button::Right => keys::flags::RIGHT_MOUSE,
            Button::Back | Button::Forward => 0,
        }
    }

    fn pointer_flags(&self, mods: Mods) -> u32 {
        keys::modifier_flags(mods) | self.held
    }

    /// The left button is no longer the page's: released, or a drag took it.
    fn let_go(&mut self) {
        self.held &= !keys::flags::LEFT_MOUSE;
        state::with(|s| s.pressed = None);
    }

    /// Berilo sent `view` somewhere: a drop made before is behind it. Input
    /// does not end it: a page that stalls in `drop` gets the file request
    /// sent after the person's next press.
    fn past_drop(&self, view: ViewId) {
        if let Some(browser) = self.views.get(&view).map(|v| v.browser_id) {
            state::with(|s| s.dropped.remove(&browser));
        }
    }

    /// Gives the drag `view`'s page has under way what is meant for it; whether
    /// `event` was taken, and so the page does not get it.
    fn drag_takes(&mut self, view: ViewId, event: &InputEvent) -> bool {
        if !drag::of_page(view) {
            return false;
        }
        let step = match *event {
            InputEvent::PointerMove { x, y, mods } => DragStep::Move { x, y, mods },
            InputEvent::PointerButton {
                x,
                y,
                button: Button::Left,
                pressed: false,
                mods,
                ..
            } => DragStep::Drop { x, y, mods },
            // Its release never came: the drag is over, the press is new.
            InputEvent::PointerButton {
                button: Button::Left,
                pressed: true,
                ..
            } => {
                self.drag(view, DragStep::Cancel);
                return false;
            }
            InputEvent::PointerButton { .. } => return true,
            InputEvent::Key {
                keysym: XKB_ESCAPE,
                pressed: true,
                ..
            } => DragStep::Cancel,
            InputEvent::PointerLeave { .. } => {
                self.drag(view, DragStep::Cancel);
                return false;
            }
            _ => return false,
        };
        self.drag(view, step);
        true
    }
}

const XKB_ESCAPE: u32 = 0xff1b;

impl Engine for CefEngine {
    fn data_session(&mut self, profile_dir: &Path) -> Result<DataSession, EngineError> {
        if let Some(index) = self.sessions.iter().position(|(dir, _)| dir == profile_dir) {
            return Ok(DataSession {
                index,
                dir: profile_dir.to_path_buf(),
            });
        }
        std::fs::create_dir_all(profile_dir)
            .map_err(|e| EngineError::Profile(e.kind().to_string()))?;
        let path = profile_dir
            .to_str()
            .ok_or_else(|| EngineError::Profile("not UTF-8".to_owned()))?;
        let settings = RequestContextSettings {
            cache_path: path.into(),
            persist_session_cookies: 1,
            ..Default::default()
        };
        let ready = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut handler = ContextReady::new(Arc::clone(&ready));
        let context = request_context_create_context(Some(&settings), Some(&mut handler))
            .ok_or_else(|| EngineError::Profile("CEF refused the request context".to_owned()))?;
        // Its preferences exist only once it is initialised: run CEF's work
        // until then (a profile opens before any of its views).
        let until = Instant::now() + CONTEXT_READY_WITHIN;
        while !ready.load(std::sync::atomic::Ordering::Acquire) {
            if Instant::now() >= until {
                return Err(EngineError::Profile(
                    "the request context never initialised".to_owned(),
                ));
            }
            do_message_loop_work();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        policy::set_preferences(&context, switches::PREFERENCES)?;
        policy::apply_profile(&context, &self.policy)?;
        // Chromium keeps passed certificate errors on disk for days; whether
        // one still counts is Berilo's to say (5.4).
        context.clear_certificate_exceptions(None);
        // A grant left from an earlier run is not Berilo's (5.3).
        if !requests::reset_grants(&context) {
            return Err(EngineError::Preference(
                "profile.content_settings.exceptions".to_owned(),
            ));
        }
        state::with(|s| {
            s.contexts.push(context.clone());
            s.zooms.push(BTreeMap::new());
        });
        // A clearing owed from the last exit, before any page of the
        // profile loads; then this run's own, if the setting asks.
        let clear = self.policy.clear_on_exit;
        if clear && crate::leftover::pending(profile_dir) {
            let _ = site_data::clear_all(&[&context]);
        }
        crate::leftover::set(profile_dir, clear);
        self.sessions.push((profile_dir.to_path_buf(), context));
        Ok(DataSession {
            index: self.sessions.len() - 1,
            dir: profile_dir.to_path_buf(),
        })
    }

    fn take_popup(&mut self, opener: ViewId, url: &str) -> Option<ViewId> {
        popups::take(opener, url)
    }

    fn take_float(&mut self, opener: ViewId) -> Option<ViewId> {
        popups::take_float(opener)
    }

    fn close_unclaimed_popups(&mut self) {
        for view in popups::unclaimed() {
            match self.views.get(&view) {
                Some(live) => popups::shut(&live.browser),
                None => popups::refuse(view),
            }
        }
    }

    fn set_popups(&mut self, allowed: bool) {
        state::with(|s| s.popups_blocked = !allowed);
    }

    fn create_view(
        &mut self,
        session: &DataSession,
        url: &str,
        size: ViewSize,
    ) -> Result<ViewId, EngineError> {
        if let Some(reason) = &self.sandbox.failed {
            return Err(EngineError::Sandbox(reason.clone()));
        }
        let context = self.context(session).ok_or(EngineError::View)?;
        let id = ViewId(self.next_view);
        self.next_view += 1;
        if !self.sandbox.proven {
            self.sandbox.pending.insert(
                id,
                Waiting {
                    session: session.clone(),
                    url: url.to_owned(),
                    size,
                },
            );
            return Ok(id);
        }
        self.create(id, (session.index, context), url, size)?;
        spawn_probe(self.sandbox.sender.clone(), false);
        Ok(id)
    }

    fn close(&mut self, view: ViewId) {
        self.drag(view, DragStep::Cancel);
        if let Some(tools) = self.devtools.remove(&view) {
            self.close(tools);
        }
        self.devtools.retain(|_, tools| *tools != view);
        self.sandbox.pending.remove(&view);
        self.early_scripts.remove(&view);
        if let Some(live) = self.views.remove(&view) {
            capture::forget(live.browser_id);
            world::forget(live.browser_id);
            requests::deny_all(live.browser_id);
            if let Some(host) = live.browser.host() {
                host.close_browser(1);
            }
        } else if popups::is_popup(view) {
            // Taken before CEF finished making it.
            popups::refuse(view);
        }
    }

    fn navigate(&mut self, view: ViewId, url: &str) {
        self.leave_shot(view);
        self.past_drop(view);
        if let Some(waiting) = self.sandbox.pending.get_mut(&view) {
            url.clone_into(&mut waiting.url);
            return;
        }
        if let Some(frame) = self.views.get(&view).and_then(|v| v.browser.main_frame()) {
            frame.load_url(Some(&url.into()));
        }
    }

    fn back(&mut self, view: ViewId) {
        self.leave_shot(view);
        self.past_drop(view);
        if let Some(live) = self.views.get(&view) {
            live.browser.go_back();
        }
    }

    fn forward(&mut self, view: ViewId) {
        self.leave_shot(view);
        self.past_drop(view);
        if let Some(live) = self.views.get(&view) {
            live.browser.go_forward();
        }
    }

    fn reload(&mut self, view: ViewId) {
        self.leave_shot(view);
        self.past_drop(view);
        if let Some(live) = self.views.get(&view) {
            live.browser.reload();
        }
    }

    fn stop(&mut self, view: ViewId) {
        if let Some(live) = self.views.get(&view) {
            live.browser.stop_load();
        }
    }

    fn resize(&mut self, view: ViewId, size: ViewSize) {
        if let Some(waiting) = self.sandbox.pending.get_mut(&view) {
            waiting.size = size;
            return;
        }
        let Some(browser) = self.views.get(&view).map(|v| v.browser_id) else {
            // A pop-up CEF is still making starts at this size.
            state::with(|s| {
                if let Some(v) = s.views.values_mut().find(|v| v.id == view) {
                    v.size = size;
                }
            });
            return;
        };
        // A shot cannot outlive the size it was measured in.
        if state::with(|s| s.views.get(&browser).is_some_and(|v| v.size != size)) == Some(true) {
            capture::abort(browser, Some(CaptureError::Interrupted), true);
            capture::resized(browser, size);
        }
        let changed_scale = state::with(|s| {
            let v = s.views.get_mut(&browser)?;
            let changed = v.size.scale != size.scale;
            v.size = size;
            Some(changed)
        })
        .flatten()
        .unwrap_or(false);
        if let Some(host) = self.host(view) {
            if changed_scale {
                host.notify_screen_info_changed();
            }
            host.was_resized();
        }
    }

    fn set_hidden(&mut self, view: ViewId, hidden: bool) {
        if hidden {
            self.drag(view, DragStep::Cancel);
            // Before it is hidden, so that the view takes its size back.
            if let Some(live) = self.views.get(&view) {
                let why = Some(CaptureError::Interrupted);
                capture::abort(live.browser_id, why, true);
            }
        }
        if let Some(host) = self.host(view) {
            host.was_hidden(c_int::from(hidden));
            host.set_windowless_frame_rate(if hidden {
                1
            } else {
                policy::frame_rate(self.policy.frame_rate)
            });
        }
        if let Some(live) = self.views.get_mut(&view) {
            live.hidden = hidden;
        }
    }

    fn exit_fullscreen(&mut self, view: ViewId) {
        if let Some(host) = self.host(view) {
            host.exit_fullscreen(1);
        }
    }

    fn drag(&mut self, view: ViewId, step: DragStep) {
        let page = drag::of_page(view);
        // Nothing is dragged onto a page that is being shot.
        if step != DragStep::Cancel
            && self
                .views
                .get(&view)
                .is_some_and(|live| capture::running(live.browser_id))
        {
            return;
        }
        let browser = self.views.get(&view).map(|v| &v.browser);
        match step {
            DragStep::Move { x, y, mods } if page => drag::over(view, x, y, mods),
            DragStep::Drop { x, y, mods } if page => drag::release(view, x, y, mods),
            DragStep::Move { .. } | DragStep::Drop { .. } => {}
            DragStep::FilesOver { x, y } => {
                if let Some(browser) = browser {
                    drag::files_over(browser, x, y);
                }
            }
            DragStep::Files { paths, x, y } => {
                if let Some(browser) = browser {
                    drag::files_drop(browser, &paths, x, y);
                }
            }
            DragStep::Cancel => drag::cancel(view),
        }
        // However it ended, the button that carried it is no longer the page's.
        if page && !drag::active(view) {
            self.let_go();
        }
    }

    fn send(&mut self, view: ViewId, event: InputEvent) {
        if self
            .views
            .get(&view)
            .is_some_and(|live| capture::holds_input(live.browser_id, &event))
        {
            return;
        }
        if self.drag_takes(view, &event) {
            return;
        }
        let Some(host) = self.host(view) else { return };
        match event {
            InputEvent::PointerMove { x, y, mods } => {
                host.send_mouse_move_event(Some(&Self::mouse(x, y, self.pointer_flags(mods))), 0);
            }
            InputEvent::PointerLeave { mods } => {
                state::with(|s| s.pressed = None);
                host.send_mouse_move_event(
                    Some(&Self::mouse(0.0, 0.0, self.pointer_flags(mods))),
                    1,
                );
            }
            InputEvent::PointerButton {
                x,
                y,
                button,
                pressed,
                clicks,
                mods,
            } => {
                let kind = match button {
                    Button::Left => MouseButtonType::LEFT,
                    Button::Middle => MouseButtonType::MIDDLE,
                    Button::Right => MouseButtonType::RIGHT,
                    Button::Back => {
                        if pressed {
                            self.back(view);
                        }
                        return;
                    }
                    Button::Forward => {
                        if pressed {
                            self.forward(view);
                        }
                        return;
                    }
                };
                let flag = Self::button_flag(button);
                if pressed {
                    self.held |= flag;
                } else {
                    self.held &= !flag;
                }
                if button == Button::Left {
                    let on = self.views.get(&view).filter(|_| pressed);
                    state::with(|s| s.pressed = on.map(|v| v.browser_id));
                }
                host.send_mouse_click_event(
                    Some(&Self::mouse(x, y, self.pointer_flags(mods))),
                    kind,
                    c_int::from(!pressed),
                    c_int::from(clicks.max(1)),
                );
            }
            InputEvent::Wheel { x, y, dx, dy, mods } => {
                host.send_mouse_wheel_event(
                    Some(&Self::mouse(x, y, self.pointer_flags(mods))),
                    (-dx).round() as c_int,
                    (-dy).round() as c_int,
                );
            }
            InputEvent::Key {
                keysym,
                native,
                text,
                mods,
                pressed,
                repeat,
            } => {
                for stroke in keys::strokes(keysym, native, text.as_deref(), mods, pressed, repeat)
                {
                    let event = KeyEvent {
                        type_: match stroke.kind {
                            keys::StrokeKind::RawKeyDown => KeyEventType::RAWKEYDOWN,
                            keys::StrokeKind::KeyUp => KeyEventType::KEYUP,
                            keys::StrokeKind::Char => KeyEventType::CHAR,
                        },
                        modifiers: stroke.modifiers,
                        windows_key_code: stroke.windows_key_code,
                        native_key_code: stroke.native_key_code,
                        character: stroke.character,
                        unmodified_character: stroke.character,
                        ..Default::default()
                    };
                    host.send_key_event(Some(&event));
                }
            }
            InputEvent::Focus(on) => host.set_focus(c_int::from(on)),
        }
    }

    fn cdp(&mut self, view: ViewId, call: CdpCall) -> u32 {
        let number = self.next_call;
        self.next_call = self.next_call.wrapping_add(1).max(1);
        let (method, params) = cdp::method(&call);
        let sent = self.host(view).is_some_and(|host| {
            let params =
                cef::parse_json(Some(&params.as_str().into()), JsonParserOptions::default());
            let mut dict = params.and_then(|v| v.dictionary());
            host.execute_dev_tools_method(
                c_int::try_from(number).unwrap_or(0),
                Some(&method.into()),
                dict.as_mut(),
            ) != 0
        });
        if !sent {
            state::with(|s| {
                s.events.push(EngineEvent::Cdp {
                    view,
                    call: number,
                    result: Err(crate::seam::CdpError::NoView),
                })
            });
        }
        number
    }

    fn answer(&mut self, request: RequestId, answer: Answer) {
        requests::answer(request, answer);
    }

    fn set_policy(&mut self, policy: &Policy) -> Result<(), EngineError> {
        CefEngine::set_policy(self, policy)
    }

    fn cookie_domains(&mut self, session: &DataSession) -> Option<Vec<(String, u32)>> {
        self.cookie_domains_of(session)
    }

    fn clear_site(&mut self, session: &DataSession, hosts: &[String], origins: &[String]) -> bool {
        self.clear_site_of(session, hosts, origins)
    }

    fn set_zooms(&mut self, session: &DataSession, zooms: &BTreeMap<String, u32>) {
        CefEngine::set_zooms(self, session, zooms);
    }

    fn cancel_download(&mut self, id: crate::seam::DownloadId) {
        downloads::cancel(id);
    }

    fn edit(&mut self, view: ViewId, command: EditCommand) {
        let frame = self
            .views
            .get(&view)
            .and_then(|live| live.browser.focused_frame());
        if let Some(frame) = frame {
            match command {
                EditCommand::Cut => frame.cut(),
                EditCommand::Copy => frame.copy(),
                EditCommand::SelectAll => frame.select_all(),
            }
        }
    }

    fn save(&mut self, view: ViewId, url: &str) {
        if let Some(host) = self.host(view) {
            host.start_download(Some(&url.into()));
        }
    }

    fn copy_image(&mut self, view: ViewId, url: &str, id: u32) {
        if let Some(live) = self.views.get(&view) {
            client::copy_image(&live.browser, url, id, true);
        }
    }

    fn thumbnail(&mut self, view: ViewId, url: &str, id: u32) {
        if let Some(live) = self.views.get(&view) {
            client::thumbnail(&live.browser, url, id);
        }
    }

    fn copy_picture(&mut self, view: ViewId, url: &str, id: u32) {
        if let Some(live) = self.views.get(&view) {
            client::copy_image(&live.browser, url, id, false);
        }
    }

    fn resolve(&mut self, url: &str) -> u32 {
        self.resolve_url(url)
    }

    fn sample(&mut self, url: &str, within: std::time::Duration) -> u32 {
        self.sample_url(url, within)
    }

    fn forget_sample(&mut self, id: u32) {
        samples::forget(id);
    }

    fn read_consent(&mut self, view: ViewId, id: u32) {
        if let Some(live) = self.views.get(&view) {
            site_data::read_consent(&live.browser, live.browser_id, id);
        }
    }

    fn world(&mut self, view: ViewId, script: &berilo_world::Script) {
        if let Some(live) = self.views.get(&view) {
            world::enable(&live.browser, script.clone());
        } else if self.sandbox.pending.contains_key(&view) || popups::is_popup(view) {
            self.early_scripts
                .entry(view)
                .or_default()
                .push(script.clone());
        }
    }

    fn capture(&mut self, view: ViewId) -> Result<(), CaptureError> {
        match self.views.get(&view) {
            Some(live) if !live.hidden => capture::start(&live.browser),
            _ => Err(CaptureError::Failed),
        }
    }

    fn cancel_capture(&mut self, view: ViewId) {
        if let Some(live) = self.views.get(&view) {
            capture::abort(live.browser_id, None, true);
        }
    }

    fn world_off(&mut self, view: ViewId, feature: berilo_world::Feature) {
        if let Some(live) = self.views.get(&view) {
            world::disable(live.browser_id, feature);
        } else if let Some(early) = self.early_scripts.get_mut(&view) {
            early.retain(|script| script.feature() != feature);
        }
    }

    fn world_send(
        &mut self,
        view: ViewId,
        frame: berilo_world::FrameId,
        feature: berilo_world::Feature,
        text: &str,
    ) -> bool {
        self.views
            .get(&view)
            .is_some_and(|live| world::send(live.browser_id, frame, feature, text))
    }

    fn world_send_anew(
        &mut self,
        view: ViewId,
        frame: berilo_world::FrameId,
        feature: berilo_world::Feature,
        text: &str,
    ) -> bool {
        self.views
            .get(&view)
            .is_some_and(|live| world::send_anew(live.browser_id, frame, feature, text))
    }

    fn world_float(&mut self, view: ViewId, frame: berilo_world::FrameId) -> berilo_world::Pressed {
        let live = self.views.get(&view);
        live.map_or(berilo_world::Pressed::Gone, |live| {
            world::float(live.browser_id, frame)
        })
    }

    fn translate(&mut self, route: Route, batch: Batch) -> BatchId {
        self.translate_batch(route, batch)
    }

    fn stop_translating(&mut self, batch: BatchId) {
        translator::stop(batch);
    }

    fn hand_model(&mut self, model: &'static Model, files: Option<ModelFiles>) {
        self.model_handed(model, files);
    }

    fn drain(&mut self) -> Vec<EngineEvent> {
        self.sandbox_results();
        self.resolver_step();
        fetch::expire(std::time::Instant::now());
        self.sampler_step();
        self.translator_step();
        for (id, browser) in state::with(|s| std::mem::take(&mut s.adopt)).unwrap_or_default() {
            let browser_id = browser.identifier();
            if popups::was_refused(id) || self.sandbox.failed.is_some() {
                popups::shut(&browser);
                continue;
            }
            if let Some(host) = browser.host() {
                host.was_hidden(0);
                host.was_resized();
                host.invalidate(PaintElementType::VIEW);
            }
            // A pop-up prints and gets its sandbox check like any view; the
            // tools do neither.
            let observer = popups::is_popup(id).then(|| {
                spawn_probe(self.sandbox.sender.clone(), false);
                browser.host().and_then(|h| {
                    h.add_dev_tools_message_observer(Some(&mut client::DevToolsResults::new()))
                })
            });
            self.views.insert(
                id,
                LiveView {
                    browser,
                    browser_id,
                    hidden: false,
                    _observer: observer.flatten(),
                },
            );
            self.run_early_scripts(id);
        }
        let events = state::with(|s| std::mem::take(&mut s.events)).unwrap_or_default();
        // A page that closed itself: its browser is gone.
        for event in &events {
            if let EngineEvent::Closed { view } = event {
                self.views.remove(view);
                self.early_scripts.remove(view);
            }
        }
        events
    }
}

impl Drop for CefEngine {
    fn drop(&mut self) {
        if let Some(host) = self.sandbox.blank.take().and_then(|b| b.host()) {
            host.close_browser(1);
        }
        if let Some(host) = self.decoder.take().and_then(|b| b.host()) {
            host.close_browser(1);
        }
        self.close_resolver();
        self.close_sampler();
        self.end_translator();
        for (_, live) in self.views.drain() {
            if let Some(host) = live.browser.host() {
                host.close_browser(1);
            }
        }
        // Let the closes run before shutting down.
        for _ in 0..50 {
            do_message_loop_work();
        }
        drop(state::with(|s| {
            (
                std::mem::take(&mut s.worlds),
                std::mem::take(&mut s.captures),
            )
        }));
        // With every page closed, nothing writes a cookie back.
        self.clear_for_exit();
        state::with(|s| {
            s.drag = None;
            for (_, mut view) in s.views.drain() {
                if let Some(mut p) = view.page.gpu.take() {
                    p.destroy();
                }
                if let Some(mut p) = view.popup.gpu.take() {
                    p.destroy();
                }
            }
        });
        self.sessions.clear();
        state::with(|s| {
            s.contexts.clear();
            s.zooms.clear();
        });
        shutdown();
    }
}
