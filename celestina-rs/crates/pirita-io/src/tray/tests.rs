//! The window's hiding rules, the menu, and the item on a private bus.

use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

use pirita_core::ProgramId;
use zbus::blocking::{connection::Builder, Connection};

use super::{
    item::{self, Layout},
    publish_on,
    visibility::{Move, Visibility},
    Health, TrayEvent, TrayMenu, WATCHER_NAME, WATCHER_PATH,
};

fn games(ids: &[&str]) -> BTreeSet<ProgramId> {
    ids.iter().map(|id| ProgramId((*id).to_owned())).collect()
}

/// A window with a tray, which has read that nothing runs.
fn ready() -> Visibility {
    let mut window = Visibility::default();
    assert_eq!(window.set_host(true), Move::Stay);
    assert_eq!(window.games(games(&[]), true), Move::Stay);
    window
}

#[test]
fn the_window_hides_only_with_a_tray_host() {
    let mut window = Visibility::default();
    assert_eq!(window.games(games(&[]), true), Move::Stay);
    assert_eq!(window.games(games(&["a"]), true), Move::Stay);
    assert_eq!(window.hide(), Move::Stay);
    assert!(!window.hidden());

    let mut window = ready();
    assert_eq!(window.games(games(&["a"]), true), Move::Hide);
    assert_eq!(window.set_host(false), Move::Show);
    assert!(!window.hidden());
}

#[test]
fn only_a_game_that_opens_hides_the_window() {
    // Already running when Pirita starts.
    let mut window = Visibility::default();
    assert_eq!(window.set_host(true), Move::Stay);
    assert_eq!(window.games(games(&["a"]), true), Move::Stay);
    assert_eq!(window.games(games(&["a"]), true), Move::Stay);
    assert_eq!(window.games(games(&["a", "b"]), true), Move::Hide);

    let mut window = ready();
    window.set_hide_on_launch(false);
    assert_eq!(window.games(games(&["a"]), true), Move::Stay);

    let mut window = ready();
    assert_eq!(window.games(games(&["a"]), false), Move::Stay);
}

#[test]
fn the_window_returns_when_no_game_is_live() {
    let mut window = ready();
    assert_eq!(window.games(games(&["a"]), true), Move::Hide);
    assert_eq!(window.games(games(&["a", "b"]), true), Move::Stay);
    assert_eq!(window.games(games(&["b"]), true), Move::Stay);
    assert_eq!(window.games(games(&[]), true), Move::Show);
    assert!(!window.hidden());
    // Hidden by hand with nothing running, it stays hidden.
    assert_eq!(window.hide(), Move::Hide);
    assert_eq!(window.games(games(&[]), true), Move::Stay);
    assert!(window.hidden());
}

#[test]
fn leaving_the_console_hides_a_window_that_was_hidden() {
    let mut window = ready();
    assert_eq!(window.games(games(&["a"]), true), Move::Hide);
    assert_eq!(window.entered_console(), Move::Show);
    assert_eq!(window.entered_console(), Move::Stay);
    assert_eq!(window.left_console(false), Move::Hide);
    // Left for the window, or opened again, it stays.
    assert_eq!(window.entered_console(), Move::Show);
    assert_eq!(window.left_console(true), Move::Stay);
    assert_eq!(window.hide(), Move::Hide);
    assert_eq!(window.entered_console(), Move::Show);
    assert_eq!(window.show(), Move::Stay);
    assert_eq!(window.left_console(false), Move::Stay);
    // The game ended while the console showed.
    assert_eq!(window.hide(), Move::Hide);
    assert_eq!(window.entered_console(), Move::Show);
    assert_eq!(window.games(games(&[]), true), Move::Stay);
    assert_eq!(window.left_console(false), Move::Stay);
}

#[test]
fn the_icon_exists_only_when_needed() {
    let mut window = ready();
    assert!(!window.needs_icon());
    assert_eq!(window.hide(), Move::Hide);
    assert!(window.needs_icon());
    assert_eq!(window.show(), Move::Show);
    assert!(!window.needs_icon());
    window.set_hide_on_launch(false);
    assert_eq!(window.games(games(&["a"]), true), Move::Stay);
    assert!(window.needs_icon());
    assert_eq!(window.games(games(&[]), true), Move::Stay);
    assert!(!window.needs_icon());
}

