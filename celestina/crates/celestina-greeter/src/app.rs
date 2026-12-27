//! The Wayland app of the greeter (design §5.2, §5.6): one layer surface on
//! every output, the card on the primary one, keys and the pointer, the
//! backdrop under it all.
//!
//! This file is the thin layer over three pure pieces, and holds nothing they
//! could decide:
//!
//! * [`login`] — the machine, the password field, the focus and which output
//!   has the card; every key, press and loss of focus goes there and comes
//!   back as effects.
//! * [`outputs`] — which output is the primary one.
//! * [`reveal`] — the fade in from black of every output together, and the
//!   card's and the screen's fade out after a login.
//! * [`wake`] — the workers' way into the loop and the one timer.
//!
//! One thread, the loop's, owns all of it. The workers (greetd's socket,
//! logind, the clock, the timer) only post a [`Message`].
//!
//! What is painted, bottom to top: the backdrop (the output's picture, or the
//! token gradient) and the 60 % scrim; on the primary output the card's
//! shadow and its translucent fill; then the view's tree (the clock, the
//! card's content, the power row); over it all, the black of the dimming, of
//! the start (until every output has shown a frame) and of a login.
//!
//! None of the painting can be tested without a compositor and a GPU; the
//! geometry it uses ([`shadow_rects`], [`DimFade`], [`reveal`]) and everything
//! it decides from are tested.
#![forbid(unsafe_code)]

pub mod login;
pub mod outputs;
pub mod reveal;
pub mod wake;

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime};

use celestina_greetd::ipc::Response;
use celestina_greetd::machine::{Input, Phase, Power};
use celestina_lock_proto::OutputBlock;
use celestina_paint::{Color, IconThemes, Painter, PixmapId, Rect, TextSystem, Theme};
use celestina_tokens::{shadow, Rgba, DARK};
use celestina_ui::{Interaction, Tree, UiEvent};
use celestina_wayland::{
    Anchoring, CursorShape, FrameCx, InputEvent, KeyboardInteractivity, Layer, LayerSpec,
    OutputEvent, OutputId, RuntimeCtl, Shell, SurfaceCtl, SurfaceId,
};

use self::login::{discard, Effect, Login, Shown};
use self::outputs::{Change, Screen};
use self::reveal::{exit_levels, return_level, Reveal};
use self::wake::{Outbox, Timer};
use crate::backdrop::{block_for, cover, gradient, SCRIM};
use crate::greetd::Command;
use crate::system::{self, Paths};
use crate::view::{self, card_key, card_lift, ClockText, Hit, CARD_FILL};
use crate::{clock, power};

/// The layer-shell namespace of every surface of the greeter.
pub const NAMESPACE: &str = "celestina-greeter";

/// The variable that asks for reduced motion.
pub const REDUCED_MOTION_VARIABLE: &str = "CELESTINA_REDUCED_MOTION";

/// How long the start waits for logind to say what it can do. No answer in
/// time draws no power button.
pub const POWER_START_BOUND: Duration = Duration::from_secs(2);

const BLACK: Color = Color(0, 0, 0, 1.0);

/// Whether reduced motion is asked for: the variable is set, to anything.
/// The shell's rule (`celestina_settings::appearance::env_forces_reduced_motion`,
/// `celestina-rs/crates/celestina-settings/src/appearance.rs`), written again:
/// the greeter reads no settings file.
#[must_use]
pub fn reduced_motion_from_environment() -> bool {
    std::env::var_os(REDUCED_MOTION_VARIABLE).is_some()
}

/// What a worker tells the loop.
#[derive(Debug)]
pub enum Message {
    /// greetd answered, or the conversation failed.
    Greetd(Result<Response, ()>),
    /// logind did not carry out a power request.
    PowerFailed(Power),
    /// The UTC offset, or `None`: draw no clock.
    Clock(Option<i32>),
    /// The timer's deadline was reached.
    Tick,
    /// Something every output shows changed: draw them all again.
    Refresh,
}

