//! The login screen as a `celestina_ui::View` tree (greeter design §5.6,
//! variant B of the approved preview): the clock at the top, the card with the
//! avatar, the password field and the status lines, and the power row at the
//! bottom. Pure functions of the machine's [`Scene`] and the few facts the
//! view needs besides ([`ScreenModel`]).
//!
//! The password never reaches this module: the model carries the field's
//! [`SecretFieldState`], never the text, and the field draws one dot per typed
//! character up to `MAX_SECRET_DOTS` (CEL-I-040, the author's choice of
//! 2026-12-03, which replaced design §11's twelve fixed dots).
//!
//! Colours, radii and type sizes come from `Theme` and `celestina-tokens`;
//! the numbers that have no token (the card is 424 wide, the field 360 by 52)
//! are the design's §5.6 and are named constants here. The recipe of the card
//! follows the polkit prompt's (`celestina/src/polkit/view.rs`), written again
//! here because the greeter does not depend on the shell's product code.
//!
//! What the view does not paint: the backdrop and its 60 % scrim
//! ([`crate::backdrop`]) lie under it and the root is transparent; the card's
//! translucent fill ([`CARD_FILL`]) and its shadow are painted by the app
//! under the tree, at the card's rectangle, because no `Role` names that
//! fill and a `View` has no shadow; and the black of the dimmed screen is the
//! app's too.
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use celestina_greetd::machine::{Line, Phase, Power, PowerCan, Scene, SHAKE};
use celestina_greetd::sessions::Session;
use celestina_greetd::users::{initial, Account};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::{border, control, size, Rgba, DARK};
use celestina_ui::{view, Key, Plate, SecretFieldState, View, WaveShape};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto, Position};

use crate::copy;

/// The card's width, logical px (design §5.6).
pub const CARD_W: f32 = 424.0;
/// The field's width (design §5.6).
pub const FIELD_W: f32 = 360.0;
/// The avatar's diameter (design §5.6).
const AVATAR: f32 = 88.0;
/// The initial inside the avatar, the preview's size.
const AVATAR_INITIAL: f32 = 34.0;
/// The small avatar of a user capsule.
const AVATAR_SMALL: f32 = 24.0;
/// The initial inside the small avatar.
const AVATAR_SMALL_INITIAL: f32 = 12.0;
/// How far below the output's top edge the clock starts (design §5.6).
const CLOCK_TOP: f32 = 72.0;
/// How far above the output's bottom edge the power row ends (design §5.6).
const POWER_BOTTOM: f32 = 72.0;
/// The most other accounts the selector draws; the card is 424 wide.
pub const MAX_OTHER_USERS: usize = 8;
/// The gap between the lines of the status block.
const LINE_GAP: f32 = 6.0;
/// The progress piece shown while greetd checks: width and height.
const PROGRESS: (f32, f32) = (32.0, 16.0);
/// The progress piece's wave height.
const PROGRESS_WAVE: f32 = 6.0;

/// The card's fill: the token `surface`, translucent, so the backdrop under
/// the scrim shows through it faintly (design §5.6). The app paints it.
pub const CARD_FILL: Rgba = DARK.surface;
/// How far above the output's exact centre the card's centre sits, as a share
/// of the card's own height (the approved preview).
const CARD_LIFT: f32 = 0.06;

/// The semantic icons the screen draws, all in `celestina-style/icons`.
pub const ICONS: [&str; 5] = ["arrow-right", "circle-alert", "moon", "power", "rotate-ccw"];

/// The clock and the date, already formatted by the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockText {
    /// The time, `HH:MM`.
    pub time: String,
    /// The date line, from [`copy::date`].
    pub date: String,
}

/// A control the keyboard or the pointer can act on; the keys of the view's
/// pressable nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// The password field.
    Field,
    /// The round enter button at the field's end.
    Enter,
    /// The capsule of the account at this index of the account list.
    User(usize),
    /// The session capsule.
    Session,
    /// One of the power capsules.
    Power(Power),
}

