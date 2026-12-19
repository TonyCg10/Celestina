//! What a drop writes (Qt `fileops.rs` `drop_paths`): dragged entries go
//! through the same plan and paste as the clipboard. Also the spring-open
//! hover and which drop moves.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use celestina_app::{DragActions, DropAction};

/// A drag held over a folder this long opens it ("token candidate").
pub const SPRING_AFTER: Duration = Duration::from_millis(800);

/// What a drag out of the window offers: a move or a copy.
pub const OFFERED: DragActions = DragActions {
    copy: true,
    moves: true,
};

/// Whether a drop is a move: only when the compositor chose one (Shift for
/// a drag from another app, no Ctrl for one of ours).
pub fn moves(action: Option<DropAction>) -> bool {
    action == Some(DropAction::Move)
}

/// The folder a drag has been held over, and since when.
#[derive(Debug, Default)]
pub struct Spring {
    over: Option<(PathBuf, Instant)>,
}

impl Spring {
    /// The drag is over `folder` now (`None`: over no folder or gone). The
    /// time counts from the first hover over the same folder.
    pub fn hover(&mut self, folder: Option<PathBuf>, now: Instant) {
        match (&self.over, folder) {
            (Some((held, _)), Some(folder)) if *held == folder => {}
            (_, Some(folder)) => self.over = Some((folder, now)),
            (_, None) => self.over = None,
        }
    }

    /// The folder to open at `now`, once; nothing before the delay.
    pub fn due(&mut self, now: Instant) -> Option<PathBuf> {
        let ready = self
            .over
            .as_ref()
            .is_some_and(|(_, since)| now.duration_since(*since) >= SPRING_AFTER);
        if ready {
            self.over.take().map(|(folder, _)| folder)
        } else {
            None
        }
    }

    /// Whether a folder waits for its delay (the window keeps its frames).
    pub fn waiting(&self) -> bool {
        self.over.is_some()
    }
}

/// The dropped entries worth writing into `dest`: a folder dropped on
/// itself, or an entry dropped into the folder it already lives in, is
/// nothing to do rather than an error.
pub fn sources(dropped: Vec<PathBuf>, dest: &Path) -> Vec<PathBuf> {
    dropped
        .into_iter()
        .filter(|source| source != dest && source.parent() != Some(dest))
        .collect()
}
