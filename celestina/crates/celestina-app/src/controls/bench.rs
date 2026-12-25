//! A bench for a control's tests (compiled for this crate's tests only): a window host driven with synthetic input
//! and laid out with a fixed-advance measure, without a compositor or GL.
//! Every input is followed by a frame, as the window draws one after it.
#![forbid(unsafe_code)]

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use celestina_paint::Rect;
use celestina_settings::{Appearance, TextScale};
use celestina_ui::{Key, Tree, UiEvent, View, BTN_LEFT};
use celestina_wayland::{
    CloseReason, CursorShape, InputEvent, Modifiers, Placement, PopupId, PopupShell,
};

use crate::app::{App, AppCx, Effects, Shortcut, ViewCx, WindowOptions};
use crate::host::Host;
use crate::menu::MenuOutcome;

use super::testing::measure;

/// The window options the host tests share: a test window of `size`.
pub(crate) fn window_options(
    size: (u32, u32),
    shortcuts: Vec<Shortcut>,
    start_hidden: bool,
) -> WindowOptions {
    WindowOptions {
        app_id: "org.celestina.Test",
        title: "Test".to_owned(),
        size,
        min_size: None,
        max_size: None,
        shortcuts,
        exit_after: None,
        metrics: false,
        icon_themes: celestina_paint::IconThemes::SuiteOnly,
        start_hidden,
        drop_mime: None,
    }
}

/// `XKB_KEY_Tab`.
pub(crate) const XKB_KEY_TAB: u32 = 0xff09;
/// `XKB_KEY_Return`.
pub(crate) const XKB_KEY_RETURN: u32 = 0xff0d;
/// `XKB_KEY_space`.
pub(crate) const XKB_KEY_SPACE: u32 = 0x20;
/// `XKB_KEY_Left`, `XKB_KEY_Right`, `XKB_KEY_Home` and `XKB_KEY_End`.
pub(crate) const XKB_KEY_LEFT: u32 = 0xff51;
pub(crate) const XKB_KEY_RIGHT: u32 = 0xff53;
pub(crate) const XKB_KEY_HOME: u32 = 0xff50;
pub(crate) const XKB_KEY_END: u32 = 0xff57;

/// The bench window's logical size.
pub(crate) const SIZE: (f32, f32) = (600.0, 400.0);
/// The advance of one char of the bench's measure.
pub(crate) const CHAR: f32 = 7.0;

/// The window's effects, counted.
#[derive(Default)]
pub(crate) struct Recorder {
    pub redraws: usize,
    pub copies: Vec<String>,
    pub pastes: usize,
    pub text_input_rects: Vec<Rect>,
    /// The popups opened, with their placement and size; the id of each
    /// is its place in this list.
    pub popups: Vec<(Placement, (f32, f32))>,
    /// The popups the host asked to close.
    pub closed: Vec<PopupId>,
    pub cursors: Vec<CursorShape>,
}

impl Effects for Recorder {
    fn redraw(&mut self) {
        self.redraws += 1;
    }
    fn quit(&mut self) {}
    fn set_title(&mut self, _title: &str) {}
    fn activate(&mut self) {}
    fn copy(&mut self, text: String) -> bool {
        self.copies.push(text);
        true
    }
    fn paste(&mut self) {
        self.pastes += 1;
    }
    fn set_text_input(&mut self, _enabled: bool) {}
    fn set_text_input_rect(&mut self, rect: Rect) {
        self.text_input_rects.push(rect);
    }
    fn set_cursor(&mut self, shape: CursorShape) {
        self.cursors.push(shape);
    }
    fn open_popup(
        &mut self,
        placement: Placement,
        size: (f32, f32),
        _shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        self.popups.push((placement, size));
        u32::try_from(self.popups.len() - 1).ok().map(PopupId)
    }
    fn close_popup(&mut self, id: PopupId) {
        self.closed.push(id);
    }
}

