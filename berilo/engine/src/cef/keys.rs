//! Keys as CEF's off-screen input takes them: the Windows key code a keysym
//! maps to, and the raw-key, character and key-up strokes one key event
//! becomes. The keyboard composes dead keys before Berilo sees them, so `a` with an acute
//! arrives as the text of the `a` press and the dead key types nothing.

use crate::seam::Mods;

/// One `CefKeyEvent` to send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub kind: StrokeKind,
    pub windows_key_code: i32,
    pub native_key_code: i32,
    /// UTF-16 unit for a character stroke; the first unit of the text for
    /// the raw-key one.
    pub character: u16,
    pub modifiers: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokeKind {
    RawKeyDown,
    KeyUp,
    Char,
}

/// `cef_event_flags_t` bits.
pub mod flags {
    pub const CAPS_LOCK: u32 = 1 << 0;
    pub const SHIFT: u32 = 1 << 1;
    pub const CONTROL: u32 = 1 << 2;
    pub const ALT: u32 = 1 << 3;
    pub const LEFT_MOUSE: u32 = 1 << 4;
    pub const MIDDLE_MOUSE: u32 = 1 << 5;
    pub const RIGHT_MOUSE: u32 = 1 << 6;
    pub const COMMAND: u32 = 1 << 7;
    pub const NUM_LOCK: u32 = 1 << 8;
    pub const IS_REPEAT: u32 = 1 << 13;
}

/// The `cef_event_flags_t` of held modifiers.
pub fn modifier_flags(mods: Mods) -> u32 {
    [
        (mods.shift, flags::SHIFT),
        (mods.ctrl, flags::CONTROL),
        (mods.alt, flags::ALT),
        (mods.logo, flags::COMMAND),
        (mods.caps_lock, flags::CAPS_LOCK),
        (mods.num_lock, flags::NUM_LOCK),
    ]
    .iter()
    .filter(|(held, _)| *held)
    .fold(0, |acc, (_, bit)| acc | bit)
}

/// The Windows virtual key code of an XKB keysym; 0 when it has none (a dead
/// key, a letter outside ASCII).
pub fn windows_key_code(keysym: u32) -> i32 {
    let code = match keysym {
        0x61..=0x7a => keysym - 0x20,
        0x41..=0x5a | 0x30..=0x39 | 0x20 => keysym,
        0xff08 => 0x08,
        0xff09 | 0xfe20 => 0x09,
        0xff0d | 0xff8d => 0x0d,
        0xff1b => 0x1b,
        0xffff | 0xff9f => 0x2e,
        0xff50 | 0xff95 => 0x24,
        0xff51 | 0xff96 => 0x25,
        0xff52 | 0xff97 => 0x26,
        0xff53 | 0xff98 => 0x27,
        0xff54 | 0xff99 => 0x28,
        0xff55 | 0xff9a => 0x21,
        0xff56 | 0xff9b => 0x22,
        0xff57 | 0xff9c => 0x23,
        0xff63 | 0xff9e => 0x2d,
        0xff13 => 0x13,
        0xff61 => 0x2c,
        0xff67 => 0x5d,
        0xffe5 => 0x14,
        0xff7f => 0x90,
        0xff14 => 0x91,
        0xffbe..=0xffc9 => 0x70 + (keysym - 0xffbe),
        0xffb0..=0xffb9 => 0x60 + (keysym - 0xffb0),
        0xffaa => 0x6a,
        0xffab => 0x6b,
        0xffad => 0x6d,
        0xffae => 0x6e,
        0xffaf => 0x6f,
        0xffe1 | 0xffe2 => 0x10,
        0xffe3 | 0xffe4 => 0x11,
        0xffe9 | 0xffea | 0xfe03 => 0x12,
        0xffeb | 0xffec => 0x5b,
        0x3b => 0xba,
        0x3d | 0x2b => 0xbb,
        0x2c => 0xbc,
        0x2d => 0xbd,
        0x2e => 0xbe,
        0x2f => 0xbf,
        0x60 => 0xc0,
        0x5b => 0xdb,
        0x5c => 0xdc,
        0x5d => 0xdd,
        0x27 => 0xde,
        0xf1 | 0xd1 => 0xc0,
        _ => 0,
    };
    i32::try_from(code).unwrap_or(0)
}