/// Why the loop ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ending {
    /// It did not end by the greeter's own doing (a signal, the compositor).
    #[default]
    Stopped,
    /// greetd started the session: the process ends with success.
    LoggedIn,
    /// The screen cannot be drawn: the process ends with failure.
    CannotDraw,
}

/// Everything the app is built from. The workers are already running.
pub struct Start {
    pub login: Login,
    pub paths: Paths,
    /// The backdrop file's pictures, by connector name.
    pub blocks: Vec<OutputBlock>,
    pub fonts: TextSystem,
    pub reduced_motion: bool,
    pub greetd: Sender<Command>,
    pub power: Sender<Power>,
    pub timer: Timer,
    pub outbox: Outbox<Message>,
    /// Where the loop's end is told to `main`.
    pub ending: Rc<Cell<Ending>>,
}

/// How black a dimming screen is. The dimming fades in over the motion
/// ladder's `slow`; the wake is immediate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DimFade {
    since: Option<Instant>,
}

impl DimFade {
    /// The black's opacity at `now`, 0 to 1: 0 while the screen is lit, then
    /// rising over `fade` from the first frame that saw it dimmed. Reduced
    /// motion, or no duration, is black at once.
    pub fn level(&mut self, dimmed: bool, now: Instant, fade: Duration, reduced: bool) -> f32 {
        if !dimmed {
            self.since = None;
            return 0.0;
        }
        let since = *self.since.get_or_insert(now);
        if reduced || fade.is_zero() {
            return 1.0;
        }
        let level = now.saturating_duration_since(since).as_secs_f32() / fade.as_secs_f32();
        level.clamp(0.0, 1.0)
    }

    /// Whether a dimmed screen still needs its next frame: until it is fully
    /// black. The first dimmed frame has level 0, and an output with nothing
    /// animating would otherwise never ask for another.
    pub fn wants_frame(dimmed: bool, level: f32) -> bool {
        dimmed && level < 1.0
    }
}

/// Where the card's shadow goes for a card at `card`: the box that is filled
/// with the shadow's colour (the card, lower by the token's offset and wider
/// by its spread), the Gaussian's sigma, and the offscreen layer that holds
/// the blur's whole reach. The tokens give a CSS blur radius, which is twice
/// the sigma.
#[must_use]
pub fn shadow_rects(card: Rect) -> (Rect, f32, Rect) {
    let grown = |rect: Rect, by: f32| Rect {
        x: rect.x - by,
        y: rect.y - by,
        w: rect.w + 2.0 * by,
        h: rect.h + 2.0 * by,
    };
    let cast = grown(
        Rect {
            y: card.y + shadow::OFFSET_Y,
            ..card
        },
        shadow::SPREAD,
    );
    let sigma = shadow::BLUR / 2.0;
    (cast, sigma, grown(cast, 3.0 * sigma))
}

fn color(token: Rgba) -> Color {
    Color(token.r, token.g, token.b, token.a)
}

/// An error and its sources on one line, for the journal.
#[must_use]
pub fn chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

/// A texture of the backdrop and its size in px.
type Picture = (PixmapId, (u32, u32));

/// The backdrop of an output and the scrim over it.
fn paint_backdrop(painter: &mut Painter, size: (f32, f32), picture: Option<Picture>) {
    let whole = Rect::whole(size);
    match picture {
        Some((id, px)) => {
            let placed = cover(px, size);
            let rect = Rect {
                x: placed.x,
                y: placed.y,
                w: placed.w,
                h: placed.h,
            };
            painter.image(id, rect, 1.0);
        }
        None => {
            let stops = gradient().map(|(at, token)| (at, color(token)));
            painter.fill_gradient(whole, 0.0, (0.0, 0.0), (0.0, size.1), &stops);
        }
    }
    painter.fill_rounded(whole, 0.0, color(SCRIM));
}

