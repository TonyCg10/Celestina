//! KeyName: the keys a chord may hold, with Linux input-event-codes.h KEY_* numbers.
use serde::{Deserialize, Deserializer, Serialize, Serializer};

macro_rules! keys {
    ($($v:ident $name:literal $code:literal),* $(,)?) => {
        /// A key by stable English token (`name`) and Linux `KEY_*` code.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum KeyName { $($v),* }

        impl KeyName {
            pub const ALL: &'static [KeyName] = &[$(KeyName::$v),*];

            /// Linux `KEY_*` number (include/uapi/linux/input-event-codes.h).
            pub fn code(self) -> u16 {
                match self { $(KeyName::$v => $code),* }
            }

            pub fn name(self) -> &'static str {
                match self { $(KeyName::$v => $name),* }
            }
        }
    };
}

keys! {
    A "a" 30, B "b" 48, C "c" 46, D "d" 32, E "e" 18, F "f" 33, G "g" 34, H "h" 35, I "i" 23,
    J "j" 36, K "k" 37, L "l" 38, M "m" 50, N "n" 49, O "o" 24, P "p" 25, Q "q" 16, R "r" 19,
    S "s" 31, T "t" 20, U "u" 22, V "v" 47, W "w" 17, X "x" 45, Y "y" 21, Z "z" 44,
    D0 "0" 11, D1 "1" 2, D2 "2" 3, D3 "3" 4, D4 "4" 5, D5 "5" 6, D6 "6" 7, D7 "7" 8, D8 "8" 9, D9 "9" 10,
    F1 "f1" 59, F2 "f2" 60, F3 "f3" 61, F4 "f4" 62, F5 "f5" 63, F6 "f6" 64, F7 "f7" 65, F8 "f8" 66,
    F9 "f9" 67, F10 "f10" 68, F11 "f11" 87, F12 "f12" 88,
    F13 "f13" 183, F14 "f14" 184, F15 "f15" 185, F16 "f16" 186, F17 "f17" 187, F18 "f18" 188,
    F19 "f19" 189, F20 "f20" 190, F21 "f21" 191, F22 "f22" 192, F23 "f23" 193, F24 "f24" 194,
    CtrlLeft "ctrl_left" 29, CtrlRight "ctrl_right" 97,
    ShiftLeft "shift_left" 42, ShiftRight "shift_right" 54,
    AltLeft "alt_left" 56, AltRight "alt_right" 100,
    SuperLeft "super_left" 125, SuperRight "super_right" 126,
    Up "up" 103, Down "down" 108, Left "left" 105, Right "right" 106,
    Enter "enter" 28, Tab "tab" 15, Space "space" 57, Escape "escape" 1,
    Backspace "backspace" 14, Delete "delete" 111, Insert "insert" 110,
    Home "home" 102, End "end" 107, PageUp "page_up" 104, PageDown "page_down" 109,
    PlayPause "play_pause" 164, NextTrack "next_track" 163, PreviousTrack "previous_track" 165,
    Mute "mute" 113, VolumeDown "volume_down" 114, VolumeUp "volume_up" 115,
}

impl KeyName {
    pub fn from_name(name: &str) -> Option<KeyName> {
        KeyName::ALL.iter().copied().find(|k| k.name() == name)
    }

    pub fn from_code(code: u16) -> Option<KeyName> {
        KeyName::ALL.iter().copied().find(|k| k.code() == code)
    }
}

impl Serialize for KeyName {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for KeyName {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        KeyName::from_name(&s).ok_or_else(|| serde::de::Error::custom(format!("unknown key {s:?}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_codes_are_unique_and_round_trip() {
        for (i, k) in KeyName::ALL.iter().enumerate() {
            assert_eq!(KeyName::from_name(k.name()), Some(*k));
            assert_eq!(KeyName::from_code(k.code()), Some(*k));
            for o in &KeyName::ALL[i + 1..] {
                assert_ne!(k.name(), o.name());
                assert_ne!(k.code(), o.code());
            }
        }
    }

    #[test]
    fn codes_match_input_event_codes() {
        assert_eq!(KeyName::A.code(), 30);
        assert_eq!(KeyName::F12.code(), 88);
        assert_eq!(KeyName::PlayPause.code(), 164);
        assert_eq!(KeyName::SuperLeft.code(), 125);
    }
}
