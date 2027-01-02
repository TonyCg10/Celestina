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
//! [`App::menu_picked`] when the window gets its `PopupClosed`. A floating
//! panel (`View::own_surface`) is a popup too, painted from the window's own
//! tree (`panels.rs`). The input method is on while a text field has the
//! focus, and the pointer is a text cursor over a text or password field.
//!
//! While the app shows a dialog ([`App::modal`]) the host keeps two layers:
//! the window's content and the dialog's, each a tree of its own (a
//! [`Layer`]). The keys and the pointer reach the dialog's alone, so its
//! focus cycles inside it and a click outside its card finds nothing; Escape
//! goes to [`App::modal_dismissed`]. The content is drawn through
//! [`Painter::blurred`] at the `modalBlurSigma` token, then the `scrim`,
//! then the dialog's card (liquid: no fill, its rim); the backdrop stays
//! outside the blur. The dialog has no subsurface: the blur under the card
//! is the app's own.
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
//!
//! The window may start hidden and be shown and hidden again
//! ([`AppCx::show_window`]), and the app may open layer surfaces beside it
//! ([`AppCx::open_layer`]), each a [`Layer`] of its own built from
//! [`App::layer_view`]. A handler cannot create or destroy a surface (only
//! the loop's messages hold the runtime), so the host queues what the app
//! asked and sends itself [`HostMessage::Surfaces`]; creating and destroying
//! go through [`Surfaces`], which the tests record too. Losing every surface
//! never ends the loop: only [`AppCx::quit`] does.
//!
//! A second window opened `Controls` (`windows.rs`) runs this same routing
//! over a pane of its own, swapped in while its input or frame is handled.
#![forbid(unsafe_code)]

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Instant,
};

use celestina_paint::{IconThemes, Painter, Rect, TextSystem, Theme};
use celestina_settings::{Appearance, Material};
use celestina_tokens::control;
use celestina_ui::{
    is_paste_chord, EditOp, EditorId, FieldId, Interaction, Key, NodeId, OutsideClick, SecretKey,
    Tree, UiEvent, View, ViewKind,
};
use celestina_wayland::{
    CursorShape, DragActions, FrameCx, GlassRect, InputEvent, KeyboardInteractivity,
    Layer as ShellLayer, LayerSpec as ShellLayerSpec, Margin, OutputEvent, OutputId, PanelFrame,
    Placement, PopupId, PopupShell, RuntimeCtl, RuntimeError, Sender as LoopSender, Shell,
    SurfaceCtl, SurfaceId, WindowSpec,
};

use crate::app::{
    shows, App, AppCx, Asks, Effects, HostMessage, ImageCx, LayerDrawn, LayerId, LayerOutput,
    LayerPlace, LayerSpec, Shortcut, SurfaceAsk, TickCx, ViewCx, WindowId, WindowInput,
    WindowOptions,
};
use crate::appearance::Reading;
use crate::drag::DragWatch;
use crate::error::AppError;
use crate::label_popup::{LabelLookCx, Labels};
use crate::menu::{self, glass_blur_region, MenuCore, MenuItem, MenuPopup, SharedPainter};
use crate::modal::{card_key, modal_root, opening_focus, Entrance, Exit, Fade};
use crate::motion::LitKeys;
use crate::notice::{NoticeClick, NoticeKey, NoticeLayer};
use crate::scroll::ScrollInput;
use crate::secret::discard;
use crate::{ControlSurface, SurfaceLook};
use celestina_app_contract::backdrop::Backdrop;
use celestina_app_contract::look::window_theme_of;

/// `XKB_KEY_c` and `XKB_KEY_C`: with Ctrl, copy.
const XKB_KEY_LOWER_C: u32 = 0x63;
const XKB_KEY_UPPER_C: u32 = 0x43;
/// `XKB_KEY_x` and `XKB_KEY_X`: with Ctrl, cut.
const XKB_KEY_LOWER_X: u32 = 0x78;
const XKB_KEY_UPPER_X: u32 = 0x58;
/// `XKB_KEY_v` and `XKB_KEY_V`: with Ctrl, paste.
const XKB_KEY_LOWER_V: u32 = 0x76;
const XKB_KEY_UPPER_V: u32 = 0x56;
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

/// The dark theme of an application window under the stored look.
fn themed(material: &Material, appearance: Appearance) -> Theme {
    window_theme_of(&celestina_settings::look::Look {
        appearance,
        material: material.clone(),
    })
}

/// The plates of `tree` as the compositor takes them.
fn glass_rects(plates: Vec<(Rect, f32)>) -> Vec<GlassRect> {
    plates
        .into_iter()
        .map(|(rect, radius)| GlassRect { rect, radius })
        .collect()
}

/// The window's effects from a worker's message, where the runtime's
/// control is at hand and the window is reached through it. A redraw
/// reaches the app's layers too.
struct RuntimeFx<'a, 'b> {
    ctl: &'a mut RuntimeCtl<'b>,
    window: Option<SurfaceId>,
    layers: Vec<SurfaceId>,
}

impl RuntimeFx<'_, '_> {
    fn window(&mut self) -> Option<SurfaceCtl<'_>> {
        self.window.and_then(|id| self.ctl.surface(id))
    }
}

/// What the host creates and destroys surfaces with: the runtime's control,
/// or a recorder in the tests.
pub(crate) trait Surfaces {
    /// Creates the window.
    fn create_window(&mut self, spec: WindowSpec) -> Result<SurfaceId, RuntimeError>;
    /// Creates a layer surface `margin` from its anchored edges.
    fn create_layer(
        &mut self,
        spec: ShellLayerSpec,
        margin: Margin,
    ) -> Result<SurfaceId, RuntimeError>;
    /// Destroys a surface and its popups (no `PopupClosed` follows).
    fn destroy(&mut self, id: SurfaceId);
    /// Asks the surface `id` for its next frame.
    fn redraw_surface(&mut self, id: SurfaceId);
    /// The connector of the output the window `id` is on; `None` by default.
    fn output_of(&mut self, _id: SurfaceId) -> Option<String> {
        None
    }
    /// Sets the title of the window `id`; nothing by default.
    fn set_surface_title(&mut self, _id: SurfaceId, _title: &str) {}
    /// Asks for fullscreen on or off for the window `id`; nothing by default.
    fn set_surface_fullscreen(&mut self, _id: SurfaceId, _on: bool) {}
    /// Asks the compositor to focus the window `id`; nothing by default.
    fn raise_surface(&mut self, _id: SurfaceId) {}
    /// Makes the window `id` a child of the foreign `handle`; nothing by
    /// default.
    fn set_surface_parent(&mut self, _id: SurfaceId, _handle: &str) {}
    /// The effects on "the window" (its popups) act on `id` from now on; the
    /// one they acted on before. Nothing by default.
    fn aim(&mut self, _id: Option<SurfaceId>) -> Option<SurfaceId> {
        None
    }
}

impl Surfaces for RuntimeFx<'_, '_> {
    fn create_window(&mut self, spec: WindowSpec) -> Result<SurfaceId, RuntimeError> {
        self.ctl.create_window(spec)
    }
    fn create_layer(
        &mut self,
        spec: ShellLayerSpec,
        margin: Margin,
    ) -> Result<SurfaceId, RuntimeError> {
        let id = self.ctl.create_layer_surface(spec)?;
        if let Some(mut layer) = self.ctl.surface(id) {
            layer.set_layer_margin(margin);
        }
        Ok(id)
    }
    fn destroy(&mut self, id: SurfaceId) {
        self.ctl.destroy_surface(id);
    }
    fn redraw_surface(&mut self, id: SurfaceId) {
        if let Some(mut surface) = self.ctl.surface(id) {
            surface.request_redraw();
        }
    }
    fn output_of(&mut self, id: SurfaceId) -> Option<String> {
        let surface = self.ctl.surface(id)?;
        Some(surface.output_name().to_owned()).filter(|name| !name.is_empty())
    }
    fn aim(&mut self, id: Option<SurfaceId>) -> Option<SurfaceId> {
        std::mem::replace(&mut self.window, id)
    }
    fn set_surface_title(&mut self, id: SurfaceId, title: &str) {
        if let Some(mut surface) = self.ctl.surface(id) {
            surface.set_title(title);
        }
    }
    fn set_surface_fullscreen(&mut self, id: SurfaceId, on: bool) {
        if let Some(mut surface) = self.ctl.surface(id) {
            surface.set_fullscreen(on);
        }
    }
    fn raise_surface(&mut self, id: SurfaceId) {
        if let Some(mut surface) = self.ctl.surface(id) {
            surface.request_activation();
        }
    }
    fn set_surface_parent(&mut self, id: SurfaceId, handle: &str) {
        let set = self
            .ctl
            .surface(id)
            .is_some_and(|mut s| s.set_parent_handle(handle));
        if !set {
            tracing::info!("second window: parent handle refused");
        }
    }
}

