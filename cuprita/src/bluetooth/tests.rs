//! The Bluetooth section against the scripted adapter of `cuprita-core`: the
//! page's handlers and the worker's engine run in the test's thread, one
//! `pump` standing for the worker's turn; the wiring tests run the worker's
//! real thread and the window.

use std::{
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{channel, Receiver},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use celestina_app::{ControlSurface, MenuItemKind, Notice, NoticeKind, SurfaceLook};
use celestina_paint::{Rect, TextStyle, Theme};
use celestina_ui::{Interaction, Key, Secret, Tree, UiEvent, View, ViewKind};
use celestina_wayland::{InputEvent, Modifiers};
use cuprita_core::{
    agent::{AgentAnswer, AgentRequest},
    bluetooth::Bluetooth,
    error::BluetoothError,
    model::{BluetoothDevice, BluetoothSnapshot},
};

use super::{
    action_key, devices_key, more_key, pairing, power_key, retry_key, row_key, search_key,
    worker::{
        forward, scripted, serve, Change, Command, Connection, Connector, Engine, Msg, Part, Port,
        Request, Wiring,
    },
    Link, Page, State, FIRST_READ_DEADLINE,
};
use crate::{
    app::{shortcuts, Cuprita, Message, CONTEXT_MENU_KEY, CONTEXT_MENU_SHIFT_F10},
    copy,
    fake::Mode,
    section::{Reaction, Section, SectionMessage, SectionView},
    worker::Workers,
};

const HEADPHONES: &str = "AA:BB:CC:00:00:01";
const PHONE: &str = "AA:BB:CC:00:00:02";
const MOUSE: &str = "AA:BB:CC:00:00:03";

/// What the probe backend was asked.
#[derive(Default)]
struct Calls {
    powered: AtomicUsize,
    discovering: AtomicUsize,
    pair: AtomicUsize,
}

/// The scripted adapter that counts and can be taken down, as BlueZ is when
/// it stops.
struct Probe {
    inner: cuprita_core::fake::FakeBluetooth,
    calls: Arc<Calls>,
    down: Arc<AtomicBool>,
}

impl Probe {
    fn gone(&self) -> Result<(), BluetoothError> {
        if self.down.load(Ordering::SeqCst) {
            Err(BluetoothError::Unavailable)
        } else {
            Ok(())
        }
    }
}

impl Bluetooth for Probe {
    fn snapshot(&mut self) -> Result<BluetoothSnapshot, BluetoothError> {
        self.gone()?;
        self.inner.snapshot()
    }
    fn set_powered(&mut self, on: bool) -> Result<(), BluetoothError> {
        self.gone()?;
        self.calls.powered.fetch_add(1, Ordering::SeqCst);
        self.inner.set_powered(on)
    }
    fn set_discovering(&mut self, on: bool) -> Result<(), BluetoothError> {
        self.gone()?;
        self.calls.discovering.fetch_add(1, Ordering::SeqCst);
        self.inner.set_discovering(on)
    }
    fn pair(&mut self, address: &str) -> Result<(), BluetoothError> {
        self.gone()?;
        self.calls.pair.fetch_add(1, Ordering::SeqCst);
        self.inner.pair(address)
    }
    fn connect(&mut self, address: &str) -> Result<(), BluetoothError> {
        self.gone()?;
        self.inner.connect(address)
    }
    fn disconnect(&mut self, address: &str) -> Result<(), BluetoothError> {
        self.gone()?;
        self.inner.disconnect(address)
    }
    fn forget(&mut self, address: &str) -> Result<(), BluetoothError> {
        self.gone()?;
        self.inner.forget(address)
    }
}

/// A part of a connection the tests can count: alive until dropped.
struct Guard(Arc<AtomicUsize>);

impl Guard {
    fn new(live: &Arc<AtomicUsize>) -> Guard {
        live.fetch_add(1, Ordering::SeqCst);
        Guard(Arc::clone(live))
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A canceller that does nothing (a plain `fn`, as the page holds one).
fn abandoned() -> super::Canceller {
    |_| Ok(())
}

/// A page, its worker's engine and the channels between them.
struct Bench {
    page: Page,
    engine: Engine,
    inbox: Receiver<Command>,
    /// What the agent hears: the page's answers.
    heard: Receiver<AgentAnswer>,
    calls: Arc<Calls>,
    down: Arc<AtomicBool>,
    connects: Arc<AtomicUsize>,
    watching: Arc<AtomicUsize>,
    registered: Arc<AtomicUsize>,
    watch_fails: Arc<AtomicBool>,
    agent_fails: Arc<AtomicBool>,
    rebuilds: Arc<AtomicUsize>,
}

impl Bench {
    fn new() -> Bench {
        let (commands, inbox) = channel();
        let (asked, _asks) = channel();
        let port = Port::new();
        let heard = port.open();
        let calls = Arc::new(Calls::default());
        let down = Arc::new(AtomicBool::new(false));
        let connects = Arc::new(AtomicUsize::new(0));
        let watching = Arc::new(AtomicUsize::new(0));
        let registered = Arc::new(AtomicUsize::new(0));
        let watch_fails = Arc::new(AtomicBool::new(false));
        let agent_fails = Arc::new(AtomicBool::new(false));
        let rebuilds = Arc::new(AtomicUsize::new(0));
        let parts: super::worker::Rebuilder = {
            let (watching, registered) = (Arc::clone(&watching), Arc::clone(&registered));
            let (watch_fails, agent_fails) = (Arc::clone(&watch_fails), Arc::clone(&agent_fails));
            let rebuilds = Arc::clone(&rebuilds);
            Box::new(move |_, want| {
                rebuilds.fetch_add(1, Ordering::SeqCst);
                let part = |wanted: bool, fails: &Arc<AtomicBool>, live: &Arc<AtomicUsize>| {
                    if !wanted {
                        Part::Absent
                    } else if fails.load(Ordering::SeqCst) {
                        Part::Failed(BluetoothError::Unavailable)
                    } else {
                        Part::Running(Box::new(Guard::new(live)))
                    }
                };
                (
                    part(want.watcher, &watch_fails, &watching),
                    part(want.agent, &agent_fails, &registered),
                )
            })
        };
        let connect: Connector = {
            let (calls, down, connects) =
                (Arc::clone(&calls), Arc::clone(&down), Arc::clone(&connects));
            let (watching, registered) = (Arc::clone(&watching), Arc::clone(&registered));
            let (watch_fails, agent_fails) = (Arc::clone(&watch_fails), Arc::clone(&agent_fails));
            Box::new(move |_wiring| {
                connects.fetch_add(1, Ordering::SeqCst);
                if down.load(Ordering::SeqCst) {
                    return Err(BluetoothError::Unavailable);
                }
                let part = |fails: &Arc<AtomicBool>, live: &Arc<AtomicUsize>| {
                    if fails.load(Ordering::SeqCst) {
                        Part::Failed(BluetoothError::Unavailable)
                    } else {
                        Part::Running(Box::new(Guard::new(live)))
                    }
                };
                Ok(Connection {
                    backend: Box::new(Probe {
                        inner: scripted(),
                        calls: Arc::clone(&calls),
                        down: Arc::clone(&down),
                    }),
                    watcher: part(&watch_fails, &watching),
                    agent: part(&agent_fails, &registered),
                })
            })
        };
        let wiring = Wiring {
            wake: commands.clone(),
            requests: asked.clone(),
            port: port.clone(),
        };
        let page = Page::linked(Link::new(commands), 1, port, abandoned());
        Bench {
            page,
            engine: Engine::new(connect, wiring, 1).rebuilding_with(parts),
            inbox,
            heard,
            calls,
            down,
            connects,
            watching,
            registered,
            watch_fails,
            agent_fails,
            rebuilds,
        }
    }

    /// The worker's turn: runs what the page sent and gives the answers back
    /// the way the window does. The notices the window would show come out.
    fn pump(&mut self) -> Vec<Notice> {
        let batch: Vec<Command> = self.inbox.try_iter().collect();
        if batch.is_empty() {
            return Vec::new();
        }
        let mut notices = Vec::new();
        for msg in self.engine.run(batch) {
            notices.extend(self.page.message(SectionMessage::Bluetooth(msg)));
        }
        notices
    }

    /// The first read, as `shown` asks for it.
    fn load(mut self) -> Bench {
        self.page.send(Command::Refresh);
        self.pump();
        self
    }

    fn click(&mut self, key: Key) -> Reaction {
        self.page.handle(&UiEvent::Click(key))
    }

    /// The agent asks something.
    fn ask(&mut self, request: AgentRequest) {
        let epoch = self.page.state.epoch;
        self.page.message(SectionMessage::Bluetooth(Msg::Agent {
            epoch,
            request: Request(request),
        }));
    }

    fn answers(&self) -> Vec<AgentAnswer> {
        self.heard.try_iter().collect()
    }
}

fn measure(text: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * text.chars().count() as f32, 16.0)
}

fn look(theme: &Theme) -> SurfaceLook<'_> {
    SurfaceLook {
        theme,
        size: (720.0, 900.0),
        text_scale: 1.0,
        reduced_motion: true,
    }
}

/// A view laid out in a 720 by 900 window.
fn laid(view: View) -> Tree {
    let mut tree = Tree::new(true, &Theme::dark());
    tree.apply(view, Instant::now());
    tree.layout_measured((720.0, 900.0), measure);
    tree
}

fn page_tree(page: &Page) -> Tree {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let view = surface.build(&look(&theme), &tree, Instant::now(), |cx| page.view(cx));
    laid(view)
}

fn dialog_view(page: &Page) -> Option<View> {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    surface.build(&look(&theme), &tree, Instant::now(), |cx| page.modal(cx))
}

fn texts(view: &View, out: &mut Vec<String>) {
    if let ViewKind::Text { text, .. } = &view.kind {
        out.push(text.clone());
    }
    for child in &view.children {
        texts(child, out);
    }
}

fn shown_texts(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

fn page_texts(page: &Page) -> Vec<String> {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let view = surface.build(&look(&theme), &tree, Instant::now(), |cx| page.view(cx));
    shown_texts(&view)
}

fn first_focusable(view: &View) -> Option<Key> {
    if view.focusable {
        return Some(view.key);
    }
    view.children.iter().find_map(first_focusable)
}

fn rect_of(tree: &Tree, key: Key) -> Rect {
    let id = tree.node_by_key(key);
    assert!(id.is_some(), "no node keyed {key:?}");
    tree.rect(id.unwrap_or_default())
}

fn key_event(keysym: u32) -> InputEvent {
    InputEvent::Key {
        keysym,
        utf8: None,
        modifiers: Modifiers::default(),
        pressed: true,
        serial: 0,
    }
}

const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_ESCAPE: u32 = 0xff1b;

fn confirm(device: &str) -> AgentRequest {
    AgentRequest::Confirm {
        device: device.to_owned(),
        passkey: 482_913,
    }
}

fn device(page: &Page, address: &str) -> Option<BluetoothDevice> {
    page.state().device(address)
}

#[test]
fn loads_the_scripted_devices_in_order() {
    let bench = Bench::new().load();
    let state = bench.page.state();
    assert!(!state.loading());
    let names: Vec<String> = state.devices().into_iter().map(|d| d.name).collect();
    assert_eq!(names, ["WH-1000XM5", "MX Master 3S", "Pixel 8"]);
    let texts = page_texts(&bench.page);
    for wanted in [
        copy::BLUETOOTH,
        copy::DEVICES,
        copy::NEARBY_DEVICES,
        copy::SEARCH,
        "WH-1000XM5",
        copy::CONNECTED,
        copy::PAIRED,
        copy::NOT_PAIRED,
        "80 %",
    ] {
        assert!(
            texts
                .iter()
                .any(|t| t.to_uppercase() == wanted.to_uppercase()),
            "{wanted}: {texts:?}"
        );
    }
    assert_eq!(
        bench.page.status().as_deref(),
        Some(copy::connected_status(1).as_str())
    );
}

#[test]
fn the_page_says_it_is_searching_until_the_first_answer() {
    let bench = Bench::new();
    assert!(bench.page.state().loading());
    assert!(page_texts(&bench.page).contains(&copy::SEARCHING.to_owned()));
    assert_eq!(bench.page.status(), None);
}

#[test]
fn adapter_switch_powers_the_adapter() {
    let mut bench = Bench::new().load();
    assert!(bench.page.state().powered());
    assert_eq!(bench.click(power_key()), Reaction::Yes);
    // The switch follows the press before the answer.
    assert!(!bench.page.state().powered());
    assert!(bench.page.state().devices().is_empty());
    bench.pump();
    assert!(!bench.page.state().powered());
    assert_eq!(bench.calls.powered.load(Ordering::SeqCst), 1);
    assert_eq!(
        bench.page.status().as_deref(),
        Some(copy::BLUETOOTH_OFF_STATUS)
    );
    // Off: the list is empty and the search cannot start.
    assert!(page_texts(&bench.page).contains(&copy::NO_DEVICES.to_owned()));
    bench.click(search_key());
    assert!(bench.inbox.try_recv().is_err());
    bench.click(power_key());
    bench.pump();
    assert!(bench.page.state().powered());
    assert_eq!(bench.page.state().devices().len(), 3);
}

#[test]
fn the_search_button_starts_and_stops_the_search() {
    let mut bench = Bench::new().load();
    bench.click(search_key());
    assert!(bench.page.state().discovering());
    bench.pump();
    assert!(bench.page.state().discovering());
    assert!(page_texts(&bench.page).contains(&copy::STOP_SEARCH.to_owned()));
    bench.click(search_key());
    bench.pump();
    assert!(!bench.page.state().discovering());
    assert_eq!(bench.calls.discovering.load(Ordering::SeqCst), 2);
}

#[test]
fn connect_and_disconnect_follow_the_row_state() {
    let mut bench = Bench::new().load();
    assert!(!device(&bench.page, MOUSE).is_some_and(|d| d.connected));
    // The button of a paired device that is not connected connects it.
    bench.click(action_key(MOUSE));
    assert!(bench.page.state().busy(MOUSE));
    bench.pump();
    assert!(!bench.page.state().busy(MOUSE));
    assert!(device(&bench.page, MOUSE).is_some_and(|d| d.connected));
    // And the button of a connected one disconnects it.
    bench.click(action_key(MOUSE));
    bench.pump();
    assert!(!device(&bench.page, MOUSE).is_some_and(|d| d.connected));
    // The other rows were not touched.
    assert!(device(&bench.page, HEADPHONES).is_some_and(|d| d.connected));
}

#[test]
fn a_busy_row_takes_no_second_command() {
    let mut bench = Bench::new().load();
    bench.click(action_key(MOUSE));
    bench.click(action_key(MOUSE));
    let sent: Vec<Command> = bench.inbox.try_iter().collect();
    assert_eq!(sent.len(), 1, "{sent:?}");
}

#[test]
fn a_refused_command_comes_back_for_one_notice() {
    let mut bench = Bench::new().load();
    // The phone is not paired: the fake refuses to connect it.
    bench.page.connect(PHONE);
    let notices = bench.pump();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].kind, NoticeKind::Error);
    // The read after it is the truth.
    assert!(!device(&bench.page, PHONE).is_some_and(|d| d.connected));
}

