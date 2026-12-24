//! `hidraw` discovery: a scan of `<sys>/class/hidraw` and an inotify watch on
//! the device directory, both rooted at a path so tests use a temporary tree.

use std::ffi::OsStr;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
use turmalina_core::bounded;

use super::{attr, ATTR_MAX};
use celestina_core::atomic_file;

/// HID buses as the kernel numbers them in `HID_ID`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bus {
    Usb,
    Bluetooth,
    Other(u16),
}

/// One `hidraw` node and what sysfs says about its device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    pub(crate) path: PathBuf,
    pub(crate) vendor: u16,
    pub(crate) product: u16,
    pub(crate) name: String,
    /// `HID_UNIQ`: the serial over USB, the address over Bluetooth.
    pub(crate) uniq: Option<String>,
    /// The report descriptor declares report id `0x11`: the HID++ long report.
    pub(crate) descriptor_has_report_11: bool,
    pub(crate) bus: Bus,
    /// The USB port's `removable` attribute (`removable`, `fixed`, `unknown`).
    pub(crate) removable: Option<String>,
    /// The HID device's sysfs directory name, `0005:054C:0CE6.0007`.
    pub(crate) hid: String,
}

/// How many `hidraw` nodes a scan reads; a machine has a handful.
const SCAN_MAX: usize = 256;
/// How far up from the HID device a scan looks for the USB port.
const ANCESTORS: usize = 8;

/// Every `hidraw` node under `sys_root`, with its node path under `dev_root`.
pub(crate) fn scan(sys_root: &Path, dev_root: &Path) -> Vec<Node> {
    let Ok(entries) = std::fs::read_dir(sys_root.join("class/hidraw")) else {
        return Vec::new();
    };
    let mut nodes: Vec<Node> = entries
        .flatten()
        .take(SCAN_MAX)
        .filter_map(|entry| {
            let name = entry.file_name();
            is_hidraw(&name).then(|| node(sys_root, &entry.path(), &dev_root.join(&name)))?
        })
        .collect();
    nodes.sort_by(|a, b| a.path.cmp(&b.path));
    nodes
}

