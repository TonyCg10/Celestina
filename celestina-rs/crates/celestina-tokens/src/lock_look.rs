//! The look the shell hands the session lock at spawn: one bounded ASCII value
//! in one variable (text size, weight, accent, density, roundness). The lock
//! reads no settings file, so this is all it knows of the person's choices.

use std::ffi::OsStr;

use crate::type_scale::scales;
use crate::{Density, Roundness, DARK};

/// The variable that carries the value.
pub const LOOK_VARIABLE: &str = "CELESTINA_LOOK";
/// The longest value read, in bytes; a longer one is the defaults.
pub const LOOK_LIMIT: usize = 128;

const VERSION: &str = "1";

/// The text steps by their stored name; `celestina-settings` owns the setting
/// and a test of the shell pins the two equal.
pub const TEXT_STEPS: [(&str, f32); 4] = [
    ("compact", scales::COMPACT),
    ("normal", scales::NORMAL),
    ("large", scales::LARGE),
    ("larger", scales::LARGER),
];

/// The weights a value may ask for; one outside is clamped.
pub const WEIGHT_RANGE: std::ops::RangeInclusive<u16> = 400..=700;

/// What the lock draws with. The defaults are the lock without a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LockLook {
    /// The factor on every type size, one of [`TEXT_STEPS`].
    pub text: f32,
    pub weight: u16,
    pub accent: [u8; 3],
    pub density: Density,
    pub roundness: Roundness,
}

impl Default for LockLook {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl LockLook {
    /// The lock without a value: regular text, the style's own accent.
    pub const DEFAULT: Self = Self {
        text: scales::NORMAL,
        weight: *WEIGHT_RANGE.start(),
        accent: [DARK.accent.r, DARK.accent.g, DARK.accent.b],
        density: Density::Normal,
        roundness: Roundness::Current,
    };

    /// The value [`LockLook::decode`] reads back. A text factor that is no
    /// step is written as the normal one.
    pub fn encode(&self) -> String {
        let text = TEXT_STEPS
            .into_iter()
            .find(|(_, factor)| *factor == self.text)
            .map_or("normal", |(name, _)| name);
        let [r, g, b] = self.accent;
        format!(
            "{VERSION};text={text};weight={};accent={r:02x}{g:02x}{b:02x};density={};roundness={}",
            clamp_weight(self.weight),
            self.density.as_str(),
            self.roundness.as_str()
        )
    }

    /// Total: a value too long, not ASCII or of another version is the
    /// defaults; a field that is missing, repeated or unreadable is that
    /// field's default; an unknown field is ignored.
    pub fn decode(raw: &OsStr) -> LockLook {
        let defaults = LockLook::default();
        if raw.len() > LOOK_LIMIT || !raw.is_ascii() {
            return defaults;
        }
        let Some((VERSION, fields)) = raw.to_str().and_then(|text| text.split_once(';')) else {
            return defaults;
        };
        LockLook {
            text: field(fields, "text")
                .and_then(|name| TEXT_STEPS.into_iter().find(|(step, _)| *step == name))
                .map_or(defaults.text, |(_, factor)| factor),
            weight: field(fields, "weight")
                .and_then(|value| value.parse().ok())
                .map_or(defaults.weight, clamp_weight),
            accent: field(fields, "accent")
                .and_then(parse_accent)
                .unwrap_or(defaults.accent),
            density: field(fields, "density")
                .and_then(Density::from_name)
                .unwrap_or(defaults.density),
            roundness: field(fields, "roundness")
                .and_then(Roundness::from_name)
                .unwrap_or(defaults.roundness),
        }
    }
}

fn clamp_weight(weight: u16) -> u16 {
    weight.clamp(*WEIGHT_RANGE.start(), *WEIGHT_RANGE.end())
}

/// The value of `name`, when it is given exactly once.
fn field<'a>(fields: &'a str, name: &str) -> Option<&'a str> {
    let mut found = fields
        .split(';')
        .filter_map(|part| part.split_once('='))
        .filter_map(|(key, value)| (key == name).then_some(value));
    let value = found.next()?;
    found.next().is_none().then_some(value)
}

