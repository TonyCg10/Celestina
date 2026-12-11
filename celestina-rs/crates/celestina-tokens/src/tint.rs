//! The wallpaper tone (spec 2026-12-06 §5.1): the mean colour of a wallpaper
//! becomes one calm tone for neutral state fills. The numbers are the `[tint]`
//! tokens of `celestina-style/tokens.toml`.

pub use crate::generated::tint::*;

/// The tone for a wallpaper whose mean sRGB colour is `mean`: hue kept,
/// saturation `(s * SATURATION_GAIN)` clamped to `SATURATION_MIN..=SATURATION_MAX`,
/// lightness fixed at `LIGHTNESS`. The saturation is then scaled by the mean's
/// sRGB chroma over `CHROMA_FULL` (at most 1), so a nearly grey mean, whose hue
/// is noise, fades to a neutral grey; above `CHROMA_FULL` nothing changes. A
/// colour without chroma (grey, black, white) has hue 0 and weight 0, so every
/// input has a defined tone.
pub fn wallpaper_tone(mean: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = mean.map(|c| f32::from(c) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let chroma = max - min;
    let l = (max + min) / 2.0;
    let s = if chroma <= 0.0 {
        0.0
    } else {
        chroma / (1.0 - (2.0 * l - 1.0).abs())
    };
    let hue = if chroma <= 0.0 {
        0.0
    } else if max == r {
        ((g - b) / chroma).rem_euclid(6.0)
    } else if max == g {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    let weight = (chroma / CHROMA_FULL).min(1.0);
    let s = (s * SATURATION_GAIN).clamp(SATURATION_MIN, SATURATION_MAX) * weight;
    let c = (1.0 - (2.0 * LIGHTNESS - 1.0).abs()) * s;
    let x = c * (1.0 - (hue % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match hue {
        h if h < 1.0 => (c, x, 0.0),
        h if h < 2.0 => (x, c, 0.0),
        h if h < 3.0 => (0.0, c, x),
        h if h < 4.0 => (0.0, x, c),
        h if h < 5.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = LIGHTNESS - c / 2.0;
    [r1, g1, b1].map(|v| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grey_wallpaper_gives_a_neutral_grey_tone() {
        assert_eq!(wallpaper_tone([128, 128, 128]), [184, 184, 184]);
    }

    #[test]
    fn a_saturated_wallpaper_is_clamped() {
        assert_eq!(wallpaper_tone([0, 0, 255]), [134, 134, 234]);
    }

    #[test]
    fn black_and_white_give_the_neutral_grey_tone() {
        assert_eq!(wallpaper_tone([0, 0, 0]), [184, 184, 184]);
        assert_eq!(wallpaper_tone([255, 255, 255]), [184, 184, 184]);
    }

    #[test]
    fn the_authors_wallpaper_is_unchanged() {
        assert_eq!(wallpaper_tone([110, 97, 79]), [201, 186, 166]);
    }

    #[test]
    fn a_nearly_grey_wallpaper_fades_towards_grey() {
        assert_eq!(wallpaper_tone([102, 100, 101]), [186, 181, 184]);
    }
}
