//! The dim of dimmed dark mode: a black layer over the page picture and its drop-down list.

use celestina_paint::{Role, Theme};
use celestina_ui::{view, Key, View};

use crate::filled;

/// How much of black covers a dimmed page (approved preview).
const DIM: f32 = 0.35;

/// The layer over the page area when Berilo `dims` the page in front; it
/// takes no input. None in full screen, so video is not darkened.
pub fn veil(dims: bool, full_screen: bool, theme: &Theme) -> Option<View> {
    (dims && !full_screen).then(|| {
        // The scrim is the theme's black; its own alpha is scaled out.
        let opacity = DIM / theme.color(Role::Scrim).3;
        let veil = view::row(Key::named("page-veil"))
            .fill(Role::Scrim)
            .opacity(opacity)
            .at_once()
            .absolute(0.0, 0.0);
        filled(veil)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_veil_is_black_at_35_percent_over_the_whole_area_and_takes_no_input() -> Result<(), String>
    {
        let theme = Theme::dark();
        let veil = veil(true, false, &theme).ok_or("no veil")?;
        let scrim = theme.color(Role::Scrim);
        assert_eq!((scrim.0, scrim.1, scrim.2), (0, 0, 0));
        assert!((scrim.3 * veil.opacity - DIM).abs() < 1e-3);
        assert_eq!(veil.style.size.width, taffy::Dimension::percent(1.0));
        assert_eq!(veil.style.size.height, taffy::Dimension::percent(1.0));
        assert!(!veil.interactive);
        Ok(())
    }

    #[test]
    fn no_veil_in_full_screen_or_over_an_undimmed_page() {
        let theme = Theme::dark();
        assert!(veil(true, true, &theme).is_none());
        assert!(veil(false, false, &theme).is_none());
    }
}
