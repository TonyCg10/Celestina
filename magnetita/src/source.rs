//! Where the window's data comes from: the daemon over the bus, or the
//! scripted fake. The window never names the bus; fake mode never reaches it.

use std::{collections::HashMap, path::PathBuf, process::Command, sync::Arc};

use celestina_app::mode::Mode;
use magnetita_client::{
    devices::{
        self, AppIconBytes, CallLogEntry, Conversation, Device, LogEntry, Message, MirrorSnapshot,
        RegisteredCommand, SettingsSnapshot,
    },
    lifecycle::Guard,
    messages::ContactIndex,
    send,
};
use magnetita_core::MediaAction;

use crate::fake::FakeSource;

/// What the window knows of the daemon.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Link {
    /// No answer yet.
    #[default]
    Waiting,
    /// The last read failed: the service is not there.
    Down(String),
    /// The devices the daemon confirmed, connected or not.
    Up(Vec<Device>),
}

impl Link {
    /// Devices that are connected.
    pub fn connected(&self) -> usize {
        match self {
            Link::Up(devices) => devices.iter().filter(|device| device.connected).count(),
            _ => 0,
        }
    }
}

/// One read of the devices, numbered when it started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub seq: u64,
    pub devices: Result<Vec<Device>, String>,
}

/// Something the window asks the daemon to do. The window shows only what a
/// later read confirms, never the ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Pair(String),
    Unpair(String),
    Ring(String),
    Call(String, String),
    Media(String, MediaAction),
    Forget(String),
    SetPlugin(String, bool),
    MirrorStart,
    /// Starts the mirror from `source` (`adb-full`, `adb-app`, `phone`);
    /// `package` names the app for `adb-app`.
    MirrorStartFrom {
        source: String,
        package: String,
    },
    MirrorStop,
    MirrorPair(String),
    /// The adb pairing by QR is closed: the daemon stops waiting for the phone.
    MirrorPairQrCancel,
    MirrorOption(String, String),
    SendFiles {
        device: String,
        paths: Vec<PathBuf>,
    },
    /// Opens the phone's mounted folder in the file manager.
    OpenMount(String),
    SmsRefresh(String),
    /// Asks the phone for its call log again.
    CallsRefresh(String),
    /// Dials the number from the phone; the audio stays on it.
    Dial {
        device: String,
        number: String,
    },
    /// The person saw the missed calls.
    MarkCallsSeen(String),
    SmsSend {
        device: String,
        thread: u64,
        body: String,
    },
    SetCommand {
        id: u32,
        name: String,
        program: String,
        args: Vec<String>,
    },
    RemoveCommand(u32),
}

/// The daemon's reads and asks. Every method blocks: call it on a worker
/// thread.
pub trait Source: Send + Sync + 'static {
    /// The devices the daemon reports.
    fn devices(&self) -> Result<Vec<Device>, String>;

    /// The recent connection log, oldest first.
    fn log(&self) -> Result<Vec<LogEntry>, String>;

    /// Paired devices and plugin switches.
    fn settings(&self) -> Result<SettingsSnapshot, String>;

    /// The commands the phone may run.
    fn commands(&self) -> Result<Vec<RegisteredCommand>, String>;

    /// The conversations the phone sent for `device`.
    fn conversations(&self, device: &str) -> Result<Vec<Conversation>, String>;

    /// The messages of one thread.
    fn thread(&self, device: &str, thread: u64) -> Result<Vec<Message>, String>;

    /// The phone's call log, newest first.
    fn calls(&self, device: &str) -> Result<Vec<CallLogEntry>, String>;

    /// The phone's contacts.
    fn contacts(&self, device: &str) -> Result<ContactIndex, String>;

    /// The mirror's confirmed state and options.
    fn mirror(&self) -> Result<MirrorSnapshot, String>;

    /// The phone's launchable apps as `(label, package)`. Slow: seconds.
    fn apps(&self) -> Result<Vec<(String, String)>, String>;

    /// The icons of the phone's apps the daemon holds in a version other
    /// than the one `known` names (package to version, 0 for none), as
    /// `(package, versionCode, PNG)`. They reach the daemon after the list,
    /// so a later read finds more.
    fn app_icons(&self, known: &HashMap<String, u64>) -> Result<Vec<AppIconBytes>, String>;

    /// Opens the daemon's pairing window; the text the QR shows.
    fn start_pairing(&self) -> Result<String, String>;

    /// Starts the daemon's wireless-debugging pairing by QR; the text the QR
    /// shows (`WIFI:T:ADB;S:..;P:..;;`).
    fn mirror_pair_qr(&self) -> Result<String, String>;

    /// Asks the daemon for something.
    fn act(&self, action: Action) -> Result<(), String>;

    /// Calls `on_change` after a burst of daemon signals, until `guard`
    /// closes. Blocks.
    fn watch(&self, guard: Guard, on_change: Box<dyn Fn() + Send>) -> Result<(), String>;
}

