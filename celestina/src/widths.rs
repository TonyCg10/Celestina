//! The named widths of the shell's menus and capsule sheets, logical px: the
//! roles they take their width from.

/// A menu of short rows: the session, the capture and the workspaces list.
pub const MENU_SHORT: f32 = 240.0;
/// A list of apps: the tray's hidden ones and the phone's.
pub const MENU_LIST: f32 = 280.0;
/// An app's own tray menu.
pub const MENU_APP: f32 = 300.0;

/// The volume and brightness sheets.
pub const SHEET_LEVEL: f32 = 320.0;
/// A page sheet: the clock, the system monitor and the storage devices.
pub const SHEET_PAGE: f32 = 360.0;
/// The sheet of one live activity: its title and detail whole, the line,
/// the percent and the buttons under them.
pub const SHEET_ACTIVITY: f32 = 520.0;
/// The wide sheet: the updates step, the peripherals and the widest a page
/// sheet grows.
pub const SHEET_WIDE: f32 = 420.0;