impl Hit {
    /// The key of the node that carries this control.
    #[must_use]
    pub fn key(self) -> Key {
        match self {
            Hit::Field => Key::named("greeter-field"),
            Hit::Enter => Key::named("greeter-enter"),
            Hit::User(index) => Key::indexed("greeter-user", index as u64),
            Hit::Session => Key::named("greeter-session"),
            Hit::Power(Power::Suspend) => Key::named("greeter-suspend"),
            Hit::Power(Power::Reboot) => Key::named("greeter-reboot"),
            Hit::Power(Power::PowerOff) => Key::named("greeter-power-off"),
        }
    }

    /// The control a pressed or hovered node `key` carries, if it is one; the
    /// accounts the view may have drawn are `0..accounts`.
    #[must_use]
    pub fn of(key: Key, accounts: usize) -> Option<Hit> {
        let fixed = [
            Hit::Field,
            Hit::Enter,
            Hit::Session,
            Hit::Power(Power::Suspend),
            Hit::Power(Power::Reboot),
            Hit::Power(Power::PowerOff),
        ];
        fixed
            .into_iter()
            .find(|hit| hit.key() == key)
            .or_else(|| (0..accounts).map(Hit::User).find(|hit| hit.key() == key))
    }
}

/// What the view needs besides the machine's scene.
#[derive(Clone, Copy, Debug)]
pub struct ScreenModel<'a> {
    /// The human accounts, in the order the machine indexes them.
    pub accounts: &'a [Account],
    /// The sessions, in the order the machine indexes them.
    pub sessions: &'a [Session],
    /// What logind can do; a capsule it cannot do is not drawn.
    pub can: PowerCan,
    /// The clock and the date; `None` draws neither.
    pub clock: Option<&'a ClockText>,
    /// What the field shows: empty, or how many dots. Never the text.
    pub field: SecretFieldState,
    /// The control with the keyboard focus ring. `None` draws no ring: typing
    /// goes to the field and the dots show it. `Some(Hit::Field)` rings the
    /// field (Tab walked back to it).
    pub focus: Option<Hit>,
    /// Drops the shake and keeps the progress piece still.
    pub reduced_motion: bool,
    /// The frame's time, for the shake.
    pub now: Instant,
    /// How far the card is raised above the centre, logical px: what
    /// [`card_lift`] gives for the height the card was last laid out with
    /// (0.0 before the first layout). A layout cannot say "a share of my own
    /// height", so the app lays out, reads the card's height and lays out
    /// again when the lift it used is not the one that height asks for.
    pub card_lift: f32,
}

/// The lift of a card `height` logical px tall, in whole px.
#[must_use]
pub fn card_lift(height: f32) -> f32 {
    if height.is_finite() && height > 0.0 {
        (height * CARD_LIFT).round()
    } else {
        0.0
    }
}

/// The surface: the root of the view.
#[must_use]
pub fn surface_key() -> Key {
    Key::named("greeter-surface")
}

/// The card.
#[must_use]
pub fn card_key() -> Key {
    Key::named("greeter-card")
}

/// The clock block.
#[must_use]
pub fn clock_key() -> Key {
    Key::named("greeter-clock")
}

/// The power row.
#[must_use]
pub fn power_key() -> Key {
    Key::named("greeter-power")
}

/// How far the field is pushed sideways `elapsed` after a refusal: the
/// preview's keyframes (0, -10, 9, -6, 4, 0 at each fifth of [`SHAKE`]),
/// joined by straight lines. Zero before the start and from the end on.
#[must_use]
pub fn shake_offset(elapsed: Duration) -> f32 {
    const KEYFRAMES: [f32; 6] = [0.0, -10.0, 9.0, -6.0, 4.0, 0.0];
    if elapsed >= SHAKE {
        return 0.0;
    }
    let position = elapsed.as_secs_f32() / SHAKE.as_secs_f32() * (KEYFRAMES.len() - 1) as f32;
    let index = (position.floor() as usize).min(KEYFRAMES.len() - 2);
    let (from, to) = (KEYFRAMES[index], KEYFRAMES[index + 1]);
    from + (to - from) * (position - index as f32)
}