/// An app whose whole window is what `build` returns and that keeps the
/// events it is told of. `build` reads the state its test shares with it
/// (an `Rc<Cell<_>>`) and returns the window's root.
pub(crate) struct Stage {
    build: Box<dyn Fn(&ViewCx<'_>) -> View>,
    pub events: Vec<UiEvent>,
}

impl Stage {
    pub(crate) fn new(build: impl Fn(&ViewCx<'_>) -> View + 'static) -> Stage {
        Stage {
            build: Box::new(build),
            events: Vec::new(),
        }
    }
}

impl App for Stage {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        (self.build)(cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        self.events.push(ev);
        cx.redraw();
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}
}

/// One window of `A` on the bench, its clock in the test's hands.
pub(crate) struct Bench<A: App> {
    host: Host<A>,
    now: Instant,
    /// The window's logical size.
    size: (f32, f32),
    pub fx: Recorder,
}

impl<A: App> Bench<A> {
    /// A window of `app` at text scale 1 with motion, after its first frame.
    pub(crate) fn new(app: A) -> Bench<A> {
        Bench::with(app, Appearance::default())
    }

    /// [`Bench::new`] under reduced motion.
    pub(crate) fn reduced(app: A) -> Bench<A> {
        Bench::with(
            app,
            Appearance {
                reduced_motion: true,
                ..Appearance::default()
            },
        )
    }

    /// [`Bench::new`] at the largest text scale (1.3).
    pub(crate) fn larger(app: A) -> Bench<A> {
        Bench::with(
            app,
            Appearance {
                text_scale: TextScale::Larger,
                ..Appearance::default()
            },
        )
    }

    /// A window of `app` under `appearance`, after its first frame.
    pub(crate) fn with(app: A, appearance: Appearance) -> Bench<A> {
        Bench::sized(app, appearance, SIZE)
    }

    /// A window of `app` under `appearance`, `size` logical px, after its
    /// first frame.
    pub(crate) fn sized(app: A, appearance: Appearance, size: (f32, f32)) -> Bench<A> {
        let options = WindowOptions {
            app_id: "org.celestina.Bench",
            title: String::new(),
            size: (size.0 as u32, size.1 as u32),
            min_size: None,
            max_size: None,
            shortcuts: Vec::new(),
            exit_after: None,
            metrics: false,
            icon_themes: celestina_paint::IconThemes::SuiteOnly,
            start_hidden: false,
            drop_mime: None,
        };
        let mut bench = Bench {
            host: Host::new(app, &options, appearance, None, Rc::default()),
            now: Instant::now(),
            size,
            fx: Recorder::default(),
        };
        bench.frame();
        bench
    }

    /// One frame at the bench's time, without painting; an open menu's
    /// popup draws one too.
    pub(crate) fn frame(&mut self) {
        self.host
            .lay_out_measured(self.size, self.now, &mut self.fx, measure);
        if let Some((_, core)) = self.host.menu() {
            core.borrow_mut().lay_out_measured(self.now, measure);
        }
    }

    /// One frame at the bench's time, as [`Bench::frame`]; whether another
    /// frame is due after it: the frame asked for one, or something moves.
    pub(crate) fn frame_due(&mut self) -> bool {
        let again = self
            .host
            .lay_out_measured(self.size, self.now, &mut self.fx, measure);
        again || self.is_animating()
    }

    /// Whether a dialog is open on the window.
    pub(crate) fn modal_open(&self) -> bool {
        self.host.beneath().is_some()
    }

    /// The window's own tree under an open dialog.
    pub(crate) fn beneath(&self) -> Option<&Tree> {
        self.host.beneath()
    }

    /// Where the open dialog's entrance is at the bench's time.
    pub(crate) fn modal_fade(&self) -> Option<crate::modal::Fade> {
        self.host.modal_fade(self.now)
    }

    /// What the notice paints at the bench's time; `None` with none showing.
    pub(crate) fn notice_look(&self) -> Option<crate::notice::Look> {
        self.host.notice_look(self.now)
    }

    /// How long the notice has left in place; `None` while it moves and
    /// with none showing.
    pub(crate) fn notice_wait(&self) -> Option<Duration> {
        self.host.notice_wait(self.now)
    }