/// The card's shadow and its translucent fill, under the tree. A box shadow
/// falls outside its box alone, and the painter has no "outside of" clip, so
/// the backdrop the shadow darkened under the card is painted again there
/// before the fill.
fn paint_card(
    painter: &mut Painter,
    size: (f32, f32),
    picture: Option<Picture>,
    card: Rect,
    radius: f32,
    opacity: f32,
) {
    if opacity <= 0.0 || card.w <= 0.0 || card.h <= 0.0 {
        return;
    }
    let (cast, sigma, layer) = shadow_rects(card);
    let ink = color(DARK.shadow);
    painter.push_state();
    painter.opacity(opacity);
    painter.blurred(layer, sigma, &mut |p| p.fill_rounded(cast, radius, ink));
    painter.pop_state();
    painter.push_clip(card, radius);
    paint_backdrop(painter, size, picture);
    painter.pop_clip();
    painter.push_state();
    painter.opacity(opacity);
    painter.fill_rounded(card, radius, color(CARD_FILL));
    painter.pop_state();
}

/// What a surface's tree was last built from; a frame that would build the
/// same view again keeps the tree as it is.
#[derive(Clone, Debug, PartialEq)]
struct Applied {
    shown: Shown,
    clock: Option<ClockText>,
    size: (f32, f32),
    is_primary: bool,
    lift: f32,
}

/// One output's surface.
struct Panel {
    output: OutputId,
    surface: SurfaceId,
    tree: Tree,
    pointer: Interaction,
    applied: Option<Applied>,
    /// The lift the card was last laid out with.
    lift: f32,
    /// A frame was drawn: the next one comes from a frame callback. This
    /// leans on a rule of the runtime (`celestina-wayland`): only a layer
    /// surface's first configure draws directly (`handlers.rs`,
    /// `LayerShellHandler::configure` when `Surface::configure` made the EGL
    /// window); every later draw waits for the compositor's frame callback
    /// (`CompositorHandler::frame`, gated by `FramePacing` in `surface.rs`),
    /// except the forced deadlines this app asks for at the fade's start and
    /// end (`SurfaceCtl::redraw_after_forced`). A forced frame of an output
    /// that never answered counts here as its callback; it comes at the cap,
    /// when the fade's start is fixed already, so it changes nothing.
    drawn: bool,
}

/// The greeter's fixed look: it runs before anyone has logged in, so nobody's
/// density or roundness applies and no settings file is read.
pub(crate) fn theme() -> Theme {
    Theme::dark()
}

/// The greeter's app: the `Shell` the runtime drives.
pub struct App {
    login: Login,
    paths: Paths,
    theme: Theme,
    fonts: Option<TextSystem>,
    painter: Option<Painter>,
    panels: Vec<Panel>,
    blocks: Vec<OutputBlock>,
    /// The uploaded backdrop of each output seen, by connector name; `None`
    /// for one the file has no picture of, or whose upload failed.
    textures: HashMap<String, Option<Picture>>,
    /// The UTC offset the clock is drawn with; `None` draws no clock.
    offset: Option<i32>,
    reduced: bool,
    dim: DimFade,
    reveal: Reveal,
    greetd: Sender<Command>,
    power: Sender<Power>,
    timer: Timer,
    outbox: Outbox<Message>,
    ending: Rc<Cell<Ending>>,
}

impl App {
    /// The app at rest, with the machine's first wake already asked for.
    #[must_use]
    pub fn new(start: Start) -> App {
        let Start {
            mut login,
            paths,
            blocks,
            fonts,
            reduced_motion,
            greetd,
            power,
            timer,
            outbox,
            ending,
        } = start;
        let now = Instant::now();
        let first = login.start(now);
        let mut app = App {
            login,
            paths,
            theme: theme(),
            fonts: Some(fonts),
            painter: None,
            panels: Vec::new(),
            blocks,
            textures: HashMap::new(),
            offset: None,
            reduced: reduced_motion,
            dim: DimFade::default(),
            reveal: Reveal::new(&[], now),
            greetd,
            power,
            timer,
            outbox,
            ending,
        };
        let _ = app.carry(first);
        app
    }

