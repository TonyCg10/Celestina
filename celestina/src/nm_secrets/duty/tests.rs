//! The duty against fakes of the launcher and the host, and against a real
//! worker on a private `dbus-daemon`. No test touches the system bus.

use std::cell::{Cell, OnceCell, RefCell};
use std::io;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use celestina_paint::Theme;
use celestina_settings::shell_file::Duty;
use celestina_shell::nm_secrets::Ending;
use celestina_wayland::{LayerSpec, RuntimeError, SurfaceId};

use super::*;
use crate::nm_secrets::NmSecretNotice;
use crate::polkit::{Notice, PromptHost};
use crate::providers::nm_agent::{RequestId, SecretReply};
use crate::tray::test_bus::PrivateBus;

const WAIT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct FakeHost;

impl PromptHost for FakeHost {
    fn create_surface(&mut self, _spec: LayerSpec) -> Result<SurfaceId, RuntimeError> {
        Ok(SurfaceId(1))
    }
    fn destroy_surface(&mut self, _id: SurfaceId) {}
    fn request_redraw(&mut self, _id: SurfaceId) {}
    fn close_keyboard_surfaces(&mut self) {}
    fn notice(&mut self, _notice: Notice) {}
}

impl NmSecretHost for FakeHost {
    fn nm_secret_notice(&mut self, _notice: NmSecretNotice) {}
}

/// A port that counts its retirements.
struct CountingPort(Rc<Cell<usize>>);

impl NmSecretPort for CountingPort {
    fn answer(&self, _id: RequestId, _answer: Result<SecretReply, Ending>) {}

    fn refuse(&self, _id: RequestId) {}

    fn retire(self: Box<Self>) -> Reaper {
        self.0.set(self.0.get() + 1);
        Reaper::default()
    }
}

struct FakeLauncher {
    launches: Rc<Cell<usize>>,
    retired: Rc<Cell<usize>>,
    /// The generation each launch was given.
    generations: Rc<RefCell<Vec<u64>>>,
    fail: bool,
}

impl NmSecretLauncher for FakeLauncher {
    fn launch(&self, generation: u64) -> io::Result<Launched> {
        self.launches.set(self.launches.get() + 1);
        self.generations.borrow_mut().push(generation);
        if self.fail {
            return Err(io::Error::other("no thread"));
        }
        Ok(Launched {
            port: Box::new(CountingPort(Rc::clone(&self.retired))),
            dumpable: DumpableWindow::inert(),
        })
    }
}

struct Fx {
    duty: NmSecretDuty,
    host: FakeHost,
    theme: Theme,
    launches: Rc<Cell<usize>>,
    retired: Rc<Cell<usize>>,
    generations: Rc<RefCell<Vec<u64>>>,
}

fn fixture(fail: bool) -> Fx {
    let launches = Rc::new(Cell::new(0));
    let retired = Rc::new(Cell::new(0));
    let generations = Rc::new(RefCell::new(Vec::new()));
    let slot: LauncherSlot = Rc::new(OnceCell::new());
    let _ = slot.set(Box::new(FakeLauncher {
        launches: Rc::clone(&launches),
        retired: Rc::clone(&retired),
        generations: Rc::clone(&generations),
        fail,
    }));
    Fx {
        duty: NmSecretDuty::new(slot),
        host: FakeHost,
        theme: Theme::dark(),
        launches,
        retired,
        generations,
    }
}

impl Fx {
    fn apply(&mut self, want: Duty) -> Change {
        self.duty
            .apply(want, &self.theme, false, Instant::now(), &mut self.host)
    }
}

#[test]
fn off_starts_nothing_and_on_starts_once() {
    let mut fx = fixture(false);
    assert_eq!(fx.apply(Duty::Off), Change::Unchanged);
    assert_eq!(fx.launches.get(), 0);
    assert!(!fx.duty.is_running());
    assert_eq!(fx.apply(Duty::On), Change::Started);
    assert!(fx.duty.is_running());
    assert!(fx.duty.state().is_some());
    assert_eq!(fx.apply(Duty::On), Change::Unchanged);
    assert_eq!(fx.launches.get(), 1);
}

#[test]
fn off_again_retires_the_port_once() {
    let mut fx = fixture(false);
    fx.apply(Duty::On);
    assert_eq!(fx.apply(Duty::Off), Change::Stopped);
    assert_eq!(fx.retired.get(), 1, "the worker went to a reaper");
    assert!(fx.duty.state().is_none());
    assert_eq!(fx.apply(Duty::Off), Change::Unchanged);
    assert_eq!(fx.retired.get(), 1);
    // On again starts a new worker.
    assert_eq!(fx.apply(Duty::On), Change::Started);
    assert_eq!(fx.launches.get(), 2);
}

