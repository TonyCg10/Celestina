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

/// Stands for an attached player's session: its render context, then the
/// client handle it was made on.
struct FakeAttached(Log);

impl Drop for FakeAttached {
    fn drop(&mut self) {
        self.0.borrow_mut().extend(["render context", "client"]);
    }
}

#[test]
fn closing_drops_render_context_before_client() {
    // The player takes the client it renders on; the core stays the engine's.
    let attach: fn(Mpv, &VideoCx<'_>) -> Result<Player, VideoError> = Player::attach;
    let _ = attach;
    let log = Log::default();
    drop(Parts {
        session: Some(FakeAttached(Rc::clone(&log))),
        target: FakeTarget(Rc::clone(&log)),
    });
    assert_eq!(*log.borrow(), ["render context", "client", "gl objects"]);

    // libmpv itself: the engine closing its core (its handle destroyed)
    // leaves a client a player holds answered, and the client going last
    // ends the core.
    let core = Mpv::with_initializer(|init| {
        init.set_property("vo", "libmpv".to_owned())?;
        init.set_property("ao", "null".to_owned())?;
        init.set_property("config", "no".to_owned())
    })
    .expect("libmpv must be present to run the player tests");
    let client = core.create_client(None).expect("a client handle");
    core.command("stop", &[]).expect("the engine stops it");
    drop(core);
    assert_eq!(
        client.get_property::<String>("vo").ok().as_deref(),
        Some("libmpv"),
        "the client outlives the engine's handle"
    );
    drop(client);
}

/// A target of the window's shape made libmpv bake bars into the picture,
/// which the stage then cut in half.
#[test]
fn a_picture_takes_the_videos_shape_inside_its_room() {
    assert_eq!(super::fitted((1920, 1080), (940, 1000)), (940, 529));
    assert_eq!(super::fitted((1080, 1920), (940, 1000)), (563, 1000));
    assert_eq!(super::fitted((640, 360), (1920, 1080)), (1920, 1080));
}

#[test]
fn a_video_is_over_only_once_idle_and_without_output() {
    let mut state = Playing::default();
    state.set("vo-configured", true);
    assert!(!state.over(), "playing");
    state.set("idle-active", true);
    assert!(!state.over(), "idle, its output still up");
    state.set("vo-configured", false);
    assert!(state.over());
}
