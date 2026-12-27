//! The control centre: the strip Pirita draws over a paused game on an
//! overlay layer surface. Its state machine is pure; the watcher's thread
//! feeds it [`Msg`]s and reads its [`Command`]s.

mod actions;
#[cfg(test)]
mod tests;

use std::process::Child;
use std::sync::mpsc::{self, Receiver, Sender as Commands};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use celestina_app::controls::{button, ButtonKind};
use celestina_app::{App, AppCx, Glide, Key, Sender, TickCx, UiEvent, View, ViewCx};
use celestina_app_overlay::{run_overlay, OverlaySpec};
use celestina_app_pieces::tile_selected;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::motion;
use celestina_ui::{view, Justify, ListKey};
use taffy::{AlignItems, JustifyContent};

use crate::copy;
use crate::pad::glyph::{self, Action};
pub use actions::{day_start, CloseCtx};
use pirita_io::pad::{self, Dir, InputDevice, LastInput, PadEvent, PadKind};
use pirita_io::watch::guide;
use pirita_io::watch::melibea::Client;
use pirita_io::watch::pause::PauseState;
use pirita_io::watch::session::Totals;

/// The layer-shell namespace the compositor's rules match.
pub const NAMESPACE: &str = "pirita-centre";
/// The strip's height. Token candidate.
pub const STRIP_HEIGHT: f32 = 292.0;
/// The gap between the strip and the output's bottom and sides. Token candidate.
pub const EDGE: f32 = 64.0;
/// The strip's corner radius. Token candidate.
pub const STRIP_RADIUS: f32 = 48.0;
/// The corner radius of a card in the strip. Token candidate.
pub const CARD_RADIUS: f32 = 28.0;
/// The game's cover. Token candidate.
pub const COVER: (f32, f32) = (112.0, 168.0);
/// The type sizes of the preview's strip, at a 1080p output. Token candidates.
const LABEL_SIZE: f32 = 20.0;
const HEADLINE_SIZE: f32 = 44.0;
const DETAIL_SIZE: f32 = 24.0;
const ACTION_SIZE: f32 = 28.0;
const BUTTON_SIZE: f32 = 26.0;
const BUTTON_HEIGHT: f32 = 64.0;
const CARD_ICON: f32 = 48.0;
const HINT_SIZE: f32 = 20.0;
/// A pad glyph's side in the strip's hint row.
const GLYPH_SIZE: f32 = 36.0;
/// The scale the strip rises from while it enters (the exit's, mirrored).
const ENTER_FROM: f32 = motion::EXIT_SHRINK;
/// How long after the strip starts leaving the surface is unmapped: the
/// universal exit, and a frame to finish it.
pub const HIDE_AFTER: Duration = Duration::from_millis(motion::EXIT_MS as u64 + 50);

const RESUME: &str = "pirita-centre-resume";
const CLOSE: &str = "pirita-centre-close";
const CONSOLE: &str = "pirita-centre-console";
const CANCEL: &str = "pirita-centre-cancel";
const CONFIRM: &str = "pirita-centre-confirm";

/// The three cards that take the focus, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Resume,
    Close,
    Console,
}

impl Card {
    const ORDER: [Card; 3] = [Card::Resume, Card::Close, Card::Console];

    pub fn key(self) -> Key {
        Key::named(match self {
            Card::Resume => RESUME,
            Card::Close => CLOSE,
            Card::Console => CONSOLE,
        })
    }

    fn of(key: Key) -> Option<Card> {
        Card::ORDER.into_iter().find(|card| card.key() == key)
    }

    fn step(self, side: Side) -> Card {
        let at = Card::ORDER
            .iter()
            .position(|card| *card == self)
            .unwrap_or(0);
        let to = match side {
            Side::Left => at.saturating_sub(1),
            Side::Right => (at + 1).min(Card::ORDER.len() - 1),
        };
        Card::ORDER[to]
    }
}

/// The two buttons of the "Cerrar el juego" dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    Cancel,
    Close,
}

impl Confirm {
    pub fn key(self) -> Key {
        Key::named(match self {
            Confirm::Cancel => CANCEL,
            Confirm::Close => CONFIRM,
        })
    }