/// The account the card shows: the machine's index, or the first account when
/// the index is stale. `None` with no accounts.
fn current(scene: &Scene, model: &ScreenModel<'_>) -> Option<usize> {
    if model.accounts.is_empty() {
        None
    } else if scene.user < model.accounts.len() {
        Some(scene.user)
    } else {
        Some(0)
    }
}

/// The accounts the selector offers: every one but the current, at most
/// [`MAX_OTHER_USERS`].
fn others(scene: &Scene, model: &ScreenModel<'_>) -> Vec<usize> {
    let current = current(scene, model);
    (0..model.accounts.len())
        .filter(|index| Some(*index) != current)
        .take(MAX_OTHER_USERS)
        .collect()
}

/// The session the capsule names, if the capsule is drawn (two or more
/// sessions): the machine's index, or the first when it is stale.
fn session_name<'a>(scene: &Scene, model: &ScreenModel<'a>) -> Option<&'a str> {
    if model.sessions.len() < 2 {
        return None;
    }
    model
        .sessions
        .get(scene.session)
        .or_else(|| model.sessions.first())
        .map(|session| session.name.as_str())
}

/// The power capsules logind can do, in the order they are drawn.
fn powers(model: &ScreenModel<'_>) -> Vec<Power> {
    [
        (Power::Suspend, model.can.suspend),
        (Power::Reboot, model.can.reboot),
        (Power::PowerOff, model.can.power_off),
    ]
    .into_iter()
    .filter_map(|(power, can)| can.then_some(power))
    .collect()
}

fn fatal(scene: &Scene) -> bool {
    matches!(scene.phase, Phase::Fatal(_))
}

/// The controls the Tab key walks, in order, for what the view draws now.
#[must_use]
pub fn tab_order(scene: &Scene, model: &ScreenModel<'_>) -> Vec<Hit> {
    let mut order = Vec::new();
    if matches!(scene.phase, Phase::Dimmed) {
        return order;
    }
    if !fatal(scene) {
        order.push(Hit::Field);
        order.push(Hit::Enter);
        order.extend(others(scene, model).into_iter().map(Hit::User));
        if session_name(scene, model).is_some() {
            order.push(Hit::Session);
        }
    }
    order.extend(powers(model).into_iter().map(Hit::Power));
    order
}

fn text_style(size: f32, weight: Weight, tabular: bool, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular,
        role,
    }
}

fn centred(mut v: View) -> View {
    v.style.align_items = AlignItems::CENTER;
    v.style.justify_content = JustifyContent::CENTER;
    v
}

fn label(key: &str, text: &str, size: f32, weight: Weight, role: Role) -> View {
    view::text(Key::named(key), text, text_style(size, weight, false, role))
}

/// `view` and everything under it drawn at its new place at once when the
/// layout moves it, so a shaking field carries what it holds instead of
/// sliding it behind.
fn still_all(mut v: View) -> View {
    v.still = true;
    v.children = v.children.into_iter().map(still_all).collect();
    v
}

/// The ring of the focused control: a `focusRing` stroke of the focus width in
/// place of the node's own hairline.
fn ringed(v: View, focused: bool) -> View {
    if focused {
        v.stroke(Role::FocusRing).stroke_width(border::FOCUS)
    } else {
        v
    }
}

/// A round avatar with `letter` on the soft accent wash.
fn avatar(key: &str, letter: &str, diameter: f32, letter_size: f32) -> View {
    centred(view::row(Key::named(key)))
        .size(diameter, diameter)
        .radius(diameter / 2.0)
        .fill(Role::AccentSoft)
        .stroke(Role::AccentSoftBorder)
        .child(label(
            &format!("{key}-initial"),
            letter,
            letter_size,
            Weight::Semibold,
            Role::TextHi,
        ))
}

