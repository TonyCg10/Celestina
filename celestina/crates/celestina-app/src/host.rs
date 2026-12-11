//! The window host: the runtime's [`Shell`] of one app window. It owns the
//! window's [`Tree`], its [`Interaction`] and the process's [`Painter`]
//! (made on the first frame, as the greeter makes its own).
//!
//! Each frame builds the app's view, applies and lays it out, paints the
//! backdrop and then the tree, and asks for the next frame while the tree
//! animates. Input reaches the tree through `Interaction`, and every
//! [`UiEvent`] goes to [`App::event`]; before that the host takes the
//! shortcut table, the keys of a focused password field ([`App::secret`]),
//! and Ctrl+C, Ctrl+X and Ctrl+V on a focused text field. The close request
//! goes to [`App::close_requested`] and the window's state sets
//! [`ViewCx::activated`]. A menu an app opens ([`AppCx::open_menu`]) is a
//! popup of the window drawn with the window's painter; its choice reaches
//! [`App::menu_picked`] when the window gets its `PopupClosed`. The input method is on while a text field has the
//! focus, and the pointer is a text cursor over a text or password field.
//!
//! While the app shows a dialog ([`App::modal`]) the host keeps two layers:
//! the window's content and the dialog's, each a tree of its own (a
//! [`Layer`]). The keys and the pointer reach the dialog's alone, so its
//! focus cycles inside it and a click outside its card finds nothing; Escape
//! goes to [`App::modal_dismissed`]. The content is drawn through
//! [`Painter::blurred`] at the `modalBlurSigma` token, then the `scrim`,
//! then the dialog; the backdrop stays outside the blur.
//!
//! A notice ([`AppCx::show_notice`]) is a third tree, painted last, over the
//! dialog's layer: no input is ever routed to it. The host asks for frames
//! while it rises or fades and for one when its time is up, nothing more
//! while it rests.
//!
//! What the host does to the window (redraw, quit, title, activation,
//! clipboard, input method, cursor, popups) goes through [`Effects`], so the tests
//! drive it with synthetic input and record the effects without a
//! compositor.
#![forbid(unsafe_code)]

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};

use celestina_paint::{Color, IconThemes, Painter, Rect, TextSystem, Theme};
use celestina_settings::Appearance;
use celestina_tokens::{border, control, radius};
use celestina_ui::{
    EditOp, FieldId, Interaction, Key, NodeId, SecretKey, Tree, UiEvent, View, ViewKind, BTN_LEFT,
};
use celestina_wayland::{
    CursorShape, FrameCx, InputEvent, OutputEvent, Placement, PopupId, PopupShell, RuntimeCtl,
    Shell, SurfaceCtl, SurfaceId, WindowSpec,
};

use crate::app::{
    shows, App, AppCx, Asks, Effects, HostMessage, Shortcut, TickCx, ViewCx, WindowOptions,
};
use crate::appearance::Reading;
use crate::error::AppError;
use crate::menu::{self, MenuCore, MenuItem, MenuPopup, SharedPainter};
use crate::modal::{card_key, first_focusable, modal_root, Entrance, Fade};
use crate::motion::{LitKeys, Motions, Slide};
use crate::notice::NoticeLayer;
use crate::secret::discard;

/// `XKB_KEY_c` and `XKB_KEY_C`: with Ctrl, copy.
const XKB_KEY_LOWER_C: u32 = 0x63;
const XKB_KEY_UPPER_C: u32 = 0x43;
/// `XKB_KEY_x` and `XKB_KEY_X`: with Ctrl, cut.
const XKB_KEY_LOWER_X: u32 = 0x78;
const XKB_KEY_UPPER_X: u32 = 0x58;
/// `XKB_KEY_v` and `XKB_KEY_V`: with Ctrl, paste.
const XKB_KEY_LOWER_V: u32 = 0x76;
const XKB_KEY_UPPER_V: u32 = 0x56;
/// `XKB_KEY_Left` and `XKB_KEY_Right`: they walk a group of options.
const XKB_KEY_LEFT: u32 = 0xff51;
const XKB_KEY_RIGHT: u32 = 0xff53;
/// The other keys of a slider: `XKB_KEY_Up`, `XKB_KEY_Down`, `XKB_KEY_Home`,
/// `XKB_KEY_End`, `XKB_KEY_Page_Up` and `XKB_KEY_Page_Down`.
const XKB_KEY_UP: u32 = 0xff52;
const XKB_KEY_DOWN: u32 = 0xff54;
const XKB_KEY_HOME: u32 = 0xff50;
const XKB_KEY_END: u32 = 0xff57;
const XKB_KEY_PAGE_UP: u32 = 0xff55;
const XKB_KEY_PAGE_DOWN: u32 = 0xff56;
/// `XKB_KEY_Return`, `XKB_KEY_KP_Enter` and `XKB_KEY_space`: the keys that
/// activate a focused node.
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_KP_ENTER: u32 = 0xff8d;
const XKB_KEY_SPACE: u32 = 0x20;
/// Tab, and Shift+Tab's `ISO_Left_Tab`: they leave a password field.
const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_ISO_LEFT_TAB: u32 = 0xfe20;

/// What Ctrl and a Latin letter do to the focused text field.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Clip {
    Copy,
    Cut,
    Paste,
}

/// The window's background, under the tree: a rectangle filled with the
/// window tint (over the compositor's blur) or the opaque fallback, and the
/// window's hairline inset half its width at the window radius less that
/// half, so its outer edge follows the corner niri clips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Backdrop {
    /// The whole window's fill.
    pub fill: Color,
    /// The hairline's colour.
    pub edge: Color,
    /// The rectangle the hairline is centred on.
    pub edge_rect: Rect,
    /// The hairline's width.
    pub width: f32,
    /// The hairline's corner radius.
    pub radius: f32,
}

impl Backdrop {
    /// The backdrop of a window of logical `size`: the tint follows
    /// `blur_available`, nothing else does.
    pub(crate) fn of(theme: &Theme, blur_available: bool, size: (f32, f32)) -> Backdrop {
        let width = border::HAIRLINE;
        let inset = width / 2.0;
        Backdrop {
            fill: if blur_available {
                theme.compositor_glass_tint
            } else {
                theme.compositor_glass_fallback
            },
            edge: theme.hairline_window,
            edge_rect: Rect {
                x: inset,
                y: inset,
                w: (size.0 - width).max(0.0),
                h: (size.1 - width).max(0.0),
            },
            width,
            radius: radius::WINDOW - inset,
        }
    }