    /// Carries out what the login left for the outside, in order. Returns
    /// whether the loop must end.
    fn carry(&mut self, effects: Vec<Effect>) -> bool {
        let mut exit = false;
        for effect in effects {
            match effect {
                Effect::Greetd(command) => {
                    // A command that cannot be sent is dropped here, and a
                    // secret's frame wipes itself; the machine's deadline
                    // reports the attempt.
                    if self.greetd.send(command).is_err() {
                        tracing::error!("greetd's worker is gone; the attempt will time out");
                    }
                }
                Effect::Power(power) => {
                    if self.power.send(power).is_err() {
                        self.outbox.post(Message::PowerFailed(power));
                    }
                }
                Effect::Remember(name) => system::remember(&self.paths, &name),
                Effect::WakeAt(at) => self.timer.at(at),
                Effect::Exit => {
                    self.ending.set(Ending::LoggedIn);
                    exit = true;
                }
            }
        }
        exit
    }

    fn panel_of(&self, surface: SurfaceId) -> Option<usize> {
        self.panels.iter().position(|p| p.surface == surface)
    }

    fn redraw_all(&self, ctl: &mut RuntimeCtl<'_>) {
        for panel in &self.panels {
            if let Some(mut surface) = ctl.surface(panel.surface) {
                surface.request_redraw();
            }
        }
    }

    /// The card moved: only its surface asks for the keyboard.
    fn move_keyboard(&self, change: Change, ctl: &mut RuntimeCtl<'_>) {
        if !change.moved() {
            return;
        }
        for panel in &self.panels {
            let keyboard = if Some(panel.output) == change.now {
                KeyboardInteractivity::Exclusive
            } else {
                KeyboardInteractivity::None
            };
            if let Some(mut surface) = ctl.surface(panel.surface) {
                surface.set_keyboard_interactivity(keyboard);
                surface.request_redraw();
            }
        }
    }

    /// A surface for an output that has none yet. Returns whether the
    /// output has one now.
    fn add_panel(&mut self, output: OutputId, primary: bool, ctl: &mut RuntimeCtl<'_>) -> bool {
        if self.panels.iter().any(|p| p.output == output) {
            return true;
        }
        let spec = LayerSpec {
            output: Some(output),
            namespace: NAMESPACE,
            layer: Layer::Overlay,
            anchor: Anchoring::Fill,
            size: (0, 0),
            exclusive_zone: -1,
            keyboard: if primary {
                KeyboardInteractivity::Exclusive
            } else {
                KeyboardInteractivity::None
            },
        };
        match ctl.create_layer_surface(spec) {
            Ok(surface) => {
                self.panels.push(Panel {
                    output,
                    surface,
                    tree: Tree::new(self.reduced, &self.theme),
                    pointer: Interaction::new(),
                    applied: None,
                    lift: 0.0,
                    drawn: false,
                });
                true
            }
            Err(error) => {
                tracing::error!(error = %chain(&error), "cannot create a surface for an output");
                if primary {
                    // The card has nowhere to be: better the restart loop
                    // than a screen that cannot be typed into.
                    self.ending.set(Ending::CannotDraw);
                    ctl.stop();
                }
                false
            }
        }
    }

    /// The painter, made on the first frame. `false` when it cannot be made:
    /// the loop is then stopping.
    fn ensure_painter(&mut self, cx: &mut FrameCx<'_>) -> bool {
        if self.painter.is_some() {
            return true;
        }
        let Some(fonts) = self.fonts.take() else {
            // It failed once and the loop is stopping.
            return false;
        };
        // The suite's own icons only: the painter then reads no desktop
        // setting and runs no program to find an icon theme.
        let made = Painter::with_icon_themes(
            cx.proc_address,
            self.theme.clone(),
            fonts,
            IconThemes::SuiteOnly,
        );
        match made {
            Ok(painter) => {
                self.painter = Some(painter);
                true
            }
            Err(error) => {
                tracing::error!(error = %chain(&error), "cannot create the painter; stopping");
                self.ending.set(Ending::CannotDraw);
                cx.stop();
                false
            }
        }
    }

