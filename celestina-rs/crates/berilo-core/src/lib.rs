//! Berilo's domain, free of any window. Grows chunk by chunk (plan `2026-12-20-berilo-plan.md`).

pub mod bookmarks;
pub mod confusables;
pub mod download;
pub mod history;
pub mod home;
pub mod import;
pub mod instance;
pub mod omnibox;
pub mod package;
pub mod permissions;
pub mod profile;
pub mod secret;
pub mod session;
pub mod site;
pub mod site_width;
pub mod space;
pub mod store;
pub mod tab;
pub mod url_display;

pub use bookmarks::Bookmarks;
pub use history::{Entry as HistoryEntry, History, HistoryError};
pub use profile::{Profile, ProfileId, Settings};
pub use session::{
    Session, SidebarLayout, SidebarMode, Undo, Window, SIDEBAR_DEFAULT, SIDEBAR_MAX, SIDEBAR_MIN,
};
pub use space::{Space, SpaceId};
pub use store::{load_session, save_session, StoreError};
pub use tab::{Tab, TabId, TabState};