    fn paint(&self, painter: &mut Painter, size: (f32, f32)) {
        painter.fill_rounded(Rect::whole(size), 0.0, self.fill);
        painter.stroke_rounded(self.edge_rect, self.radius, self.width, self.edge);
    }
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
    fn activate(&mut self) {
        self.request_activation();
    }
    fn copy(&mut self, text: String) -> bool {
        self.set_clipboard_text(text)
    }
    fn paste(&mut self) {
        self.request_paste();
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
}

/// The window's effects from a worker's message, where the runtime's
/// control is at hand and the window is reached through it.
struct RuntimeFx<'a, 'b> {
    ctl: &'a mut RuntimeCtl<'b>,
    window: Option<SurfaceId>,
}

impl RuntimeFx<'_, '_> {
    fn window(&mut self) -> Option<SurfaceCtl<'_>> {
        self.window.and_then(|id| self.ctl.surface(id))
    }
}

impl Effects for RuntimeFx<'_, '_> {
    fn redraw(&mut self) {
        if let Some(mut window) = self.window() {
            window.request_redraw();
        }
    }
    fn quit(&mut self) {
        self.ctl.stop();
    }
    fn set_title(&mut self, title: &str) {
        if let Some(mut window) = self.window() {
            window.set_title(title);
        }
    }
    fn activate(&mut self) {
        if let Some(mut window) = self.window() {
            window.request_activation();
        }
    }
    fn copy(&mut self, text: String) -> bool {
        self.window()
            .is_some_and(|mut window| window.set_clipboard_text(text))
    }
    fn paste(&mut self) {
        if let Some(mut window) = self.window() {
            window.request_paste();
        }
    }
    fn set_text_input(&mut self, enabled: bool) {
        if let Some(mut window) = self.window() {
            window.set_text_input_enabled(enabled);
        }
    }
    fn set_text_input_rect(&mut self, rect: Rect) {
        if let Some(mut window) = self.window() {
            window.set_text_input_rect(rect);
        }
    }
    fn set_cursor(&mut self, shape: CursorShape) {
        if let Some(mut window) = self.window() {
            window.set_cursor(shape);
        }
    }
    fn open_popup(
        &mut self,
        placement: Placement,
        size: (f32, f32),
        shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        self.window()
            .map(|mut window| window.open_popup(placement, size, shell))
    }
    fn close_popup(&mut self, id: PopupId) {
        if let Some(mut window) = self.window() {
            window.close_popup(id);
        }
    }
}

/// A tree, the input that reaches it, the gliding values of its controls
/// and the view it was last built from: the window's content, or an open
/// dialog.
struct Layer {
    tree: Tree,
    interaction: Interaction,
    /// What the controls of the view glide with, between frames.
    motions: Motions,
    /// The view last applied, which the tree was last laid out from: the
    /// focused node's kind is read from it, and a tick reads its layout.
    /// `None` before the first frame.
    view: Option<View>,
}

impl Layer {
    fn new(reduced_motion: bool, theme: &Theme) -> Layer {
        Layer {
            tree: Tree::new(reduced_motion, theme),
            interaction: Interaction::new(),
            motions: Motions::default(),
            view: None,
        }
    }

    /// The view `build` makes over this layer's highlight and gliding
    /// values; `None` when it shows nothing.
    fn build(
        &self,
        look: &Look<'_>,
        now: Instant,
        build: impl FnOnce(&ViewCx<'_>) -> Option<View>,
    ) -> Option<View> {
        let lit = LitKeys::of(&self.tree, self.tree.highlight());
        look.build(now, lit, &self.motions, build)
    }

    /// Applies `view` at `now`; whether it differs from the one before.
    fn apply(&mut self, view: View, now: Instant) -> bool {
        let changed = self.view.as_ref() != Some(&view);
        self.view = Some(view.clone());
        self.tree.apply(view, now);
        changed
    }

    fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now) || self.motions.is_animating(now)
    }
}

/// What every view of a frame is built with, but the layer's own state.
struct Look<'a> {
    theme: &'a Theme,
    size: (f32, f32),
    text_scale: f32,
    reduced_motion: bool,
    activated: bool,
}

impl Look<'_> {
    /// The view `build` makes with `lit` and `motions`, which are told when
    /// a view starts and ends.
    fn build(
        &self,
        now: Instant,
        lit: LitKeys,
        motions: &Motions,
        build: impl FnOnce(&ViewCx<'_>) -> Option<View>,
    ) -> Option<View> {
        let cx = ViewCx {
            theme: self.theme,
            size: self.size,
            text_scale: self.text_scale,
            reduced_motion: self.reduced_motion,
            activated: self.activated,
            now,
            lit,
            motions,
        };
        motions.begin();
        let view = build(&cx);
        motions.end();
        view
    }

    /// A frame at logical `size` in `theme`, under `appearance`, the window
    /// `activated` or not.
    fn of(theme: &Theme, appearance: Appearance, activated: bool, size: (f32, f32)) -> Look<'_> {
        Look {
            theme,
            size,
            text_scale: appearance.text_scale.factor() as f32,
            reduced_motion: appearance.reduced_motion,
            activated,
        }
    }
}

/// The dialog open on the window ([`App::modal`]).
struct OpenModal {
    /// The window's content, drawn blurred under the dialog; it takes no
    /// input until the dialog closes.
    beneath: Layer,
    /// The node that had the focus as the dialog opened, which gets it back.
    opener: Option<Key>,
    entrance: Entrance,
}

/// An [`AppCx`] over the tree the keys reach, with the window's own tree
/// beneath an open dialog.
fn app_cx<'a>(
    fx: &'a mut dyn Effects,
    asks: &'a mut Asks,
    layer: &'a mut Layer,
    modal: &'a mut Option<OpenModal>,
) -> AppCx<'a> {
    AppCx::new(
        fx,
        asks,
        &mut layer.tree,
        modal.as_mut().map(|open| &mut open.beneath.tree),
    )
}

/// The menu open on the window.
struct OpenMenu {
    /// Its popup.
    id: PopupId,
    /// What the popup draws and where it leaves the choice.
    core: Rc<RefCell<MenuCore>>,
}

