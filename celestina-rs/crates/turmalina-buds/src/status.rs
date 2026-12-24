//! Status messages: short status 0x60 and extended status 0x61 (battery, wear, noise, touch).
//!
//! Fact: GalaxyBudsClient `Message/Decoder/StatusUpdateDecoder.cs` (0x60) and
//! `ExtendedStatusUpdateDecoder.cs` (0x61, Buds4 Pro branch); enums in `Model/Constants.cs`.
//! Extended payload offsets used (Buds4 Pro): 0 revision, 2 left battery, 3 right battery,
//! 4 coupled, 5 main earbud (1 = left), 6 placement (high nibble left, low nibble right),
//! 7 case battery, 9 equaliser (0 = off, else preset + 1), 10 touch bits, 12 noise mode,
//! 23 ambient level, 24 noise-reduction level, 43 charging bits (4 left, 2 right, 0 case),
//! 46 pause when a bud is removed, 51 quick launch, 60 loud-sound reduction, 61 adaptive
//! response level. Short payload: 0 revision, 1 and 2 batteries, 3 coupled, 4 main, 5 placement,
//! 6 case, 7 charging bits. The recorded 0x61 payload agrees at offsets 2, 3 (0x64, 0x64),
//! 6 (0x33: both in the case) and 7 (0x64). The other offsets are *unconfirmed on device*.
//! A field past the payload's end is `None`; battery values are passed as sent.

pub const SHORT: u8 = 0x60;
pub const EXTENDED: u8 = 0x61;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Disconnected,
    Wearing,
    Idle,
    Case,
    ClosedCase,
    Other(u8),
}

impl Placement {
    fn from_nibble(n: u8) -> Self {
        match n {
            0 => Self::Disconnected,
            1 => Self::Wearing,
            2 => Self::Idle,
            3 => Self::Case,
            4 => Self::ClosedCase,
            other => Self::Other(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseMode {
    Off,
    Anc,
    Ambient,
    Adaptive,
}

impl NoiseMode {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Off),
            1 => Some(Self::Anc),
            2 => Some(Self::Ambient),
            3 => Some(Self::Adaptive),
            _ => None,
        }
    }

    pub fn to_byte(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Anc => 1,
            Self::Ambient => 2,
            Self::Adaptive => 3,
        }
    }
}

/// Which touch gestures are on (Buds4 layout of the 0x61 byte 10 and the 0x90 request).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Touch {
    pub single: bool,
    pub double: bool,
    pub triple: bool,
    /// Pinch and hold.
    pub hold: bool,
    pub double_in_calls: bool,
    pub hold_in_calls: bool,
    pub volume_swipe: bool,
    /// Echoed back unchanged when writing, as the reference does.
    pub quick_launch: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Short {
    pub left: u8,
    pub right: u8,
    pub case: Option<u8>,
    pub coupled: bool,
    pub placement_left: Option<Placement>,
    pub placement_right: Option<Placement>,
    pub charging_left: Option<bool>,
    pub charging_right: Option<bool>,
    pub charging_case: Option<bool>,
}

impl Short {
    pub fn parse(p: &[u8]) -> Option<Self> {
        let placement = p.get(5).copied();
        let charging = p.get(7).copied();
        Some(Self {
            left: *p.get(1)?,
            right: *p.get(2)?,
            case: p.get(6).copied(),
            coupled: *p.get(3)? != 0,
            placement_left: placement.map(|b| Placement::from_nibble(b >> 4)),
            placement_right: placement.map(|b| Placement::from_nibble(b & 0x0F)),
            charging_left: charging.map(|b| b & (1 << 4) != 0),
            charging_right: charging.map(|b| b & (1 << 2) != 0),
            charging_case: charging.map(|b| b & 1 != 0),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extended {
    pub revision: u8,
    pub left: u8,
    pub right: u8,
    pub case: Option<u8>,
    pub coupled: Option<bool>,
    pub placement_left: Option<Placement>,
    pub placement_right: Option<Placement>,
    pub charging_left: Option<bool>,
    pub charging_right: Option<bool>,
    pub charging_case: Option<bool>,
    pub noise_mode: Option<NoiseMode>,
    pub ambient_level: Option<u8>,
    pub anc_level: Option<u8>,
    /// As sent: 0 off, else preset + 1.
    pub equaliser: Option<u8>,
    pub touch: Option<Touch>,
    pub wear_pause: Option<bool>,
    pub loud_sound_reduction: Option<bool>,
    pub adaptive_response_level: Option<u8>,
}

impl Extended {
    /// `None` when the payload is too short for the revision and both bud batteries.
    pub fn parse(p: &[u8]) -> Option<Self> {
        let at = |i: usize| p.get(i).copied();
        let placement = at(6);
        let charging = at(43);
        let eq = at(9);
        let touch = at(10).map(|bits| Touch {
            single: bits & (1 << 3) != 0,
            double: bits & (1 << 2) != 0,
            triple: bits & (1 << 1) != 0,
            hold: bits & 1 != 0,
            double_in_calls: bits & (1 << 4) != 0,
            hold_in_calls: bits & (1 << 5) != 0,
            volume_swipe: bits & (1 << 6) != 0,
            quick_launch: at(51).unwrap_or(0),
        });
        Some(Self {
            revision: *p.first()?,
            left: *p.get(2)?,
            right: *p.get(3)?,
            case: at(7),
            coupled: at(4).map(|b| b != 0),
            placement_left: placement.map(|b| Placement::from_nibble(b >> 4)),
            placement_right: placement.map(|b| Placement::from_nibble(b & 0x0F)),
            charging_left: charging.map(|b| b & (1 << 4) != 0),
            charging_right: charging.map(|b| b & (1 << 2) != 0),
            charging_case: charging.map(|b| b & 1 != 0),
            noise_mode: at(12).and_then(NoiseMode::from_byte),
            ambient_level: at(23),
            anc_level: at(24),
            equaliser: eq,
            touch,
            wear_pause: at(46).map(|b| b == 1),
            loud_sound_reduction: at(60).map(|b| b == 1),
            adaptive_response_level: at(61),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_payload_fields_are_none() {
        let e = Extended::parse(&[4, 0x0d, 80, 70]).expect("four bytes are enough");
        assert_eq!((e.left, e.right), (80, 70));
        assert_eq!(e.case, None);
        assert_eq!(e.noise_mode, None);
        assert_eq!(e.touch, None);
        assert!(Extended::parse(&[4, 0x0d, 80]).is_none());
    }

    #[test]
    fn short_status_decodes() {
        let s = Short::parse(&[4, 90, 80, 1, 1, 0x12, 55, 0b0001_0001]).expect("parses");
        assert_eq!((s.left, s.right, s.case), (90, 80, Some(55)));
        assert_eq!(s.placement_left, Some(Placement::Wearing));
        assert_eq!(s.placement_right, Some(Placement::Idle));
        assert_eq!(s.charging_left, Some(true));
        assert_eq!(s.charging_right, Some(false));
        assert_eq!(s.charging_case, Some(true));
    }
}
