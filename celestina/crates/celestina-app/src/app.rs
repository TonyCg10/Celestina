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
use celestina_ui::{Field, FieldId, Key, Tree, UiEvent, View};
use celestina_wayland::{Config, CursorShape, RuntimeGone, WindowSpec};
use taffy::Display;

use crate::{
    appearance::{self, Reading},
    error::AppError,
    host::Host,
    motion::{Glide, Lit, LitKeys, Motions, Pose, Slide},
    secret::SecretInput,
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
    /// The password field the node keyed `key` shows, if it shows one (see
    /// [`crate::secret_field`]). While that node has the focus every key
    /// goes to the field: Enter on a non-empty secret reaches
    /// [`App::event`] as `UiEvent::Activate(key)`, Escape as
    /// `UiEvent::Escape`, Tab moves the focus, and an edit calls
    /// [`App::secret_changed`]. The default shows none.
    fn secret(&mut self, _key: Key) -> Option<&mut SecretInput> {
        None
    }
    /// The secret of the field keyed `key` changed: a key edited it, or the
    /// keyboard left the window and wiped it. The window is redrawn after
    /// it. The default does nothing.
    fn secret_changed(&mut self, _key: Key, _cx: &mut AppCx<'_>) {}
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
    /// The time of the frame the view is built for.
    pub(crate) now: Instant,
    /// The keys the tree's highlight names.
    pub(crate) lit: LitKeys,
    /// The window's gliding values and this view's poses.
    pub(crate) motions: &'a Motions,
}

impl ViewCx<'_> {
    /// The pointer and keyboard state of the control keyed `key`, which a
    /// control that draws its own states reads; a pose of this view lies
    /// over it. Keys are the app's to keep unique across the window.
    pub fn lit(&self, key: Key) -> Lit {
        self.lit.lit(key, self.motions.posed(key))
    }

    /// The value of `slot` of the control keyed `key` in this frame, on its
    /// way to `target` as `glide` says: the first time a view asks for it,
    /// it rests at `target`; a new target starts a travel from where it is,
    /// and the window keeps drawing frames until it lands. Under reduced
    /// motion it is always `target`. A view that stops asking forgets it.
    pub fn glide(&self, key: Key, slot: u8, target: f32, glide: Glide) -> f32 {
        self.motions
            .glide((key, slot), target, glide, self.now, self.reduced_motion)
    }

    /// How far through a turn of `period` the window's clock is, 0..1, for
    /// what moves on its own (a spinner); the window keeps drawing frames
    /// while a view reads it. Under reduced motion it stands at 0.
    pub fn phase(&self, period: Duration) -> f32 {
        self.motions.phase(period, self.now, self.reduced_motion)
    }

    /// Puts the focusable node keyed `key` in a group the arrow keys walk:
    /// while it has the focus, Left moves the focus to `before` and Right
    /// to `after`, and the app is told `UiEvent::Activate` of the node the
    /// focus moved to, as the arrows choose in a group of options. `None`
    /// is an end of the group: the key does nothing there.
    pub fn neighbours(&self, key: Key, before: Option<Key>, after: Option<Key>) {
        self.motions.set_neighbours(key, before, after);
    }

    /// Makes the interactive, focusable node keyed `key` a slider at `level`
    /// of `max`: a press on it and a drag from it ask for the level under
    /// the pointer (the node's whole width is the whole range), and while it
    /// has the focus Left and Down step it down, Right and Up step it up,
    /// Page Up and Page Down move it a tenth of the range, and Home and End
    /// take it to its ends. Each change reaches the app as
    /// `UiEvent::SliderChanged(key, level)`; the app owns the level. The
    /// node's click is not reported.
    pub fn slides(&self, key: Key, level: u8, max: u8) {
        self.motions.set_slide(key, Slide { level, max });
    }

    /// Shows the control keyed `key` in `pose` in this view, whatever the
    /// pointer does: for a gallery's board of states. Called before the
    /// control is built.
    pub fn pose(&self, key: Key, pose: Pose) {
        self.motions.pose(key, pose);
    }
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
    /// Reads the clipboard's text, which arrives later as
    /// `InputEvent::Paste` (or never).
    fn paste(&mut self);
    /// Turns the input method on or off for the window.
    fn set_text_input(&mut self, enabled: bool);
    /// Tells the input method where the caret is, in logical px.
    fn set_text_input_rect(&mut self, rect: Rect);
    /// The pointer's shape while it is over the window.
    fn set_cursor(&mut self, shape: CursorShape);
}

/// What an app's handler may ask of its window.
pub struct AppCx<'a> {
    fx: &'a mut dyn Effects,
    focus: &'a mut Option<Key>,
    tree: &'a mut Tree,
}

impl<'a> AppCx<'a> {
    /// A context over `fx` and the window's `tree`, recording a focus
    /// request in `focus`.
    pub(crate) fn new(
        fx: &'a mut dyn Effects,
        focus: &'a mut Option<Key>,
        tree: &'a mut Tree,
    ) -> AppCx<'a> {
        AppCx { fx, focus, tree }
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

    /// The text of the text field `id`, as typed so far (without what the
    /// input method is still composing); `None` when no view showed the
    /// field yet. `UiEvent::FieldChanged(id)` says when to read it.
    pub fn field_text(&self, id: FieldId) -> Option<&str> {
        self.tree.field(id).map(Field::text)
    }

    /// Replaces the text of the text field `id` and redraws; `false` when
    /// no view showed the field yet.
    pub fn set_field_text(&mut self, id: FieldId, text: &str) -> bool {
        let Some(field) = self.tree.field_mut(id) else {
            return false;
        };
        field.set_text(text);
        self.fx.redraw();
        true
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
