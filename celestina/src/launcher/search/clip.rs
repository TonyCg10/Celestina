//! The clipboard source: the previews the loop already holds.

use std::fmt;

use celestina_shell::launcher::fold;

use super::{bounded, has_terms, terms};
use crate::clipboard::{
    thumb::Thumb,
    worker::{Preview, Row},
};

/// A clipboard entry the query answers, by its position in the rows given.
/// Its `Debug` never prints the preview, as the worker's `Preview` does not.
#[derive(Clone, PartialEq, Eq)]
pub enum ClipHit {
    Text {
        index: usize,
        preview: String,
    },
    Image {
        index: usize,
        bytes: usize,
        thumb: Option<Thumb>,
    },
}

impl fmt::Debug for ClipHit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text { index, preview } => formatter
                .debug_struct("Text")
                .field("index", index)
                .field("bytes", &preview.len())
                .finish(),
            Self::Image { index, bytes, .. } => formatter
                .debug_struct("Image")
                .field("index", index)
                .field("bytes", bytes)
                .finish(),
        }
    }
}

/// The rows `query` answers: every text row for a query without terms, and
/// the images only for a blank query; with
/// terms, the text rows whose folded preview holds them all, in the rows'
/// order. Only the preview is searched, never the entry.
#[must_use]
pub fn hits(rows: &[Row], query: &str) -> Vec<ClipHit> {
    let terms = terms(query);
    let blank = query.trim().is_empty();
    rows.iter()
        .filter_map(|row| match &row.preview {
            Preview::Text(text) => {
                (terms.is_empty() || has_terms(&fold(text), &terms)).then(|| ClipHit::Text {
                    index: row.index,
                    preview: bounded(text),
                })
            }
            Preview::Png { bytes, thumb } => blank.then(|| ClipHit::Image {
                index: row.index,
                bytes: *bytes,
                thumb: thumb.clone(),
            }),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::worker::Preview;

    fn text(index: usize, preview: &str) -> Row {
        Row {
            index,
            preview: Preview::Text(preview.to_owned()),
        }
    }

    fn image(index: usize, bytes: usize) -> Row {
        Row {
            index,
            preview: Preview::Png {
                bytes,
                thumb: Thumb::new(1, 1, vec![0, 0, 0, 255]),
            },
        }
    }

    fn rows() -> Vec<Row> {
        vec![
            text(0, "Hello World"),
            image(1, 2048),
            text(2, "other hello text"),
            text(3, "nothing"),
        ]
    }

    fn indexes(hits: &[ClipHit]) -> Vec<usize> {
        hits.iter()
            .map(|hit| match hit {
                ClipHit::Text { index, .. } | ClipHit::Image { index, .. } => *index,
            })
            .collect()
    }

    #[test]
    fn an_empty_query_lists_every_row_in_order() {
        let got = hits(&rows(), "  ");
        assert_eq!(indexes(&got), [0, 1, 2, 3]);
        assert!(matches!(
            &got[1],
            ClipHit::Image {
                bytes: 2048,
                thumb: Some(_),
                ..
            }
        ));
        assert!(matches!(&got[0], ClipHit::Text { preview, .. } if preview == "Hello World"));
    }

    #[test]
    fn terms_keep_the_text_rows_that_have_all_of_them() {
        assert_eq!(indexes(&hits(&rows(), "hello")), [0, 2]);
        assert_eq!(indexes(&hits(&rows(), "HELLO text")), [2]);
        assert!(hits(&rows(), "absent").is_empty());
    }

    #[test]
    fn an_image_row_is_absent_once_the_query_has_terms() {
        let only = vec![image(0, 10)];
        assert_eq!(hits(&only, "").len(), 1);
        assert!(hits(&only, "a").is_empty());
    }

    #[test]
    fn debug_never_prints_a_preview() {
        let hits = hits(&[text(0, "hunter2")], "");
        assert!(!format!("{hits:?}").contains("hunter2"));
    }

    #[test]
    fn a_query_of_punctuation_lists_text_rows_but_no_image() {
        let hits = hits(&rows(), "...");
        assert!(hits.iter().all(|hit| matches!(hit, ClipHit::Text { .. })));
        assert_eq!(hits.len(), 3);
    }
}
