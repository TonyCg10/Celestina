//! The vault list under a field in the window's own order: the report, the frame that draws the card, and the clicks and keys as the toolkit hands them over.

use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use berilo_core::SidebarMode;
use berilo_engine::{
    bridge::{BridgeMessage, FieldKind, FieldRect, FormKind, FrameRef},
    EngineEvent, InputEvent, ViewId,
};
use berilo_vault_io::{
    control::{Done, Job},
    focus::{CodeRead, FocusAnswer, FocusAsk, FocusPage, Found},
    items::{Entry, ItemAnswer, ItemJob, ItemKind},
    menu::{MenuClick, Status},
    rbw::Item,
    secret::Secret,
};
use celestina_app::{App, AreaInput, Key, Modifiers, PointerPhase, TickCx, WindowId};
use celestina_ui::Interaction;
use celestina_wayland::InputEvent as Window;

use super::{bench::*, page_key, Message};
use crate::{
    guard::Loaded,
    prompts::ARM_AFTER,
    ui::{address, safety::Panel},
    web::focus_list::k_card,
};

const OTHER: &str = "0b5f7c4e-1a2b-4c3d-8e9f-001122334466";
const MODES: [SidebarMode; 2] = [SidebarMode::Full, SidebarMode::Rail];
const UP: u32 = 0xff52;
const DOWN: u32 = 0xff54;
const ENTER: u32 = 0xff0d;
const ESCAPE: u32 = 0xff1b;

fn row(at: u64) -> Key {
    Key::indexed("focus-list-row", at)
}

fn search() -> Key {
    Key::named("focus-list-search")
}

fn unlock() -> Key {
    Key::named("focus-list-unlock")
}

fn secret(text: &str) -> Secret {
    let mut secret = Secret::new();
    assert!(secret.push(text.as_bytes()));
    secret
}

fn frame_ref() -> FrameRef {
    FrameRef {
        id: "f".into(),
        url: URL.into(),
        main: true,
    }
}

fn items() -> Vec<Item> {
    [(BANK, "Banco", "toni"), (OTHER, "Caja", "ana")]
        .into_iter()
        .map(|(id, name, user)| Item {
            id: id.into(),
            name: name.into(),
            user: user.into(),
            uris: vec!["https://banco.example".into()],
        })
        .collect()
}

/// A bench on a login page, and what its vault was asked to do.
pub(super) struct Desk {
    pub(super) b: Bench,
    /// The second window, when the test has one.
    other: Option<Win>,
    pub(super) jobs: mpsc::Receiver<Job>,
    /// The pointer of the window worked in.
    pointer: Interaction,
}

impl Desk {
    pub(super) fn new(mode: SidebarMode) -> Self {
        let mut b = Bench::new();
        b.browser.ui.set_mode(mode);
        let (send, jobs) = mpsc::channel();
        b.browser.vault_jobs = Some(send);
        // The question a first fill asks, which is off unless set.
        let asks = berilo_settings::Settings {
            vault_confirm: berilo_settings::VaultConfirm::First,
            ..berilo_settings::Settings::default()
        };
        b.browser.vault.set_rules((&asks).into(), "x");
        b.browser.guard.loaded(Loaded::default(), Instant::now());
        let mut desk = Self {
            b,
            other: None,
            jobs,
            pointer: Interaction::new(),
        };
        desk.arrives(None);
        desk.frames(None);
        desk
    }

    pub(super) fn with_other(mode: SidebarMode) -> (Self, Option<WindowId>) {
        let mut desk = Self::new(mode);
        let profile = desk.b.browser.profile().id.clone();
        let urls = vec![URL.to_owned()];
        desk.b
            .browser
            .open_window_with(profile, urls, &mut desk.b.main.cx());
        let window = desk.b.browser.live_window();
        assert!(window.is_some());
        desk.other = Some(Win::new(window));
        desk.arrives(window);
        desk.frames(window);
        (desk, window)
    }

    pub(super) fn view(&mut self, window: Option<WindowId>) -> ViewId {
        assert!(self.b.browser.enter(window));
        match self.b.browser.active_view() {
            Some(view) => view,
            None => unreachable!("no page"),
        }
    }

