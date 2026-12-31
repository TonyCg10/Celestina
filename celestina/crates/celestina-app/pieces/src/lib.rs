//! Shared pieces of the suite's applications and shell (COH-1 C2): the
//! confirmation and unsaved-changes dialogs, the list row, the empty, busy and
//! error state, the banner, the chip, the hint, the selected tile and the page
//! frame with its search bar, the multi-line field and the disk-usage views. Each is
//! a function that returns a [`View`](celestina_ui::View) sized by the
//! theme's density and roundness.
//!
//! The only product copy is the dialogs' and the search button's (`copy`);
//! every other word comes from the caller.
#![forbid(unsafe_code)]

mod area;
pub mod copy;
mod dialog;
mod frame;
mod marks;
mod row;
mod start;
mod state;
pub mod usage;

pub use area::text_area;
pub use dialog::{
    cancel_key, confirm, confirm_key, dialog, discard_key, save_key, unsaved, Actions, Confirm,
};
pub use frame::{
    estimated_width, frame, search_button_key, search_shortcut, Frame, TRAILING_SHRINK,
};
pub use marks::{banner, chip, hint, tile_selected, Tone};
pub use row::{row, Cut, Lead, RowSpec};
pub use start::{recent_row, start, Recents, Start};
pub use state::{state, State, STATE_TILE};

use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::Key;

fn part(key: Key, name: &str) -> Key {
    Key::named(&format!("{key:?}/{name}"))
}

fn style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

#[cfg(test)]
mod tests;
