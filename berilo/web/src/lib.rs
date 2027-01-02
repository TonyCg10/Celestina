//! What a page expects and Berilo draws or decides: full screen, the hovered
//! link's address, page tooltips, the loading line, drags, dropped files, the dim over a page, the page sunk
//! behind what floats over it (and the stack that lays one over the other), the glance
//! card, the full-page capture's capsule and cards, the video keys' capsule, the floating video window, the question for translation models, the translation card and its rules in the settings, a mouse gesture's trail and the tab preview, plus the cards that hang from the bar (suggestions, vault menu) or a page field and
//! their view helpers. State and views, without a window.

#![forbid(unsafe_code)]

use celestina_app::{Glide, Key, ViewCx};

pub mod behind;
pub mod capture;
pub mod cookie_capsule;
pub mod drag;
pub mod files;
pub mod finder;
pub mod float;
pub mod focus_list;
pub mod frame;
pub mod fullscreen;
pub mod gallery;
pub mod gesture;
pub mod glance;
pub mod hover;
pub mod kit;
pub mod loading;
pub mod models_card;
pub mod notice;
pub mod save_offer;
pub mod secret_field;
pub mod sponsor_capsule;
pub mod suggestions;
pub mod tab_preview;
pub mod timed;
pub mod translate_card;
pub mod translate_rules;
pub mod vault_menu;
pub mod vault_page;
pub mod veil;
pub mod video;

/// The web address that stands behind `url`: itself, or the origin a `blob:`
/// address was made by. `None` for any other scheme.
fn web_inside(url: &str) -> Option<url::Url> {
    let url = url::Url::parse(url).ok()?;
    let url = if url.scheme() == "blob" {
        url::Url::parse(url.path()).ok()?
    } else {
        url
    };
    matches!(url.scheme(), "http" | "https").then_some(url)
}

/// `node` as wide and as tall as what it is put in.
fn filled(mut node: celestina_ui::View) -> celestina_ui::View {
    node.style.size.width = taffy::Dimension::percent(1.0);
    node.style.size.height = taffy::Dimension::percent(1.0);
    node
}

/// A box whose [`layer`]s lie over one another, each as large as it. In the
/// layout's flow: an absolute node sized by percentage or by opposite insets
/// inside a box that grew comes out as large as the window.
pub fn stack(key: celestina_ui::Key) -> celestina_ui::View {
    use taffy::prelude::{fr, length, minmax};
    let mut stack = celestina_ui::view::row(key);
    stack.style.display = taffy::Display::Grid;
    stack.style.grid_template_columns = vec![minmax(length(0.0), fr(1.0))];
    stack.style.grid_template_rows = vec![minmax(length(0.0), fr(1.0))];
    let zero = taffy::LengthPercentageAuto::length(0.0);
    (stack.style.min_size.width, stack.style.min_size.height) = (zero, zero);
    stack
}

/// `node` as one layer of a [`stack`], over the ones put in before it.
pub fn layer(mut node: celestina_ui::View) -> celestina_ui::View {
    let only = || taffy::Line {
        start: taffy::prelude::line(1),
        end: taffy::prelude::line(2),
    };
    (node.style.grid_row, node.style.grid_column) = (only(), only());
    let zero = taffy::LengthPercentageAuto::length(0.0);
    (node.style.min_size.width, node.style.min_size.height) = (zero, zero);
    node
}

/// What one window holds of what its page asked.
#[derive(Default)]
pub struct Web {
    pub fullscreen: fullscreen::Fullscreen,
    pub video: video::Osd,
    pub gallery: gallery::Gallery,
    pub gesture: gesture::Trail,
    pub hover: hover::Hover,
    pub loading: loading::Loading,
    pub drag: drag::Drag,
    pub files: files::Files,
    pub glance: glance::Glance,
    pub preview: tab_preview::Card,
    pub vault: vault_menu::State,
    pub focus_list: focus_list::State,
    pub save_offer: save_offer::State,
    pub cookies: cookie_capsule::Capsule,
    pub sponsor: sponsor_capsule::Capsule,
    pub capture: capture::Capture,
    /// The tab of this window whose video floats ([`float`]).
    pub floating: Option<berilo_core::TabId>,
    /// A video of the page in front plays and could float.
    pub floatable: bool,
    /// A paginator is remembered for the page in front.
    pub pager_kept: bool,
    /// This window's tabs whose page can be translated, and whether it is or
    /// its card is open.
    pub translate: Vec<(berilo_core::TabId, bool)>,
}

impl Web {
    /// How much of the page in `front` has loaded, while there is a line to
    /// draw: none in full screen, where the page is alone.
    pub fn loading_line(&self, front: Option<berilo_engine::seam::ViewId>) -> Option<f32> {
        front
            .filter(|_| self.fullscreen.view().is_none())
            .and_then(|view| self.loading.of(view))
    }

    /// The line of the view in front, travelling to the engine's progress, at
    /// once under reduced motion.
    pub fn load_line(
        &self,
        front: Option<berilo_engine::seam::ViewId>,
        cx: &ViewCx<'_>,
    ) -> Option<celestina_ui::View> {
        let to = self.loading_line(front)?;
        // A track of its own for each view: a change of tab does not travel.
        let key = Key::indexed("load-line", front?.0);
        let at = cx.glide(key, 0, to, Glide::standard(cx.theme.motion.normal_time()));
        Some(loading::line(at))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use berilo_engine::seam::ViewId;

    use super::*;

    #[test]
    fn the_line_follows_the_front_view_and_full_screen_hides_it() {
        let mut web = Web::default();
        let (a, b) = (ViewId(1), ViewId(2));
        web.loading.set(a, true);
        web.loading.progress(a, 0.5);
        assert_eq!(web.loading_line(Some(a)), Some(0.5));
        assert_eq!(web.loading_line(Some(b)), None, "another tab in front");
        assert_eq!(web.loading_line(None), None);
        assert!(web
            .fullscreen
            .enter(a, "https://a.example/", true, Instant::now()));
        assert_eq!(web.loading_line(Some(a)), None);
    }
}