    fn of(key: Key) -> Option<Confirm> {
        [Confirm::Cancel, Confirm::Close]
            .into_iter()
            .find(|button| button.key() == key)
    }

    fn other(self) -> Confirm {
        match self {
            Confirm::Cancel => Confirm::Close,
            Confirm::Close => Confirm::Cancel,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// What a key, a click or a gamepad button asks of the centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Move(Side),
    /// Enter or A on what has the focus.
    Accept,
    /// Escape or B.
    Back,
    Press(Press),
}

/// A control activated by key or click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Card(Card),
    Confirm(Confirm),
}

impl Press {
    fn of(key: Key) -> Option<Press> {
        Card::of(key)
            .map(Press::Card)
            .or_else(|| Confirm::of(key).map(Press::Confirm))
    }
}

/// What the centre asks the watcher to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Resume { window_id: Option<u64> },
    Close { window_id: Option<u64> },
    Console,
}

/// What the watcher's thread tells the centre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Paused {
        window_id: Option<u64>,
    },
    /// The game runs again: the strip leaves.
    Resumed,
    /// The leave has finished: unmap the surface.
    Hide,
    /// Play time, today and in all, with this session so far.
    Totals {
        today: u64,
        total: u64,
    },
    /// The session is over.
    Ended,
    Pad(PadKind, PadEvent),
}

/// What a state change asks of the surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    /// Map the surface with the focus on "Seguir".
    Show,
    Hide,
    Quit,
    Focus(Key),
    Run(Command),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Hidden,
    Shown,
    /// The strip is leaving; the surface is still mapped.
    Leaving,
}

/// The game the strip is about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub name: String,
    /// `"Juegos · Proton-CachyOS"`.
    pub detail: String,
    pub today: u64,
    pub total: u64,
}

#[derive(Clone, Debug)]
pub struct Model {
    facts: Facts,
    phase: Phase,
    window_id: Option<u64>,
    focus: Card,
    /// The dialog's focused button while it is open.
    confirm: Option<Confirm>,
    /// "Cerrar el juego" was confirmed: the game is on its way out.
    closing: bool,
    /// The entrance has started travelling (the second frame after showing).
    entered: bool,
    frames: u8,
    /// The device whose glyphs the hint row shows.
    input: LastInput,
}

impl Model {
    pub fn new(facts: Facts) -> Self {
        Self {
            facts,
            phase: Phase::Hidden,
            window_id: None,
            focus: Card::Resume,
            confirm: None,
            closing: false,
            entered: false,
            frames: 0,
            input: LastInput::default(),
        }
    }

    pub fn message(&mut self, msg: Msg) -> Effect {
        match msg {
            Msg::Paused { window_id } => self.paused(window_id),
            Msg::Resumed => {
                if self.phase == Phase::Shown {
                    self.phase = Phase::Leaving;
                    self.confirm = None;
                }
                Effect::None
            }
            Msg::Hide => {
                if self.phase == Phase::Leaving {
                    self.phase = Phase::Hidden;
                    return Effect::Hide;
                }
                Effect::None
            }
            Msg::Totals { today, total } => {
                self.facts.today = today;
                self.facts.total = total;
                Effect::None
            }
            Msg::Ended => {
                self.phase = Phase::Hidden;
                Effect::Quit
            }
            Msg::Pad(kind, event) => {
                self.input.note(InputDevice::Pad(kind));
                self.pad_event(event)
            }
        }
    }

    fn pad_event(&mut self, event: PadEvent) -> Effect {
        match event {
            PadEvent::Nav(Dir::Left) => self.handle(Input::Move(Side::Left)),
            PadEvent::Nav(Dir::Right) => self.handle(Input::Move(Side::Right)),
            PadEvent::Accept => self.handle(Input::Accept),
            PadEvent::Back => self.handle(Input::Back),
            _ => Effect::None,
        }
    }

    /// A key or pointer event: the hint row goes back to key chips.
    pub fn keys_used(&mut self) -> bool {
        self.input.note(InputDevice::Keys)
    }

    fn paused(&mut self, window_id: Option<u64>) -> Effect {
        self.window_id = window_id;
        if self.phase == Phase::Shown {
            return Effect::None;
        }
        self.phase = Phase::Shown;
        self.focus = Card::Resume;
        self.confirm = None;
        self.closing = false;
        self.entered = false;
        self.frames = 0;
        Effect::Show
    }