fn menu_of(reaction: Reaction) -> (Key, Vec<celestina_app::MenuItem>) {
    match reaction {
        Reaction::Menu(anchor, items) => (anchor, items),
        other => {
            assert!(matches!(other, Reaction::Menu(..)), "{other:?}");
            (Key::named("none"), Vec::new())
        }
    }
}

#[test]
fn device_menu_offers_connect_forget() {
    let mut bench = Bench::new().load();
    let (anchor, items) = menu_of(bench.click(more_key(MOUSE)));
    assert_eq!(anchor, more_key(MOUSE));
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, [copy::CONNECT, copy::FORGET]);
    assert_eq!(items[1].kind, MenuItemKind::Destructive);
    // A connected device offers to disconnect.
    let (_, items) = menu_of(bench.click(more_key(HEADPHONES)));
    assert_eq!(items[0].label, copy::DISCONNECT);
    // A pick of another menu's anchor does nothing.
    let (anchor, _) = menu_of(bench.click(more_key(MOUSE)));
    bench.page.picked(more_key(HEADPHONES), 0);
    assert!(bench.inbox.try_recv().is_err());
    // Connect from the menu.
    bench.page.picked(anchor, 0);
    bench.pump();
    assert!(device(&bench.page, MOUSE).is_some_and(|d| d.connected));
}