/// One app window.
pub(crate) struct Host<A: App> {
    app: A,
    spec: WindowSpec,
    shortcuts: Vec<Shortcut>,
    /// The theme at text scale 1.
    base: Theme,
    /// The theme at the appearance's text scale.
    theme: Theme,
    appearance: Appearance,
    activated: bool,
    /// The layer the keys and the pointer reach: the window's content, or
    /// the open dialog's while there is one.
    layer: Layer,
    /// The dialog open on the window, with the window's content beneath it.
    modal: Option<OpenModal>,
    /// A focus the app asked for that the tree could not take yet, and a
    /// menu it asked to open.
    asks: Asks,
    /// The menu open on the window, if any.
    menu: Option<OpenMenu>,
    /// The notice showing, if any.
    notice: Option<NoticeLayer>,
    /// The input being handled is a key: a menu it opens starts with an item
    /// focused.
    keyboard: bool,
    /// The logical size and scale of the last layout.
    geometry: Option<((f32, f32), f32)>,
    /// The theme was rescaled since the last layout.
    rescaled: bool,
    /// The input method was last turned on (it starts off).
    text_input: bool,
    /// The slider the pointer drags and the level it last asked for.
    sliding: Option<(Key, u8)>,
    window: Option<SurfaceId>,
    /// The fonts until the painter takes them.
    fonts: Option<TextSystem>,
    /// Made on the first frame; an open menu draws with it too.
    painter: SharedPainter,
    /// Where a failure that stops the loop is told to `run`.
    failure: Rc<Cell<Option<AppError>>>,
}

impl<A: App> Host<A> {
    pub(crate) fn new(
        app: A,
        options: &WindowOptions,
        appearance: Appearance,
        fonts: Option<TextSystem>,
        failure: Rc<Cell<Option<AppError>>>,
    ) -> Host<A> {
        let base = Theme::dark();
        let theme = base.scaled(appearance.text_scale.factor());
        Host {
            app,
            spec: options.window_spec(),
            shortcuts: options.shortcuts.clone(),
            layer: Layer::new(appearance.reduced_motion, &theme),
            modal: None,
            base,
            theme,
            appearance,
            activated: false,
            asks: Asks::default(),
            menu: None,
            notice: None,
            keyboard: false,
            geometry: None,
            rescaled: false,
            text_input: false,
            sliding: None,
            window: None,
            fonts,
            painter: Rc::new(RefCell::new(None)),
            failure,
        }
    }

    /// Keeps the first failure for `run` to return.
    fn fail(&self, error: AppError) {
        let first = self.failure.take().unwrap_or(error);
        self.failure.set(Some(first));
    }

    /// Builds the app's view at `size` and applies it to the window's
    /// content, then the app's dialog ([`App::modal`]), opening or closing
    /// the dialog's layer as it appears or goes; then gives the focus the app
    /// asked for to a node the layer the keys reach now shows (a request for
    /// a node it does not show waits for a later view). Whether a view
    /// differs from the one before.
    fn rebuild(&mut self, size: (f32, f32), now: Instant, fx: &mut dyn Effects) -> bool {
        let look = Look::of(&self.theme, self.appearance, self.activated, size);
        let app = &self.app;
        let content = match &mut self.modal {
            Some(open) => &mut open.beneath,
            None => &mut self.layer,
        };
        let mut changed = content
            .build(&look, now, |cx| Some(app.view(cx)))
            .is_some_and(|view| content.apply(view, now));
        // Asked over the dialog's own layer once it is open; before that,
        // with no highlight and gliding values that are nobody's.
        let dialog = match &self.modal {
            Some(_) => self.layer.build(&look, now, |cx| app.modal(cx)),
            None => look.build(now, LitKeys::default(), &Motions::default(), |cx| {
                app.modal(cx)
            }),
        };
        match (dialog, self.modal.is_some()) {
            (Some(_), false) => {
                self.open_modal(now, fx);
                // Again over the new layer, so its glides, poses and groups
                // are the layer's own.
                let look = Look::of(&self.theme, self.appearance, self.activated, size);
                let app = &self.app;
                if let Some(dialog) = self.layer.build(&look, now, |cx| app.modal(cx)) {
                    let first = first_focusable(&dialog);
                    self.layer.apply(modal_root(dialog, size, look.theme), now);
                    if let Some(key) = first {
                        self.layer.interaction.focus_key(&mut self.layer.tree, key);
                    }
                }
                changed = true;
            }
            (Some(dialog), true) => {
                changed |= self.layer.apply(modal_root(dialog, size, look.theme), now);
            }
            (None, true) => {
                self.close_modal(fx);
                changed = true;
            }
            (None, false) => {}
        }
        if let Some(key) = self.asks.focus {
            if self.layer.interaction.focus_key(&mut self.layer.tree, key) {
                self.asks.focus = None;
            }
        }
        self.update_notice(size, now);
        changed
    }

    /// Takes the notice the app asked for (it appears at `now`, so its time
    /// runs from the first frame that draws it), drops the one whose time is
    /// up and applies the layer for a window of `size`. None of it is a
    /// change of what the app's layout depends on.
    fn update_notice(&mut self, size: (f32, f32), now: Instant) {
        let reduced = self.appearance.reduced_motion;
        if let Some(notice) = self.asks.notice.take() {
            self.notice = Some(NoticeLayer::new(notice, now, reduced, &self.theme));
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|layer| layer.gone(now, &self.theme, reduced))
        {
            self.notice = None;
        }
        if let Some(layer) = &mut self.notice {
            layer.apply(size, &self.theme, now);
        }
    }

    /// Closes the menu open on the window with no choice, whatever it had
    /// chosen; its end still returns the focus to its anchor.
    fn dismiss_menu(&mut self, fx: &mut dyn Effects) {
        if let Some(menu) = &self.menu {
            if let Ok(mut core) = menu.core.try_borrow_mut() {
                core.cancel();
            }
            fx.close_popup(menu.id);
        }
    }

    /// The dialog appeared: its empty layer takes the keys and the pointer,
    /// the window's content goes beneath it with no focus and no hover (its
    /// ring and its hover plate are not drawn under the blur), and a menu
    /// open on the window closes with no choice; its anchor gets the focus
    /// once the dialog closes.
    fn open_modal(&mut self, now: Instant, fx: &mut dyn Effects) {
        self.dismiss_menu(fx);
        let fresh = Layer::new(self.appearance.reduced_motion, &self.theme);
        let mut beneath = std::mem::replace(&mut self.layer, fresh);
        let opener = beneath
            .tree
            .highlight()
            .focused
            .map(|id| beneath.tree.key_of(id));
        // Neither yields an event: no focus change or hover is reported.
        beneath
            .interaction
            .key(&mut beneath.tree, &InputEvent::FocusLost);
        beneath
            .interaction
            .pointer(&mut beneath.tree, &InputEvent::PointerLeave, now);
        self.sliding = None;
        self.modal = Some(OpenModal {
            beneath,
            opener,
            entrance: Entrance::new(now),
        });
    }