#[test]
fn only_the_running_workers_events_are_taken() {
    let mut fx = fixture(false);
    fx.apply(Duty::On);
    fx.apply(Duty::Off);
    fx.apply(Duty::On);
    let launched = fx.generations.borrow().clone();
    let [old, new] = launched[..] else {
        panic!("two launches: {launched:?}");
    };
    assert_ne!(old, new, "each launch has its own generation");
    // The old worker's `Open` of id 0, queued behind the switch, is not the
    // new worker's id 0.
    assert!(!fx.duty.takes(old));
    assert!(fx.duty.takes(new));
    fx.apply(Duty::Off);
    assert!(!fx.duty.takes(new), "nothing is taken while off");
}

#[test]
fn a_launch_that_fails_is_reported_and_not_retried() {
    let mut fx = fixture(true);
    assert_eq!(fx.apply(Duty::On), Change::Failed);
    assert!(!fx.duty.is_running());
    assert!(matches!(fx.duty.status(), Some(Status::Unavailable(_))));
    assert_eq!(fx.launches.get(), 1);
}

#[test]
fn a_duty_before_the_launcher_exists_waits() {
    let mut duty = NmSecretDuty::new(Rc::new(OnceCell::new()));
    let change = duty.apply(
        Duty::On,
        &Theme::dark(),
        false,
        Instant::now(),
        &mut FakeHost,
    );
    assert_eq!(change, Change::Failed);
    assert!(!duty.is_running());
}

#[test]
fn the_agent_counts_as_registered_only_while_it_says_so() {
    let mut fx = fixture(false);
    fx.duty.status_reported(Status::Registered);
    assert_eq!(fx.duty.status(), None, "no worker runs");
    assert!(!fx.duty.registered());
    fx.apply(Duty::On);
    assert!(!fx.duty.registered(), "nothing was reported yet");
    fx.duty.status_reported(Status::Registered);
    assert!(fx.duty.registered());
    fx.duty.status_reported(Status::Unregistered);
    assert!(!fx.duty.registered(), "NetworkManager went");
    fx.duty.status_reported(Status::Registered);
    fx.duty
        .status_reported(Status::Unavailable("lost".to_owned()));
    assert!(!fx.duty.registered(), "the worker is lost");
    fx.duty.status_reported(Status::Registered);
    fx.apply(Duty::Off);
    assert!(!fx.duty.registered());
    assert_eq!(fx.duty.status(), None);
}

/// The worker over a private bus with no NetworkManager on it: it starts,
/// stays unregistered and goes with the duty.
#[test]
fn a_real_worker_runs_on_a_private_bus_and_goes_with_the_duty() {
    let Some(bus) = PrivateBus::start("nm-duty") else {
        return;
    };
    let (tx, rx) = mpsc::channel();
    let address = bus.address().to_owned();
    struct BusLauncher {
        address: String,
        tx: mpsc::Sender<NmAgentEvent>,
    }
    impl NmSecretLauncher for BusLauncher {
        fn launch(&self, _generation: u64) -> io::Result<Launched> {
            let tx = self.tx.clone();
            let worker = Gated::start(NmAgentBus::Address(self.address.clone()), move |event| {
                tx.send(event).is_ok()
            })?;
            Ok(Launched {
                port: Box::new(worker),
                dumpable: DumpableWindow::inert(),
            })
        }
    }
    let slot: LauncherSlot = Rc::new(OnceCell::new());
    let _ = slot.set(Box::new(BusLauncher { address, tx }));
    let mut duty = NmSecretDuty::new(slot);
    let mut host = FakeHost;
    let theme = Theme::dark();
    assert_eq!(
        duty.apply(Duty::On, &theme, false, Instant::now(), &mut host),
        Change::Started
    );
    let unregistered = std::iter::from_fn(|| rx.recv_timeout(WAIT).ok())
        .take(4)
        .any(|event| event == NmAgentEvent::Status(Status::Unregistered));
    assert!(unregistered, "no NetworkManager on this bus");
    assert_eq!(
        duty.apply(Duty::Off, &theme, false, Instant::now(), &mut host),
        Change::Stopped
    );
    // Dropping the duty waits for the reaper: the worker's thread is joined.
    drop(duty);
}
