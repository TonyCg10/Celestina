//! The vault menu in the window's own order: typing, the redraw of whichever window holds it, and the text a worker's answer puts in its fields. A fake engine, no compositor.

use std::{
    cell::Cell,
    num::NonZeroU32,
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

use berilo_core::{Profile, ProfileId, SidebarMode, Space, SpaceId, Tab, TabId};
use berilo_engine::{
    bridge::{BridgeMessage, FrameRef},
    Answer, CdpCall, DataSession, Engine, EngineError, EngineEvent, FetchId, InputEvent, RequestId,
    ViewId, ViewSize,
};
use berilo_vault_io::{
    control::Done,
    items::{Entry, Field, ItemAnswer, ItemJob, ItemKind, ItemValue, Meta},
    menu::{FormField, MenuClick, MenuShown, Page, Screen, Slot, Status},
};
use celestina_app::{
    controls::testing::laid_out, App, AppCx, ControlSurface, CursorShape, Rect, SurfaceLook,
    TickCx, UiEvent, View, WindowId,
};
use celestina_app_contract::{Asks, Effects};
use celestina_paint::Theme;
use celestina_ui::{Interaction, Tree};
use celestina_wayland::{egl::GlHandle, Placement, PopupId, PopupShell};
use zeroize::Zeroizing;

use celestina_wayland::InputEvent as Window;

const BTN_LEFT: u32 = 0x110;

use super::{Browser, Message};
use crate::{
    guard::Loaded,
    host::Host,
    prompts::Choice,
    screenshare::capture::Event,
    tabs::Lifecycle,
    ui::{
        safety::Panel,
        vault::{field_id, k_vault_key, VaultClick, NOTES, SEARCH},
    },
};

const SIZE: (f32, f32) = (1248.0, 768.0);
const BANK: &str = "0b5f7c4e-1a2b-4c3d-8e9f-001122334455";
const URL: &str = "https://banco.example/login";

#[derive(Default)]
struct Fake {
    next: u64,
}

impl Engine for Fake {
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
        Ok(ViewId(self.next))
    }
    fn close(&mut self, _: ViewId) {}
    fn navigate(&mut self, _: ViewId, _: &str) {}
    fn back(&mut self, _: ViewId) {}
    fn forward(&mut self, _: ViewId) {}
    fn reload(&mut self, _: ViewId) {}
    fn stop(&mut self, _: ViewId) {}
    fn resize(&mut self, _: ViewId, _: ViewSize) {}
    fn set_hidden(&mut self, _: ViewId, _: bool) {}
    fn send(&mut self, _: ViewId, _: InputEvent) {}
    fn cdp(&mut self, _: ViewId, _: CdpCall) -> u32 {
        0
    }
    fn answer(&mut self, _: RequestId, _: Answer) {}
    fn drain(&mut self) -> Vec<EngineEvent> {
        Vec::new()
    }
}