impl Effects for RuntimeFx<'_, '_> {
    fn redraw(&mut self) {
        for id in self
            .window
            .iter()
            .chain(&self.layers)
            .copied()
            .collect::<Vec<_>>()
        {
            self.redraw_surface(id);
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
    fn set_fullscreen(&mut self, on: bool) {
        if let Some(mut window) = self.window() {
            window.set_fullscreen(on);
        }
    }
    fn activate(&mut self) {
        if let Some(mut window) = self.window() {
            window.request_activation();
        }
    }
    fn request_launch_token(&mut self, app_id: &str) -> Option<u64> {
        Some(self.window()?.request_launch_token(app_id))
    }
    fn export_handle(&mut self) -> Option<String> {
        self.window()?.export_handle()
    }
    fn copy(&mut self, text: String) -> bool {
        self.window()
            .is_some_and(|mut window| window.set_clipboard_text(text))
    }
    fn copy_typed(&mut self, offers: Vec<(String, Vec<u8>)>) -> bool {
        self.window()
            .is_some_and(|mut window| window.set_clipboard_typed(offers))
    }
    fn paste_typed(&mut self, prefer: &[&str]) {
        if let Some(mut window) = self.window() {
            window.request_paste_typed(prefer);
        }
    }
    fn clipboard_types(&mut self) -> Vec<String> {
        self.window()
            .map(|window| window.clipboard_types().to_vec())
            .unwrap_or_default()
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
    fn open_passive_popup(
        &mut self,
        placement: Placement,
        size: (f32, f32),
        shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        self.window()
            .map(|mut window| window.open_passive_popup(placement, size, shell))
    }
    fn move_popup(&mut self, id: PopupId, placement: Placement, size: (f32, f32)) {
        if let Some(mut window) = self.window() {
            window.move_popup(id, placement, size);
        }
    }
    fn redraw_popup(&mut self, id: PopupId) {
        if let Some(mut window) = self.window() {
            window.redraw_popup(id);
        }
    }
}

/// The effects of one surface's input, watched for a redraw: the host
/// redraws its other surfaces when a handler run from this one asked for
/// one.
struct Watched<'a> {
    inner: &'a mut dyn Effects,
    redrawn: bool,
}

impl Effects for Watched<'_> {
    fn redraw(&mut self) {
        self.redrawn = true;
        self.inner.redraw();
    }
    fn quit(&mut self) {
        self.inner.quit();
    }
    fn set_title(&mut self, title: &str) {
        self.inner.set_title(title);
    }
    fn set_fullscreen(&mut self, on: bool) {
        self.inner.set_fullscreen(on);
    }
    fn activate(&mut self) {
        self.inner.activate();
    }
    fn request_launch_token(&mut self, app_id: &str) -> Option<u64> {
        self.inner.request_launch_token(app_id)
    }
    fn export_handle(&mut self) -> Option<String> {
        self.inner.export_handle()
    }
    fn copy(&mut self, text: String) -> bool {
        self.inner.copy(text)
    }
    fn copy_typed(&mut self, offers: Vec<(String, Vec<u8>)>) -> bool {
        self.inner.copy_typed(offers)
    }
    fn paste_typed(&mut self, prefer: &[&str]) {
        self.inner.paste_typed(prefer);
    }
    fn clipboard_types(&mut self) -> Vec<String> {
        self.inner.clipboard_types()
    }
    fn paste(&mut self) {
        self.inner.paste();
    }
    fn set_text_input(&mut self, enabled: bool) {
        self.inner.set_text_input(enabled);
    }
    fn set_text_input_rect(&mut self, rect: Rect) {
        self.inner.set_text_input_rect(rect);
    }
    fn set_cursor(&mut self, shape: CursorShape) {
        self.inner.set_cursor(shape);
    }
    fn open_popup(
        &mut self,
        placement: Placement,
        size: (f32, f32),
        shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        self.inner.open_popup(placement, size, shell)
    }
    fn close_popup(&mut self, id: PopupId) {
        self.inner.close_popup(id);
    }
    fn open_passive_popup(
        &mut self,
        placement: Placement,
        size: (f32, f32),
        shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        self.inner.open_passive_popup(placement, size, shell)
    }
    fn move_popup(&mut self, id: PopupId, placement: Placement, size: (f32, f32)) {
        self.inner.move_popup(id, placement, size);
    }
    fn open_panel(&mut self, rect: Rect) -> Option<PopupId> {
        self.inner.open_panel(rect)
    }
    fn move_panel(&mut self, id: PopupId, rect: Rect) {
        self.inner.move_panel(id, rect);
    }
    fn redraw_popup(&mut self, id: PopupId) {
        self.inner.redraw_popup(id);
    }
    fn start_drag(
        &mut self,
        serial: u32,
        mime: &str,
        payload: Vec<u8>,
        icon: Option<celestina_wayland::DragIcon>,
        actions: DragActions,
    ) {
        self.inner.start_drag(serial, mime, payload, icon, actions);
    }
}

/// A layer surface the app opened: what it asked for, its surface once
/// created, and its view's tree.
struct AppLayer {
    id: LayerId,
    spec: LayerSpec,
    /// The output it was put on; `None` when the compositor chose.
    output: Option<OutputId>,
    /// `None` when the compositor could not make it, or its output went.
    surface: Option<SurfaceId>,
    content: Layer,
}

/// A tree, the input that reaches it, the surface of its controls and the
/// view it was last built from: the window's content, or an open dialog.
struct Layer {
    tree: Tree,
    interaction: Interaction,
    /// What the controls of the view glide with between frames, and the
    /// input of its sliders and groups.
    surface: ControlSurface,
    /// The view last applied, which the tree was last laid out from: the
    /// focused node's kind is read from it, and a tick reads its layout.
    /// `None` before the first frame.
    view: Option<View>,
}

impl Layer {
    fn new(reduced_motion: bool, theme: &Theme) -> Layer {
        let mut tree = Tree::new(reduced_motion, theme);
        tree.swap_by_fading();
        Layer {
            tree,
            interaction: Interaction::new(),
            surface: ControlSurface::new(),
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
        self.surface.build_lit(
            &look.surface,
            look.activated,
            look.scale,
            lit,
            now,
            look.window,
            build,
        )
    }

    /// Applies `view` at `now`; whether it differs from the one before.
    fn apply(&mut self, view: View, now: Instant) -> bool {
        let changed = self.view.as_ref() != Some(&view);
        self.view = Some(view.clone());
        self.tree.apply(view, now);
        changed
    }

    /// Whether it moves on every frame; what moves slower is in
    /// [`Layer::wait`].
    fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now) || self.surface.wants_every_frame(now)
    }

    /// Whether a paced glide is in flight. It changes the view at every frame
    /// and brings the next one itself, soon enough for the tick to read the
    /// new layout, so that change asks for no frame of its own.
    fn paced(&self, now: Instant) -> bool {
        self.surface.paced_wait(now).is_some()
    }

    /// How long until what moves on its own, or a paced glide, wants another
    /// frame.
    fn wait(&self, now: Instant) -> Option<std::time::Duration> {
        self.tree
            .ambient_wait(now)
            .into_iter()
            .chain(self.surface.paced_wait(now))
            .min()
    }
}

/// What every view of a frame is built with, but the layer's own state:
/// a surface's look, whether the window holds the keyboard focus, and the
/// second window it is for.
struct Look<'a> {
    surface: SurfaceLook<'a>,
    activated: bool,
    window: Option<WindowId>,
    scale: f32,
}

