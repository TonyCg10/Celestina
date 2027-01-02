//! The confinement of Berilo's own hidden views (BER-29): one that runs third-party rules over addresses, one that decodes
//! pictures, one that translates (BER-32). Each has a request context, so a renderer, of its own, and none reaches the
//! network.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use cef::*;

use super::{
    bridge_cef::text,
    browser_settings, client, downloads, policy, resolver, samples, spawn_probe, state,
    switches::{self, Pref},
    translator, window_info, CefEngine,
};
use crate::policy::{Policy, WebRtcPolicy};

/// The proxy of a confined context. The kernel refuses a TCP connection
/// to the broadcast address before any packet, and the bypass rule takes
/// loopback through it too, so what no handler sees (a WebSocket) also fails.
const NO_ROUTE: Pref<'static> = Pref::Texts(&[
    ("mode", "fixed_servers"),
    ("server", "http://255.255.255.255:9"),
    ("bypass_list", "<-loopback>"),
]);

/// How long a view may take to open and read its script.
pub(super) const OPEN_WITHIN: Duration = Duration::from_secs(15);

/// In the browser's `extra_info`: this renderer serves a confined view.
const MARK: &str = "berilo-confined";
const LOAD: &str = "berilo-confined-load";
const LOADED: &str = "berilo-confined-loaded";

/// WebRTC taken out of a window of a confined view. Its sockets stop at the
/// proxy, but a TURN server or a candidate given by name is first looked up
/// through the machine's own resolver (measured), and a name carries data out.
const NO_WEBRTC: &str = r#"for (const name of ["RTCPeerConnection", "webkitRTCPeerConnection"]) {
  Object.defineProperty(globalThis, name, { value: undefined, writable: false, configurable: false });
}"#;

/// Requests [`Refuse`] stopped, for the harness.
static REFUSED: AtomicU64 = AtomicU64::new(0);

/// What a confined view is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    /// Image Max URL (`resolver`).
    Rules,
    /// Decoding pictures (`samples`); no third-party code.
    Pictures,
    /// Firefox's translation engine (`translator`).
    Words,
}