    /// The dialog went: the window's content takes the keys and the pointer
    /// again, and the node that had the focus as the dialog opened gets it
    /// back when the content still shows it.
    fn close_modal(&mut self, fx: &mut dyn Effects) {
        let Some(open) = self.modal.take() else {
            return;
        };
        // A menu anchored on the dialog goes with it.
        self.dismiss_menu(fx);
        self.layer = open.beneath;
        self.sliding = None;
        if let Some(key) = open.opener {
            self.layer.interaction.focus_key(&mut self.layer.tree, key);
        }
    }

    /// What a frame does before painting: the tick (over the last layout),
    /// [`Host::rebuild`] and `lay_out` at `size` and `scale`, of the window's
    /// content and of an open dialog. Whether one more frame is due: the
    /// tick asked for it, or what the layout depends on changed in this frame
    /// (a view, the size, the scale or the theme's text scale), so the next
    /// tick reads the new layout. A frame that changed none of them asks for
    /// nothing.
    fn prepare(
        &mut self,
        size: (f32, f32),
        scale: f32,
        now: Instant,
        fx: &mut dyn Effects,
        mut lay_out: impl FnMut(&mut Tree),
    ) -> bool {
        let again = self.tick(now);
        let changed = self.rebuild(size, now, fx);
        if let Some(open) = &mut self.modal {
            lay_out(&mut open.beneath.tree);
        }
        lay_out(&mut self.layer.tree);
        if let Some(layer) = &mut self.notice {
            lay_out(&mut layer.tree);
            if layer.calibrate() {
                layer.apply(size, &self.theme, now);
                lay_out(&mut layer.tree);
            }
        }
        let moved = self.geometry.replace((size, scale)) != Some((size, scale));
        let rescaled = std::mem::take(&mut self.rescaled);
        again || changed || moved || rescaled
    }

    /// [`Host::prepare`] at scale 1 with `measure` instead of the painter's
    /// text system.
    #[cfg(test)]
    pub(crate) fn lay_out_measured(
        &mut self,
        size: (f32, f32),
        now: Instant,
        fx: &mut dyn Effects,
        mut measure: impl FnMut(&str, &celestina_paint::TextStyle, Option<f32>) -> (f32, f32),
    ) -> bool {
        self.prepare(size, 1.0, now, fx, |tree| {
            tree.layout_measured(size, &mut measure);
        })
    }

    /// Whether a tree, a control's gliding value, the dialog's entrance or
    /// the notice moves at `now`. A still dialog over still content, and a
    /// notice at rest, move nothing.
    pub(crate) fn is_animating(&self, now: Instant) -> bool {
        let reduced = self.appearance.reduced_motion;
        self.notice
            .as_ref()
            .is_some_and(|layer| layer.moving(now, &self.theme, reduced))
            || self.layer.is_animating(now)
            || self.modal.as_ref().is_some_and(|open| {
                open.beneath.is_animating(now)
                    || open
                        .entrance
                        .moving(now, &self.theme, self.appearance.reduced_motion)
            })
    }

    /// The tree the keys reach, as last laid out: the window's, or the open
    /// dialog's.
    #[cfg(test)]
    pub(crate) fn tree(&self) -> &Tree {
        &self.layer.tree
    }

    /// The window's tree under an open dialog.
    #[cfg(test)]
    pub(crate) fn beneath(&self) -> Option<&Tree> {
        self.modal.as_ref().map(|open| &open.beneath.tree)
    }

    /// Where the open dialog's entrance is at `now`.
    #[cfg(test)]
    pub(crate) fn modal_fade(&self, now: Instant) -> Option<Fade> {
        self.modal.as_ref().map(|open| {
            open.entrance
                .at(now, &self.theme, self.appearance.reduced_motion)
        })
    }

    /// The notice showing, if any.
    #[cfg(test)]
    pub(crate) fn notice(&self) -> Option<&NoticeLayer> {
        self.notice.as_ref()
    }

    /// What the notice paints at `now`; `None` with no notice or once it is
    /// gone.
    #[cfg(test)]
    pub(crate) fn notice_look(&self, now: Instant) -> Option<crate::notice::Look> {
        self.notice
            .as_ref()?
            .look(now, &self.theme, self.appearance.reduced_motion)
    }

    /// How long until the notice's time is up while it rests; the frame
    /// asked for at that time. `None` while it moves, and with no notice.
    pub(crate) fn notice_wait(&self, now: Instant) -> Option<std::time::Duration> {
        self.notice
            .as_ref()?
            .wait(now, &self.theme, self.appearance.reduced_motion)
    }

    #[cfg(test)]
    pub(crate) fn app(&self) -> &A {
        &self.app
    }

    #[cfg(test)]
    pub(crate) fn app_mut(&mut self) -> &mut A {
        &mut self.app
    }

    /// The popup and the core of the menu open on the window.
    #[cfg(test)]
    pub(crate) fn menu(&self) -> Option<(PopupId, Rc<RefCell<MenuCore>>)> {
        self.menu
            .as_ref()
            .map(|menu| (menu.id, Rc::clone(&menu.core)))
    }

    /// The root of the view last built for the layer the keys reach; `None`
    /// before the first frame.
    #[cfg(test)]
    pub(crate) fn view(&self) -> Option<&View> {
        self.layer.view.as_ref()
    }

    /// Runs the app's tick at `now` over the last layout of the window's
    /// content; whether it asked for another frame.
    fn tick(&mut self, now: Instant) -> bool {
        let content = self
            .modal
            .as_ref()
            .map_or(&self.layer, |open| &open.beneath);
        let mut cx = TickCx::new(
            now,
            self.appearance.reduced_motion,
            &content.tree,
            content.view.as_ref(),
        );
        self.app.tick(&mut cx);
        cx.wants_redraw()
    }

    /// One input event of the window.
    pub(crate) fn handle_input(&mut self, ev: InputEvent, fx: &mut dyn Effects, now: Instant) {
        self.input_event(ev, fx, now);
        self.sync_text_input(fx);
    }

