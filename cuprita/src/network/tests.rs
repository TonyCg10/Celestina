//! The Red section against the scripted backend of `cuprita-core`: the page's
//! handlers and the worker's engine run in the test's thread, one `pump`
//! standing for the worker's turn. Every secret in here is the same plainly
//! fake string.

use std::{
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use celestina_app::{App, ControlSurface, Secret, SurfaceLook};
use celestina_app_pieces::{cancel_key, confirm_key};
use celestina_paint::Theme;
use celestina_ui::{Interaction, Key, Tree, UiEvent, View};
use celestina_wayland::{InputEvent, Modifiers};
use cuprita_core::{
    error::{join_failed_message, NetworkError},
    fake::FakeNetwork,
    model::{JoinFailure, NetworkSnapshot, NetworkState},
    network::Network,
};

use super::{
    airplane_key, disconnect_key, forget_key, join_key, password, retry_key, row_key, vpn_key,
    wifi_key,
    worker::{scripted, serve, Change, Command, Connection, Connector, Engine, Msg, Watcher},
    Alert, Link, Page, State, FIRST_READ_DEADLINE, FORGET_PREFIX,
};
use crate::{
    app::{Cuprita, Message},
    copy,
    fake::Mode,
    section::{Reaction, Section, SectionMessage, SectionView},
    worker::{Gate, Workers},
};
use celestina_app::controls::testing::{measure, rect_of, texts};

/// A secret that is plainly a test's, 8 to 63 characters long.
const TEST_SECRET: &str = "test-only-not-a-real-passphrase";

/// What a `Probe` backend was asked.
#[derive(Default)]
struct Calls {
    /// The network and the password the backend saw.
    connects: Mutex<Vec<(String, Option<String>)>>,
    rejoins: Mutex<Vec<(String, String)>>,
    forgets: Mutex<Vec<String>>,
    vpns: Mutex<Vec<(String, bool)>>,
}

/// The scripted backend that records, can be taken down as NetworkManager is
/// when it stops, and can refuse a password the way a join that fails later
/// does.
struct Probe {
    inner: FakeNetwork,
    calls: Arc<Calls>,
    down: Arc<AtomicBool>,
    wrong_password: Arc<AtomicBool>,
    say: Sender<Command>,
}

impl Probe {
    fn gone(&self) -> Result<(), NetworkError> {
        if self.down.load(Ordering::SeqCst) {
            Err(NetworkError::Unavailable)
        } else {
            Ok(())
        }
    }

    /// What the domain does with a passphrase: 8 to 63 bytes, or 64 hex
    /// digits.
    fn checked(password: &str) -> Result<(), NetworkError> {
        let hex = password.len() == 64 && password.bytes().all(|b| b.is_ascii_hexdigit());
        if (8..=63).contains(&password.len()) || hex {
            Ok(())
        } else {
            Err(NetworkError::invalid_passphrase())
        }
    }

    /// NetworkManager answers the call, and the join fails after it.
    fn join_fails_later(&mut self, id: &str) {
        let name = self
            .inner
            .state
            .networks
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.name.clone())
            .unwrap_or_default();
        self.inner.fail_join(id, JoinFailure::Secret);
        let _ = self.say.send(Command::Say(join_failed_message(&name)));
    }
}

impl Network for Probe {
    fn snapshot(&mut self) -> Result<NetworkSnapshot, NetworkError> {
        self.gone()?;
        self.inner.snapshot()
    }
    fn set_wifi_enabled(&mut self, on: bool) -> Result<(), NetworkError> {
        self.gone()?;
        self.inner.set_wifi_enabled(on)
    }
    fn set_airplane(&mut self, on: bool) -> Result<(), NetworkError> {
        self.gone()?;
        self.inner.set_airplane(on)
    }
    fn connect(&mut self, id: &str, password: Option<&str>) -> Result<(), NetworkError> {
        self.gone()?;
        self.calls
            .connects
            .lock()
            .map(|mut calls| calls.push((id.to_owned(), password.map(str::to_owned))))
            .map_err(|_| NetworkError::Busy)?;
        if let Some(password) = password {
            Probe::checked(password)?;
            if self.wrong_password.load(Ordering::SeqCst) {
                self.join_fails_later(id);
                return Ok(());
            }
        }
        self.inner.connect(id, password)
    }
    fn rejoin(&mut self, id: &str, password: &str) -> Result<(), NetworkError> {
        self.gone()?;
        self.calls
            .rejoins
            .lock()
            .map(|mut calls| calls.push((id.to_owned(), password.to_owned())))
            .map_err(|_| NetworkError::Busy)?;
        Probe::checked(password)?;
        if self.wrong_password.load(Ordering::SeqCst) {
            self.join_fails_later(id);
            return Ok(());
        }
        self.inner.rejoin(id, password)
    }
    fn disconnect(&mut self, id: &str) -> Result<(), NetworkError> {
        self.gone()?;
        self.inner.disconnect(id)
    }
    fn forget(&mut self, id: &str) -> Result<(), NetworkError> {
        self.gone()?;
        self.calls
            .forgets
            .lock()
            .map(|mut calls| calls.push(id.to_owned()))
            .map_err(|_| NetworkError::Busy)?;
        self.inner.forget(id)
    }
    fn set_vpn_active(&mut self, id: &str, on: bool) -> Result<(), NetworkError> {
        self.gone()?;
        self.calls
            .vpns
            .lock()
            .map(|mut calls| calls.push((id.to_owned(), on)))
            .map_err(|_| NetworkError::Busy)?;
        self.inner.set_vpn_active(id, on)
    }
}