impl Role {
    /// The number [`LOAD`] carries.
    fn number(self) -> i32 {
        match self {
            Self::Rules => 0,
            Self::Pictures => 1,
            Self::Words => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Stage {
    #[default]
    Closed,
    /// The context or the blank document is on its way.
    Opening,
    /// The renderer reads its script.
    Loading,
    Ready,
    /// The renderer died, or could not read its script.
    Gone,
}

/// Where a role's view stands, in the shared state.
#[derive(Default)]
pub(super) struct Life {
    /// Which view the stage is of: a closed one's late callbacks do nothing.
    pub(super) run: u32,
    pub(super) stage: Stage,
    /// What reading the script took in the renderer.
    pub(super) loaded_in: Option<Duration>,
}

impl Life {
    /// Ends the view now open: what it still says is of no run.
    pub(super) fn end(&mut self) {
        self.run = self.run.wrapping_add(1);
        self.stage = Stage::Closed;
    }
}

fn life(shared: &mut state::Shared, role: Role) -> &mut Life {
    match role {
        Role::Rules => &mut shared.resolver.life,
        Role::Pictures => &mut shared.samples.life,
        Role::Words => &mut shared.translator.life,
    }
}

/// A confined view, held by the engine.
pub(super) struct View {
    context: RequestContext,
    ready: Arc<AtomicBool>,
    browser: Option<Browser>,
}

impl View {
    pub(super) fn frame(&self) -> Option<Frame> {
        self.browser.as_ref().and_then(Browser::main_frame)
    }

    pub(super) fn close(self) {
        if let Some(host) = self.browser.and_then(|browser| browser.host()) {
            host.close_browser(1);
        }
    }

    /// Runs `code` in the view's page, as its script gone wrong would.
    #[cfg(feature = "harness")]
    pub(super) fn run(&self, code: &str) -> bool {
        let frame = self.frame();
        if let Some(frame) = &frame {
            frame.execute_java_script(Some(&code.into()), None, 1);
        }
        frame.is_some()
    }
}

fn message(name: &str, fill: impl FnOnce(&ListValue)) -> Option<ProcessMessage> {
    let message = process_message_create(Some(&name.into()))?;
    fill(&message.argument_list()?);
    Some(message)
}

pub(super) fn to_renderer(frame: &Frame, name: &str, fill: impl FnOnce(&ListValue)) {
    if let Some(mut message) = message(name, fill) {
        frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
    }
}

pub(super) fn to_browser(frame: &Frame, name: &str, fill: impl FnOnce(&ListValue)) {
    if let Some(mut message) = message(name, fill) {
        frame.send_process_message(ProcessId::BROWSER, Some(&mut message));
    }
}

/// Requests of the confined views refused so far.
#[cfg(feature = "harness")]
pub(super) fn refused() -> u64 {
    REFUSED.load(Ordering::Relaxed)
}

// Browser process.

impl CefEngine {
    /// The role's view one step further: the context first, then the browser
    /// in it. `None` when CEF refuses either; `held` is what the last call
    /// gave.
    pub(super) fn confine(&self, held: Option<View>, role: Role) -> Option<View> {
        match held {
            None => open_context(),
            Some(view) if view.browser.is_some() || !view.ready.load(Ordering::Acquire) => {
                Some(view)
            }
            Some(view) => self.open_confined(view, role),
        }
    }

    /// Creates the browser once its context is initialised; `None` when CEF
    /// refuses a preference or the browser: without them nothing runs.
    fn open_confined(&self, mut view: View, role: Role) -> Option<View> {
        policy::set_preferences(&view.context, switches::PREFERENCES).ok()?;
        let hidden = Policy {
            webrtc: WebRtcPolicy::Hidden,
            ..Policy::default()
        };
        policy::set_preferences(&view.context, &switches::policy_preferences(&hidden)).ok()?;
        policy::set_preferences(&view.context, &[("proxy", NO_ROUTE)]).ok()?;
        let run = state::with(|s| {
            let life = life(s, role);
            life.end();
            life.stage = Stage::Opening;
            life.run
        })?;
        let mut mark = dictionary_value_create()?;
        mark.set_bool(Some(&MARK.into()), 1);
        let browser = browser_host_create_browser_sync(
            Some(&window_info(self.cpu_frames)),
            Some(&mut new_client(role, run)),
            Some(&"about:blank".into()),
            Some(&browser_settings(1)),
            Some(&mut mark),
            Some(&mut view.context),
        )?;
        if let Some(host) = browser.host() {
            host.was_hidden(1);
        }
        spawn_probe(self.sandbox.sender.clone(), false);
        view.browser = Some(browser);
        Some(view)
    }
}

fn open_context() -> Option<View> {
    let ready = Arc::new(AtomicBool::new(false));
    let mut handler = Context::new(Arc::clone(&ready));
    // No cache path: nothing of it is written to disk.
    let settings = RequestContextSettings::default();
    let context = request_context_create_context(Some(&settings), Some(&mut handler))?;
    Some(View {
        context,
        ready,
        browser: None,
    })
}

/// Sets the stage of the role's view `run`, if it is still the one open.
fn stage(role: Role, run: u32, from: Option<Stage>, to: Stage) -> bool {
    state::with(|s| {
        let r = life(s, role);
        let moves = r.run == run && from.is_none_or(|from| r.stage == from);
        if moves {
            r.stage = to;
        }
        moves
    })
    .unwrap_or(false)
}

/// What a confined renderer says. It runs third-party code or takes a
/// stranger's picture or text: every field is taken as hostile.
fn heard(role: Role, run: u32, message: &ProcessMessage) {
    let Some(list) = message.argument_list() else {
        return;
    };
    let name = text(message.name());
    if name == LOADED {
        if list.int(0) != 1 {
            stage(role, run, None, Stage::Gone);
        } else if stage(role, run, Some(Stage::Loading), Stage::Ready) {
            let took = Duration::from_millis(u64::try_from(list.int(1)).unwrap_or(0));
            state::with(|s| life(s, role).loaded_in = Some(took));
            tracing::info!(?role, ?took, "a confined view read its script");
        }
        return;
    }
    match role {
        Role::Rules => resolver::heard(run, &name, &list),
        Role::Pictures => samples::heard(run, &name, &list),
        Role::Words => translator::heard(run, &name, &list),
    }
}

wrap_request_context_handler! {
    struct Context {
        ready: Arc<AtomicBool>,
    }

    impl RequestContextHandler {
        fn on_request_context_initialized(&self, _request_context: Option<&mut RequestContext>) {
            self.ready.store(true, Ordering::Release);
        }

        // Requests of no browser (a worker's) come here alone.
        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut cef::Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            refuse(disable_default_handling)
        }
    }
}

fn refuse(
    disable_default_handling: Option<&mut ::std::os::raw::c_int>,
) -> Option<ResourceRequestHandler> {
    if let Some(disable) = disable_default_handling {
        *disable = 1;
    }
    Some(Refuse::new())
}

wrap_resource_request_handler! {
    struct Refuse;

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut cef::Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            REFUSED.fetch_add(1, Ordering::Relaxed);
            ReturnValue::CANCEL
        }

        fn on_protocol_execution(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut cef::Request>,
            allow_os_execution: Option<&mut ::std::os::raw::c_int>,
        ) {
            if let Some(allow) = allow_os_execution {
                *allow = 0;
            }
        }
    }
}