#[test]
fn forgetting_removes_the_device_and_says_so_once() {
    let mut bench = Bench::new().load();
    let (anchor, _) = menu_of(bench.click(more_key(MOUSE)));
    bench.page.picked(anchor, 1);
    let notices = bench.pump();
    assert!(device(&bench.page, MOUSE).is_none());
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].text, copy::forgotten("MX Master 3S"));
    assert_eq!(notices[0].kind, NoticeKind::Info);
}

#[test]
fn an_unpaired_device_offers_to_pair_in_its_menu() {
    let mut bench = Bench::new().load();
    bench.page.focused(Some(row_key(PHONE)));
    let (anchor, items) = menu_of(bench.page.context_menu());
    assert_eq!(anchor, row_key(PHONE));
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, copy::PAIR);
    bench.page.picked(anchor, 0);
    assert_eq!(bench.page.state().pairing(), Some(PHONE));
}

#[test]
fn the_menu_key_opens_the_menu_of_the_focused_device() {
    let mut bench = Bench::new().load();
    // Nothing focused: nothing opens.
    assert_eq!(bench.page.context_menu(), Reaction::No);
    // The focus is on the row, or on any of its buttons.
    for key in [row_key(MOUSE), action_key(MOUSE), more_key(MOUSE)] {
        bench.page.focused(Some(key));
        let (anchor, items) = menu_of(bench.page.context_menu());
        assert_eq!(anchor, more_key(MOUSE), "{key:?}");
        assert_eq!(items[0].label, copy::CONNECT);
    }
    // A key that is none of the devices' opens nothing.
    bench.page.focused(Some(search_key()));
    assert_eq!(bench.page.context_menu(), Reaction::No);
}

#[test]
fn the_menu_key_does_nothing_under_a_dialog_and_leaving_forgets_the_focus() {
    let mut bench = Bench::new().load();
    bench.page.focused(Some(row_key(MOUSE)));
    bench.ask(confirm("Pixel 8"));
    assert_eq!(bench.page.context_menu(), Reaction::No);
    bench.ask(AgentRequest::Cancel);
    assert_ne!(bench.page.context_menu(), Reaction::No);
    SectionView::hidden(&mut bench.page);
    assert_eq!(bench.page.context_menu(), Reaction::No);
}

#[test]
fn a_menu_pick_on_a_device_with_a_command_in_flight_sends_nothing() {
    let mut bench = Bench::new().load();
    bench.page.focused(Some(row_key(MOUSE)));
    let (anchor, _items) = menu_of(bench.page.context_menu());
    bench.page.connect(MOUSE);
    let before = bench.inbox.try_iter().count();
    assert_eq!(before, 1);
    bench.page.picked(anchor, 0);
    assert_eq!(bench.inbox.try_iter().count(), 0);
}

#[test]
fn the_window_registers_both_context_menu_keys() {
    let table = shortcuts();
    let menu = table.iter().find(|s| s.id == CONTEXT_MENU_KEY);
    assert!(menu.is_some_and(|s| s.keysym == 0xff67 && !s.ctrl && !s.shift && !s.alt));
    let f10 = table.iter().find(|s| s.id == CONTEXT_MENU_SHIFT_F10);
    assert!(f10.is_some_and(|s| s.keysym == 0xffc7 && s.shift && !s.ctrl && !s.alt));
    // The section shortcuts did not move.
    assert_eq!(table.len(), 6);
}

// The pairing dialog.

#[test]
fn a_confirm_request_opens_the_dialog_and_enter_answers_yes() {
    let mut bench = Bench::new().load();
    bench.ask(confirm("Pixel 8"));
    assert!(bench.page.pairing().is_open());
    let Some(view) = dialog_view(&bench.page) else {
        assert!(dialog_view(&bench.page).is_some(), "no dialog");
        return;
    };
    let shown = shown_texts(&view);
    for wanted in [
        copy::pair_with("Pixel 8"),
        copy::PAIR_CHECK_CODE.to_owned(),
        "482913".to_owned(),
        copy::MATCHES.to_owned(),
        copy::DOES_NOT_MATCH.to_owned(),
    ] {
        assert!(shown.contains(&wanted), "{wanted}: {shown:?}");
    }
    // The window focuses the first focusable node as the dialog opens: the
    // button that agrees, as the preview has it.
    let first = first_focusable(&view);
    assert_eq!(first, Some(pairing::confirm_key()));
    let mut tree = laid(view);
    let mut interaction = Interaction::new();
    assert!(interaction.focus_key(&mut tree, pairing::confirm_key()));
    // The buttons are in the preview's order: it that disagrees on the right.
    assert!(rect_of(&tree, pairing::reject_key()).x < rect_of(&tree, pairing::confirm_key()).x);
    for ev in interaction.key(&mut tree, &key_event(XKB_KEY_RETURN)) {
        bench.page.handle(&ev);
    }
    assert_eq!(bench.answers(), [AgentAnswer::Confirmed]);
    assert!(!bench.page.pairing().is_open());
    // A second Enter finds nothing to answer: it is sent once.
    bench
        .page
        .handle(&UiEvent::Activate(pairing::confirm_key()));
    assert!(bench.answers().is_empty());
}