/// The clock block: time over date, centred on the output, `CLOCK_TOP` below
/// its top edge, out of the flow.
fn clock_block(theme: &Theme, width: f32, clock: &ClockText) -> View {
    let mut block = view::col(clock_key()).width(width).absolute(0.0, CLOCK_TOP);
    block.style.align_items = AlignItems::CENTER;
    block
        .child(view::text(
            Key::named("greeter-time"),
            &clock.time,
            text_style(
                theme.type_scale.display,
                Weight::Regular,
                true,
                Role::TextHi,
            ),
        ))
        .child(label(
            "greeter-date",
            &clock.date,
            theme.type_scale.title,
            Weight::Regular,
            Role::TextHi,
        ))
}

/// The row of dots, one per typed character.
/// Their `xs` gap keeps twenty dots clear of the enter button.
fn dots(theme: &Theme, count: usize) -> View {
    let dot = control::STATUS_INDICATOR_SIZE;
    centred(view::row(Key::named("greeter-dots")))
        .gap(theme.spacing.xs)
        .children((0..count).map(|i| {
            view::row(Key::indexed("greeter-dot", i as u64))
                .size(dot, dot)
                .radius(dot / 2.0)
                .fill(Role::TextHi)
        }))
}

/// The progress piece and its word, while greetd checks or accepts.
fn working(theme: &Theme, word: &str, reduced_motion: bool) -> View {
    centred(view::row(Key::named("greeter-working")))
        .gap(theme.spacing.sm)
        .child(
            view::waves(
                Key::named("greeter-progress"),
                !reduced_motion,
                WaveShape::Band {
                    amplitude: PROGRESS_WAVE,
                },
            )
            .size(PROGRESS.0, PROGRESS.1),
        )
        .child(label(
            "greeter-working-word",
            word,
            theme.type_scale.title,
            Weight::Regular,
            Role::TextLo,
        ))
}

/// The round enter button at the field's end.
fn enter_button(theme: &Theme, ready: bool, focused: bool) -> View {
    let diameter = control::TALL_HEIGHT;
    let inset = (size::CONTROL_HEIGHT_XL - diameter) / 2.0;
    let button = centred(view::row(Hit::Enter.key()))
        .size(diameter, diameter)
        .radius(diameter / 2.0)
        .fill(Role::Accent)
        .interactive()
        .focusable()
        .absolute(FIELD_W - inset - diameter, inset)
        .child(
            view::icon(Key::named("greeter-enter-icon"), "arrow-right", icon_size())
                .tint(Role::AccentInk),
        );
    let button = ringed(button, focused);
    if ready {
        button
    } else {
        button.opacity(theme.disabled_opacity)
    }
}

fn icon_size() -> f32 {
    celestina_tokens::icon::SM
}

/// The password field: the placeholder, the dots or the working word,
/// with the enter button at its end.
fn field(theme: &Theme, scene: &Scene, model: &ScreenModel<'_>) -> View {
    let height = size::CONTROL_HEIGHT_XL;
    let idle = matches!(scene.phase, Phase::Idle);
    let focused = model.focus == Some(Hit::Field);
    let mut field = centred(view::row(Hit::Field.key()))
        .size(FIELD_W, height)
        .radius(height / 2.0)
        .fill(Role::ControlFill)
        .stroke(Role::Divider)
        // A place to type, not a button: a press changes nothing.
        .plate(Plate::Field)
        .gap(theme.spacing.sm);
    field = ringed(field, focused);
    // The field takes pointer presses only while it takes input.
    if idle {
        field = field.interactive();
    }
    field = match scene.phase {
        Phase::Checking => field.child(working(theme, copy::CHECKING, model.reduced_motion)),
        Phase::Entering => field.child(working(theme, copy::ENTERING, model.reduced_motion)),
        _ if model.field.dots() > 0 => field.child(dots(theme, model.field.dots())),
        _ => field.child(label(
            "greeter-placeholder",
            copy::FIELD,
            theme.type_scale.title,
            Weight::Regular,
            Role::TextLo,
        )),
    };
    field = field.child(enter_button(
        theme,
        idle && model.field != SecretFieldState::Empty,
        model.focus == Some(Hit::Enter),
    ));
    if matches!(scene.phase, Phase::Waiting { .. }) {
        field = field.opacity(theme.disabled_opacity);
    }
    if !model.reduced_motion {
        if let Some(started) = scene.shake_started {
            let offset = shake_offset(model.now.saturating_duration_since(started));
            if offset != 0.0 {
                field.style.position = Position::Relative;
                field.style.inset.left = LengthPercentageAuto::length(offset);
            }
        }
    }
    still_all(field)
}