    /// A pointer event on panel `index`: the tree's hover and press, a click
    /// on a control, and activity. Returns whether the tree looks different.
    fn pointer(&mut self, index: usize, ev: &InputEvent, now: Instant) -> (Vec<Effect>, bool) {
        let accounts = self.login.accounts();
        let Some(panel) = self.panels.get_mut(index) else {
            return (Vec::new(), false);
        };
        let before = panel.tree.highlight();
        let events = panel.pointer.pointer(&mut panel.tree, ev, now);
        let changed = !events.is_empty() || panel.tree.highlight() != before;
        let mut effects = Vec::new();
        for event in events {
            if let UiEvent::Click(key) = event {
                if let Some(hit) = Hit::of(key, accounts) {
                    effects.extend(self.login.press(hit, now));
                }
            }
        }
        match ev {
            InputEvent::PointerMotion { .. } | InputEvent::Axis { .. } => {
                effects.extend(self.login.pointer_moved(now));
            }
            InputEvent::PointerPress { .. } => effects.extend(self.login.pressed_nothing(now)),
            _ => {}
        }
        (effects, changed)
    }
}

impl Shell for App {
    type Message = Message;

    fn output(&mut self, ev: OutputEvent, ctl: &mut RuntimeCtl<'_>) {
        let now = Instant::now();
        let (change, effects) = match ev {
            OutputEvent::Added(info) | OutputEvent::Changed(info) => {
                let (change, effects) = self.login.output_changed(Screen::from(&info), now);
                // Waited for only when it has a surface that can answer.
                if self.add_panel(info.id, change.now == Some(info.id), ctl) {
                    self.reveal.output_added(info.id);
                }
                (change, effects)
            }
            OutputEvent::Removed(id) => {
                // The runtime destroyed the output's surface already.
                self.panels.retain(|p| p.output != id);
                self.reveal.output_removed(id);
                self.login.output_removed(id, now)
            }
        };
        if change.moved() {
            tracing::info!(?change, "the card's output changed");
        }
        self.move_keyboard(change, ctl);
        let exit = self.carry(effects);
        self.redraw_all(ctl);
        if exit {
            ctl.stop();
        }
    }