wrap_request_handler! {
    struct Requests {
        role: Role,
        run: u32,
    }

    impl RequestHandler {
        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut cef::Request>,
            _user_gesture: ::std::os::raw::c_int,
            _is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let blank = request.is_some_and(|r| text(r.url()) == "about:blank");
            ::std::os::raw::c_int::from(!blank)
        }

        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _target_url: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            1
        }

        fn on_render_process_terminated(
            &self,
            _browser: Option<&mut Browser>,
            _status: TerminationStatus,
            _error_code: ::std::os::raw::c_int,
            _error_string: Option<&CefString>,
        ) {
            stage(self.role, self.run, None, Stage::Gone);
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut cef::Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            refuse(disable_default_handling)
        }
    }
}

wrap_life_span_handler! {
    struct NoWindows;

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            _target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            1
        }
    }
}

wrap_load_handler! {
    struct Opened {
        role: Role,
        run: u32,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            _can_go_back: ::std::os::raw::c_int,
            _can_go_forward: ::std::os::raw::c_int,
        ) {
            if is_loading != 0 {
                return;
            }
            let Some(frame) = browser.and_then(|b| b.main_frame()) else { return };
            if stage(self.role, self.run, Some(Stage::Opening), Stage::Loading) {
                to_renderer(&frame, LOAD, |list| {
                    list.set_int(0, self.role.number());
                });
            }
        }
    }
}

// The handlers shared with pages find no view for this browser, so they ask
// Berilo nothing and deny.
wrap_client! {
    struct ConfinedClient {
        role: Role,
        run: u32,
        render: RenderHandler,
        load: LoadHandler,
        life_span: LifeSpanHandler,
        requests: RequestHandler,
        dialogs: JsdialogHandler,
        permissions: PermissionHandler,
        downloads: DownloadHandler,
        choosers: DialogHandler,
    }

    impl Client {
        fn render_handler(&self) -> Option<cef::RenderHandler> {
            Some(self.render.clone())
        }
        fn load_handler(&self) -> Option<cef::LoadHandler> {
            Some(self.load.clone())
        }
        fn life_span_handler(&self) -> Option<cef::LifeSpanHandler> {
            Some(self.life_span.clone())
        }
        fn request_handler(&self) -> Option<cef::RequestHandler> {
            Some(self.requests.clone())
        }
        fn jsdialog_handler(&self) -> Option<cef::JsdialogHandler> {
            Some(self.dialogs.clone())
        }
        fn permission_handler(&self) -> Option<cef::PermissionHandler> {
            Some(self.permissions.clone())
        }
        fn download_handler(&self) -> Option<cef::DownloadHandler> {
            Some(self.downloads.clone())
        }
        fn dialog_handler(&self) -> Option<cef::DialogHandler> {
            Some(self.choosers.clone())
        }
        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            if let Some(message) = message {
                heard(self.role, self.run, message);
            }
            1
        }
    }
}

fn new_client(role: Role, run: u32) -> Client {
    ConfinedClient::new(
        role,
        run,
        client::Render::new(),
        Opened::new(role, run),
        NoWindows::new(),
        Requests::new(role, run),
        client::Dialogs::new(),
        client::Permissions::new(),
        downloads::DownloadsHandler::new(),
        downloads::Choosers::new(),
    )
}

// Renderer.