#[test]
fn the_other_button_answers_no() {
    let mut bench = Bench::new().load();
    bench.ask(confirm("Pixel 8"));
    bench.click(pairing::reject_key());
    assert_eq!(bench.answers(), [AgentAnswer::Rejected]);
}

#[test]
fn a_pin_request_collects_digits_and_answers() {
    let mut bench = Bench::new().load();
    bench.ask(AgentRequest::Pin {
        device: "K380".to_owned(),
    });
    let Some(view) = dialog_view(&bench.page) else {
        assert!(dialog_view(&bench.page).is_some(), "no dialog");
        return;
    };
    let shown = shown_texts(&view);
    assert!(shown.contains(&copy::PAIR_TYPE_PIN.to_owned()), "{shown:?}");
    assert!(
        shown.contains(&copy::PIN_PLACEHOLDER.to_owned()),
        "{shown:?}"
    );
    // The field is first in the order Tab walks: the window focuses it.
    assert_eq!(first_focusable(&view), Some(pairing::pin_key()));
    // The window hands the field its keys; only while the dialog is open.
    assert!(bench.page.secret(pairing::pin_key()).is_some());
    assert!(bench.page.secret(Key::named("other")).is_none());
    // With nothing typed Enter and the button send nothing.
    bench.page.handle(&UiEvent::Activate(pairing::pin_key()));
    bench.page.handle(&UiEvent::Click(pairing::accept_key()));
    assert!(bench.answers().is_empty());
    assert!(bench.page.pairing().is_open());
    // What a typed PIN makes of itself.
    let mut pin = Secret::new();
    for digit in "0042".chars() {
        assert!(pin.push(digit).is_ok());
    }
    assert_eq!(
        pairing::pin_answer(&pin),
        AgentAnswer::Pin("0042".to_owned())
    );
    assert_eq!(pairing::pin_answer(&Secret::new()), AgentAnswer::Cancelled);
    let mut long = Secret::new();
    for digit in "12345678901234567".chars() {
        assert!(long.push(digit).is_ok());
    }
    assert_eq!(pairing::pin_answer(&long), AgentAnswer::Cancelled);
    // Cancel closes it with the one answer.
    bench.click(pairing::cancel_key());
    assert_eq!(bench.answers(), [AgentAnswer::Cancelled]);
    assert!(bench.page.secret(pairing::pin_key()).is_none());
}

#[test]
fn escape_in_the_dialog_answers_cancel() {
    for request in [
        confirm("Pixel 8"),
        AgentRequest::Pin {
            device: "K380".to_owned(),
        },
    ] {
        let mut bench = Bench::new().load();
        bench.ask(request);
        // The window's Escape reaches the page as the dialog's dismissal, and
        // from a focused PIN field as the event.
        assert_eq!(bench.page.handle(&UiEvent::Escape), Reaction::Yes);
        assert_eq!(bench.answers(), [AgentAnswer::Cancelled]);
        assert!(!bench.page.pairing().is_open());
        assert_eq!(bench.page.dismiss_modal(), Reaction::No);
        assert!(bench.answers().is_empty());
    }
    let mut bench = Bench::new().load();
    bench.ask(confirm("Pixel 8"));
    assert_eq!(bench.page.dismiss_modal(), Reaction::Yes);
    assert_eq!(bench.answers(), [AgentAnswer::Cancelled]);
    // And the toolkit's Escape from the tree, with the dialog's own tree.
    bench.ask(confirm("Pixel 8"));
    let Some(view) = dialog_view(&bench.page) else {
        assert!(dialog_view(&bench.page).is_some(), "no dialog");
        return;
    };
    let mut tree = laid(view);
    let mut interaction = Interaction::new();
    assert!(interaction.focus_key(&mut tree, pairing::confirm_key()));
    let escape = interaction.key(&mut tree, &key_event(XKB_KEY_ESCAPE));
    assert_eq!(escape, [UiEvent::Escape]);
    bench.page.handle(&escape[0]);
    assert_eq!(bench.answers(), [AgentAnswer::Cancelled]);
}

#[test]
fn a_second_request_replaces_the_first_and_a_late_answer_reaches_only_the_new_one() {
    let mut bench = Bench::new().load();
    bench.ask(confirm("Pixel 8"));
    // BlueZ let the first go without a `Cancel` and asks the second: the
    // agent now waits on it, so the dialog must be the second's.
    bench.ask(AgentRequest::Confirm {
        device: "Tab S9".to_owned(),
        passkey: 135_790,
    });
    assert_eq!(bench.page.pairing().device(), Some("Tab S9"));
    assert!(bench.answers().is_empty(), "nothing is answered by itself");
    let Some(view) = dialog_view(&bench.page) else {
        assert!(dialog_view(&bench.page).is_some(), "no dialog");
        return;
    };
    let shown = shown_texts(&view);
    assert!(shown.contains(&"135790".to_owned()), "{shown:?}");
    assert!(!shown.contains(&"482913".to_owned()));
    // One answer, for the request that waits, once.
    bench.click(pairing::confirm_key());
    assert_eq!(bench.answers(), [AgentAnswer::Confirmed]);
    assert!(bench.answers().is_empty());
}

#[test]
fn a_shown_passkey_does_not_close_a_dialog_that_waits_for_an_answer() {
    let mut bench = Bench::new().load();
    bench.ask(AgentRequest::Pin {
        device: "K380".to_owned(),
    });
    bench.ask(AgentRequest::DisplayPasskey {
        device: "Pixel 8".to_owned(),
        passkey: 7,
    });
    assert_eq!(bench.page.pairing().device(), Some("K380"));
    assert!(matches!(
        bench.page.pairing().pending(),
        Some(AgentRequest::Pin { .. })
    ));
    // The confirm still answers.
    let mut other = Bench::new().load();
    other.ask(confirm("Pixel 8"));
    other.ask(AgentRequest::DisplayPasskey {
        device: "Tab S9".to_owned(),
        passkey: 7,
    });
    other.click(pairing::confirm_key());
    assert_eq!(other.answers(), [AgentAnswer::Confirmed]);
}