/// One line of the status block: an alert icon and the words in danger.
fn error_row(theme: &Theme, index: usize, text: &str, size: f32, weight: Weight) -> View {
    let key = Key::indexed("greeter-line", index as u64);
    let icon = icon_size();
    centred(view::row(key))
        .gap(theme.spacing.sm)
        .child(
            view::icon(
                Key::indexed("greeter-line-icon", index as u64),
                "circle-alert",
                icon,
            )
            .tint(Role::Danger),
        )
        .child(
            view::text(
                Key::indexed("greeter-line-text", index as u64),
                text,
                text_style(size, weight, false, Role::Danger),
            )
            .max_width(FIELD_W - icon - theme.spacing.sm),
        )
}

/// One plain line of the status block.
fn plain_row(theme: &Theme, index: usize, text: &str) -> View {
    view::text(
        Key::indexed("greeter-line", index as u64),
        text,
        text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi),
    )
    .max_width(FIELD_W)
}

fn power_failed(power: Power) -> &'static str {
    match power {
        Power::Suspend => copy::SUSPEND_FAILED,
        Power::Reboot => copy::REBOOT_FAILED,
        Power::PowerOff => copy::POWER_OFF_FAILED,
    }
}

/// The status block under the field: the machine's lines in its order, then
/// the countdown. `None` when there is nothing to say.
fn status(theme: &Theme, scene: &Scene) -> Option<View> {
    let body = theme.type_scale.body;
    let mut rows = Vec::new();
    for (index, line) in scene.lines.iter().enumerate() {
        rows.push(match line {
            Line::Refused => error_row(
                theme,
                index,
                copy::REFUSED,
                theme.type_scale.title,
                Weight::Semibold,
            ),
            Line::Unavailable => error_row(theme, index, copy::UNAVAILABLE, body, Weight::Regular),
            Line::MoreThanPassword => error_row(
                theme,
                index,
                copy::MORE_THAN_PASSWORD,
                body,
                Weight::Regular,
            ),
            Line::NotStartedByGreetd => error_row(
                theme,
                index,
                copy::NOT_STARTED_BY_GREETD,
                body,
                Weight::Regular,
            ),
            Line::NoAccounts => error_row(theme, index, copy::NO_ACCOUNTS, body, Weight::Regular),
            Line::NoSessions => error_row(theme, index, copy::NO_SESSIONS, body, Weight::Regular),
            Line::PowerFailed(power) => {
                error_row(theme, index, power_failed(*power), body, Weight::Regular)
            }
            Line::FaillockHint => plain_row(theme, index, copy::FAILLOCK_HINT),
            Line::Caps => plain_row(theme, index, copy::CAPS),
            Line::Info(text) => plain_row(theme, index, text),
        });
    }
    if let Phase::Waiting { seconds } = scene.phase {
        rows.push(plain_row(theme, scene.lines.len(), &copy::wait(seconds)));
    }
    if rows.is_empty() {
        return None;
    }
    let mut block = view::col(Key::named("greeter-status"))
        .width(FIELD_W)
        .gap(LINE_GAP)
        .children(rows);
    block.style.align_items = AlignItems::CENTER;
    Some(block)
}

