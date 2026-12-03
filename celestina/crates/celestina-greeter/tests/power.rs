//! The logind worker against a stand-in for logind (greeter design §5.2,
//! "Power"): a private peer-to-peer D-Bus connection over a socketpair, the
//! same message path as the system bus with no daemon and no child process.
//! The stand-in records every call it gets, in order, and answers the `Can*`
//! probes from a script.

use std::os::unix::net::UnixStream;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use celestina_greetd::machine::{Power, PowerCan};
use celestina_greeter::power::{self, PowerError};
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;

/// How long a test waits for something that should happen at once.
const PATIENCE: Duration = Duration::from_secs(5);

/// A client and a server joined by a socketpair. The client's calls are
/// bounded, so a stand-in that does not answer fails the test instead of
/// hanging it.
fn pair() -> (Connection, Connection) {
    let (to_server, to_client) = UnixStream::pair().unwrap();
    let guid = zbus::Guid::generate();
    // The two handshakes wait for each other.
    let server = thread::spawn(move || {
        Builder::async_io_unix_stream(to_server)
            .server(guid)
            .unwrap()
            .p2p()
            .build()
            .unwrap()
    });
    let client = Builder::async_io_unix_stream(to_client)
        .p2p()
        .method_timeout(PATIENCE)
        .build()
        .unwrap();
    (client, server.join().unwrap())
}

/// The calls the stand-in got: the member, and for an action its argument.
type Calls = Arc<Mutex<Vec<String>>>;

/// Serves logind's manager on `server`: the n-th `Can*` probe is answered
/// with `answers[n]` (the last one from then on), an action with nothing.
fn logind(server: Connection, answers: &'static [&'static str]) -> Calls {
    let calls = Calls::default();
    let record = Arc::clone(&calls);
    // The receiver exists before any call can arrive.
    let incoming = MessageIterator::from(&server);
    thread::spawn(move || {
        let mut probes = 0;
        for message in incoming {
            let Ok(message) = message else { break };
            let header = message.header();
            if header.message_type() != Type::MethodCall {
                continue;
            }
            assert_eq!(
                header.interface().map(|i| i.as_str()),
                Some("org.freedesktop.login1.Manager")
            );
            assert_eq!(
                header.path().map(|p| p.as_str()),
                Some("/org/freedesktop/login1")
            );
            let member = header.member().map(|m| m.to_string()).unwrap_or_default();
            if member.starts_with("Can") {
                let answer = answers[probes.min(answers.len() - 1)];
                probes += 1;
                record.lock().unwrap().push(member);
                server.reply(&header, &answer).unwrap();
            } else {
                let (interactive,): (bool,) = message.body().deserialize().unwrap();
                record
                    .lock()
                    .unwrap()
                    .push(format!("{member} {interactive}"));
                server.reply(&header, &()).unwrap();
            }
        }
    });
    calls
}

fn wait_for_calls(calls: &Calls, count: usize) -> Vec<String> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let seen = calls.lock().unwrap().clone();
        if seen.len() >= count || Instant::now() >= deadline {
            return seen;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// The worker on `client`, what it said logind can do, and its failures.
fn worker(client: Connection) -> (std::sync::mpsc::Sender<Power>, PowerCan, Receiver<Power>) {
    let (can_tx, can_rx) = channel();
    let (failed_tx, failed_rx) = channel();
    let requests = power::spawn(
        move || Ok(client),
        can_tx,
        move |power| {
            let _ = failed_tx.send(power);
        },
    );
    let can = can_rx.recv_timeout(PATIENCE).unwrap();
    (requests, can, failed_rx)
}

const ALL: PowerCan = PowerCan {
    suspend: true,
    reboot: true,
    power_off: true,
};

#[test]
fn power_worker_asks_can_before_acting() {
    let (client, server) = pair();
    let calls = logind(server, &["yes"]);
    let (requests, can, failed) = worker(client);
    assert_eq!(can, ALL);
    assert_eq!(
        wait_for_calls(&calls, 3),
        ["CanSuspend", "CanReboot", "CanPowerOff"],
        "the start asks once for each and acts on nothing"
    );

    requests.send(Power::PowerOff).unwrap();
    assert_eq!(
        wait_for_calls(&calls, 5)[3..],
        ["CanPowerOff", "PowerOff false"],
        "the probe again, then the action, never interactive"
    );
    requests.send(Power::Suspend).unwrap();
    requests.send(Power::Reboot).unwrap();
    assert_eq!(
        wait_for_calls(&calls, 9)[5..],
        ["CanSuspend", "Suspend false", "CanReboot", "Reboot false"]
    );
    assert!(failed.try_recv().is_err(), "nothing failed");
}

#[test]
fn power_worker_refuses_when_the_answer_is_no_longer_yes() {
    let (client, server) = pair();
    // Allowed at start; a challenge by the time the button is pressed.
    let calls = logind(server, &["yes", "yes", "yes", "challenge"]);
    let (requests, can, failed) = worker(client);
    assert_eq!(can, ALL);

    requests.send(Power::Reboot).unwrap();
    assert_eq!(failed.recv_timeout(PATIENCE), Ok(Power::Reboot));
    assert_eq!(
        wait_for_calls(&calls, 4)[3..],
        ["CanReboot"],
        "the probe was asked and the action was not sent"
    );
}

#[test]
fn only_the_answer_yes_allows_an_action() {
    for answer in ["no", "na", "challenge", "", "YES", "yes "] {
        let (client, server) = pair();
        let calls = logind(server, Box::leak(Box::new([answer])));
        assert_eq!(power::can(&client), PowerCan::default(), "{answer:?}");
        let refused = power::act(&client, Power::PowerOff);
        assert!(
            matches!(
                refused,
                Err(PowerError::NotAllowed {
                    probe: "CanPowerOff"
                })
            ),
            "{answer:?}"
        );
        assert_eq!(wait_for_calls(&calls, 4).len(), 4, "four probes, no action");
    }
}

#[test]
fn a_logind_that_fails_the_call_fails_the_request() {
    // The stand-in goes away: every call fails, nothing hangs.
    let (client, server) = pair();
    drop(server);
    assert_eq!(power::can(&client), PowerCan::default());
    assert!(matches!(
        power::act(&client, Power::Suspend),
        Err(PowerError::Call {
            method: "CanSuspend",
            ..
        })
    ));
}

#[test]
fn without_a_bus_nothing_is_allowed_and_a_request_fails() {
    let (can_tx, can_rx) = channel();
    let (failed_tx, failed_rx) = channel();
    let requests = power::spawn(
        || Err(PowerError::NoBus),
        can_tx,
        move |power| {
            let _ = failed_tx.send(power);
        },
    );
    assert_eq!(can_rx.recv_timeout(PATIENCE), Ok(PowerCan::default()));
    requests.send(Power::Suspend).unwrap();
    assert_eq!(failed_rx.recv_timeout(PATIENCE), Ok(Power::Suspend));
}
