//! The pointer area of an app window (pan, crop, ink, rubber band): the UI toolkit's node, whose
//! cursor the window host sets on every motion and whose drag Escape cancels before any shortcut.
#![forbid(unsafe_code)]

pub use celestina_ui::{view::pointer_area, ButtonMask, CursorShape, PointerSpec};

#[cfg(test)]
mod tests {
    use celestina_paint::Rect;
    use celestina_ui::{view, Key, PointerPhase, UiEvent};

    use super::*;
    use crate::controls::bench::{Bench, Stage};

    const XKB_KEY_ESCAPE: u32 = 0xff1b;

    fn area() -> Key {
        Key::named("area")
    }

    /// A 200×100 area at the window's top left: Crosshair over its first
    /// 20 px, Grab elsewhere, Grabbing while dragged.
    fn bench() -> Bench<Stage> {
        Bench::new(Stage::new(|cx| {
            let corner = Rect {
                x: 0.0,
                y: 0.0,
                w: 20.0,
                h: 20.0,
            };
            let spec = PointerSpec {
                cursor: CursorShape::Grab,
                cursor_regions: vec![(corner, CursorShape::Crosshair)],
                drag_cursor: Some(CursorShape::Grabbing),
                ..PointerSpec::default()
            };
            view::col(Key::named("root"))
                .size(cx.size.0, cx.size.1)
                .child(pointer_area(area(), spec).size(200.0, 100.0))
        }))
    }

    fn phases(b: &Bench<Stage>) -> Vec<PointerPhase> {
        let events = &b.app().events;
        let phase = |ev: &UiEvent| match ev {
            UiEvent::Pointer(key, p) if *key == area() => Some(p.phase),
            _ => None,
        };
        events.iter().filter_map(phase).collect()
    }

    #[test]
    fn the_window_takes_the_area_cursor_and_keeps_it_while_dragged() {
        let mut b = bench();
        b.move_to(10.0, 10.0);
        assert_eq!(b.fx.cursors.last(), Some(&CursorShape::Crosshair));
        b.move_to(100.0, 50.0);
        assert_eq!(b.fx.cursors.last(), Some(&CursorShape::Grab));
        b.press_at(100.0, 50.0);
        assert_eq!(b.fx.cursors.last(), Some(&CursorShape::Grabbing));
        b.move_to(400.0, 300.0);
        assert_eq!(b.fx.cursors.last(), Some(&CursorShape::Grabbing));
        b.release_at(400.0, 300.0);
        assert_eq!(b.fx.cursors.last(), Some(&CursorShape::Default));
        use PointerPhase::*;
        let seen = [Enter, Move, Move, Press, Drag, Release, Leave];
        assert_eq!(phases(&b), seen);
    }

    #[test]
    fn escape_cancels_the_drag_and_reaches_nothing_else() {
        let mut b = bench();
        b.press_at(100.0, 50.0);
        b.key(XKB_KEY_ESCAPE);
        assert_eq!(phases(&b).last(), Some(&PointerPhase::Cancel));
        assert!(!b.app().events.contains(&UiEvent::Escape));
        assert_eq!(b.fx.cursors.last(), Some(&CursorShape::Grab));
    }
}
