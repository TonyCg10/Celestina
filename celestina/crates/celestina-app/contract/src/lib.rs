//! The contract between an application and its window: [`App`], what its
//! view is built with ([`ViewCx`]), what it may ask of the window
//! ([`AppCx`]), how the window is opened ([`WindowOptions`]), the extra
//! surfaces it may open beside it ([`LayerSpec`]). The host and `run` stay in
//! `celestina-app`, which re-exports this crate's items; split off for the
//! crate size cap, so what the host reads is `pub` here.
#![forbid(unsafe_code)]

pub mod backdrop;
pub mod layout;
pub mod look;
pub mod surface;

use std::time::{Duration, Instant};

use celestina_app_kit::portal::FileFilter;
use celestina_paint::{IconThemes, Painter, Rect, Theme};
use celestina_tokens::generated::motion as motion_tokens;
use celestina_ui::{Field, FieldId, Key, Tree, UiEvent, View};
use celestina_wayland::{
    Anchoring, CursorShape, DragActions, DropAction, Margin, Modifiers, Placement, PopupId,
    PopupShell, RuntimeGone, SurfaceCtl, WindowSpec,
};
use taffy::Display;

use celestina_app_kit::{
    drag,
    image::ImageHandle,
    menu::MenuItem,
    motion::{Glide, Lit, LitKeys, Motions, Pose, Slide},
    notice::{Notice, NoticeAction},
    portal,
    scroll::{Follow, ScrollGesture},
    secret::SecretInput,
    worker::Poster,
};
use celestina_settings::look::Look;