/// Six hexadecimal digits.
fn parse_accent(text: &str) -> Option<[u8; 3]> {
    if text.len() != 6 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(text, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStrExt;

    const EXAMPLE: &str = "1;text=normal;weight=600;accent=f7f8fc;density=normal;roundness=current";

    fn decode(text: &str) -> LockLook {
        LockLook::decode(OsStr::new(text))
    }

    #[test]
    fn the_approved_value_reads_and_writes() {
        let look = LockLook {
            weight: 600,
            accent: [0xf7, 0xf8, 0xfc],
            ..LockLook::default()
        };
        assert_eq!(decode(EXAMPLE), look);
        assert_eq!(look.encode(), EXAMPLE);
        assert!(!LOOK_VARIABLE.contains("CELESTINA_LOCK"));
    }

    #[test]
    fn every_look_round_trips_inside_the_limit() {
        for (_, text) in TEXT_STEPS {
            for density in Density::ALL {
                for roundness in Roundness::ALL {
                    for weight in [400, 500, 600, 700] {
                        let look = LockLook {
                            text,
                            weight,
                            accent: [0, 171, 255],
                            density,
                            roundness,
                        };
                        let value = look.encode();
                        assert!(value.len() <= LOOK_LIMIT, "{value}");
                        assert_eq!(decode(&value), look, "{value}");
                    }
                }
            }
        }
    }

    #[test]
    fn decode_never_fails() {
        let defaults = LockLook::default();
        let long = "1;weight=600;".repeat(800);
        assert!(long.len() > 10_000);
        for raw in [
            "",
            ";",
            ";;;",
            "1",
            "2;weight=600",
            "01;weight=600",
            "weight=600",
            "1;accent=zz",
            "1;accent=+f7f8f",
            "1;accent=f7f8fcff",
            "1;text=1.3;density=;roundness",
            "1;weight=99999999999;weight",
            "1;weight=600;weight=700",
            "1;accent=\u{f1}\u{f1}\u{f1}",
            "1;weight=600;x=\u{f1}",
            long.as_str(),
        ] {
            assert_eq!(decode(raw), defaults, "{:?}", &raw[..raw.len().min(40)]);
        }
        let bytes = b"1;weight=600;accent=\xff\xfe";
        assert_eq!(LockLook::decode(OsStr::from_bytes(bytes)), defaults);
        // The limit is on the whole value, to the byte.
        let pad = |n: usize| format!("1;weight=600;{}", "x".repeat(n - 13));
        assert_eq!(decode(&pad(LOOK_LIMIT)).weight, 600);
        assert_eq!(decode(&pad(LOOK_LIMIT + 1)), defaults);
    }

    #[test]
    fn a_bad_field_keeps_the_others() {
        let good = LockLook {
            text: scales::LARGER,
            weight: 600,
            accent: [1, 2, 3],
            density: Density::Roomy,
            roundness: Roundness::Soft,
        };
        let defaults = LockLook::default();
        let fields = [
            "text=larger",
            "weight=600",
            "accent=010203",
            "density=roomy",
            "roundness=soft",
        ];
        assert_eq!(decode(&format!("1;{}", fields.join(";"))), good);
        for (bad, field) in fields.iter().enumerate() {
            let name = field.split('=').next().unwrap_or_default();
            let expected = match name {
                "text" => LockLook {
                    text: defaults.text,
                    ..good
                },
                "weight" => LockLook {
                    weight: defaults.weight,
                    ..good
                },
                "accent" => LockLook {
                    accent: defaults.accent,
                    ..good
                },
                "density" => LockLook {
                    density: defaults.density,
                    ..good
                },
                _ => LockLook {
                    roundness: defaults.roundness,
                    ..good
                },
            };
            for value in [
                format!("{name}=?"),
                String::new(),
                format!("{field};{field}"),
            ] {
                let mut parts = fields.map(str::to_owned);
                parts[bad] = value;
                let raw = format!("1;{}", parts.join(";"));
                assert_eq!(decode(&raw), expected, "{raw}");
            }
        }
        // Order does not matter and an unknown field is not one of ours.
        assert_eq!(decode("1;later=1;weight=600").weight, 600);
    }

    #[test]
    fn a_weight_outside_the_range_is_clamped() {
        for (asked, got) in [(0, 400), (399, 400), (550, 550), (701, 700), (65_535, 700)] {
            assert_eq!(decode(&format!("1;weight={asked}")).weight, got);
        }
        let heavy = LockLook {
            weight: 900,
            ..LockLook::default()
        };
        assert_eq!(decode(&heavy.encode()).weight, 700);
    }
}
