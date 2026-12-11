//! The contract between an application and its window: [`App`], what its
//! view is built with ([`ViewCx`]), what it may ask of the window
//! ([`AppCx`]), how the window is opened ([`WindowOptions`]) and [`run`].
#![forbid(unsafe_code)]

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use celestina_paint::{default_font_dirs, Rect, TextSystem, Theme};
use celestina_ui::{Key, Tree, UiEvent, View};
use celestina_wayland::{Config, RuntimeGone, WindowSpec};
use taffy::Display;

use crate::{
    appearance::{self, Reading},
    error::AppError,
    host::Host,
};

/// An application: its state, the view of its one window and its handlers.
pub trait App: 'static {
    /// What the app's workers send through the [`Sender`] `run` gives them.
    type Message: Send + 'static;
    /// The whole window, rebuilt on every change.
    fn view(&self, cx: &ViewCx<'_>) -> View;
    /// A click, an activation, a field or slider change, a scroll.
    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>);
    /// A message a worker sent.
    fn message(&mut self, msg: Self::Message, cx: &mut AppCx<'_>);
    /// A shortcut of `WindowOptions::shortcuts` fired.
    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>);
    /// The compositor asked to close. The default quits.
    fn close_requested(&mut self, cx: &mut AppCx<'_>) {
        cx.quit();
    }
    /// Before each frame's view is built: advance what moves with time.
    /// The default does nothing.
    fn tick(&mut self, _cx: &mut TickCx<'_>) {}
}

/// What a tick sees: the frame's time, reduced motion and the last layout
/// (the one of the frame before), and where it asks for another frame.
pub struct TickCx<'a> {
    now: Instant,
    reduced_motion: bool,
    tree: &'a Tree,
    /// The view the tree last laid out; `None` before the first layout.
    laid_out: Option<&'a View>,
    redraw: bool,
}

impl<'a> TickCx<'a> {
    /// A tick at `now` over `tree`, laid out last from `laid_out`.
    pub(crate) fn new(
        now: Instant,
        reduced_motion: bool,
        tree: &'a Tree,
        laid_out: Option<&'a View>,
    ) -> TickCx<'a> {
        TickCx {
            now,
            reduced_motion,
            tree,
            laid_out,
            redraw: false,
        }
    }

    /// Whether the tick asked for another frame.
    pub(crate) fn wants_redraw(&self) -> bool {
        self.redraw
    }
}

impl TickCx<'_> {
    /// The time of the frame being built.
    pub fn now(&self) -> Instant {
        self.now
    }

    /// The person asked for reduced motion.
    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// The rectangle the last layout gave the node keyed `key`, in logical
    /// px of the window; `None` before the first layout or when the node is
    /// not shown (absent, hidden or leaving). Keys are matched as
    /// `Tree::node_by_key` matches them: the first in paint order.
    pub fn rect_of(&self, key: Key) -> Option<Rect> {
        let view = self.laid_out?;
        if !shows(view, key) {
            return None;
        }
        self.tree.node_by_key(key).map(|id| self.tree.rect(id))
    }

    /// The key and rectangle of the node holding the keyboard focus, when it
    /// is a strict descendant of the node keyed `key`; `None` before the
    /// first layout.
    pub fn focused_within(&self, key: Key) -> Option<(Key, Rect)> {
        self.laid_out?;
        let focused = self.tree.highlight().focused?;
        let mut ancestor = self.tree.parent_of(focused);
        while let Some(id) = ancestor {
            if self.tree.key_of(id) == key {
                return Some((self.tree.key_of(focused), self.tree.rect(focused)));
            }
            ancestor = self.tree.parent_of(id);
        }
        None
    }

    /// Asks for another frame after this one.
    pub fn redraw(&mut self) {
        self.redraw = true;
    }
}

/// Whether `view` shows a node keyed `key`: one outside every subtree whose
/// display is none.
fn shows(view: &View, key: Key) -> bool {
    if view.style.display == Display::None {
        return false;
    }
    view.key == key || view.children.iter().any(|child| shows(child, key))
}

/// What a view is built with.
pub struct ViewCx<'a> {
    /// The theme at the current text scale.
    pub theme: &'a Theme,
    /// Logical size of the window.
    pub size: (f32, f32),
    /// The factor of the appearance file's text scale, already applied to
    /// `theme.type_scale`.
    pub text_scale: f32,
    /// The person asked for reduced motion.
    pub reduced_motion: bool,
    /// The window holds the keyboard focus.
    pub activated: bool,
}

/// What the window does for the app, applied right after the app's handler
/// returns. The host implements it over the runtime's controls; tests record
/// the calls.
pub(crate) trait Effects {
    /// Schedules the window's next frame.
    fn redraw(&mut self);
    /// Stops the loop; `run` returns.
    fn quit(&mut self);
    /// Sets the window's title.
    fn set_title(&mut self, title: &str);
    /// Asks the compositor to focus the window.
    fn activate(&mut self);
    /// Offers `text` to the clipboard; whether the offer was taken.
    fn copy(&mut self, text: String) -> bool;
}

/// What an app's handler may ask of its window.
pub struct AppCx<'a> {
    fx: &'a mut dyn Effects,
    focus: &'a mut Option<Key>,
}

