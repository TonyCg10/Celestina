//! The two evdev ends of Xbox mode: the DualSense's gamepad node found in sysfs
//! and grabbed, and the `uinput` Xbox 360 pad with its force feedback.

use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};

use evdev::raw_stream::RawDevice;
use evdev::uinput::VirtualDevice;
use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, BusType, EventSummary, EventType, FFEffect,
    FFEffectCode, FFEffectData, InputEvent, InputId, KeyCode, SynchronizationCode, UInputCode,
    UinputAbsSetup,
};
use rustix::fs::{fcntl_setfl, OFlags};
use turmalina_core::xbox::{PadEvent, PadKind, BUTTONS, HATS, STICKS, TRIGGERS};

use super::rumble::{Effect, Effects, Motor, EFFECTS_MAX};
use super::{Backend, PadSink, RealPad};
use crate::discover::attr;
use crate::log::log;

/// Pirita looks for this name and these ids to hide the real pad.
const NAME: &str = "Turmalina Xbox 360 pad";
const VENDOR: u16 = 0x045e;
const PRODUCT: u16 = 0x028e;
const VERSION: u16 = 0x0114;
/// `hid-playstation`'s other input devices beside the gamepad.
const NOT_THE_PAD: [&str; 3] = ["Motion Sensors", "Touchpad", "Headset Jack"];
/// How many sysfs entries of one HID device are looked at.
const ENTRIES_MAX: usize = 32;

/// The `/dev/input/event*` of the gamepad on the same HID device as `hidraw`.
pub(super) fn pad_node(sys: &Path, hidraw: &Path) -> Option<PathBuf> {
    let name = hidraw.file_name()?;
    let inputs = sys.join("class/hidraw").join(name).join("device/input");
    let dev = hidraw.parent()?.join("input");
    for input in std::fs::read_dir(inputs).ok()?.flatten().take(ENTRIES_MAX) {
        let Some(label) = attr(&input.path().join("name")) else {
            continue;
        };
        if NOT_THE_PAD.iter().any(|suffix| label.ends_with(suffix)) {
            continue;
        }
        let event = std::fs::read_dir(input.path())
            .ok()?
            .flatten()
            .take(ENTRIES_MAX)
            .map(|e| e.file_name())
            .find(|n| n.to_string_lossy().starts_with("event"));
        if let Some(event) = event {
            return Some(dev.join(event));
        }
    }
    None
}

/// The production backend: real evdev and `uinput` nodes.
pub(crate) struct Uinput;

impl Backend for Uinput {
    fn create(&self) -> io::Result<Box<dyn PadSink>> {
        let keys: AttributeSet<KeyCode> = BUTTONS.iter().map(|c| KeyCode(*c)).collect();
        let ff: AttributeSet<FFEffectCode> = [FFEffectCode::FF_RUMBLE].into_iter().collect();
        let mut builder = VirtualDevice::builder()?
            .name(NAME)
            .input_id(InputId::new(BusType::BUS_USB, VENDOR, PRODUCT, VERSION))
            .with_keys(&keys)?;
        // The ranges `xpad` reports.
        let axes = STICKS
            .iter()
            .map(|c| (*c, -32768, 32767, 16, 128))
            .chain(TRIGGERS.iter().map(|c| (*c, 0, 255, 0, 0)))
            .chain(HATS.iter().map(|c| (*c, -1, 1, 0, 0)));
        for (code, min, max, fuzz, flat) in axes {
            let info = AbsInfo::new(0, min, max, fuzz, flat, 0);
            builder =
                builder.with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode(code), info))?;
        }
        let device = builder
            .with_ff(&ff)?
            .with_ff_effects_max(EFFECTS_MAX)
            .build()?;
        fcntl_setfl(device.as_fd(), OFlags::NONBLOCK)?;
        Ok(Box::new(Virtual(device)))
    }

    fn open(&self, node: &Path) -> io::Result<Box<dyn RealPad>> {
        // The raw device: the synced one drops its compensation for lost
        // events when nothing else is pending, which leaves a button held.
        let mut device = RawDevice::open(node)?;
        fcntl_setfl(device.as_fd(), OFlags::NONBLOCK)?;
        device.grab()?;
        Ok(Box::new(Grabbed {
            device,
            packets: Packets::default(),
            // What is already held or deflected is sent with the first read.
            stale: true,
        }))
    }
}