    fn input_event(&mut self, ev: InputEvent, fx: &mut dyn Effects, now: Instant) {
        self.keyboard = matches!(ev, InputEvent::Key { .. } | InputEvent::KeyRepeat { .. });
        match ev {
            InputEvent::CloseRequested => {
                // The menu goes with no choice, whatever it had chosen; its
                // end still returns the focus to its anchor.
                self.dismiss_menu(fx);
                self.app.close_requested(&mut app_cx(
                    fx,
                    &mut self.asks,
                    &mut self.layer,
                    &mut self.modal,
                ));
                self.settle(fx);
            }
            InputEvent::PopupClosed { id, .. } => self.menu_closed(id, fx),
            // `tiled` is not read: niri keeps reporting it for a window
            // toggled to floating.
            InputEvent::WindowState(state) => {
                if state.activated != self.activated {
                    self.activated = state.activated;
                    fx.redraw();
                }
            }
            // The popup's grab closes a menu only for a press in another
            // client's surface: a press anywhere in this window closes it
            // with no choice and reaches nothing under it.
            InputEvent::PointerPress { .. } if self.menu.is_some() => self.dismiss_menu(fx),
            InputEvent::PointerMotion { .. }
            | InputEvent::PointerPress { .. }
            | InputEvent::PointerRelease { .. }
            | InputEvent::PointerLeave
            | InputEvent::Axis { .. } => {
                let before = self.layer.tree.highlight();
                let events = self
                    .layer
                    .interaction
                    .pointer(&mut self.layer.tree, &ev, now);
                let events = self.slide_pointer(&ev, events);
                self.focus_clicked_secret(&events);
                self.deliver(events, before, fx);
                let shape = self.cursor();
                fx.set_cursor(shape);
            }
            InputEvent::Key { .. }
            | InputEvent::KeyRepeat { .. }
            | InputEvent::FocusLost
            | InputEvent::Preedit { .. }
            | InputEvent::CommitText(_)
            | InputEvent::Paste(_) => self.key(ev, fx),
            InputEvent::Modifiers(_) | InputEvent::FocusEnter { .. } => {}
        }
    }

