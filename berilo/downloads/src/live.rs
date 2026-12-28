//! A running download as a live notice on the shell's Island: what it says,
//! and when its notice closes.

use std::collections::HashMap;

use berilo_engine::{DownloadId, DownloadState, ViewId};
use celestina_core::live_notice::Face;

pub use celestina_core::{live_hint::CANCEL, live_notice::LiveNotice};

use crate::Row;

/// The product copy a notice uses, handed in by the window: this package
/// holds no words, and the copy package is built on top of it.
#[derive(Clone, Copy, Debug)]
pub struct Words {
    /// The summary of a download whose name is not to be said.
    pub nameless: &'static str,
    pub unknown_size: &'static str,
    pub cancel: &'static str,
    /// Bytes received of the total.
    pub progress: fn(u64, u64) -> String,
}

/// What an engine report about a download does to its notice.
#[derive(Debug, PartialEq, Eq)]
pub enum Notice {
    Show(Face),
    End,
    Keep,
}

/// The notices on screen and the view each download came from: a view that
/// closes reports nothing more about its downloads.
#[derive(Debug, Default)]
pub struct Shown(HashMap<u64, ViewId>);

impl Shown {
    pub fn show(&mut self, tag: u64, view: ViewId) {
        self.0.insert(tag, view);
    }

    pub fn end(&mut self, tag: u64) {
        self.0.remove(&tag);
    }

    /// Forgets the notices of `view`; the tags to end.
    pub fn closed(&mut self, view: ViewId) -> Vec<u64> {
        let tags: Vec<u64> = self
            .0
            .iter()
            .filter(|(_, of)| **of == view)
            .map(|(&tag, _)| tag)
            .collect();
        for tag in &tags {
            self.0.remove(tag);
        }
        tags
    }
}

/// The notice for download `id`, now in `state`. Any end closes it, also one
/// whose row is in another window; a running one without a row here is left
/// as it is.
pub fn notice(id: DownloadId, state: &DownloadState, rows: &[Row], words: &Words) -> Notice {
    if *state != DownloadState::Running {
        return Notice::End;
    }
    rows.iter()
        .find(|row| row.id == id)
        .map_or(Notice::Keep, |row| {
            Notice::Show(face(row, Some(&row.name), words))
        })
}

/// `name` is the row's, already cleaned by `safe_name`; `None` keeps it
/// unsaid. It goes in the summary, which no server reads as markup.
fn face(row: &Row, name: Option<&str>, words: &Words) -> Face {
    let total = row.total.filter(|total| *total > 0);
    Face {
        summary: name.unwrap_or(words.nameless).to_owned(),
        body: total.map_or_else(
            || words.unknown_size.to_owned(),
            |total| (words.progress)(row.received, total),
        ),
        percent: total
            .map(|total| (u128::from(row.received.min(total)) * 100 / u128::from(total)) as u8),
        actions: vec![(CANCEL.to_owned(), words.cancel.to_owned())],
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use berilo_engine::ViewId;

    use super::*;

    const WORDS: Words = Words {
        nameless: "nameless",
        unknown_size: "unknown",
        cancel: "stop",
        progress: |received, total| format!("{received}/{total}"),
    };

    fn row(total: Option<u64>) -> Row {
        Row {
            id: DownloadId(1),
            view: ViewId(1),
            name: "a.iso".to_owned(),
            path: PathBuf::from("/tmp/a.iso"),
            mime: String::new(),
            received: 1,
            total,
            state: DownloadState::Running,
            class: None,
            dangerous: false,
            gesture: true,
        }
    }

    #[test]
    fn an_unknown_total_has_no_value() {
        for total in [None, Some(0)] {
            let face = face(&row(total), Some("a.iso"), &WORDS);
            assert_eq!((face.body.as_str(), face.percent), ("unknown", None));
        }
        let known = face(&row(Some(4)), Some("a.iso"), &WORDS);
        assert_eq!((known.body.as_str(), known.percent), ("1/4", Some(25)));
        assert_eq!(known.actions, [(CANCEL.to_owned(), "stop".to_owned())]);
    }

    #[test]
    fn a_nameless_download_says_only_download() {
        assert_eq!(face(&row(None), None, &WORDS).summary, "nameless");
    }

    #[test]
    fn a_closed_view_ends_only_its_own_notices() {
        let mut shown = Shown::default();
        shown.show(1, ViewId(1));
        shown.show(2, ViewId(2));
        shown.show(3, ViewId(1));
        shown.end(3);
        assert_eq!(shown.closed(ViewId(1)), [1]);
        assert_eq!(shown.closed(ViewId(1)), [0u64; 0]);
        assert_eq!(shown.closed(ViewId(2)), [2]);
    }

    #[test]
    fn a_failed_download_closes_its_notice() {
        let rows = [row(None)];
        let of = |state| notice(DownloadId(1), &state, &rows, &WORDS);
        assert!(matches!(of(DownloadState::Running), Notice::Show(_)));
        for ended in [
            DownloadState::Failed,
            DownloadState::Cancelled,
            DownloadState::Done(PathBuf::from("/tmp/a.iso")),
        ] {
            assert_eq!(of(ended), Notice::End);
        }
        assert_eq!(
            notice(DownloadId(2), &DownloadState::Running, &rows, &WORDS),
            Notice::Keep
        );
    }
}
