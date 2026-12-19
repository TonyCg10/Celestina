//! Tests of the drag source's pure parts: how a drag ends, the bytes a
//! writer sends, and the icon's pixels.

use std::{io::Read, sync::Arc};

use super::*;

#[test]
fn a_cancelled_drop_ends_the_drag_normally() {
    // kitty takes the drop and then cancels the source: still a drop.
    let mut flight = Flight {
        origin: SurfaceId(3),
        dropped: false,
    };
    flight.dropped = true;
    let (origin, event) = flight.end();
    assert_eq!(origin, SurfaceId(3));
    assert!(matches!(
        event,
        InputEvent::DragEnded {
            dropped: true,
            action: None
        }
    ));

    let let_go_over_nothing = Flight {
        origin: SurfaceId(3),
        dropped: false,
    };
    assert!(matches!(
        let_go_over_nothing.end().1,
        InputEvent::DragEnded {
            dropped: false,
            action: None
        }
    ));
}

#[test]
fn the_offered_bytes_are_exact() {
    let payload = b"file:///home/a/V%C3%ADdeo%201.mp4\r\n".to_vec();
    let (mut reader, writer) = std::io::pipe().expect("pipe");
    let worker = spawn_writer(writer, Arc::new(payload.clone())).expect("writer");
    let mut got = Vec::new();
    reader.read_to_end(&mut got).expect("read");
    worker.join();
    assert_eq!(got, payload);
}

#[test]
fn a_payload_over_the_bound_does_not_fit() {
    assert!(payload_fits(&vec![0; MAX_PAYLOAD_BYTES]));
    assert!(!payload_fits(&vec![0; MAX_PAYLOAD_BYTES + 1]));
}

#[test]
fn the_icon_is_premultiplied_bgra_at_its_opacity() {
    let icon = DragIcon {
        rgba: vec![200, 100, 50, 255, 0, 0, 0, 0],
        size: (2, 1),
        opacity: 0.5,
    };
    let argb = icon.argb_premultiplied().expect("an icon");
    assert_eq!(argb, vec![25, 50, 100, 128, 0, 0, 0, 0]);
}

#[test]
fn a_picture_whose_bytes_do_not_match_its_size_is_no_icon() {
    let short = DragIcon {
        rgba: vec![0; 7],
        size: (2, 1),
        opacity: 1.0,
    };
    assert!(short.argb_premultiplied().is_none());
    let too_big = DragIcon {
        rgba: vec![0; (MAX_ICON_SIDE as usize + 1) * 4],
        size: (MAX_ICON_SIDE + 1, 1),
        opacity: 1.0,
    };
    assert!(too_big.argb_premultiplied().is_none());
}
