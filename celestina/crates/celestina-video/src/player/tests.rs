//! The player's pure parts: the teardown order and the update flag. libmpv
//! and GL themselves are measured in a nest.

use std::{cell::RefCell, rc::Rc};

use super::*;

type Log = Rc<RefCell<Vec<&'static str>>>;

/// Stands for the session: libmpv's render context, then `Mpv`.
struct FakeSession(Log);

impl Drop for FakeSession {
    fn drop(&mut self) {
        self.0.borrow_mut().extend(["render context", "mpv"]);
    }
}

struct FakeTarget(Log);

impl Destroy for FakeTarget {
    fn destroy(&mut self) {
        self.0.borrow_mut().push("gl objects");
    }
}

#[test]
fn dropping_the_player_frees_the_render_context_first() {
    let log = Log::default();
    let parts = Parts {
        session: Some(FakeSession(Rc::clone(&log))),
        target: FakeTarget(Rc::clone(&log)),
    };
    drop(parts);
    assert_eq!(*log.borrow(), ["render context", "mpv", "gl objects"]);
}

#[test]
fn no_frame_is_drawn_without_an_update() {
    let flag = UpdateFlag::default();
    assert!(!flag.take(), "nothing new: nothing drawn");
    assert!(flag.set(), "the first update wakes the window");
    assert!(!flag.set(), "a second one folds into it");
    assert!(flag.take());
    assert!(!flag.take(), "drawn once per update");
}

#[test]
fn the_target_is_resized_only_on_size_change() {
    use celestina_wayland::egl::needs_new_target;
    assert!(needs_new_target(None, (360, 780)));
    assert!(!needs_new_target(Some((360, 780)), (360, 780)));
    assert!(needs_new_target(Some((360, 780)), (540, 1170)));
}