struct Virtual(VirtualDevice);

impl PadSink for Virtual {
    fn emit(&mut self, events: &[PadEvent]) {
        let events: Vec<InputEvent> = events
            .iter()
            .map(|e| {
                let kind = match e.kind {
                    PadKind::Key => EventType::KEY,
                    PadKind::Abs => EventType::ABSOLUTE,
                };
                InputEvent::new(kind.0, e.code, e.value)
            })
            .collect();
        if let Err(error) = self.0.emit(&events) {
            log("xbox", &format!("virtual pad: {error}"));
        }
    }

    fn serve(&mut self, effects: &mut Effects, motor: &mut dyn Motor, percent: u8) {
        let events: Vec<InputEvent> = match self.0.fetch_events() {
            Ok(events) => events.collect(),
            Err(_) => return,
        };
        for event in events {
            match event.destructure() {
                EventSummary::UInput(event, UInputCode::UI_FF_UPLOAD, _) => {
                    match self.0.process_ff_upload(event) {
                        Ok(mut upload) => {
                            let (id, data) = (upload.effect_id(), upload.effect());
                            upload.set_retval(effects.upload(id, data, motor, percent));
                        }
                        Err(error) => log("xbox", &format!("rumble upload: {error}")),
                    }
                }
                EventSummary::UInput(event, UInputCode::UI_FF_ERASE, _) => {
                    match self.0.process_ff_erase(event) {
                        Ok(erase) => {
                            if let Ok(id) = i16::try_from(erase.effect_id()) {
                                effects.erase(id);
                            }
                        }
                        Err(error) => log("xbox", &format!("rumble erase: {error}")),
                    }
                }
                EventSummary::ForceFeedback(_, code, count) => {
                    if let Ok(id) = i16::try_from(code.0) {
                        effects.play(id, count, motor);
                    }
                }
                _ => {}
            }
        }
    }

    fn fd(&self) -> Option<BorrowedFd<'_>> {
        Some(self.0.as_fd())
    }
}

/// The events of the real pad, cut at each `SYN_REPORT`.
#[derive(Default)]
struct Packets {
    pending: Vec<PadEvent>,
    /// The kernel lost events: the rest of this packet says nothing.
    dropping: bool,
}

impl Packets {
    /// The packets `events` complete, and whether some were lost, so the
    /// state has to be asked for.
    fn take(&mut self, events: impl Iterator<Item = InputEvent>) -> (Vec<Vec<PadEvent>>, bool) {
        let mut done = Vec::new();
        let mut lost = false;
        for event in events {
            match event.destructure() {
                EventSummary::Synchronization(_, SynchronizationCode::SYN_DROPPED, _) => {
                    self.pending.clear();
                    self.dropping = true;
                }
                EventSummary::Synchronization(_, SynchronizationCode::SYN_REPORT, _) => {
                    if std::mem::take(&mut self.dropping) {
                        lost = true;
                    } else if !self.pending.is_empty() {
                        done.push(std::mem::take(&mut self.pending));
                    }
                }
                _ if self.dropping => {}
                EventSummary::Key(_, code, value) => self.pending.push(PadEvent {
                    kind: PadKind::Key,
                    code: code.0,
                    value,
                }),
                EventSummary::AbsoluteAxis(_, code, value) => self.pending.push(PadEvent {
                    kind: PadKind::Abs,
                    code: code.0,
                    value,
                }),
                _ => {}
            }
        }
        (done, lost)
    }
}

struct Grabbed {
    device: RawDevice,
    packets: Packets,
    stale: bool,
}