    /// The node that has the toolkit's focus, which Tab and the pointer
    /// move without the model's say.
    pub fn sync_focus(&mut self, focused: Option<Key>) {
        let Some(key) = focused else {
            return;
        };
        match self.confirm {
            Some(_) => {
                if let Some(button) = Confirm::of(key) {
                    self.confirm = Some(button);
                }
            }
            None => {
                if let Some(card) = Card::of(key) {
                    self.focus = card;
                }
            }
        }
    }

    pub fn handle(&mut self, input: Input) -> Effect {
        if self.phase != Phase::Shown {
            return Effect::None;
        }
        match (input, self.confirm) {
            (Input::Move(_), Some(button)) => {
                self.confirm = Some(button.other());
                Effect::Focus(button.other().key())
            }
            (Input::Move(side), None) => {
                let to = self.focus.step(side);
                if to == self.focus {
                    return Effect::None;
                }
                self.focus = to;
                Effect::Focus(to.key())
            }
            (Input::Accept, Some(button)) => self.confirmed(button),
            (Input::Accept, None) => self.pressed(self.focus),
            (Input::Back, Some(_)) => self.dismiss(),
            (Input::Back, None) => self.pressed(Card::Resume),
            (Input::Press(Press::Confirm(button)), Some(_)) => self.confirmed(button),
            (Input::Press(Press::Card(card)), None) => self.pressed(card),
            (Input::Press(_), _) => Effect::None,
        }
    }

    /// Escape or a click outside the dialog.
    pub fn dismiss(&mut self) -> Effect {
        if self.confirm.take().is_some() {
            return Effect::Focus(Card::Close.key());
        }
        Effect::None
    }

    fn pressed(&mut self, card: Card) -> Effect {
        match card {
            Card::Resume if !self.closing => Effect::Run(Command::Resume {
                window_id: self.window_id,
            }),
            Card::Close if !self.closing => {
                self.confirm = Some(Confirm::Cancel);
                Effect::None
            }
            Card::Console => Effect::Run(Command::Console),
            _ => Effect::None,
        }
    }

