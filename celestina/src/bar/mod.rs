//! The bar (parity spec §6): the pure half of the Island's wide surface.
//! [`layout`] places the zone capsules and the Island on the output and is
//! the one place that knows how the surface is anchored, [`view`] builds one
//! capsule [`View`](celestina_ui::View) per non-empty zone from the pieces
//! table, [`cells`] splits a capsule among its pieces for the pointer, and
//! [`silhouette`] turns the painted capsules into the blur and input
//! regions.
//!
//! Nothing here touches a surface, a painter or the event loop: every
//! function takes measured widths, a theme or a context and answers with
//! rects or views, so the Island (Task 6) only measures, places and paints.

/// The capsules' own spacing, logical px. Capsule geometry is the same in
/// every density (the compositor reserves it), so none of it comes from the
/// theme: the margin at the output's edge, the space between capsules, between
/// the pieces of one and between the parts of a piece.
pub const EDGE: f32 = 16.0;
pub const APART: f32 = 12.0;
pub const PIECE_GAP: f32 = 8.0;
pub const PART_GAP: f32 = 4.0;

pub mod cells;
pub mod layout;
pub mod silhouette;
pub mod view;
