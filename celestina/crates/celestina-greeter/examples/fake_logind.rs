//! A fake `org.freedesktop.login1.Manager` for the greeter's rehearsal
//! (`scripts/greeter-rehearsal.sh`, greeter design section 7 and section 6
//! item 10). The rehearsal presses the power-off capsule twice; this is what
//! takes the call, and it only writes it down.
//!
//! Usage: `DBUS_SYSTEM_BUS_ADDRESS=ADDRESS fake_logind REPORT`.
//!
//! It connects to the bus named by `DBUS_SYSTEM_BUS_ADDRESS` and owns
//! `org.freedesktop.login1` there. It never falls back to a default: with the
//! variable unset or empty, or naming the system's own bus socket, it exits
//! with status 2 before it connects to anything.
//!
//! `CanSuspend`, `CanReboot` and `CanPowerOff` answer `yes`. `Suspend`,
//! `Reboot` and `PowerOff` do nothing at all. One line is appended to
//! `REPORT` per call: `ready` once the name is owned, then `CanSuspend`,
//! `CanReboot`, `CanPowerOff`, `Suspend false`, `Reboot false`,
//! `PowerOff false` (the argument is the caller's `interactive`).
//!
//! It runs until its standard input closes (the rehearsal holds it open, so
//! the fake cannot outlive the script). The lock's own fake logind
//! (`celestina/examples/fake_logind.rs`) starts a bus daemon and has no
//! `PowerOff` on purpose; this one is given its bus and records all three.
#![forbid(unsafe_code)]

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use zbus::blocking::connection::Builder;

const USAGE: &str = "usage: DBUS_SYSTEM_BUS_ADDRESS=ADDRESS fake_logind REPORT";
const ADDRESS_VARIABLE: &str = "DBUS_SYSTEM_BUS_ADDRESS";
const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
/// What an address of the system's own bus holds: its directory and the name
/// of its socket.
const SYSTEM_BUS_MARKS: [&str; 2] = ["/run/dbus", "system_bus_socket"];

/// The report: lines appended to a file, each with one write.
#[derive(Clone)]
struct Report(Arc<Mutex<File>>);

impl Report {
    fn open(path: &Path) -> io::Result<Report> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(path)?;
        Ok(Report(Arc::new(Mutex::new(file))))
    }

    fn line(&self, what: &str) {
        if let Ok(mut file) = self.0.lock() {
            // A failing report must not change what the fake answers.
            let _ = file.write_all(format!("{what}\n").as_bytes());
        }
    }
}

struct Manager {
    report: Report,
}

impl Manager {
    fn can(&self, probe: &str) -> String {
        self.report.line(probe);
        "yes".to_owned()
    }

    /// An action: written down, and nothing else happens.
    fn record(&self, action: &str, interactive: bool) {
        self.report.line(&format!("{action} {interactive}"));
    }
}

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Manager {
    fn can_suspend(&self) -> String {
        self.can("CanSuspend")
    }

    fn can_reboot(&self) -> String {
        self.can("CanReboot")
    }

    fn can_power_off(&self) -> String {
        self.can("CanPowerOff")
    }

    fn suspend(&self, interactive: bool) {
        self.record("Suspend", interactive);
    }

    fn reboot(&self, interactive: bool) {
        self.record("Reboot", interactive);
    }

    fn power_off(&self, interactive: bool) {
        self.record("PowerOff", interactive);
    }
}

/// The private bus to serve on, or why there is none to serve on. The
/// variable's value is the only source: there is no default.
fn private_address(value: Option<&str>) -> Result<&str, &'static str> {
    let Some(address) = value.filter(|address| !address.is_empty()) else {
        return Err("DBUS_SYSTEM_BUS_ADDRESS is not set: there is no default bus");
    };
    if SYSTEM_BUS_MARKS.iter().any(|mark| address.contains(mark)) {
        return Err("DBUS_SYSTEM_BUS_ADDRESS names the system's own bus");
    }
    Ok(address)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [report_path] = args.as_slice() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let value = std::env::var(ADDRESS_VARIABLE).ok();
    let address = match private_address(value.as_deref()) {
        Ok(address) => address,
        Err(why) => {
            eprintln!("fake_logind: {why}");
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let report = match Report::open(Path::new(report_path)) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("fake_logind: cannot open {report_path}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let served = Builder::address(address)
        .and_then(|builder| builder.name(LOGIND))
        .and_then(|builder| {
            builder.serve_at(
                LOGIND_PATH,
                Manager {
                    report: report.clone(),
                },
            )
        })
        .and_then(Builder::build);
    // Held until the end: dropping it would give the name up.
    let _connection = match served {
        Ok(connection) => connection,
        Err(error) => {
            eprintln!("fake_logind: cannot serve logind on the given bus: {error}");
            return ExitCode::FAILURE;
        }
    };
    report.line("ready");
    // The end of the input ends the run: whoever started the fake holds it.
    let mut sink = Vec::new();
    let _ = io::stdin().read_to_end(&mut sink);
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_greetd::machine::{Power, PowerCan};
    use celestina_greeter::power;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    #[test]
    fn there_is_no_default_bus() {
        assert!(private_address(None).is_err());
        assert!(private_address(Some("")).is_err());
        assert!(private_address(Some("unix:path=/run/dbus/system_bus_socket")).is_err());
        assert!(private_address(Some("unix:path=/var/run/dbus/system_bus_socket")).is_err());
        assert!(private_address(Some("unix:path=/somewhere/system_bus_socket")).is_err());
        assert_eq!(
            private_address(Some("unix:path=/tmp/rehearsal/bus")),
            Ok("unix:path=/tmp/rehearsal/bus")
        );
    }

    /// The greeter's own logind client against the fake, over a private
    /// peer-to-peer connection (a socketpair: no bus daemon, as
    /// `tests/power.rs`).
    #[test]
    fn the_fake_logind_records_and_does_nothing() {
        let path = std::env::temp_dir().join(format!(
            "cgreeter-fake-logind-{}.report",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let report = Report::open(&path).unwrap();

        let (to_server, to_client) = UnixStream::pair().unwrap();
        let guid = zbus::Guid::generate();
        // The two handshakes wait for each other.
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(to_server)
                .server(guid)
                .unwrap()
                .p2p()
                .serve_at(LOGIND_PATH, Manager { report })
                .unwrap()
                .build()
                .unwrap()
        });
        let client = Builder::async_io_unix_stream(to_client)
            .p2p()
            .method_timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let _server = server.join().unwrap();

        assert_eq!(
            power::can(&client),
            PowerCan {
                suspend: true,
                reboot: true,
                power_off: true,
            }
        );
        power::act(&client, Power::PowerOff).unwrap();
        power::act(&client, Power::Reboot).unwrap();
        power::act(&client, Power::Suspend).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            [
                "CanSuspend",
                "CanReboot",
                "CanPowerOff",
                "CanPowerOff",
                "PowerOff false",
                "CanReboot",
                "Reboot false",
                "CanSuspend",
                "Suspend false",
            ]
        );
        let _ = std::fs::remove_file(&path);
    }
}