/// A watcher the tests can count: alive until dropped.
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

/// A page, its worker's engine and the channel between them.
struct Bench {
    page: Page,
    engine: Engine,
    inbox: Receiver<Command>,
    calls: Arc<Calls>,
    down: Arc<AtomicBool>,
    wrong_password: Arc<AtomicBool>,
    connects: Arc<AtomicUsize>,
    /// Watchers alive now.
    watching: Arc<AtomicUsize>,
    /// While set, the watcher cannot start.
    watch_fails: Arc<AtomicBool>,
}

impl Bench {
    fn new() -> Bench {
        let (commands, inbox) = channel();
        let calls = Arc::new(Calls::default());
        let down = Arc::new(AtomicBool::new(false));
        let wrong_password = Arc::new(AtomicBool::new(false));
        let connects = Arc::new(AtomicUsize::new(0));
        let watching = Arc::new(AtomicUsize::new(0));
        let watch_fails = Arc::new(AtomicBool::new(false));
        let connect: Connector = {
            let (calls, down, wrong) = (
                Arc::clone(&calls),
                Arc::clone(&down),
                Arc::clone(&wrong_password),
            );
            let (connects, watching, watch_fails) = (
                Arc::clone(&connects),
                Arc::clone(&watching),
                Arc::clone(&watch_fails),
            );
            Box::new(move |wake| {
                connects.fetch_add(1, Ordering::SeqCst);
                Ok(Connection {
                    backend: Box::new(Probe {
                        inner: scripted(),
                        calls: Arc::clone(&calls),
                        down: Arc::clone(&down),
                        wrong_password: Arc::clone(&wrong),
                        say: wake.clone(),
                    }),
                    watcher: if watch_fails.load(Ordering::SeqCst) {
                        Watcher::Failed(NetworkError::Unavailable)
                    } else {
                        Watcher::Running(Box::new(Guard::new(&watching)))
                    },
                })
            })
        };
        let engine = Engine::new(connect, commands.clone(), 1);
        Bench {
            page: Page::linked(Link::new(commands), 1),
            engine,
            inbox,
            calls,
            down,
            wrong_password,
            connects,
            watching,
            watch_fails,
        }
    }

    /// The worker's turn: runs what the page sent and gives the answers back.
    /// What the window says in notices comes out.
    fn pump(&mut self) -> Vec<Alert> {
        let batch: Vec<Command> = self.inbox.try_iter().collect();
        if batch.is_empty() {
            return Vec::new();
        }
        let mut alerts = Vec::new();
        for msg in self.engine.run(batch) {
            if let Some(alert) = self.page.state.apply(msg) {
                alerts.push(alert);
            }
        }
        alerts
    }

    /// The first read, as `shown` asks for it.
    fn load(mut self) -> Bench {
        self.page.send(Command::Refresh);
        self.pump();
        self
    }

    fn press(&mut self, key: Key) -> Reaction {
        self.page.handle(&UiEvent::Click(key))
    }

    /// Types into the open dialog's real field, key by key, as the host
    /// hands the keys of the focused field to it.
    fn type_in(&mut self, text: &str) {
        let input = self.page.password_input();
        assert!(input.is_some(), "no dialog is open");
        if let Some(input) = input {
            for c in text.chars() {
                input.type_key(InputEvent::Key {
                    keysym: u32::from(c),
                    code: 0,
                    utf8: Some(c.to_string()),
                    modifiers: Modifiers::default(),
                    pressed: true,
                    serial: 0,
                });
            }
        }
    }

    /// Whether the open dialog's real field holds nothing.
    fn field_empty(&mut self) -> bool {
        self.page
            .password_input()
            .is_some_and(|input| input.is_empty())
    }

    fn connects_seen(&self) -> Vec<(String, Option<String>)> {
        self.calls
            .connects
            .lock()
            .map(|calls| calls.clone())
            .unwrap_or_default()
    }
}

fn look(theme: &Theme) -> SurfaceLook<'_> {
    SurfaceLook {
        theme,
        size: (720.0, 900.0),
        text_scale: 1.0,
        reduced_motion: true,
    }
}

/// The page laid out in a 720 by 900 window.
fn laid_out(page: &Page) -> (Tree, ControlSurface) {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let mut tree = Tree::new(true, &theme);
    let view = surface.build(&look(&theme), &tree, Instant::now(), |cx| page.view(cx));
    tree.apply(view, Instant::now());
    tree.layout_measured((720.0, 900.0), measure);
    (tree, surface)
}

fn shown_texts(page: &Page) -> Vec<String> {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let view = surface.build(&look(&theme), &tree, Instant::now(), |cx| page.view(cx));
    let mut out = Vec::new();
    texts(&view, &mut out);
    out
}