fn menu(lines: &[&str]) -> TrayMenu {
    TrayMenu {
        title: "Pirita".to_owned(),
        icon: "org.celestina.Pirita".to_owned(),
        games: lines.iter().map(|line| (*line).to_owned()).collect(),
        open: "open".to_owned(),
        hide: "hide".to_owned(),
        window_shown: true,
        hide_on_launch: "on launch".to_owned(),
        hide_on_launch_on: true,
        quit: "quit".to_owned(),
    }
}

fn text(
    props: &std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
    key: &str,
) -> String {
    props
        .get(key)
        .and_then(|value| <&str>::try_from(value).ok())
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn the_menu_lists_every_live_game() {
    let entries = item::entries(&menu(&["One", "Two_2"]));
    let labels: Vec<String> = entries
        .iter()
        .map(|(_, props)| match text(props, "type").as_str() {
            "" => text(props, "label"),
            kind => kind.to_owned(),
        })
        .collect();
    assert_eq!(
        labels,
        [
            "One",
            "Two__2",
            "open",
            "hide",
            "separator",
            "on launch",
            "separator",
            "quit"
        ]
    );
    for (_, props) in &entries[..2] {
        assert_eq!(
            props.get("enabled").and_then(|v| bool::try_from(v).ok()),
            Some(false)
        );
    }
    let of = |label: &str| {
        let id = entries
            .iter()
            .find(|(_, props)| text(props, "label") == label)
            .map_or(0, |(id, _)| *id);
        item::event_of(&menu(&[]), id)
    };
    assert_eq!(of("One"), None);
    assert_eq!(of("open"), Some(TrayEvent::Open));
    assert_eq!(of("hide"), Some(TrayEvent::Hide));
    assert_eq!(of("on launch"), Some(TrayEvent::HideOnLaunch(false)));
    assert_eq!(of("quit"), Some(TrayEvent::Quit));
}

/// A `dbus-daemon` of the test's own, with no service directory: the session
/// bus is never touched.
struct PrivateBus {
    child: Child,
    dir: PathBuf,
    address: String,
}

impl PrivateBus {
    fn start(name: &str) -> Option<PrivateBus> {
        let dir = std::env::temp_dir().join(format!("pirita-tray-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok()?;
        let config = dir.join("bus.conf");
        let text = format!(
            "<busconfig><type>session</type><listen>unix:path={}</listen><auth>EXTERNAL</auth>\
             <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
             <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            dir.join("bus").display()
        );
        std::fs::write(&config, text).ok()?;
        let mut child = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut address = String::new();
        let out = child.stdout.take()?;
        BufReader::new(out).read_line(&mut address).ok()?;
        Some(PrivateBus {
            child,
            dir,
            address: address.trim().to_owned(),
        })
    }

    fn builder(&self) -> Option<Builder<'static>> {
        Builder::address(self.address.clone().as_str()).ok()
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct FakeWatcher {
    registered: Arc<Mutex<Vec<String>>>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl FakeWatcher {
    fn register_status_notifier_item(&self, service: &str) {
        if let Ok(mut all) = self.registered.lock() {
            all.push(service.to_owned());
        }
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }
}

fn watcher(bus: &PrivateBus) -> Option<(Connection, Arc<Mutex<Vec<String>>>)> {
    let registered = Arc::new(Mutex::new(Vec::new()));
    let fake = FakeWatcher {
        registered: Arc::clone(&registered),
    };
    let connection = bus
        .builder()?
        .serve_at(WATCHER_PATH, fake)
        .ok()?
        .name(WATCHER_NAME)
        .ok()?
        .build()
        .ok()?;
    Some((connection, registered))
}

fn wait_for(what: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(6);
    while Instant::now() < end {
        if what() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn the_item_registers_again_and_leaves_with_its_watcher() {
    let Some(bus) = PrivateBus::start("item") else {
        eprintln!("dbus-daemon is not installed: the tray bus test is skipped");
        return;
    };
    let (sender, events) = mpsc::channel();
    let sender = Mutex::new(sender);
    let tray = publish_on(
        Some(bus.address.clone()),
        Arc::new(move |event| {
            if let Ok(sender) = sender.lock() {
                let _ = sender.send(event);
            }
        }),
    );
    assert!(tray.is_ok());
    let Ok(tray) = tray else { return };
    let next = || events.recv_timeout(Duration::from_secs(6)).ok();
    assert_eq!(next(), Some(TrayEvent::Host(false)));

    let found = watcher(&bus);
    assert!(found.is_some());
    let Some((first, registered)) = found else {
        return;
    };
    assert_eq!(next(), Some(TrayEvent::Host(true)));
    tray.set(Some(menu(&["One"])));
    let count = |list: &Arc<Mutex<Vec<String>>>| list.lock().map(|l| l.len()).unwrap_or(0);
    assert!(wait_for(|| count(&registered) == 1));
    let name = registered.lock().map(|l| l[0].clone()).unwrap_or_default();

    let client = bus.builder().and_then(|b| b.build().ok());
    assert!(client.is_some());
    let Some(client) = client else { return };
    let reply = client.call_method(
        Some(name.as_str()),
        item::MENU_PATH,
        Some(item::MENU_INTERFACE),
        "GetLayout",
        &(0i32, -1i32, Vec::<String>::new()),
    );
    let layout = reply.and_then(|r| r.body().deserialize::<(u32, Layout)>());
    assert_eq!(layout.map(|(_, root)| root.2.len()).ok(), Some(7));
    let activated = client.call_method(
        Some(name.as_str()),
        item::ITEM_PATH,
        Some("org.kde.StatusNotifierItem"),
        "Activate",
        &(0i32, 0i32),
    );
    assert!(activated.is_ok());
    assert_eq!(next(), Some(TrayEvent::Toggle));

    // The shell goes and returns.
    let _ = first.close();
    assert_eq!(next(), Some(TrayEvent::Host(false)));
    let found = watcher(&bus);
    assert!(found.is_some());
    let Some((_second, again)) = found else {
        return;
    };
    assert_eq!(next(), Some(TrayEvent::Host(true)));
    assert!(wait_for(|| count(&again) == 1));

    tray.set(None);
    let owned = || {
        client
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "NameHasOwner",
                &name.as_str(),
            )
            .and_then(|r| r.body().deserialize::<bool>())
            .unwrap_or(true)
    };
    assert!(wait_for(|| !owned()));
}

#[test]
fn the_console_a_launch_hid_comes_back_with_the_window() {
    let mut window = ready();
    assert_eq!(window.games(games(&["a"]), true), Move::Hide);
    window.hid_console();
    assert_eq!(window.games(games(&[]), true), Move::Show);
    assert!(window.take_console());
    assert!(!window.take_console());

    // Opened by hand while hidden that way.
    assert_eq!(window.games(games(&["a"]), true), Move::Hide);
    window.hid_console();
    assert_eq!(window.show(), Move::Show);
    assert!(window.take_console());

    // PS over the game and back to it keeps it owed.
    assert_eq!(window.games(games(&["a", "b"]), true), Move::Hide);
    window.hid_console();
    assert_eq!(window.entered_console(), Move::Show);
    assert_eq!(window.left_console(false), Move::Hide);
    assert_eq!(window.games(games(&[]), true), Move::Show);
    assert!(window.take_console());
}

#[test]
fn a_console_left_for_the_window_or_a_lost_tray_owes_nothing() {
    let mut window = ready();
    assert_eq!(window.games(games(&["a"]), true), Move::Hide);
    window.hid_console();
    assert_eq!(window.entered_console(), Move::Show);
    assert_eq!(window.left_console(true), Move::Stay);
    assert!(!window.take_console());

    assert_eq!(window.games(games(&["a", "b"]), true), Move::Hide);
    window.hid_console();
    assert_eq!(window.set_host(false), Move::Show);
    assert!(!window.take_console());
}

#[test]
fn one_failed_look_at_the_tray_is_not_a_lost_tray() {
    let mut health = Health::default();
    assert!(health.answered(true));
    assert!(health.failed());
    assert!(health.failed());
    assert!(!health.failed());
    assert!(health.answered(true));
    // A good answer starts the count again.
    assert!(health.failed());
    assert!(!health.gone());
    assert!(!health.failed());
    assert!(!health.answered(false));
}