    fn frame(&mut self, cx: &mut FrameCx<'_>) {
        if !self.ensure_painter(cx) {
            return;
        }
        let now = cx.now;
        // Never a black frame over a field that still has text.
        let late = self.login.before_frame(now);
        if self.carry(late) {
            cx.stop();
        }
        let Some(index) = self.panel_of(cx.surface) else {
            return;
        };
        // The first frame comes from the configure; every later one from a
        // frame callback: the compositor showed the frame before.
        if let Some(panel) = self.panels.get_mut(index) {
            let first = !std::mem::replace(&mut panel.drawn, true);
            if !first {
                if let Some(after) = self.reveal.frame_done(panel.output, now) {
                    tracing::info!(
                        output = cx.output,
                        after_ms = after.as_millis(),
                        "the first frame callback of an output"
                    );
                }
            }
        }
        let shown = self.login.shown(now);
        let dimmed = shown.dimmed();
        let fade = Duration::from_millis(u64::from(self.theme.motion.slow));
        let dim = self.dim.level(dimmed, now, fade, self.reduced);
        let revealing = self.reveal.level(now, self.reduced);
        let clock = self
            .offset
            .filter(|_| !dimmed)
            .map(|offset| clock::text(SystemTime::now(), offset));
        let (size, dpr) = (cx.size, cx.scale as f32);
        let whole = Rect::whole(size);

        let App {
            login,
            theme,
            painter,
            panels,
            blocks,
            textures,
            reduced,
            ..
        } = self;
        let (Some(painter), Some(panel)) = (painter.as_mut(), panels.get_mut(index)) else {
            return;
        };
        let reduced = *reduced;
        let is_primary = shown.primary == Some(panel.output);
        let entering = matches!(shown.scene.phase, Phase::Entering);
        let shaking = is_primary && !reduced && shown.scene.shake_started.is_some();
        // After a login the card fades out, then the screen to black; the
        // session starts once it is black.
        let (card_fade, leaving) = match login.entering_since() {
            Some(began) if entering => exit_levels(began, now, reduced),
            _ => (1.0, 0.0),
        };
        // A failed start fades the screen back from the black it reached.
        let returning = match login.entering_ended() {
            Some((began, ended)) if !entering => return_level(began, ended, now, reduced),
            _ => 0.0,
        };
        let level = dim.max(revealing).max(leaving).max(returning);

        // Build the view when what it is made from changed; lay it out; and,
        // for the card, once more when its height asks for another lift.
        panel.tree.set_reduced_motion(reduced);
        for _ in 0..2 {
            let wanted = Applied {
                shown: shown.clone(),
                clock: clock.clone(),
                size,
                is_primary,
                lift: panel.lift,
            };
            if shaking || panel.applied.as_ref() != Some(&wanted) {
                let built = if is_primary {
                    let model = login.model(clock.as_ref(), reduced, now, panel.lift);
                    view::primary(theme, size, &shown.scene, &model)
                } else {
                    view::secondary(theme, size, clock.as_ref())
                };
                panel.tree.apply(built, now);
                panel.applied = Some(wanted);
            }
            panel.tree.layout_measured(size, |text, style, max| {
                painter.text().measure(text, style, max, dpr)
            });
            let lift = panel
                .tree
                .node_by_key(card_key())
                .map_or(0.0, |card| card_lift(panel.tree.rect(card).h));
            if lift == panel.lift {
                break;
            }
            panel.lift = lift;
        }
        if let Some(fault) = panel.tree.take_fault() {
            tracing::warn!(%fault, "layout fault");
        }

        painter.begin(size, dpr, cx.blur_available);
        if level >= 1.0 {
            painter.fill_rounded(whole, 0.0, BLACK);
        } else {
            let picture = match textures.get(cx.output) {
                Some(known) => *known,
                None => {
                    let made = block_for(blocks, cx.output).and_then(|block| {
                        let px = (u32::from(block.width()), u32::from(block.height()));
                        match painter.upload_rgba(block.pixels(), px.0, px.1) {
                            Ok(id) => Some((id, px)),
                            Err(error) => {
                                tracing::warn!(
                                    error = %chain(&error),
                                    "the backdrop was not uploaded; the gradient is drawn"
                                );
                                None
                            }
                        }
                    });
                    textures.insert(cx.output.to_owned(), made);
                    made
                }
            };
            paint_backdrop(painter, size, picture);
            if let Some(card) = panel.tree.node_by_key(card_key()) {
                paint_card(
                    painter,
                    size,
                    picture,
                    panel.tree.painted_rect(card, now),
                    theme.radius_lg,
                    panel.tree.effective_opacity(card, now) * card_fade,
                );
            }
            // The card's content fades with its box; the rest stays.
            panel.tree.paint_hiding(painter, now, &[card_key()]);
            painter.push_state();
            painter.opacity(card_fade);
            panel.tree.paint_node(painter, now, card_key());
            painter.pop_state();
            if level > 0.0 {
                painter.fill_rounded(whole, 0.0, BLACK.with_alpha(level));
            }
        }
        painter.end();

        // The whole surface takes the pointer: motion anywhere is activity.
        cx.ctl.set_input_region(&[whole]);
        // Until the fade in, or the fade back after a failed start, is over:
        // every frame asks for the next, so each output's first frame
        // callback is seen and the fade runs.
        if revealing > 0.0 || returning > 0.0 {
            cx.ctl.request_redraw();
        }
        // An output may never answer the callback asked for (it shows
        // nothing): the fade's start and end are drawn regardless, so the
        // screen is visible at the cap at the latest.
        if let Some(at) = self.reveal.next_deadline(now) {
            cx.ctl
                .redraw_after_forced(at.saturating_duration_since(now));
        }
        if level >= 1.0 {
            // Black until someone touches something, or the session starts.
            return;
        }
        let fading_out = entering && leaving < 1.0;
        if DimFade::wants_frame(dimmed, dim)
            || fading_out
            || shaking
            || panel.tree.is_animating(now)
        {
            cx.ctl.request_redraw();
        }
        if let Some(wait) = panel.tree.ambient_wait(now) {
            cx.ctl.redraw_after(wait);
        }
        if clock.is_some() {
            cx.ctl
                .redraw_after(clock::until_next_minute(SystemTime::now()));
        }
    }

