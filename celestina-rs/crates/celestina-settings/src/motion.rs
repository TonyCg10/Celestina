//! The person's animation speed, content change, scroll edge and screen corner
//! choices, kept in `appearance.toml`. Defaults, ranges and steps are the
//! generated tokens', except the corners', which are the compositor's.
#![forbid(unsafe_code)]

use celestina_tokens::generated::{motion, scroll_edge};

/// A choice spelled as a word in the file.
macro_rules! words {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $word:literal),+ } default $default:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub enum $name { $($variant),+ }

        impl Default for $name {
            fn default() -> Self { Self::$default }
        }

        impl $name {
            /// Every value, in the order a control offers them.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The value's spelling in the file.
            #[must_use]
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $word),+ }
            }

            /// The value a file spelling names, if it names one.
            #[must_use]
            pub fn from_name(name: &str) -> Option<Self> {
                match name { $($word => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

words!(
    /// How fast the suite animates, over the token ladder.
    AnimationSpeed { Instant = "instant", Fast = "fast", Normal = "normal", Slow = "slow" }
    default Normal
);

words!(
    /// How content that replaces content comes in.
    ContentChange { Fade = "fade", Instant = "instant" }
    default Fade
);

words!(
    /// What a scrolled area does at an edge with content left to see.
    ScrollEdgeMode { None = "none", Fade = "fade", Shade = "shade", FadeBlur = "fade_blur" }
    default Fade
);

words!(
    /// How much a gesture moves what it touches: the press recoil and the
    /// bounce, over the token values.
    Feel { None = "none", Soft = "soft", Normal = "normal", Strong = "strong" }
    default Normal
);

impl Feel {
    /// The factor, in percent of the token value.
    #[must_use]
    pub fn percent(self) -> u32 {
        let factor = match self {
            Self::None => motion::FEEL_NONE,
            Self::Soft => motion::FEEL_SOFT,
            Self::Normal => motion::FEEL_NORMAL,
            Self::Strong => motion::FEEL_STRONG,
        };
        // A token factor is small and never negative.
        (factor * 100.0).round() as u32
    }
}

impl AnimationSpeed {
    /// The duration factor, in percent of the token ladder.
    #[must_use]
    pub fn percent(self) -> u32 {
        let factor = match self {
            Self::Instant => motion::SPEED_INSTANT,
            Self::Fast => motion::SPEED_FAST,
            Self::Normal => motion::SPEED_NORMAL,
            Self::Slow => motion::SPEED_SLOW,
        };
        // A token factor is small and never negative.
        (factor * 100.0).round() as u32
    }
}

/// A whole number held inside a token range.
macro_rules! ranged {
    ($(#[$doc:meta])* $name:ident, $default:expr, $min:expr, $max:expr, $step:expr) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub struct $name(u16);

        impl $name {
            pub const MIN: u16 = $min as u16;
            pub const MAX: u16 = $max as u16;
            pub const STEP: u16 = $step as u16;

            /// `value` held inside the range.
            #[must_use]
            pub fn new(value: u16) -> Self { Self(value.clamp(Self::MIN, Self::MAX)) }

            #[must_use]
            pub fn get(self) -> u16 { self.0 }
        }

        impl Default for $name {
            fn default() -> Self { Self($default as u16) }
        }
    };
}

ranged!(
    /// The height of the scroll edge effect, logical px.
    EdgeHeight,
    scroll_edge::HEIGHT,
    scroll_edge::MIN_HEIGHT,
    scroll_edge::MAX_HEIGHT,
    scroll_edge::HEIGHT_STEP
);

ranged!(
    /// The strength of the shade mode, percent.
    ShadeStrength,
    scroll_edge::SHADE,
    scroll_edge::MIN_SHADE,
    scroll_edge::MAX_SHADE,
    scroll_edge::SHADE_STEP
);

/// The curve of the screen's corners runs from straight to this, logical px.
const CORNER_RADIUS_MIN: u16 = 0;
const CORNER_RADIUS_MAX: u16 = 48;
const CORNER_RADIUS_STEP: u16 = 2;

ranged!(
    /// The radius the compositor rounds the screen's corners by, logical px;
    /// 0 leaves them straight.
    CornerRadius,
    CORNER_RADIUS_MIN,
    CORNER_RADIUS_MIN,
    CORNER_RADIUS_MAX,
    CORNER_RADIUS_STEP
);

/// The screen's corners, one choice for every output.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct ScreenCorners {
    pub radius: CornerRadius,
    /// Whether they stay curved over a fullscreen window.
    pub over_fullscreen: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::{parse, rewrite, Appearance};

    #[test]
    fn the_normal_speed_is_the_token_ladder() {
        assert_eq!(AnimationSpeed::Normal.percent(), 100);
        assert_eq!(AnimationSpeed::Instant.percent(), 0);
        assert!(AnimationSpeed::Fast.percent() < 100 && AnimationSpeed::Slow.percent() > 100);
    }

    #[test]
    fn the_choices_survive_a_save_and_a_load() {
        let value = Appearance {
            animation_speed: AnimationSpeed::Slow,
            content_change: ContentChange::Instant,
            scroll_edge: ScrollEdgeMode::Shade,
            scroll_edge_height: EdgeHeight::new(40),
            scroll_shade: ShadeStrength::new(60),
            press: Feel::Strong,
            bounce: Feel::None,
            ..Appearance::default()
        };
        assert_eq!(parse(&rewrite("", &value)), Ok(value));
    }

    #[test]
    fn the_corners_survive_a_save_and_are_read_leniently() {
        let value = Appearance {
            corners: ScreenCorners {
                radius: CornerRadius::new(24),
                over_fullscreen: true,
            },
            ..Appearance::default()
        };
        let text = rewrite("", &value);
        assert!(text.contains("screen_corner_radius = 24\n"), "{text}");
        assert!(text.contains("screen_corners_over_fullscreen = true\n"));
        assert_eq!(parse(&text), Ok(value));
        assert!(!rewrite("", &Appearance::default()).contains("screen_corner"));
        let read = |text| parse(text).expect("lenient").corners;
        assert_eq!(read("screen_corner_radius = 900\n").radius.get(), 48);
        for wrong in [
            "screen_corner_radius = -4\n",
            "screen_corner_radius = \"24\"\n",
            "screen_corners_over_fullscreen = \"yes\"\n",
        ] {
            assert_eq!(read(wrong), ScreenCorners::default(), "{wrong}");
        }
    }

    #[test]
    fn a_default_adds_no_line_and_a_range_holds() {
        let text = rewrite("", &Appearance::default());
        assert!(!text.contains("scroll_edge"), "{text}");
        assert_eq!(EdgeHeight::new(2).get(), EdgeHeight::MIN);
        assert_eq!(EdgeHeight::new(200).get(), EdgeHeight::MAX);
    }
}
