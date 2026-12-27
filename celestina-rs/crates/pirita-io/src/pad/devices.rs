//! Gamepad device IO: scan `/dev/input/event*`, capability check, inotify hot-plug.
//! Opens read-only and never grabs the device.

use std::ffi::OsStr;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};

use evdev::{AbsoluteAxisCode, Device, EventType, KeyCode};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};

use super::map::{AxisRange, Mapper, Raw};
use super::{kind_of, PadKind};

pub const INPUT_DIR: &str = "/dev/input";

/// An open gamepad and its mapper.
pub struct Pad {
    pub path: PathBuf,
    pub device: Device,
    pub mapper: Mapper,
    pub kind: PadKind,
}

/// `event<N>` file names only.
pub fn is_event_node(name: &OsStr) -> bool {
    name.to_str().is_some_and(|n| {
        n.strip_prefix("event")
            .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Event nodes under `dir`; a missing or unreadable directory gives none.
pub fn event_nodes(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut nodes: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| is_event_node(&e.file_name()))
        .map(|e| e.path())
        .collect();
    nodes.sort();
    nodes
}

/// Opens `path` when it is a gamepad: `Ok(None)` for another kind of device.
pub fn open_pad(path: &Path) -> io::Result<Option<Pad>> {
    let device = Device::open(path)?;
    let is_pad = device
        .supported_keys()
        .is_some_and(|keys| keys.contains(KeyCode::BTN_SOUTH) || keys.contains(KeyCode::BTN_MODE));
    if !is_pad {
        return Ok(None);
    }
    let vendor = device.input_id().vendor();
    let kind = kind_of(vendor, device.name());
    device.set_nonblocking(true)?;
    let mapper = Mapper::new(
        axis_range(&device, AbsoluteAxisCode::ABS_X),
        axis_range(&device, AbsoluteAxisCode::ABS_Y),
    );
    Ok(Some(Pad {
        path: path.to_path_buf(),
        device,
        mapper,
        kind,
    }))
}

/// The device's own range; a standard 16-bit axis when it cannot say.
fn axis_range(device: &Device, axis: AbsoluteAxisCode) -> AxisRange {
    const FALLBACK: AxisRange = AxisRange {
        min: -32768,
        max: 32767,
    };
    match device.get_abs_state() {
        Ok(state) => state
            .get(usize::from(axis.0))
            .filter(|info| info.maximum > info.minimum)
            .map_or(FALLBACK, |info| AxisRange {
                min: info.minimum,
                max: info.maximum,
            }),
        Err(_) => FALLBACK,
    }
}

/// Drains pending events. `Err` means the device is gone or unreadable.
pub fn read_events(device: &mut Device) -> io::Result<Vec<Raw>> {
    let mut out = Vec::new();
    match device.fetch_events() {
        Ok(events) => {
            for ev in events {
                if ev.event_type() == EventType::KEY {
                    out.push(Raw::Key {
                        code: ev.code(),
                        value: ev.value(),
                    });
                } else if ev.event_type() == EventType::ABSOLUTE {
                    out.push(Raw::Abs {
                        code: ev.code(),
                        value: ev.value(),
                    });
                }
            }
            Ok(out)
        }
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(out),
        Err(e) => Err(e),
    }
}

/// Watches `dir` for new and removed nodes.
pub struct Watch {
    fd: OwnedFd,
}

/// A change in the watched directory.
pub enum Change {
    Added(PathBuf),
    Removed(PathBuf),
}

impl Watch {
    pub fn new(dir: &Path) -> io::Result<Self> {
        let fd = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)?;
        inotify::add_watch(&fd, dir, WatchFlags::CREATE | WatchFlags::DELETE)?;
        Ok(Self { fd })
    }

    pub fn fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }

    /// Reads what is pending, event nodes only.
    pub fn drain(&self, dir: &Path) -> Vec<Change> {
        let mut buf = [MaybeUninit::<u8>::uninit(); 4096];
        let mut reader = inotify::Reader::new(&self.fd, &mut buf);
        let mut out = Vec::new();
        while let Ok(event) = reader.next() {
            let Some(name) = event.file_name().and_then(|n| n.to_str().ok()) else {
                continue;
            };
            if !is_event_node(OsStr::new(name)) {
                continue;
            }
            let path = dir.join(name);
            if event.events().contains(ReadFlags::CREATE) {
                out.push(Change::Added(path));
            } else if event.events().contains(ReadFlags::DELETE) {
                out.push(Change::Removed(path));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_node_names() {
        assert!(is_event_node(OsStr::new("event0")));
        assert!(is_event_node(OsStr::new("event27")));
        assert!(!is_event_node(OsStr::new("event")));
        assert!(!is_event_node(OsStr::new("mouse0")));
        assert!(!is_event_node(OsStr::new("event1x")));
    }

    #[test]
    fn missing_dir_has_no_nodes() {
        assert!(event_nodes(Path::new("/nonexistent-pirita-test-dir")).is_empty());
    }
}