    fn input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) {
        let now = Instant::now();
        let Some(index) = self.panel_of(ctl.id()) else {
            discard(ev);
            return;
        };
        let before = self.login.shown(now);
        let is_primary = self
            .panels
            .get(index)
            .is_some_and(|panel| before.primary == Some(panel.output));
        let mut looks_different = false;
        let effects = match ev {
            ev @ (InputEvent::Key { .. } | InputEvent::KeyRepeat { .. }) if is_primary => {
                self.login.key(ev, now)
            }
            ev @ InputEvent::FocusEnter { .. } if is_primary => {
                self.login.keyboard_entered(ev);
                Vec::new()
            }
            InputEvent::FocusLost if is_primary => self.login.keyboard_left(now),
            ev @ (InputEvent::PointerMotion { .. }
            | InputEvent::PointerPress { .. }
            | InputEvent::PointerRelease { .. }
            | InputEvent::PointerLeave
            | InputEvent::Axis { .. }) => {
                ctl.set_cursor(CursorShape::Default);
                let (effects, changed) = self.pointer(index, &ev, now);
                looks_different = changed;
                effects
            }
            // A key on a surface without the card, the input method's text,
            // the clipboard's: wiped unread.
            other => {
                discard(other);
                Vec::new()
            }
        };
        let exit = self.carry(effects);
        let after = self.login.shown(now);
        if after != before || looks_different {
            ctl.request_redraw();
        }
        // This call reaches one surface only; the others are told by a
        // message when what they show changed too.
        if after.dimmed() != before.dimmed() || (after != before && !is_primary) {
            self.outbox.post(Message::Refresh);
        }
        if exit {
            ctl.stop();
        }
    }

    fn message(&mut self, msg: Message, ctl: &mut RuntimeCtl<'_>) {
        let now = Instant::now();
        let effects = match msg {
            Message::Greetd(reply) => self.login.feed(Input::Greetd(reply), now),
            Message::PowerFailed(power) => self.login.feed(Input::PowerFailed(power), now),
            Message::Tick => self.login.feed(Input::Tick, now),
            Message::Clock(offset) => {
                self.offset = offset;
                Vec::new()
            }
            Message::Refresh => Vec::new(),
        };
        let exit = self.carry(effects);
        self.redraw_all(ctl);
        if exit {
            ctl.stop();
        }
    }
}

/// The handles of the workers the start made.
pub struct Workers {
    pub greetd: Sender<Command>,
    pub power: Sender<Power>,
    pub timer: Timer,
    /// Kept alive for as long as the app runs; `None`: no clock.
    pub clock: Option<clock::Worker>,
    /// What logind said it can do, or nothing in [`POWER_START_BOUND`].
    pub can: celestina_greetd::machine::PowerCan,
}