/// The daemon on the session bus, through `magnetita-client`.
#[derive(Clone, Copy, Debug)]
pub struct Bus;

impl Source for Bus {
    fn devices(&self) -> Result<Vec<Device>, String> {
        devices::list_devices()
    }

    fn log(&self) -> Result<Vec<LogEntry>, String> {
        devices::recent_log()
    }

    fn settings(&self) -> Result<SettingsSnapshot, String> {
        devices::settings_snapshot()
    }

    fn commands(&self) -> Result<Vec<RegisteredCommand>, String> {
        devices::list_commands()
    }

    fn conversations(&self, device: &str) -> Result<Vec<Conversation>, String> {
        devices::sms_conversations(device)
    }

    fn thread(&self, device: &str, thread: u64) -> Result<Vec<Message>, String> {
        devices::sms_thread(device, thread)
    }

    fn calls(&self, device: &str) -> Result<Vec<CallLogEntry>, String> {
        devices::call_log(device)
    }

    fn contacts(&self, device: &str) -> Result<ContactIndex, String> {
        devices::contacts(device).map(|vcards| ContactIndex::from_vcards(&vcards))
    }

    fn mirror(&self) -> Result<MirrorSnapshot, String> {
        devices::mirror_snapshot()
    }

    fn apps(&self) -> Result<Vec<(String, String)>, String> {
        devices::mirror_list_apps()
    }

    fn app_icons(&self, known: &HashMap<String, u64>) -> Result<Vec<AppIconBytes>, String> {
        devices::mirror_app_icons(known)
    }

    fn start_pairing(&self) -> Result<String, String> {
        devices::start_pairing()
    }

    fn mirror_pair_qr(&self) -> Result<String, String> {
        devices::mirror_pair_qr()
    }

    fn act(&self, action: Action) -> Result<(), String> {
        match action {
            Action::Pair(id) => devices::request_pair(&id),
            Action::Unpair(id) => devices::unpair(&id),
            Action::Ring(id) => devices::ring(&id),
            Action::Call(id, verb) => devices::call_action(&id, &verb),
            Action::Media(id, verb) => devices::media_action(&id, verb),
            Action::Forget(id) => devices::forget(&id),
            Action::SetPlugin(plugin, on) => devices::set_plugin(&plugin, on),
            Action::MirrorStart => devices::mirror_start(),
            Action::MirrorStartFrom { source, package } => {
                devices::mirror_start_from(&source, &package)
            }
            Action::MirrorStop => devices::mirror_stop(),
            Action::MirrorPair(code) => devices::mirror_pair(&code),
            Action::MirrorPairQrCancel => devices::mirror_pair_qr_cancel(),
            Action::MirrorOption(key, value) => devices::mirror_set_option(&key, &value),
            Action::SendFiles { device, paths } => send::send_files(&device, &paths),
            Action::OpenMount(path) => open_folder(&path),
            Action::SmsRefresh(id) => devices::sms_refresh(&id),
            Action::CallsRefresh(id) => devices::refresh_calls(&id),
            Action::Dial { device, number } => devices::dial(&device, &number),
            Action::MarkCallsSeen(id) => devices::mark_calls_seen(&id),
            Action::SmsSend {
                device,
                thread,
                body,
            } => devices::sms_send(&device, thread, &body),
            Action::SetCommand {
                id,
                name,
                program,
                args,
            } => devices::set_command(id, &name, &program, &args).map(|_| ()),
            Action::RemoveCommand(id) => devices::remove_command(id).map(|_| ()),
        }
    }

    fn watch(&self, guard: Guard, on_change: Box<dyn Fn() + Send>) -> Result<(), String> {
        devices::watch_changes(guard, on_change)
    }
}

/// Hands `path` to the file manager; a thread waits for `xdg-open` so no
/// zombie is left per click.
fn open_folder(path: &str) -> Result<(), String> {
    let mut child = Command::new("xdg-open")
        .arg(path)
        .spawn()
        .map_err(|error| format!("xdg-open: {error}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// The source `mode` asks for.
pub fn source_of(mode: Mode) -> Arc<dyn Source> {
    match mode {
        Mode::Real => Arc::new(Bus),
        Mode::Fake => Arc::new(FakeSource::from_env()),
    }
}