impl Look<'_> {
    /// A frame at logical `size` in `theme`, under `appearance`, of the
    /// second `window` (`None`: the main one) `activated` or not.
    fn of(
        theme: &Theme,
        appearance: Appearance,
        activated: bool,
        size: (f32, f32),
        window: Option<WindowId>,
        scale: f32,
    ) -> Look<'_> {
        Look {
            window,
            scale,
            surface: SurfaceLook {
                theme,
                size,
                text_scale: appearance.text_scale.factor() as f32,
                reduced_motion: appearance.reduced_motion,
            },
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

/// The drop type of `WindowOptions::drop_mime` the window takes: only a
/// URI list (suite ADR 0012).
fn window_drop_mime(asked: Option<&'static str>) -> Option<&'static str> {
    let taken = asked.filter(|mime| *mime == crate::app::DROP_URI_LIST);
    if taken.is_none() && asked.is_some() {
        tracing::warn!(
            ?asked,
            "a window takes drops of text/uri-list only; drops refused"
        );
    }
    taken
}

/// One app window.
pub(crate) struct Host<A: App> {
    app: A,
    spec: WindowSpec,
    shortcuts: Vec<Shortcut>,
    /// The material as the file last said.
    material: Material,
    /// The compositor makes plates: a plate card paints no fill, only its edge.
    plates: bool,
    /// The theme at the appearance's text scale.
    theme: Theme,
    appearance: Appearance,
    activated: bool,
    /// The main surface is this layer surface, not a window ([`crate::run_on_layer`]).
    pub(crate) main_layer: Option<ShellLayerSpec>,
    /// The output asked for it.
    main_output: LayerOutput,
    /// The layer the keys and the pointer reach: the window's content, or
    /// the open dialog's while there is one.
    layer: Layer,
    /// The dialog open on the window, with the window's content beneath it.
    modal: Option<OpenModal>,
    /// The tree of the dialog that went, drawn while it fades out over the
    /// content that already takes the input.
    left_modal: Option<(Tree, Exit)>,
    /// A left click on the scrim around the open dialog's card.
    outside: OutsideClick,
    /// A focus the app asked for that the tree could not take yet, and a
    /// menu it asked to open.
    asks: Asks,
    /// The menu open on the window, if any.
    menu: Option<OpenMenu>,
    /// The notice showing, if any.
    notice: Option<NoticeLayer>,
    /// The label of the icon control under the pointer or the focus.
    labels: Labels,
    /// The popups of its floating panels.
    panels: panels::Panels,
    /// The pointer's scrolls, for the scroll areas' glides.
    scroll_input: ScrollInput,
    /// The input being handled is a key: a menu it opens starts with an item
    /// focused.
    keyboard: bool,
    area: area::AreaState,
    /// The logical size and scale of the last layout.
    geometry: Option<((f32, f32), f32)>,
    /// The scale of the frame being prepared, for `ViewCx::scale`.
    scale: f32,
    /// The theme was rescaled since the last layout.
    rescaled: bool,
    /// The input method was last turned on (it starts off).
    text_input: bool,
    window: Option<SurfaceId>,
    /// The fonts until the painter takes them.
    fonts: Option<TextSystem>,
    /// Made on the first frame; an open menu draws with it too.
    painter: SharedPainter,
    /// Where the painter looks theme icons up (`WindowOptions::icon_themes`).
    icon_themes: IconThemes,
    /// Where a failure that stops the loop is told to `run`.
    failure: Rc<Cell<Option<AppError>>>,
    /// The window is created only when the app shows it.
    start_hidden: bool,
    /// The window was shown once: failing to show it again is not fatal.
    shown: bool,
    /// The layer surfaces' namespace: the window's app id.
    namespace: &'static str,
    /// The layers the app opened, in the order it opened them.
    layers: Vec<AppLayer>,
    /// The outputs the runtime announced: connector name and refresh in mHz
    /// (0 unknown).
    outputs: Vec<(OutputId, String, i32)>,
    /// Each output's logical size.
    screens: HashMap<OutputId, (u32, u32)>,
    /// The loop's own channel, from the first message on.
    wake: Option<LoopSender<HostMessage<A::Message>>>,
    /// A handler run from one surface asked for a redraw: the others are
    /// redrawn with the next [`HostMessage::Surfaces`].
    redraw_all: bool,
    /// The press that may become a drag, and the drag in flight.
    drag: DragWatch,
    /// The one type of drop the window takes (`WindowOptions::drop_mime`).
    drop_mime: Option<&'static str>,
    /// The node a drag of that type is over, one the app accepts drops on.
    drop_hover: Option<Key>,
    /// The second windows the app opened, in the order it opened them.
    windows: Vec<windows::SecondWindow>,
    /// Wakes the loop for a video renderer; set when the loop starts.
    video_waker: Option<celestina_app_kit::video::Waker>,
    /// Video players dropped outside a frame.
    graveyard: celestina_app_kit::video::Graveyard,
    /// The file dialog of the window, when one is open.
    chooser: crate::portal::Chooser,
}

impl<A: App> Host<A> {
    pub(crate) fn new(
        app: A,
        options: &WindowOptions,
        appearance: Appearance,
        fonts: Option<TextSystem>,
        failure: Rc<Cell<Option<AppError>>>,
    ) -> Host<A> {
        let theme = themed(&Material::default(), appearance);
        Host {
            app,
            spec: options.window_spec(),
            shortcuts: options.shortcuts.clone(),
            layer: Layer::new(appearance.reduced_motion, &theme),
            modal: None,
            left_modal: None,
            outside: OutsideClick::default(),
            material: Material::default(),
            plates: false,
            theme,
            appearance,
            activated: false,
            main_layer: None,
            main_output: LayerOutput::Focused,
            asks: Asks::default(),
            menu: None,
            notice: None,
            labels: Labels::default(),
            panels: panels::Panels::default(),
            scroll_input: ScrollInput::default(),
            keyboard: false,
            area: area::AreaState::default(),
            geometry: None,
            scale: 1.0,
            rescaled: false,
            text_input: false,
            window: None,
            fonts,
            painter: Rc::new(RefCell::new(None)),
            icon_themes: options.icon_themes,
            failure,
            start_hidden: options.start_hidden,
            shown: false,
            namespace: options.app_id,
            layers: Vec::new(),
            outputs: Vec::new(),
            screens: HashMap::new(),
            wake: None,
            redraw_all: false,
            drag: DragWatch::default(),
            drop_mime: window_drop_mime(options.drop_mime),
            drop_hover: None,
            windows: Vec::new(),
            video_waker: None,
            graveyard: celestina_app_kit::video::Graveyard::default(),
            chooser: crate::portal::Chooser::default(),
        }
    }

    /// The loop started: the window is created unless it starts hidden.
    pub(crate) fn start(&mut self, ops: &mut (impl Surfaces + Effects), now: Instant) {
        if !self.start_hidden {
            self.asks.surfaces.insert(0, SurfaceAsk::ShowWindow);
        }
        self.apply_surfaces(ops, now);
    }

    /// The surfaces of the app's layers and second windows that exist.
    fn layer_surfaces(&self) -> Vec<SurfaceId> {
        self.layers
            .iter()
            .filter_map(|layer| layer.surface)
            .chain(self.windows.iter().filter_map(|window| window.surface))
            .collect()
    }

    /// Applies what the app asked of its surfaces, in order, and redraws
    /// every surface when [`Host::redraw_all`] says so.
    pub(crate) fn apply_surfaces(&mut self, ops: &mut (impl Surfaces + Effects), now: Instant) {
        for ask in std::mem::take(&mut self.asks.surfaces) {
            match ask {
                SurfaceAsk::ShowWindow => self.show_window(ops),
                SurfaceAsk::HideWindow => self.hide_window(ops, now),
                SurfaceAsk::MainOutput(output) => self.set_main_output(&output, ops, now),
                SurfaceAsk::OpenLayer(id, spec) => self.open_layer(id, spec, ShellLayer::Top, ops),
                SurfaceAsk::OpenOverlay(id, window, mut spec) => {
                    let surface = match window {
                        None => self.window,
                        Some(window) => self.second_window_surface(window),
                    };
                    if let Some(name) = surface.and_then(|surface| ops.output_of(surface)) {
                        spec.output = LayerOutput::Named(name);
                    }
                    self.open_layer(id, spec, ShellLayer::Overlay, ops);
                }
                SurfaceAsk::RedrawLayer(id) => {
                    let layer = self.layers.iter().find(|layer| layer.id == id);
                    if let Some(surface) = layer.and_then(|layer| layer.surface) {
                        ops.redraw_surface(surface);
                    }
                }
                SurfaceAsk::OpenWindow(id, spec) => self.open_second_window(id, spec, ops),
                SurfaceAsk::CloseWindow(id) => self.close_second_window(id, ops),
                SurfaceAsk::WindowTitle(id, title) => self.second_window_title(id, &title, ops),
                SurfaceAsk::WindowFullscreen(id, on) => {
                    if let Some(surface) = self.second_window_surface(id) {
                        ops.set_surface_fullscreen(surface, on);
                    }
                }
                SurfaceAsk::WindowCursor(id, shape) => {
                    if let Some(at) = self.window_at(id) {
                        self.in_window(at, |host| {
                            host.asks.area_cursor = Some(shape);
                            host.apply_area_cursor(ops);
                        });
                    }
                }
                SurfaceAsk::WindowRefocus(id, from, to) => {
                    if let Some(at) = self.window_at(id) {
                        self.in_window(at, |host| {
                            let tree = &host.layer.tree;
                            let focused = tree.highlight().focused.map(|id| tree.key_of(id));
                            if focused.is_none_or(|key| from.contains(&key)) {
                                host.asks.focus = Some(to);
                                host.settle(ops);
                            }
                        });
                    }
                }
                SurfaceAsk::RaiseWindow(id) => {
                    if let Some(surface) = self.second_window_surface(id) {
                        ops.raise_surface(surface);
                    }
                }
                SurfaceAsk::WindowParent(id, handle) => {
                    if let Some(surface) = self.second_window_surface(id) {
                        ops.set_surface_parent(surface, &handle);
                    }
                }
                SurfaceAsk::WindowMenu(id, anchor, items) => {
                    self.second_window_menu(id, anchor, items, ops);
                }
                SurfaceAsk::WindowNotice(id, notice, action) => {
                    self.second_window_notice(id, notice, action, ops);
                }
                SurfaceAsk::CloseLayer(id) => {
                    if let Some(at) = self.layers.iter().position(|layer| layer.id == id) {
                        if let Some(surface) = self.layers.remove(at).surface {
                            ops.destroy(surface);
                            self.surface_gone(surface, ops);
                        }
                    }
                }
            }
        }
        if std::mem::take(&mut self.redraw_all) {
            for id in self.window.into_iter().chain(self.layer_surfaces()) {
                ops.redraw_surface(id);
            }
        }
        // What the app asked for while these were applied (a drag that
        // ended with its surface) goes with the next pass.
        self.wake(false);
    }

    /// The app's surface `surface` is gone: a drag it started ends for the
    /// app without a drop (the runtime drops the drag with its origin).
    fn surface_gone(&mut self, surface: SurfaceId, fx: &mut dyn Effects) {
        if let Some(event) = self.drag.forget(surface) {
            self.asks.held = None;
            self.app.event(
                event,
                &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal),
            );
            self.asks.drag = None;
            fx.redraw();
        }
    }

    /// Creates the window when there is none. A window that cannot be made
    /// stops the loop when the app started with it, and is only logged when
    /// the app runs without it.
    fn show_window(&mut self, ops: &mut (impl Surfaces + Effects)) {
        if self.window.is_some() {
            return;
        }
        let created = match &self.main_layer {
            Some(layer) => {
                let mut layer = layer.clone();
                layer.output = self.output_id(&self.main_output);
                ops.create_layer(layer, Margin::default())
            }
            None => ops.create_window(self.spec.clone()),
        };
        match created {
            Ok(id) => {
                self.window = Some(id);
                self.shown = true;
                // No configure reports a layer's activation.
                self.activated = self.main_layer.is_some();
            }
            Err(error) if self.start_hidden || self.shown => {
                tracing::warn!(%error, "cannot create the window");
            }
            Err(error) => {
                self.fail(AppError::Runtime(error));
                ops.quit();
            }
        }
    }

    /// Destroys the window with its menu and label; the app's state, the
    /// window's tree and an open dialog stay for when it shows again.
    fn hide_window(&mut self, ops: &mut (impl Surfaces + Effects), now: Instant) {
        let Some(id) = self.window else {
            return;
        };
        self.labels.hide(now, ops);
        self.dismiss_menu(true, ops);
        self.menu = None;
        self.panels.clear();
        ops.destroy(id);
        self.window = None;
        self.surface_gone(id, ops);
        self.activated = false;
        self.text_input = false;
        self.geometry = None;
    }

    /// The output `asked` names; `None` leaves it to the compositor.
    fn output_id(&self, asked: &LayerOutput) -> Option<OutputId> {
        let LayerOutput::Named(name) = asked else {
            return None;
        };
        let found = self
            .outputs
            .iter()
            .find(|(_, known, _)| known == name)
            .map(|(output, ..)| *output);
        if found.is_none() {
            tracing::warn!(%name, "layer: no such output; the compositor chooses");
        }
        found
    }

    fn set_main_output(
        &mut self,
        output: &LayerOutput,
        ops: &mut (impl Surfaces + Effects),
        now: Instant,
    ) {
        let moved = self.main_layer.is_some()
            && self.window.is_some()
            && self.output_id(&self.main_output) != self.output_id(output);
        self.main_output = output.clone();
        if moved {
            self.hide_window(ops, now);
            self.show_window(ops);
        }
    }

    /// Creates the layer `id` on the output `spec` names (the compositor's
    /// choice for an output it does not know), on the layer `level`, with no
    /// keyboard and no exclusive zone.
    fn open_layer(
        &mut self,
        id: LayerId,
        spec: LayerSpec,
        level: ShellLayer,
        ops: &mut (impl Surfaces + Effects),
    ) {
        let output = self.output_id(&spec.output);
        let shell = ShellLayerSpec {
            output,
            namespace: self.namespace,
            layer: level,
            anchor: spec.anchors,
            size: spec.size,
            exclusive_zone: 0,
            keyboard: KeyboardInteractivity::None,
        };
        let surface = match ops.create_layer(shell, spec.margins) {
            Ok(surface) => Some(surface),
            Err(error) => {
                tracing::warn!(%error, "cannot create a layer");
                None
            }
        };
        let content = Layer::new(self.appearance.reduced_motion, &self.theme);
        self.layers.push(AppLayer {
            id,
            spec,
            output,
            surface,
            content,
        });
        if surface.is_none() {
            let tree = &mut self.layer.tree;
            self.app
                .layer_gone(id, &mut AppCx::new(ops, &mut self.asks, tree, None));
        }
    }

    /// Hands what a handler run from one surface left over to the loop: the
    /// surfaces it asked for, and a redraw of the other surfaces.
    fn wake(&mut self, redrawn: bool) {
        let others = self.window.is_some() as usize + self.layers.len() + self.windows.len() > 1;
        self.redraw_all |= redrawn && others;
        if self.redraw_all || !self.asks.surfaces.is_empty() {
            if let Some(wake) = &self.wake {
                // A loop that is gone has nothing to apply.
                let _ = wake.send(HostMessage::Surfaces);
            }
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
        let (activated, window) = (self.activated, self.asks.window);
        let look = Look::of(
            &self.theme,
            self.appearance,
            activated,
            size,
            window,
            self.scale,
        );
        let app = &self.app;
        let content = match &mut self.modal {
            Some(open) => &mut open.beneath,
            None => &mut self.layer,
        };
        let mut changed = content
            .build(&look, now, |cx| match window {
                Some(id) => app.window_view(id, cx),
                None => Some(app.view(cx)),
            })
            .is_some_and(|view| content.apply(view, now));
        // Asked over the dialog's own layer once it is open; before that,
        // with no highlight and gliding values that are nobody's.
        let dialog = match &self.modal {
            Some(_) => self.layer.build(&look, now, |cx| app.modal(cx)),
            None => ControlSurface::new().build_lit(
                &look.surface,
                look.activated,
                look.scale,
                LitKeys::default(),
                now,
                window,
                |cx| app.modal(cx),
            ),
        };
        match (dialog, self.modal.is_some()) {
            (Some(_), false) => {
                self.labels.hide(now, fx);
                self.open_modal(now, fx);
                // Again over the new layer, so its glides, poses and groups
                // are the layer's own.
                let (activated, window) = (self.activated, self.asks.window);
                let look = Look::of(
                    &self.theme,
                    self.appearance,
                    activated,
                    size,
                    window,
                    self.scale,
                );
                let app = &self.app;
                if let Some(dialog) = self.layer.build(&look, now, |cx| app.modal(cx)) {
                    let first = opening_focus(&dialog, app.modal_focus());
                    self.layer
                        .apply(modal_root(dialog, size, look.surface.theme), now);
                    if let Some(key) = first {
                        self.layer.interaction.focus_key(&mut self.layer.tree, key);
                    }
                }
                changed = true;
            }
            (Some(dialog), true) => {
                changed |= self
                    .layer
                    .apply(modal_root(dialog, size, look.surface.theme), now);
            }
            (None, true) => {
                self.close_modal(now, fx);
                changed = true;
            }
            (None, false) => {}
        }
        if let Some(key) = self.asks.focus {
            if self.layer.interaction.focus_key(&mut self.layer.tree, key) {
                self.asks.focus = None;
            }
        }
        self.sync_area_focus(fx);
        let tree = &mut self.layer.tree;
        self.asks
            .seeds
            .retain(|(id, text, selected)| match tree.field_mut(*id) {
                Some(field) => {
                    field.set_text(text);
                    if let Some((from, to)) = *selected {
                        field.select_range(from, to);
                    }
                    false
                }
                None => true,
            });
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
            let action = self.asks.notice_action.take();
            self.notice_leave(now);
            self.notice =
                Some(NoticeLayer::new(notice, now, reduced, &self.theme).with_action(action));
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|layer| layer.gone(now, &self.theme, reduced))
        {
            self.notice = None;
        }
        let area = self.app.notice_area(size);
        if let Some(layer) = &mut self.notice {
            layer.apply(size, &self.theme, area, now);
        }
    }

    /// Takes the keyboard focus off the notice's action button, if it has
    /// it, and gives the window's content the focus it had before.
    fn notice_leave(&mut self, now: Instant) {
        let Some(layer) = &mut self.notice else {
            return;
        };
        if !layer.focused() {
            return;
        }
        if let Some(key) = layer.blur(now) {
            self.layer.interaction.focus_key(&mut self.layer.tree, key);
        }
    }

    /// The notice's action fired: the notice goes, the content gets its focus
    /// back, and the app hears of it once.
    fn notice_fired(&mut self, id: u32, now: Instant, fx: &mut dyn Effects) {
        self.notice_leave(now);
        self.notice = None;
        let before = self.layer.tree.highlight();
        self.deliver(vec![UiEvent::NoticeAction(id)], before, fx);
    }

    /// A key for the notice's action button. Tab from the window's content
    /// goes to it once, while no dialog is open; with the focus on it the
    /// button spends every key. Whether the notice took the key.
    fn notice_key(&mut self, ev: &InputEvent, now: Instant, fx: &mut dyn Effects) -> bool {
        let Some(layer) = self
            .notice
            .as_mut()
            .filter(|layer| layer.action().is_some())
        else {
            return false;
        };
        // A dialog or the keyboard leaving the window takes the focus off the
        // button: the dialog keeps its own, and the window gets its own back.
        if self.modal.is_some() || matches!(ev, InputEvent::FocusLost) {
            if layer.focused() {
                layer.blur(now);
            }
            return false;
        }
        match layer.key(ev) {
            NoticeKey::Fired(id) => self.notice_fired(id, now, fx),
            NoticeKey::Left => {
                self.notice_leave(now);
                fx.redraw();
            }
            NoticeKey::Taken => {}
            NoticeKey::Passed => {
                let tab = matches!(
                    ev,
                    InputEvent::Key {
                        keysym: XKB_KEY_TAB | XKB_KEY_ISO_LEFT_TAB,
                        pressed: true,
                        ..
                    }
                );
                if !tab {
                    return false;
                }
                let tree = &self.layer.tree;
                let from = tree.highlight().focused.map(|id| tree.key_of(id));
                if !layer.focus(from, now) {
                    return false;
                }
                self.layer
                    .interaction
                    .key(&mut self.layer.tree, &InputEvent::FocusLost);
                fx.redraw();
            }
        }
        true
    }

    /// Closes the menu open on the window with no choice; its end still
    /// returns the focus to its anchor. It leaves fading (the popup closes
    /// itself) unless `at_once`. A menu already leaving keeps what it chose.
    fn dismiss_menu(&mut self, at_once: bool, fx: &mut dyn Effects) {
        if let Some(menu) = &self.menu {
            let fades = menu.core.try_borrow_mut().is_ok_and(|mut core| {
                if core.exit_at(Instant::now()).is_none() {
                    core.cancel();
                }
                !at_once && core.leave(Instant::now())
            });
            if fades {
                fx.redraw_popup(menu.id);
            } else {
                fx.close_popup(menu.id);
            }
        }
    }

    /// The dialog appeared: its empty layer takes the keys and the pointer,
    /// the window's content goes beneath it with no focus and no hover (its
    /// ring and its hover plate are not drawn under the blur), and a menu
    /// open on the window closes with no choice; its anchor gets the focus
    /// once the dialog closes.
    fn open_modal(&mut self, now: Instant, fx: &mut dyn Effects) {
        self.dismiss_menu(false, fx);
        self.left_modal = None;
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
        let leave = InputEvent::PointerLeave;
        beneath.interaction.pointer(&mut beneath.tree, &leave, now);
        // A drag on the content ends: the dialog takes the pointer.
        beneath.surface.pointer(&leave, &beneath.tree, Vec::new());
        self.modal = Some(OpenModal {
            beneath,
            opener,
            entrance: Entrance::new(now, &self.theme.motion),
        });
    }

    /// The dialog went: the window's content takes the keys and the pointer
    /// again at once, while the dialog fades out over it, and the node that
    /// had the focus as the dialog opened gets it back when the content
    /// still shows it.
    fn close_modal(&mut self, now: Instant, fx: &mut dyn Effects) {
        let Some(open) = self.modal.take() else {
            return;
        };
        // A menu anchored on the dialog goes with it.
        self.dismiss_menu(false, fx);
        let reduced = self.appearance.reduced_motion;
        let dialog = std::mem::replace(&mut self.layer, open.beneath);
        self.left_modal = Exit::new(
            now,
            open.entrance.at(now, reduced),
            reduced,
            &self.theme.motion,
        )
        .map(|exit| (dialog.tree, exit));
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
        self.scale = scale;
        let again = self.tick(now);
        let changed = self.rebuild(size, now, fx);
        if let Some(open) = &mut self.modal {
            lay_out(&mut open.beneath.tree);
        }
        lay_out(&mut self.layer.tree);
        // A scroll or a new layout may have moved another node under a
        // still pointer.
        let before = self.layer.tree.highlight();
        let hovered = self.layer.interaction.rehover(&mut self.layer.tree, now);
        if !hovered.is_empty() {
            self.deliver(hovered, before, fx);
        }
        if let Some(layer) = &mut self.notice {
            lay_out(&mut layer.tree);
        }
        let moved = self.geometry.replace((size, scale)) != Some((size, scale));
        let rescaled = std::mem::take(&mut self.rescaled);
        let unread = changed && !self.content_layers().any(|layer| layer.paced(now));
        again || unread || moved || rescaled
    }

    /// The window's content and, under an open dialog, both.
    fn content_layers(&self) -> impl Iterator<Item = &Layer> {
        let beneath = self.modal.as_ref().map(|open| &open.beneath);
        std::iter::once(&self.layer).chain(beneath)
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
        let again = self.prepare(size, 1.0, now, fx, |tree| {
            tree.layout_measured(size, &mut measure);
        });
        self.sync_panels(now, fx);
        self.update_label(now, fx, &mut measure);
        again
    }

    /// The label popup, for the tests.
    #[cfg(test)]
    pub(crate) fn labels(&self) -> &Labels {
        &self.labels
    }

    /// The labelled control the pointer is over, in the layer the pointer
    /// reaches.
    fn hovered_label(&self) -> Option<Key> {
        let tree = &self.layer.tree;
        let key = tree.key_of(tree.highlight().hovered?);
        tree.label_of(key).map(|_| key)
    }

    /// The labelled control that has the keyboard focus.
    fn focused_label(&self) -> Option<Key> {
        let tree = &self.layer.tree;
        let key = tree.key_of(tree.highlight().focused?);
        tree.label_of(key).map(|_| key)
    }

    /// Brings the label in line with the pointer, the focus and the clock at
    /// `now`, over the last layout; `measure` sizes its text. No label shows
    /// while a menu is open.
    fn update_label(
        &mut self,
        now: Instant,
        fx: &mut dyn Effects,
        measure: impl FnMut(&str, &celestina_paint::TextStyle, Option<f32>) -> (f32, f32),
    ) {
        if self.menu.is_some() {
            self.labels.hide(now, fx);
            return;
        }
        let layer = &self.layer;
        let control = |key: Key| {
            let shown = layer.view.as_ref().is_some_and(|view| shows(view, key));
            let node = layer.tree.node_by_key(key).filter(|_| shown)?;
            let label = layer.tree.label_of(key)?;
            Some((
                label.as_str().to_owned(),
                layer.tree.rect(node),
                label.is_beside(),
            ))
        };
        let cx = LabelLookCx {
            theme: &self.theme,
            reduced_motion: self.appearance.reduced_motion,
            painter: &self.painter,
        };
        self.labels.update(now, &cx, fx, control, measure);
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
                    || open.entrance.moving(now, self.appearance.reduced_motion)
            })
            || self
                .left_modal
                .as_ref()
                .is_some_and(|(_, exit)| exit.at(now).is_some())
    }

    /// The tree the keys reach, as last laid out: the window's, or the open
    /// dialog's.
    #[cfg(test)]
    pub(crate) fn tree(&self) -> &Tree {
        &self.layer.tree
    }

    #[cfg(test)]
    pub(crate) fn tree_mut(&mut self) -> &mut Tree {
        &mut self.layer.tree
    }

    /// The window's tree under an open dialog.
    #[cfg(test)]
    pub(crate) fn beneath(&self) -> Option<&Tree> {
        self.modal.as_ref().map(|open| &open.beneath.tree)
    }

    /// Where the open dialog's entrance, or the exit of the one that went,
    /// is at `now`.
    #[cfg(test)]
    pub(crate) fn modal_fade(&self, now: Instant) -> Option<Fade> {
        let left = self.left_modal.as_ref().and_then(|(_, exit)| exit.at(now));
        self.modal
            .as_ref()
            .map(|open| open.entrance.at(now, self.appearance.reduced_motion))
            .or(left)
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
            .as_mut()
            .map_or(&mut self.layer, |open| &mut open.beneath);
        let mut cx = TickCx::new(
            now,
            self.appearance.reduced_motion,
            &mut content.tree,
            content.view.as_ref(),
        )
        .with_scroll(self.scroll_input.gesture())
        .in_window(self.asks.window)
        .with_scale(self.scale);
        self.app.tick(&mut cx);
        let again = cx.wants_redraw();
        let closed = cx.take_closed();
        if !closed.is_empty() {
            self.asks
                .surfaces
                .extend(closed.into_iter().map(SurfaceAsk::CloseLayer));
            self.wake(false);
        }
        again
    }

    /// One input event of the layer on `surface`: the pointer reaches its
    /// tree and its nodes' events reach [`App::event`]. A layer takes no
    /// keys; a menu asked for from it does not open (a menu hangs from the
    /// window), and a focus asked for waits for the window.
    pub(crate) fn handle_layer_input(
        &mut self,
        surface: SurfaceId,
        ev: InputEvent,
        fx: &mut dyn Effects,
        now: Instant,
    ) {
        let Some(at) = self.layer_at(surface) else {
            return;
        };
        if self.scroll_input.record(&ev, now) {
            fx.redraw();
        }
        let ev = crate::scroll::in_steps(ev, now, &mut self.scroll_input);
        if ev == InputEvent::LayerClosed {
            // The runtime destroys the surface right after this.
            self.layers[at].surface = None;
            self.surface_gone(surface, fx);
            let (id, tree) = (self.layers[at].id, &mut self.layer.tree);
            self.app
                .layer_gone(id, &mut AppCx::new(fx, &mut self.asks, tree, None));
            return;
        }
        if let InputEvent::DragEnded { dropped, action } = ev {
            if let Some(event) = self.drag.ended(surface, dropped) {
                let tree = &mut self.layers[at].content.tree;
                let cx = &mut AppCx::new(fx, &mut self.asks, tree, None);
                self.app.drag_finished(action, cx);
                self.app.event(event, cx);
                self.asks.drag = None;
                fx.redraw();
            }
            return;
        }
        if !matches!(
            ev,
            InputEvent::PointerMotion { .. }
                | InputEvent::PointerPress { .. }
                | InputEvent::PointerRelease { .. }
                | InputEvent::PointerLeave
                | InputEvent::Axis { .. }
        ) {
            return;
        }
        let content = &mut self.layers[at].content;
        let before = content.tree.highlight();
        let events = content.interaction.pointer(&mut content.tree, &ev, now);
        let mut events = content.surface.pointer(&ev, &content.tree, events);
        let pressed = content
            .tree
            .highlight()
            .pressed
            .map(|id| content.tree.key_of(id));
        events.extend(self.drag.pointer(surface, &ev, pressed));
        self.asks.held = self.drag.held();
        let changed = !events.is_empty() || content.tree.highlight() != before;
        for event in events {
            let tree = &mut self.layers[at].content.tree;
            self.app
                .event(event, &mut AppCx::new(fx, &mut self.asks, tree, None));
        }
        self.start_asked_drag(surface, fx);
        if self.asks.menu.take().is_some() {
            tracing::warn!("menu: asked for from a layer; not opened");
        }
        // The notice shows on the window.
        self.redraw_all |= self.asks.notice.is_some();
        if changed {
            fx.redraw();
        }
        if matches!(ev, InputEvent::PointerMotion { .. }) {
            let content = &self.layers[at].content;
            let shape = content.interaction.cursor(&content.tree);
            fx.set_cursor(shape.unwrap_or(CursorShape::Default));
        }
    }

    /// Starts the drag the app asked for from `surface`, when its press is
    /// still held there.
    fn start_asked_drag(&mut self, surface: SurfaceId, fx: &mut dyn Effects) {
        let Some((ask, actions)) = self.asks.drag.take() else {
            return;
        };
        match self.drag.start(surface, &ask) {
            Some(serial) => fx.start_drag(serial, ask.mime, ask.bytes, ask.icon, actions),
            None => tracing::debug!(key = ?ask.key, "drag: the press is gone; not started"),
        }
    }

    /// Where the layer on `surface` is in [`Host::layers`].
    fn layer_at(&self, surface: SurfaceId) -> Option<usize> {
        self.layers
            .iter()
            .position(|layer| layer.surface == Some(surface))
    }

    /// Builds the view of the layer at `at` for a frame of `size` at `now`,
    /// applies it and lays it out with `lay_out`; whether the view differs
    /// from the one before.
    fn prepare_layer(
        &mut self,
        at: usize,
        size: (f32, f32),
        now: Instant,
        lay_out: impl FnOnce(&mut Tree),
    ) -> bool {
        let look = Look::of(&self.theme, self.appearance, false, size, None, self.scale);
        let app = &self.app;
        let layer = &mut self.layers[at];
        let id = layer.id;
        let view = layer
            .content
            .build(&look, now, |cx| app.layer_view(id, cx))
            .unwrap_or_else(|| celestina_ui::view::col(Key::named("celestina-app-no-layer-view")));
        let changed = layer.content.apply(view, now);
        lay_out(&mut layer.content.tree);
        if let Some(fault) = layer.content.tree.take_fault() {
            tracing::warn!(%fault, "layer: layout fault");
        }
        changed
    }

    /// [`Host::prepare_layer`] of the layer on `surface` at scale 1 with
    /// `measure` instead of the painter's text system; `false` for a surface
    /// that is no layer.
    #[cfg(test)]
    pub(crate) fn lay_out_layer_measured(
        &mut self,
        surface: SurfaceId,
        size: (f32, f32),
        now: Instant,
        mut measure: impl FnMut(&str, &celestina_paint::TextStyle, Option<f32>) -> (f32, f32),
    ) -> bool {
        let Some(at) = self.layer_at(surface) else {
            return false;
        };
        self.prepare_layer(at, size, now, |tree| {
            tree.layout_measured(size, &mut measure);
        })
    }

    /// The tree of the layer on `surface`.
    #[cfg(test)]
    pub(crate) fn layer_tree(&self, surface: SurfaceId) -> Option<&Tree> {
        self.layer_at(surface)
            .map(|at| &self.layers[at].content.tree)
    }

    /// The window's surface, while it is shown.
    #[cfg(test)]
    pub(crate) fn window(&self) -> Option<SurfaceId> {
        self.window
    }

    /// The surfaces of the app's layers.
    #[cfg(test)]
    pub(crate) fn layers(&self) -> Vec<SurfaceId> {
        self.layer_surfaces()
    }

    /// One input event of the window.
    pub(crate) fn handle_input(&mut self, ev: InputEvent, fx: &mut dyn Effects, now: Instant) {
        self.input_event(ev, fx, now);
        self.sync_text_input(fx);
        self.sync_area_focus(fx);
    }

    fn input_event(&mut self, ev: InputEvent, fx: &mut dyn Effects, now: Instant) {
        // A raw area sees the wheel as the compositor sent it, before the
        // scroll steps.
        if self.area_pointer(&ev, now, fx) {
            return;
        }
        if self.scroll_input.record(&ev, now) {
            fx.redraw();
        }
        let ev = crate::scroll::in_steps(ev, now, &mut self.scroll_input);
        self.keyboard = matches!(ev, InputEvent::Key { .. } | InputEvent::KeyRepeat { .. });
        match ev {
            InputEvent::FocusLost => self.area_window_focus(false, fx),
            InputEvent::FocusEnter { .. } => self.area_window_focus(true, fx),
            _ => {}
        }
        // A layer as the main surface gets no window configure: its keyboard
        // coming and going is what tells the app it lost or regained it.
        let keyboard = match ev {
            InputEvent::FocusLost => Some(false),
            InputEvent::FocusEnter { .. } => Some(true),
            _ => None,
        };
        if let Some(on) = keyboard.filter(|_| self.main_layer.is_some()) {
            self.app.window_activated(
                None,
                on,
                &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal),
            );
            fx.redraw();
        }
        match ev {
            InputEvent::CloseRequested => {
                // The menu goes with no choice, whatever it had chosen; its
                // end still returns the focus to its anchor.
                self.dismiss_menu(true, fx);
                self.app.close_requested(&mut app_cx(
                    fx,
                    &mut self.asks,
                    &mut self.layer,
                    &mut self.modal,
                ));
                self.settle(fx);
            }
            InputEvent::PopupClosed { id, .. } => {
                if self.panels.closed(id) {
                    fx.redraw();
                } else if !self.labels.closed(id) {
                    self.menu_closed(id, fx);
                }
            }
            // `tiled` is not read: niri keeps reporting it for a window
            // toggled to floating.
            InputEvent::WindowState(state) => {
                self.app
                    .window_expanded(self.asks.window, state.maximized || state.fullscreen);
                self.app
                    .window_fullscreen(self.asks.window, state.fullscreen);
                if state.activated != self.activated {
                    self.activated = state.activated;
                    if !state.activated {
                        self.labels.hide(now, fx);
                    }
                    self.app.window_activated(
                        self.asks.window,
                        state.activated,
                        &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal),
                    );
                    fx.redraw();
                }
            }
            // The popup's grab closes a menu only for a press in another
            // client's surface: a press anywhere in this window closes it
            // with no choice and reaches nothing under it.
            InputEvent::PointerPress { .. } if self.menu.is_some() => self.dismiss_menu(false, fx),
            InputEvent::PointerPress { button, .. } if nav_button(button).is_some() => {
                if self.modal.is_none() {
                    let forward = nav_button(button) == Some(true);
                    self.app.navigate(
                        forward,
                        &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal),
                    );
                    self.settle(fx);
                }
            }
            // Recorded above for the scroll areas' coast; nothing to hit.
            InputEvent::AxisStop { .. } => {}
            InputEvent::PointerMotion { .. }
            | InputEvent::PointerPress { .. }
            | InputEvent::PointerRelease { .. }
            | InputEvent::PointerLeave
            | InputEvent::Axis { .. } => {
                // The notice's action button takes the pointer over it before
                // the content does.
                if let Some(layer) = &mut self.notice {
                    let pointed = layer.pointer(&ev, now);
                    // A press elsewhere takes the focus off the button: the
                    // content takes what was pressed.
                    if matches!(ev, InputEvent::PointerPress { .. })
                        && !pointed.over
                        && layer.focused()
                    {
                        layer.blur(now);
                    }
                    if let Some(id) = pointed.fired {
                        self.notice_fired(id, now, fx);
                        return;
                    }
                    if pointed.changed {
                        fx.redraw();
                    }
                    if pointed.over {
                        return;
                    }
                    if self.app.notice_closes_on_click() {
                        match layer.clicked(&ev) {
                            NoticeClick::Not => {}
                            NoticeClick::Held => return,
                            NoticeClick::Closes => {
                                self.notice_leave(now);
                                self.notice = None;
                                fx.redraw();
                                return;
                            }
                        }
                    }
                }
                if let InputEvent::PointerPress { x, y, .. } = ev {
                    self.press_outside((x, y), now, fx);
                }
                let before = self.layer.tree.highlight();
                let events = self
                    .layer
                    .interaction
                    .pointer(&mut self.layer.tree, &ev, now);
                let mut events = self.layer.surface.pointer(&ev, &self.layer.tree, events);
                if let Some(window) = self.input_surface() {
                    let tree = &self.layer.tree;
                    let pressed = tree.highlight().pressed.map(|id| tree.key_of(id));
                    events.extend(self.drag.pointer(window, &ev, pressed));
                    self.asks.held = self.drag.held();
                }
                self.focus_clicked_secret(&events);
                let card = self.card_rect();
                if self.outside.event(&ev, card) {
                    events.push(UiEvent::Escape);
                }
                self.deliver(events, before, fx);
                let shape = self.cursor();
                fx.set_cursor(shape);
                self.pointer_label(&ev, now, fx);
            }
            InputEvent::Key { .. }
            | InputEvent::KeyRepeat { .. }
            | InputEvent::FocusLost
            | InputEvent::Preedit { .. }
            | InputEvent::CommitText(_)
            | InputEvent::Paste(_) => {
                let focused = self.focused_label();
                let pressed = matches!(
                    ev,
                    InputEvent::Key { pressed: true, .. } | InputEvent::KeyRepeat { .. }
                );
                // A release or a modifier alone (Shift before a Tab) keeps the label.
                let released = matches!(ev, InputEvent::Key { pressed: false, .. })
                    || matches!(ev, InputEvent::Key { keysym, .. } if is_modifier(keysym));
                if let InputEvent::Key {
                    keysym, modifiers, ..
                } = ev
                {
                    self.asks.key = pressed.then_some((keysym, modifiers));
                }
                self.key(ev, now, fx);
                self.asks.key = None;
                self.key_label(focused, pressed, released, now, fx);
            }
            InputEvent::DragEnded { dropped, action } => {
                let ended = self
                    .input_surface()
                    .and_then(|window| self.drag.ended(window, dropped));
                if ended.is_some() {
                    let cx = &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal);
                    self.app.drag_finished(action, cx);
                }
                let before = self.layer.tree.highlight();
                self.deliver(ended.into_iter().collect(), before, fx);
            }
            InputEvent::DropMotion { x, y, action } => {
                let key = self.drop_key_at(x, y, now);
                // Shift may have changed the action, or the app follows the
                // pointer inside the node: it hears again.
                if key.is_some_and(|key| self.app.drop_moves() || self.app.drop_follows(key)) {
                    self.drop_hover = None;
                }
                self.asks.drop = Some(((x, y), action));
                self.drop_hovers(key, fx);
                self.asks.drop = None;
            }
            InputEvent::DropLeave => self.drop_hovers(None, fx),
            InputEvent::Dropped {
                x,
                y,
                bytes,
                action,
            } => {
                self.drop_hovers(None, fx);
                let Some(key) = self.drop_key_at(x, y, now) else {
                    tracing::info!("a drop on no node that takes it; ignored");
                    return;
                };
                let before = self.layer.tree.highlight();
                self.asks.drop = Some(((x, y), Some(action)));
                self.deliver(vec![UiEvent::Dropped { key, bytes }], before, fx);
                self.asks.drop = None;
            }
            InputEvent::PasteTyped { mime, bytes } => {
                let cx = &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal);
                self.app.pasted_typed(&mime, bytes, cx);
                self.settle(fx);
            }
            InputEvent::LaunchToken { id, token } => {
                let cx = &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal);
                self.app.launch_token(id, token, cx);
                self.settle(fx);
            }
            InputEvent::Modifiers(mods) => self.asks.mods = mods,
            InputEvent::FocusEnter { .. } | InputEvent::LayerClosed => {}
        }
    }

    /// Tells the app of every node it named dismissable that a press at
    /// `at` landed outside (no dialog open: the dialog's scrim owns that).
    fn press_outside(&mut self, at: (f32, f32), now: Instant, fx: &mut dyn Effects) {
        if self.modal.is_some() {
            return;
        }
        let tree = &self.layer.tree;
        let under = tree.keys_at(at.0, at.1, now);
        let outside: Vec<Key> = self
            .app
            .dismissable()
            .into_iter()
            .filter(|&key| {
                tree.node_by_key(key)
                    .is_some_and(|id| !tree.rect(id).contains(at.0, at.1))
            })
            .collect();
        for key in outside {
            self.app.pressed_outside(
                key,
                &under,
                &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal),
            );
        }
    }

    /// The open dialog's card, if a dialog is open.
    fn card_rect(&self) -> Option<Rect> {
        self.modal.as_ref()?;
        let tree = &self.layer.tree;
        tree.node_by_key(card_key()).map(|id| tree.rect(id))
    }

    /// The video step of a frame of the main window (`window` `None`) or a
    /// second window: what was buried is freed, then the app's players
    /// render. Nothing before the loop has started.
    fn video_step(
        &mut self,
        painter: &mut Painter,
        cx: &FrameCx<'_>,
        window: Option<crate::WindowId>,
        layer: Option<(LayerId, LayerDrawn)>,
    ) -> Option<LayerPlace> {
        self.graveyard.empty(painter);
        // A second window's player wakes that window only; the main
        // window's one, every surface.
        let waker = window.and_then(|id| {
            let wake = self.wake.clone()?;
            Some(celestina_app_kit::video::Waker::new(move || {
                // A loop that is gone has nothing to redraw.
                let _ = wake.send(HostMessage::RedrawWindow(id));
            }))
        });
        let waker = waker.as_ref().or(self.video_waker.as_ref())?;
        let mut video = celestina_app_kit::video::VideoCx::new(
            painter,
            cx.gl,
            cx.buffer,
            window,
            waker,
            &self.graveyard,
        );
        if let Some((id, drawn)) = layer {
            return self.app.layer_frame(id, drawn, &mut video);
        }
        self.app.video(&mut video);
        None
    }

    /// The topmost node under (`x`, `y`) the app accepts drops on.
    fn drop_key_at(&self, x: f32, y: f32, now: Instant) -> Option<Key> {
        self.layer
            .tree
            .keys_at(x, y, now)
            .into_iter()
            .find(|key| self.app.accepts_drop(*key))
    }

    /// A drag is over `key` now (or over no target): the app hears of a
    /// change only.
    fn drop_hovers(&mut self, key: Option<Key>, fx: &mut dyn Effects) {
        if self.drop_hover == key {
            return;
        }
        self.drop_hover = key;
        let before = self.layer.tree.highlight();
        self.deliver(vec![UiEvent::DropHover { key }], before, fx);
    }

    /// The label after a pointer event: a press or a scroll hides it, a
    /// move or a leave follows the labelled control under the pointer.
    fn pointer_label(&mut self, ev: &InputEvent, now: Instant, fx: &mut dyn Effects) {
        match ev {
            InputEvent::PointerPress { .. } | InputEvent::Axis { .. } => self.labels.hide(now, fx),
            InputEvent::PointerMotion { .. } | InputEvent::PointerLeave => {
                let hovered = self.hovered_label();
                self.labels.clock.hover(hovered, now);
                // A frame keeps the label's time.
                if self.labels.clock.wait(now).is_some() {
                    fx.redraw();
                }
            }
            _ => {}
        }
    }

    /// The label after a keyboard event: a press that moved the focus to a
    /// labelled control shows its label at once; any other key hides it, a
    /// release or a modifier alone changes nothing.
    fn key_label(
        &mut self,
        before: Option<Key>,
        pressed: bool,
        released: bool,
        now: Instant,
        fx: &mut dyn Effects,
    ) {
        if released {
            return;
        }
        match self
            .focused_label()
            .filter(|key| pressed && before != Some(*key))
        {
            Some(key) => {
                self.labels.clock.focus(key, now);
                fx.redraw();
            }
            None => self.labels.hide(now, fx),
        }
    }

    /// A keyboard event: the shortcut table, then a focused password field,
    /// then the clipboard keys of a focused text field, then the tree.
    fn key(&mut self, ev: InputEvent, now: Instant, fx: &mut dyn Effects) {
        // An app that records a combination takes the press before all else.
        if let Some((keysym, held)) = self.asks.key {
            let cx = &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal);
            if self.app.grab_key(keysym, held, cx) {
                self.settle(fx);
                fx.redraw();
                return;
            }
        }
        if self.area_key(&ev, fx) {
            return;
        }
        if self.notice_key(&ev, now, fx) {
            return;
        }
        let before = self.layer.tree.highlight();
        // Whichever path takes the key, the focus it moves or uses is seen.
        self.layer.interaction.note_key(&mut self.layer.tree, &ev);
        // Escape ends a pointer area's drag before any shortcut sees it.
        if let Some(cancel) = self.layer.interaction.cancel_capture(&ev) {
            self.deliver(vec![cancel], before, fx);
            let shape = self.cursor();
            fx.set_cursor(shape);
            return;
        }
        let secret = self.focused_secret();
        // An open dialog takes every key: no shortcut fires under it.
        let shortcut = self.fired_shortcut(&ev);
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
        if self.clipboard_key(&ev, fx) {
            return;
        }
        // A paste no field takes may be a password whose field lost the
        // focus while it was read: wiped, not just dropped.
        if matches!(ev, InputEvent::Paste(_)) && self.layer.tree.highlight().focused.is_none() {
            discard(ev);
            return;
        }
        if let Some(events) = self.layer.surface.key(&ev, &mut self.layer.tree) {
            if !events.is_empty() {
                self.deliver(events, before, fx);
            }
            return;
        }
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
        if is_paste_chord(&ev) {
            // The text comes back as `InputEvent::Paste` to this field.
            fx.paste();
        }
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

    /// The pointer's shape: a pointer area's own, a text cursor over a text
    /// or password field, the default elsewhere.
    fn cursor(&mut self) -> CursorShape {
        if let Some(shape) = self.area_shape() {
            return shape;
        }
        if let Some(shape) = self.layer.interaction.cursor(&self.layer.tree) {
            return shape;
        }
        let Some(node) = self.layer.tree.highlight().hovered else {
            return CursorShape::Default;
        };
        let field = self.view_of(node).is_some_and(|view| {
            matches!(view.kind, ViewKind::Field { .. } | ViewKind::Editor { .. })
        });
        if field || self.app.secret(self.layer.tree.key_of(node)).is_some() {
            CursorShape::Text
        } else {
            CursorShape::Default
        }
    }

    /// Turns the input method on while a text field has the focus and off
    /// otherwise, sending only a change. A password field never takes it.
    fn sync_text_input(&mut self, fx: &mut dyn Effects) {
        let wanted = self.focused_field().is_some() || self.focused_editor().is_some();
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
        if let Some(editor) = self.focused_editor() {
            let rect = self.layer.tree.rect(node);
            let caret = self.layer.tree.editor(editor).and_then(|e| e.cursor_rect());
            if let Some(caret) = caret {
                fx.set_text_input_rect(Rect {
                    x: rect.x + caret.x,
                    y: rect.y + caret.y,
                    w: 0.0,
                    h: caret.h,
                });
            }
            return;
        }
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
        let (modal, window) = (self.modal.is_some(), self.asks.window);
        for event in events {
            let cx = &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal);
            // Escape in an open dialog asks the app to dismiss it.
            match window {
                _ if event == UiEvent::Escape && modal => self.app.modal_dismissed(cx),
                Some(id) => self.app.window_event(id, event, cx),
                None => self.app.event(event, cx),
            }
        }
        if let Some(window) = self.input_surface() {
            self.start_asked_drag(window, fx);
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
        self.apply_area_cursor(fx);
        if self.asks.drag.take().is_some() {
            tracing::debug!("drag: asked for outside a pointer handler; not started");
        }
        if let Some(key) = self.asks.focus {
            if self.layer.interaction.focus_key(&mut self.layer.tree, key) {
                self.asks.focus = None;
                fx.redraw();
            }
        }
        if let Some((anchor, items)) = self.asks.menu.take() {
            let at_pointer = std::mem::take(&mut self.asks.menu_at_pointer);
            self.open_menu(anchor, items, at_pointer, fx);
        }
        if let Some((tag, ask)) = self.asks.choose.take() {
            self.open_chooser(tag, ask, fx);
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
    fn open_menu(
        &mut self,
        anchor: Key,
        items: Vec<MenuItem>,
        at_pointer: bool,
        fx: &mut dyn Effects,
    ) {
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
        let pointer = self.layer.interaction.pointer_at();
        let pointer = pointer.or(self.area_pointer_at()).filter(|_| at_pointer);
        self.area_release(fx);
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
        let placement = match pointer {
            Some(point) => menu::placement_at(point, &self.theme),
            None => menu::placement(self.layer.tree.rect(node), &self.theme),
        };
        if let Some(id) = fx.open_popup(placement, size, Box::new(shell)) {
            if let Ok(mut core) = core.try_borrow_mut() {
                core.popup = Some(id);
            }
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

    /// The shortcut `ev` fires now, if one does: it is in `shortcuts`, an open
    /// dialog lets it, and the app claims it for the focused node.
    fn fired_shortcut(&self, ev: &InputEvent) -> Option<u16> {
        self.shortcut_of(ev)
            .filter(|id| self.modal.is_none() || self.app.shortcut_in_modal(*id))
            .filter(|id| {
                let tree = &self.layer.tree;
                let focused = tree.highlight().focused.map(|f| tree.key_of(f));
                self.app
                    .claims_shortcut(*id, self.asks.window, focused, tree.text_focused())
            })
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
        self.app
            .shortcuts()
            .unwrap_or(&self.shortcuts)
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
        if let Some(id) = self.focused_editor() {
            self.editor_clipboard(id, clip, fx);
            return true;
        }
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

    /// Ctrl+C, Ctrl+X and Ctrl+V on the focused editor: the copy carries
    /// the document's terminators ([`App::editor_newline`]); the paste
    /// comes back as `InputEvent::Paste` and inserts through the tree.
    fn editor_clipboard(&mut self, id: EditorId, clip: Clip, fx: &mut dyn Effects) {
        if clip == Clip::Paste {
            fx.paste();
            return;
        }
        let newline = self.app.editor_newline(id);
        let Some(selected) = self
            .layer
            .tree
            .editor(id)
            .and_then(|e| e.selected_text(newline))
        else {
            return;
        };
        if fx.copy(selected) && clip == Clip::Cut {
            let cut = self
                .layer
                .tree
                .editor_mut(id)
                .is_some_and(|e| e.delete_selection());
            if cut {
                let before = self.layer.tree.highlight();
                self.deliver(vec![UiEvent::EditorChanged(id)], before, fx);
            }
        }
    }

    /// The editor that has the keyboard focus.
    fn focused_editor(&self) -> Option<EditorId> {
        match self.view_of(self.layer.tree.highlight().focused?)?.kind {
            ViewKind::Editor { id, .. } => Some(id),
            _ => None,
        }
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

    /// The material the file held at the start, before the follower's first
    /// reading.
    pub(crate) fn with_material(mut self, material: Material) -> Host<A> {
        self.material = material;
        self.theme = themed(&self.material, self.appearance);
        self.layer.tree.set_theme(&self.theme);
        self
    }

    /// The follower read the file: a new appearance or material rebuilds the
    /// theme, and relays out and redraws; an unreadable file keeps the last
    /// values.
    pub(crate) fn appearance(&mut self, reading: Reading, fx: &mut dyn Effects) {
        let Reading::Read(look) = reading else {
            return;
        };
        let changed = look.appearance != self.appearance || look.material != self.material;
        self.appearance = look.appearance;
        self.material = look.material;
        if changed {
            self.retheme();
            fx.redraw();
        }
    }

    /// The compositor makes plates (or not): the plate cards change between
    /// the opaque fill and the plate's edge ([`Host::sync_plate_edge`]).
    fn follow_plates(&mut self, available: bool) {
        self.plates = available;
    }

    /// Builds the theme again from the material and the appearance,
    /// and hands it to every tree and to the painter. The next layout
    /// shapes the text again.
    fn retheme(&mut self) {
        self.theme = themed(&self.material, self.appearance);
        self.rescaled = true;
        let beneath = self.modal.as_mut().map(|open| &mut open.beneath.tree);
        let notice = self.notice.as_mut().map(|layer| &mut layer.tree);
        let layers = self.layers.iter_mut().map(|layer| &mut layer.content.tree);
        let windows = self.windows.iter_mut().flat_map(|w| w.pane.trees());
        for tree in std::iter::once(&mut self.layer.tree)
            .chain(beneath)
            .chain(notice)
            .chain(layers)
            .chain(windows)
        {
            tree.set_theme(&self.theme);
            tree.set_reduced_motion(self.appearance.reduced_motion);
        }
        if let Ok(mut slot) = self.painter.try_borrow_mut() {
            if let Some(painter) = slot.as_mut() {
                painter.set_theme(self.theme.clone());
            }
        }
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
        match Painter::with_icon_themes(
            cx.proc_address,
            self.theme.clone(),
            fonts,
            self.icon_themes,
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
    /// A frame of one of the app's layers: its view laid out and painted
    /// over nothing, its blur region (when it is glass) and its input region
    /// over the whole surface.
    fn layer_frame(&mut self, cx: &mut FrameCx<'_>) {
        let Some(at) = self.layer_at(cx.surface) else {
            return;
        };
        let shared = Rc::clone(&self.painter);
        let Ok(mut slot) = shared.try_borrow_mut() else {
            tracing::warn!("the painter is in use; layer frame skipped");
            cx.ctl.request_redraw();
            return;
        };
        let Some(painter) = slot.as_mut() else {
            return;
        };
        let (now, size, dpr) = (cx.now, cx.size, cx.scale as f32);
        let (id, output) = (self.layers[at].id, self.layers[at].output);
        let screen = output.and_then(|output| self.screens.get(&output).copied());
        let drawn = LayerDrawn {
            size,
            scale: dpr,
            screen,
        };
        if let Some(place) = self.video_step(painter, cx, None, Some((id, drawn))) {
            cx.ctl.set_layer_margin(place.margins);
            cx.ctl.set_layer_size(place.size);
            cx.ctl.request_redraw();
        }
        self.app.images(&mut ImageCx::new(painter));
        self.scale = dpr;
        // The app's clock runs on the layers' frames too, so it moves
        // while the window is hidden or not drawing.
        let again = self.tick(now);
        let changed = self.prepare_layer(at, size, now, |tree| {
            tree.layout(size, painter.text(), dpr);
        });
        let layer = &mut self.layers[at];
        painter.begin(size, dpr, cx.blur_available);
        if layer.spec.blur {
            Backdrop::glass(&self.theme, cx.blur_available, size).paint(painter, size);
        }
        painter.set_ink(true);
        layer.content.tree.paint(painter, now);
        painter.end();
        let whole = Rect::whole(size);
        if cx.blur_available && layer.spec.blur {
            cx.ctl
                .set_blur_region(&glass_blur_region(whole, self.theme.radius_lg));
        }
        cx.ctl.set_input_region(&[whole]);
        let unread = changed && !layer.content.paced(now);
        if again || unread || layer.content.is_animating(now) {
            cx.ctl.request_redraw();
        }
        if let Some(wait) = layer.content.wait(now) {
            cx.ctl.redraw_after(wait);
        }
    }

    /// Paints the notice, if one shows, over everything the window drew.
    /// Over the compositor's blur the capsule's area first repaints the
    /// layers under it (content, and the dialog if open) through the modal's
    /// blur: the content is drawn twice, only while a notice shows. Inside
    /// the dialog's own blur or the notice's fade the inner blur draws plain.
    fn paint_notice(
        &mut self,
        painter: &mut Painter,
        size: (f32, f32),
        now: Instant,
        blur_available: bool,
    ) {
        let Some(mut layer) = self.notice.take() else {
            return;
        };
        let reduced = self.appearance.reduced_motion;
        let theme = self.theme.clone();
        let mut under = |p: &mut Painter| self.paint_layers(p, size, now);
        let under: Option<&mut dyn FnMut(&mut Painter)> = blur_available.then_some(&mut under);
        layer.paint(painter, now, &theme, reduced, under);
        self.notice = Some(layer);
    }

    /// Paints the window's content over the backdrop; with a dialog open,
    /// the content through a blur of the `modalBlurSigma` token, the `scrim`
    /// over the whole window and the dialog's layer on top. While the dialog
    /// enters or leaves, the blurred layer, the scrim and the card fade over
    /// the sharp content, and the card sharpens or blurs.
    fn paint_layers(&mut self, painter: &mut Painter, size: (f32, f32), now: Instant) {
        let left = self.left_modal.as_mut();
        let (content, dialog, fade) = match (&mut self.modal, left) {
            (Some(open), _) => {
                let fade = open.entrance.at(now, self.appearance.reduced_motion);
                (&mut open.beneath.tree, &mut self.layer.tree, fade)
            }
            (None, Some((dialog, exit))) if exit.at(now).is_some() => {
                let fade = exit.at(now).unwrap_or(Fade::IN);
                (&mut self.layer.tree, dialog, fade)
            }
            (None, _) => {
                self.left_modal = None;
                self.layer.tree.paint(painter, now);
                return;
            }
        };
        let whole = Rect::whole(size);
        if fade.layer < 1.0 {
            content.paint(painter, now);
        }
        painter.push_state();
        painter.opacity(fade.layer);
        painter.blurred(whole, control::MODAL_BLUR_SIGMA, &mut |painter| {
            content.paint(painter, now);
        });
        painter.fill_rounded(whole, self.theme.metrics.radius.window, self.theme.scrim);
        let card = dialog.node_by_key(card_key()).map(|id| dialog.rect(id));
        match card.filter(|_| fade.blur > 0.0) {
            Some(card) => {
                let rect = celestina_ui::blur_reach(card, fade.blur);
                painter.layer(rect, fade.blur, &mut |painter| dialog.paint(painter, now));
            }
            None => dialog.paint(painter, now),
        }
        painter.pop_state();
    }

    /// Sends the compositor the window's plates (the cards of the content).
    fn send_glass(&self, ctl: &mut SurfaceCtl<'_>, now: Instant) {
        let content = match &self.modal {
            Some(open) => &open.beneath.tree,
            None => &self.layer.tree,
        };
        ctl.set_plates(&glass_rects(content.plates(now)));
    }

    /// The window's content paints its plates as the compositor's (no fill,
    /// the plate edge) while plates are on; a dialog over it paints cards.
    fn sync_plate_edge(&mut self) {
        let edge = self.plates.then_some(self.theme.material.plate_edge);
        match self.modal.as_mut() {
            Some(open) => {
                open.beneath.tree.set_plate_edge(edge);
                self.layer.tree.set_plate_edge(None);
            }
            None => self.layer.tree.set_plate_edge(edge),
        }
    }

    /// A frame of the main window, or of the `Controls` second window whose
    /// pane is in ([`Host::in_window`]): the views laid out, the input
    /// method placed, the backdrop, the layers and the notice painted.
    fn content_frame(&mut self, cx: &mut FrameCx<'_>) {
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
        if self.asks.window.is_none() || self.app.drop_in_windows() {
            cx.ctl.set_drop_mime(self.drop_mime);
            cx.ctl.set_drop_accepts_moves(self.app.drop_moves());
        }
        self.video_step(painter, cx, self.asks.window, None);
        // The pictures the app decoded go up first, so this frame's view
        // can show them.
        self.app.images(&mut ImageCx::new(painter));
        // The tick runs before the view: the tree still holds the last
        // layout.
        let again = self.prepare(size, dpr, now, &mut cx.ctl, |tree| {
            tree.layout(size, painter.text(), dpr);
        });
        self.sync_panels(now, &mut cx.ctl);
        self.update_label(now, &mut cx.ctl, |text, style, max_width| {
            painter.text().measure(text, style, max_width, dpr)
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
        self.sync_plate_edge();
        if cx.glass_available {
            self.send_glass(&mut cx.ctl, now);
        }
        painter.begin(size, dpr, cx.blur_available);
        Backdrop::of(&self.theme, cx.blur_available, size).paint(painter, size);
        painter.set_ink(true);
        self.paint_layers(painter, size, now);
        self.paint_notice(painter, size, now, cx.blur_available);
        painter.end();
        if again || self.is_animating(now) {
            cx.ctl.request_redraw();
        }
        let wait = self
            .content_layers()
            .filter_map(|layer| layer.wait(now))
            .chain(self.notice_wait(now))
            .chain(self.labels.clock.wait(now))
            .min();
        if let Some(wait) = wait {
            cx.ctl.redraw_after(wait);
        }
    }
}

impl<A: App> Host<A> {
    fn output_known(&mut self, id: OutputId, name: String, refresh_mhz: i32) {
        self.outputs.retain(|(known, ..)| *known != id);
        self.outputs.push((id, name, refresh_mhz));
        self.tell_refresh();
    }

    fn tell_refresh(&mut self) {
        let fastest = self.outputs.iter().map(|(.., mhz)| *mhz).max();
        let hz = fastest
            .and_then(|mhz| u32::try_from(mhz).ok())
            .map(|mhz| mhz.div_ceil(1000))
            .filter(|hz| *hz > 0);
        self.app.screen_refresh(hz);
    }
}

impl<A: App> Shell for Host<A> {
    type Message = HostMessage<A::Message>;

    fn output(&mut self, ev: OutputEvent, ctl: &mut RuntimeCtl<'_>) {
        match ev {
            OutputEvent::Added(info) | OutputEvent::Changed(info) => {
                self.screens.insert(info.id, info.logical_size);
                self.output_known(info.id, info.name, info.refresh_mhz);
            }
            OutputEvent::Removed(gone) => {
                self.outputs.retain(|(id, ..)| *id != gone);
                self.screens.remove(&gone);
                self.tell_refresh();
                // The runtime destroyed the layers on it; a drag from one of
                // them ends for the app.
                let mut lost = Vec::new();
                for layer in &mut self.layers {
                    if layer.output == Some(gone) {
                        lost.extend(layer.surface.take());
                    }
                }
                let mut fx = RuntimeFx {
                    ctl,
                    window: self.window,
                    layers: self.layer_surfaces(),
                };
                for surface in lost {
                    self.surface_gone(surface, &mut fx);
                }
                self.wake(false);
            }
        }
    }

    fn frame(&mut self, cx: &mut FrameCx<'_>) {
        if !self.ensure_painter(cx) {
            return;
        }
        self.follow_plates(cx.glass_available);
        match self.second_window_at(cx.surface) {
            Some(at) if self.windows[at].input == WindowInput::Raw => self.window_frame(at, cx),
            Some(at) => self.in_window(at, |host| host.content_frame(cx)),
            None if self.window == Some(cx.surface) => self.content_frame(cx),
            None => self.layer_frame(cx),
        }
        // A stopped player is freed by a frame, and nothing else may ask one.
        if !self.graveyard.is_empty() {
            cx.ctl.redraw_after(std::time::Duration::from_millis(50));
        }
    }

    fn panel_frame(&mut self, panel: PanelFrame, cx: &mut FrameCx<'_>) {
        match self.second_window_at(panel.parent) {
            Some(at) => self.in_window(at, |host| host.paint_panel(panel, cx)),
            None => self.paint_panel(panel, cx),
        }
    }

    fn input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) {
        let (surface, now) = (ctl.id(), Instant::now());
        let mut fx = Watched {
            inner: ctl,
            redrawn: false,
        };
        if self.window == Some(surface) {
            self.handle_input(ev, &mut fx, now);
        } else if let Some(at) = self.second_window_at(surface) {
            self.handle_window_input(at, ev, &mut fx, now);
        } else {
            self.handle_layer_input(surface, ev, &mut fx, now);
        }
        let redrawn = fx.redrawn;
        self.wake(redrawn);
    }

    fn message(&mut self, msg: Self::Message, ctl: &mut RuntimeCtl<'_>) {
        let now = Instant::now();
        let window = self.window;
        let layers = self.layer_surfaces();
        let mut fx = RuntimeFx {
            ctl,
            window,
            layers,
        };
        match msg {
            HostMessage::Start(wake) => {
                let redraw = wake.clone();
                self.video_waker = Some(celestina_app_kit::video::Waker::new(move || {
                    // A loop that is gone has nothing to redraw.
                    let _ = redraw.send(HostMessage::RedrawAll);
                }));
                self.wake = Some(wake);
                self.start(&mut fx, now);
            }
            HostMessage::Surfaces => self.apply_surfaces(&mut fx, now),
            HostMessage::RedrawWindow(id) => self.redraw_second_window(id, &mut fx),
            HostMessage::RedrawAll => {
                self.redraw_all = true;
                self.apply_surfaces(&mut fx, now);
            }
            HostMessage::Appearance(reading) => self.appearance(reading, &mut fx),
            HostMessage::Chosen(tag, paths) => {
                self.chooser.finished();
                self.app.chosen(
                    tag,
                    paths,
                    &mut app_cx(&mut fx, &mut self.asks, &mut self.layer, &mut self.modal),
                );
                self.settle(&mut fx);
                self.apply_surfaces(&mut fx, now);
            }
            HostMessage::App(msg) => {
                self.keyboard = false;
                self.app.message(
                    msg,
                    &mut app_cx(&mut fx, &mut self.asks, &mut self.layer, &mut self.modal),
                );
                self.settle(&mut fx);
                self.sync_text_input(&mut fx);
                self.apply_surfaces(&mut fx, now);
            }
        }
    }
}

/// Whether `keysym` is a modifier alone: Shift, Control, Caps Lock, Meta,
/// Alt, Super, Hyper (`0xffe1..=0xffee`) or AltGr (`ISO_Level3_Shift`).
fn is_modifier(keysym: u32) -> bool {
    (0xffe1..=0xffee).contains(&keysym) || keysym == 0xfe03
}

mod area;
mod chooser;
mod panels;
mod windows;

/// Linux `BTN_SIDE` and `BTN_BACK` go back; `BTN_EXTRA` and `BTN_FORWARD`
/// go forward: `Some(forward)`, `None` for any other button.
fn nav_button(button: u32) -> Option<bool> {
    match button {
        0x113 | 0x116 => Some(false),
        0x114 | 0x115 => Some(true),
        _ => None,
    }
}

#[cfg(test)]
mod area_tests;
#[cfg(test)]
mod panel_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod layer_tests;

#[cfg(test)]
mod window_tests;
