//! The drag's state table: start, cursor, end, what makes it stale and which
//! pictures are freed.

use celestina_app_kit::image::ImageHandle;

use super::*;

const A: ViewId = ViewId(1);
const B: ViewId = ViewId(2);

fn image() -> DragImage {
    DragImage {
        rgba: vec![0; 16],
        pixels: (2, 2),
        size: (2, 2),
        hotspot: (1, 1),
    }
}

fn handle() -> Option<ImageHandle> {
    Some(ImageHandle {
        id: celestina_paint::PixmapId(1),
        size: (2, 2),
    })
}

#[test]
fn only_the_view_that_started_it_moves_and_ends_it() {
    let mut drag = Drag::default();
    assert!(!drag.moved(1.0, 1.0));
    assert!(!drag.cursor(A, DragOp::Copy));
    drag.start(A, None);
    assert!(drag.moved(2.0, 2.0));
    assert!(!drag.refused());
    assert!(!drag.cursor(B, DragOp::None));
    assert!(drag.cursor(A, DragOp::None));
    assert!(drag.refused());
    assert!(drag.cursor(A, DragOp::Move));
    assert!(!drag.refused());
    assert!(!drag.end(B));
    assert!(drag.end(A));
    assert!(!drag.end(A), "it ends once");
    assert_eq!(drag.view(), None);
}

#[test]
fn another_tab_or_a_sheet_makes_it_stale() {
    let mut drag = Drag::default();
    assert_eq!(drag.stale(Some(A), true), None);
    drag.start(A, None);
    assert_eq!(drag.stale(Some(A), false), None);
    assert_eq!(drag.stale(Some(B), false), Some(A));
    assert_eq!(drag.stale(None, false), Some(A));
    assert_eq!(drag.stale(Some(A), true), Some(A));
}

#[test]
fn the_picture_is_uploaded_once_shown_to_its_view_and_freed() {
    let mut drag = Drag::default();
    drag.start(A, Some(image()));
    assert!(drag.view_over(Some(A)).is_none(), "not uploaded yet");
    assert!(drag.upload(|_, _| handle()).is_empty());
    assert!(drag.upload(|_, _| None).is_empty(), "not uploaded again");
    assert!(drag.view_over(Some(A)).is_some());
    assert!(drag.view_over(Some(B)).is_none());
    drag.end(A);
    assert_eq!(drag.upload(|_, _| handle()).len(), 1);
    assert!(drag.upload(|_, _| handle()).is_empty());
    // A new drag frees the picture of one it replaces.
    drag.start(A, Some(image()));
    drag.upload(|_, _| handle());
    drag.start(B, None);
    assert_eq!(drag.upload(|_, _| handle()).len(), 1);
}