pub use celestina_app_kit::window::{
    AreaInput, PointerPhase, RawInput, SecondWindowSpec, WindowId, WindowInput,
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
    /// The shortcut table now, for an app whose keys change while it runs:
    /// every window matches it from the next press on. `None` (the default)
    /// keeps `WindowOptions::shortcuts`.
    fn shortcuts(&self) -> Option<&[Shortcut]> {
        None
    }
    /// A key was pressed in `cx`'s window: `true` takes it, and
    /// no shortcut, area, field or control sees it. For an app recording a
    /// combination. The default takes none.
    fn grab_key(&mut self, _keysym: u32, _held: Modifiers, _cx: &mut AppCx<'_>) -> bool {
        false
    }
    /// The compositor asked to close. The default quits.
    fn close_requested(&mut self, cx: &mut AppCx<'_>) {
        cx.quit();
    }
    /// Before each frame's view is built: advance what moves with time,
    /// from `cx`'s clock rather than per call, since it runs before the
    /// frame of every surface (the window's and each layer's). A `Controls`
    /// second window's frame ticks over that window's tree, which
    /// [`TickCx::window`] names. The default does nothing.
    fn tick(&mut self, _cx: &mut TickCx<'_>) {}
    /// Before each frame, with the window's painter at hand: upload the
    /// pictures the app decoded since the last frame and release the ones it
    /// no longer shows ([`ImageCx`]). The view of the same frame can show
    /// what was uploaded. The default does nothing.
    fn images(&mut self, _cx: &mut ImageCx<'_>) {}
    /// Before [`App::images`] in each frame of the main window and of each
    /// second window, with the GL context current: a video player renders
    /// its next picture here ([`celestina_app_kit::video::VideoCx`]). The default does nothing.
    fn video(&mut self, _cx: &mut celestina_app_kit::video::VideoCx<'_>) {}
    /// The password field the node keyed `key` shows, if it shows one (see
    /// [`celestina_app_kit::secret::secret_field`]). While that node has the focus every key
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
    /// The line terminator a copy from the editor `id` puts between lines:
    /// its document's. The default is `"\n"`.
    fn editor_newline(&self, _id: celestina_ui::EditorId) -> &'static str {
        "\n"
    }
    /// Item `index` (depth first: submenu items follow their row) of the menu
    /// opened on `anchor` ([`AppCx::open_menu`])
    /// was chosen. The menu is already closed and the focus is back on
    /// `anchor`. The default does nothing.
    fn menu_picked(&mut self, _anchor: Key, _index: usize, _cx: &mut AppCx<'_>) {}
    /// The dialog to show over the window, if any: asked on every frame,
    /// after [`App::view`]. While it returns a view the window's content is
    /// drawn under a scrim and the view sits centred in a card of liquid
    /// (blurred behind by the compositor) over it; the keys and the pointer reach only the dialog, Tab
    /// cycles inside it, and its first focusable node takes the focus as it
    /// opens. Once it returns `None` the node that had the focus before
    /// gets it back. The app's shortcuts do not fire while it is open, and a
    /// menu open on the window when it opens closes with no choice. The
    /// default shows none. It is asked for each `Controls` second window
    /// too, with [`ViewCx::window`] naming it.
    fn modal(&self, _cx: &ViewCx<'_>) -> Option<View> {
        None
    }
    /// The node the dialog of [`App::modal`] focuses as it opens; `None`
    /// (the default), or a key it does not show as focusable, leaves it to
    /// the first focusable node.
    fn modal_focus(&self) -> Option<Key> {
        None
    }
    /// Escape, or a click on the scrim outside its card, with a modal open;
    /// the app usually stops showing it. The default does nothing.
    fn modal_dismissed(&mut self, _cx: &mut AppCx<'_>) {}
    /// The view of the layer `id` the app opened ([`AppCx::open_layer`]),
    /// asked on each of its frames at the layer's size. Its nodes' clicks,
    /// hovers and scrolls reach [`App::event`] as the window's do; it never
    /// takes the keys. `None` draws nothing on it. The default shows none.
    fn layer_view(&self, _id: LayerId, _cx: &ViewCx<'_>) -> Option<View> {
        None
    }
    /// Before each frame of the layer `id`, with the GL context current, as
    /// [`App::video`] is before a window's. What it returns is committed
    /// with this frame, and another follows: when that one comes, `drawn`
    /// lies where the layer was put, so a drag reads the pointer right from
    /// then on and not before. The default does nothing.
    fn layer_frame(
        &mut self,
        _id: LayerId,
        _drawn: LayerDrawn,
        _cx: &mut celestina_app_kit::video::VideoCx<'_>,
    ) -> Option<LayerPlace> {
        None
    }
    /// The layer `id` is gone without the app closing it: its output went,
    /// or the compositor could not make it. The default does nothing.
    fn layer_gone(&mut self, _id: LayerId, _cx: &mut AppCx<'_>) {}
    /// Whether a drag of `WindowOptions::drop_mime` may land on the node
    /// keyed `key`. Over the window the topmost node under the pointer that
    /// accepts is hovered (`UiEvent::DropHover`) and gets the drop
    /// (`UiEvent::Dropped`). The default accepts none.
    fn accepts_drop(&self, _key: Key) -> bool {
        false
    }
    /// Whether drops on the window may be moves (Shift preferring one);
    /// `UiEvent::DropHover` then comes on every motion over a node, so
    /// [`AppCx::drop_point`] follows the action. The default takes copies
    /// only.
    fn drop_moves(&self) -> bool {
        false
    }
    /// Whether `UiEvent::DropHover` comes on every motion over the node
    /// keyed `key`, so [`AppCx::drop_point`] follows the drag inside it; the
    /// drop is still a copy. The default tells of a change of node only.
    fn drop_follows(&self, _key: Key) -> bool {
        false
    }
    /// Whether the app's `Controls` second windows take drops too. The
    /// default leaves them to the main window.
    fn drop_in_windows(&self) -> bool {
        false
    }
    /// A drag the app started ended; `action` is what the drop did (`None`
    /// when cancelled or unnamed). Comes before its `UiEvent::DragEnded`.
    fn drag_finished(&mut self, _action: Option<DropAction>, _cx: &mut AppCx<'_>) {}
    /// The clipboard's bytes of `mime`, read for [`AppCx::paste_typed`].
    /// The default does nothing.
    fn pasted_typed(&mut self, _mime: &str, _bytes: Vec<u8>, _cx: &mut AppCx<'_>) {}
    /// The activation token asked for with [`AppCx::request_launch_token`]
    /// under `id`; `None` when the compositor gives none. [`AppCx::window`]
    /// names the window that asked. Never comes for a window closed before
    /// the compositor answered. The default does nothing.
    fn launch_token(&mut self, _id: u64, _token: Option<String>, _cx: &mut AppCx<'_>) {}
    /// Whether the shortcut `id` fires while a dialog is open; the default
    /// keeps every shortcut for the window.
    fn shortcut_in_modal(&self, _id: u16) -> bool {
        false
    }
    /// Whether the registered shortcut `id` takes its key now, in `window`
    /// (`None`: the main one) with `focused` holding the focus and
    /// `text_focused` set when that is a field or an editor. When it does
    /// not, the key goes on to the focused control as if unregistered (Tab
    /// traversal, a field's Space, Delete). The default takes every key.
    fn claims_shortcut(
        &self,
        _id: u16,
        _window: Option<WindowId>,
        _focused: Option<Key>,
        _text_focused: bool,
    ) -> bool {
        true
    }
    /// The keyboard focus came to or left `window` (`None`: the main one).
    fn window_activated(
        &mut self,
        _window: Option<WindowId>,
        _activated: bool,
        _cx: &mut AppCx<'_>,
    ) {
    }
    /// The compositor said whether `window` fills the screen (maximised or
    /// fullscreen), so its size is not one the person gave it.
    fn window_expanded(&mut self, _window: Option<WindowId>, _expanded: bool) {}

    /// The compositor's word on whether `window` is in full screen, which
    /// [`App::window_expanded`] does not tell apart from maximized.
    fn window_fullscreen(&mut self, _window: Option<WindowId>, _on: bool) {}
    /// The refresh rate of the fastest connected screen, in Hz rounded up,
    /// each time the screens change; `None` when none tells it.
    fn screen_refresh(&mut self, _hz: Option<u32>) {}
    /// The view of the second window `id` the app opened
    /// ([`AppCx::open_window`]), asked on each of its frames at its size;
    /// `None` draws only the window's backdrop. A `Raw` window's nodes take
    /// no input: it reaches [`App::window_input`]. A `Controls` window's
    /// reach [`App::window_event`]; the handlers its input runs
    /// ([`App::shortcut`], [`App::modal_dismissed`], [`App::menu_picked`])
    /// see it in [`AppCx::window`]. The default shows none.
    fn window_view(&self, _id: WindowId, _cx: &ViewCx<'_>) -> Option<View> {
        None
    }
    /// The pointer, a button, the wheel or a key on the second window
    /// `id`, unmapped: no focus, controls or shortcuts see it. The default
    /// does nothing.
    fn window_input(&mut self, _id: WindowId, _ev: RawInput, _cx: &mut AppCx<'_>) {}
    /// Raw input of the main window's area keyed `key` (`view::raw_area`):
    /// the pointer over it (or captured by a press that began on it), the
    /// wheel, the keys of the focused area that no `WindowOptions::shortcuts`
    /// entry took, text and the area's focus. None of it reaches the
    /// controls, the highlight or [`App::event`]; an open dialog or menu
    /// blocks it. The default does nothing.
    fn area_input(&mut self, _key: Key, _ev: AreaInput, _cx: &mut AppCx<'_>) {}
    /// What [`App::event`] is for the main window, from the `Controls`
    /// second window `id`. The default does nothing.
    fn window_event(&mut self, _id: WindowId, _ev: UiEvent, _cx: &mut AppCx<'_>) {}
    /// The compositor asked to close the second window `id`: `true` closes
    /// it and [`App::window_closed`] follows. The default closes it.
    fn window_close_requested(&mut self, _id: WindowId, _cx: &mut AppCx<'_>) -> bool {
        true
    }
    /// The compositor closed the second window `id` (or could not make
    /// it); it is gone once this returns. An app whose main window is
    /// hidden quits here when nothing else is left to show. The default
    /// does nothing.
    fn window_closed(&mut self, _id: WindowId, _cx: &mut AppCx<'_>) {}
    /// The file dialog asked with [`AppCx::choose_open`] or
    /// [`AppCx::choose_save`] under `tag` is over: the local paths chosen,
    /// none when the user dismissed it or it failed. The default does
    /// nothing.
    fn chosen(&mut self, _tag: u32, _paths: Vec<std::path::PathBuf>, _cx: &mut AppCx<'_>) {}
    /// Where the notices of a window of logical `size` sit: at the lower
    /// right corner of this rect, at most as wide as it. `None` (the
    /// default) centres them over the window's lower edge.
    fn notice_area(&self, _size: (f32, f32)) -> Option<Rect> {
        None
    }
    /// Whether a left click on a notice, beside its action, closes it. The
    /// default lets the click through to what lies under it.
    fn notice_closes_on_click(&self) -> bool {
        false
    }
    /// The nodes of the main window that close on a press outside them: a
    /// card or a field open over the window (a popover, a path being
    /// typed). Asked on each press; the default names none.
    fn dismissable(&self) -> Vec<Key> {
        Vec::new()
    }
    /// A press of the main window landed outside the shown node `key` that
    /// [`App::dismissable`] named, on the nodes `under` (topmost first): the
    /// button that toggles `key` is one to leave to its click. It comes
    /// before the press reaches what is under it. The default does nothing.
    fn pressed_outside(&mut self, _key: Key, _under: &[Key], _cx: &mut AppCx<'_>) {}
    /// The mouse's back (`forward` false) or forward button was pressed over
    /// the main window. The default does nothing.
    fn navigate(&mut self, _forward: bool, _cx: &mut AppCx<'_>) {}
}

/// What an app may do with the window's painter at the start of a frame
/// ([`App::images`]): put a decoded picture where a [`thumbnail`] can show
/// it. The painter holds the picture until the app releases it: nothing frees
/// it on its own, so an app that drops a handle without calling
/// [`ImageCx::release`] leaks the texture until its window is gone. A window
/// makes its painter once and keeps it, so a handle stays valid for the whole
/// life of the window.
///
/// [`thumbnail`]: celestina_app_kit::image
pub struct ImageCx<'a> {
    painter: &'a mut Painter,
}

impl<'a> ImageCx<'a> {
    pub fn new(painter: &'a mut Painter) -> ImageCx<'a> {
        ImageCx { painter }
    }

    /// Uploads a straight (not premultiplied) RGBA8 picture of `size`
    /// (width, height) pixels, each side up to 2048 (the bound
    /// `celestina_image` gives a decoded tile, so a decoded picture always
    /// fits). `None`, and a line in the log, when it cannot be uploaded: the
    /// app shows that tile as unreadable (`ThumbState::Failed`), not as
    /// still loading.
    pub fn upload(&mut self, rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle> {
        match self.painter.upload_rgba(rgba, size.0, size.1) {
            Ok(id) => Some(ImageHandle { id, size }),
            Err(error) => {
                tracing::warn!(%error, "cannot upload a picture");
                None
            }
        }
    }

    /// Draws into a `size` px picture off screen and reads it back
    /// (`Painter::render_offscreen`).
    pub fn render_offscreen(
        &mut self,
        size: (u32, u32),
        draw: impl FnMut(&mut Painter),
    ) -> Result<celestina_paint::Rgba8Image, celestina_paint::PaintError> {
        self.painter.render_offscreen(size, draw)
    }

    /// Frees an uploaded picture; a tile that still shows it draws nothing.
    /// Releasing the same handle twice is harmless: the second call finds
    /// nothing to free.
    pub fn release(&mut self, image: ImageHandle) {
        self.painter.release_pixmap(image.id);
    }
}

/// What a tick sees: the frame's time, reduced motion and the last layout
/// (the one of the frame before), and where it asks for another frame.
pub struct TickCx<'a> {
    now: Instant,
    reduced_motion: bool,
    tree: &'a mut Tree,
    /// The view the tree last laid out; `None` before the first layout.
    laid_out: Option<&'a View>,
    redraw: bool,
    /// The layers the tick closed, for the host to close after it.
    closed: Vec<LayerId>,
    /// The window's scrolls, for the scroll areas.
    scroll: ScrollGesture,
    window: Option<WindowId>,
    scale: f32,
}

impl<'a> TickCx<'a> {
    /// A tick at `now` over `tree`, laid out last from `laid_out`.
    pub fn new(
        now: Instant,
        reduced_motion: bool,
        tree: &'a mut Tree,
        laid_out: Option<&'a View>,
    ) -> TickCx<'a> {
        TickCx {
            now,
            reduced_motion,
            tree,
            laid_out,
            redraw: false,
            closed: Vec::new(),
            scroll: ScrollGesture::default(),
            window: None,
            scale: 1.0,
        }
    }

    pub fn with_scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// A tick of the `Controls` second `window`'s frame.
    pub fn in_window(mut self, window: Option<WindowId>) -> Self {
        self.window = window;
        self
    }

    /// The window's scroll gesture the areas read on this tick.
    pub fn with_scroll(mut self, scroll: ScrollGesture) -> Self {
        self.scroll = scroll;
        self
    }

    pub fn scroll_gesture(&self) -> ScrollGesture {
        self.scroll
    }

    /// Whether the tick asked for another frame.
    pub fn wants_redraw(&self) -> bool {
        self.redraw
    }

    /// The layers the tick closed, in order.
    pub fn take_closed(&mut self) -> Vec<LayerId> {
        std::mem::take(&mut self.closed)
    }
}

impl TickCx<'_> {
    /// Device pixels per logical pixel of the frame the tick runs before.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// The editor `id`, to colour and mark what moved since the last frame
    /// ([`AppCx::editor`]); the frame being built shows it.
    pub fn editor_mut(
        &mut self,
        id: celestina_ui::EditorId,
    ) -> Option<&mut celestina_ui::TextEditor> {
        self.tree.editor_mut(id)
    }

    /// [`TickCx::editor_mut`], to read it.
    pub fn editor(&self, id: celestina_ui::EditorId) -> Option<&celestina_ui::TextEditor> {
        self.tree.editor(id)
    }

    /// The text of the text field `id` of this window, as
    /// [`AppCx::field_text`] says it; `None` when no view showed it yet.
    pub fn field_text(&self, id: FieldId) -> Option<&str> {
        self.tree.field(id).map(Field::text)
    }

    /// Replaces the text of the text field `id`, which the frame being built
    /// shows; `false` when no view showed the field yet. For a text that
    /// arrived in [`App::message`], whose [`AppCx`] reaches the main window's
    /// fields only.
    pub fn set_field_text(&mut self, id: FieldId, text: &str) -> bool {
        match self.tree.field_mut(id) {
            Some(field) => {
                field.set_text(text);
                true
            }
            None => false,
        }
    }

    /// The key of the node holding the keyboard focus, if any.
    pub fn focused(&self) -> Option<Key> {
        let focused = self.tree.highlight().focused?;
        Some(self.tree.key_of(focused))
    }

    /// The `Controls` second window whose frame this tick runs before, its
    /// tree the one [`TickCx::rect_of`] reads; `None` for the main window's
    /// and the other surfaces'.
    pub fn window(&self) -> Option<WindowId> {
        self.window
    }

    /// The time of the frame being built.
    pub fn now(&self) -> Instant {
        self.now
    }

    /// The person asked for reduced motion.
    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// The theme's duration ladder, for what a tick times itself.
    pub fn ladder(&self) -> celestina_ui::MotionMs {
        self.tree.ladder()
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

    /// Closes the layer `id` once the tick returns, as
    /// [`AppCx::close_layer`] does: a clock that runs out (a preview's
    /// hold) ends its layer here. A layer already gone is not an error.
    pub fn close_layer(&mut self, id: LayerId) {
        self.closed.push(id);
    }
}

/// Whether `view` shows a node keyed `key`: one outside every subtree whose
/// display is none.
pub fn shows(view: &View, key: Key) -> bool {
    if view.style.display == Display::None {
        return false;
    }
    view.key == key || view.children.iter().any(|child| shows(child, key))
}

/// Bytes `from..to` of a field's text, selected.
pub type Selected = (usize, usize);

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
    /// Device pixels per logical pixel of the frame; 1.0 where a surface is
    /// built outside a window.
    pub scale: f32,
    /// The time of the frame the view is built for.
    pub now: Instant,
    /// The second window the view is for; `None` for the main window.
    pub window: Option<WindowId>,
    /// The keys the tree's highlight names.
    pub lit: LitKeys,
    /// The window's gliding values and this view's poses.
    pub motions: &'a Motions,
}

impl celestina_app_kit::image::Upload for ImageCx<'_> {
    fn upload(&mut self, rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle> {
        ImageCx::upload(self, rgba, size)
    }
}

impl celestina_app_kit::animated::Clocked for ViewCx<'_> {
    fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    fn phase(&self, period: Duration) -> f32 {
        ViewCx::phase(self, period)
    }
}

impl ViewCx<'_> {
    /// The second window this view is built for; `None` for the main window
    /// and a layer.
    pub fn window(&self) -> Option<WindowId> {
        self.window
    }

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
pub trait Effects {
    /// Schedules the window's next frame.
    fn redraw(&mut self);
    /// Stops the loop; `run` returns.
    fn quit(&mut self);
    /// Sets the window's title.
    fn set_title(&mut self, title: &str);
    /// Asks the compositor for fullscreen on or off; nothing by default.
    fn set_fullscreen(&mut self, _on: bool) {}
    /// Asks the compositor to focus the window.
    fn activate(&mut self);
    /// Asks for an activation token for the app `app_id` the app starts;
    /// it arrives as `InputEvent::LaunchToken` with the id returned. `None`
    /// by default: a recorder hands out none.
    fn request_launch_token(&mut self, _app_id: &str) -> Option<u64> {
        None
    }
    /// Offers `text` to the clipboard; whether the offer was taken.
    fn copy(&mut self, text: String) -> bool;
    /// Offers bytes per MIME type to the clipboard; whether it was taken.
    fn copy_typed(&mut self, _offers: Vec<(String, Vec<u8>)>) -> bool {
        false
    }
    /// Reads the clipboard as the first of `prefer` it offers, which
    /// arrives as `InputEvent::PasteTyped` (or never).
    fn paste_typed(&mut self, _prefer: &[&str]) {}
    /// The types the clipboard offers.
    fn clipboard_types(&mut self) -> Vec<String> {
        Vec::new()
    }
    /// Reads the clipboard's text, which arrives later as
    /// `InputEvent::Paste` (or never).
    fn paste(&mut self);
    /// Turns the input method on or off for the window.
    fn set_text_input(&mut self, enabled: bool);
    /// Tells the input method where the caret is, in logical px.
    fn set_text_input_rect(&mut self, rect: Rect);
    /// The pointer's shape while it is over the window.
    fn set_cursor(&mut self, shape: CursorShape);
    /// Opens a popup of the window at `placement` (logical px of the
    /// window), `size` logical px, drawn and fed by `shell`; its id, or
    /// `None` when there is no window to hold it. However it ends, the
    /// window gets `InputEvent::PopupClosed` with that id, unless the window
    /// goes first.
    fn open_popup(
        &mut self,
        placement: Placement,
        size: (f32, f32),
        shell: Box<dyn PopupShell>,
    ) -> Option<PopupId>;
    /// Closes the popup `id` (a no-op when it is gone).
    fn close_popup(&mut self, id: PopupId);
    /// Opens a popup as [`Effects::open_popup`] does, but without a grab:
    /// the keys stay with the window (an icon control's label). `None` by
    /// default: a recorder that does not watch labels opens none.
    fn open_passive_popup(
        &mut self,
        _placement: Placement,
        _size: (f32, f32),
        _shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        None
    }
    /// Moves the popup `id` to `placement` at `size`, keeping its surface.
    fn move_popup(&mut self, _id: PopupId, _placement: Placement, _size: (f32, f32)) {}
    /// Opens a panel over `rect` of the window
    /// ([`celestina_wayland::SurfaceCtl::open_panel`]); `None` by default,
    /// and the panel is painted in the window.
    fn open_panel(&mut self, _rect: Rect) -> Option<PopupId> {
        None
    }
    /// Moves the panel `id` over `rect`.
    fn move_panel(&mut self, _id: PopupId, _rect: Rect) {}
    /// Asks the popup `id` for its next frame.
    fn redraw_popup(&mut self, _id: PopupId) {}
    /// The window's xdg-foreign handle, the parent of a file dialog; `None`
    /// by default (a recorder, or a compositor without the protocol).
    fn export_handle(&mut self) -> Option<String> {
        None
    }
    /// Starts a drag from this surface (see
    /// `celestina_wayland::SurfaceCtl::start_drag`). Nothing by default: only
    /// the effects of a surface's own input can start one.
    fn start_drag(
        &mut self,
        _serial: u32,
        _mime: &str,
        _payload: Vec<u8>,
        _icon: Option<celestina_wayland::DragIcon>,
        _actions: DragActions,
    ) {
    }
}

/// What an app's handler asked of the window that waits for the host: a
/// focus the tree may not show yet, a menu to open once the handler returns,
/// a notice to show from the next frame, and the surfaces to show, hide,
/// open or close, which the host applies from its loop.
#[derive(Debug, Default)]
pub struct Asks {
    /// The key to focus, now or once a view shows it.
    pub focus: Option<Key>,
    /// The menu to open: its anchor and its items.
    pub menu: Option<(Key, Vec<MenuItem>)>,
    /// The menu asked for hangs at the pointer instead of under its anchor.
    pub menu_at_pointer: bool,
    /// The notice to show.
    pub notice: Option<Notice>,
    /// The action button the notice to show ends in.
    pub notice_action: Option<NoticeAction>,
    /// The surfaces asked for, in order.
    pub surfaces: Vec<SurfaceAsk>,
    /// The number of the next layer opened.
    pub next_layer: u64,
    /// The number of the next second window opened.
    pub next_window: u64,
    /// The node a left press holds, kept by the host: a drag starts only
    /// from it.
    pub held: Option<Key>,
    /// The drag to start once the handler returns, and what it allows.
    pub drag: Option<(drag::DragAsk, DragActions)>,
    /// Texts for fields no view showed yet, set once one does.
    pub seeds: Vec<(FieldId, String, Option<Selected>)>,
    /// The modifiers held now, as the compositor last reported them.
    pub mods: Modifiers,
    /// The key press the handler runs for, if one.
    pub key: Option<(u32, Modifiers)>,
    /// Where the drag the handler runs for is and what a drop does.
    pub drop: Option<((f32, f32), Option<DropAction>)>,
    /// The file dialog to open once the handler returns, and its tag.
    pub choose: Option<(u32, portal::Ask)>,
    /// The `Controls` second window whose input or frame is being handled:
    /// the focus, menu, notice and dialog asked for go to it.
    pub window: Option<WindowId>,
    /// The cursor the app wants over its raw area, applied while the pointer
    /// is on it or captured by it.
    pub area_cursor: Option<CursorShape>,
}

/// A change of the app's surfaces, applied by the host from its loop, where
/// the runtime can create and destroy them.
#[derive(Clone, Debug, PartialEq)]
pub enum SurfaceAsk {
    ShowWindow,
    HideWindow,
    /// The output of the main layer surface.
    MainOutput(LayerOutput),
    OpenLayer(LayerId, LayerSpec),
    /// A layer over everything, on the output of that window of the app.
    OpenOverlay(LayerId, Option<WindowId>, LayerSpec),
    RedrawLayer(LayerId),
    CloseLayer(LayerId),
    OpenWindow(WindowId, SecondWindowSpec),
    CloseWindow(WindowId),
    WindowTitle(WindowId, String),
    /// Asks for fullscreen on or off for the second window.
    WindowFullscreen(WindowId, bool),
    /// The cursor over a second window's raw areas.
    WindowCursor(WindowId, CursorShape),
    /// Focus a node of a second window, unless the focus moved on.
    WindowRefocus(WindowId, Vec<Key>, Key),
    RaiseWindow(WindowId),
    WindowParent(WindowId, String),
    /// A menu at the pointer of a second window, asked outside its input.
    WindowMenu(WindowId, Key, Vec<MenuItem>),
    /// A notice of a second window, asked outside its input.
    WindowNotice(WindowId, Notice, Option<NoticeAction>),
}

/// A layer an app opened ([`AppCx::open_layer`]): the name it is drawn and
/// closed by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayerId(pub u64);

/// The output a layer goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayerOutput {
    /// The compositor chooses: niri takes the focused output.
    Focused,
    /// The output of that connector name (`DP-1`); the compositor chooses
    /// when no output has it.
    Named(String),
}

/// A layer at the start of a frame ([`App::layer_frame`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerDrawn {
    /// Logical size of this frame.
    pub size: (f32, f32),
    pub scale: f32,
    /// Logical size of the output the layer was put on; `None` when the
    /// compositor chose it.
    pub screen: Option<(u32, u32)>,
}

/// Where a layer goes from a frame on: its distance from the edges it is
/// anchored to and its logical size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerPlace {
    pub margins: Margin,
    pub size: (u32, u32),
}

/// An extra surface of the app beside its window: a layer-shell surface on
/// the top layer, with no keyboard, anchored and sized as asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerSpec {
    pub output: LayerOutput,
    /// The edges it is anchored to.
    pub anchors: Anchoring,
    /// Its distance from the anchored edges, logical px.
    pub margins: Margin,
    /// Logical size.
    pub size: (u32, u32),
    /// The host draws it as the liquid under its view, as a menu is drawn:
    /// the compositor's blur with the rim at the plate radius (the opaque
    /// fallback inside the floating hairline without the blur). Otherwise
    /// the view is drawn over nothing.
    pub blur: bool,
}

/// What an app's handler may ask of its window.
pub struct AppCx<'a> {
    fx: &'a mut dyn Effects,
    asks: &'a mut Asks,
    /// The tree the keys reach: the window's, or the open dialog's.
    tree: &'a mut Tree,
    /// The window's tree under an open dialog.
    beneath: Option<&'a mut Tree>,
}

impl<'a> AppCx<'a> {
    /// A context over `fx` and the window's `tree` (the open dialog's, with
    /// the window's `beneath` it), recording a focus or menu request in
    /// `asks`.
    pub fn new(
        fx: &'a mut dyn Effects,
        asks: &'a mut Asks,
        tree: &'a mut Tree,
        beneath: Option<&'a mut Tree>,
    ) -> AppCx<'a> {
        AppCx {
            fx,
            asks,
            tree,
            beneath,
        }
    }
}

impl AppCx<'_> {
    /// The modifiers held now (Shift, Ctrl, ...), for a click that means
    /// more with one: a range, a toggle.
    pub fn modifiers(&self) -> Modifiers {
        self.asks.mods
    }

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

    /// Asks the compositor for fullscreen on or off.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.fx.set_fullscreen(on);
    }

    /// Asks the compositor to focus the window. niri raises a window that
    /// held the keyboard before; one that never held it is only marked
    /// urgent.
    pub fn activate(&mut self) {
        self.fx.activate();
    }

    /// Asks the compositor for an activation token that lets the app
    /// `app_id` (a desktop-file id without `.desktop`), which this app is
    /// about to start, take the focus. The request carries the window whose
    /// input runs the handler and its last key or button press. The token
    /// arrives in [`App::launch_token`] with the id returned; `None` when
    /// there is no surface to ask from.
    pub fn request_launch_token(&mut self, app_id: &str) -> Option<u64> {
        self.fx.request_launch_token(app_id)
    }

    /// Offers `text` to the clipboard. `false` when the offer is refused
    /// (over the paste bound, or no data device).
    pub fn copy(&mut self, text: String) -> bool {
        self.fx.copy(text)
    }

    /// Asks for the clipboard's text, which arrives as typed into the
    /// focused field or editor (`InputEvent::Paste`).
    pub fn paste(&mut self) {
        self.fx.paste();
    }

    /// Offers `offers` (bytes per MIME type, in order) to the clipboard.
    /// `false` when refused: no type, a type named twice, bytes over the
    /// paste bound, or no data device.
    pub fn copy_typed(&mut self, offers: Vec<(String, Vec<u8>)>) -> bool {
        self.fx.copy_typed(offers)
    }

    /// Asks for the clipboard's bytes of the first of `prefer` it offers;
    /// they arrive in [`App::pasted_typed`].
    pub fn paste_typed(&mut self, prefer: &[&str]) {
        self.fx.paste_typed(prefer);
    }

    /// The types the clipboard offers now (ours too).
    pub fn clipboard_types(&mut self) -> Vec<String> {
        self.fx.clipboard_types()
    }

    /// Drags `bytes` out of the window or a layer, offered as `mime` only
    /// and as a copy (`text/uri-list` for files). Only while a left press
    /// holds the node keyed `key`, as after its `UiEvent::DragStart`;
    /// `false`, and nothing starts, otherwise. The drag starts once the
    /// handler returns, without an icon; its end arrives as
    /// `UiEvent::DragEnded`.
    pub fn start_drag(&mut self, key: Key, mime: &'static str, bytes: Vec<u8>) -> bool {
        self.ask_drag(key, mime, bytes, None, DragActions::COPY)
    }

    /// [`AppCx::start_drag`] offering `actions` (a move, a copy or both).
    pub fn start_drag_as(
        &mut self,
        key: Key,
        mime: &'static str,
        bytes: Vec<u8>,
        actions: DragActions,
    ) -> bool {
        self.ask_drag(key, mime, bytes, None, actions)
    }

    /// [`AppCx::start_drag`] with an icon under the pointer: `rgba`
    /// (straight RGBA8, `size` px, as decoded pictures come), drawn at half
    /// opacity. A picture whose bytes do not match its size drags without
    /// one.
    pub fn start_drag_with_icon(
        &mut self,
        key: Key,
        mime: &'static str,
        bytes: Vec<u8>,
        rgba: Vec<u8>,
        size: (u32, u32),
    ) -> bool {
        let icon = celestina_wayland::DragIcon {
            rgba,
            size,
            opacity: drag::DRAG_ICON_OPACITY,
        };
        self.ask_drag(key, mime, bytes, Some(icon), DragActions::COPY)
    }

    fn ask_drag(
        &mut self,
        key: Key,
        mime: &'static str,
        bytes: Vec<u8>,
        icon: Option<celestina_wayland::DragIcon>,
        actions: DragActions,
    ) -> bool {
        if self.asks.held != Some(key) {
            tracing::debug!(?key, "drag: no press held on the node; refused");
            return false;
        }
        let ask = drag::DragAsk {
            key,
            mime,
            bytes,
            icon,
        };
        self.asks.drag = Some((ask, actions));
        true
    }

    /// The text of the text field `id`, as typed so far (without what the
    /// input method is still composing); `None` when no view showed the
    /// field yet. A field of an open dialog is found first: field ids are the
    /// app's to keep unique across the window and its dialog.
    /// `UiEvent::FieldChanged(id)` says when to read it.
    pub fn field_text(&self, id: FieldId) -> Option<&str> {
        self.tree
            .field(id)
            .or_else(|| self.beneath.as_deref()?.field(id))
            .map(Field::text)
    }

    /// Replaces the text of the text field `id` (as [`AppCx::field_text`]
    /// finds it) and redraws; `false` when no view showed the field yet,
    /// whose text is then set once one does.
    pub fn set_field_text(&mut self, id: FieldId, text: &str) -> bool {
        self.set_field(id, text, None)
    }

    /// [`AppCx::set_field_text`] with bytes `from..to` of the new text
    /// selected (cut back to character boundaries), as a name is shown for
    /// renaming.
    pub fn set_field_selected(&mut self, id: FieldId, text: &str, from: usize, to: usize) -> bool {
        self.set_field(id, text, Some((from, to)))
    }

    fn set_field(&mut self, id: FieldId, text: &str, selected: Option<(usize, usize)>) -> bool {
        let field = match self.tree.field_mut(id) {
            Some(field) => Some(field),
            None => self
                .beneath
                .as_deref_mut()
                .and_then(|tree| tree.field_mut(id)),
        };
        let Some(field) = field else {
            self.asks.seeds.retain(|(seed, ..)| *seed != id);
            self.asks.seeds.push((id, text.to_owned(), selected));
            return false;
        };
        field.set_text(text);
        if let Some((from, to)) = selected {
            field.select_range(from, to);
        }
        self.fx.redraw();
        true
    }

    /// The editor `id` once a view showed it: its text, cursor, colours and
    /// marks. `UiEvent::EditorChanged(id)` says when to drain its changes.
    pub fn editor(&self, id: celestina_ui::EditorId) -> Option<&celestina_ui::TextEditor> {
        self.tree.editor(id)
    }

    /// [`AppCx::editor`], to change it; the window is redrawn.
    pub fn editor_mut(
        &mut self,
        id: celestina_ui::EditorId,
    ) -> Option<&mut celestina_ui::TextEditor> {
        self.fx.redraw();
        self.tree.editor_mut(id)
    }

    /// The key of the node holding the keyboard focus, in the open dialog
    /// when there is one; `None` when nothing has it. A shortcut's handler
    /// reads it to leave a key such as Enter to the focused control.
    pub fn focused(&self) -> Option<Key> {
        let tree = &*self.tree;
        tree.highlight().focused.map(|id| tree.key_of(id))
    }

    /// Whether a text field has the focus: a shortcut's handler leaves the
    /// keys the field types or edits with (letters, Space, Ctrl+C) to it.
    pub fn field_focused(&self) -> bool {
        self.tree.field_focused()
    }

    /// The key press (xkb keysym, modifiers) this handler runs for; `None`
    /// for a pointer's or a worker's. Tells Space, Enter and Ctrl+Enter
    /// apart in a `UiEvent::Activate`.
    pub fn key_pressed(&self) -> Option<(u32, Modifiers)> {
        self.asks.key
    }

    /// In a `UiEvent::DropHover` or `UiEvent::Dropped` handler: where the
    /// drag is or landed (logical px of the window) and what the drop does
    /// (a move only on a window whose [`App::drop_moves`] says so; `None`
    /// until the compositor tells).
    pub fn drop_point(&self) -> Option<((f32, f32), Option<DropAction>)> {
        self.asks.drop
    }

    /// Sets the cursor shown over the main window's raw areas
    /// ([`App::area_input`]), now if the pointer is on one or holds a
    /// press of one, and again whenever it enters one until the app sets
    /// another.
    pub fn set_area_cursor(&mut self, shape: CursorShape) {
        self.asks.area_cursor = Some(shape);
    }

    /// [`AppCx::set_area_cursor`] for the second window `id`, from a handler
    /// that does not run for it.
    pub fn set_window_area_cursor(&mut self, id: WindowId, shape: CursorShape) {
        self.asks.surfaces.push(SurfaceAsk::WindowCursor(id, shape));
    }

    /// Moves the focus of the second window `id` to `to` when it is on one of
    /// `from` or nowhere: the handler need not run for that window.
    pub fn refocus_window(&mut self, id: WindowId, from: Vec<Key>, to: Key) {
        self.asks
            .surfaces
            .push(SurfaceAsk::WindowRefocus(id, from, to));
    }

    /// Moves the keyboard focus to the focusable node keyed `key`, now when
    /// it is shown, else once the next view shows it.
    pub fn focus(&mut self, key: Key) {
        self.asks.focus = Some(key);
    }

    /// Opens a menu of `items` under the node keyed `anchor`, its right edge
    /// on the anchor's; one menu at a time, so a menu already open closes
    /// without a choice. It opens once the handler returns, in a popup of its
    /// own the compositor may flip or slide and that may leave the window.
    /// Up and Down move over the enabled items, Enter, Space and a click
    /// choose ([`App::menu_picked`]), Escape and a click outside close it
    /// with no choice; either way the focus goes back to `anchor`. Nothing
    /// opens when the window does not show `anchor` or `items` is empty;
    /// while a dialog is open ([`App::modal`]) only the dialog's nodes anchor
    /// a menu.
    pub fn open_menu(&mut self, anchor: Key, items: Vec<MenuItem>) {
        self.asks.menu = Some((anchor, items));
        self.asks.menu_at_pointer = false;
    }

    /// Opens a menu as [`AppCx::open_menu`] does, but hung at the pointer
    /// (its top left corner there, flipped or slid by the compositor near an
    /// edge): the menu of a right click. Without a pointer over the window
    /// (the menu key) it hangs under `anchor`.
    pub fn open_menu_at_pointer(&mut self, anchor: Key, items: Vec<MenuItem>) {
        self.asks.menu = Some((anchor, items));
        self.asks.menu_at_pointer = true;
    }

    /// Opens a menu at the pointer of `window` (`None`: the main one) from a
    /// handler that is not that window's input, such as a worker's message.
    /// Asked while another second window is handled, the main window's menu
    /// is dropped.
    pub fn open_menu_in(&mut self, window: Option<WindowId>, anchor: Key, items: Vec<MenuItem>) {
        if window == self.asks.window {
            self.open_menu_at_pointer(anchor, items);
        } else if let Some(id) = window {
            self.asks
                .surfaces
                .push(SurfaceAsk::WindowMenu(id, anchor, items));
        }
    }

    /// Opens the system's file dialog to choose a file (several when
    /// `multiple`) once the handler returns; the answer reaches
    /// [`App::chosen`] with `tag`. One dialog at a time: asking while one is
    /// open is refused and logged.
    pub fn choose_open(&mut self, multiple: bool, tag: u32) {
        let ask = portal::Ask::Open {
            multiple,
            filters: Vec::new(),
        };
        self.asks.choose = Some((tag, ask));
    }

    /// [`AppCx::choose_open`] with `filter` chosen in the dialog at first.
    pub fn choose_open_filtered(&mut self, multiple: bool, filter: FileFilter, tag: u32) {
        self.choose_open_filters(multiple, vec![filter], tag);
    }

    /// [`AppCx::choose_open`] offering `filters`, the first one chosen.
    pub fn choose_open_filters(&mut self, multiple: bool, filters: Vec<FileFilter>, tag: u32) {
        self.asks.choose = Some((tag, portal::Ask::Open { multiple, filters }));
    }

    /// Opens the system's dialog to choose one folder; the answer reaches
    /// [`App::chosen`] with `tag`, as for [`AppCx::choose_open`].
    pub fn choose_folder(&mut self, tag: u32) {
        self.asks.choose = Some((tag, portal::Ask::OpenFolder));
    }

    /// Opens the system's save dialog, proposing `current_name` in `folder`
    /// when given; the answer reaches [`App::chosen`] with `tag`, as for
    /// [`AppCx::choose_open`].
    pub fn choose_save(&mut self, current_name: &str, folder: Option<&std::path::Path>, tag: u32) {
        let ask = portal::Ask::Save {
            current_name: current_name.to_owned(),
            folder: folder.map(std::path::Path::to_path_buf),
        };
        self.asks.choose = Some((tag, ask));
    }

    /// Shows a notice over the window's lower edge; a new one replaces the
    /// one showing. It appears with the next frame, stays for the
    /// `noticeDuration` token and goes by itself. It takes no focus and no
    /// pointer input, and it is drawn over a dialog too, so an app that
    /// reports an error keeps it written where it happened as well: a notice
    /// is gone in a few seconds. Under reduced motion it appears and goes
    /// without motion.
    pub fn show_notice(&mut self, notice: Notice) {
        self.asks.notice = Some(notice);
        self.asks.notice_action = None;
    }

    /// [`AppCx::show_notice`] with a text button after the message. The
    /// pointer over it, or the focus on it (Tab reaches it while the
    /// window's content has no dialog), holds the notice's time. A click, or
    /// Enter or Space on it, reaches [`App::event`] as
    /// `UiEvent::NoticeAction(action.id)` once, and the notice goes with it.
    /// Escape or Tab on it gives the focus back to where it was.
    pub fn show_notice_with_action(&mut self, notice: Notice, action: NoticeAction) {
        self.asks.notice = Some(notice);
        self.asks.notice_action = Some(action);
    }

    /// Shows a notice in `window` (`None`: the main one) from a handler that
    /// is not that window's input, such as a worker's message. Asked while
    /// another second window is handled, the main window's is dropped.
    pub fn show_notice_in(
        &mut self,
        window: Option<WindowId>,
        notice: Notice,
        action: Option<NoticeAction>,
    ) {
        if window == self.asks.window {
            self.asks.notice = Some(notice);
            self.asks.notice_action = action;
        } else if let Some(id) = window {
            self.asks
                .surfaces
                .push(SurfaceAsk::WindowNotice(id, notice, action));
        }
    }

    /// Shows the window: creates its `xdg_toplevel` once the handler
    /// returns, when it has none (a window started hidden, or hidden since).
    /// A window already shown stays as it is; [`AppCx::activate`] raises it.
    pub fn show_window(&mut self) {
        self.asks.surfaces.push(SurfaceAsk::ShowWindow);
    }

    /// Hides the window: destroys its `xdg_toplevel` once the handler
    /// returns, with its open menu and label (no choice is made). The app
    /// keeps running, and its view is asked again when it shows the window.
    /// Only [`AppCx::quit`] ends the loop.
    pub fn hide_window(&mut self) {
        self.asks.surfaces.push(SurfaceAsk::HideWindow);
    }

    /// Which output the main surface of a layer host (`run_on_layer`) goes
    /// on, from this handler's [`AppCx::show_window`] on; a surface mapped
    /// on another output is made again there. A window is not affected.
    pub fn set_main_output(&mut self, output: LayerOutput) {
        self.asks.surfaces.push(SurfaceAsk::MainOutput(output));
    }

    /// Opens a layer as `spec` says, once the handler returns; its view is
    /// [`App::layer_view`] with the id returned. A layer the compositor
    /// cannot make, and one whose output goes away, draws nothing more.
    pub fn open_layer(&mut self, spec: LayerSpec) -> LayerId {
        let id = LayerId(self.asks.next_layer);
        self.asks.next_layer += 1;
        self.asks.surfaces.push(SurfaceAsk::OpenLayer(id, spec));
        id
    }

    /// Opens a layer as [`AppCx::open_layer`] does, but over everything, full
    /// screen windows included, on the output `window` is on (`None` is the
    /// main one). `spec.output` is where it goes when that is not known.
    pub fn open_overlay(&mut self, window: Option<WindowId>, spec: LayerSpec) -> LayerId {
        let id = LayerId(self.asks.next_layer);
        self.asks.next_layer += 1;
        self.asks
            .surfaces
            .push(SurfaceAsk::OpenOverlay(id, window, spec));
        id
    }

    /// Draws the layer `id` again, and no other surface.
    pub fn redraw_layer(&mut self, id: LayerId) {
        self.asks.surfaces.push(SurfaceAsk::RedrawLayer(id));
    }

    /// Closes the layer `id` once the handler returns; a layer already gone
    /// is not an error.
    pub fn close_layer(&mut self, id: LayerId) {
        self.asks.surfaces.push(SurfaceAsk::CloseLayer(id));
    }

    /// Opens a second toplevel window as `spec` says, once the handler
    /// returns; its view is [`App::window_view`] and its input goes to
    /// [`App::window_input`] with the id returned. One the compositor
    /// cannot make is reported closed ([`App::window_closed`]).
    pub fn open_window(&mut self, spec: SecondWindowSpec) -> WindowId {
        let id = WindowId(self.asks.next_window);
        self.asks.next_window += 1;
        self.asks.surfaces.push(SurfaceAsk::OpenWindow(id, spec));
        id
    }

    /// Closes the second window `id` once the handler returns, without
    /// [`App::window_closed`] or [`App::window_close_requested`]; a window
    /// already gone is not an error.
    pub fn close_window(&mut self, id: WindowId) {
        self.asks.surfaces.push(SurfaceAsk::CloseWindow(id));
    }

    /// Sets the title of the second window `id` once the handler returns.
    pub fn set_window_title(&mut self, id: WindowId, title: &str) {
        self.asks
            .surfaces
            .push(SurfaceAsk::WindowTitle(id, title.to_owned()));
    }

    /// Asks for fullscreen on or off for the second window `id` once the
    /// handler returns, as [`AppCx::set_fullscreen`] does for the window
    /// handled now.
    pub fn set_window_fullscreen(&mut self, id: WindowId, on: bool) {
        self.asks
            .surfaces
            .push(SurfaceAsk::WindowFullscreen(id, on));
    }

    /// Asks the compositor to focus the second window `id` once the handler
    /// returns, as [`AppCx::activate`] does for the main window.
    pub fn raise_window(&mut self, id: WindowId) {
        self.asks.surfaces.push(SurfaceAsk::RaiseWindow(id));
    }

    /// Makes the second window `id` a child of a foreign window, once the
    /// handler returns: `handle` is its xdg-foreign handle, with or without
    /// the `wayland:` prefix (a portal's `parent_window`).
    pub fn set_window_parent(&mut self, id: WindowId, handle: &str) {
        let handle = handle.strip_prefix("wayland:").unwrap_or(handle);
        self.asks
            .surfaces
            .push(SurfaceAsk::WindowParent(id, handle.to_owned()));
    }

    /// The `Controls` second window whose input this handler answers; `None`
    /// for the main window's, a `Raw` window's and a worker's. The focus,
    /// menu and notice asked for here go to that window.
    pub fn window(&self) -> Option<WindowId> {
        self.asks.window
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
    /// The largest logical size the window accepts (`xdg_toplevel.set_max_size`),
    /// if any; equal to `min_size` it fixes the size.
    pub max_size: Option<(u32, u32)>,
    pub shortcuts: Vec<Shortcut>,
    /// Stops the loop after this long; for examples and smoke runs.
    pub exit_after: Option<Duration>,
    /// Counts frame times, late frames and rest frames as the shell's
    /// `--metrics` does; [`run`] returns the summary.
    pub metrics: bool,
    /// Where the painter looks up an [`IconKey::Theme`]: nowhere for a
    /// window that draws only the suite's own icons, or the user's icon
    /// theme for one that shows other applications' icons, as Hematita's
    /// Aplicaciones does.
    ///
    /// [`IconKey::Theme`]: celestina_paint::IconKey::Theme
    pub icon_themes: IconThemes,
    /// The window is not created when the loop starts: the app shows it with
    /// [`AppCx::show_window`], and may run with only its layers meanwhile.
    pub start_hidden: bool,
    /// The one type of drag-and-drop offer the window takes
    /// ([`App::accepts_drop`]); only [`DROP_URI_LIST`] (suite ADR 0012), any
    /// other is refused with a line in the log.
    pub drop_mime: Option<&'static str>,
}

/// The type a window takes drops of: a list of `file://` URIs.
pub const DROP_URI_LIST: &str = "text/uri-list";

impl WindowOptions {
    /// The runtime's description of the window these options open.
    pub fn window_spec(&self) -> WindowSpec {
        WindowSpec {
            app_id: self.app_id,
            title: self.title.clone(),
            size: self.size,
            min_size: self.min_size,
            max_size: self.max_size,
        }
    }
}

/// Publishes an app's messages into the loop from any thread; workers clone
/// it. It wraps the runtime's [`celestina_wayland::Sender`], which also
/// carries the host's own messages.
pub struct Sender<M>(celestina_wayland::Sender<HostMessage<M>>);

impl<M> Sender<M> {
    /// Wraps the runtime's sender of the host's messages.
    pub fn new(inner: celestina_wayland::Sender<HostMessage<M>>) -> Sender<M> {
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

/// What the appearance follower made of the file.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    /// The file's values, or the defaults for a file that does not exist.
    Read(Look),
    /// The file exists and cannot be read as text: keep the last values.
    Unreadable,
}

/// What reaches the host through the loop's channel.
pub enum HostMessage<M> {
    /// Sent once from `run`'s setup, which has no `RuntimeCtl`: create the
    /// window unless it starts hidden. The sender is the host's own, for
    /// [`HostMessage::Surfaces`].
    Start(celestina_wayland::Sender<HostMessage<M>>),
    /// The host sent it to itself: apply the surfaces the app asked for, and
    /// redraw every surface when a handler run from one of them asked for a
    /// redraw.
    Surfaces,
    /// The appearance follower read the file.
    Appearance(Reading),
    /// A video renderer has a new picture: redraw every surface.
    RedrawAll,
    /// The same for the player of one second window.
    RedrawWindow(WindowId),
    /// A message of the app's workers.
    App(M),
    /// The file dialog of that tag ended: the paths chosen.
    Chosen(u32, Vec<std::path::PathBuf>),
}

/// The window's effects through the control of its surface.
impl Effects for SurfaceCtl<'_> {
    fn redraw(&mut self) {
        self.request_redraw();
    }
    fn quit(&mut self) {
        self.stop();
    }
    fn set_title(&mut self, title: &str) {
        SurfaceCtl::set_title(self, title);
    }
    fn set_fullscreen(&mut self, on: bool) {
        SurfaceCtl::set_fullscreen(self, on);
    }
    fn activate(&mut self) {
        self.request_activation();
    }
    fn request_launch_token(&mut self, app_id: &str) -> Option<u64> {
        Some(SurfaceCtl::request_launch_token(self, app_id))
    }
    fn copy(&mut self, text: String) -> bool {
        self.set_clipboard_text(text)
    }
    fn copy_typed(&mut self, offers: Vec<(String, Vec<u8>)>) -> bool {
        self.set_clipboard_typed(offers)
    }
    fn paste(&mut self) {
        self.request_paste();
    }
    fn paste_typed(&mut self, prefer: &[&str]) {
        self.request_paste_typed(prefer);
    }
    fn clipboard_types(&mut self) -> Vec<String> {
        SurfaceCtl::clipboard_types(self).to_vec()
    }
    fn set_text_input(&mut self, enabled: bool) {
        self.set_text_input_enabled(enabled);
    }
    fn set_text_input_rect(&mut self, rect: Rect) {
        SurfaceCtl::set_text_input_rect(self, rect);
    }
    fn set_cursor(&mut self, shape: CursorShape) {
        SurfaceCtl::set_cursor(self, shape);
    }
    fn open_popup(
        &mut self,
        placement: Placement,
        size: (f32, f32),
        shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        Some(SurfaceCtl::open_popup(self, placement, size, shell))
    }
    fn close_popup(&mut self, id: PopupId) {
        SurfaceCtl::close_popup(self, id);
    }
    fn open_passive_popup(
        &mut self,
        placement: Placement,
        size: (f32, f32),
        shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        Some(SurfaceCtl::open_passive_popup(self, placement, size, shell))
    }
    fn move_popup(&mut self, id: PopupId, placement: Placement, size: (f32, f32)) {
        SurfaceCtl::move_popup(self, id, placement, size);
    }
    fn open_panel(&mut self, rect: Rect) -> Option<PopupId> {
        Some(SurfaceCtl::open_panel(self, rect))
    }
    fn move_panel(&mut self, id: PopupId, rect: Rect) {
        SurfaceCtl::move_panel(self, id, rect);
    }
    fn redraw_popup(&mut self, id: PopupId) {
        SurfaceCtl::redraw_popup(self, id);
    }
    fn start_drag(
        &mut self,
        serial: u32,
        mime: &str,
        payload: Vec<u8>,
        icon: Option<celestina_wayland::DragIcon>,
        actions: DragActions,
    ) {
        self.start_drag_with(serial, mime, payload, icon, actions);
    }
    fn export_handle(&mut self) -> Option<String> {
        SurfaceCtl::export_handle(self)
    }
}

impl Follow for TickCx<'_> {
    fn now(&self) -> Instant {
        TickCx::now(self)
    }

    fn reduced_motion(&self) -> bool {
        TickCx::reduced_motion(self)
    }

    fn wheel_glide(&self) -> Duration {
        self.ladder().ms(motion_tokens::WHEEL_GLIDE_MS)
    }

    fn edge_reach(&self) -> f32 {
        self.tree.edge_reach()
    }

    fn rect_of(&self, key: Key) -> Option<Rect> {
        TickCx::rect_of(self, key)
    }

    fn focused_within(&self, key: Key) -> Option<(Key, Rect)> {
        TickCx::focused_within(self, key)
    }

    fn scroll_gesture(&self) -> ScrollGesture {
        TickCx::scroll_gesture(self)
    }

    fn redraw(&mut self) {
        TickCx::redraw(self);
    }
}

impl<M: Send + 'static> Poster<M> for Sender<M> {
    fn post(&self, message: M) -> bool {
        self.send(message).is_ok()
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
            max_size: None,
            shortcuts: Vec::new(),
            exit_after: None,
            metrics: false,
            icon_themes: IconThemes::SuiteOnly,
            start_hidden: false,
            drop_mime: None,
        };
        let spec = options.window_spec();
        assert_eq!(spec.app_id, "org.celestina.Test");
        assert_eq!(spec.title, "Test");
        assert_eq!(spec.size, (880, 640));
        assert_eq!(spec.min_size, Some((560, 420)));
        assert_eq!(spec.max_size, None);
    }
}
