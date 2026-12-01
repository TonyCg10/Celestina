//! The status notifier tray (design §5.2, §5.5): the domain the tray host,
//! the Tray page and the capsule menu windows share, and the bus clients that
//! fill it. `model`, `menu` and `pane` touch no bus and no surface; `watcher`,
//! `item` and `dbusmenu` speak to peers on the bus (hostile input), and the
//! model's bounds apply to everything they bring in.

pub mod arrivals;
pub(crate) mod card;
pub mod dbusmenu;
pub mod item;
pub mod menu;
pub mod model;
pub(crate) mod pane;
#[cfg(test)]
pub(crate) mod test_bus;
pub mod watcher;

pub use model::{
    bound_items, bound_menu, bound_pixmaps, bound_text, choose_pixmap, pick_pixmap, scroll_steps,
    theme_dir, ItemId, ItemIdError, ItemsCoalescer, MenuEntry, MenuTree, NameHolder, Orientation,
    Pixmap, Status, TrayCommand, TrayEvent, TrayItem,
};