#[test]
fn a_cancel_request_withdraws_the_dialog_without_answering() {
    let mut bench = Bench::new().load();
    bench.ask(confirm("Pixel 8"));
    bench.ask(AgentRequest::Cancel);
    assert!(!bench.page.pairing().is_open());
    assert!(dialog_view(&bench.page).is_none());
    assert!(bench.answers().is_empty());
    // A later request is a fresh one.
    bench.ask(confirm("Pixel 8"));
    assert!(bench.page.pairing().is_open());
}

#[test]
fn a_request_of_another_worker_is_ignored() {
    let mut bench = Bench::new().load();
    bench.page.message(SectionMessage::Bluetooth(Msg::Agent {
        epoch: 9,
        request: Request(confirm("Pixel 8")),
    }));
    assert!(!bench.page.pairing().is_open());
}

#[test]
fn a_request_with_the_window_closed_is_cancelled() {
    let port = Port::new();
    let heard = port.open();
    let (asked, requests) = channel();
    for request in [
        confirm("Pixel 8"),
        AgentRequest::Pin {
            device: "K380".to_owned(),
        },
    ] {
        assert!(asked.send(request).is_ok());
    }
    // A shown passkey and a withdrawal wait on nothing: no answer for them,
    // which would reach the next request that does.
    assert!(asked
        .send(AgentRequest::DisplayPasskey {
            device: "K380".to_owned(),
            passkey: 1,
        })
        .is_ok());
    assert!(asked.send(AgentRequest::Cancel).is_ok());
    drop(asked);
    // The loop is gone: nothing takes a request.
    forward(&requests, |_| false, &port);
    let answers: Vec<AgentAnswer> = heard.try_iter().collect();
    assert_eq!(answers, [AgentAnswer::Cancelled, AgentAnswer::Cancelled]);
    // With the loop there, the request goes to it and nothing is answered.
    let (asked, requests) = channel();
    assert!(asked.send(confirm("Pixel 8")).is_ok());
    drop(asked);
    let delivered = std::cell::RefCell::new(Vec::new());
    forward(
        &requests,
        |request| {
            delivered.borrow_mut().push(request);
            true
        },
        &port,
    );
    assert_eq!(delivered.borrow().len(), 1);
    assert!(heard.try_recv().is_err());
}

#[test]
fn a_shown_passkey_closes_when_the_pairing_ends_and_cancel_abandons_it() {
    let mut bench = Bench::new().load();
    bench.page.pair(PHONE);
    assert_eq!(bench.page.state().pairing(), Some(PHONE));
    bench.ask(AgentRequest::DisplayPasskey {
        device: "Pixel 8".to_owned(),
        passkey: 7,
    });
    let Some(view) = dialog_view(&bench.page) else {
        assert!(dialog_view(&bench.page).is_some(), "no dialog");
        return;
    };
    let shown = shown_texts(&view);
    // Leading zeros stay, and only one way out is offered.
    assert!(shown.contains(&"000007".to_owned()), "{shown:?}");
    assert!(shown.contains(&copy::PAIR_TYPE_CODE_THERE.to_owned()));
    assert!(!shown.contains(&copy::MATCHES.to_owned()));
    // The pairing returns: the dialog closes, and nothing was answered.
    bench.pump();
    assert!(!bench.page.pairing().is_open());
    assert!(bench.answers().is_empty());
    assert!(device(&bench.page, PHONE).is_some_and(|d| d.paired));
    assert_eq!(bench.page.state().pairing(), None);
}

#[test]
fn leaving_a_shown_passkey_sends_nothing_to_the_agent_and_abandons_the_pairing() {
    let mut bench = Bench::new().load();
    bench.page.pair(PHONE);
    bench.ask(AgentRequest::DisplayPasskey {
        device: "Pixel 8".to_owned(),
        passkey: 7,
    });
    // No loop runs in this bench, so the abandon cannot start a worker; it
    // must say so on stderr and still close the dialog without an answer.
    bench.click(pairing::cancel_key());
    assert!(
        bench.answers().is_empty(),
        "a shown passkey waits on nothing"
    );
    assert!(!bench.page.pairing().is_open());
}

#[test]
fn a_shown_passkey_of_a_device_that_started_it_closes_once_that_device_is_paired() {
    let mut bench = Bench::new().load();
    assert!(device(&bench.page, PHONE).is_some_and(|d| !d.paired));
    bench.ask(AgentRequest::DisplayPasskey {
        device: "Pixel 8".to_owned(),
        passkey: 7,
    });
    // Another read changes nothing: nobody new is paired.
    bench.page.send(Command::Refresh);
    bench.pump();
    assert!(bench.page.pairing().is_open());
    // The device pairs by itself (no command of the page's).
    bench.page.send(Command::Change {
        seq: 99,
        change: Change::Pair(PHONE.to_owned()),
    });
    bench.pump();
    assert!(device(&bench.page, PHONE).is_some_and(|d| d.paired));
    assert!(!bench.page.pairing().is_open());
}

#[test]
fn a_shown_passkey_stays_when_another_paired_device_has_the_same_name() {
    let mut bench = Bench::new().load();
    // A paired device called like the one that shows the passkey.
    bench.ask(AgentRequest::DisplayPasskey {
        device: "WH-1000XM5".to_owned(),
        passkey: 7,
    });
    bench.page.send(Command::Refresh);
    bench.pump();
    assert!(bench.page.pairing().is_open());
}

#[test]
fn a_cancelled_pairing_is_not_an_error_notice() {
    let mut bench = Bench::new().load();
    let cancelled = BluetoothError::pairing_cancelled();
    let epoch = bench.page.state.epoch;
    let notice = bench.page.message(SectionMessage::Bluetooth(Msg::Failed {
        epoch,
        error: cancelled,
    }));
    assert!(notice.is_none());
}

#[test]
fn a_request_never_shows_in_a_debug_print() {
    let message = Msg::Agent {
        epoch: 1,
        request: Request(AgentRequest::Confirm {
            device: "Pixel 8 of Ana".to_owned(),
            passkey: 482_913,
        }),
    };
    let printed = format!("{message:?}");
    for secret in ["482913", "Pixel", "Ana"] {
        assert!(!printed.contains(secret), "{printed}");
    }
    assert!(printed.contains("confirm"), "{printed}");
    let mut pairing = pairing::Pairing::new();
    assert!(pairing
        .request(AgentRequest::Confirm {
            device: "Pixel 8 of Ana".to_owned(),
            passkey: 482_913,
        })
        .is_ok());
    let printed = format!("{pairing:?}");
    for secret in ["482913", "Pixel", "Ana"] {
        assert!(!printed.contains(secret), "{printed}");
    }
    let wrapped = SectionMessage::Bluetooth(message);
    let printed = format!("{wrapped:?}");
    assert!(!printed.contains("482913"), "{printed}");
    // The answers of the page: only a PIN carries text, and the answer type
    // of the domain would print it, so the page never prints one.
    let state = State::new();
    assert!(!format!("{state:?}").contains("482913"));
}