impl Grabbed {
    /// Every control as it is now.
    fn state(&self) -> io::Result<Vec<PadEvent>> {
        let keys = self.device.get_key_state()?;
        let axes = self.device.get_abs_state()?;
        let buttons = BUTTONS.iter().map(|&code| PadEvent {
            kind: PadKind::Key,
            code,
            value: i32::from(keys.contains(KeyCode(code))),
        });
        let axes = STICKS
            .iter()
            .chain(&TRIGGERS)
            .chain(&HATS)
            .filter_map(|&code| {
                let value = axes.get(usize::from(code))?.value;
                Some(PadEvent {
                    kind: PadKind::Abs,
                    code,
                    value,
                })
            });
        Ok(buttons.chain(axes).collect())
    }
}

impl RealPad for Grabbed {
    fn read(&mut self) -> io::Result<Vec<Vec<PadEvent>>> {
        let (mut done, lost) = match self.device.fetch_events() {
            Ok(events) => self.packets.take(events),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => (Vec::new(), false),
            Err(error) => return Err(error),
        };
        if lost || self.stale {
            done.push(self.state()?);
            self.stale = false;
        }
        Ok(done)
    }

    fn motor(&mut self) -> &mut dyn Motor {
        self
    }

    fn fd(&self) -> Option<BorrowedFd<'_>> {
        Some(self.device.as_fd())
    }
}

impl Motor for Grabbed {
    fn upload(&mut self, data: FFEffectData) -> io::Result<Box<dyn Effect>> {
        Ok(Box::new(Live(self.device.upload_ff_effect(data)?)))
    }
}

struct Live(FFEffect);

impl Effect for Live {
    fn update(&mut self, data: FFEffectData) -> io::Result<()> {
        self.0.update(data)
    }

    fn play(&mut self, count: i32) -> io::Result<()> {
        if count == 0 {
            self.0.stop()
        } else {
            self.0.play(count)
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::discover::hidraw::tests::Tree;
    use std::fs;

    /// `<root>/sys` with a DualSense's four input devices; its `hidraw` node.
    pub(in crate::xbox) fn pad_tree(root: &Path) -> PathBuf {
        let inputs = root.join("sys/class/hidraw/hidraw5/device/input");
        let name = "Sony Interactive Entertainment DualSense Wireless Controller";
        for (input, event, suffix) in [
            ("input40", "event20", " Motion Sensors"),
            ("input41", "event21", " Touchpad"),
            ("input42", "event22", " Headset Jack"),
            ("input43", "event23", ""),
        ] {
            let _ = fs::create_dir_all(inputs.join(input).join(event));
            let _ = fs::write(inputs.join(input).join("name"), format!("{name}{suffix}\n"));
        }
        root.join("dev/hidraw5")
    }

    #[test]
    fn packets_stay_apart_and_a_drop_asks_for_the_state() {
        let key = |value| InputEvent::new(EventType::KEY.0, 0x130, value);
        let syn =
            |code: SynchronizationCode| InputEvent::new(EventType::SYNCHRONIZATION.0, code.0, 0);
        let report = syn(SynchronizationCode::SYN_REPORT);
        let dropped = syn(SynchronizationCode::SYN_DROPPED);
        let mut packets = Packets::default();
        // A tap read in one go is still a press and a release.
        let (done, lost) = packets.take([key(1), report, key(0), report].into_iter());
        assert_eq!((done.len(), lost), (2, false));
        let (done, lost) = packets.take([key(1), dropped, key(0)].into_iter());
        assert_eq!((done.len(), lost), (0, false));
        let (done, lost) = packets.take([report].into_iter());
        assert_eq!((done.len(), lost), (0, true));
    }

    #[test]
    fn pad_node_skips_motion_and_touchpad() {
        let tree = Tree::new("xbox-node");
        let hidraw = pad_tree(&tree.0);
        assert_eq!(
            pad_node(&tree.0.join("sys"), &hidraw),
            Some(tree.0.join("dev/input/event23"))
        );
        assert_eq!(
            pad_node(&tree.0.join("sys"), Path::new("/dev/hidraw6")),
            None
        );
    }
}