fn is_hidraw(name: &OsStr) -> bool {
    name.to_str()
        .and_then(|n| n.strip_prefix("hidraw"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn node(sys_root: &Path, class_entry: &Path, path: &Path) -> Option<Node> {
    let hid_dir = std::fs::canonicalize(class_entry.join("device")).ok()?;
    let uevent = attr(&hid_dir.join("uevent"))?;
    let (bus, vendor, product) = uevent
        .lines()
        .find_map(|l| l.strip_prefix("HID_ID="))
        .and_then(parse_hid_id)?;
    let field = |key: &str| {
        uevent
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .map(|v| bounded::text(v, bounded::NAME_MAX))
            .filter(|v| !v.is_empty())
    };
    let descriptor = atomic_file::read_bounded(&hid_dir.join("report_descriptor"), ATTR_MAX)
        .ok()
        .flatten()
        .unwrap_or_default();
    let root = std::fs::canonicalize(sys_root).unwrap_or_else(|_| sys_root.to_path_buf());
    let removable = hid_dir
        .ancestors()
        .skip(1)
        .take(ANCESTORS)
        .take_while(|dir| dir.starts_with(&root) && *dir != root)
        .find_map(|dir| attr(&dir.join("removable")));
    Some(Node {
        path: path.to_path_buf(),
        vendor,
        product,
        name: field("HID_NAME=").unwrap_or_default(),
        uniq: field("HID_UNIQ="),
        descriptor_has_report_11: declares_report(&descriptor, 0x11),
        bus,
        removable,
        hid: hid_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    })
}

/// `HID_ID=0003:0000046D:0000C548` → bus, vendor, product.
fn parse_hid_id(text: &str) -> Option<(Bus, u16, u16)> {
    let mut parts = text.split(':');
    let bus = u16::from_str_radix(parts.next()?, 16).ok()?;
    let vendor = u32::from_str_radix(parts.next()?, 16).ok()?;
    let product = u32::from_str_radix(parts.next()?, 16).ok()?;
    let bus = match bus {
        0x0003 => Bus::Usb,
        0x0005 => Bus::Bluetooth,
        other => Bus::Other(other),
    };
    Some((
        bus,
        u16::try_from(vendor).ok()?,
        u16::try_from(product).ok()?,
    ))
}

/// Whether a HID report descriptor declares `id` in a Report ID item
/// (global item tag 8, prefix `0x84 | size`).
pub(crate) fn declares_report(descriptor: &[u8], id: u8) -> bool {
    let mut at = 0;
    while at < descriptor.len() {
        let prefix = descriptor[at];
        if prefix == 0xFE {
            // Long item: data size is the next byte, then a tag byte.
            let size = descriptor.get(at + 1).copied().unwrap_or(0) as usize;
            at += 3 + size;
            continue;
        }
        let size = match prefix & 0x03 {
            3 => 4,
            n => n as usize,
        };
        if prefix & 0xFC == 0x84 && size >= 1 && descriptor.get(at + 1) == Some(&id) {
            return true;
        }
        at += 1 + size;
    }
    false
}

/// A node that appeared in or left the device directory, or changed its
/// access (udev grants the ACL just after the node appears).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Appeared(String),
    Gone(String),
}

/// An inotify watch on the device directory.
pub(crate) struct Watch {
    fd: OwnedFd,
}

impl Watch {
    pub(crate) fn new(dev_root: &Path) -> io::Result<Watch> {
        let fd = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
        inotify::add_watch(
            &fd,
            dev_root,
            WatchFlags::CREATE | WatchFlags::DELETE | WatchFlags::ATTRIB,
        )?;
        Ok(Watch { fd })
    }

    /// Waits up to `timeout` and returns the `hidraw` changes pending.
    pub(crate) fn wait(&self, timeout: Duration) -> Vec<Change> {
        let spec = Timespec::try_from(timeout).unwrap_or(Timespec {
            tv_sec: 1,
            tv_nsec: 0,
        });
        let mut fds = [PollFd::new(&self.fd, PollFlags::IN)];
        if !matches!(poll(&mut fds, Some(&spec)), Ok(n) if n > 0) {
            return Vec::new();
        }
        let mut buf = [MaybeUninit::<u8>::uninit(); 4096];
        let mut reader = inotify::Reader::new(self.fd.as_fd(), &mut buf);
        let mut out = Vec::new();
        while let Ok(event) = reader.next() {
            let Some(name) = event.file_name().and_then(|n| n.to_str().ok()) else {
                continue;
            };
            if !is_hidraw(OsStr::new(name)) {
                continue;
            }
            let change = if event.events().contains(ReadFlags::DELETE) {
                Change::Gone(name.to_owned())
            } else {
                Change::Appeared(name.to_owned())
            };
            if !out.contains(&change) {
                out.push(change);
            }
        }
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    /// A unique temporary directory, removed on drop.
    pub(crate) struct Tree(pub(crate) PathBuf);

    impl Tree {
        pub(crate) fn new(tag: &str) -> Tree {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("turmalinad-{tag}-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap_or_default();
            Tree(dir)
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Adds `hidraw<n>` for a HID device under a USB port of `removable`.
    pub(crate) fn add_node(
        sys: &Path,
        n: u32,
        hid_id: &str,
        name: &str,
        removable: Option<&str>,
        descriptor: &[u8],
    ) -> io::Result<()> {
        let port = sys.join(format!("devices/usb1/1-{n}"));
        let hid = port.join(format!("1-{n}:1.0/{hid_id}.000{n}"));
        fs::create_dir_all(hid.join("hidraw"))?;
        if let Some(removable) = removable {
            fs::write(port.join("removable"), format!("{removable}\n"))?;
        }
        let (bus, rest) = hid_id.split_once(':').unwrap_or(("0003", hid_id));
        let (vendor, product) = rest.split_once(':').unwrap_or((rest, "0000"));
        fs::write(
            hid.join("uevent"),
            format!("HID_ID={bus}:0000{vendor}:0000{product}\nHID_NAME={name}\nHID_UNIQ=sn{n}\n"),
        )?;
        fs::write(hid.join("report_descriptor"), descriptor)?;
        let class = sys.join("class/hidraw");
        fs::create_dir_all(&class)?;
        let entry = class.join(format!("hidraw{n}"));
        fs::create_dir_all(&entry)?;
        symlink(&hid, entry.join("device"))
    }

    #[test]
    fn scan_reads_a_temporary_sysfs_tree() -> io::Result<()> {
        let tree = Tree::new("scan");
        let sys = tree.0.join("sys");
        add_node(
            &sys,
            3,
            "0003:046D:C548",
            "Logitech USB Receiver",
            Some("removable"),
            &[0x06, 0x00, 0xFF, 0x85, 0x11, 0x09, 0x02],
        )?;
        add_node(
            &sys,
            4,
            "0005:054C:0CE6",
            "DualSense Wireless Controller",
            None,
            &[0x85, 0x01],
        )?;
        let nodes = scan(&sys, Path::new("/dev"));
        assert_eq!(nodes.len(), 2);
        let receiver = &nodes[0];
        assert_eq!(receiver.path, Path::new("/dev/hidraw3"));
        assert_eq!((receiver.vendor, receiver.product), (0x046d, 0xc548));
        assert_eq!(receiver.name, "Logitech USB Receiver");
        assert_eq!(receiver.bus, Bus::Usb);
        assert!(receiver.descriptor_has_report_11);
        assert_eq!(receiver.removable.as_deref(), Some("removable"));
        assert_eq!(receiver.uniq.as_deref(), Some("sn3"));
        let pad = &nodes[1];
        assert_eq!(pad.bus, Bus::Bluetooth);
        assert!(!pad.descriptor_has_report_11);
        assert_eq!(pad.removable, None);
        assert_eq!(pad.hid, "0005:054C:0CE6.0004");
        Ok(())
    }

    #[test]
    fn a_descriptor_with_a_long_item_is_walked() {
        assert!(declares_report(
            &[0xFE, 0x02, 0x00, 0x85, 0x11, 0x85, 0x11],
            0x11
        ));
        assert!(!declares_report(&[0x95, 0x11, 0x75, 0x08], 0x11));
    }

    #[test]
    fn the_watch_sees_a_node_appear_and_go() -> io::Result<()> {
        let tree = Tree::new("watch");
        let watch = Watch::new(&tree.0)?;
        fs::write(tree.0.join("hidraw9"), b"")?;
        fs::write(tree.0.join("other"), b"")?;
        assert_eq!(
            watch.wait(Duration::from_secs(2)),
            vec![Change::Appeared("hidraw9".into())]
        );
        fs::remove_file(tree.0.join("hidraw9"))?;
        assert_eq!(
            watch.wait(Duration::from_secs(2)),
            vec![Change::Gone("hidraw9".into())]
        );
        Ok(())
    }
}