    /// Hands `f` the browser and the window worked in.
    pub(super) fn on<R>(
        &mut self,
        window: Option<WindowId>,
        f: impl FnOnce(&mut super::Browser<Fake>, &mut Win, &mut Interaction) -> R,
    ) -> R {
        let win = match &mut self.other {
            Some(other) if window.is_some() => other,
            _ => &mut self.b.main,
        };
        f(&mut self.b.browser, win, &mut self.pointer)
    }

    fn events(&mut self, window: Option<WindowId>, events: Vec<EngineEvent>) {
        self.b.browser.enter(window);
        self.on(window, |browser, win, _| {
            browser.pump_window(events, Instant::now(), &mut win.cx());
        });
    }

    /// The page's document commits.
    fn arrives(&mut self, window: Option<WindowId>) {
        let view = self.view(window);
        let url = URL.to_owned();
        let commit = EngineEvent::CertState { view, error: false };
        self.events(window, vec![commit, EngineEvent::Url { view, url }]);
    }

    /// Frames until the card is where it stays: tick, view, layout. The
    /// window's page keeps the keys.
    pub(super) fn frames(&mut self, window: Option<WindowId>) {
        for _ in 0..4 {
            self.on(window, |browser, win, pointer| {
                let mut cx = TickCx::new(Instant::now(), true, &mut win.tree, win.view.as_ref())
                    .in_window(window);
                App::tick(browser, &mut cx);
                win.draw(browser);
                assert!(pointer.focus_key(&mut win.tree, page_key()));
            });
        }
    }

    /// The card has been on show for the half second.
    fn arm(&mut self) {
        self.b
            .browser
            .vault
            .focus_moved(Instant::now() - ARM_AFTER - Duration::from_millis(1));
    }

    pub(super) fn bridge(&mut self, window: Option<WindowId>, message: BridgeMessage) {
        let event = EngineEvent::Bridge {
            view: self.view(window),
            frame: frame_ref(),
            message,
        };
        self.events(window, vec![event]);
    }

    /// The person presses on a field and the page reports it.
    pub(super) fn focus_field(&mut self, window: Option<WindowId>, kind: FieldKind) {
        self.press_at(window, self.page_point(window));
        let Some(rect) = FieldRect::clamped(0.4, 0.3, 0.2, 0.05) else {
            unreachable!("a sane rectangle");
        };
        let sure = true;
        self.bridge(window, BridgeMessage::Field { kind, sure, rect });
    }

    pub(super) fn read(&mut self, items: Vec<Item>) -> u32 {
        let token = match self.jobs.try_iter().last() {
            Some(Job::Focus {
                token,
                ask: FocusAsk::List,
            }) => token,
            other => unreachable!("no read of the list: {other:?}"),
        };
        let result = Ok(FocusAnswer::List(Found::new(items)));
        self.b.say(Message::Vault(Done::Focus { token, result }));
        token
    }

    /// The list with its two accounts on show, not armed yet.
    fn listed(&mut self, window: Option<WindowId>) {
        self.focus_field(window, FieldKind::Login);
        self.read(items());
        self.frames(window);
        assert!(self.drawn(window, k_card()));
    }

    pub(super) fn drawn(&mut self, window: Option<WindowId>, key: Key) -> bool {
        self.on(window, |_, win, _| win.tree.node_by_key(key).is_some())
    }

    fn open(&self) -> bool {
        self.b.browser.vault.focus.is_some()
    }

    fn page(&self) -> Option<FocusPage> {
        let list = self.b.browser.vault.focus.as_ref();
        list.map(|list| list.shown(Instant::now()).page)
    }

    fn sent(&self) -> &[(ViewId, Option<String>, String, String)] {
        &self.b.browser.engine.sent
    }

    /// The presses and keys the page got since the last call.
    pub(super) fn page_got(&mut self) -> Vec<InputEvent> {
        std::mem::take(&mut self.b.browser.engine.inputs)
            .into_iter()
            .filter(|event| {
                matches!(
                    event,
                    InputEvent::Key { .. }
                        | InputEvent::PointerButton { .. }
                        | InputEvent::Focus(..)
                )
            })
            .collect()
    }