    fn confirmed(&mut self, button: Confirm) -> Effect {
        self.confirm = None;
        match button {
            Confirm::Cancel => Effect::Focus(Card::Close.key()),
            Confirm::Close => {
                self.closing = true;
                Effect::Run(Command::Close {
                    window_id: self.window_id,
                })
            }
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn confirm(&self) -> Option<Confirm> {
        self.confirm
    }

    /// Counts the frames since showing: the entrance starts travelling on
    /// the second, once the first has drawn the strip at rest.
    fn tick(&mut self) -> bool {
        if self.phase != Phase::Shown || self.entered {
            return false;
        }
        if self.frames == 0 {
            self.frames = 1;
        } else {
            self.entered = true;
        }
        true
    }
}

/// Turns the pause state the watcher reads into the centre's messages.
#[derive(Debug, Default)]
pub struct Publisher {
    shown: bool,
    window_id: Option<u64>,
    hide_at: Option<Instant>,
}

impl Publisher {
    /// The messages `state` calls for at `now`; `Hide` follows `Resumed`
    /// after [`HIDE_AFTER`].
    pub fn update(&mut self, state: PauseState, now: Instant) -> Vec<Msg> {
        match state {
            PauseState::Paused { window_id } => {
                self.hide_at = None;
                if self.shown && self.window_id == window_id {
                    return Vec::new();
                }
                self.shown = true;
                self.window_id = window_id;
                vec![Msg::Paused { window_id }]
            }
            PauseState::Running => {
                if self.shown {
                    self.shown = false;
                    self.window_id = None;
                    self.hide_at = Some(now + HIDE_AFTER);
                    return vec![Msg::Resumed];
                }
                if self.hide_at.is_some_and(|at| now >= at) {
                    self.hide_at = None;
                    return vec![Msg::Hide];
                }
                Vec::new()
            }
        }
    }

    pub fn is_shown(&self) -> bool {
        self.shown
    }
}

/// The app on the overlay surface.
pub struct Centre {
    model: Model,
    commands: Commands<Command>,
}

impl Centre {
    pub fn new(facts: Facts, commands: Commands<Command>) -> Self {
        Self {
            model: Model::new(facts),
            commands,
        }
    }

    fn run(&mut self, effect: Effect, cx: &mut AppCx<'_>) {
        match effect {
            Effect::None => {}
            Effect::Show => {
                cx.show_window();
                cx.focus(Card::Resume.key());
            }
            Effect::Hide => cx.hide_window(),
            Effect::Quit => cx.quit(),
            Effect::Focus(key) => cx.focus(key),
            Effect::Run(command) => {
                if self.commands.send(command).is_err() {
                    eprintln!("pirita: the watcher no longer takes commands");
                }
            }
        }
        cx.redraw();
    }

    fn apply(&mut self, input: Input, cx: &mut AppCx<'_>) {
        self.model.sync_focus(cx.focused());
        let effect = self.model.handle(input);
        self.run(effect, cx);
    }
}

impl App for Centre {
    type Message = Msg;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        strip_view(&self.model, cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if matches!(
            ev,
            UiEvent::Key(..) | UiEvent::Escape | UiEvent::Activate(_) | UiEvent::Click(_)
        ) && self.model.keys_used()
        {
            cx.redraw();
        }
        let input = match ev {
            UiEvent::Activate(key) | UiEvent::Click(key) => match Press::of(key) {
                Some(press) => Input::Press(press),
                None => return,
            },
            UiEvent::Escape => Input::Back,
            UiEvent::Key(_, ListKey::Left, _) => Input::Move(Side::Left),
            UiEvent::Key(_, ListKey::Right, _) => Input::Move(Side::Right),
            _ => return,
        };
        self.apply(input, cx);
    }

    fn message(&mut self, msg: Msg, cx: &mut AppCx<'_>) {
        if let Msg::Pad(..) = msg {
            self.model.sync_focus(cx.focused());
        }
        let effect = self.model.message(msg);
        self.run(effect, cx);
    }

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn close_requested(&mut self, _cx: &mut AppCx<'_>) {}

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        if self.model.tick() {
            cx.redraw();
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        dialog_view(&self.model, cx)
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        let effect = self.model.dismiss();
        self.run(effect, cx);
    }
}

fn text(key: &str, words: &str, size: f32, weight: Weight, role: Role, cx: &ViewCx<'_>) -> View {
    view::text(
        Key::named(key),
        words,
        TextStyle {
            size: (size * cx.text_scale).round(),
            weight,
            tabular: false,
            role,
        },
    )
}

fn centred(mut node: View) -> View {
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    node
}

/// How round the person wants corners, against the strip's own radii.
fn roundness(cx: &ViewCx<'_>) -> f32 {
    // style: allow the default radius is the base of the ratio
    cx.theme.metrics.radius.window / celestina_tokens::generated::radius::WINDOW
}

/// `card` as drawn while it has the focus: the accent wash and outline.
fn marked(model: &Model, card: Card, view: View, cx: &ViewCx<'_>) -> View {
    if model.focus == card {
        tile_selected(view, cx.theme)
    } else {
        view
    }
}

fn strip_view(model: &Model, cx: &ViewCx<'_>) -> View {
    let root = view::col(Key::named("pirita-centre-root")).size(cx.size.0, cx.size.1);
    if model.phase != Phase::Shown {
        return root;
    }
    let target = if model.entered { 1.0 } else { 0.0 };
    let travel = cx.glide(
        Key::named("pirita-centre-enter"),
        0,
        target,
        Glide::standard(Duration::from_millis(u64::from(motion::SLOW_MS))),
    );
    // Reduced motion fades only: no scale.
    let scale = if cx.reduced_motion {
        1.0
    } else {
        ENTER_FROM + (1.0 - ENTER_FROM) * travel
    };
    let mut strip = view::row(Key::named("pirita-centre-strip"))
        .radius(STRIP_RADIUS * roundness(cx))
        .glass_plate()
        .fill(Role::Card)
        .stroke(Role::Divider)
        .padding(cx.theme.spacing.xxxl)
        .gap(cx.theme.spacing.xxl)
        .children([
            marked(model, Card::Resume, game_card(model, cx), cx),
            time_card(model, cx),
            marked(
                model,
                Card::Close,
                action_card(Card::Close, "power", copy::CENTRE_CLOSE_GAME, cx),
                cx,
            ),
            marked(
                model,
                Card::Console,
                action_card(Card::Console, "gamepad-2", copy::CENTRE_GO_TO_PIRITA, cx),
                cx,
            ),
        ])
        .fades_in()
        .opacity_now(travel)
        .zoom(scale);
    strip.style.align_items = AlignItems::STRETCH;
    // Larger words make the strip taller.
    strip.style.min_size.height = taffy::LengthPercentageAuto::length(STRIP_HEIGHT);
    let mut root = root
        .fill(Role::Scrim)
        .padding_sides(0.0, EDGE, EDGE)
        .child(hints(model, cx))
        .child(strip);
    root.style.justify_content = JustifyContent::FLEX_END;
    root
}

fn game_card(model: &Model, cx: &ViewCx<'_>) -> View {
    let cover = centred(
        view::col(Key::named("pirita-centre-cover"))
            .size(COVER.0, COVER.1)
            .radius(cx.theme.metrics.radius.md)
            .fill(Role::Canvas),
    )
    .child(
        view::icon(
            Key::named("pirita-centre-cover-icon"),
            "gamepad-2",
            CARD_ICON,
        )
        .tint(Role::TextFaint),
    );
    let resume = {
        let mut node = view::row(Card::Resume.key())
            .height(BUTTON_HEIGHT)
            .radius(BUTTON_HEIGHT / 2.0)
            .fill(Role::Accent)
            .padding_xy(cx.theme.spacing.xxxl, 0.0)
            .gap(cx.theme.spacing.md)
            .interactive()
            .focusable()
            .children([
                view::icon(
                    Key::named("pirita-centre-resume-icon"),
                    "media-play-fill",
                    BUTTON_SIZE,
                )
                .tint(Role::AccentInk),
                text(
                    "pirita-centre-resume-text",
                    copy::CENTRE_RESUME,
                    BUTTON_SIZE,
                    Weight::Semibold,
                    Role::AccentInk,
                    cx,
                ),
            ]);
        node.style.align_items = AlignItems::CENTER;
        node.style.align_self = Some(AlignItems::FLEX_START);
        node.style.margin.top = taffy::LengthPercentageAuto::length(cx.theme.spacing.sm);
        node
    };
    let details = view::col(Key::named("pirita-centre-game-text"))
        .gap(cx.theme.spacing.xs)
        .children([
            text(
                "pirita-centre-paused",
                copy::CENTRE_PAUSED,
                LABEL_SIZE,
                Weight::Semibold,
                Role::TextLo,
                cx,
            ),
            text(
                "pirita-centre-name",
                &model.facts.name,
                HEADLINE_SIZE,
                Weight::Semibold,
                Role::TextHi,
                cx,
            ),
            text(
                "pirita-centre-detail",
                &model.facts.detail,
                DETAIL_SIZE,
                Weight::Regular,
                Role::TextLo,
                cx,
            ),
            resume,
        ]);
    let mut card = view::row(Key::named("pirita-centre-game"))
        .radius(CARD_RADIUS * roundness(cx))
        .fill(Role::ControlFill)
        .padding(cx.theme.spacing.xxl)
        .gap(cx.theme.spacing.xxl)
        .children([cover, details]);
    card.style.align_items = AlignItems::CENTER;
    card
}

fn time_card(model: &Model, cx: &ViewCx<'_>) -> View {
    let mut card = view::col(Key::named("pirita-centre-time"))
        .grow()
        .radius(CARD_RADIUS * roundness(cx))
        .fill(Role::ControlFill)
        .padding(cx.theme.spacing.xxl)
        .gap(cx.theme.spacing.xs)
        .children([
            text(
                "pirita-centre-time-label",
                copy::CENTRE_TIME,
                LABEL_SIZE,
                Weight::Semibold,
                Role::TextLo,
                cx,
            ),
            text(
                "pirita-centre-time-today",
                &copy::duration_long(model.facts.today),
                HEADLINE_SIZE,
                Weight::Semibold,
                Role::TextHi,
                cx,
            ),
            text(
                "pirita-centre-time-total",
                &copy::centre_today_total(model.facts.total),
                DETAIL_SIZE,
                Weight::Regular,
                Role::TextLo,
                cx,
            ),
        ]);
    card.style.justify_content = JustifyContent::CENTER;
    card
}

fn action_card(card: Card, icon: &'static str, label: &str, cx: &ViewCx<'_>) -> View {
    let mut node = centred(
        view::col(card.key())
            .grow()
            .radius(CARD_RADIUS * roundness(cx))
            .fill(Role::ControlFill)
            .gap(cx.theme.spacing.md)
            .interactive()
            .focusable(),
    )
    .children([
        view::icon(
            Key::named(&format!("{}-icon", key_name(card))),
            icon,
            CARD_ICON,
        )
        .tint(Role::TextHi),
        text(
            &format!("{}-text", key_name(card)),
            label,
            ACTION_SIZE,
            Weight::Semibold,
            Role::TextHi,
            cx,
        ),
    ]);
    node.style.flex_basis = taffy::Dimension::length(0.0);
    node
}

fn key_name(card: Card) -> &'static str {
    match card {
        Card::Resume => RESUME,
        Card::Close => CLOSE,
        Card::Console => CONSOLE,
    }
}

/// The key hints along the top edge, as the preview has them.
fn hints(model: &Model, cx: &ViewCx<'_>) -> View {
    let cap = |id: &str, label: &str| {
        let mut cap = view::row(Key::named(id))
            .radius(cx.theme.metrics.radius.sm)
            .fill(Role::ControlFill)
            .padding_xy(cx.theme.spacing.md, cx.theme.spacing.xs);
        cap.style.align_items = AlignItems::CENTER;
        cap.child(text(
            &format!("{id}-text"),
            label,
            HINT_SIZE,
            Weight::Semibold,
            Role::TextHi,
            cx,
        ))
    };
    let hint = |id: &str, caps: Vec<View>, words: &str| {
        let mut row = view::row(Key::named(id))
            .gap(cx.theme.spacing.sm)
            .children(caps);
        row.style.align_items = AlignItems::CENTER;
        row.child(text(
            &format!("{id}-words"),
            words,
            HINT_SIZE,
            Weight::Regular,
            Role::TextLo,
            cx,
        ))
    };
    let spacer = view::row(Key::named("pirita-centre-hints-gap")).grow();
    let pad = glyph::pad_of(model.input.device());
    let hint_of = |id: &str, action: Action, keys: Vec<View>, words: &str| match pad {
        Some(kind) => {
            let mut row =
                view::row(Key::named(id))
                    .gap(cx.theme.spacing.sm)
                    .child(glyph::glyph_view(
                        Key::named(&format!("{id}-glyph")),
                        glyph::glyph(kind, action),
                        GLYPH_SIZE,
                        Role::TextHi,
                        0,
                    ));
            row.style.align_items = AlignItems::CENTER;
            row.child(text(
                &format!("{id}-words"),
                words,
                HINT_SIZE,
                Weight::Regular,
                Role::TextLo,
                cx,
            ))
        }
        None => hint(id, keys, words),
    };
    let mut row = view::row(Key::named("pirita-centre-hints"))
        .width((cx.size.0 - 2.0 * EDGE).max(0.0))
        .gap(cx.theme.spacing.xxxl)
        .absolute(EDGE, EDGE)
        .opacity_now(glyph::bar_opacity(
            cx,
            Key::named("pirita-centre-hints-fade"),
            &model.input,
        ))
        .children([
            hint_of(
                "pirita-centre-hint-move",
                Action::Move,
                vec![
                    cap("pirita-centre-key-left", copy::CENTRE_KEY_LEFT),
                    cap("pirita-centre-key-right", copy::CENTRE_KEY_RIGHT),
                ],
                copy::CENTRE_HINT_MOVE,
            ),
            hint_of(
                "pirita-centre-hint-pick",
                Action::Accept,
                vec![cap("pirita-centre-key-enter", copy::CENTRE_KEY_ENTER)],
                copy::CENTRE_HINT_PICK,
            ),
            hint_of(
                "pirita-centre-hint-resume",
                Action::Back,
                vec![cap("pirita-centre-key-escape", copy::CENTRE_KEY_ESCAPE)],
                copy::CENTRE_HINT_RESUME,
            ),
            spacer,
            text(
                "pirita-centre-frozen",
                copy::CENTRE_FROZEN_NOTE,
                HINT_SIZE,
                Weight::Regular,
                Role::TextLo,
                cx,
            ),
        ]);
    row.style.align_items = AlignItems::CENTER;
    row
}

fn dialog_view(model: &Model, cx: &ViewCx<'_>) -> Option<View> {
    model.confirm?;
    let room = (celestina_tokens::generated::control::DIALOG_WIDTH
        .min((cx.size.0 - 2.0 * cx.theme.spacing.lg).max(0.0))
        - 2.0 * cx.theme.spacing.lg)
        .max(0.0);
    let question = view::text(
        Key::named("pirita-centre-question"),
        &copy::centre_close_question(&model.facts.name),
        TextStyle {
            size: cx.theme.type_scale.body,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        },
    )
    .max_width(room);
    let mut buttons = view::row(Key::named("pirita-centre-buttons"))
        .gap(cx.theme.spacing.sm)
        .justify(Justify::End)
        .children([
            button(
                Confirm::Cancel.key(),
                copy::CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            ),
            button(
                Confirm::Close.key(),
                copy::CENTRE_CLOSE_GAME,
                ButtonKind::Destructive,
                true,
                cx,
            ),
        ]);
    buttons.style.justify_content = JustifyContent::FLEX_END;
    Some(
        view::col(Key::named("pirita-centre-dialog"))
            .gap(cx.theme.spacing.md)
            .children([question, buttons]),
    )
}

/// What the watcher's thread owns while the centre runs.
struct Worker {
    child: Child,
    token: String,
    close: CloseCtx,
    base: Totals,
    started: u64,
    commands: Receiver<Command>,
}

impl Worker {
    fn follow(self, post: impl Fn(Msg) -> bool + 'static) -> Duration {
        let marker = super::state::Marker::new(
            celestina_core::xdg::runtime_dir().ok().as_deref(),
            &self.close.program,
        );
        let mut bridge = Bridge {
            post: Box::new(post),
            commands: self.commands,
            close: self.close,
            base: self.base,
            started: self.started,
            publisher: Publisher::default(),
            closing: false,
            marker,
        };
        super::follow(self.child, &self.token, &mut bridge)
    }
}

/// The watcher loop's side of the centre: it publishes the pause state and
/// carries out the centre's commands.
pub struct Bridge {
    post: Box<dyn Fn(Msg) -> bool>,
    commands: Receiver<Command>,
    close: CloseCtx,
    base: Totals,
    started: u64,
    publisher: Publisher,
    closing: bool,
    /// What the window reads to badge the program; removed with the bridge.
    marker: super::state::Marker,
}

impl Bridge {
    pub fn publish(&mut self, state: PauseState, paused: Duration, now: Instant) {
        self.marker.set(match state {
            PauseState::Running => super::state::LiveState::Running,
            PauseState::Paused { window_id } => super::state::LiveState::Paused { window_id },
        });
        let was_shown = self.publisher.is_shown();
        let messages = self.publisher.update(state, now);
        if !was_shown && self.publisher.is_shown() {
            let played = pirita_io::watch::session::unix_now()
                .saturating_sub(self.started)
                .saturating_sub(paused.as_secs());
            (self.post)(Msg::Totals {
                today: self.base.today.saturating_add(played),
                total: self.base.total.saturating_add(played),
            });
        }
        for msg in messages {
            (self.post)(msg);
        }
    }

    pub fn ended(&self) {
        (self.post)(Msg::Ended);
    }

    /// Carries out what the centre asked since the last call. Returns
    /// whether the pause state may have changed.
    pub fn commands(&mut self, client: Option<&Client>, token: &str) -> bool {
        let mut resumed = false;
        // The window's console mode asks through files, as the buttons here do.
        if self.marker.take(super::state::Ask::Resume) {
            // A game that already runs has nothing to resume.
            if let PauseState::Paused { window_id } = self.marker.pause_state() {
                if let Some(client) = client {
                    if let Err(error) = client.send(melibea_client::Request::Resume { window_id }) {
                        eprintln!("pirita: resume: {error}");
                    }
                }
                resumed = true;
            }
        }
        if self.marker.take(super::state::Ask::Close) {
            let state = self.marker.pause_state();
            self.close_game(client, token, state);
        }
        while let Ok(command) = self.commands.try_recv() {
            match command {
                Command::Resume { window_id } => {
                    if let Some(client) = client {
                        if let Err(error) = client.send(guide::on_press(window_id)) {
                            eprintln!("pirita: resume: {error}");
                        }
                    }
                    resumed = true;
                }
                Command::Close { window_id } => {
                    self.close_game(client, token, PauseState::Paused { window_id });
                }
                Command::Console => match std::env::current_exe() {
                    Ok(exe) => {
                        if let Err(error) = actions::open_console(&exe) {
                            eprintln!("pirita: console mode: {error}");
                        }
                    }
                    Err(error) => eprintln!("pirita: console mode: {error}"),
                },
            }
        }
        resumed
    }

    fn close_game(&mut self, client: Option<&Client>, token: &str, state: PauseState) {
        if self.closing {
            return;
        }
        self.closing = true;
        let (ctx, client, token) = (self.close.clone(), client.cloned(), token.to_owned());
        let spawned = std::thread::Builder::new()
            .name("pirita-close".into())
            .spawn(move || actions::close_game(&ctx, &token, client.as_ref(), state));
        if let Err(error) = spawned {
            eprintln!("pirita: cannot close the game: {error}");
            self.closing = false;
        }
    }
}

/// What the centre needs from `watch`.
pub struct Job {
    pub token: String,
    pub close: CloseCtx,
    pub facts: Facts,
    pub base: Totals,
    pub started: u64,
}

/// Follows `child` with the centre on the main thread and the watcher loop
/// on a worker; without a Wayland session the loop runs here, centreless.
/// Returns the time the game spent frozen.
pub fn run(child: Child, job: Job) -> Duration {
    let (command_tx, command_rx) = mpsc::channel();
    let (result_tx, result_rx) = mpsc::channel();
    let slot = Arc::new(Mutex::new(Some(Worker {
        child,
        token: job.token,
        close: job.close,
        base: job.base,
        started: job.started,
        commands: command_rx,
    })));
    let spec = OverlaySpec {
        namespace: NAMESPACE,
        shortcuts: Vec::new(),
        exit_after: None,
        metrics: false,
    };
    let for_setup = Arc::clone(&slot);
    let outcome = run_overlay(Centre::new(job.facts, command_tx), spec, move |sender| {
        let Some(worker) = take(&for_setup) else {
            return;
        };
        // A failed spawn drops its closure, so the worker rides in a cell the setup can reclaim.
        let cell = Arc::new(Mutex::new(Some(worker)));
        let for_thread = Arc::clone(&cell);
        let ender = sender.clone();
        let spawned = std::thread::Builder::new()
            .name("pirita-follow".into())
            .spawn(move || {
                let Some(worker) = take(&for_thread) else {
                    return;
                };
                let _pad = start_pad(sender.clone());
                let paused = worker.follow(move |msg| sender.send(msg).is_ok());
                // The main thread may have stopped waiting.
                let _ = result_tx.send(paused);
            });
        if let Err(error) = spawned {
            eprintln!("pirita: cannot follow the game: {error}");
            // Back in the slot, `run` follows the game in line once the overlay quits.
            if let Some(worker) = take(&cell) {
                *for_setup.lock().unwrap_or_else(PoisonError::into_inner) = Some(worker);
            }
            let _ = ender.send(Msg::Ended);
        }
    });
    if let Err(error) = outcome {
        eprintln!("pirita: no control centre: {error}");
    }
    match take(&slot) {
        // The overlay never started: follow the game without it.
        Some(worker) => worker.follow(|_| false),
        None => result_rx.recv().unwrap_or(Duration::ZERO),
    }
}

fn take(slot: &Mutex<Option<Worker>>) -> Option<Worker> {
    slot.lock().unwrap_or_else(PoisonError::into_inner).take()
}

/// Gamepad navigation for the strip; Guide stays with the Guide thread.
fn start_pad(sender: Sender<Msg>) -> pad::PadHandle {
    pad::spawn(move |kind, event| {
        event == PadEvent::Guide || sender.send(Msg::Pad(kind, event)).is_ok()
    })
}