#[test]
fn pairing_from_a_row_asks_the_agent_and_a_second_press_does_nothing() {
    let mut bench = Bench::new().load();
    bench.click(action_key(PHONE));
    assert_eq!(bench.page.state().pairing(), Some(PHONE));
    assert!(page_texts(&bench.page).contains(&copy::PAIRING.to_owned()));
    bench.click(action_key(PHONE));
    bench.click(action_key(MOUSE));
    let sent: Vec<Command> = bench.inbox.try_iter().collect();
    // The pair and the connect of the mouse (a different device): the second
    // press on the phone sent nothing.
    assert_eq!(sent.len(), 2, "{sent:?}");
}

#[test]
fn enter_on_a_row_does_its_primary_action_and_a_click_on_it_does_nothing() {
    let mut bench = Bench::new().load();
    assert_eq!(
        bench.page.handle(&UiEvent::Click(row_key(PHONE))),
        Reaction::No
    );
    assert!(bench.inbox.try_iter().next().is_none());
    assert_eq!(
        bench.page.handle(&UiEvent::Activate(row_key(PHONE))),
        Reaction::Yes
    );
    assert_eq!(bench.page.state().pairing(), Some(PHONE));
}

// Failure and recovery.

#[test]
fn backend_error_shows_the_error_card_and_a_retry_recovers() {
    let mut bench = Bench::new().load();
    bench.down.store(true, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert_eq!(
        bench.page.state().error(),
        Some(&BluetoothError::Unavailable)
    );
    let tree = page_tree(&bench.page);
    assert!(rect_of(&tree, retry_key()).w > 0.0);
    assert!(
        page_texts(&bench.page).contains(&copy::bluetooth_failure(&BluetoothError::Unavailable).0)
    );
    assert_eq!(
        bench.page.status().as_deref(),
        Some(copy::BLUETOOTH_UNAVAILABLE_STATUS)
    );
    bench.down.store(false, Ordering::SeqCst);
    assert_eq!(bench.click(retry_key()), Reaction::Yes);
    assert!(bench.page.state().loading());
    bench.pump();
    assert!(bench.page.state().error().is_none());
    assert_eq!(bench.page.state().devices().len(), 3);
}

#[test]
fn a_backend_that_dropped_mid_session_recovers_with_its_watcher_and_agent() {
    let mut bench = Bench::new().load();
    assert_eq!(bench.connects.load(Ordering::SeqCst), 1);
    assert_eq!(bench.watching.load(Ordering::SeqCst), 1);
    assert_eq!(bench.registered.load(Ordering::SeqCst), 1);
    bench.down.store(true, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert!(bench.page.state().error().is_some());
    assert!(bench.engine.degraded());
    bench.down.store(false, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert!(bench.page.state().error().is_none());
    assert!(!bench.engine.degraded());
    // A new connection, and the old watcher and agent are gone, not piled up.
    assert_eq!(bench.connects.load(Ordering::SeqCst), 2);
    assert_eq!(bench.watching.load(Ordering::SeqCst), 1);
    assert_eq!(bench.registered.load(Ordering::SeqCst), 1);
}

#[test]
fn an_agent_that_cannot_register_is_reported_and_tried_again() {
    let bench = Bench::new();
    bench.agent_fails.store(true, Ordering::SeqCst);
    let mut bench = bench.load();
    // The page reads, and knows something is missing.
    assert!(bench.page.state().error().is_none());
    assert_eq!(
        bench.page.state().watch_error(),
        Some(&BluetoothError::Unavailable)
    );
    assert!(bench.engine.degraded());
    bench.agent_fails.store(false, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert_eq!(bench.page.state().watch_error(), None);
    assert_eq!(bench.registered.load(Ordering::SeqCst), 1);
    // Only the agent was started again, not the connection.
    assert_eq!(bench.connects.load(Ordering::SeqCst), 1);
    assert_eq!(bench.rebuilds.load(Ordering::SeqCst), 1);
}

#[test]
fn a_watcher_that_cannot_start_is_reported_and_tried_again() {
    let bench = Bench::new();
    bench.watch_fails.store(true, Ordering::SeqCst);
    let mut bench = bench.load();
    assert!(bench.page.state().error().is_none());
    assert!(bench.engine.degraded());
    assert_eq!(bench.watching.load(Ordering::SeqCst), 0);
    bench.watch_fails.store(false, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert!(!bench.engine.degraded());
    assert_eq!(bench.watching.load(Ordering::SeqCst), 1);
}

#[test]
fn a_failed_watcher_is_rebuilt_alone_and_the_healthy_agent_and_its_request_stay() {
    let bench = Bench::new();
    bench.watch_fails.store(true, Ordering::SeqCst);
    let mut bench = bench.load();
    bench.ask(confirm("Pixel 8"));
    assert_eq!(bench.registered.load(Ordering::SeqCst), 1);
    bench.watch_fails.store(false, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert_eq!(bench.watching.load(Ordering::SeqCst), 1);
    // The agent was neither dropped nor registered again.
    assert_eq!(bench.registered.load(Ordering::SeqCst), 1);
    assert_eq!(bench.connects.load(Ordering::SeqCst), 1);
    assert!(bench.page.pairing().is_open());
}

#[test]
fn a_dropped_backend_clears_the_dialog_and_the_pairing() {
    let mut bench = Bench::new().load();
    bench.page.pair(PHONE);
    bench.ask(confirm("Pixel 8"));
    bench.down.store(true, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert!(bench.page.state().error().is_some());
    assert_eq!(bench.page.state().pairing(), None);
    assert!(!bench.page.pairing().is_open());
    assert!(dialog_view(&bench.page).is_none());
}

#[test]
fn a_lost_worker_and_a_retry_close_the_dialog() {
    let mut bench = Bench::new().load();
    bench.ask(confirm("Pixel 8"));
    let epoch = bench.page.state.epoch;
    bench
        .page
        .message(SectionMessage::Bluetooth(Msg::Lost { epoch }));
    assert!(!bench.page.pairing().is_open());

    // Retry closes what is left open.
    let mut again = Bench::new().load();
    again.ask(confirm("Pixel 8"));
    again.page.retry();
    assert!(!again.page.pairing().is_open());
}

#[test]
fn a_request_during_the_first_read_stays_until_the_deadline_ends_the_wait() {
    let mut waiting = Bench::new();
    waiting.ask(confirm("Pixel 8"));
    let start = Instant::now();
    assert!(SectionView::tick(&mut waiting.page, start));
    // BlueZ waits on it: a frame does not close it unanswered.
    assert!(waiting.page.pairing().is_open());
    assert!(!SectionView::tick(
        &mut waiting.page,
        start + FIRST_READ_DEADLINE
    ));
    assert!(waiting.page.state().error().is_some());
    assert!(!waiting.page.pairing().is_open());
}

#[test]
fn a_worker_that_is_gone_turns_the_page_to_its_error() {
    let mut bench = Bench::new().load();
    let (dead, gone) = channel();
    drop(gone);
    bench.page.link = Some(Link::new(dead));
    bench.click(power_key());
    assert_eq!(
        bench.page.state().error(),
        Some(&BluetoothError::Unavailable)
    );
}

#[test]
fn the_first_read_that_never_comes_ends_in_an_error_with_retry() {
    let mut bench = Bench::new();
    let t0 = Instant::now();
    assert!(bench.page.tick(t0));
    assert!(bench
        .page
        .tick(t0 + FIRST_READ_DEADLINE - Duration::from_secs(1)));
    assert!(!bench.page.tick(t0 + FIRST_READ_DEADLINE));
    assert_eq!(
        bench.page.state().error(),
        Some(&BluetoothError::Unavailable)
    );
    let tree = page_tree(&bench.page);
    assert!(rect_of(&tree, retry_key()).w > 0.0);
    bench.click(retry_key());
    assert!(bench.page.state().loading());
    bench.pump();
    assert!(bench.page.state().error().is_none());
}

#[test]
fn a_worker_thread_that_dies_turns_the_page_to_its_error() {
    let (commands, inbox) = channel();
    let (posted, out) = channel();
    let (asked, _asks) = channel();
    let wiring = Wiring {
        wake: commands.clone(),
        requests: asked,
        port: Port::new(),
    };
    let thread = thread::spawn(move || {
        let connect: Connector =
            Box::new(|_| std::panic::resume_unwind(Box::new("a backend that fails")));
        let mut engine = Engine::new(connect, wiring, 1);
        serve(&mut engine, &inbox, |msg| {
            let _ = posted.send(msg);
        });
    });
    assert!(commands.send(Command::Refresh).is_ok());
    let lost = out.recv_timeout(Duration::from_secs(3));
    assert!(thread.join().is_err());
    assert!(matches!(lost, Ok(Msg::Lost { epoch: 1 })), "{lost:?}");
    let mut page = Page::linked(Link::new(commands), 1, Port::new(), abandoned());
    if let Ok(msg) = lost {
        page.message(SectionMessage::Bluetooth(msg));
    }
    assert_eq!(page.state().error(), Some(&BluetoothError::Unavailable));
}

#[test]
fn a_degraded_worker_tries_again_by_itself() {
    let (commands, inbox) = channel();
    let (posted, out) = channel();
    let (asked, _asks) = channel();
    let wiring = Wiring {
        wake: commands.clone(),
        requests: asked,
        port: Port::new(),
    };
    let tries = Arc::new(AtomicUsize::new(0));
    let thread = thread::spawn(move || {
        let connect: Connector = Box::new(move |_| {
            if tries.fetch_add(1, Ordering::SeqCst) < 2 {
                return Err(BluetoothError::Unavailable);
            }
            Ok(Connection {
                backend: Box::new(scripted()),
                watcher: Part::Absent,
                agent: Part::Absent,
            })
        });
        let mut engine = Engine::new(connect, wiring, 1).retrying_every(Duration::from_millis(10));
        serve(&mut engine, &inbox, |msg| {
            let _ = posted.send(msg);
        });
    });
    assert!(commands.send(Command::Refresh).is_ok());
    let mut recovered = false;
    for _ in 0..10 {
        match out.recv_timeout(Duration::from_secs(3)) {
            Ok(Msg::Loaded { result: Ok(_), .. }) => {
                recovered = true;
                break;
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    assert!(commands.send(Command::Stop).is_ok());
    assert!(thread.join().is_ok());
    assert!(recovered);
}

#[test]
fn a_failure_of_another_worker_says_nothing_and_a_burst_says_it_once() {
    let mut state = State::new();
    let epoch = state.restart();
    let refused = |epoch| Msg::Failed {
        epoch,
        error: BluetoothError::Busy,
    };
    assert!(state.apply(refused(epoch + 1)).is_none());
    assert_eq!(state.apply(refused(epoch)), Some(BluetoothError::Busy));
    assert!(state.apply(refused(epoch)).is_none());
    let read = Msg::Loaded {
        epoch,
        applied: 0,
        result: Ok(BluetoothSnapshot::default()),
        watch: None,
    };
    assert!(state.apply(read).is_none());
    assert_eq!(state.apply(refused(epoch)), Some(BluetoothError::Busy));
}

#[test]
fn an_unanswered_edit_survives_an_older_read() {
    let mut bench = Bench::new().load();
    let epoch = bench.page.state.epoch;
    bench.click(power_key());
    // A read that started before the switch comes back first.
    let old = Msg::Loaded {
        epoch,
        applied: 0,
        result: Ok(scripted().state),
        watch: None,
    };
    bench.page.message(SectionMessage::Bluetooth(old));
    assert!(!bench.page.state().powered());
}

// The wiring: the window, the page and the worker's real thread.

fn wired(workers: &Workers) -> (Cuprita, Receiver<Message>) {
    let (posts, inbox) = channel();
    workers.connect_with(move || {
        let posts = posts.clone();
        Box::new(move |message| {
            let _ = posts.send(message);
        })
    });
    (Cuprita::with_workers(Mode::Fake, workers.clone()), inbox)
}

/// Waits for the next message of a worker and gives it to the window, as the
/// loop does.
fn deliver(app: &mut Cuprita, inbox: &Receiver<Message>) -> Option<Notice> {
    let message = inbox.recv_timeout(Duration::from_secs(3));
    assert!(message.is_ok(), "the worker said nothing: {message:?}");
    match message {
        Ok(Message::Section(msg)) => app.on_section_message(msg),
        _ => None,
    }
}

fn open_bluetooth(app: &mut Cuprita, inbox: &Receiver<Message>) {
    assert!(app.on_shortcut(Section::Bluetooth.shortcut_id()));
    deliver(app, inbox);
}

fn window_tree(app: &Cuprita) -> (Tree, ControlSurface) {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (880.0, 640.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), |cx| {
        celestina_app::App::view(app, cx)
    });
    (laid_window(view), surface)
}

fn laid_window(view: View) -> Tree {
    let mut tree = Tree::new(true, &Theme::dark());
    tree.apply(view, Instant::now());
    tree.layout_measured((880.0, 640.0), measure);
    tree
}

/// A click of the pointer over the middle of the node keyed `key`, as the
/// window's tree turns it into events.
fn pointer_click(tree: &mut Tree, key: Key) -> Vec<UiEvent> {
    let rect = rect_of(tree, key);
    let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let mut interaction = Interaction::new();
    let now = Instant::now();
    interaction.pointer(tree, &InputEvent::PointerMotion { x, y }, now);
    let mut events = interaction.pointer(
        tree,
        &InputEvent::PointerPress {
            x,
            y,
            button: 0x110,
            serial: 1,
        },
        now,
    );
    events.extend(interaction.pointer(
        tree,
        &InputEvent::PointerRelease {
            x,
            y,
            button: 0x110,
            serial: 2,
        },
        now,
    ));
    events
}

#[test]
fn selecting_bluetooth_starts_its_worker_and_the_answer_reaches_the_page() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    assert_eq!(workers.running(), 0);
    assert_eq!(app.page_status(), None);
    assert!(app.on_shortcut(Section::Bluetooth.shortcut_id()));
    // The worker, and nothing else: the agent's forwarder is its own thread.
    assert_eq!(workers.running(), 1);
    assert!(deliver(&mut app, &inbox).is_none());
    assert_eq!(
        app.page_status().as_deref(),
        Some(copy::connected_status(1).as_str())
    );
}

#[test]
fn a_mouse_click_on_a_devices_chevron_opens_its_menu_and_the_pick_reaches_the_page() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    open_bluetooth(&mut app, &inbox);
    let (mut tree, _surface) = window_tree(&app);
    let events = pointer_click(&mut tree, more_key(MOUSE));
    assert_eq!(events, [UiEvent::Click(more_key(MOUSE))]);
    let (anchor, items) = menu_of(app.on_event(events[0].clone()));
    assert_eq!(anchor, more_key(MOUSE));
    assert_eq!(items[0].label, copy::CONNECT);
    app.on_menu_picked(anchor, 0);
    deliver(&mut app, &inbox);
    // The mouse is connected: its row says so.
    let (tree, _surface) = window_tree(&app);
    assert!(tree.node_by_key(action_key(MOUSE)).is_some());
    assert_eq!(
        app.page_status().as_deref(),
        Some(copy::connected_status(2).as_str())
    );
}

#[test]
fn the_menu_key_reaches_the_page_through_the_window() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    open_bluetooth(&mut app, &inbox);
    assert_eq!(app.on_context_menu(), Reaction::No);
    app.on_focus(Some(row_key(MOUSE)));
    let (anchor, _) = menu_of(app.on_context_menu());
    assert_eq!(anchor, more_key(MOUSE));
    // The row is in the window's tree under the scope the page names.
    let (tree, _surface) = window_tree(&app);
    assert!(tree.node_by_key(devices_key()).is_some());
}

#[test]
fn a_pairing_runs_from_the_row_to_the_dialog_to_the_paired_device() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    open_bluetooth(&mut app, &inbox);
    let (mut tree, _surface) = window_tree(&app);
    let events = pointer_click(&mut tree, action_key(PHONE));
    assert_eq!(events, [UiEvent::Click(action_key(PHONE))]);
    assert_eq!(app.on_event(events[0].clone()), Reaction::Yes);
    // The worker's fake asks the agent; the question reaches the window.
    deliver(&mut app, &inbox);
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let dialog = surface.build(&look(&theme), &tree, Instant::now(), |cx| {
        app.modal_view(cx)
    });
    assert!(dialog.is_some(), "the dialog did not open");
    // Another section is selected, the dialog stays: a device may ask at any
    // time.
    assert!(app.on_shortcut(Section::Audio.shortcut_id()));
    let dialog = surface.build(&look(&theme), &tree, Instant::now(), |cx| {
        app.modal_view(cx)
    });
    assert!(
        dialog.is_some(),
        "a dialog follows the person to any section"
    );
    // The person agrees by mouse.
    let mut dialog_tree = laid(dialog.unwrap_or_else(|| celestina_ui::view::col(Key::STALE)));
    let events = pointer_click(&mut dialog_tree, pairing::confirm_key());
    assert_eq!(events, [UiEvent::Click(pairing::confirm_key())]);
    assert_eq!(app.on_event(events[0].clone()), Reaction::Yes);
    // The pairing ends and the read after it lists the phone as paired.
    for _ in 0..4 {
        if let Ok(Message::Section(msg)) = inbox.recv_timeout(Duration::from_millis(500)) {
            app.on_section_message(msg);
        }
    }
    assert!(app.on_shortcut(Section::Bluetooth.shortcut_id()));
    let texts = window_texts(&app);
    assert!(!texts.contains(&copy::NOT_PAIRED.to_owned()), "{texts:?}");
    assert!(
        !app.on_modal_dismissed(),
        "the dialog closed with the pairing"
    );
}

fn window_texts(app: &Cuprita) -> Vec<String> {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let view = surface.build(&look(&theme), &tree, Instant::now(), |cx| {
        celestina_app::App::view(app, cx)
    });
    shown_texts(&view)
}

#[test]
fn the_scan_stops_when_the_section_is_left() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    open_bluetooth(&mut app, &inbox);
    assert_eq!(app.on_event(UiEvent::Click(search_key())), Reaction::Yes);
    deliver(&mut app, &inbox);
    // Leaving for Audio tells the page, which stops the search at the
    // adapter: the worker reads again and the search is off.
    assert!(app.on_shortcut(Section::Audio.shortcut_id()));
    deliver(&mut app, &inbox);
    assert!(app.on_shortcut(Section::Bluetooth.shortcut_id()));
    deliver(&mut app, &inbox);
    let texts = window_texts(&app);
    assert!(texts.contains(&copy::SEARCH.to_owned()), "{texts:?}");
    assert!(!texts.contains(&copy::STOP_SEARCH.to_owned()), "{texts:?}");
}

#[test]
fn leaving_the_section_stops_the_search_at_the_backend() {
    let mut bench = Bench::new().load();
    bench.click(search_key());
    bench.pump();
    assert!(bench.page.state().discovering());
    bench.page.hidden();
    bench.pump();
    assert!(!bench.page.state().discovering());
    assert_eq!(bench.calls.discovering.load(Ordering::SeqCst), 2);
    // Nothing to stop: nothing is sent.
    bench.page.hidden();
    assert!(bench.inbox.try_recv().is_err());
}

#[test]
fn a_loop_that_does_not_run_is_not_a_busy_backend() {
    let mut page = Page::new(Mode::Fake, Workers::new());
    page.shown();
    assert_eq!(
        page.state().error(),
        Some(&BluetoothError::service_failed())
    );
}

#[test]
fn a_pairing_that_ends_closes_the_dialog_it_showed() {
    let mut bench = Bench::new().load();
    bench.page.pair(PHONE);
    // Not the phone's name: the snapshot cannot close it, only the end can.
    bench.ask(confirm("Some device"));
    let epoch = bench.page.state.epoch;
    // The end of another pairing leaves it alone.
    bench
        .page
        .message(SectionMessage::Bluetooth(Msg::PairEnded {
            epoch,
            address: MOUSE.to_owned(),
        }));
    assert!(bench.page.pairing().is_open());
    bench
        .page
        .message(SectionMessage::Bluetooth(Msg::PairEnded {
            epoch,
            address: PHONE.to_owned(),
        }));
    assert!(!bench.page.pairing().is_open());
    assert_eq!(bench.page.state().pairing(), None);
    // BlueZ is no longer waiting, so nothing is sent for the closed one.
    assert!(bench.answers().is_empty());
}

#[test]
fn every_icon_control_of_the_bluetooth_page_has_a_label() {
    let bench = Bench::new().load();
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let view = surface.build(&look(&theme), &tree, Instant::now(), |cx| {
        bench.page.view(cx)
    });
    let celestina_app::controls::IconLabels {
        labelled: found,
        unlabelled: missing,
    } = celestina_app::controls::icon_labels(&view);
    assert!(missing.is_empty(), "unlabelled: {missing:?}");
    // The adapter's switch, and an action on every device.
    assert!(found > 3, "only {found} labelled icon controls");
}
