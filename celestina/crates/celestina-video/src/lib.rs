//! The video picture of the app toolkit (ADR 0015 point 7): a libmpv player
//! that renders into a texture of the shared GL context, shown by the
//! window's painter like any picture.
#![forbid(unsafe_code)]

mod player;

pub use player::{Player, VideoError, VideoEvent};
