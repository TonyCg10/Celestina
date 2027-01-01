//! What an app's video players get each frame (`App::video`): the shared GL
//! context, the painter to show a rendered texture with, a waker for the
//! renderer's thread and a graveyard for players dropped outside a frame.

use std::{any::Any, cell::RefCell, num::NonZeroU32, rc::Rc, sync::Arc};

use celestina_paint::Painter;
use celestina_wayland::egl::GlHandle;

use crate::{image::ImageHandle, window::WindowId};

/// Asks every surface of the app for a frame; callable from any thread (a
/// video renderer's update callback).
#[derive(Clone)]
pub struct Waker(Arc<dyn Fn() + Send + Sync>);

impl Waker {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(wake))
    }

    pub fn wake(&self) {
        (self.0)();
    }
}

impl std::fmt::Debug for Waker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Waker")
    }
}

/// What a dropped player leaves for the next frame: the picture to forget
/// and the rest, dropped with the GL context current.
struct Grave {
    image: Option<ImageHandle>,
    rest: Box<dyn Lingering>,
}

/// What may have to wait past the next frame before it is freed, because
/// freeing it now would block the loop.
pub trait Lingering {
    /// Whether it can be dropped without waiting; asked once a frame.
    fn gone(&mut self) -> bool;
}

/// What has nothing to wait for.
struct Now(#[allow(dead_code)] Box<dyn Any>);

impl Lingering for Now {
    fn gone(&mut self) -> bool {
        true
    }
}

/// Where a player dropped outside a frame waits for one: GL objects and a
/// video renderer may only be freed with the context current, so the
/// window frees what is buried here at the start of its next frame (before
/// `App::video`), forgetting each picture first. What is still
/// buried when the window goes is dropped with it.
#[derive(Clone, Default)]
pub struct Graveyard(Rc<RefCell<Vec<Grave>>>);

impl Graveyard {
    /// Leaves `rest` (and the picture `image` showed of it) to the next
    /// frame.
    pub fn bury(&self, image: Option<ImageHandle>, rest: Box<dyn Any>) {
        self.linger(image, Box::new(Now(rest)));
    }

    /// [`Graveyard::bury`] for what stays buried until a frame finds it
    /// [`Lingering::gone`]; the picture is forgotten at the next frame
    /// either way.
    pub fn linger(&self, image: Option<ImageHandle>, rest: Box<dyn Lingering>) {
        self.0.borrow_mut().push(Grave { image, rest });
    }

    /// Frees what is buried, in burial order: each picture is forgotten by
    /// `painter`, then the rest is dropped. Call with the context current.
    pub fn empty(&self, painter: &mut Painter) {
        let graves = std::mem::take(&mut *self.0.borrow_mut());
        for mut grave in graves {
            if let Some(image) = grave.image.take() {
                painter.release_pixmap(image.id);
            }
            self.keep_unless_gone(grave);
        }
    }

    fn keep_unless_gone(&self, mut grave: Grave) {
        if !grave.rest.gone() {
            self.0.borrow_mut().push(grave);
        }
    }

    /// How many players wait for a frame.
    pub fn len(&self) -> usize {
        self.0.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The frame a video player renders in: the shared GLES 3 context is
/// current, and the painter has not begun.
pub struct VideoCx<'a> {
    painter: &'a mut Painter,
    gl: &'a GlHandle,
    buffer: (u32, u32),
    window: Option<WindowId>,
    waker: &'a Waker,
    graveyard: &'a Graveyard,
}

impl<'a> VideoCx<'a> {
    /// The window host builds it for each frame.
    pub fn new(
        painter: &'a mut Painter,
        gl: &'a GlHandle,
        buffer: (u32, u32),
        window: Option<WindowId>,
        waker: &'a Waker,
        graveyard: &'a Graveyard,
    ) -> Self {
        Self {
            painter,
            gl,
            buffer,
            window,
            waker,
            graveyard,
        }
    }

    /// The shared context, for a renderer's GL loader and its target.
    pub fn gl(&self) -> &GlHandle {
        self.gl
    }

    /// The buffer size of the surface being drawn, px: what a renderer
    /// restores the viewport to.
    pub fn buffer(&self) -> (u32, u32) {
        self.buffer
    }

    /// The second window whose frame this is; `None` for the main window
    /// or a layer.
    pub fn window(&self) -> Option<WindowId> {
        self.window
    }

    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }

    pub fn graveyard(&self) -> Graveyard {
        self.graveyard.clone()
    }

    /// Shows the GL texture `texture` of `size` px, which the caller owns
    /// and deletes, as a picture (`Painter::adopt_texture`); `None`, and a
    /// line in the log, when the painter refuses it.
    pub fn adopt(&mut self, texture: NonZeroU32, size: (u32, u32)) -> Option<ImageHandle> {
        match self.painter.adopt_texture(texture, size) {
            Ok(id) => Some(ImageHandle { id, size }),
            Err(error) => {
                tracing::warn!(%error, "cannot adopt a video texture");
                None
            }
        }
    }

    /// Forgets an adopted picture (the texture stays its owner's).
    pub fn release(&mut self, image: ImageHandle) {
        self.painter.release_pixmap(image.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes its name to a shared log when dropped.
    struct Noted(&'static str, Rc<RefCell<Vec<&'static str>>>);

    impl Drop for Noted {
        fn drop(&mut self) {
            self.1.borrow_mut().push(self.0);
        }
    }

    #[test]
    fn a_buried_player_waits_for_the_next_frame() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let graveyard = Graveyard::default();
        graveyard.bury(None, Box::new(Noted("player", Rc::clone(&log))));
        assert_eq!(graveyard.len(), 1);
        assert!(log.borrow().is_empty(), "nothing is freed outside a frame");
    }

    struct Later(u8, #[allow(dead_code)] Noted);

    impl Lingering for Later {
        fn gone(&mut self) -> bool {
            self.0 = self.0.saturating_sub(1);
            self.0 == 0
        }
    }

    #[test]
    fn what_lingers_stays_buried_until_it_is_gone() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let graveyard = Graveyard::default();
        let noted = Noted("player", Rc::clone(&log));
        graveyard.linger(None, Box::new(Later(2, noted)));
        for (buried, dropped) in [(1, 0), (0, 1)] {
            let graves = std::mem::take(&mut *graveyard.0.borrow_mut());
            for grave in graves {
                graveyard.keep_unless_gone(grave);
            }
            assert_eq!((graveyard.len(), log.borrow().len()), (buried, dropped));
        }
    }

    #[test]
    fn the_waker_runs_its_wake() {
        let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = Arc::clone(&woken);
        let waker = Waker::new(move || {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        let other = waker.clone();
        std::thread::spawn(move || other.wake())
            .join()
            .expect("join");
        waker.wake();
        assert_eq!(woken.load(std::sync::atomic::Ordering::Relaxed), 2);
    }
}