    pub(super) fn page_point(&self, window: Option<WindowId>) -> (f32, f32) {
        let win = self.other.as_ref().filter(|_| window.is_some());
        let tree = &win.unwrap_or(&self.b.main).tree;
        let Some(page) = tree.node_by_key(page_key()) else {
            unreachable!("no page area");
        };
        let rect = tree.rect(page);
        (rect.x + 20.0, rect.y + rect.h - 20.0)
    }

    /// A press and its release at a point, as the host routes them: a raw
    /// area first, else the press outside and the window's own nodes.
    pub(super) fn press_at(&mut self, window: Option<WindowId>, (x, y): (f32, f32)) {
        self.on(window, |browser, win, pointer| {
            let now = Instant::now();
            if let Some(key) = win.tree.raw_area_at(x, y, now) {
                pointer.focus_key(&mut win.tree, key);
                let motion = AreaInput::Pointer {
                    phase: PointerPhase::Motion,
                    x,
                    y,
                };
                App::area_input(browser, key, motion, &mut win.cx());
                for pressed in [true, false] {
                    let button = AreaInput::Button {
                        button: BTN_LEFT,
                        pressed,
                        x,
                        y,
                    };
                    App::area_input(browser, key, button, &mut win.cx());
                }
                return;
            }
            let under = win.tree.keys_at(x, y, now);
            for key in App::dismissable(browser) {
                let Some(node) = win.tree.node_by_key(key) else {
                    continue;
                };
                if !win.tree.rect(node).contains(x, y) {
                    App::pressed_outside(browser, key, &under, &mut win.cx());
                }
            }
            let button = BTN_LEFT;
            for input in [
                Window::PointerMotion { x, y },
                Window::PointerPress {
                    x,
                    y,
                    button,
                    serial: 1,
                },
                Window::PointerRelease {
                    x,
                    y,
                    button,
                    serial: 2,
                },
            ] {
                for event in pointer.pointer(&mut win.tree, &input, now) {
                    match window {
                        Some(id) => App::window_event(browser, id, event, &mut win.cx()),
                        None => App::event(browser, event, &mut win.cx()),
                    }
                }
            }
        });
    }

    pub(super) fn page_has_keys(&mut self) -> bool {
        self.b.main.cx().focused() == Some(page_key())
    }

