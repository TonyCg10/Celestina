//! DualSense output report builders (USB 63 bytes, Bluetooth 78 bytes with CRC-32).
//!
//! Facts, all *unconfirmed on device* until the author's hardware check:
//! - Linux `drivers/hid/hid-playstation.c`: `struct dualsense_output_report_common` (47 bytes),
//!   `_usb` (id `0x02`, common, 15 reserved = 63), `_bt` (id `0x31`, seq_tag, tag `0x10`,
//!   common, 24 reserved, crc32 LE = 78); `seq_tag` = sequence in the high nibble;
//!   `DS_OUTPUT_VALID_FLAG{0,1,2}_*` bits; `PS_OUTPUT_CRC32_SEED` `0xA2`; the CRC covers the
//!   seed byte then every report byte but the last 4; `player_ids` table (centred lights).
//! - dualsensectl `main.c`: trigger blocks at common offsets 10 (right) and 21 (left), each a
//!   mode byte and 10 params; `DS_TRIGGER_EFFECT_OFF` `0x05`, `DS_TRIGGER_EFFECT_FEEDBACK`
//!   `0x21` with zone bit-packing; `DS_OUTPUT_VALID_FLAG0_{RIGHT,LEFT}_TRIGGER_MOTOR_ENABLE`;
//!   `DS_OUTPUT_VALID_FLAG2_LED_BRIGHTNESS_CONTROL_ENABLE`; `led-brightness` 0–2; `mute_button_led`
//!   1 = on; player table for 0–7.
//!
//! Common-body offsets: 0 flag0, 1 flag1, 2 motor right, 3 motor left, 9 power save,
//! 10..20 right trigger, 21..31 left trigger, 38 flag2, 41 light-bar setup, 42 brightness,
//! 43 player lights, 44..46 RGB.

use crate::crc;

pub const USB_LEN: usize = 63;
pub const BT_LEN: usize = 78;

const USB_ID: u8 = 0x02;
const BT_ID: u8 = 0x31;
const BT_TAG: u8 = 0x10;
const BT_CRC_SEED: u8 = 0xA2;

const USB_BODY: usize = 1;
const BT_BODY: usize = 3;

const F0_COMPATIBLE_VIBRATION: u8 = 1 << 0;
const F0_HAPTICS_SELECT: u8 = 1 << 1;
const F0_RIGHT_TRIGGER: u8 = 1 << 2;
const F0_LEFT_TRIGGER: u8 = 1 << 3;
const F1_MIC_LED: u8 = 1 << 0;
const F1_LIGHTBAR: u8 = 1 << 2;
const F1_PLAYER_LEDS: u8 = 1 << 4;
const F2_LED_BRIGHTNESS: u8 = 1 << 0;
const F2_COMPATIBLE_VIBRATION2: u8 = 1 << 2;

const O_FLAG0: usize = 0;
const O_FLAG1: usize = 1;
const O_MOTOR_RIGHT: usize = 2;
const O_MOTOR_LEFT: usize = 3;
const O_MUTE_LED: usize = 8;
const O_TRIGGER_RIGHT: usize = 10;
const O_TRIGGER_LEFT: usize = 21;
const O_FLAG2: usize = 38;
const O_BRIGHTNESS: usize = 42;
const O_PLAYER: usize = 43;
const O_RGB: usize = 44;

const TRIGGER_OFF: u8 = 0x05;
const TRIGGER_FEEDBACK: u8 = 0x21;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// LED dimming for the player and mic lights; the wire value is the number (higher = dimmer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    High = 0,
    Medium = 1,
    Low = 2,
}

/// Trigger resistance: zones `START_ZONE..=9` get the strength in `(start, force)` form;
/// `None` turns the effect off. The strengths are our choice, on a 1–8 scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resistance {
    None,
    Soft,
    Medium,
    Strong,
}

const START_ZONE: u8 = 1;

impl Resistance {
    fn block(self) -> [u8; 11] {
        let force: u8 = match self {
            Self::None => return trigger_block(TRIGGER_OFF, 0, 0),
            Self::Soft => 2,
            Self::Medium => 4,
            Self::Strong => 7,
        };
        trigger_block(TRIGGER_FEEDBACK, START_ZONE, force)
    }
}

