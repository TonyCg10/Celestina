//! The window tests' fake engine and bench: a `Browser` on a login page and the windows that draw it, no compositor.

use std::path::PathBuf;
use std::{
    cell::Cell,
    collections::HashMap,
    num::NonZeroU32,
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

use berilo_core::{Profile, ProfileId, Space, SpaceId, Tab, TabId};
use berilo_engine::{
    bridge::{BridgeMessage, FrameRef},
    world::{CaptureError, Feature, FrameId, Pressed, Script},
    Answer, CdpCall, DataSession, Engine, EngineError, EngineEvent, FetchId, InputEvent, RequestId,
    ViewId, ViewSize,
};
use berilo_translate::BatchId;
use berilo_vault_io::{
    control::Done,
    items::{Entry, Field, ItemAnswer, ItemJob, ItemKind, ItemValue, Meta},
    menu::{MenuClick, MenuShown, Page, Screen, Slot, Status},
};
use celestina_app::{
    controls::testing::laid_out, AppCx, ControlSurface, CursorShape, Rect, SurfaceLook, UiEvent,
    View, WindowId,
};
use celestina_app_contract::{Asks, Effects};
use celestina_paint::{Role, Theme};
use celestina_ui::{Interaction, Key, Tree};
use celestina_wayland::{egl::GlHandle, Placement, PopupId, PopupShell};
use zeroize::Zeroizing;

use super::{Browser, Message};
use crate::{
    guard::Loaded,
    host::{Host, PageText},
    prompts::Choice,
    tabs::Lifecycle,
    ui::vault::{VaultClick, NOTES},
};

pub(super) const SIZE: (f32, f32) = (1248.0, 768.0);
pub(super) const BTN_LEFT: u32 = 0x110;
pub(super) const BANK: &str = "0b5f7c4e-1a2b-4c3d-8e9f-001122334455";
pub(super) const URL: &str = "https://banco.example/login";

/// The engine behind a window test: it keeps what the window sent it.
#[derive(Default)]
pub(super) struct Fake {
    next: u64,
    /// `bridge_send`: view, frame id, kind, payload.
    pub(super) sent: Vec<(ViewId, Option<String>, String, String)>,
    /// `cancel_capture`: the views.
    pub(super) cancelled: Vec<ViewId>,
    /// `send`: the input forwarded to the page.
    pub(super) inputs: Vec<InputEvent>,
    /// `back` and `forward`, in order (`true`: forward).
    pub(super) history: Vec<bool>,
    pub(super) reloads: Vec<ViewId>,
    /// What `take_popup` hands over: opener, pop-up.
    pub(super) popup: Option<(ViewId, ViewId)>,
    /// What `take_float` hands over: opener, floating window.
    pub(super) float: Option<(ViewId, ViewId)>,
    /// `resize`, `set_hidden` and `close`, in order.
    pub(super) sized: Vec<(ViewId, (u32, u32))>,
    pub(super) hidden: Vec<(ViewId, bool)>,
    pub(super) closed: Vec<ViewId>,
    /// `answer` of files: the request and the paths.
    pub(super) answers: Vec<(RequestId, Vec<PathBuf>)>,
    /// What `picture` answers: each view's page from its creation on.
    pub(super) pictures: HashMap<ViewId, (NonZeroU32, (u32, u32), u64)>,
    /// What the next `drain` hands over.
    pub(super) events: Vec<EngineEvent>,
    /// `resolve` asks a question; else it returns 0, as one that cannot.
    pub(super) resolves: bool,
    /// What `resolve` was asked; the n-th is question n.
    pub(super) resolved: Vec<String>,
    /// `sample` takes one; else it returns 0, as one that cannot.
    pub(super) samples: bool,
    /// What `sample` was asked; the n-th is sample n.
    pub(super) sampled: Vec<String>,
    pub(super) forgotten: Vec<u32>,
    /// `save` and `copy_picture`: view and address.
    pub(super) saved: Vec<(ViewId, String)>,
    pub(super) copied: Vec<(ViewId, String)>,
    pub(super) copy_ids: Vec<u32>,
    /// `world` (`true`) and `world_off`, in order.
    pub(super) worlds: Vec<(ViewId, bool)>,
    /// `world_send`: the cookie script's texts.
    pub(super) words: Vec<String>,
    /// `world` (`Some(true)`) and `world_off` of the other scripts.
    pub(super) scripts: Vec<(ViewId, Feature, bool)>,
    /// `world_send` to the other scripts; `gone` refuses them.
    pub(super) sends: Vec<(Feature, String)>,
    /// `world_float`, in order; `gone` and `navigating` refuse it.
    pub(super) pressed: Vec<(ViewId, FrameId)>,
    pub(super) gone: bool,
    pub(super) navigating: bool,
    /// Why `capture` starts nothing.
    pub(super) no_capture: Option<CaptureError>,
    /// `fetch_pinned`: the addresses.
    pub(super) pinned: Vec<String>,
    /// `read_consent`: view and number.
    pub(super) consent_reads: Vec<(ViewId, u32)>,
    /// What `cookie_domains` answers.
    pub(super) domains: Option<Vec<(String, u32)>>,
    /// `clear_site`: the hosts.
    pub(super) cleared: Vec<Vec<String>>,
    /// `fetch_model`: the n-th is fetch n; and `stop_fetch`.
    pub(super) models: Vec<String>,
    pub(super) stopped: Vec<FetchId>,
    /// `hand_model`: the model and whether its files came.
    pub(super) handed: Vec<(&'static berilo_translate::Model, bool)>,
    /// Pages can be read: `page_blocks`, `page_put` and `page_restore`; `gone`
    /// refuses them.
    pub(super) reads: bool,
    pub(super) read: Vec<(ViewId, u32)>,
    pub(super) put: Vec<(ViewId, u32, String)>,
    pub(super) restored: Vec<(ViewId, u32)>,
    /// `translate`: the n-th is batch n; and `stop_translating`.
    pub(super) batches: Vec<berilo_translate::Batch>,
    pub(super) batches_stopped: Vec<BatchId>,
}

impl PageText for Fake {
    fn reads_pages(&self) -> bool {
        self.reads
    }
    fn page_blocks(&mut self, view: ViewId, _: FrameId, run: u32) -> bool {
        self.read.push((view, run));
        !self.gone
    }
    fn page_put(&mut self, view: ViewId, _: FrameId, _: u32, block: u32, text: &str) -> bool {
        self.put.push((view, block, text.to_owned()));
        !self.gone
    }
    fn page_restore(&mut self, view: ViewId, _: FrameId, run: u32) {
        self.restored.push((view, run));
    }
}

impl Engine for Fake {
    fn translate(&mut self, _: berilo_translate::Route, batch: berilo_translate::Batch) -> BatchId {
        self.batches.push(batch);
        BatchId(self.batches.len() as u32)
    }
    fn stop_translating(&mut self, batch: BatchId) {
        self.batches_stopped.push(batch);
    }
    fn data_session(&mut self, dir: &Path) -> Result<DataSession, EngineError> {
        Ok(DataSession::fake(dir.to_path_buf()))
    }
    fn create_view(
        &mut self,
        _: &DataSession,
        _: &str,
        _: ViewSize,
    ) -> Result<ViewId, EngineError> {
        self.next += 1;
        let view = ViewId(self.next);
        let texture = NonZeroU32::MIN.saturating_add(1000 + self.next as u32);
        self.pictures.insert(view, (texture, (1440, 852), 1));
        Ok(view)
    }
    fn close(&mut self, view: ViewId) {
        self.pictures.remove(&view);
        self.closed.push(view);
    }
    fn navigate(&mut self, _: ViewId, _: &str) {}
    fn take_popup(&mut self, opener: ViewId, _: &str) -> Option<ViewId> {
        self.popup.take_if(|(from, _)| *from == opener).map(|p| p.1)
    }
    fn back(&mut self, _: ViewId) {
        self.history.push(false);
    }
    fn forward(&mut self, _: ViewId) {
        self.history.push(true);
    }
    fn reload(&mut self, view: ViewId) {
        self.reloads.push(view);
    }
    fn stop(&mut self, _: ViewId) {}
    fn take_float(&mut self, opener: ViewId) -> Option<ViewId> {
        self.float.take_if(|(from, _)| *from == opener).map(|p| p.1)
    }
    fn close_unclaimed_popups(&mut self) {
        self.closed.extend(self.float.take().map(|p| p.1));
    }
    fn resize(&mut self, view: ViewId, size: ViewSize) {
        self.sized.push((view, (size.width, size.height)));
    }
    fn set_hidden(&mut self, view: ViewId, hidden: bool) {
        self.hidden.push((view, hidden));
    }
    fn capture(&mut self, _: ViewId) -> Result<(), CaptureError> {
        self.no_capture.map_or(Ok(()), Err)
    }
    fn cancel_capture(&mut self, view: ViewId) {
        self.cancelled.push(view);
    }
    fn send(&mut self, _: ViewId, event: InputEvent) {
        self.inputs.push(event);
    }
    fn cdp(&mut self, _: ViewId, _: CdpCall) -> u32 {
        0
    }
    fn resolve(&mut self, url: &str) -> u32 {
        self.resolved.push(url.to_owned());
        if self.resolves {
            self.resolved.len() as u32
        } else {
            0
        }
    }
    fn sample(&mut self, url: &str, _: Duration) -> u32 {
        self.sampled.push(url.to_owned());
        if self.samples {
            self.sampled.len() as u32
        } else {
            0
        }
    }
    fn hand_model(
        &mut self,
        model: &'static berilo_translate::Model,
        files: Option<berilo_engine::ModelFiles>,
    ) {
        self.handed.push((model, files.is_some()));
    }
    fn forget_sample(&mut self, id: u32) {
        self.forgotten.push(id);
    }
    fn answer(&mut self, id: RequestId, answer: Answer) {
        if let Answer::Files(paths) = answer {
            self.answers.push((id, paths));
        }
    }
    fn world(&mut self, view: ViewId, script: &Script) {
        match script.feature() {
            Feature::Cookies => self.worlds.push((view, true)),
            other => self.scripts.push((view, other, true)),
        }
    }
    fn world_off(&mut self, view: ViewId, feature: Feature) {
        match feature {
            Feature::Cookies => self.worlds.push((view, false)),
            other => self.scripts.push((view, other, false)),
        }
    }
    fn world_send(&mut self, _: ViewId, _: FrameId, feature: Feature, text: &str) -> bool {
        match feature {
            Feature::Cookies => self.words.push(text.to_owned()),
            other => self.sends.push((other, text.to_owned())),
        }
        !self.gone
    }
    fn world_send_anew(
        &mut self,
        view: ViewId,
        frame: FrameId,
        feature: Feature,
        text: &str,
    ) -> bool {
        self.world_send(view, frame, feature, text)
    }
    fn world_float(&mut self, view: ViewId, frame: FrameId) -> Pressed {
        self.pressed.push((view, frame));
        match (self.gone, self.navigating) {
            (true, _) => Pressed::Gone,
            (_, true) => Pressed::NotNow,
            _ => Pressed::Sent,
        }
    }
    fn read_consent(&mut self, view: ViewId, id: u32) {
        self.consent_reads.push((view, id));
    }
    fn cookie_domains(&mut self, _: &DataSession) -> Option<Vec<(String, u32)>> {
        self.domains.clone()
    }
    fn clear_site(&mut self, _: &DataSession, hosts: &[String], _: &[String]) -> bool {
        self.cleared.push(hosts.to_vec());
        true
    }
    fn save(&mut self, view: ViewId, url: &str) {
        self.saved.push((view, url.to_owned()));
    }
    fn copy_picture(&mut self, view: ViewId, url: &str, id: u32) {
        self.copy_ids.push(id);
        self.copied.push((view, url.to_owned()));
    }
    fn drain(&mut self) -> Vec<EngineEvent> {
        std::mem::take(&mut self.events)
    }
}

impl Host for Fake {
    fn attach_gl(&mut self, _: &GlHandle) {}
    fn picture(&self, view: ViewId, popup: bool) -> Option<(NonZeroU32, (u32, u32), u64)> {
        self.pictures.get(&view).copied().filter(|_| !popup)
    }
    fn schedule(&mut self, _: Instant, _: i64) {}
    fn pump(&mut self, _: Instant) -> bool {
        false
    }
    fn pump_deadline(&self) -> Option<Instant> {
        None
    }
    fn clear_cert_exceptions(&mut self) {}
    fn bridge_send(&mut self, view: ViewId, frame: Option<&str>, kind: &str, payload: &str) {
        let frame = frame.map(str::to_owned);
        self.sent
            .push((view, frame, kind.to_owned(), payload.to_owned()));
    }
    fn fetch(&mut self, _: &str, _: usize, _: Duration) -> FetchId {
        FetchId(0)
    }
    fn fetch_pinned(&mut self, url: &str, _: usize, _: Duration) -> FetchId {
        self.pinned.push(url.to_owned());
        FetchId(self.pinned.len() as u32)
    }
    fn fetch_model(&mut self, file: &berilo_translate::File) -> FetchId {
        self.models.push(file.url());
        FetchId(self.models.len() as u32)
    }
    fn stop_fetch(&mut self, id: FetchId) {
        self.stopped.push(id);
    }
    fn fetch_icon(&mut self, _: &str) -> FetchId {
        FetchId(0)
    }
    fn share_frame(&mut self, _: ViewId, _: &str, _: u32, _: u32, _: &[u8]) -> bool {
        false
    }
    fn share_ended(&mut self, _: ViewId) {}
    fn run_script(&mut self, _: ViewId, _: &str, _: &str, _: &str) {}
}

#[derive(Default)]
pub(super) struct Recorder;

impl Effects for Recorder {
    fn redraw(&mut self) {}
    fn quit(&mut self) {}
    fn set_title(&mut self, _: &str) {}
    fn activate(&mut self) {}
    fn copy(&mut self, _: String) -> bool {
        true
    }
    fn paste(&mut self) {}
    fn set_text_input(&mut self, _: bool) {}
    fn set_text_input_rect(&mut self, _: Rect) {}
    fn set_cursor(&mut self, _: CursorShape) {}
    fn open_popup(
        &mut self,
        _: Placement,
        _: (f32, f32),
        _: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        None
    }
    fn close_popup(&mut self, _: PopupId) {}
}

/// One window as the host keeps it: what it laid out and what it was asked.
pub(super) struct Win {
    pub(super) fx: Recorder,
    pub(super) asks: Asks,
    pub(super) tree: Tree,
    /// What `tree` was laid out from.
    pub(super) view: Option<View>,
}

impl Win {
    pub(super) fn new(window: Option<WindowId>) -> Self {
        Self {
            fx: Recorder,
            asks: Asks {
                window,
                ..Asks::default()
            },
            tree: Tree::new(true, &Theme::dark()),
            view: None,
        }
    }

    pub(super) fn cx(&mut self) -> AppCx<'_> {
        AppCx::new(&mut self.fx, &mut self.asks, &mut self.tree, None)
    }

    pub(super) fn frame(&self, browser: &Browser<Fake>) -> View {
        let theme = Theme::dark();
        let look = SurfaceLook {
            theme: &theme,
            size: SIZE,
            text_scale: 1.0,
            reduced_motion: true,
        };
        let now = Instant::now();
        let surface = ControlSurface::new();
        let lit = surface.build(&look, &self.tree, now, |cx| cx.lit);
        let window = self.asks.window;
        surface.build_lit(&look, true, 1.0, lit, now, window, |cx| {
            match browser.window_frame(window, cx) {
                Some(view) => view,
                None => unreachable!("no such window"),
            }
        })
    }

    /// A frame: the window as it is now, laid out.
    pub(super) fn draw(&mut self, browser: &Browser<Fake>) {
        let view = self.frame(browser);
        self.tree = laid_out(view.clone(), SIZE);
        self.view = Some(view);
    }

    /// What `key`'s box is filled and washed with, the pointer resting on it.
    pub(super) fn lift_under(
        &mut self,
        key: Key,
        (x, y): (f32, f32),
    ) -> (Option<Role>, Option<Role>) {
        let motion = celestina_wayland::InputEvent::PointerMotion { x, y };
        Interaction::new().pointer(&mut self.tree, &motion, Instant::now());
        assert!(self.tree.keys_at(x, y, Instant::now()).contains(&key));
        let Some(node) = self.tree.node_by_key(key) else {
            unreachable!("{key:?} is not drawn");
        };
        self.tree.box_roles(node)
    }

    pub(super) fn field(&self, id: celestina_ui::FieldId) -> &str {
        match self.tree.field(id) {
            Some(field) => field.text(),
            None => unreachable!("the field is not drawn"),
        }
    }

    pub(super) fn notes(&self) -> String {
        match self.tree.editor(NOTES) {
            Some(editor) => editor.text_lines().collect::<Vec<_>>().join("\n"),
            None => unreachable!("the notes are not drawn"),
        }
    }
}

fn space(id: u64) -> Space {
    let mut space = Space::new(SpaceId(id), "S");
    space.tabs.push(Tab::new(TabId(1), URL));
    space
}

pub(super) struct Bench {
    pub(super) browser: Browser<Fake>,
    pub(super) main: Win,
}

impl Bench {
    /// The main window on a login page, its vault open.
    pub(super) fn new() -> Self {
        let mut profile = Profile::new(ProfileId("personal".into()), "P");
        profile.spaces.push(space(1));
        Self::with(profile)
    }

    pub(super) fn with(profile: Profile) -> Self {
        let data = std::env::temp_dir().join(format!("berilo-window-{}", std::process::id()));
        let size = ViewSize {
            width: 1,
            height: 1,
            scale: 1.0,
        };
        let session = DataSession::fake(data.clone());
        let mut browser = Browser::new(
            Fake::default(),
            Lifecycle::new(session, size),
            profile,
            data,
        );
        browser.activate(TabId(1));
        browser.vault.status = Status::Open;
        Self {
            browser,
            main: Win::new(None),
        }
    }

    pub(super) fn say(&mut self, message: Message) {
        self.browser.message_here(message, &mut self.main.cx());
    }

    pub(super) fn answer(&mut self, job: ItemJob, answer: ItemAnswer) {
        self.say(Message::Vault(Done::Items(job, Ok(answer))));
    }

    pub(super) fn value(&mut self, field: Field, text: &str) {
        match ItemValue::new(Zeroizing::new(text.as_bytes().to_vec())) {
            Ok(value) => self.answer(ItemJob::Get(BANK.into(), field), ItemAnswer::Value(value)),
            Err(_) => unreachable!("a short value"),
        }
    }

    /// Opens the menu in `win`, with one login listed.
    pub(super) fn open_menu(&mut self, win: Option<&mut Win>) {
        let win = win.unwrap_or(&mut self.main);
        self.browser.enter(win.asks.window);
        self.browser.vault_click(VaultClick::Toggle, &mut win.cx());
        self.answer(ItemJob::Suite, ItemAnswer::Suite(true));
        let bank = Entry {
            id: BANK.into(),
            kind: ItemKind::Login,
            name: "Banco".into(),
            user: Some("toni".into()),
            uris: vec!["https://banco.example".into()],
            folder: None,
            favorite: false,
            deleted: None,
        };
        self.answer(ItemJob::List, ItemAnswer::List(vec![bank]));
    }

    pub(super) fn click(&mut self, click: MenuClick, win: Option<&mut Win>) {
        let win = win.unwrap_or(&mut self.main);
        self.browser.enter(win.asks.window);
        self.browser
            .vault_click(VaultClick::Menu(click), &mut win.cx());
    }

    pub(super) fn open_item(&mut self, win: &mut Option<Win>, fields: &[&str]) {
        self.click(MenuClick::Open(BANK.into()), win.as_mut());
        let meta = Meta {
            revision: "r1".into(),
            fields: fields.iter().map(|f| (*f).to_owned()).collect(),
            custom: Vec::new(),
            history: 0,
            edited: "2026-12-03T10:00:00Z".into(),
        };
        self.answer(ItemJob::Meta(BANK.into()), ItemAnswer::Meta(meta));
    }

    /// A second window with the menu open in it, and how often it was asked
    /// to draw.
    pub(super) fn second(&mut self) -> (Win, Rc<Cell<usize>>) {
        let profile = self.browser.profile().id.clone();
        self.browser
            .open_window_with(profile, vec![URL.to_owned()], &mut self.main.cx());
        let window = self.browser.live_window();
        let Some(id) = window else {
            unreachable!("no second window");
        };
        let woken = Rc::new(Cell::new(0));
        let count = Rc::clone(&woken);
        self.browser
            .wakers
            .insert(id, Box::new(move || count.set(count.get() + 1)));
        let mut win = Win::new(window);
        self.open_menu(Some(&mut win));
        assert_eq!(self.shown_in(window).screen, Screen::List);
        (win, woken)
    }

    /// The menu as `window` draws it.
    pub(super) fn shown_in(&self, window: Option<WindowId>) -> &MenuShown {
        let drawn = self.browser.drawn(window);
        match drawn.and_then(|d| d.ui.web.vault.shown()) {
            Some(shown) => shown,
            None => unreachable!("no menu there"),
        }
    }

    pub(super) fn password_in(&self, window: Option<WindowId>) -> Option<String> {
        match &self.shown_in(window).page {
            Page::Detail(detail) => detail
                .fields
                .iter()
                .find(|f| f.slot == Slot::Field(Field::Password))
                .and_then(|f| f.value.as_ref().map(|v| v.as_str().to_owned())),
            other => unreachable!("not a detail: {other:?}"),
        }
    }

    /// The page at `view` asks to share the screen and the person says yes.
    pub(super) fn share(&mut self, view: ViewId) {
        let now = Instant::now();
        let guard = &mut self.browser.guard;
        guard.loaded(Loaded::default(), now);
        let url = URL.to_owned();
        guard.on_event(&EngineEvent::Url { view, url }, now);
        guard.set_visible(&[view]);
        guard.input(view, now);
        let frame = FrameRef {
            id: "f".into(),
            url: URL.into(),
            main: true,
        };
        let message = BridgeMessage::DisplayMedia { audio: false };
        let ask = EngineEvent::Bridge {
            view,
            frame,
            message,
        };
        guard.on_event(&ask, now);
        match guard.sheet(view, now) {
            Some(sheet) => guard.choose(sheet.id, Choice::Allow, now),
            None => unreachable!("no question"),
        };
    }

    /// The person types: the toolkit edits the field, then says so.
    pub(super) fn type_field(&mut self, id: celestina_ui::FieldId, text: &str) {
        match self.main.tree.field_mut(id) {
            Some(field) => field.set_text(text),
            None => unreachable!("the field is not drawn"),
        }
        self.browser
            .window_event_here(UiEvent::FieldChanged(id), &mut self.main.cx());
    }
}
