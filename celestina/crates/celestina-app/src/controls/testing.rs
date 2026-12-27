//! What a view's tests share, for this crate's own and for an application's
//! (feature `test-support`): a fixed-advance measure and the lookups over a
//! laid-out tree or a view.
#![forbid(unsafe_code)]

#[cfg(feature = "test-support")]
pub mod fit;

#[cfg(test)]
pub(crate) use super::bench::*;

pub use celestina_app_kit::testing::{
    assert_no_cut_labels, label_in, laid_out, measure, rect_of, texts,
};