/// The dialog's content, as the window shows it.
fn dialog_view(page: &Page) -> Option<View> {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    surface.build(&look(&theme), &tree, Instant::now(), |cx| page.modal(cx))
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

// The plan's tests.

#[test]
fn joining_an_open_network_needs_no_dialog() {
    let mut bench = Bench::new().load();
    assert_eq!(bench.press(join_key("open-cafe")), Reaction::Yes);
    assert!(!bench.page.dialog_open());
    // The row shows it is connecting until the answer.
    assert_eq!(
        bench.page.state().network("open-cafe").map(|n| n.state),
        Some(NetworkState::Connecting)
    );
    assert!(bench.pump().is_empty());
    assert_eq!(bench.connects_seen(), vec![("open-cafe".to_owned(), None)]);
    assert_eq!(
        bench.page.state().network("open-cafe").map(|n| n.state),
        Some(NetworkState::Connected)
    );
}

#[test]
fn joining_a_secured_network_opens_the_password_dialog() {
    let mut bench = Bench::new().load();
    assert_eq!(bench.press(join_key("guest-wifi")), Reaction::Yes);
    assert!(bench.page.dialog_open());
    // Nothing went to the worker.
    assert!(bench.pump().is_empty());
    assert!(bench.connects_seen().is_empty());
    let dialog = dialog_view(&bench.page);
    assert!(dialog.is_some());
    let mut shown = Vec::new();
    if let Some(dialog) = &dialog {
        texts(dialog, &mut shown);
    }
    for wanted in [
        copy::password_title("Guest Net"),
        copy::PASSWORD_HINT.to_owned(),
        copy::CANCEL.to_owned(),
        copy::CONNECT.to_owned(),
    ] {
        assert!(shown.contains(&wanted), "{wanted}: {shown:?}");
    }
    // A saved network joins with the profile it has, with no dialog.
    let mut bench = Bench::new().load();
    bench.press(join_key("home-wifi"));
    assert!(!bench.page.dialog_open());
    // An enterprise network is refused by the domain, with a sentence.
    bench.press(join_key("campus-wifi"));
    assert!(!bench.page.dialog_open());
}

#[test]
fn connect_is_disabled_until_8_to_63_characters() {
    let mut bench = Bench::new().load();
    bench.press(join_key("guest-wifi"));
    let connect_enabled = |page: &Page| {
        dialog_view(page)
            .and_then(|view| find(&view, password::connect_key()).map(|node| node.interactive))
    };
    assert_eq!(connect_enabled(&bench.page), Some(false));
    bench.type_in("1234567");
    // Seven characters: the hint shows, Connect waits, a press does nothing.
    assert_eq!(connect_enabled(&bench.page), Some(false));
    assert!(bench.page.dialog.as_ref().is_some_and(|d| d.hint_shown()));
    bench.press(password::connect_key());
    assert!(bench.page.dialog_open());
    assert!(bench.pump().is_empty());
    assert!(bench.connects_seen().is_empty());
    bench.type_in("8");
    assert_eq!(connect_enabled(&bench.page), Some(true));
    assert!(bench.page.dialog.as_ref().is_some_and(|d| !d.hint_shown()));
    // The domain counts bytes: 8 to 63 of any content, or 64 hex digits.
    // Every case below is what `check_psk` answers, so Connect never opens
    // a dialog the domain then refuses.
    for (text, enabled) in [
        ("x".repeat(63), true),
        ("x".repeat(64), false),
        ("x".repeat(70), false),
        ("\u{f1}".repeat(31), true),
        ("\u{f1}".repeat(32), false),
        ("a1".repeat(32), true),
        (format!("{}g", "a".repeat(63)), false),
    ] {
        let mut bench = Bench::new().load();
        bench.press(join_key("guest-wifi"));
        bench.type_in(&text);
        assert_eq!(connect_enabled(&bench.page), Some(enabled), "{text:?}");
        assert!(bench
            .page
            .dialog
            .as_ref()
            .is_some_and(|d| d.hint_shown() != enabled));
        if enabled {
            bench.press(password::connect_key());
            assert!(!bench.page.dialog_open());
            assert!(bench.pump().is_empty(), "{text:?}");
        } else {
            bench.press(password::connect_key());
            assert!(bench.page.dialog_open());
            assert!(bench.connects_seen().is_empty());
        }
    }
}

#[test]
fn enter_on_a_valid_secret_joins_and_closes_the_dialog() {
    let mut bench = Bench::new().load();
    bench.press(join_key("guest-wifi"));
    bench.type_in(TEST_SECRET);
    // Enter in the field reaches the page as an activation of the field.
    assert_eq!(
        bench.page.handle(&UiEvent::Activate(password::field_key())),
        Reaction::Yes
    );
    assert!(!bench.page.dialog_open());
    assert!(bench.pump().is_empty());
    assert_eq!(
        bench.connects_seen(),
        vec![("guest-wifi".to_owned(), Some(TEST_SECRET.to_owned()))]
    );
    assert_eq!(
        bench.page.state().network("guest-wifi").map(|n| n.state),
        Some(NetworkState::Connected)
    );
}

#[test]
fn the_secret_is_wiped_when_the_keyboard_leaves_the_window() {
    let mut bench = Bench::new().load();
    bench.press(join_key("guest-wifi"));
    // The toolkit wipes the secret of the focused field when the keyboard
    // leaves, and only that one: the dialog's one focusable node must be the
    // field, so no button can hold the focus away from it.
    let mut focusable = Vec::new();
    if let Some(dialog) = dialog_view(&bench.page) {
        password::focusable_keys(&dialog, &mut focusable);
    }
    assert_eq!(focusable, vec![password::field_key()]);
    // The pointer still answers the buttons.
    let enabled = dialog_view(&bench.page)
        .and_then(|view| find(&view, password::cancel_key()).map(|node| node.interactive));
    assert_eq!(enabled, Some(true));
    // `wipe` empties the real field, not a copy of it.
    bench.type_in(TEST_SECRET);
    assert!(!bench.field_empty());
    assert!(bench.page.dialog.as_ref().is_some_and(|d| d.connectable()));
    if let Some(dialog) = bench.page.dialog.as_mut() {
        dialog.wipe();
    }
    assert!(bench.field_empty());
    // So does the keyboard leaving, which the host delivers to the focused
    // field: the field's own handler clears the secret.
    bench.type_in(TEST_SECRET);
    assert!(!bench.field_empty());
    if let Some(input) = bench.page.password_input() {
        input.type_key(InputEvent::FocusLost);
    }
    assert!(bench.field_empty());
    // A wiped field leaves the dialog open with Connect off.
    assert!(bench.page.dialog_open());
    assert!(bench.page.dialog.as_ref().is_some_and(|d| !d.connectable()));
    assert!(bench
        .page
        .dialog
        .as_mut()
        .is_some_and(|d| d.take().is_none()));
    assert!(bench.pump().is_empty());
    assert!(bench.connects_seen().is_empty());
}

#[test]
fn cancel_escape_and_leaving_the_section_wipe_and_close() {
    for close in 0..4 {
        let mut bench = Bench::new().load();
        bench.press(join_key("guest-wifi"));
        bench.type_in(TEST_SECRET);
        match close {
            0 => assert_eq!(bench.press(password::cancel_key()), Reaction::Yes),
            1 => assert_eq!(bench.page.handle(&UiEvent::Escape), Reaction::Yes),
            2 => assert_eq!(bench.page.dismiss_modal(), Reaction::Yes),
            _ => bench.page.hidden(),
        }
        assert!(!bench.page.dialog_open(), "way {close}");
        assert!(bench.page.secret(password::field_key()).is_none());
        assert!(bench.pump().is_empty());
        assert!(bench.connects_seen().is_empty(), "way {close}");
    }
}

#[test]
fn the_secret_never_appears_in_a_message_a_log_or_a_debug_print() {
    let secret = Secret::new();
    let mut secret = secret;
    for c in TEST_SECRET.chars() {
        assert!(secret.push(c).is_ok());
    }
    let joined = password::JoinSecret::from_secret(secret);
    assert_eq!(joined.as_ref().and_then(|s| s.as_str()), Some(TEST_SECRET));
    let commands = [
        Command::Join {
            seq: 1,
            id: "guest-wifi".to_owned(),
            rejoin: false,
            secret: joined,
        },
        Command::Change {
            seq: 2,
            change: Change::Wifi(true),
        },
        Command::Say("said".to_owned()),
        Command::Refresh,
    ];
    for command in &commands {
        let printed = format!("{command:?}");
        assert!(!printed.contains(TEST_SECRET), "{printed}");
        assert!(!printed.contains("only-not"), "{printed}");
    }
    assert!(format!("{:?}", commands[0]).contains("redacted"));

    // Everything a whole join round sends or shows, secret included, prints
    // without it: the worker's messages, the page's state and the notices.
    let mut bench = Bench::new().load();
    bench.wrong_password.store(true, Ordering::SeqCst);
    bench.press(join_key("guest-wifi"));
    bench.type_in(TEST_SECRET);
    bench.press(password::connect_key());
    let batch: Vec<Command> = bench.inbox.try_iter().collect();
    for command in &batch {
        assert!(!format!("{command:?}").contains(TEST_SECRET));
    }
    let mut printed = String::new();
    for msg in bench.engine.run(batch) {
        printed += &format!("{msg:?}");
        if let Some(alert) = bench.page.state.apply(msg) {
            printed += &format!("{alert:?}");
        }
    }
    // The notice the backend sent outside the command arrives with the next
    // batch.
    for msg in bench.engine.run(bench.inbox.try_iter().collect()) {
        printed += &format!("{msg:?}");
    }
    printed += &format!("{:?}", bench.page.state());
    printed += &shown_texts(&bench.page).join("|");
    assert!(!printed.contains(TEST_SECRET), "{printed}");
    assert!(!printed.contains("only-not"), "{printed}");
    // The backend did get it, by value, inside the call.
    assert_eq!(
        bench.connects_seen(),
        vec![("guest-wifi".to_owned(), Some(TEST_SECRET.to_owned()))]
    );
}

#[test]
fn a_wrong_password_shows_the_error_in_the_card_and_a_notice() {
    let mut bench = Bench::new().load();
    bench.wrong_password.store(true, Ordering::SeqCst);
    bench.press(join_key("guest-wifi"));
    bench.type_in(TEST_SECRET);
    bench.press(password::connect_key());
    // The call returns at once; the join fails after it, and the backend says
    // so in the next batch.
    assert!(bench.pump().is_empty());
    let alerts = bench.pump();
    assert_eq!(alerts, vec![Alert::Said(join_failed_message("Guest Net"))]);
    // The card marks the row.
    let row = bench.page.state().network("guest-wifi");
    assert_eq!(row.map(|n| n.state), Some(NetworkState::Failed));
    assert_eq!(
        bench.page.state().join_failure("guest-wifi"),
        Some(JoinFailure::Secret)
    );
    assert!(shown_texts(&bench.page)
        .iter()
        .any(|t| t.starts_with(copy::state_label(NetworkState::Failed))));
    // The notice is the window's: it comes out of the page's message.
    let notice = bench.page.message(SectionMessage::Network(Msg::Said {
        epoch: 1,
        text: join_failed_message("Guest Net"),
    }));
    assert_eq!(
        notice.map(|n| n.text),
        Some(join_failed_message("Guest Net"))
    );
    // Trying again asks for the password again.
    bench.press(join_key("guest-wifi"));
    assert!(bench.page.dialog_open());
}

#[test]
fn a_saved_network_whose_secret_was_wrong_enters_it_again_into_its_profile() {
    let mut bench = Bench::new().load();
    bench.page.send(Command::Refresh);
    // The saved network's join failed on its secret.
    if let Some(snapshot) = bench.page.state.snapshot.as_mut() {
        snapshot
            .join_failures
            .push(("home-wifi".to_owned(), JoinFailure::Secret));
    }
    bench.press(join_key("home-wifi"));
    assert!(bench.page.dialog_open());
    bench.type_in(TEST_SECRET);
    bench.press(password::connect_key());
    bench.pump();
    let rejoins = bench
        .calls
        .rejoins
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    assert_eq!(
        rejoins,
        vec![("home-wifi".to_owned(), TEST_SECRET.to_owned())]
    );
    assert!(bench.connects_seen().is_empty());
}

#[test]
fn forget_removes_the_saved_network() {
    let mut bench = Bench::new().load();
    let known = |bench: &Bench| bench.page.state().network("home-wifi").map(|n| n.known);
    assert_eq!(known(&bench), Some(true));
    let (tree, _) = laid_out(&bench.page);
    assert!(rect_of(&tree, forget_key("home-wifi")).w > 0.0);
    assert_eq!(bench.press(forget_key("home-wifi")), Reaction::Yes);
    assert_eq!(bench.press(confirm_key(FORGET_PREFIX)), Reaction::Yes);
    assert!(bench.pump().is_empty());
    assert_eq!(known(&bench), Some(false));
    let forgets = bench
        .calls
        .forgets
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    assert_eq!(forgets, vec!["home-wifi".to_owned()]);
    // An open network that is not saved has no forget button.
    let (tree, _) = laid_out(&bench.page);
    assert!(tree.node_by_key(forget_key("home-wifi")).is_none());
    assert!(tree.node_by_key(forget_key("open-cafe")).is_none());
}

#[test]
fn forgetting_a_network_asks_first() {
    let mut bench = Bench::new().load();
    let forgets = |bench: &Bench| bench.calls.forgets.lock().map(|c| c.len()).ok();
    bench.press(forget_key("home-wifi"));
    assert!(bench.page.modal_open());
    bench.pump();
    assert_eq!(forgets(&bench), Some(0));
    // Cancel closes it, and Escape too; neither forgets.
    bench.press(cancel_key(FORGET_PREFIX));
    assert!(!bench.page.modal_open());
    bench.press(forget_key("home-wifi"));
    assert_eq!(bench.page.dismiss_modal(), Reaction::Yes);
    bench.pump();
    assert_eq!(forgets(&bench), Some(0));
    bench.press(forget_key("home-wifi"));
    bench.press(confirm_key(FORGET_PREFIX));
    bench.pump();
    assert_eq!(forgets(&bench), Some(1));
}

#[test]
fn vpn_row_has_its_own_switch() {
    let mut bench = Bench::new().load();
    assert!(shown_texts(&bench.page).iter().any(|t| t == "Office"));
    let (tree, _) = laid_out(&bench.page);
    assert!(rect_of(&tree, vpn_key("office-vpn")).w > 0.0);
    assert_eq!(bench.press(vpn_key("office-vpn")), Reaction::Yes);
    // Shown on before the worker answers, and still on after it.
    let state = |bench: &Bench| bench.page.state().network("office-vpn").map(|n| n.state);
    assert_eq!(state(&bench), Some(NetworkState::Connected));
    assert!(bench.pump().is_empty());
    assert_eq!(state(&bench), Some(NetworkState::Connected));
    bench.press(vpn_key("office-vpn"));
    assert_eq!(state(&bench), Some(NetworkState::Disconnected));
    bench.pump();
    let vpns = bench
        .calls
        .vpns
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    assert_eq!(
        vpns,
        vec![
            ("office-vpn".to_owned(), true),
            ("office-vpn".to_owned(), false)
        ]
    );
    // The VPN is not in the list of networks.
    assert!(bench
        .page
        .state()
        .others()
        .iter()
        .all(|n| n.id != "office-vpn"));
}

#[test]
fn scan_results_update_in_place_without_losing_the_focused_row() {
    let bench = Bench::new().load();
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let mut tree = Tree::new(true, &theme);
    let build = |page: &Page, tree: &Tree| {
        surface.build(&look(&theme), tree, Instant::now(), |cx| page.view(cx))
    };
    let view = build(&bench.page, &tree);
    tree.apply(view, Instant::now());
    tree.layout_measured((720.0, 900.0), measure);
    let focused_row = row_key("home-wifi");
    assert!(Interaction::new().focus_key(&mut tree, focused_row));
    let order = |page: &Page| {
        page.state()
            .others()
            .into_iter()
            .map(|n| n.id)
            .collect::<Vec<_>>()
    };
    let before = order(&bench.page);

    // A scan: a stronger network appears above the focused one and the
    // focused one's signal changes.
    let mut bench = bench;
    let mut scanned = scripted();
    scanned.state.networks.push(cuprita_core::model::Network {
        id: "new-ap".to_owned(),
        kind: cuprita_core::model::NetworkKind::Wifi,
        name: "Scanned".to_owned(),
        state: NetworkState::Disconnected,
        signal: Some(99),
        security: cuprita_core::model::Security::Psk,
        known: true,
        address: None,
    });
    for row in &mut scanned.state.networks {
        if row.id == "home-wifi" {
            row.signal = Some(10);
        }
    }
    let result = scanned.snapshot();
    let alert = bench.page.state.apply(Msg::Loaded {
        epoch: 1,
        applied: 0,
        result,
        watch: None,
    });
    assert!(alert.is_none());
    assert_ne!(order(&bench.page), before, "the list did not change");

    let view = build(&bench.page, &tree);
    tree.apply(view, Instant::now());
    tree.layout_measured((720.0, 900.0), measure);
    let focused = tree.highlight().focused.map(|id| tree.key_of(id));
    assert_eq!(focused, Some(focused_row));
    assert!(rect_of(&tree, row_key("new-ap")).w > 0.0);
}

// The section as a window drives it.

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

fn deliver(app: &mut Cuprita, inbox: &Receiver<Message>) -> Option<celestina_app::Notice> {
    let message = inbox.recv_timeout(Duration::from_secs(3));
    assert!(message.is_ok(), "the worker said nothing: {message:?}");
    match message {
        Ok(Message::Section(msg)) => app.on_section_message(msg),
        _ => None,
    }
}

#[test]
fn the_window_opens_on_red_and_its_first_frame_starts_the_worker() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    assert_eq!(app.section(), Section::Network);
    assert_eq!(workers.running(), 0);
    // The first frame is the page's first sight of the loop.
    assert!(app.on_tick(Instant::now()));
    assert_eq!(workers.running(), 1);
    assert!(deliver(&mut app, &inbox).is_none());
    assert_eq!(app.page_status().as_deref(), Some("Conectado a Ethernet"));
}

