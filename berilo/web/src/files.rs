//! Files another app drags over the page or drops on it: which view they are
//! over, and what a drop names.

use std::path::PathBuf;

use berilo_engine::seam::{ViewId, DRAG_FILES_MAX};
use celestina_core::file_uri;

/// The local files a dropped URI list names, at most [`DRAG_FILES_MAX`].
pub fn named(uri_list: &[u8]) -> Vec<PathBuf> {
    let mut paths = file_uri::from_uri_list(uri_list);
    paths.truncate(DRAG_FILES_MAX);
    paths
}

/// The view of one window that files are over.
#[derive(Default)]
pub struct Files {
    over: Option<ViewId>,
    /// The view they were last over: the one a drop, read later, was meant for.
    aimed: Option<ViewId>,
    /// The page area's place in the window.
    origin: (f32, f32),
}

impl Files {
    pub fn set_origin(&mut self, origin: (f32, f32)) {
        self.origin = origin;
    }

    /// A place of the window in the page area's px.
    pub fn in_page(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (x - self.origin.0, y - self.origin.1)
    }

    /// They are over `view`; the view they left for it, whose hover ends.
    pub fn over(&mut self, view: ViewId) -> Option<ViewId> {
        self.aimed = Some(view);
        self.over.replace(view).filter(|left| *left != view)
    }

    /// The view left the document the files were over.
    pub fn forget(&mut self, view: ViewId) {
        self.aimed.take_if(|aimed| *aimed == view);
    }

    /// No drop may follow what the files were over.
    pub fn disaim(&mut self) {
        self.aimed = None;
    }

    /// Whether a drop may reach `front`: the files were over it, and it is
    /// still the page they were over.
    pub fn take_aim(&mut self, front: ViewId) -> bool {
        self.aimed.take() == Some(front)
    }

    /// They left the page or were dropped; the view whose hover ends.
    pub fn end(&mut self) -> Option<ViewId> {
        self.over.take()
    }

    /// The same once another view is in front or Berilo shows something over
    /// the page (`covered`).
    pub fn stale(&mut self, front: Option<ViewId>, covered: bool) -> Option<ViewId> {
        self.over.take_if(|over| covered || Some(*over) != front)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: ViewId = ViewId(1);
    const B: ViewId = ViewId(2);

    #[test]
    fn a_drop_names_local_files_only_and_no_more_than_the_cap() {
        let list = b"https://a.example/x\r\nb/c\r\nfile://host/d\r\ndata:,e\r\nfile:///f\r\n";
        assert_eq!(named(list), [PathBuf::from("/f")]);
        let many: String = (0..DRAG_FILES_MAX + 5)
            .map(|n| format!("file:///{n}\r\n"))
            .collect();
        assert_eq!(named(many.as_bytes()).len(), DRAG_FILES_MAX);
        assert!(named(b"").is_empty());
    }

    #[test]
    fn a_hover_ends_once_by_leaving_or_by_the_page_going() {
        let mut files = Files::default();
        assert_eq!(files.end(), None);
        assert_eq!(files.over(A), None);
        assert_eq!(files.over(A), None);
        assert_eq!(files.stale(Some(A), false), None);
        assert_eq!(files.over(B), Some(A));
        assert_eq!(files.stale(Some(A), false), Some(B));
        assert_eq!(files.end(), None);
        files.over(A);
        assert_eq!(files.stale(Some(A), true), Some(A));
        files.over(A);
        assert_eq!(files.stale(None, false), Some(A));
        files.over(A);
        assert_eq!(files.end(), Some(A));
    }

    #[test]
    fn a_drop_reaches_only_the_page_the_files_were_over() {
        let mut files = Files::default();
        files.over(A);
        files.end();
        assert!(!files.take_aim(B), "another tab by the time they were read");
        files.over(A);
        files.forget(A);
        assert!(!files.take_aim(A), "the page navigated");
        files.over(A);
        files.end();
        assert!(files.take_aim(A));
        assert!(!files.take_aim(A), "once");
        files.over(A);
        files.disaim();
        assert!(!files.take_aim(A), "something came over the page");
    }

    #[test]
    fn a_place_of_the_window_is_read_in_the_page_area() {
        let mut files = Files::default();
        files.set_origin((64.0, 40.0));
        assert_eq!(files.in_page((70.0, 41.0)), (6.0, 1.0));
    }
}