    /// The notice showing, if any.
    pub(crate) fn notice(&self) -> Option<&crate::notice::Notice> {
        self.host.notice().map(|layer| layer.notice())
    }

    /// The notice's own tree, if one shows.
    pub(crate) fn notice_tree(&self) -> Option<&Tree> {
        self.host.notice().map(|layer| &layer.tree)
    }

    /// Whether a menu is open on the window.
    pub(crate) fn menu_open(&self) -> bool {
        self.host.menu().is_some()
    }

    /// The key of the focused row of the open menu.
    pub(crate) fn menu_focused(&self) -> Option<Key> {
        let (_, core) = self.host.menu()?;
        let focused = core.borrow().focused_key();
        focused
    }

    /// One input event on the open menu's popup, then a frame; when the
    /// menu closes itself the window gets its `PopupClosed`, as the runtime
    /// sends it. Nothing without a menu.
    pub(crate) fn menu_input(&mut self, ev: InputEvent) {
        let Some((id, core)) = self.host.menu() else {
            return;
        };
        let outcome = {
            let mut core = core.borrow_mut();
            let outcome = core.input(&ev, self.now);
            // The popup's own step after an input: the top menu has no parent.
            crate::menu::hand_pick_up(&mut core, None);
            outcome
        };
        if outcome == MenuOutcome::Close {
            self.popup_closed(id, CloseReason::Shell);
        } else {
            self.frame();
        }
    }

    /// A key press with no modifier on the open menu.
    pub(crate) fn menu_key(&mut self, keysym: u32) {
        self.menu_input(InputEvent::Key {
            keysym,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 1,
        });
    }

    /// The window learns the popup `id` is gone for `reason`.
    pub(crate) fn popup_closed(&mut self, id: PopupId, reason: CloseReason) {
        self.input(InputEvent::PopupClosed { id, reason });
    }

    /// The host's open menu: its popup and its core.
    pub(crate) fn menu(
        &self,
    ) -> Option<(
        PopupId,
        std::rc::Rc<std::cell::RefCell<crate::menu::MenuCore>>,
    )> {
        self.host.menu()
    }

    /// The bench's clock.
    pub(crate) fn now(&self) -> Instant {
        self.now
    }

    /// Resizes the window to `size` logical px and draws a frame.
    pub(crate) fn resize(&mut self, size: (f32, f32)) {
        self.size = size;
        self.frame();
    }

    /// Moves the clock `ms` on and draws a frame.
    pub(crate) fn advance(&mut self, ms: u64) {
        self.now += Duration::from_millis(ms);
        self.frame();
    }

    /// Whether the tree or a control's gliding value moves at the bench's
    /// time.
    pub(crate) fn is_animating(&self) -> bool {
        self.host.is_animating(self.now)
    }

    pub(crate) fn app(&self) -> &A {
        self.host.app()
    }

    /// The app, to change its state as a worker's message would; the next
    /// frame shows it.
    pub(crate) fn app_mut(&mut self) -> &mut A {
        self.host.app_mut()
    }

    pub(crate) fn tree(&self) -> &Tree {
        self.host.tree()
    }

    /// The root of the view last built.
    pub(crate) fn view(&self) -> &View {
        self.host.view().expect("the bench drew its first frame")
    }

    /// The view last built for the node keyed `key`, searched depth first.
    pub(crate) fn view_of(&self, key: Key) -> Option<&View> {
        fn find(view: &View, key: Key) -> Option<&View> {
            if view.key == key {
                return Some(view);
            }
            view.children.iter().find_map(|child| find(child, key))
        }
        find(self.view(), key)
    }

    /// The laid-out rect of the node keyed `key`; an empty rect at the
    /// origin when the tree shows none.
    pub(crate) fn rect(&self, key: Key) -> Rect {
        let tree = self.tree();
        tree.node_by_key(key)
            .map(|id| tree.rect(id))
            .unwrap_or(Rect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            })
    }

    /// The key of the node that has the keyboard focus.
    pub(crate) fn focused(&self) -> Option<Key> {
        let tree = self.tree();
        tree.highlight().focused.map(|id| tree.key_of(id))
    }