#[test]
fn a_click_and_an_activation_reach_the_page_and_its_worker() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    app.on_tick(Instant::now());
    deliver(&mut app, &inbox);
    // The mouse: a click on the airplane switch.
    assert_eq!(app.on_event(UiEvent::Click(airplane_key())), Reaction::Yes);
    assert!(deliver(&mut app, &inbox).is_none());
    assert_eq!(app.page_status().as_deref(), Some(copy::AIRPLANE_STATUS));
    // The keyboard: Space or Enter activates it back.
    assert_eq!(
        app.on_event(UiEvent::Activate(airplane_key())),
        Reaction::Yes
    );
    deliver(&mut app, &inbox);
    assert_eq!(app.page_status().as_deref(), Some("Conectado a Ethernet"));
    // A row of the list, by click on its button and by Enter on the row.
    assert_eq!(
        app.on_event(UiEvent::Click(join_key("open-cafe"))),
        Reaction::Yes
    );
    deliver(&mut app, &inbox);
    assert_eq!(
        app.on_event(UiEvent::Activate(row_key("open-cafe"))),
        Reaction::Yes
    );
    deliver(&mut app, &inbox);
}

#[test]
fn the_window_reaches_the_dialogs_field_and_escape_closes_it() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    app.on_tick(Instant::now());
    deliver(&mut app, &inbox);
    assert!(App::secret(&mut app, password::field_key()).is_none());
    assert_eq!(
        app.on_event(UiEvent::Click(join_key("guest-wifi"))),
        Reaction::Yes
    );
    assert!(App::secret(&mut app, password::field_key()).is_some());
    assert!(App::secret(&mut app, Key::named("other")).is_none());
    assert_eq!(app.on_event(UiEvent::Escape), Reaction::Yes);
    assert!(App::secret(&mut app, password::field_key()).is_none());
}