impl Host for Fake {
    fn attach_gl(&mut self, _: &GlHandle) {}
    fn picture(&self, _: ViewId, _: bool) -> Option<(NonZeroU32, (u32, u32), u64)> {
        None
    }
    fn schedule(&mut self, _: Instant, _: i64) {}
    fn pump(&mut self, _: Instant) -> bool {
        false
    }
    fn pump_deadline(&self) -> Option<Instant> {
        None
    }
    fn clear_cert_exceptions(&mut self) {}
    fn bridge_send(&mut self, _: ViewId, _: Option<&str>, _: &str, _: &str) {}
    fn fetch(&mut self, _: &str, _: usize, _: Duration) -> FetchId {
        FetchId(0)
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
struct Recorder;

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
struct Win {
    fx: Recorder,
    asks: Asks,
    tree: Tree,
}

impl Win {
    fn new(window: Option<WindowId>) -> Self {
        Self {
            fx: Recorder,
            asks: Asks {
                window,
                ..Asks::default()
            },
            tree: Tree::new(true, &Theme::dark()),
        }
    }

    fn cx(&mut self) -> AppCx<'_> {
        AppCx::new(&mut self.fx, &mut self.asks, &mut self.tree, None)
    }

    fn frame(&self, browser: &Browser<Fake>) -> View {
        let theme = Theme::dark();
        let look = SurfaceLook {
            theme: &theme,
            size: SIZE,
            text_scale: 1.0,
            reduced_motion: true,
        };
        ControlSurface::new().build(&look, &self.tree, Instant::now(), |cx| {
            match browser.window_frame(self.asks.window, cx) {
                Some(view) => view,
                None => unreachable!("no such window"),
            }
        })
    }

    /// A frame: the window as it is now, laid out.
    fn draw(&mut self, browser: &Browser<Fake>) {
        self.tree = laid_out(self.frame(browser), SIZE);
    }

    fn field(&self, id: celestina_ui::FieldId) -> &str {
        match self.tree.field(id) {
            Some(field) => field.text(),
            None => unreachable!("the field is not drawn"),
        }
    }

    fn notes(&self) -> String {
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

struct Bench {
    browser: Browser<Fake>,
    main: Win,
}

impl Bench {
    /// The main window on a login page, its vault open.
    fn new() -> Self {
        let mut profile = Profile::new(ProfileId("personal".into()), "P");
        profile.spaces.push(space(1));
        Self::with(profile)
    }

    fn with(profile: Profile) -> Self {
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

    fn say(&mut self, message: Message) {
        self.browser.message_here(message, &mut self.main.cx());
    }

    fn answer(&mut self, job: ItemJob, answer: ItemAnswer) {
        self.say(Message::Vault(Done::Items(job, Ok(answer))));
    }

    fn value(&mut self, field: Field, text: &str) {
        match ItemValue::new(Zeroizing::new(text.as_bytes().to_vec())) {
            Ok(value) => self.answer(ItemJob::Get(BANK.into(), field), ItemAnswer::Value(value)),
            Err(_) => unreachable!("a short value"),
        }
    }

    /// Opens the menu in `win`, with one login listed.
    fn open_menu(&mut self, win: Option<&mut Win>) {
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

    fn click(&mut self, click: MenuClick, win: Option<&mut Win>) {
        let win = win.unwrap_or(&mut self.main);
        self.browser.enter(win.asks.window);
        self.browser
            .vault_click(VaultClick::Menu(click), &mut win.cx());
    }

    fn open_item(&mut self, win: &mut Option<Win>, fields: &[&str]) {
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
    fn second(&mut self) -> (Win, Rc<Cell<usize>>) {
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
    fn shown_in(&self, window: Option<WindowId>) -> &MenuShown {
        let drawn = self.browser.drawn(window);
        match drawn.and_then(|d| d.ui.web.vault.shown()) {
            Some(shown) => shown,
            None => unreachable!("no menu there"),
        }
    }

    fn password_in(&self, window: Option<WindowId>) -> Option<String> {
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
    fn share(&mut self, view: ViewId) {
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
    fn type_field(&mut self, id: celestina_ui::FieldId, text: &str) {
        match self.main.tree.field_mut(id) {
            Some(field) => field.set_text(text),
            None => unreachable!("the field is not drawn"),
        }
        self.browser
            .window_event_here(UiEvent::FieldChanged(id), &mut self.main.cx());
    }
}

#[test]
fn typing_in_a_plain_field_reaches_the_model_and_stays() {
    let mut b = Bench::new();
    b.open_menu(None);
    b.main.draw(&b.browser);
    b.type_field(SEARCH, "g");
    assert_eq!(b.main.field(SEARCH), "g");
    match &b.shown_in(None).page {
        Page::List(list) => assert_eq!(list.search.as_str(), "g"),
        other => unreachable!("not the list: {other:?}"),
    }

    b.click(MenuClick::New, None);
    b.main.draw(&b.browser);
    let name = field_id(FormField::Field(Field::Name));
    b.type_field(name, "Banco");
    assert_eq!(b.main.field(name), "Banco");
    match b.main.tree.editor_mut(NOTES) {
        Some(editor) => editor.set_text("one\ntwo"),
        None => unreachable!("no notes"),
    }
    b.browser
        .window_event_here(UiEvent::EditorChanged(NOTES), &mut b.main.cx());
    assert_eq!(b.main.notes(), "one\ntwo");
    match &b.shown_in(None).page {
        Page::Form(form) => {
            let value = |field| {
                let found = form
                    .fields
                    .iter()
                    .find(|f| f.field == FormField::Field(field));
                found.map(|f| f.value.as_str())
            };
            assert_eq!(value(Field::Name), Some("Banco"));
            assert_eq!(value(Field::Notes), Some("one\ntwo"));
        }
        other => unreachable!("not the form: {other:?}"),
    }
}

/// The menu's window draws again whichever window was handled last.
#[test]
fn a_lock_and_a_timer_redraw_the_window_that_holds_the_menu() {
    let mut b = Bench::new();
    let (win, woken) = b.second();
    let window = win.asks.window;
    let mut win = Some(win);
    b.open_item(&mut win, &["name", "username", "password"]);
    b.click(
        MenuClick::Reveal(Slot::Field(Field::Password)),
        win.as_mut(),
    );
    woken.set(0);
    b.value(Field::Password, "s3cr3t");
    assert_eq!(b.password_in(window).as_deref(), Some("s3cr3t"));
    assert!(woken.get() > 0, "a worker's answer");

    // The person works in the main window when the value's time is up.
    b.browser.enter(None);
    b.browser.vault.set_sharing(true);
    woken.set(0);
    b.say(Message::Wake);
    assert_eq!(b.password_in(window), None);
    assert!(woken.get() > 0, "a timer");
    assert_eq!(b.browser.live_window(), None, "the handled window stays");

    woken.set(0);
    b.say(Message::Vault(Done::Locked(true)));
    assert_eq!(b.shown_in(window).screen, Screen::Locked);
    assert!(woken.get() > 0, "a lock");
}

/// A share that starts in one window hides what the menu shows in another.
#[test]
fn a_share_hides_a_shown_value_in_every_window() {
    let mut b = Bench::new();
    let (win, woken) = b.second();
    let window = win.asks.window;
    let mut win = Some(win);
    b.open_item(&mut win, &["name", "username", "password"]);
    b.click(
        MenuClick::Reveal(Slot::Field(Field::Password)),
        win.as_mut(),
    );
    b.value(Field::Password, "s3cr3t");
    b.browser.enter(None);
    let view = b.browser.active_view().unwrap_or(ViewId(0));
    b.share(view);
    woken.set(0);
    b.say(Message::Share(view, Event::Started(true)));
    assert!(b.browser.screen_is_shared());
    assert_eq!(b.password_in(window), None);
    assert!(woken.get() > 0);
}

/// Notes being edited leave the editor for a share and come back after it.
#[test]
fn a_share_empties_the_notes_editor_and_not_the_edit() {
    let mut b = Bench::new();
    b.open_menu(None);
    b.click(MenuClick::New, None);
    b.main.draw(&b.browser);
    let notes = FormField::Field(Field::Notes);
    b.click(MenuClick::Input(notes, "door 4821".into()), None);
    assert_eq!(b.main.notes(), "door 4821");
    let view = b.browser.active_view().unwrap_or(ViewId(0));
    b.share(view);
    b.say(Message::Share(view, Event::Started(true)));
    assert_eq!(b.main.notes(), "", "wiped before the next frame");
    b.browser
        .window_event_here(UiEvent::EditorChanged(NOTES), &mut b.main.cx());
    b.main.draw(&b.browser);
    assert!(b.main.tree.editor(NOTES).is_none());
    b.say(Message::Share(view, Event::Ended));
    b.main.draw(&b.browser);
    b.say(Message::Wake);
    assert_eq!(b.main.notes(), "door 4821");
}

/// Without an answer from the vault, the window asks for itself when the
/// agent's own lock is due.
#[test]
fn a_wake_is_armed_for_the_agents_own_lock() {
    let mut b = Bench::new();
    b.open_menu(None);
    let due = b.browser.vault.idle_deadline();
    assert!(due.is_some());
    assert_eq!(b.browser.vault_idle, due);
    b.say(Message::Wake);
    assert_eq!(b.browser.vault_idle, due, "one at a time");
    b.click(MenuClick::Lock, None);
    assert_eq!(b.shown_in(None).screen, Screen::Locked);
    assert_eq!(b.browser.vault.idle_deadline(), None);
}

/// A share is also noticed by the frame itself.
#[test]
fn the_first_frame_of_a_share_shows_no_value() {
    let mut b = Bench::new();
    b.open_menu(None);
    b.open_item(&mut None, &["name", "username", "password"]);
    b.click(MenuClick::Reveal(Slot::Field(Field::Password)), None);
    b.value(Field::Password, "s3cr3t");
    assert_eq!(b.password_in(None).as_deref(), Some("s3cr3t"));
    let view = b.browser.active_view().unwrap_or(ViewId(0));
    b.share(view);
    b.browser.guard.share_started(view, true);
    let mut cx = TickCx::new(Instant::now(), true, &mut b.main.tree, None);
    App::tick(&mut b.browser, &mut cx);
    assert!(cx.wants_redraw());
    assert_eq!(b.password_in(None), None);
}

/// A second window's fields are not reachable from a message: its next frame
/// fills them.
#[test]
fn a_loaded_value_reaches_the_fields_of_a_second_window() {
    let mut b = Bench::new();
    let (win, _) = b.second();
    let mut win = Some(win);
    b.open_item(&mut win, &["name", "username", "notes"]);
    b.click(MenuClick::Edit, win.as_mut());
    b.value(Field::Notes, "one\ntwo");
    let Some(mut win) = win else { return };
    win.draw(&b.browser);
    b.browser.enter(None);
    let view = win.frame(&b.browser);
    let mut cx =
        TickCx::new(Instant::now(), true, &mut win.tree, Some(&view)).in_window(win.asks.window);
    App::tick(&mut b.browser, &mut cx);
    assert_eq!(win.field(field_id(FormField::Field(Field::Name))), "Banco");
    assert_eq!(win.notes(), "one\ntwo");
}

/// The key is pressed with the pointer, as a person does, on a page with no
/// login form, on a blank tab and on the settings, in both frames that draw it.
#[test]
fn the_key_opens_the_menu_wherever_the_window_is() {
    for mode in [SidebarMode::Full, SidebarMode::Rail] {
        for case in ["page", "blank", "settings"] {
            let mut bench = if case == "blank" {
                let mut profile = Profile::new(ProfileId("personal".into()), "P");
                let mut blank = Space::new(SpaceId(1), "S");
                blank.tabs.push(Tab::new(TabId(1), ""));
                profile.spaces.push(blank);
                Bench::with(profile)
            } else {
                Bench::new()
            };
            bench.browser.ui.set_mode(mode);
            bench.browser.ui.settings.open = case == "settings";
            bench.main.draw(&bench.browser);
            let tree = &mut bench.main.tree;
            let Some(node) = tree.node_by_key(k_vault_key()) else {
                unreachable!("{mode:?} {case}: no key");
            };
            let rect = tree.rect(node);
            let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            let mut pointer = Interaction::new();
            let events: Vec<UiEvent> = [
                Window::PointerMotion { x, y },
                Window::PointerPress {
                    x,
                    y,
                    button: BTN_LEFT,
                    serial: 1,
                },
                Window::PointerRelease {
                    x,
                    y,
                    button: BTN_LEFT,
                    serial: 2,
                },
            ]
            .iter()
            .flat_map(|input| pointer.pointer(tree, input, Instant::now()))
            .collect();
            for event in events {
                bench.browser.window_event_here(event, &mut bench.main.cx());
            }
            assert_eq!(
                bench.browser.ui.panel(),
                Some(Panel::Vault),
                "{mode:?} {case}"
            );
        }
    }
}