/// The strokes of one key event: a raw key down (or key up), then on a
/// press one character stroke per UTF-16 unit of the text, unless Ctrl or
/// Alt is held (a shortcut types nothing). Enter types `\r`; other control
/// characters type nothing.
pub fn strokes(
    keysym: u32,
    native: u32,
    text: Option<&str>,
    mods: Mods,
    pressed: bool,
    repeat: bool,
) -> Vec<Stroke> {
    let windows_key_code = windows_key_code(keysym);
    let mut modifiers = modifier_flags(mods);
    if repeat {
        modifiers |= flags::IS_REPEAT;
    }
    let units: Vec<u16> = if windows_key_code == 0x0d {
        vec![13]
    } else {
        text.map(|t| t.encode_utf16().collect()).unwrap_or_default()
    };
    let base = Stroke {
        kind: if pressed {
            StrokeKind::RawKeyDown
        } else {
            StrokeKind::KeyUp
        },
        windows_key_code,
        native_key_code: i32::try_from(native).unwrap_or(0),
        character: units.first().copied().unwrap_or(0),
        modifiers,
    };
    let mut out = vec![base];
    if pressed && !mods.ctrl && !mods.alt {
        out.extend(
            units
                .into_iter()
                .filter(|&unit| unit >= 0x20 || unit == 13)
                .map(|unit| Stroke {
                    kind: StrokeKind::Char,
                    character: unit,
                    ..base
                }),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEAD_ACUTE: u32 = 0xfe51;

    fn chars(strokes: &[Stroke]) -> String {
        let units: Vec<u16> = strokes
            .iter()
            .filter(|s| s.kind == StrokeKind::Char)
            .map(|s| s.character)
            .collect();
        String::from_utf16_lossy(&units)
    }

    #[test]
    fn dead_key_composes_a_acute() {
        let none = Mods::default();
        let dead = strokes(DEAD_ACUTE, 48, None, none, true, false);
        assert_eq!(chars(&dead), "", "the dead key types nothing");
        let a = strokes(0x61, 46, Some("\u{e1}"), none, true, false);
        assert_eq!(chars(&a), "\u{e1}");
        assert_eq!(a[0].windows_key_code, 0x41);
        assert_eq!(a[0].native_key_code, 46);
        let n = strokes(0xf1, 55, Some("\u{f1}"), none, true, false);
        assert_eq!(chars(&n), "\u{f1}");
        let u = strokes(0x75, 38, Some("\u{fc}"), none, true, false);
        assert_eq!(chars(&u), "\u{fc}");
    }

    #[test]
    fn shortcut_types_nothing_and_release_is_key_up() {
        let ctrl = Mods {
            ctrl: true,
            ..Mods::default()
        };
        let c = strokes(0x63, 54, Some("c"), ctrl, true, false);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].modifiers & flags::CONTROL, flags::CONTROL);
        let up = strokes(0x63, 54, Some("c"), Mods::default(), false, false);
        assert_eq!(up.len(), 1);
        assert_eq!(up[0].kind, StrokeKind::KeyUp);
    }

    #[test]
    fn enter_types_carriage_return_and_escape_nothing() {
        let enter = strokes(0xff0d, 36, Some("\r"), Mods::default(), true, false);
        assert_eq!(chars(&enter), "\r");
        let esc = strokes(0xff1b, 9, Some("\u{1b}"), Mods::default(), true, false);
        assert_eq!(chars(&esc), "");
    }

    #[test]
    fn astral_text_goes_as_two_units() {
        let emoji = strokes(0, 0, Some("\u{1f600}"), Mods::default(), true, false);
        assert_eq!(emoji.len(), 3);
        assert_eq!(chars(&emoji), "\u{1f600}");
    }
}
