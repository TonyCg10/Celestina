//! Why a PDF would not open or a tile would not draw.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    PasswordRequired,
    WrongPassword,
    Damaged(String),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PasswordRequired => f.write_str("the document needs a password"),
            Self::WrongPassword => f.write_str("the password does not open the document"),
            Self::Damaged(why) => write!(f, "the document is damaged: {why}"),
        }
    }
}

impl std::error::Error for OpenError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    NoSuchPage {
        index: usize,
        count: usize,
    },
    BadScale,
    BadRegion,
    /// The page's box is empty or not finite.
    BadPage,
    /// The renderer panicked on this page; the document is still usable.
    Failed,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchPage { index, count } => {
                write!(f, "page {index} of a document with {count} pages")
            }
            Self::BadScale => f.write_str("the scale must be finite and positive"),
            Self::BadRegion => write!(f, "a region side must be 1 to {} px", crate::MAX_TILE_SIDE),
            Self::BadPage => f.write_str("the page has no usable size"),
            Self::Failed => f.write_str("the page could not be drawn"),
        }
    }
}

impl std::error::Error for RenderError {}