    /// A keyboard event: the shortcut table, then a focused password field,
    /// then the clipboard keys of a focused text field, then the tree.
    fn key(&mut self, ev: InputEvent, fx: &mut dyn Effects) {
        let secret = self.focused_secret();
        // An open dialog takes every key: no shortcut fires under it.
        let shortcut = self.shortcut_of(&ev).filter(|_| self.modal.is_none());
        if let Some(id) = shortcut {
            if secret.is_some() {
                discard(ev);
            }
            self.app.shortcut(
                id,
                &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal),
            );
            self.settle(fx);
            return;
        }
        if let Some(key) = secret {
            self.secret_key(key, ev, fx);
            return;
        }
        if self.clipboard_key(&ev, fx) || self.group_key(&ev, fx) || self.slide_key(&ev, fx) {
            return;
        }
        let before = self.layer.tree.highlight();
        let events = self.layer.interaction.key(&mut self.layer.tree, &ev);
        self.deliver(events, before, fx);
    }

    /// A keyboard event while the password field keyed `key` has the focus:
    /// the field spends it, as the shell's prompts hand theirs every key.
    /// Tab and the keyboard leaving also reach the tree, which moves or
    /// clears the focus. Enter on a non-empty secret is `Activate(key)` and
    /// Escape is `Escape`; an edit, and a wipe, call `App::secret_changed`.
    fn secret_key(&mut self, key: Key, ev: InputEvent, fx: &mut dyn Effects) {
        let before = self.layer.tree.highlight();
        let leaves = matches!(
            ev,
            InputEvent::FocusLost
                | InputEvent::Key {
                    keysym: XKB_KEY_TAB | XKB_KEY_ISO_LEFT_TAB,
                    pressed: true,
                    ..
                }
        );
        let mut events = if leaves {
            self.layer.interaction.key(&mut self.layer.tree, &ev)
        } else {
            Vec::new()
        };
        let Some(input) = self.app.secret(key) else {
            discard(ev);
            return;
        };
        let was_empty = input.is_empty();
        let outcome = input.handle(ev);
        let wiped = !was_empty && input.is_empty();
        match outcome {
            SecretKey::Submit => events.push(UiEvent::Activate(key)),
            SecretKey::Cancel => events.push(UiEvent::Escape),
            SecretKey::Edited | SecretKey::Refused | SecretKey::Ignored => {}
        }
        if outcome == SecretKey::Edited || wiped {
            self.app.secret_changed(
                key,
                &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal),
            );
            fx.redraw();
        }
        self.deliver(events, before, fx);
    }

    /// The pointer on a slider (`ViewCx::slides`): a left press on one
    /// starts a drag, which asks for the level under the pointer then and at
    /// every motion until the release, wherever the pointer goes. `events`
    /// are the tree's for the same input; the slider's own click is taken
    /// out of them and its level changes are added.
    fn slide_pointer(&mut self, ev: &InputEvent, mut events: Vec<UiEvent>) -> Vec<UiEvent> {
        let x = match *ev {
            InputEvent::PointerPress {
                x,
                button: BTN_LEFT,
                ..
            } => {
                let pressed = self
                    .layer
                    .tree
                    .highlight()
                    .pressed
                    .map(|id| self.layer.tree.key_of(id));
                self.sliding = pressed.and_then(|key| {
                    self.layer
                        .motions
                        .slide(key)
                        .map(|slide| (key, slide.level))
                });
                x
            }
            InputEvent::PointerMotion { x, .. } => x,
            // The button that started the drag ends it.
            InputEvent::PointerRelease {
                button: BTN_LEFT, ..
            }
            | InputEvent::PointerLeave => {
                if let Some((key, _)) = self.sliding.take() {
                    events.retain(|event| *event != UiEvent::Click(key));
                }
                return events;
            }
            _ => return events,
        };
        let Some((key, last)) = self.sliding else {
            return events;
        };
        let (Some(slide), Some(node)) = (
            self.layer.motions.slide(key),
            self.layer.tree.node_by_key(key),
        ) else {
            self.sliding = None;
            return events;
        };
        let rect = self.layer.tree.rect(node);
        let level = slide.level_at(x, rect.x, rect.w);
        if level != last {
            self.sliding = Some((key, level));
            events.push(UiEvent::SliderChanged(key, level));
        }
        events
    }

    /// The keys of a focused slider (`ViewCx::slides`), with no modifier:
    /// the arrows step its level, Page Up and Page Down move it a tenth of
    /// its range, Home and End take it to its ends; Enter and Space are
    /// taken and do nothing. Whether the key was taken here.
    fn slide_key(&mut self, ev: &InputEvent, fx: &mut dyn Effects) -> bool {
        let (InputEvent::Key {
            keysym,
            modifiers,
            pressed: true,
            ..
        }
        | InputEvent::KeyRepeat {
            keysym, modifiers, ..
        }) = ev
        else {
            return false;
        };
        if modifiers.ctrl || modifiers.shift || modifiers.alt || modifiers.logo {
            return false;
        }
        let Some(focused) = self.layer.tree.highlight().focused else {
            return false;
        };
        let key = self.layer.tree.key_of(focused);
        let Some(slide) = self.layer.motions.slide(key) else {
            return false;
        };
        let page = (slide.max / 10).max(1);
        let at = slide.level.min(slide.max);
        let level = match *keysym {
            XKB_KEY_LEFT | XKB_KEY_DOWN => at.saturating_sub(1),
            XKB_KEY_RIGHT | XKB_KEY_UP => at.saturating_add(1),
            XKB_KEY_PAGE_DOWN => at.saturating_sub(page),
            XKB_KEY_PAGE_UP => at.saturating_add(page),
            XKB_KEY_HOME => 0,
            XKB_KEY_END => slide.max,
            // A slider has nothing to activate: the keys end here.
            XKB_KEY_RETURN | XKB_KEY_KP_ENTER | XKB_KEY_SPACE => at,
            _ => return false,
        }
        .min(slide.max);
        if level != at {
            // The next key may come before the next view: it steps from here.
            self.layer.motions.set_slide(key, Slide { level, ..slide });
            let was = self.layer.tree.highlight();
            self.deliver(vec![UiEvent::SliderChanged(key, level)], was, fx);
        }
        true
    }

    /// Left and Right, with no modifier, on a focused node the last view put
    /// in a group (`ViewCx::neighbours`): the focus moves to the node beside
    /// it and the app is told that node was activated; at an end of the
    /// group nothing moves. Whether the key was taken here.
    fn group_key(&mut self, ev: &InputEvent, fx: &mut dyn Effects) -> bool {
        let InputEvent::Key {
            keysym,
            modifiers,
            pressed: true,
            ..
        } = ev
        else {
            return false;
        };
        if modifiers.ctrl || modifiers.shift || modifiers.alt || modifiers.logo {
            return false;
        }
        let Some(focused) = self.layer.tree.highlight().focused else {
            return false;
        };
        let Some((before, after)) = self
            .layer
            .motions
            .neighbours(self.layer.tree.key_of(focused))
        else {
            return false;
        };
        let beside = match *keysym {
            XKB_KEY_LEFT => before,
            XKB_KEY_RIGHT => after,
            _ => return false,
        };
        if let Some(key) = beside {
            let was = self.layer.tree.highlight();
            if self.layer.interaction.focus_key(&mut self.layer.tree, key) {
                self.deliver(vec![UiEvent::Activate(key)], was, fx);
            }
        }
        true
    }

    /// The key of the focused node when the app shows a password field
    /// there.
    fn focused_secret(&mut self) -> Option<Key> {
        let key = self.layer.tree.key_of(self.layer.tree.highlight().focused?);
        self.app.secret(key).map(|_| key)
    }

    /// A click on a password field gives it the focus, as a press gives a
    /// text field its own.
    fn focus_clicked_secret(&mut self, events: &[UiEvent]) {
        for event in events {
            if let UiEvent::Click(key) = *event {
                if self.app.secret(key).is_some() {
                    self.layer.interaction.focus_key(&mut self.layer.tree, key);
                }
            }
        }
    }

    /// The pointer's shape: a text cursor over a text or password field,
    /// the default elsewhere.
    fn cursor(&mut self) -> CursorShape {
        let Some(node) = self.layer.tree.highlight().hovered else {
            return CursorShape::Default;
        };
        let field = self
            .view_of(node)
            .is_some_and(|view| matches!(view.kind, ViewKind::Field { .. }));
        if field || self.app.secret(self.layer.tree.key_of(node)).is_some() {
            CursorShape::Text
        } else {
            CursorShape::Default
        }
    }

    /// Turns the input method on while a text field has the focus and off
    /// otherwise, sending only a change. A password field never takes it.
    fn sync_text_input(&mut self, fx: &mut dyn Effects) {
        let wanted = self.focused_field().is_some();
        if wanted != self.text_input {
            self.text_input = wanted;
            fx.set_text_input(wanted);
        }
    }

    /// Tells the input method where the focused text field's caret is in the
    /// last layout: a line the field's height tall. Nothing without one.
    pub(crate) fn place_caret(&self, fx: &mut dyn Effects) {
        let Some(node) = self.layer.tree.highlight().focused else {
            return;
        };
        let Some(field) = self
            .focused_field()
            .and_then(|id| self.layer.tree.field(id))
        else {
            return;
        };
        let rect = self.layer.tree.rect(node);
        fx.set_text_input_rect(Rect {
            x: rect.x + field.caret_x() - field.scroll_x(),
            y: rect.y,
            w: 0.0,
            h: rect.h,
        });
    }

    /// Hands `events` to the app, and redraws when there were any or the
    /// highlight moved from `before`.
    fn deliver(
        &mut self,
        events: Vec<UiEvent>,
        before: celestina_ui::Highlight,
        fx: &mut dyn Effects,
    ) {
        let changed = !events.is_empty() || self.layer.tree.highlight() != before;
        // A dialog opens and closes only as a frame builds the views.
        let modal = self.modal.is_some();
        for event in events {
            let cx = &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal);
            // Escape in an open dialog asks the app to dismiss it.
            if event == UiEvent::Escape && modal {
                self.app.modal_dismissed(cx);
            } else {
                self.app.event(event, cx);
            }
        }
        self.settle(fx);
        if changed {
            fx.redraw();
        }
    }

    /// What a handler asked for, once it returned: a focus goes to its node
    /// when the tree shows it, else it waits for the next view; a menu
    /// opens.
    fn settle(&mut self, fx: &mut dyn Effects) {
        if let Some(key) = self.asks.focus {
            if self.layer.interaction.focus_key(&mut self.layer.tree, key) {
                self.asks.focus = None;
                fx.redraw();
            }
        }
        if let Some((anchor, items)) = self.asks.menu.take() {
            self.open_menu(anchor, items, fx);
        }
        // The notice appears with the next frame.
        if self.asks.notice.is_some() {
            fx.redraw();
        }
    }

    /// Opens a menu of `items` under the node keyed `anchor`, in a popup the
    /// size of the menu. A menu already open is replaced: the runtime closes
    /// it, and its end is not this menu's. Nothing opens for an anchor the
    /// last view did not show or with no items.
    fn open_menu(&mut self, anchor: Key, items: Vec<MenuItem>, fx: &mut dyn Effects) {
        let shown = self
            .layer
            .view
            .as_ref()
            .is_some_and(|view| shows(view, anchor));
        let node = self.layer.tree.node_by_key(anchor).filter(|_| shown);
        let Some(node) = node.filter(|_| !items.is_empty()) else {
            tracing::warn!(?anchor, "menu: no anchor shown or no items; not opened");
            return;
        };
        if let Some(old) = self.menu.take() {
            if let Ok(mut core) = old.core.try_borrow_mut() {
                core.cancel();
            }
        }
        let core = MenuCore::new(
            anchor,
            items,
            &self.theme,
            self.appearance.text_scale.factor() as f32,
            self.appearance.reduced_motion,
            self.keyboard,
        );
        let size = core.size();
        let core = Rc::new(RefCell::new(core));
        let shell = MenuPopup::new(Rc::clone(&core), Rc::clone(&self.painter));
        let placement = menu::placement(self.layer.tree.rect(node), &self.theme);
        if let Some(id) = fx.open_popup(placement, size, Box::new(shell)) {
            self.menu = Some(OpenMenu { id, core });
        }
    }

    /// The popup `id` is gone. When it was the menu's, the focus goes back
    /// to its anchor and the item chosen, if any, reaches the app; a menu
    /// the compositor dismissed, one replaced by another and one the window
    /// closed choose nothing.
    fn menu_closed(&mut self, id: PopupId, fx: &mut dyn Effects) {
        let Some(menu) = self.menu.take_if(|menu| menu.id == id) else {
            return;
        };
        let (anchor, pick) = match menu.core.try_borrow_mut() {
            Ok(mut core) => (core.anchor(), core.take_pick()),
            Err(_) => return,
        };
        // An anchor the view no longer shows has no focus to return.
        let beneath = self.modal.as_ref().map(|open| &open.beneath);
        if std::iter::once(&self.layer)
            .chain(beneath)
            .any(|layer| layer.view.as_ref().is_some_and(|view| shows(view, anchor)))
        {
            self.asks.focus = Some(anchor);
        }
        if let Some(index) = pick {
            self.app.menu_picked(
                anchor,
                index,
                &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal),
            );
        }
        self.settle(fx);
        fx.redraw();
    }

    /// The id of the shortcut a key press fires, if one does.
    fn shortcut_of(&self, ev: &InputEvent) -> Option<u16> {
        let InputEvent::Key {
            keysym,
            modifiers,
            pressed: true,
            ..
        } = ev
        else {
            return None;
        };
        if modifiers.logo {
            return None;
        }
        self.shortcuts
            .iter()
            .find(|s| {
                s.keysym == *keysym
                    && s.ctrl == modifiers.ctrl
                    && s.shift == modifiers.shift
                    && s.alt == modifiers.alt
            })
            .map(|s| s.id)
    }

    /// Ctrl+C, Ctrl+X and Ctrl+V on the focused text field. With a
    /// selection, a copy offers the selected text to the clipboard and a cut
    /// whose offer was taken deletes it; a paste asks for the clipboard's
    /// text, which comes back as `InputEvent::Paste` and edits the field
    /// through the tree. Whether the key was taken here.
    fn clipboard_key(&mut self, ev: &InputEvent, fx: &mut dyn Effects) -> bool {
        let InputEvent::Key {
            keysym,
            modifiers,
            pressed: true,
            ..
        } = ev
        else {
            return false;
        };
        if !modifiers.ctrl || modifiers.shift || modifiers.alt || modifiers.logo {
            return false;
        }
        let clip = match *keysym {
            XKB_KEY_LOWER_C | XKB_KEY_UPPER_C => Clip::Copy,
            XKB_KEY_LOWER_X | XKB_KEY_UPPER_X => Clip::Cut,
            XKB_KEY_LOWER_V | XKB_KEY_UPPER_V => Clip::Paste,
            _ => return false,
        };
        let Some(id) = self.focused_field() else {
            return false;
        };
        if clip == Clip::Paste {
            fx.paste();
            return true;
        }
        let Some(selected) = self.layer.tree.field(id).and_then(|field| {
            let range = field.selection()?;
            field.text().get(range).map(str::to_owned)
        }) else {
            return false;
        };
        if fx.copy(selected) && clip == Clip::Cut {
            let edited = self
                .layer
                .tree
                .field_mut(id)
                .is_some_and(|field| field.edit(EditOp::Backspace));
            if edited {
                let before = self.layer.tree.highlight();
                self.deliver(vec![UiEvent::FieldChanged(id)], before, fx);
            }
        }
        true
    }

    /// The text field that has the keyboard focus. A password field is
    /// never one: the tree holds no secret.
    fn focused_field(&self) -> Option<FieldId> {
        match self.view_of(self.layer.tree.highlight().focused?)?.kind {
            ViewKind::Field { id, .. } => Some(id),
            _ => None,
        }
    }

    /// The view `node` was built from: its path of keys, followed through
    /// the view last applied.
    fn view_of(&self, node: NodeId) -> Option<&View> {
        let mut path = Vec::new();
        let mut node = Some(node);
        while let Some(id) = node {
            path.push(self.layer.tree.key_of(id));
            node = self.layer.tree.parent_of(id);
        }
        let mut keys = path.iter().rev();
        let mut view = self
            .layer
            .view
            .as_ref()
            .filter(|v| keys.next() == Some(&v.key))?;
        for key in keys {
            view = view.children.iter().find(|child| child.key == *key)?;
        }
        Some(view)
    }

    /// The appearance follower read the file: a new text scale or reduced
    /// motion rescales the theme and redraws; an unreadable file keeps the
    /// last values.
    pub(crate) fn appearance(&mut self, reading: Reading, fx: &mut dyn Effects) {
        let Reading::Read(appearance) = reading else {
            return;
        };
        let changed = appearance.text_scale != self.appearance.text_scale
            || appearance.reduced_motion != self.appearance.reduced_motion;
        self.appearance = appearance;
        if !changed {
            return;
        }
        // As the shell does: the dark theme at the file's text scale.
        self.theme = self.base.scaled(appearance.text_scale.factor());
        self.rescaled = true;
        let beneath = self.modal.as_mut().map(|open| &mut open.beneath.tree);
        let notice = self.notice.as_mut().map(|layer| &mut layer.tree);
        for tree in std::iter::once(&mut self.layer.tree)
            .chain(beneath)
            .chain(notice)
        {
            tree.set_theme(&self.theme);
            tree.set_reduced_motion(appearance.reduced_motion);
        }
        if let Ok(mut slot) = self.painter.try_borrow_mut() {
            if let Some(painter) = slot.as_mut() {
                painter.set_theme(self.theme.clone());
            }
        }
        fx.redraw();
    }

    /// The painter, made on the first frame. `false` when it cannot be
    /// made: the loop is then stopping.
    fn ensure_painter(&mut self, cx: &FrameCx<'_>) -> bool {
        match self.painter.try_borrow() {
            Ok(slot) if slot.is_some() => return true,
            Ok(_) => {}
            // A frame never runs inside another.
            Err(_) => return false,
        }
        let Some(fonts) = self.fonts.take() else {
            // It failed once and the loop is stopping.
            return false;
        };
        // The suite's own icons only, as the greeter: no desktop setting is
        // read and no program runs to find an icon theme.
        match Painter::with_icon_themes(
            cx.proc_address,
            self.theme.clone(),
            fonts,
            IconThemes::SuiteOnly,
        ) {
            Ok(painter) => match self.painter.try_borrow_mut() {
                Ok(mut slot) => {
                    *slot = Some(painter);
                    true
                }
                Err(_) => false,
            },
            Err(error) => {
                self.fail(AppError::Paint(error));
                cx.stop();
                false
            }
        }
    }
}