    /// Lays out the editors' visible lines with the real text system, as a
    /// painted frame does (the bench measures with a fixed advance).
    pub(crate) fn prepare_editors(&mut self) {
        use std::sync::{Mutex, OnceLock};
        static SYSTEM: OnceLock<Mutex<celestina_paint::TextSystem>> = OnceLock::new();
        let lock = SYSTEM.get_or_init(|| {
            let dirs = celestina_paint::default_font_dirs();
            Mutex::new(celestina_paint::TextSystem::new(&dirs).expect("Geist in the checkout"))
        });
        let mut text = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.host.tree_mut().prepare_editors(&mut text, 1.0);
    }

    /// The window's tree, to set what the app would through `AppCx`.
    pub(crate) fn host_tree_mut(&mut self) -> &mut Tree {
        self.host.tree_mut()
    }

    /// Tells the input method where the caret is, as a frame does.
    pub(crate) fn place_caret(&mut self) {
        self.host.place_caret(&mut self.fx);
    }

    /// One input event, then a frame.
    pub(crate) fn input(&mut self, ev: InputEvent) {
        self.host.handle_input(ev, &mut self.fx, self.now);
        self.frame();
    }

    /// Moves the pointer to `(x, y)`.
    pub(crate) fn move_to(&mut self, x: f32, y: f32) {
        self.input(InputEvent::PointerMotion { x, y });
    }

    fn centre(&self, key: Key) -> (f32, f32) {
        let rect = self.rect(key);
        (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
    }

    /// Moves the pointer over the middle of the node keyed `key`.
    pub(crate) fn hover(&mut self, key: Key) {
        let (x, y) = self.centre(key);
        self.move_to(x, y);
    }

    /// Moves the pointer out of the window.
    pub(crate) fn leave(&mut self) {
        self.input(InputEvent::PointerLeave);
    }

    /// Presses the left button at `(x, y)`, after moving there.
    pub(crate) fn press_at(&mut self, x: f32, y: f32) {
        self.move_to(x, y);
        self.input(InputEvent::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 1,
        });
    }

    /// Releases the left button at `(x, y)`.
    pub(crate) fn release_at(&mut self, x: f32, y: f32) {
        self.input(InputEvent::PointerRelease {
            x,
            y,
            button: BTN_LEFT,
            serial: 2,
        });
    }

    /// Presses the left button over the middle of the node keyed `key`.
    pub(crate) fn press(&mut self, key: Key) {
        let (x, y) = self.centre(key);
        self.press_at(x, y);
    }

    /// Releases the left button over the middle of the node keyed `key`.
    pub(crate) fn release(&mut self, key: Key) {
        let (x, y) = self.centre(key);
        self.release_at(x, y);
    }

    /// A press and a release over the middle of the node keyed `key`.
    pub(crate) fn click(&mut self, key: Key) {
        self.press(key);
        self.release(key);
    }

    /// A key press with `modifiers` held, producing `utf8`.
    pub(crate) fn key_with(&mut self, keysym: u32, utf8: Option<&str>, modifiers: Modifiers) {
        self.input(InputEvent::Key {
            keysym,
            code: 0,
            utf8: utf8.map(str::to_owned),
            modifiers,
            pressed: true,
            serial: 1,
        });
    }

    /// A key press with no modifier and no text.
    pub(crate) fn key(&mut self, keysym: u32) {
        self.key_with(keysym, None, Modifiers::default());
    }

    /// Types `text`, one key press per char.
    pub(crate) fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            let mut buf = [0; 4];
            self.key_with(
                u32::from(c),
                Some(c.encode_utf8(&mut buf)),
                Modifiers::default(),
            );
        }
    }

    /// Tab: the keyboard focus moves on.
    pub(crate) fn tab(&mut self) {
        self.key(XKB_KEY_TAB);
    }
}

impl Bench<Stage> {
    /// The events the stage was told of so far.
    pub(crate) fn events(&self) -> &[UiEvent] {
        &self.app().events
    }
}
