//! The pinned tabs of the profile: a grid of three to five columns, the same in every space.

use berilo_core::{Profile, TabState};
use celestina_app::{Key, ViewCx};
use celestina_paint::Role;
use celestina_ui::{view, View};

use super::{centred, k_pin, tabs::row_spec, Ui, TAB_RADIUS};

/// The grid, or nothing when no tab is pinned. The favicon is a globe until
/// favicons are fetched.
pub fn pin_grid(ui: &Ui, profile: &Profile, _cx: &ViewCx<'_>) -> Option<View> {
    if profile.pinned.is_empty() {
        return None;
    }
    let columns = ui.settings.values.pin_columns.number();
    let mut grid = view::col(Key::named("pins")).gap(4.0);
    for (r, chunk) in profile.pinned.chunks(columns).enumerate() {
        let mut row = view::row(Key::indexed("pin-row", r as u64))
            .gap(4.0)
            .height(ui.pin_height());
        for tab in chunk {
            let key = k_pin(tab.id);
            let selected = ui.active == Some(tab.id);
            let role = if selected {
                Some(Role::AccentSoft)
            } else if ui.hover == Some(key) {
                Some(Role::RowHover)
            } else {
                None
            };
            let mut plate = centred(view::row(Key::indexed("pin-plate", tab.id.0)))
                .grow()
                .radius(TAB_RADIUS);
            plate.style.justify_content = taffy::JustifyContent::CENTER;
            if let Some(role) = role {
                plate = plate.fill(role);
            }
            plate = plate.child(super::favicons::tab_icon(
                ui,
                Key::named("pin-icon"),
                tab,
                super::favicons::TILE_FAVICON,
            ));
            if tab.state == TabState::Sleeping && !selected {
                plate = plate.opacity(super::tabs::SLEEPING);
            }
            row = row.child(view::pointer_area(key, row_spec()).grow().child(plate));
        }
        // A short last row keeps its cells the width of the full ones.
        for pad in chunk.len()..columns {
            row = row.child(view::row(Key::indexed("pin-pad", (r * columns + pad) as u64)).grow());
        }
        grid = grid.child(row);
    }
    Some(grid)
}
