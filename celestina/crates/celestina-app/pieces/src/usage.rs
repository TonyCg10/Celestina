//! The disk-usage views: the treemap of a folder and the list of what takes
//! the space, with the colours both share.

use celestina_ui::Key;

#[cfg(test)]
mod bench;
mod list;
mod treemap;

pub use list::{usage_list, UsageRow};
pub use treemap::{treemap, Tile, Tone};

/// The key of the part `name` of the view keyed `key`.
fn part(key: Key, name: &str) -> Key {
    Key::named(&format!("{key:?}/{name}"))
}
