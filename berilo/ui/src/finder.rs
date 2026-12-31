//! The finder (Ctrl+K, or a double click under the tabs): the address being typed in a card over the
//! page, where Enter opens a new tab.

use berilo_core::Profile;
use celestina_app::ViewCx;
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{
    address::{self, AddressPlace},
    copy, text_style,
    window::page_margins,
    Effect, Ui, PROFILE_LINE,
};
use crate::web::{finder, suggestions::Suggestion};

/// The sites it offers before anything is typed (spec, section 3).
const SITES: usize = 5;

impl Ui {
    pub fn finder_open(&self) -> bool {
        self.address.editing && self.address.place == AddressPlace::Finder
    }

    /// Whether the finder closed since this was last asked.
    pub fn take_finder_left(&mut self) -> bool {
        std::mem::take(&mut self.address.finder_left)
    }

    /// Opens the finder, or closes the one that is open. A full-screen page
    /// has no place for it.
    pub fn toggle_finder(&mut self, profile: &Profile) -> Vec<Effect> {
        if self.web.fullscreen.view().is_some() {
            return Vec::new();
        }
        if self.finder_open() {
            self.address_cancel();
            return Vec::new();
        }
        let effect = self.begin_editing(String::new(), AddressPlace::Finder);
        self.compact_open = false;
        self.address.items = self.finder_sites(profile);
        vec![effect]
    }

    /// Home's most visited sites as rows, with the title the history has.
    pub(super) fn finder_sites(&self, profile: &Profile) -> Vec<Suggestion> {
        let (history, visited) = self.address.visits();
        self.most_visited(profile, SITES)
            .into_iter()
            .map(|site| {
                let title = visited
                    .iter()
                    .rev()
                    .chain(history)
                    .find(|e| e.url == site.url && !e.title.is_empty())
                    .map_or_else(|| site.host.clone(), |e| e.title.clone());
                Suggestion::History {
                    title,
                    url: site.url,
                }
            })
            .collect()
    }
}

/// The card over the page area, or `None` while the finder is closed.
pub fn view(ui: &Ui, cx: &ViewCx<'_>) -> Option<View> {
    if !ui.finder_open() {
        return None;
    }
    let (side, ..) = page_margins(ui, cx.theme);
    let page = cx.size.0 - ui.sidebar_width() - PROFILE_LINE - 2.0 * side;
    let mut field = view::field(
        address::k_address_field(),
        address::FIELD,
        copy::SEARCH_PLACEHOLDER,
        text_style(cx.theme.type_scale.title, Weight::Regular, Role::TextHi),
    )
    .grow();
    field.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    Some(finder::view(
        field,
        ui.address().items(),
        ui.address().selected(),
        page,
        cx,
    ))
}