/// A capsule of the control height on the control fill, with an optional icon
/// and its label. `armed` is the danger look of a power capsule that waits for
/// its second press.
fn capsule(
    theme: &Theme,
    hit: Hit,
    lead: Option<View>,
    word: &str,
    armed: bool,
    focused: bool,
) -> View {
    let height = control::TALL_HEIGHT;
    let (fill, ink, weight) = if armed {
        (Role::DangerFill, Role::DangerFillInk, Weight::Semibold)
    } else {
        (Role::ControlFill, Role::TextHi, Weight::Regular)
    };
    let mut capsule = centred(view::row(hit.key()))
        .height(height)
        .padding_xy(control::BUTTON_PADDING_HORIZONTAL, 0.0)
        .gap(theme.spacing.sm)
        .radius(height / 2.0)
        .fill(fill)
        .interactive()
        .focusable();
    if armed {
        capsule = capsule.stroke(Role::DangerBorder);
    }
    if let Some(lead) = lead {
        capsule = capsule.child(lead);
    }
    // The widest a name may be before the capsule outgrows the card.
    let widest =
        FIELD_W - 2.0 * control::BUTTON_PADDING_HORIZONTAL - AVATAR_SMALL - theme.spacing.sm;
    let label = view::text(
        Key::named(&format!("{}-label", hit_name(hit))),
        word,
        text_style(theme.type_scale.body, weight, false, ink),
    )
    .elide()
    .max_width(widest);
    ringed(capsule.child(label), focused)
}

fn hit_name(hit: Hit) -> String {
    match hit {
        Hit::Field => "greeter-field".to_owned(),
        Hit::Enter => "greeter-enter".to_owned(),
        Hit::User(index) => format!("greeter-user-{index}"),
        Hit::Session => "greeter-session".to_owned(),
        Hit::Power(Power::Suspend) => "greeter-suspend".to_owned(),
        Hit::Power(Power::Reboot) => "greeter-reboot".to_owned(),
        Hit::Power(Power::PowerOff) => "greeter-power-off".to_owned(),
    }
}

/// The capsule that selects another account.
fn user_capsule(theme: &Theme, account: &Account, index: usize, focused: bool) -> View {
    let letter = initial(account);
    let name = if account.display.is_empty() {
        &account.name
    } else {
        &account.display
    };
    capsule(
        theme,
        Hit::User(index),
        Some(avatar(
            &format!("greeter-user-avatar-{index}"),
            &letter,
            AVATAR_SMALL,
            AVATAR_SMALL_INITIAL,
        )),
        name,
        false,
        focused,
    )
}

/// The power capsule for `power`, armed when the machine says so.
fn power_capsule(theme: &Theme, power: Power, armed: bool, focused: bool) -> View {
    let (icon, word) = match (power, armed) {
        (Power::Suspend, _) => ("moon", copy::SUSPEND),
        (Power::Reboot, false) => ("rotate-ccw", copy::REBOOT),
        (Power::Reboot, true) => ("rotate-ccw", copy::ARMED_REBOOT),
        (Power::PowerOff, false) => ("power", copy::POWER_OFF),
        (Power::PowerOff, true) => ("power", copy::ARMED_POWER_OFF),
    };
    let tint = if armed {
        Role::DangerFillInk
    } else {
        Role::TextHi
    };
    capsule(
        theme,
        Hit::Power(power),
        Some(
            view::icon(
                Key::named(&format!("{}-icon", hit_name(Hit::Power(power)))),
                icon,
                icon_size(),
            )
            .tint(tint),
        ),
        word,
        armed,
        focused,
    )
}

/// The card: avatar, name, field, status and the other accounts; or, when
/// nothing can be logged into, the status alone. It has the strong hairline
/// and no fill of its own ([`CARD_FILL`] is painted under it), sits
/// `model.card_lift` above the centre, and it and everything in it are drawn
/// where the layout puts them at once: a status line that appears pushes the
/// rest without a slide, as in the preview.
fn card(theme: &Theme, scene: &Scene, model: &ScreenModel<'_>) -> View {
    still_all(card_content(theme, scene, model))
}

