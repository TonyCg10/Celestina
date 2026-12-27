//! The layout check of an app's pages and dialogs (`celestina-app-kit`'s
//! `fit`) with the dialog layer an app's test lays its dialogs out in.

use celestina_paint::Theme;
use celestina_ui::View;

pub use celestina_app_kit::fit::{
    check_fit, check_fit_at, inside_rounded, starts_at_title, FitFault, FIT_RADII, FIT_SCALES,
    FIT_SIZES,
};

/// The modal layer over a window of `size`, as the host builds it: `content`
/// (a [`crate::sized`] body or a bare view) in the card.
pub fn dialog(content: View, size: (f32, f32), theme: &Theme) -> View {
    crate::modal::modal_root(content, size, theme)
}

#[cfg(test)]
mod tests {
    use celestina_ui::{view, Key};

    use super::*;

    #[test]
    fn a_wide_dialog_body_fits_its_card() {
        let build = |theme: &Theme, size| {
            dialog(view::col(Key::named("body")).size(900.0, 40.0), size, theme)
        };
        assert_eq!(check_fit_at(&build, FIT_SIZES[0], 32.0), vec![]);
    }
}
