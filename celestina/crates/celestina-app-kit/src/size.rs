//! The room an app window leaves at its rounded corners (the right end of the
//! bars): where an end clears the window's arc.

use celestina_tokens::generated::size;

/// How far a bar's end sits from the window's edge so a control there clears
/// the arc of a window rounded by `radius`: the arc's depth at 45° plus 8 px,
/// never under the window margin. 16 at radius 0, 17 at 32, 20 at 40, 22 at 48.
pub fn corner_inset(radius: f32) -> f32 {
    let depth = radius.max(0.0) * (1.0 - std::f32::consts::FRAC_1_SQRT_2);
    // style: allow the floor of a corner inset, not a density margin
    (depth + 8.0).round().max(size::WINDOW_MARGIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_inset_follows_the_radius() {
        assert_eq!(corner_inset(0.0), 16.0);
        assert_eq!(corner_inset(32.0), 17.0);
        assert_eq!(corner_inset(40.0), 20.0);
        assert_eq!(corner_inset(48.0), 22.0);
        assert_eq!(corner_inset(f32::NAN), 16.0);
    }
}