impl<'a> AppCx<'a> {
    /// A context over `fx`, recording a focus request in `focus`.
    pub(crate) fn new(fx: &'a mut dyn Effects, focus: &'a mut Option<Key>) -> AppCx<'a> {
        AppCx { fx, focus }
    }
}

impl AppCx<'_> {
    /// Builds and paints the view again: the app's state changed.
    pub fn redraw(&mut self) {
        self.fx.redraw();
    }

    /// Ends the loop; `run` returns once the window is gone.
    pub fn quit(&mut self) {
        self.fx.quit();
    }

    /// Sets the window's title.
    pub fn set_title(&mut self, title: &str) {
        self.fx.set_title(title);
    }

    /// Asks the compositor to focus the window. niri raises a window that
    /// held the keyboard before; one that never held it is only marked
    /// urgent.
    pub fn activate(&mut self) {
        self.fx.activate();
    }

    /// Offers `text` to the clipboard. `false` when the offer is refused
    /// (over the paste bound, or no data device).
    pub fn copy(&mut self, text: String) -> bool {
        self.fx.copy(text)
    }

    /// Moves the keyboard focus to the focusable node keyed `key`, now when
    /// it is shown, else once the next view shows it.
    pub fn focus(&mut self, key: Key) {
        *self.focus = Some(key);
    }
}

/// A key combination that fires [`App::shortcut`] with `id`, before the
/// view sees the key. The modifiers must match exactly; Logo is never held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub id: u16,
    /// The xkb keysym the key produces with these modifiers held (with
    /// Shift, the shifted keysym).
    pub keysym: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// How the window is opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowOptions {
    /// The application id the compositor matches the desktop entry and the
    /// window rules with.
    pub app_id: &'static str,
    pub title: String,
    /// Logical size used until the compositor configures another.
    pub size: (u32, u32),
    /// The smallest logical size the window accepts, if any.
    pub min_size: Option<(u32, u32)>,
    pub shortcuts: Vec<Shortcut>,
    /// Stops the loop after this long; for examples and smoke runs.
    pub exit_after: Option<Duration>,
}

impl WindowOptions {
    /// The runtime's description of the window these options open: no
    /// largest size.
    pub fn window_spec(&self) -> WindowSpec {
        WindowSpec {
            app_id: self.app_id,
            title: self.title.clone(),
            size: self.size,
            min_size: self.min_size,
            max_size: None,
        }
    }
}

/// Publishes an app's messages into the loop from any thread; workers clone
/// it. It wraps the runtime's [`celestina_wayland::Sender`], which also
/// carries the host's own messages.
pub struct Sender<M>(celestina_wayland::Sender<HostMessage<M>>);

impl<M> Sender<M> {
    /// Wraps the runtime's sender of the host's messages.
    pub(crate) fn new(inner: celestina_wayland::Sender<HostMessage<M>>) -> Sender<M> {
        Sender(inner)
    }

    /// Queues `msg` for [`App::message`]; fails once the loop is gone.
    pub fn send(&self, msg: M) -> Result<(), RuntimeGone> {
        self.0.send(HostMessage::App(msg))
    }
}

impl<M> Clone for Sender<M> {
    fn clone(&self) -> Self {
        Sender(self.0.clone())
    }
}

impl<M> std::fmt::Debug for Sender<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Sender")
    }
}

/// What reaches the host through the loop's channel.
pub(crate) enum HostMessage<M> {
    /// Sent once from `run`'s setup, which has no `RuntimeCtl`: create the
    /// window.
    Start,
    /// The appearance follower read the file.
    Appearance(Reading),
    /// A message of the app's workers.
    App(M),
}

/// Runs one window until the app quits. `setup` starts the app's workers.
///
/// # Errors
///
/// [`AppError::Runtime`] when the runtime cannot start or the window cannot
/// be created, [`AppError::Paint`] when the painter cannot be made and
/// [`AppError::Text`] when the fonts are missing.
pub fn run<A: App>(
    app: A,
    options: WindowOptions,
    setup: impl FnOnce(Sender<A::Message>),
) -> Result<(), AppError> {
    let fonts = TextSystem::new(&default_font_dirs())?;
    let failure = Rc::new(Cell::new(None));
    // The window's first frame already shows the file's values; the
    // follower's first delivery is the same reading.
    let host = Host::new(
        app,
        &options,
        celestina_settings::load(),
        Some(fonts),
        Rc::clone(&failure),
    );
    let config = Config {
        exit_after: options.exit_after,
        ..Config::default()
    };
    let mut follower = None;
    celestina_wayland::run(config, host, |sender, _| {
        // A loop that is gone has nobody to start.
        let _ = sender.send(HostMessage::Start);
        follower = Some(appearance::follow(sender.clone()));
        setup(Sender::new(sender));
    })?;
    drop(follower);
    match failure.take() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_options_carry_the_spec() {
        let options = WindowOptions {
            app_id: "org.celestina.Test",
            title: "Test".to_owned(),
            size: (880, 640),
            min_size: Some((560, 420)),
            shortcuts: Vec::new(),
            exit_after: None,
        };
        let spec = options.window_spec();
        assert_eq!(spec.app_id, "org.celestina.Test");
        assert_eq!(spec.title, "Test");
        assert_eq!(spec.size, (880, 640));
        assert_eq!(spec.min_size, Some((560, 420)));
        assert_eq!(spec.max_size, None);
    }
}
