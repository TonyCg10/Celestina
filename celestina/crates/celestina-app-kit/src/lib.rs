//! The parts of the suite's app toolkit that need no window host: the top
//! bar and the side list, the fake-or-real switch and argument helpers, the
//! glyph outlines, the password field's node, the motion of controls between
//! frames and the drag watch. `celestina-app` builds its host on them and
//! re-exports what an app uses, so apps name `celestina_app`, not this crate.
//! Split from `celestina-app` (SEL-RUST-1) to keep each crate under the
//! workspace's size cap.
#![forbid(unsafe_code)]

#[cfg(feature = "activation")]
pub mod activation;
pub mod animated;
pub mod args;
pub mod dialog;
pub mod drag;
pub mod file_icon;
#[cfg(any(test, feature = "test-support"))]
pub mod fit;
pub mod glyph;
pub mod grid;
pub mod image;
pub mod label;
pub mod label_clock;
pub mod list;
pub mod media;
pub mod menu;
pub mod mode;
pub mod motion;
pub mod nav;
pub mod notice;
pub mod page;
#[cfg(feature = "pictures")]
pub mod pictures;
#[cfg(feature = "portal")]
pub mod portal;
pub mod qr;
pub mod scroll;
pub mod secret;
pub mod selection;
pub mod size;
pub mod table;
pub mod testing;
pub mod topbar;
pub mod type_ahead;
pub mod video;
pub mod window;
pub mod worker;

/// The border widths, for the contract crate.
pub use celestina_tokens::border;
