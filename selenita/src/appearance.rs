//! Selenita's side of the suite's appearance file.
//!
//! `celestina_settings` owns the appearance file
//! (`~/.config/celestina/appearance.toml`), the wallpaper palette, their
//! watcher, the follower thread and the `CELESTINA_REDUCED_MOTION` override.
//! This module only reads the first value for the controller and starts the
//! follower that hands every later value to it.

use celestina_settings::look::{follow_look, Look};
use celestina_settings::Follower;

/// The values the window binds into `CelestinaAppearance`.
#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    pub reduced_motion: bool,
    pub text_scale: f64,
    /// `#rrggbb`, or empty for no tone.
    pub wallpaper_tone: String,
}

impl From<Look> for Values {
    fn from(look: Look) -> Self {
        Self {
            reduced_motion: look.appearance.reduced_motion,
            text_scale: look.appearance.text_scale.factor(),
            wallpaper_tone: look.tone_hex(),
        }
    }
}

/// The appearance as stored now: a bounded read of a two-line file, done
/// before the window's first frame so the theme starts right.
pub fn initial() -> Values {
    // No tone yet: the follower's first delivery brings it.
    Look {
        appearance: celestina_settings::load(),
        tone: None,
    }
    .into()
}

/// Starts following the file; `deliver` runs on the follower thread and must
/// queue to Qt itself. Dropping the follower stops it.
pub fn follow(deliver: impl Fn(Values) + Clone + Send + 'static) -> Follower {
    follow_look(move |look: Look| deliver(look.into()))
}

#[cfg(test)]
mod tests {
    use super::Values;
    use celestina_settings::look::Look;
    use celestina_settings::{Appearance, TextScale};

    #[test]
    fn the_text_scale_crosses_as_its_factor_and_the_tone_as_text() {
        let values = Values::from(Look {
            appearance: Appearance {
                reduced_motion: true,
                text_scale: TextScale::Large,
                wallpaper_tint: true,
            },
            tone: Some([201, 186, 166]),
        });
        assert!(values.reduced_motion);
        assert_eq!(values.text_scale, TextScale::Large.factor());
        assert_eq!(values.wallpaper_tone, "#c9baa6");
    }
}