    pub(super) fn click(&mut self, window: Option<WindowId>, key: Key) {
        let at = self.on(window, |_, win, _| {
            let Some(node) = win.tree.node_by_key(key) else {
                unreachable!("{key:?} is not drawn");
            };
            let rect = win.tree.rect(node);
            (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
        });
        self.press_at(window, at);
    }

    /// One press of a key, or a repeat of it, as the host hands them over: a
    /// press to `grab_key` and then to the page's area, a repeat to the area
    /// alone. `true` when the page did not get it.
    fn key_down(&mut self, window: Option<WindowId>, keysym: u32, repeat: bool) -> bool {
        self.on(window, |browser, win, _| {
            let held = Modifiers::default();
            if !repeat && App::grab_key(browser, keysym, held, &mut win.cx()) {
                return true;
            }
            let before = browser.engine.inputs.len();
            let key = area_key(keysym, true, repeat);
            App::area_input(browser, page_key(), key, &mut win.cx());
            browser.engine.inputs.len() == before
        })
    }

    fn key_up(&mut self, window: Option<WindowId>, keysym: u32) {
        self.on(window, |browser, win, _| {
            let key = area_key(keysym, false, false);
            App::area_input(browser, page_key(), key, &mut win.cx());
        });
    }

    fn key(&mut self, window: Option<WindowId>, keysym: u32) -> bool {
        let taken = self.key_down(window, keysym, false);
        self.key_up(window, keysym);
        taken
    }

    /// The worker reads the password it was asked for, if it was.
    fn read_password(&mut self) -> bool {
        let asked = self.jobs.try_iter().find_map(|job| match job {
            Job::Password {
                view,
                item,
                target,
                list,
            } => Some((view, item, target, list)),
            _ => None,
        });
        let Some((view, item, target, list)) = asked else {
            return false;
        };
        self.b.say(Message::Vault(Done::Password {
            view,
            item,
            target,
            list,
            result: Ok(secret("s3cr3t")),
        }));
        true
    }
}

fn area_key(keysym: u32, pressed: bool, repeat: bool) -> AreaInput {
    AreaInput::Key {
        keysym,
        code: 36,
        text: None,
        mods: Modifiers::default(),
        pressed,
        repeat,
    }
}

#[test]
fn the_finder_closes_the_list() {
    for mode in MODES {
        let mut d = Desk::new(mode);
        d.listed(None);
        let finder = crate::prefs_ui::Shortcut::Finder.id();
        d.on(None, |browser, win, _| {
            App::shortcut(browser, finder, &mut win.cx());
            win.draw(browser);
        });
        assert!(d.b.main.tree.node_by_key(k_card()).is_none(), "{mode:?}");
        assert!(d.b.browser.vault.focus.is_none(), "{mode:?}");
    }
}

#[test]
fn click_on_a_row_fills_once_after_arming() {
    for mode in MODES {
        let mut d = Desk::new(mode);
        d.listed(None);
        d.page_got();
        d.arm();
        d.click(None, row(0));
        // So the host sends the page no blur, which would close the list.
        assert!(d.page_has_keys(), "{mode:?}");
        // The first fill at a site is one more click on its own line.
        assert!(matches!(d.page(), Some(FocusPage::Confirm(_))), "{mode:?}");
        assert!(!d.read_password());
        d.frames(None);
        d.click(None, row(0));
        assert!(!d.read_password(), "the line is not armed");
        d.arm();
        d.click(None, row(0));
        d.click(None, row(0));
        assert!(d.sent().is_empty(), "nothing before the password");
        let view = d.view(None);
        d.b.browser.guard.input(view, Instant::now());
        assert!(d.read_password());
        assert!(!d.read_password(), "asked once");
        match d.sent() {
            [(to, frame, kind, payload)] => {
                assert_eq!((*to, frame.as_deref()), (view, Some("f")));
                assert_eq!(kind, "fill");
                assert!(payload.contains("s3cr3t") && payload.contains("toni"));
            }
            other => unreachable!("{} messages", other.len()),
        }
        assert!(!d.open());
        // The clicks on the card took neither input nor focus to the page.
        assert_eq!(d.page_got(), []);
    }
}

#[test]
fn a_click_before_arming_reaches_nobody() {
    for mode in MODES {
        let mut d = Desk::new(mode);
        d.listed(None);
        d.page_got();
        d.click(None, row(0));
        assert!(matches!(d.page(), Some(FocusPage::Accounts(_))));
        assert!(!d.read_password());
        assert_eq!(d.page_got(), [], "{mode:?}");
        assert!(d.sent().is_empty());
    }
}

/// The half second counts from the frame that shows the card, not from the
/// vault's answer.
#[test]
fn the_first_frame_of_the_card_arms_it() {
    let mut d = Desk::new(SidebarMode::Full);
    d.focus_field(None, FieldKind::Login);
    d.read(items());
    d.arm();
    d.frames(None);
    d.click(None, row(0));
    assert!(matches!(d.page(), Some(FocusPage::Accounts(_))));
    d.arm();
    d.frames(None);
    d.click(None, row(0));
    assert!(matches!(d.page(), Some(FocusPage::Confirm(_))));
}

#[test]
fn arrow_enter_fills_and_the_page_never_sees_them() {
    for mode in MODES {
        let mut d = Desk::new(mode);
        d.listed(None);
        d.page_got();
        d.arm();
        assert!(d.key(None, DOWN));
        assert!(d.key(None, DOWN));
        assert!(d.key(None, UP));
        assert!(d.key(None, ENTER));
        assert!(matches!(d.page(), Some(FocusPage::Confirm(_))));
        d.frames(None);
        d.arm();
        assert!(d.key(None, ENTER));
        assert!(d.read_password());
        assert_eq!(d.sent().len(), 1);
        assert_eq!(d.page_got(), [], "{mode:?}");
    }
}

/// Held on, Enter neither accepts the first-fill line nor submits the form.
#[test]
fn a_held_enter_confirms_nothing_and_never_reaches_the_page() {
    let mut d = Desk::new(SidebarMode::Full);
    d.listed(None);
    d.page_got();
    d.arm();
    d.key(None, DOWN);
    assert!(d.key_down(None, ENTER, false));
    d.frames(None);
    d.arm();
    for _ in 0..3 {
        assert!(d.key_down(None, ENTER, true));
    }
    assert!(matches!(d.page(), Some(FocusPage::Confirm(_))));
    assert!(!d.read_password());
    d.b.browser.vault.close_focus();
    assert!(d.key_down(None, ENTER, true), "the list is gone");
    d.key_up(None, ENTER);
    assert_eq!(d.page_got(), []);
    assert!(!d.key(None, ENTER), "a new press is the page's");
}

/// The host brings repeats to the page's area alone: a held arrow walks the
/// list there, and goes nowhere once the list is gone.
#[test]
fn held_arrows_move_the_selection_and_never_reach_the_page() {
    let mut d = Desk::new(SidebarMode::Full);
    d.listed(None);
    d.page_got();
    let selected = |d: &Desk| {
        let list = d.b.browser.vault.focus.as_ref();
        list.and_then(|list| list.shown(Instant::now()).selected)
    };
    assert!(d.key_down(None, DOWN, false));
    assert!(d.key_down(None, DOWN, true));
    assert_eq!(selected(&d), Some(1));
    d.b.browser.vault.close_focus();
    assert!(d.key_down(None, DOWN, true), "the list is gone");
    d.key_up(None, DOWN);
    assert_eq!(d.page_got(), []);
}

/// A key held since before the list came up is the page's to its end.
#[test]
fn a_key_held_from_before_the_list_stays_the_pages() {
    let mut d = Desk::new(SidebarMode::Full);
    d.listed(None);
    d.page_got();
    assert!(!d.key_down(None, DOWN, true));
    assert!(d.open());
    assert!(!d.key_down(None, u32::from(b'a'), true));
    assert!(!d.open(), "it types");
    d.key_up(None, DOWN);
    assert_eq!(d.page_got().len(), 3);
}

/// The window may miss a release: the next press is a new one all the same.
#[test]
fn a_lost_release_does_not_eat_the_next_press() {
    let mut d = Desk::new(SidebarMode::Full);
    d.listed(None);
    d.page_got();
    assert!(d.key_down(None, ESCAPE, false));
    assert!(!d.key(None, ESCAPE));
    assert_eq!(d.page_got().len(), 2, "press and release");
}

#[test]
fn enter_without_an_arrow_reaches_the_page() {
    for mode in MODES {
        let mut d = Desk::new(mode);
        d.listed(None);
        d.page_got();
        d.arm();
        assert!(!d.key(None, ENTER));
        assert_eq!(d.page_got().len(), 2, "press and release, {mode:?}");
        assert!(!d.read_password());
    }
}

#[test]
fn escape_closes_and_a_second_escape_reaches_the_page() {
    for mode in MODES {
        let mut d = Desk::new(mode);
        d.listed(None);
        d.page_got();
        assert!(d.key_down(None, ESCAPE, false));
        assert!(!d.open());
        assert!(d.key_down(None, ESCAPE, true), "still held");
        d.key_up(None, ESCAPE);
        assert_eq!(d.page_got(), []);
        assert!(!d.key(None, ESCAPE));
        assert_eq!(d.page_got().len(), 2, "{mode:?}");
        d.frames(None);
        assert!(!d.drawn(None, k_card()));
    }
}

#[test]
fn a_typed_letter_closes_and_reaches_the_page() {
    let mut d = Desk::new(SidebarMode::Full);
    d.listed(None);
    d.page_got();
    // Shift alone, Tab and Left are not typing.
    for key in [0xffe1, 0xff09, 0xff51] {
        assert!(!d.key(None, key));
        assert!(d.open(), "{key:x}");
    }
    d.page_got();
    assert!(!d.key(None, u32::from(b'a')));
    assert!(!d.open());
    assert_eq!(d.page_got().len(), 2);
}

#[test]
fn a_page_press_closes_and_reaches_the_page() {
    for mode in MODES {
        let mut d = Desk::new(mode);
        d.listed(None);
        d.page_got();
        d.press_at(None, d.page_point(None));
        assert!(!d.open());
        assert_eq!(d.page_got().len(), 2, "{mode:?}");
        d.listed(None);
        d.on(None, |browser, win, _| {
            let wheel = AreaInput::Wheel {
                dx: 0.0,
                dy: 10.0,
                notches: 1.0,
                x: 5.0,
                y: 5.0,
            };
            App::area_input(browser, page_key(), wheel, &mut win.cx());
        });
        assert!(!d.open(), "the wheel");
    }
}

#[test]
fn a_press_on_the_rest_of_the_window_closes() {
    let mut d = Desk::new(SidebarMode::Full);
    d.listed(None);
    d.click(None, address::k_address());
    assert!(!d.open());
}

#[test]
fn a_tab_switch_closes() {
    for mode in MODES {
        let mut d = Desk::new(mode);
        d.listed(None);
        d.on(None, |browser, win, _| {
            let effects = browser.ui.open_new_tab(&mut browser.profile);
            browser.apply(effects, &mut win.cx());
        });
        assert!(!d.open(), "{mode:?}");
    }
}

#[test]
fn a_commit_a_resize_a_zoom_and_the_setting_close() {
    let mut d = Desk::new(SidebarMode::Full);
    d.listed(None);
    d.arrives(None);
    assert!(!d.open(), "a new document");

    d.listed(None);
    d.b.browser.ui.set_mode(SidebarMode::Rail);
    d.frames(None);
    assert!(!d.open(), "the page area got wider");

    d.listed(None);
    d.b.browser.zoom_page(super::Step::In);
    assert!(!d.open(), "zoom");

    d.listed(None);
    let mut values = d.b.browser.settings.clone();
    values.vault_on_focus = false;
    d.b.browser.apply_settings(values, false);
    assert!(!d.open(), "the setting");
    d.focus_field(None, FieldKind::Login);
    assert!(!d.open(), "off, nothing opens");
}

#[test]
fn a_field_that_goes_away_closes_its_own_list_only() {
    let mut d = Desk::new(SidebarMode::Full);
    d.listed(None);
    let view = d.view(None);
    let frame = FrameRef {
        id: "other".into(),
        ..frame_ref()
    };
    let message = BridgeMessage::FieldGone;
    let event = EngineEvent::Bridge {
        view,
        frame,
        message,
    };
    d.events(None, vec![event]);
    assert!(d.open(), "another frame's");
    d.bridge(None, BridgeMessage::FieldGone);
    assert!(!d.open());
}

#[test]
fn the_other_window_keeps_its_keys() {
    for mode in MODES {
        let (mut d, second) = Desk::with_other(mode);
        d.listed(second);
        d.page_got();
        d.frames(None);
        assert!(!d.drawn(None, k_card()), "the list is the second window's");
        assert!(!d.key(None, DOWN));
        assert!(!d.key(None, ENTER));
        assert_eq!(d.page_got().len(), 4, "{mode:?}");
        d.press_at(None, d.page_point(None));
        assert!(d.open(), "a press in the other window's page");
        assert!(d.key(second, DOWN));
        // The list of a window that loses the keyboard closes.
        d.on(None, |browser, win, _| {
            App::window_activated(browser, None, false, &mut win.cx());
        });
        assert!(d.open(), "the other window's keyboard");
        d.on(second, |browser, win, _| {
            App::window_activated(browser, second, false, &mut win.cx());
        });
        assert!(!d.open());
        d.focus_field(second, FieldKind::Login);
        assert!(!d.open(), "no list in a window without the keyboard");
    }
}

#[test]
fn the_share_of_one_window_hides_the_list_of_the_other() {
    let (mut d, second) = Desk::with_other(SidebarMode::Full);
    let shared = d.view(None);
    d.b.share(shared);
    d.b.browser.guard.share_started(shared, true);
    d.focus_field(second, FieldKind::Login);
    assert_eq!(d.page(), Some(FocusPage::Sharing));
    assert!(d.jobs.try_iter().next().is_none(), "nothing is read");
}

#[test]
fn search_opens_the_menu() {
    for mode in MODES {
        let mut d = Desk::new(mode);
        d.listed(None);
        d.arm();
        d.click(None, search());
        assert!(!d.open());
        assert!(d.b.browser.vault.is_open());
        assert_eq!(d.b.browser.ui.panel(), Some(Panel::Vault), "{mode:?}");
    }
}

/// The pinentry's dialog takes the keyboard: neither the window that loses
/// it nor the page's blur closes the list that waits for it.
#[test]
fn locked_row_unlocks_and_lists() {
    for mode in MODES {
        let mut d = Desk::new(mode);
        d.b.browser.vault.status = Status::Locked;
        d.focus_field(None, FieldKind::Login);
        d.frames(None);
        assert!(d.drawn(None, unlock()), "{mode:?}");
        while d.jobs.try_recv().is_ok() {}
        d.arm();
        d.click(None, unlock());
        assert!(d.jobs.try_iter().any(|job| job == Job::Unlock));
        d.on(None, |browser, win, _| {
            App::window_activated(browser, None, false, &mut win.cx());
        });
        d.bridge(None, BridgeMessage::FieldGone);
        d.frames(None);
        assert!(d.open(), "it waits for the pinentry");
        d.on(None, |browser, win, _| {
            App::window_activated(browser, None, true, &mut win.cx());
        });
        d.b.say(Message::Vault(Done::Unlocked(Ok(true))));
        d.read(items());
        d.frames(None);
        assert!(d.drawn(None, row(1)));
        assert!(d.sent().is_empty(), "unlocking fills nothing");
    }
}

#[test]
fn no_list_under_a_sheet_or_a_glance_scrim() {
    for mode in MODES {
        let mut d = Desk::new(mode);
        d.listed(None);
        let view = d.view(None);
        d.b.share(view);
        d.frames(None);
        assert!(!d.open() && !d.drawn(None, k_card()), "a sheet, {mode:?}");
        d.focus_field(None, FieldKind::Login);
        assert!(!d.open(), "under the sheet");

        let mut d = Desk::new(mode);
        d.listed(None);
        d.on(None, |browser, win, _| {
            browser.open_glance("https://otra.example/", &mut win.cx());
        });
        assert!(d.b.browser.tabs.glance().is_some());
        d.b.main.draw(&d.b.browser);
        assert!(!d.drawn(None, k_card()), "a glance, {mode:?}");
        d.frames(None);
        assert!(!d.open());
    }
}

/// Whatever the vault sent, no picture of that page is kept: from the list,
/// and from the key's menu.
#[test]
fn a_fill_makes_the_page_private() {
    let mut d = Desk::new(SidebarMode::Full);
    let view = d.view(None);
    d.focus_field(None, FieldKind::User);
    d.read(items());
    d.frames(None);
    assert!(!d.b.browser.guard.private_page(view), "a user name field");
    for _ in 0..2 {
        d.arm();
        d.click(None, row(0));
        d.frames(None);
    }
    match d.sent() {
        [(_, _, kind, payload)] => {
            assert_eq!(kind, "fill-user");
            assert!(payload.contains("toni"));
        }
        other => unreachable!("{} messages", other.len()),
    }
    assert!(d.b.browser.guard.private_page(view));

    // A window handled last is not the one that owns the view.
    let (mut d, second) = Desk::with_other(SidebarMode::Full);
    let view = d.view(second);
    d.b.browser.enter(None);
    let payload = zeroize::Zeroizing::new("{}".to_owned());
    d.b.browser
        .vault_outs(vec![crate::vault::control::Out::Send {
            view,
            frame: "f".into(),
            kind: "fill",
            payload,
        }]);
    d.b.browser.enter(second);
    assert!(d.b.browser.guard.private_page(view));
}

#[test]
fn codes_show_in_a_code_field_and_go_when_their_time_is_over() {
    let mut d = Desk::new(SidebarMode::Full);
    d.focus_field(None, FieldKind::Code);
    d.read(items());
    let token = match d.jobs.try_iter().last() {
        Some(Job::Focus {
            token,
            ask: FocusAsk::Codes(_),
        }) => token,
        other => unreachable!("no read of the codes: {other:?}"),
    };
    let read = CodeRead {
        item: BANK.into(),
        code: Some(secret("481293")),
        until: Instant::now() + Duration::from_millis(30),
    };
    let result = Ok(FocusAnswer::Codes(vec![read]));
    d.b.say(Message::Vault(Done::Focus { token, result }));
    assert!(d.b.browser.focus_list_counts());
    std::thread::sleep(Duration::from_millis(40));
    d.b.say(Message::VaultSecond);
    assert!(!d.b.browser.focus_list_counts(), "wiped");
    match d.page() {
        Some(FocusPage::Codes(rows)) => assert_eq!(rows[0].code, None),
        other => unreachable!("{other:?}"),
    }
}

/// Between the report and the window's turn the frame got another site's
/// document: its rectangle and its target are of the old one.
#[test]
fn a_frame_that_moved_on_before_the_task_opens_no_list() {
    let inner = |url: &str| FrameRef {
        id: "i".into(),
        url: url.into(),
        main: false,
    };
    for moves in [false, true] {
        let mut d = Desk::new(SidebarMode::Full);
        let view = d.view(None);
        let frame = inner("https://acceso.banco.example/");
        d.events(None, vec![EngineEvent::FrameReady { view, frame }]);
        d.press_at(None, d.page_point(None));
        let Some(rect) = FieldRect::clamped(0.4, 0.3, 0.2, 0.05) else {
            unreachable!("a sane rectangle");
        };
        let mut events = vec![EngineEvent::Bridge {
            view,
            frame: inner("https://acceso.banco.example/"),
            message: BridgeMessage::Field {
                kind: FieldKind::Login,
                sure: true,
                rect,
            },
        }];
        if moves {
            let frame = inner("https://otra.example/");
            events.push(EngineEvent::FrameReady { view, frame });
        }
        d.events(None, events);
        assert_eq!(d.open(), !moves);
        assert_eq!(d.jobs.try_iter().next().is_none(), moves, "nothing is read");
    }
}

/// A code in one box a digit: each digit moves the focus, and only the
/// person's press or Tab opens the list.
#[test]
fn typing_through_split_boxes_opens_no_list() {
    let mut d = Desk::new(SidebarMode::Full);
    d.focus_field(None, FieldKind::Code);
    assert!(d.open());
    let Some(rect) = FieldRect::clamped(0.4, 0.3, 0.2, 0.05) else {
        unreachable!("a sane rectangle");
    };
    let next = || BridgeMessage::Field {
        kind: FieldKind::Code,
        sure: true,
        rect,
    };
    while d.jobs.try_recv().is_ok() {}
    for digit in b"481293" {
        assert!(!d.key(None, u32::from(*digit)));
        d.bridge(None, next());
        assert!(!d.open());
    }
    assert!(d.jobs.try_iter().next().is_none(), "nothing is read");
    const TAB: u32 = 0xff09;
    assert!(!d.key(None, TAB));
    d.bridge(None, next());
    assert!(d.open());
}

/// The menu that the list opened fills the field's own frame, though the key
/// is dark or was lit by another one.
#[test]
fn the_menu_from_the_list_fills_the_fields_frame() {
    for (lit, moves) in [(false, false), (true, false), (false, true)] {
        let mut d = Desk::new(SidebarMode::Full);
        let view = d.view(None);
        if lit {
            let frame = FrameRef {
                id: "other".into(),
                ..frame_ref()
            };
            let message = BridgeMessage::Form {
                kind: FormKind::Login,
                fields: 2,
            };
            d.events(
                None,
                vec![EngineEvent::Bridge {
                    view,
                    frame,
                    message,
                }],
            );
        }
        d.listed(None);
        d.arm();
        d.click(None, search());
        assert!(d.b.browser.vault.is_open());
        d.b.answer(ItemJob::Suite, ItemAnswer::Suite(true));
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
        d.b.answer(ItemJob::List, ItemAnswer::List(vec![bank]));
        d.b.click(MenuClick::Fill(BANK.into()), None);
        d.b.click(MenuClick::Confirm, None);
        if moves {
            d.arrives(None);
        }
        assert!(d.read_password());
        let filled: Vec<_> = d
            .sent()
            .iter()
            .filter(|(_, _, kind, _)| kind == "fill")
            .map(|(to, frame, ..)| (*to, frame.as_deref()))
            .collect();
        let want = [(view, Some("f"))];
        assert_eq!(filled, if moves { &[][..] } else { &want[..] }, "lit {lit}");
        d.b.say(Message::Wake);
        assert_eq!(
            d.b.browser.menu_field.is_some(),
            d.b.browser.vault.is_open()
        );
    }
}
