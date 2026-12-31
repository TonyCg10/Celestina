//! Berilo: the suite's browser, CEF off-screen under a native interface on
//! `celestina-app`. Product copy is in [`copy`].
#![forbid(unsafe_code)]

/// Berilo's freedesktop ID: Wayland `app_id`, icon and notification icon.
pub const APP_ID: &str = "org.celestina.Berilo";
/// The desktop entry made the default browser.
pub const DESKTOP_ENTRY: &str = "org.celestina.Berilo.desktop";

pub mod args;
pub use berilo_blocker as blocker;
pub use berilo_bridge as bridge;
pub use berilo_copy as copy;
pub use berilo_dark as dark;
pub use berilo_downloads as downloads;
pub use berilo_guard as guard;
pub use berilo_page::clipboard;
pub mod host;
pub mod instance;
pub use berilo_packages as packages;
pub use berilo_page::notify;
pub use berilo_page::shield;
pub use berilo_page_input as page_input;
pub use berilo_print as print;
pub use berilo_prompts as prompts;
pub use berilo_session_io as session_io;
pub use berilo_settings as prefs;
pub use berilo_settings_io as settings_io;
pub use berilo_settings_ui as prefs_ui;
pub use berilo_share as screenshare;
pub use berilo_tabs as tabs;
pub use berilo_ui as ui;
pub use berilo_vault_io as vault;
pub use berilo_web as web;
pub mod window;
