//! The preview's devices with its values, for the window's and the shell's
//! tests and for a daemon-less run.
use turmalina_core::{
    Action, Battery, Brightness, Capability, Cell, CellName, Connection, Control, ControlId,
    Device, DeviceId, EarGestures, EqPreset, Host, Kind, NoiseMode, Note, PinchAction, Resistance,
    Rgb, XboxState,
};

fn cell(name: CellName, percent: u8) -> Cell {
    Cell {
        name,
        percent,
        charging: false,
    }
}

fn battery(cells: Battery) -> Capability {
    Capability::Battery { cells }
}

fn host(name: Option<&str>, bus: &str, paired: bool) -> Host {
    Host {
        name: name.map(str::to_owned),
        bus: Some(bus.to_owned()),
        paired,
    }
}

fn control(cid: u16, name: &str, gestures: bool, binding: Action) -> Control {
    Control {
        id: ControlId(cid),
        name: Some(name.to_owned()),
        gestures,
        binding,
    }
}

fn id(text: &str) -> DeviceId {
    DeviceId::parse(text).unwrap_or_else(|_| DeviceId::usb(0, 0, None))
}

fn mouse() -> Device {
    let mut device = Device::new(
        DeviceId::logitech(0x4082, 0x0000_0001),
        "MX Master 3S",
        Kind::Mouse,
        Connection::receiver("Bolt"),
    );
    device.capabilities = vec![
        battery(vec![cell(CellName::Main, 70)]),
        Capability::Controls {
            controls: vec![
                control(0x52, "Middle button", false, Action::Default),
                control(0x53, "Back", false, Action::Default),
                control(0x56, "Forward", false, Action::Default),
                control(
                    0xc3,
                    "Gesture button",
                    true,
                    Action::Gestures(Default::default()),
                ),
                control(0xc4, "Wheel mode", false, Action::WheelModeToggle),
            ],
        },
        Capability::PointerSpeed {
            min: 200,
            max: 8000,
            step: 50,
            value: 800,
        },
        Capability::Wheel {
            auto_free_spin: true,
            threshold: 10,
            smooth: true,
            natural: false,
        },
        Capability::ThumbWheel {
            action: Action::Default,
            speed: 3,
            inverted: false,
        },
        Capability::Hosts {
            slots: vec![
                host(None, "bolt", true),
                host(Some("Laptop"), "bluetooth", true),
                host(None, "bluetooth", true),
            ],
            current: 0,
        },
    ];
    device
}

fn keyboard() -> Device {
    let mut device = Device::new(
        DeviceId::logitech(0x4099, 0x0000_0002),
        "MX Keys S",
        Kind::Keyboard,
        Connection::receiver("Bolt"),
    );
    device.capabilities = vec![
        battery(vec![cell(CellName::Main, 20)]),
        Capability::Backlight {
            on: true,
            auto: true,
            level: 4,
            levels: 8,
            timeout_s: Some(30),
        },
        Capability::FnInversion { on: false },
        Capability::Hosts {
            slots: vec![
                host(None, "bolt", true),
                host(Some("S25 Ultra"), "bluetooth", true),
                host(None, "bluetooth", false),
            ],
            current: 0,
        },
    ];
    device
}

fn buds() -> Device {
    let mut device = Device::new(
        id("bt:aa:bb:cc:dd:ee:01"),
        "Buds4 Pro",
        Kind::Earbuds,
        Connection::Bluetooth,
    );
    device.capabilities = vec![
        battery(vec![
            cell(CellName::Left, 100),
            cell(CellName::Right, 100),
            cell(CellName::Case, 85),
        ]),
        Capability::NoiseControl {
            modes: vec![
                NoiseMode::Off,
                NoiseMode::Ambient,
                NoiseMode::Adaptive,
                NoiseMode::Anc,
            ],
            mode: NoiseMode::Anc,
            ambient_level: 2,
            ambient_max: 3,
            conversation_detect: Some(false),
        },
        Capability::Equaliser {
            presets: vec![
                EqPreset::Normal,
                EqPreset::BassBoost,
                EqPreset::Soft,
                EqPreset::Dynamic,
                EqPreset::Clear,
                EqPreset::TrebleBoost,
            ],
            current: EqPreset::Normal,
        },
        Capability::EarGestures(EarGestures {
            pinch_left: PinchAction::NoiseControl,
            pinch_right: PinchAction::NoiseControl,
            volume_swipe: true,
        }),
        Capability::WearPause { on: true },
        Capability::Find { on: false },
        Capability::Info {
            maker: Some("Samsung".to_owned()),
            detail: Some("R640XXU0AZD2".to_owned()),
        },
    ];
    device
}

fn other() -> Device {
    let mut device = Device::new(
        DeviceId::usb(0x2972, 0x0149, None),
        "FIIO Snowsky Tiny B",
        Kind::Other,
        Connection::Usb,
    );
    device.note = Some(Note::NoDriver);
    device.capabilities = vec![Capability::Info {
        maker: Some("FIIO".to_owned()),
        detail: Some("2972:0149".to_owned()),
    }];
    device
}

fn gamepad() -> Device {
    let mut device = Device::new(
        id("bt:aa:bb:cc:dd:ee:02"),
        "DualSense",
        Kind::Gamepad,
        Connection::Bluetooth,
    );
    device.connected = false;
    device.capabilities = vec![
        battery(vec![cell(CellName::Main, 60)]),
        Capability::Light {
            rgb: Rgb {
                r: 0x3e,
                g: 0x91,
                b: 0xff,
            },
            brightness: Brightness::Medium,
        },
        Capability::PlayerNumber { value: 1 },
        Capability::MicLight { on: true },
        Capability::TriggerResistance {
            preset: Resistance::None,
        },
        Capability::Vibration { strength: 70 },
        Capability::XboxMode {
            state: XboxState::Off,
        },
    ];
    device
}

fn touch() -> Device {
    let mut device = Device::new(
        id("bt:aa:bb:cc:dd:ee:03"),
        "2.4G + BT5.2 Touch",
        Kind::Other,
        Connection::Bluetooth,
    );
    device.connected = false;
    device.note = Some(Note::NoDriver);
    device
}

/// The preview's devices, connected ones first (mouse, keyboard, buds, FIIO),
/// then the two offline ones (DualSense, the touch keyboard).
#[must_use]
pub fn devices() -> Vec<Device> {
    vec![mouse(), keyboard(), buds(), other(), gamepad(), touch()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn percents(device: &Device) -> Vec<u8> {
        device
            .capabilities
            .iter()
            .filter_map(|capability| match capability {
                Capability::Battery { cells } => Some(cells.iter().map(|c| c.percent).collect()),
                _ => None,
            })
            .next()
            .unwrap_or_default()
    }

    #[test]
    fn fake_matches_the_preview() {
        let devices = devices();
        let names: Vec<&str> = devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "MX Master 3S",
                "MX Keys S",
                "Buds4 Pro",
                "FIIO Snowsky Tiny B",
                "DualSense",
                "2.4G + BT5.2 Touch"
            ]
        );
        assert_eq!(percents(&devices[0]), [70]);
        assert_eq!(percents(&devices[1]), [20]);
        assert_eq!(percents(&devices[2]), [100, 100, 85]);
        assert!(devices[0]
            .capabilities
            .iter()
            .any(|c| matches!(c, Capability::PointerSpeed { value: 800, .. })));
        assert!(!devices[4].connected && devices[5].note == Some(Note::NoDriver));
        let mut ids: Vec<&str> = devices.iter().map(|d| d.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), devices.len());
    }
}