fn card_content(theme: &Theme, scene: &Scene, model: &ScreenModel<'_>) -> View {
    let spacing = theme.spacing;
    let mut column = view::col(card_key())
        .width(CARD_W)
        .padding(spacing.xxxl)
        .gap(spacing.md)
        .radius(theme.radius_lg)
        .stroke(Role::DividerStrong);
    column.style.align_items = AlignItems::CENTER;
    if model.card_lift.is_finite() && model.card_lift != 0.0 {
        column.style.position = Position::Relative;
        column.style.inset.top = LengthPercentageAuto::length(-model.card_lift);
    }
    if fatal(scene) {
        return match status(theme, scene) {
            Some(lines) => column.child(lines),
            None => column,
        };
    }
    if let Some(index) = current(scene, model) {
        let account = &model.accounts[index];
        let name = if account.display.is_empty() {
            &account.name
        } else {
            &account.display
        };
        column = column.child(avatar(
            "greeter-avatar",
            &initial(account),
            AVATAR,
            AVATAR_INITIAL,
        ));
        column = column.child(
            view::row(Key::named("greeter-name-row"))
                .padding_sides(spacing.xs, 0.0, spacing.sm)
                .child(
                    view::text(
                        Key::named("greeter-name"),
                        name,
                        text_style(
                            theme.type_scale.header_collapsed,
                            Weight::Semibold,
                            false,
                            Role::TextHi,
                        ),
                    )
                    .elide()
                    .max_width(FIELD_W),
                ),
        );
    }
    column = column.child(field(theme, scene, model));
    if let Some(lines) = status(theme, scene) {
        column = column.child(lines);
    }
    let others = others(scene, model);
    if !others.is_empty() {
        let mut row = centred(view::row(Key::named("greeter-others"))).gap(spacing.sm);
        row.style.flex_wrap = taffy::FlexWrap::Wrap;
        column = column.child(row.children(others.into_iter().map(|index| {
            user_capsule(
                theme,
                &model.accounts[index],
                index,
                model.focus == Some(Hit::User(index)),
            )
        })));
    }
    column
}

/// The power row: the session capsule, then the capsules logind can do,
/// centred, `POWER_BOTTOM` above the output's bottom edge, out of the flow.
fn power_row(theme: &Theme, scene: &Scene, model: &ScreenModel<'_>) -> Option<View> {
    let session = if fatal(scene) {
        None
    } else {
        session_name(scene, model)
    };
    let powers = powers(model);
    if session.is_none() && powers.is_empty() {
        return None;
    }
    let mut row = centred(view::row(power_key())).gap(theme.spacing.sm);
    row.style.position = Position::Absolute;
    row.style.inset.left = LengthPercentageAuto::length(0.0);
    row.style.inset.right = LengthPercentageAuto::length(0.0);
    row.style.inset.bottom = LengthPercentageAuto::length(POWER_BOTTOM);
    if let Some(name) = session {
        row = row.child(capsule(
            theme,
            Hit::Session,
            None,
            name,
            false,
            model.focus == Some(Hit::Session),
        ));
    }
    Some(row.children(powers.into_iter().map(|power| {
        power_capsule(
            theme,
            power,
            scene.armed == Some(power),
            model.focus == Some(Hit::Power(power)),
        )
    })))
}

fn root(size: (f32, f32)) -> View {
    centred(view::col(surface_key())).size(size.0, size.1)
}

/// The screen of the output that holds the card: clock, card, power row.
/// Dimmed, it is the bare root: the app paints every output black.
#[must_use]
pub fn primary(theme: &Theme, size: (f32, f32), scene: &Scene, model: &ScreenModel<'_>) -> View {
    if matches!(scene.phase, Phase::Dimmed) {
        return root(size);
    }
    let mut screen = root(size).child(card(theme, scene, model));
    if let Some(clock) = model.clock {
        screen = screen.child(clock_block(theme, size.0, clock));
    }
    if let Some(row) = power_row(theme, scene, model) {
        screen = screen.child(row);
    }
    screen
}

/// The screen of every other output: the clock alone.
#[must_use]
pub fn secondary(theme: &Theme, size: (f32, f32), clock: Option<&ClockText>) -> View {
    match clock {
        Some(clock) => root(size).child(clock_block(theme, size.0, clock)),
        None => root(size),
    }
}

#[cfg(test)]
mod tests;