thread_local! {
    /// The browsers of this renderer that are confined views.
    static OWN: RefCell<HashSet<i32>> = RefCell::new(HashSet::new());
    /// The view's context and the function its script returns. One view a
    /// renderer: each has its own request context.
    static ENTRY: RefCell<Option<(V8Context, V8Value)>> = const { RefCell::new(None) };
    /// A window kept WebRTC: the view loads nothing and is closed.
    static UNSEALED: Cell<bool> = const { Cell::new(false) };
}

/// Renderer: whether `browser` is a confined view, which gets no page script, no
/// bridge and no package.
pub(super) fn is_confined(browser: Option<&Browser>) -> bool {
    browser.is_some_and(|b| OWN.with(|own| own.borrow().contains(&b.identifier())))
}

pub(super) fn browser_created(browser: Option<&Browser>, extra_info: Option<&DictionaryValue>) {
    let marked = extra_info.is_some_and(|info| info.bool(Some(&MARK.into())) != 0);
    if let Some(browser) = browser.filter(|_| marked) {
        OWN.with(|own| own.borrow_mut().insert(browser.identifier()));
    }
}

/// Renderer: a window of a confined view, a frame's too, before any script
/// runs in it.
pub(super) fn context_created(context: &mut V8Context) {
    let (mut answer, mut exception) = (None, None);
    let ran = context.eval(
        Some(&NO_WEBRTC.into()),
        None,
        0,
        Some(&mut answer),
        Some(&mut exception),
    );
    if ran == 0 {
        UNSEALED.set(true);
    }
}

pub(super) fn context_released(context: Option<&mut V8Context>) {
    ENTRY.with(|loaded| {
        let mut loaded = loaded.borrow_mut();
        if loaded
            .as_ref()
            .is_some_and(|(c, _)| c.is_same(context) != 0)
        {
            *loaded = None;
        }
    });
}

/// Renderer: what Berilo asks of a confined view.
pub(super) fn received(frame: &Frame, message: &ProcessMessage) {
    // What is in shared memory has no list.
    let list = message.argument_list();
    let name = text(message.name());
    if name == LOAD {
        let start = Instant::now();
        let loaded = match list.map(|list| list.int(0)) {
            Some(0) => load(frame, &resolver::script(), "maxurl.js"),
            Some(1) => load(frame, samples::SCRIPT, "sample.js"),
            Some(2) => load(frame, translator::SCRIPT, "translator.js"),
            _ => None,
        };
        let took = i32::try_from(start.elapsed().as_millis()).unwrap_or(i32::MAX);
        let ok = loaded.is_some();
        ENTRY.with(|slot| *slot.borrow_mut() = loaded);
        to_browser(frame, LOADED, |list| {
            list.set_int(0, i32::from(ok));
            list.set_int(1, took);
        });
        return;
    }
    let taken = match list {
        Some(list) => resolver::asked(&name, &list)
            .or_else(|| samples::asked(&name, &list))
            .or_else(|| translator::asked(&name, &list)),
        None => translator::given(&name, message),
    };
    if taken.is_none() {
        to_browser(frame, LOADED, |list| {
            list.set_int(0, 0);
        });
    }
}

/// Runs `code` and keeps the function it gives.
fn load(frame: &Frame, code: &str, name: &str) -> Option<(V8Context, V8Value)> {
    if UNSEALED.get() {
        return None;
    }
    let context = frame.v8_context()?;
    let mut answer = None;
    let mut exception = None;
    let ran = context.eval(
        Some(&code.into()),
        Some(&name.into()),
        1,
        Some(&mut answer),
        Some(&mut exception),
    );
    let entry = answer.filter(|f| ran != 0 && f.is_function() != 0)?;
    Some((context, entry))
}

/// Calls the script's function with what `arguments` makes inside its
/// context: values, never source.
pub(super) fn call<const N: usize>(arguments: impl FnOnce() -> [Option<V8Value>; N]) -> Option<()> {
    let (mut context, entry) = ENTRY.with(|loaded| loaded.borrow().clone())?;
    if context.enter() == 0 {
        return None;
    }
    let args = arguments();
    let _ = context.exit();
    if args.iter().any(Option::is_none) {
        return None;
    }
    entry
        .execute_function_with_context(Some(&mut context), None, Some(&args))
        .map(|_| ())
}