#[test]
fn leaving_red_for_another_section_wipes_and_closes_the_dialog() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    app.on_tick(Instant::now());
    deliver(&mut app, &inbox);
    app.on_event(UiEvent::Click(join_key("guest-wifi")));
    assert!(App::secret(&mut app, password::field_key()).is_some());
    assert!(app.select(Section::Audio));
    assert!(app.select(Section::Network));
    assert!(App::secret(&mut app, password::field_key()).is_none());
}

// A backend that goes away and comes back.

#[test]
fn network_manager_down_mid_session_shows_the_error_card_and_a_retry_recovers() {
    let mut bench = Bench::new().load();
    bench.down.store(true, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert_eq!(bench.page.state().error(), Some(&NetworkError::Unavailable));
    let (tree, _) = laid_out(&bench.page);
    assert!(tree.node_by_key(retry_key()).is_some(), "no retry button");
    let (title, _) = copy::network_failure(&NetworkError::Unavailable);
    assert!(shown_texts(&bench.page).contains(&title));
    assert_eq!(
        bench.page.status().as_deref(),
        Some(copy::NETWORK_UNAVAILABLE_STATUS)
    );
    // It comes back and the person presses the button.
    bench.down.store(false, Ordering::SeqCst);
    assert_eq!(bench.press(retry_key()), Reaction::Yes);
    assert!(bench.page.state().loading());
    bench.pump();
    assert!(bench.page.state().error().is_none());
    assert_eq!(
        bench.page.state().connection().map(|n| n.id),
        Some("wired".to_owned())
    );
}

#[test]
fn a_join_to_a_backend_that_went_away_says_so_and_keeps_no_secret() {
    let mut bench = Bench::new().load();
    bench.press(join_key("guest-wifi"));
    bench.type_in(TEST_SECRET);
    bench.down.store(true, Ordering::SeqCst);
    bench.press(password::connect_key());
    assert!(!bench.page.dialog_open());
    let alerts = bench.pump();
    assert_eq!(alerts, vec![Alert::Failed(NetworkError::Unavailable)]);
    assert_eq!(bench.page.state().error(), Some(&NetworkError::Unavailable));
    assert!(bench.connects_seen().is_empty());
}

#[test]
fn a_worker_that_is_gone_turns_the_page_to_its_error_and_drops_the_secret() {
    let mut bench = Bench::new().load();
    let (dead, gone) = channel();
    drop(gone);
    bench.page.link = Some(Link::new(dead));
    bench.press(join_key("guest-wifi"));
    bench.type_in(TEST_SECRET);
    bench.press(password::connect_key());
    assert!(!bench.page.dialog_open());
    assert_eq!(bench.page.state().error(), Some(&NetworkError::Unavailable));
    bench.press(retry_key());
    assert!(bench.page.state().error().is_some());
}

#[test]
fn a_failed_read_rebuilds_the_connection_and_its_watcher() {
    let mut bench = Bench::new().load();
    assert_eq!(bench.connects.load(Ordering::SeqCst), 1);
    assert_eq!(bench.watching.load(Ordering::SeqCst), 1);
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
    assert_eq!(bench.connects.load(Ordering::SeqCst), 2);
    assert_eq!(bench.watching.load(Ordering::SeqCst), 1);
}

#[test]
fn a_watcher_that_cannot_start_is_reported_and_tried_again() {
    let bench = Bench::new();
    bench.watch_fails.store(true, Ordering::SeqCst);
    let mut bench = bench.load();
    assert!(bench.page.state().error().is_none());
    assert_eq!(
        bench.page.state().watch_error(),
        Some(&NetworkError::Unavailable)
    );
    assert!(bench.engine.degraded());
    bench.watch_fails.store(false, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert_eq!(bench.page.state().watch_error(), None);
    assert_eq!(bench.watching.load(Ordering::SeqCst), 1);
}

#[test]
fn a_degraded_worker_tries_again_by_itself() {
    let (commands, inbox) = channel();
    let (posted, out) = channel();
    let wake = commands.clone();
    let tries = Arc::new(AtomicUsize::new(0));
    let thread = thread::spawn(move || {
        let connect: Connector = Box::new(move |_| {
            if tries.fetch_add(1, Ordering::SeqCst) < 2 {
                return Err(NetworkError::Unavailable);
            }
            Ok(Connection {
                backend: Box::new(scripted()),
                watcher: Watcher::Absent,
            })
        });
        let mut engine = Engine::new(connect, wake, 1).retrying_every(Duration::from_millis(10));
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
fn a_worker_thread_that_dies_turns_the_page_to_its_error() {
    let (commands, inbox) = channel();
    let (posted, out) = channel();
    let wake = commands.clone();
    let thread = thread::spawn(move || {
        let connect: Connector =
            Box::new(|_| std::panic::resume_unwind(Box::new("a backend that fails")));
        let mut engine = Engine::new(connect, wake, 1);
        serve(&mut engine, &inbox, |msg| {
            let _ = posted.send(msg);
        });
    });
    assert!(commands.send(Command::Refresh).is_ok());
    let lost = out.recv_timeout(Duration::from_secs(3));
    assert!(thread.join().is_err());
    let mut page = Page::linked(Link::new(commands), 1);
    assert!(matches!(lost, Ok(Msg::Lost { epoch: 1 })), "{lost:?}");
    if let Ok(msg) = lost {
        page.state.apply(msg);
    }
    assert_eq!(page.state().error(), Some(&NetworkError::Unavailable));
    let (tree, _) = laid_out(&page);
    assert!(rect_of(&tree, retry_key()).w > 0.0);
}

#[test]
fn the_first_read_that_never_comes_ends_in_an_error_with_retry() {
    let mut bench = Bench::new();
    let t0 = Instant::now();
    assert!(bench.page.tick(t0));
    assert!(bench.page.state().loading());
    assert!(!bench.page.tick(t0 + FIRST_READ_DEADLINE));
    assert_eq!(bench.page.state().error(), Some(&NetworkError::Unavailable));
    bench.press(retry_key());
    assert!(bench.page.state().loading());
    bench.pump();
    assert!(bench.page.state().error().is_none());
}

#[test]
fn a_failure_of_another_worker_says_nothing_and_a_burst_says_it_once() {
    let mut state = State::new();
    let epoch = state.restart();
    let refused = |epoch| Msg::Failed {
        epoch,
        error: NetworkError::Denied,
    };
    assert!(state.apply(refused(epoch + 1)).is_none());
    assert_eq!(
        state.apply(refused(epoch)),
        Some(Alert::Failed(NetworkError::Denied))
    );
    assert!(state.apply(refused(epoch)).is_none());
    // A good read re-arms the notice.
    let read = Msg::Loaded {
        epoch,
        applied: 0,
        result: FakeNetwork::scripted().snapshot(),
        watch: None,
    };
    assert!(state.apply(read).is_none());
    assert_eq!(
        state.apply(refused(epoch)),
        Some(Alert::Failed(NetworkError::Denied))
    );
    // What the backend says on its own counts only for its own worker.
    let said = |epoch| Msg::Said {
        epoch,
        text: "x".to_owned(),
    };
    assert!(state.apply(said(epoch + 1)).is_none());
    assert_eq!(state.apply(said(epoch)), Some(Alert::Said("x".to_owned())));
}

#[test]
fn the_wifi_switch_is_off_in_airplane_mode_and_hides_the_wifi_rows() {
    let mut bench = Bench::new().load();
    assert!(bench
        .page
        .state()
        .others()
        .iter()
        .any(|n| n.id == "home-wifi"));
    bench.press(wifi_key());
    // Shown off before the worker answers, and the radios' rows go.
    assert!(!bench.page.state().wifi_on());
    assert!(bench
        .page
        .state()
        .others()
        .iter()
        .all(|n| n.id != "home-wifi"));
    bench.pump();
    assert!(!bench.page.state().wifi_on());
    assert_eq!(bench.press(disconnect_key()), Reaction::Yes);
    bench.pump();
    assert!(bench.page.state().connection().is_none());
    assert_eq!(bench.page.status().as_deref(), Some(copy::NO_CONNECTION));
}

#[test]
fn the_gate_still_bounds_the_running_workers() {
    let gate = Gate::new(1);
    let first = gate.enter();
    assert!(first.is_some());
    assert!(gate.enter().is_none());
}

#[test]
fn an_error_closes_the_dialog_and_wipes_its_field() {
    for lost in [true, false] {
        let mut bench = Bench::new().load();
        bench.press(join_key("guest-wifi"));
        bench.type_in(TEST_SECRET);
        assert!(!bench.field_empty());
        if lost {
            // The worker dies with the dialog open.
            let epoch = bench.page.state.epoch;
            bench
                .page
                .message(SectionMessage::Network(Msg::Lost { epoch }));
        } else {
            // The read fails after the deadline passes, with nothing read.
            bench.page.state.snapshot = None;
            bench.page.tick(Instant::now() + FIRST_READ_DEADLINE * 2);
            bench.page.tick(Instant::now() + FIRST_READ_DEADLINE * 4);
        }
        assert!(bench.page.state().error().is_some(), "lost: {lost}");
        assert!(!bench.page.dialog_open(), "lost: {lost}");
        assert!(bench.page.password_input().is_none());
    }
}

#[test]
fn one_failed_read_keeps_the_dialog_and_what_was_typed() {
    let mut bench = Bench::new().load();
    bench.press(join_key("guest-wifi"));
    bench.type_in(TEST_SECRET);
    let epoch = bench.page.state.epoch;
    bench.page.message(SectionMessage::Network(Msg::Loaded {
        epoch,
        applied: 0,
        result: Err(NetworkError::Unavailable),
        watch: None,
    }));
    assert!(bench.page.state().error().is_some());
    assert!(bench.page.dialog_open());
    assert!(!bench.field_empty());
    // The next good read takes the error away and the person can connect.
    bench.page.send(Command::Refresh);
    bench.pump();
    assert!(bench.page.state().error().is_none());
    assert!(bench.page.dialog.as_ref().is_some_and(|d| d.connectable()));
    // The worker lost for good does close it.
    let epoch = bench.page.state.epoch;
    bench
        .page
        .message(SectionMessage::Network(Msg::Lost { epoch }));
    assert!(!bench.page.dialog_open());
}

/// The built view of the page, as the window draws it.
fn built(page: &Page) -> View {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    surface.build(&look(&theme), &tree, Instant::now(), |cx| page.view(cx))
}

#[test]
fn every_icon_control_of_the_network_page_has_a_label() {
    let bench = Bench::new().load();
    let celestina_app::controls::IconLabels {
        labelled: found,
        unlabelled: missing,
    } = celestina_app::controls::icon_labels(&built(&bench.page));
    assert!(missing.is_empty(), "unlabelled: {missing:?}");
    // The Wi-Fi switch, and a join or leave control on every row.
    assert!(found > 2, "only {found} labelled icon controls");
}

#[test]
fn the_wifi_switch_says_why_it_is_off_in_airplane_mode() {
    let mut bench = Bench::new().load();
    let (tree, _) = laid_out(&bench.page);
    assert_eq!(
        tree.label_of(wifi_key()).map(|l| l.as_str()),
        Some(copy::labels::WIFI_OFF)
    );
    bench.press(airplane_key());
    let (tree, _) = laid_out(&bench.page);
    let label = tree.label_of(wifi_key()).map(|l| l.as_str());
    assert!(
        label.is_some_and(|text| text.contains(copy::labels::WIFI_AIRPLANE)),
        "label was {label:?}"
    );
}

#[test]
fn the_spinner_of_a_connecting_row_fades_in() {
    let mut bench = Bench::new().load();
    assert_eq!(bench.press(join_key("open-cafe")), Reaction::Yes);
    let view = built(&bench.page);
    let id = crate::cards::hash_of(super::row_key("open-cafe"));
    let spinner = find(&view, Key::indexed("cuprita-network-spin", id));
    assert!(
        spinner.is_some_and(|spinner| spinner.fades_in),
        "it opens over the row, so it fades in"
    );
}