impl<A: App> Host<A> {
    /// Paints the notice, if one shows, over everything the window drew.
    fn paint_notice(&mut self, painter: &mut Painter, now: Instant) {
        let reduced = self.appearance.reduced_motion;
        if let Some(layer) = &mut self.notice {
            layer.paint(painter, now, &self.theme, reduced);
        }
    }

    /// Paints the window's content over the backdrop; with a dialog open,
    /// the content through a blur of the `modalBlurSigma` token, the `scrim`
    /// over the whole window and the dialog's layer on top. While the
    /// dialog enters, the blurred layer, the scrim and the card fade in over
    /// the sharp content, and the card grows to its size.
    fn paint_layers(&mut self, painter: &mut Painter, size: (f32, f32), now: Instant) {
        let Some(open) = &mut self.modal else {
            self.layer.tree.paint(painter, now);
            return;
        };
        let fade = open
            .entrance
            .at(now, &self.theme, self.appearance.reduced_motion);
        let whole = Rect::whole(size);
        if fade.layer < 1.0 {
            open.beneath.tree.paint(painter, now);
        }
        painter.push_state();
        painter.opacity(fade.layer);
        let beneath = &mut open.beneath.tree;
        painter.blurred(whole, control::MODAL_BLUR_SIGMA, &mut |painter| {
            beneath.paint(painter, now);
        });
        painter.fill_rounded(whole, 0.0, self.theme.scrim);
        let card = self
            .layer
            .tree
            .node_by_key(card_key())
            .map(|id| self.layer.tree.rect(id));
        if let Some(card) = card.filter(|_| fade != Fade::IN) {
            painter.opacity(fade.card);
            painter.scale_about(card.x + card.w / 2.0, card.y + card.h / 2.0, fade.scale);
        }
        self.layer.tree.paint(painter, now);
        painter.pop_state();
    }
}