/// Starts the four workers, each posting to `outbox`, and waits (bounded) for
/// logind's first answer.
///
/// # Errors
///
/// The timer's thread could not be started: without it nothing dims and no
/// deadline fires, so the greeter must not go on.
pub fn start_workers(
    socket: Option<std::path::PathBuf>,
    outbox: &Outbox<Message>,
) -> std::io::Result<Workers> {
    let (can_tx, can_rx) = std::sync::mpsc::channel();
    let failed = outbox.clone();
    let power = power::spawn(power::connect, can_tx, move |power| {
        failed.post(Message::PowerFailed(power));
    });
    let replies = outbox.clone();
    let greetd = crate::greetd::spawn(socket, move |reply| replies.post(Message::Greetd(reply)));
    let ticks = outbox.clone();
    let timer = Timer::spawn(move || ticks.post(Message::Tick))?;
    let offsets = outbox.clone();
    let clock = match clock::spawn(move |offset| offsets.post(Message::Clock(offset))) {
        Ok(worker) => Some(worker),
        Err(error) => {
            tracing::warn!(%error, "no clock: its worker did not start");
            None
        }
    };
    let can = can_rx.recv_timeout(POWER_START_BOUND).unwrap_or_else(|_| {
        tracing::warn!("logind did not answer in time; no power button is drawn");
        celestina_greetd::machine::PowerCan::default()
    });
    Ok(Workers {
        greetd,
        power,
        timer,
        clock,
        can,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dimming_fades_in_and_the_wake_is_immediate() {
        let mut fade = DimFade::default();
        let slow = Duration::from_millis(350);
        let start = Instant::now();
        assert_eq!(fade.level(false, start, slow, false), 0.0);
        // The first dimmed frame starts the fade.
        assert_eq!(fade.level(true, start, slow, false), 0.0);
        let half = fade.level(true, start + slow / 2, slow, false);
        assert!((half - 0.5).abs() < 0.01, "{half}");
        assert_eq!(fade.level(true, start + slow, slow, false), 1.0);
        assert_eq!(fade.level(true, start + slow * 10, slow, false), 1.0);
        // Lit again: at once, and the next dimming starts from nothing.
        assert_eq!(fade.level(false, start + slow * 11, slow, false), 0.0);
        assert_eq!(fade.level(true, start + slow * 12, slow, false), 0.0);
    }

    #[test]
    fn the_dim_fade_asks_for_frames_until_black() {
        // The first dimmed frame has level 0 and must still ask for the next.
        assert!(DimFade::wants_frame(true, 0.0));
        assert!(DimFade::wants_frame(true, 0.97));
        assert!(!DimFade::wants_frame(true, 1.0));
        assert!(!DimFade::wants_frame(false, 0.0));
    }

    #[test]
    fn reduced_motion_dims_at_once() {
        let mut fade = DimFade::default();
        let now = Instant::now();
        assert_eq!(fade.level(true, now, Duration::from_millis(350), true), 1.0);
        let mut fade = DimFade::default();
        assert_eq!(fade.level(true, now, Duration::ZERO, false), 1.0);
    }

    #[test]
    fn the_shadow_is_the_token_shadow_under_the_card() {
        let card = Rect {
            x: 100.0,
            y: 200.0,
            w: 424.0,
            h: 300.0,
        };
        let (cast, sigma, layer) = shadow_rects(card);
        // `0 8px 48px`: eight px lower, no spread, a blur radius of 48.
        assert_eq!(
            (cast.x, cast.y, cast.w, cast.h),
            (100.0, 208.0, 424.0, 300.0)
        );
        assert_eq!(sigma, 24.0);
        // The layer holds three sigmas on every side of what is filled.
        assert_eq!(
            (layer.x, layer.y, layer.w, layer.h),
            (28.0, 136.0, 568.0, 444.0)
        );
        assert_eq!(color(DARK.shadow), Color(0, 0, 0, 166.0 / 255.0));
    }

    #[test]
    fn an_error_is_logged_with_its_sources() {
        let inner = std::io::Error::other("the socket is closed");
        let outer = power::PowerError::Bus(Box::new(zbus::Error::InputOutput(
            std::sync::Arc::new(inner),
        )));
        let text = chain(&outer);
        assert!(text.starts_with("cannot reach the system bus: "), "{text}");
        assert!(text.contains("the socket is closed"), "{text}");
    }

    #[test]
    fn the_namespace_and_the_variable_are_the_documented_ones() {
        assert_eq!(NAMESPACE, "celestina-greeter");
        assert_eq!(REDUCED_MOTION_VARIABLE, "CELESTINA_REDUCED_MOTION");
    }
}
