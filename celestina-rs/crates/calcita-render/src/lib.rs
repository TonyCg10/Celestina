//! Calcita's page raster over hayro: open a PDF with a password, size its
//! pages, draw a tile of one into straight RGBA8, read a page's text, outline and links.

mod document;
mod error;
mod links;
mod outline;
mod search;
mod text;
mod tiles;

pub use document::{Document, Limits, Raster, Renderer};
pub use error::{OpenError, RenderError};
pub use links::{Link, LinkTarget};
pub use outline::OutlineItem;
pub use text::{Char, PageText};
pub use tiles::{PxRect, MAX_TILE_SIDE};