/// Zones `start..10` active with strength `force` (1–8): params are the active-zone mask
/// (u16 LE) then 3 bits per zone of `force - 1` (u32 LE), as dualsensectl packs them.
fn trigger_block(mode: u8, start: u8, force: u8) -> [u8; 11] {
    let mut block = [0u8; 11];
    block[0] = mode;
    if force == 0 {
        return block;
    }
    let mut zones: u16 = 0;
    let mut strengths: u32 = 0;
    for zone in start..10 {
        zones |= 1 << zone;
        strengths |= u32::from((force - 1) & 7) << (3 * u32::from(zone));
    }
    block[1..3].copy_from_slice(&zones.to_le_bytes());
    block[3..7].copy_from_slice(&strengths.to_le_bytes());
    block
}

/// Only `Some` fields are written, and only their flags are raised.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Output {
    pub light: Option<Rgb>,
    pub brightness: Option<Level>,
    /// Player number 1–7 lights the row as on the console; 0 or above 7 turns it off.
    pub player: Option<u8>,
    pub mic_light: Option<bool>,
    pub triggers: Option<Resistance>,
    /// Percent 0–100 (above is clamped), applied to both motors.
    pub rumble: Option<u8>,
}

/// Player lights: bit 0 is the leftmost light.
fn player_lights(number: u8) -> u8 {
    match number {
        1 => 0b00100,
        2 => 0b01010,
        3 => 0b10101,
        4 => 0b11011,
        5 => 0b11111,
        6 => 0b10001,
        7 => 0b01110,
        _ => 0,
    }
}

fn fill(body: &mut [u8], out: &Output) {
    if let Some(rgb) = out.light {
        body[O_FLAG1] |= F1_LIGHTBAR;
        body[O_RGB..O_RGB + 3].copy_from_slice(&[rgb.r, rgb.g, rgb.b]);
    }
    if let Some(level) = out.brightness {
        body[O_FLAG2] |= F2_LED_BRIGHTNESS;
        body[O_BRIGHTNESS] = level as u8;
    }
    if let Some(number) = out.player {
        body[O_FLAG1] |= F1_PLAYER_LEDS;
        body[O_PLAYER] = player_lights(number);
    }
    if let Some(on) = out.mic_light {
        body[O_FLAG1] |= F1_MIC_LED;
        body[O_MUTE_LED] = u8::from(on);
    }
    if let Some(resistance) = out.triggers {
        body[O_FLAG0] |= F0_RIGHT_TRIGGER | F0_LEFT_TRIGGER;
        let block = resistance.block();
        body[O_TRIGGER_RIGHT..O_TRIGGER_RIGHT + 11].copy_from_slice(&block);
        body[O_TRIGGER_LEFT..O_TRIGGER_LEFT + 11].copy_from_slice(&block);
    }
    if let Some(percent) = out.rumble {
        let motor = (u16::from(percent.min(100)) * 255 / 100) as u8;
        // Both vibration flags: the kernel picks one by firmware version, which we do not know.
        body[O_FLAG0] |= F0_COMPATIBLE_VIBRATION | F0_HAPTICS_SELECT;
        body[O_FLAG2] |= F2_COMPATIBLE_VIBRATION2;
        body[O_MOTOR_RIGHT] = motor;
        body[O_MOTOR_LEFT] = motor;
    }
}

pub fn usb(out: &Output) -> [u8; USB_LEN] {
    let mut report = [0u8; USB_LEN];
    report[0] = USB_ID;
    fill(&mut report[USB_BODY..], out);
    report
}

