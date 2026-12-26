//! Test stand-ins for UDisks2 and Magnetita's `Devices1`, and the private
//! peer-to-peer pair they and `FileManager1` are served over: an in-memory channel,
//! no bus daemon, never the session's or the system's.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use zbus::{
    blocking::{connection::Builder, Connection},
    connection::socket::Channel,
    fdo::ObjectManager,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Str},
};

/// Serves what `serve` adds on one end of a channel and answers the other
/// end, a client; the server end is returned too, to keep it alive.
pub fn peers(
    serve: impl FnOnce(Builder<'static>) -> zbus::Result<Builder<'static>> + Send + 'static,
) -> Result<(Connection, Connection), Box<dyn std::error::Error>> {
    peers_serving(serve, Ok)
}

/// [`peers`], with objects on the client's side too. They go in the builder:
/// added to a built connection, they lose the calls that arrive before their
/// server task runs.
pub fn peers_serving(
    serve: impl FnOnce(Builder<'static>) -> zbus::Result<Builder<'static>> + Send + 'static,
    client: impl FnOnce(Builder<'static>) -> zbus::Result<Builder<'static>>,
) -> Result<(Connection, Connection), Box<dyn std::error::Error>> {
    let (to_server, to_client) = Channel::pair();
    let guid = zbus::Guid::generate();
    let served = guid.clone();
    let server = std::thread::spawn(move || -> zbus::Result<Connection> {
        serve(Builder::authenticated_socket(to_server, served)?.p2p()).and_then(Builder::build)
    });
    let client = client(Builder::authenticated_socket(to_client, guid)?.p2p())?.build()?;
    let server = server.join().map_err(|_| "the server thread panicked")??;
    Ok((client, server))
}

/// The calls a stand-in got, in order.
pub type Calls = Arc<Mutex<Vec<String>>>;

/// Disk work in tests shares the process's one drive-operation slot.
pub fn one_disk_at_a_time() -> MutexGuard<'static, ()> {
    static SLOT: Mutex<()> = Mutex::new(());
    SLOT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One block device of the stand-in UDisks2.
#[derive(Clone, Debug)]
pub struct Disk {
    /// The object's name under `block_devices/`, also its drive's.
    pub name: &'static str,
    pub label: &'static str,
    pub uuid: &'static str,
    pub fs: &'static str,
    pub size: u64,
    /// Where it is mounted, if it is.
    pub mount: Option<String>,
    pub removable: bool,
    pub hint_system: bool,
    /// What `Mount` answers.
    pub mount_at: String,
}

impl Disk {
    pub fn usb(name: &'static str, label: &'static str) -> Disk {
        Disk {
            name,
            label,
            uuid: "1111-AAAA",
            fs: "vfat",
            size: 8 << 30,
            mount: None,
            removable: true,
            hint_system: false,
            mount_at: format!("/run/media/test/{label}"),
        }
    }
}

fn object(path: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(path).unwrap_or_default()
}

struct Block {
    disk: Disk,
    calls: Calls,
}

#[zbus::interface(name = "org.freedesktop.UDisks2.Block")]
impl Block {
    #[zbus(property)]
    fn device(&self) -> Vec<u8> {
        let mut node = format!("/dev/{}", self.disk.name).into_bytes();
        node.push(0);
        node
    }
    #[zbus(property)]
    fn hint_system(&self) -> bool {
        self.disk.hint_system
    }
    #[zbus(property)]
    fn hint_ignore(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn drive(&self) -> OwnedObjectPath {
        object(&format!(
            "/org/freedesktop/UDisks2/drives/{}",
            self.disk.name
        ))
    }
    #[zbus(property)]
    fn crypto_backing_device(&self) -> OwnedObjectPath {
        object("/")
    }
    #[zbus(property)]
    fn id_label(&self) -> String {
        self.disk.label.to_owned()
    }
    #[zbus(property, name = "IdType")]
    fn id_type(&self) -> String {
        self.disk.fs.to_owned()
    }
    #[zbus(property, name = "IdUUID")]
    fn id_uuid(&self) -> String {
        self.disk.uuid.to_owned()
    }
    #[zbus(property)]
    fn id_usage(&self) -> String {
        "filesystem".to_owned()
    }
    #[zbus(property)]
    fn size(&self) -> u64 {
        self.disk.size
    }

    fn format(&self, fstype: String, options: HashMap<String, OwnedValue>) {
        let label = options
            .get("label")
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default();
        record(&self.calls, format!("Format {fstype} {label}"));
    }
}

struct Filesystem {
    disk: Disk,
    calls: Calls,
}

#[zbus::interface(name = "org.freedesktop.UDisks2.Filesystem")]
impl Filesystem {
    #[zbus(property)]
    fn mount_points(&self) -> Vec<Vec<u8>> {
        self.disk
            .mount
            .iter()
            .map(|point| {
                let mut bytes = point.clone().into_bytes();
                bytes.push(0);
                bytes
            })
            .collect()
    }

    fn mount(&self, _options: HashMap<String, OwnedValue>) -> String {
        record(&self.calls, format!("Mount {}", self.disk.name));
        self.disk.mount_at.clone()
    }

    fn unmount(&self, _options: HashMap<String, OwnedValue>) {
        record(&self.calls, format!("Unmount {}", self.disk.name));
    }

    fn set_label(&self, label: String, _options: HashMap<String, OwnedValue>) {
        record(&self.calls, format!("SetLabel {} {label}", self.disk.name));
    }
}

struct Drive {
    removable: bool,
}

#[zbus::interface(name = "org.freedesktop.UDisks2.Drive")]
impl Drive {
    #[zbus(property)]
    fn removable(&self) -> bool {
        self.removable
    }
    #[zbus(property)]
    fn media_removable(&self) -> bool {
        self.removable
    }
}

fn record(calls: &Calls, line: String) {
    calls
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(line);
}

/// The stand-in UDisks2 serving `disks`: a client end to hand to the code
/// under test, the server end to keep alive, and the calls it gets.
pub fn udisks(
    disks: &[Disk],
) -> Result<(Connection, Connection, Calls), Box<dyn std::error::Error>> {
    let calls: Calls = Arc::default();
    let served = disks.to_vec();
    let seen = calls.clone();
    let (client, server) = peers(move |mut builder| {
        builder = builder.serve_at("/org/freedesktop/UDisks2", ObjectManager)?;
        for disk in served {
            let block = ObjectPath::try_from(format!(
                "/org/freedesktop/UDisks2/block_devices/{}",
                disk.name
            ))?;
            let drive =
                ObjectPath::try_from(format!("/org/freedesktop/UDisks2/drives/{}", disk.name))?;
            builder = builder
                .serve_at(
                    block.clone(),
                    Block {
                        disk: disk.clone(),
                        calls: seen.clone(),
                    },
                )?
                .serve_at(
                    block.clone(),
                    Filesystem {
                        disk: disk.clone(),
                        calls: seen.clone(),
                    },
                )?
                .serve_at(
                    drive.clone(),
                    Drive {
                        removable: disk.removable,
                    },
                )?;
        }
        Ok(builder)
    })?;
    Ok((client, server, calls))
}

/// One known device of the stand-in Magnetita.
#[derive(Clone, Debug)]
pub struct Phone {
    pub id: &'static str,
    pub name: &'static str,
    pub connected: bool,
    pub mount: String,
}

struct Devices1 {
    phones: Vec<Phone>,
    calls: Calls,
}

fn record_of(phone: &Phone) -> HashMap<String, OwnedValue> {
    let text = |value: &str| OwnedValue::from(Str::from(value));
    let flag = |value: bool| OwnedValue::from(value);
    HashMap::from([
        ("id".to_owned(), text(phone.id)),
        ("name".to_owned(), text(phone.name)),
        ("type".to_owned(), text("phone")),
        ("connected".to_owned(), flag(phone.connected)),
        ("mounted".to_owned(), flag(!phone.mount.is_empty())),
        ("mountPath".to_owned(), text(&phone.mount)),
    ])
}

#[zbus::interface(name = "org.celestina.Devices1")]
impl Devices1 {
    fn list_devices(&self) -> Vec<HashMap<String, OwnedValue>> {
        self.phones
            .iter()
            .filter(|p| p.connected)
            .map(record_of)
            .collect()
    }

    fn list_paired(&self) -> Vec<HashMap<String, OwnedValue>> {
        self.phones.iter().map(record_of).collect()
    }

    fn ring(&self, id: String) {
        record(&self.calls, format!("Ring {id}"));
    }

    fn media_action(&self, id: String, action: String) {
        record(&self.calls, format!("MediaAction {id} {action}"));
    }

    fn send_file_uri(&self, id: String, uri: String) {
        record(&self.calls, format!("SendFileUri {id} {uri}"));
    }

    #[zbus(signal)]
    async fn changed(emitter: &zbus::object_server::SignalEmitter<'_>) -> zbus::Result<()>;
}

/// The stand-in Magnetita serving `phones`: client end, server end, calls.
pub fn magnetita(
    phones: &[Phone],
) -> Result<(Connection, Connection, Calls), Box<dyn std::error::Error>> {
    let calls: Calls = Arc::default();
    let served = phones.to_vec();
    let seen = calls.clone();
    let (client, server) = peers(move |builder| {
        builder.serve_at(
            "/org/celestina/Devices1",
            Devices1 {
                phones: served,
                calls: seen,
            },
        )
    })?;
    Ok((client, server, calls))
}

/// Emits `Changed` from the stand-in Magnetita on `server`.
pub fn changed(server: &Connection) -> Result<(), Box<dyn std::error::Error>> {
    server.emit_signal(
        None::<&str>,
        "/org/celestina/Devices1",
        "org.celestina.Devices1",
        "Changed",
        &(),
    )?;
    Ok(())
}