impl<A: App> Shell for Host<A> {
    type Message = HostMessage<A::Message>;

    fn output(&mut self, _ev: OutputEvent, _ctl: &mut RuntimeCtl<'_>) {}

    fn frame(&mut self, cx: &mut FrameCx<'_>) {
        if !self.ensure_painter(cx) {
            return;
        }
        let shared = Rc::clone(&self.painter);
        let Ok(mut slot) = shared.try_borrow_mut() else {
            tracing::warn!("the painter is in use; frame skipped");
            cx.ctl.request_redraw();
            return;
        };
        let Some(painter) = slot.as_mut() else {
            return;
        };
        let (now, size, dpr) = (cx.now, cx.size, cx.scale as f32);
        // The tick runs before the view: the tree still holds the last
        // layout.
        let again = self.prepare(size, dpr, now, &mut cx.ctl, |tree| {
            tree.layout(size, painter.text(), dpr);
        });
        let beneath = self.modal.as_mut().map(|open| &mut open.beneath.tree);
        for tree in std::iter::once(&mut self.layer.tree).chain(beneath) {
            if let Some(fault) = tree.take_fault() {
                tracing::warn!(%fault, "layout fault");
            }
        }
        // A new view may have taken the focus from a text field.
        self.sync_text_input(&mut cx.ctl);
        self.place_caret(&mut cx.ctl);
        if cx.blur_available {
            cx.ctl.set_blur_region(&[Rect::whole(size)]);
        }
        painter.begin(size, dpr, cx.blur_available);
        Backdrop::of(&self.theme, cx.blur_available, size).paint(painter, size);
        self.paint_layers(painter, size, now);
        self.paint_notice(painter, now);
        painter.end();
        if again || self.is_animating(now) {
            cx.ctl.request_redraw();
        }
        let beneath = self.modal.as_ref().map(|open| &open.beneath.tree);
        let wait = std::iter::once(&self.layer.tree)
            .chain(beneath)
            .filter_map(|tree| tree.ambient_wait(now))
            .chain(self.notice_wait(now))
            .min();
        if let Some(wait) = wait {
            cx.ctl.redraw_after(wait);
        }
    }

    fn input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) {
        self.handle_input(ev, ctl, Instant::now());
    }

    fn message(&mut self, msg: Self::Message, ctl: &mut RuntimeCtl<'_>) {
        match msg {
            HostMessage::Start => match ctl.create_window(self.spec.clone()) {
                Ok(id) => self.window = Some(id),
                Err(error) => {
                    self.fail(AppError::Runtime(error));
                    ctl.stop();
                }
            },
            HostMessage::Appearance(reading) => {
                let window = self.window;
                self.appearance(reading, &mut RuntimeFx { ctl, window });
            }
            HostMessage::App(msg) => {
                let window = self.window;
                let mut fx = RuntimeFx { ctl, window };
                self.keyboard = false;
                self.app.message(
                    msg,
                    &mut app_cx(&mut fx, &mut self.asks, &mut self.layer, &mut self.modal),
                );
                self.settle(&mut fx);
                self.sync_text_input(&mut fx);
            }
        }
    }
}

#[cfg(test)]
mod tests;