/// `seq` is reduced to its low 4 bits.
pub fn bluetooth(out: &Output, seq: u8) -> [u8; BT_LEN] {
    let mut report = [0u8; BT_LEN];
    report[0] = BT_ID;
    report[1] = (seq & 0x0F) << 4;
    report[2] = BT_TAG;
    fill(&mut report[BT_BODY..], out);
    let crc = !crc::update(crc::update(!0, &[BT_CRC_SEED]), &report[..BT_LEN - 4]);
    report[BT_LEN - 4..].copy_from_slice(&crc.to_le_bytes());
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(report: &[u8; USB_LEN]) -> &[u8] {
        &report[USB_BODY..]
    }

    #[test]
    fn only_set_fields_raise_flags() {
        let empty = usb(&Output::default());
        assert_eq!(empty[0], 0x02);
        assert!(empty[1..].iter().all(|&b| b == 0));

        let light = usb(&Output {
            light: Some(Rgb { r: 1, g: 2, b: 3 }),
            ..Output::default()
        });
        assert_eq!(body(&light)[O_FLAG0], 0);
        assert_eq!(body(&light)[O_FLAG1], F1_LIGHTBAR);
        assert_eq!(body(&light)[O_FLAG2], 0);
        assert_eq!(&body(&light)[O_RGB..O_RGB + 3], &[1, 2, 3]);

        let triggers = usb(&Output {
            triggers: Some(Resistance::Medium),
            ..Output::default()
        });
        assert_eq!(body(&triggers)[O_FLAG0], F0_RIGHT_TRIGGER | F0_LEFT_TRIGGER);
        assert_eq!(body(&triggers)[O_FLAG1], 0);
        assert_eq!(body(&triggers)[O_TRIGGER_RIGHT], TRIGGER_FEEDBACK);
        assert_eq!(
            body(&triggers)[O_TRIGGER_RIGHT..O_TRIGGER_RIGHT + 11],
            body(&triggers)[O_TRIGGER_LEFT..O_TRIGGER_LEFT + 11]
        );

        let off = usb(&Output {
            triggers: Some(Resistance::None),
            ..Output::default()
        });
        assert_eq!(body(&off)[O_TRIGGER_LEFT], TRIGGER_OFF);

        let rumble = usb(&Output {
            rumble: Some(100),
            ..Output::default()
        });
        assert_eq!(body(&rumble)[O_MOTOR_LEFT], 255);
        assert_eq!(
            body(&rumble)[O_FLAG0],
            F0_COMPATIBLE_VIBRATION | F0_HAPTICS_SELECT
        );
        assert_eq!(body(&rumble)[O_FLAG1], 0);

        let misc = usb(&Output {
            brightness: Some(Level::Low),
            mic_light: Some(true),
            ..Output::default()
        });
        assert_eq!(body(&misc)[O_FLAG0], 0);
        assert_eq!(body(&misc)[O_FLAG1], F1_MIC_LED);
        assert_eq!(body(&misc)[O_FLAG2], F2_LED_BRIGHTNESS);
        assert_eq!(body(&misc)[O_BRIGHTNESS], 2);
        assert_eq!(body(&misc)[O_MUTE_LED], 1);
    }

    #[test]
    fn bluetooth_report_ends_in_its_crc() {
        assert_eq!(crc::crc32(b"123456789"), 0xCBF4_3926);
        let out = Output {
            light: Some(Rgb { r: 9, g: 8, b: 7 }),
            ..Output::default()
        };
        let report = bluetooth(&out, 0x13);
        assert_eq!(report.len(), 78);
        assert_eq!(&report[..3], &[0x31, 0x30, 0x10]);
        assert_eq!(&report[BT_BODY + O_RGB..BT_BODY + O_RGB + 3], &[9, 8, 7]);
        let mut signed = vec![0xA2];
        signed.extend_from_slice(&report[..74]);
        assert_eq!(&report[74..], &crc::crc32(&signed).to_le_bytes());
    }

    #[test]
    fn player_number_maps_to_lights() {
        let lights = |n| {
            usb(&Output {
                player: Some(n),
                ..Output::default()
            })[USB_BODY + O_PLAYER]
        };
        assert_eq!(lights(1), 0b00100);
        assert_eq!(lights(2), 0b01010);
        assert_eq!(lights(3), 0b10101);
        assert_eq!(lights(4), 0b11011);
        assert_eq!(lights(0), 0);
        assert_eq!(lights(9), 0);
        let report = usb(&Output {
            player: Some(1),
            ..Output::default()
        });
        assert_eq!(report[USB_BODY + O_FLAG1], F1_PLAYER_LEDS);
    }
}
