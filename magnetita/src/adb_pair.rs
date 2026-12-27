//! The wireless-mirror pairing dialog (board `Vincular-adb`): the QR of the
//! daemon's wireless-debugging text and the six-digit code, over the
//! daemon's confirmed `PairState`. Any page opens it; the window shows it.

use std::{cell::RefCell, rc::Rc, time::Duration};

use celestina_app::{
    controls::{
        button, icon_button, pulsing_dot, segment_key, segmented, spinner, ButtonKind, Label,
    },
    qr::qr as qr_modules,
    UiEvent, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{control, icon};
use celestina_ui::{view, FieldId, Key};
use magnetita_client::{devices::MirrorSnapshot, pairing as qr_text};
use taffy::{AlignItems, JustifyContent, Position};

use crate::{
    app::{Message, Workers},
    copy,
    look::{centred, full, style},
    section::Cx,
    source::Action,
};

/// The code is six digits.
pub const CODE_DIGITS: usize = 6;
/// The field behind the six boxes.
pub const CODE_FIELD: FieldId = FieldId(0x7201);
/// How often the daemon is asked for the pair state while the dialog is open.
const TICK: Duration = Duration::from_secs(1);
/// The QR's side. Token candidate: none names it.
const QR_SIDE: f32 = 168.0;
/// A step's number disc.
const STEP_DISC: f32 = 20.0;
/// One code box (the board's 36 x 44).
const BOX: (f32, f32) = (36.0, 44.0);
const BOX_GAP: f32 = 6.0;

/// What a worker of the dialog answers; each carries the number of the
/// opening it belongs to, so an answer for a closed dialog is dropped.
#[derive(Debug)]
pub enum Msg {
    Qr(u64, Result<String, String>),
    State(u64, Result<MirrorSnapshot, String>),
    Tick(u64),
    /// An ask (a code, a cancel) finished: read what it changed.
    Acted,
}

fn wrap(msg: Msg) -> Message {
    Message::Adb(msg)
}

/// The keys of the dialog's nodes.
pub mod keys {
    use celestina_ui::Key;

    pub fn close() -> Key {
        Key::named("magnetita-adb-close")
    }
    pub fn tabs() -> Key {
        Key::named("magnetita-adb-tabs")
    }
    pub fn code() -> Key {
        Key::named("magnetita-adb-code")
    }
    pub fn cancel() -> Key {
        Key::named("magnetita-adb-cancel")
    }
    pub fn pair() -> Key {
        Key::named("magnetita-adb-pair")
    }
    pub fn done() -> Key {
        Key::named("magnetita-adb-done")
    }
    pub fn again() -> Key {
        Key::named("magnetita-adb-again")
    }
    pub fn qr() -> Key {
        Key::named("magnetita-adb-qr")
    }
    pub fn status() -> Key {
        Key::named("magnetita-adb-status")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Qr,
    Code,
}

/// The QR the daemon gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Qr {
    Asking,
    Ready { modules: Vec<bool>, side: usize },
    Failed(String),
}

/// What the dialog shows of the pairing, from the daemon's `PairState`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Waiting,
    Found,
    Pairing,
    Done,
    Failed(String),
}

impl Phase {
    /// The daemon's state word as a phase; `idle` and unknown words wait.
    pub fn of(word: &str) -> Phase {
        match word {
            "found" => Phase::Found,
            "pairing" => Phase::Pairing,
            "done" => Phase::Done,
            other => match other.strip_prefix("failed:") {
                Some(reason) => Phase::Failed(reason.to_owned()),
                None => Phase::Waiting,
            },
        }
    }
}

/// The dialog's state, shared by the window and the pages that open it.
#[derive(Debug)]
pub struct AdbPairing {
    open: bool,
    /// The number of the opening; workers' answers carry it.
    opening: u64,
    tab: Tab,
    qr: Qr,
    seconds_left: u32,
    phase: Phase,
    /// The connected phone's name, for the found line.
    device: Option<String>,
    /// The digits typed so far.
    code: String,
}

impl AdbPairing {
    /// What the daemon last confirmed.
    pub fn phase(&self) -> &Phase {
        &self.phase
    }
}

/// The handle every page and the window hold.
#[derive(Clone, Debug)]
pub struct AdbHandle(Rc<RefCell<AdbPairing>>);

impl Default for AdbHandle {
    fn default() -> Self {
        AdbHandle(Rc::new(RefCell::new(AdbPairing {
            open: false,
            opening: 0,
            tab: Tab::Qr,
            qr: Qr::Asking,
            seconds_left: 0,
            phase: Phase::Waiting,
            device: None,
            code: String::new(),
        })))
    }
}

impl AdbHandle {
    /// Whether the dialog is showing.
    pub fn is_open(&self) -> bool {
        self.0.borrow().open
    }

    /// The state, for the view and the tests.
    pub fn state(&self) -> std::cell::Ref<'_, AdbPairing> {
        self.0.borrow()
    }

    /// Opens the dialog on the QR tab, asking the daemon for a fresh QR;
    /// `device` is the phone's name if one is connected.
    pub fn open(&self, workers: &Workers, device: Option<String>) {
        eprintln!("magnetita: pairing dialog open");
        let opening = {
            let mut state = self.0.borrow_mut();
            state.opening += 1;
            state.open = true;
            state.tab = Tab::Qr;
            state.qr = Qr::Asking;
            state.seconds_left = 0;
            state.phase = Phase::Waiting;
            state.device = device;
            state.code.clear();
            state.opening
        };
        request_qr(workers, opening);
        tick_later(workers, opening);
    }

    /// Closes the dialog and tells the daemon to stop waiting; true when it
    /// was open.
    pub fn close(&self, workers: &Workers) -> bool {
        {
            let mut state = self.0.borrow_mut();
            if !std::mem::replace(&mut state.open, false) {
                return false;
            }
            state.opening += 1;
        }
        workers.act(Action::MirrorPairQrCancel, |_| wrap(Msg::Acted));
        true
    }

    /// A worker's answer; true when the dialog changed.
    pub fn message(&self, msg: Msg, workers: &Workers) -> bool {
        let mut state = self.0.borrow_mut();
        let opening = match &msg {
            Msg::Qr(opening, _) | Msg::State(opening, _) | Msg::Tick(opening) => *opening,
            Msg::Acted => state.opening,
        };
        if !state.open || opening != state.opening {
            return false;
        }
        match msg {
            Msg::Qr(_, Ok(text)) => match qr_text::matrix(&text) {
                Ok(matrix) => {
                    let rows: Vec<&str> = matrix.lines().collect();
                    state.qr = Qr::Ready {
                        side: rows.len(),
                        modules: rows
                            .iter()
                            .flat_map(|row| row.chars().map(|cell| cell == '#'))
                            .collect(),
                    };
                    state.seconds_left = qr_text::WINDOW_SECONDS.unsigned_abs();
                    true
                }
                Err(error) => {
                    state.qr = Qr::Failed(error);
                    true
                }
            },
            Msg::Qr(_, Err(error)) => {
                state.qr = Qr::Failed(error);
                true
            }
            Msg::State(_, Ok(snapshot)) => {
                let phase = Phase::of(&snapshot.pair_state);
                std::mem::replace(&mut state.phase, phase) != state.phase
            }
            Msg::State(_, Err(error)) => {
                eprintln!("magnetita: pair state unavailable: {error}");
                false
            }
            Msg::Tick(_) => {
                state.seconds_left = state.seconds_left.saturating_sub(1);
                drop(state);
                read_state(workers, opening);
                tick_later(workers, opening);
                true
            }
            Msg::Acted => {
                drop(state);
                read_state(workers, opening);
                false
            }
        }
    }

    /// A click, an activation or an edit on the dialog's own nodes; none
    /// while it is closed or when the event is not its own.
    pub fn event(&self, ev: &UiEvent, cx: &mut dyn Cx, workers: &Workers) -> Option<bool> {
        if !self.is_open() {
            return None;
        }
        match ev {
            UiEvent::FieldChanged(id) if *id == CODE_FIELD => {
                let typed = cx.field_text(CODE_FIELD).unwrap_or_default();
                let digits: String = typed
                    .chars()
                    .filter(char::is_ascii_digit)
                    .take(CODE_DIGITS)
                    .collect();
                if digits != typed {
                    cx.set_field_text(CODE_FIELD, &digits);
                }
                self.0.borrow_mut().code = digits;
                Some(true)
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key, cx, workers),
            _ => None,
        }
    }

    fn pressed(&self, key: Key, cx: &mut dyn Cx, workers: &Workers) -> Option<bool> {
        if key == keys::close() || key == keys::cancel() || key == keys::done() {
            return Some(self.close(workers));
        }
        for (index, tab) in [Tab::Qr, Tab::Code].into_iter().enumerate() {
            if key == segment_key(&keys::tabs(), index) {
                let mut state = self.0.borrow_mut();
                let changed = std::mem::replace(&mut state.tab, tab) != tab;
                drop(state);
                if tab == Tab::Code {
                    cx.focus(keys::code());
                }
                return Some(changed);
            }
        }
        if key == keys::again() {
            let opening = {
                let mut state = self.0.borrow_mut();
                state.opening += 1;
                state.qr = Qr::Asking;
                state.seconds_left = 0;
                state.phase = Phase::Waiting;
                state.opening
            };
            request_qr(workers, opening);
            tick_later(workers, opening);
            return Some(true);
        }
        if key == keys::pair() || key == keys::code() {
            let code = cx.field_text(CODE_FIELD).unwrap_or_default();
            if code.chars().count() != CODE_DIGITS || !self.can_pair() {
                return Some(false);
            }
            workers.act(Action::MirrorPair(code), |_| wrap(Msg::Acted));
            return Some(true);
        }
        None
    }

    /// The code may be sent: nothing is pairing or done.
    fn can_pair(&self) -> bool {
        !matches!(self.0.borrow().phase, Phase::Pairing | Phase::Done)
    }
}

/// Asks the daemon for a QR on a worker.
fn request_qr(workers: &Workers, opening: u64) {
    workers.spawn(
        move |source| (opening, source.mirror_pair_qr()),
        |(opening, qr)| wrap(Msg::Qr(opening, qr)),
    );
}

/// Reads the pair state on a worker.
fn read_state(workers: &Workers, opening: u64) {
    workers.spawn(
        move |source| (opening, source.mirror()),
        |(opening, snapshot)| wrap(Msg::State(opening, snapshot)),
    );
}

/// The next second of the dialog.
fn tick_later(workers: &Workers, opening: u64) {
    workers.after(TICK, move || wrap(Msg::Tick(opening)));
}

/// How far the steps are: how many are done and which one is current.
fn progress(phase: &Phase) -> usize {
    match phase {
        Phase::Done => 3,
        Phase::Found | Phase::Pairing => 2,
        Phase::Waiting | Phase::Failed(_) => 1,
    }
}

fn step(index: usize, text: &str, done: usize, cx: &ViewCx<'_>) -> View {
    let at = index as u64;
    let body = if index < done {
        centred(view::row(Key::indexed("magnetita-adb-step-disc", at)))
            .size(STEP_DISC, STEP_DISC)
            .child(
                view::icon(
                    Key::indexed("magnetita-adb-step-check", at),
                    "check",
                    icon::SM,
                )
                .tint(Role::Success),
            )
    } else {
        let current = index == done;
        let mut disc = centred(view::row(Key::indexed("magnetita-adb-step-disc", at)))
            .size(STEP_DISC, STEP_DISC)
            .radius(STEP_DISC / 2.0)
            .fill(if current {
                Role::Accent
            } else {
                Role::ControlFill
            });
        disc.style.justify_content = JustifyContent::CENTER;
        disc.child(view::text(
            Key::indexed("magnetita-adb-step-number", at),
            &(index + 1).to_string(),
            TextStyle {
                tabular: true,
                ..style(
                    cx.theme.type_scale.mini,
                    Weight::Semibold,
                    if current {
                        Role::AccentInk
                    } else {
                        Role::TextLo
                    },
                )
            },
        ))
    };
    let mut line = view::row(Key::indexed("magnetita-adb-step", at)).gap(cx.theme.spacing.sm);
    line.style.align_items = AlignItems::FLEX_START;
    line.child(body).child(
        view::text(
            Key::indexed("magnetita-adb-step-text", at),
            text,
            style(
                cx.theme.type_scale.row_secondary,
                Weight::Regular,
                if index > done {
                    Role::TextLo
                } else {
                    Role::TextHi
                },
            ),
        )
        .max_width(content(cx) - STEP_DISC - cx.theme.spacing.sm),
    )
}

/// The six boxes over the field that takes the typing: a click lands on the
/// field, and the box the next digit goes in is ringed while it has focus.
fn code_boxes(cx: &ViewCx<'_>, typed: &str) -> View {
    let width = CODE_DIGITS as f32 * BOX.0 + (CODE_DIGITS - 1) as f32 * BOX_GAP;
    let digits: Vec<char> = typed.chars().collect();
    let focused = cx.lit(keys::code()).focused;
    let mut boxes = view::row(Key::named("magnetita-adb-boxes")).gap(BOX_GAP);
    for index in 0..CODE_DIGITS {
        let mut cell = centred(view::row(Key::indexed("magnetita-adb-box", index as u64)))
            .size(BOX.0, BOX.1)
            .radius(cx.theme.radius_md)
            .fill(Role::ControlFill);
        cell.style.justify_content = JustifyContent::CENTER;
        if focused && index == digits.len().min(CODE_DIGITS - 1) {
            cell = cell.stroke(Role::Accent).stroke_width(2.0);
        }
        if let Some(digit) = digits.get(index) {
            cell = cell.child(view::text(
                Key::indexed("magnetita-adb-digit", index as u64),
                &digit.to_string(),
                TextStyle {
                    tabular: true,
                    ..style(cx.theme.type_scale.title, Weight::Semibold, Role::TextHi)
                },
            ));
        }
        boxes = boxes.child(cell);
    }
    let mut field = view::field(
        keys::code(),
        CODE_FIELD,
        copy::adb::CODE_NAME,
        style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
    )
    .size(width, BOX.1)
    .opacity(0.0)
    .label(copy::adb::CODE_NAME);
    field.style.position = Position::Absolute;
    field.style.inset.left = taffy::LengthPercentageAuto::length(0.0);
    field.style.inset.top = taffy::LengthPercentageAuto::length(0.0);
    let mut stack = view::col(Key::named("magnetita-adb-code-stack")).size(width, BOX.1);
    stack.style.position = Position::Relative;
    stack.child(boxes).child(field)
}

/// A status line: `icon` and `text` in `role`.
fn line(key: &str, lead: View, text: &str, role: Role, cx: &ViewCx<'_>) -> View {
    centred(view::row(Key::named(key)).gap(cx.theme.spacing.sm))
        .child(lead)
        .child(
            view::text(
                Key::indexed(key, 1),
                text,
                style(cx.theme.type_scale.row_secondary, Weight::Regular, role),
            )
            .max_width(content(cx) - icon::MD - cx.theme.spacing.sm),
        )
}

/// The width of the dialog card's content.
fn content(cx: &ViewCx<'_>) -> f32 {
    control::DIALOG_WIDTH - 2.0 * cx.theme.spacing.lg
}

/// The dialog's content, for the window's modal slot.
pub fn view(handle: &AdbHandle, cx: &ViewCx<'_>) -> View {
    let state = handle.state();
    let typed = state.code.as_str();
    let scale = &cx.theme.type_scale;
    let header = centred(full(view::row(Key::named("magnetita-adb-header"))))
        .child(
            view::text(
                Key::named("magnetita-adb-title"),
                copy::adb::TITLE,
                style(scale.title, Weight::Semibold, Role::TextHi),
            )
            .grow(),
        )
        .child(icon_button(
            keys::close(),
            "x",
            Label::new(copy::adb::CLOSE),
            true,
            cx,
        ));
    let mut dialog = full(view::col(Key::named("magnetita-adb")).gap(cx.theme.spacing.md))
        .child(header)
        .child(
            view::text(
                Key::named("magnetita-adb-intro"),
                copy::adb::INTRO,
                style(scale.row_secondary, Weight::Regular, Role::TextLo),
            )
            .max_width(content(cx)),
        )
        .child(full(segmented(
            keys::tabs(),
            &[copy::adb::TAB_QR, copy::adb::TAB_CODE],
            usize::from(state.tab == Tab::Code),
            cx,
        )));
    let done = progress(&state.phase);
    let (second, third) = match state.tab {
        Tab::Qr => (copy::adb::STEP_QR_TAP, copy::adb::STEP_QR_SCAN),
        Tab::Code => (copy::adb::STEP_CODE_TAP, copy::adb::STEP_CODE_TYPE),
    };
    let mut steps = full(view::col(Key::named("magnetita-adb-steps")).gap(cx.theme.spacing.sm));
    for (index, text) in [copy::adb::STEP_SETTINGS, second, third].iter().enumerate() {
        steps = steps.child(step(index, text, done, cx));
    }
    dialog = dialog.child(steps);
    let mut visual = view::col(Key::named("magnetita-adb-visual")).gap(cx.theme.spacing.sm);
    visual.style.align_items = AlignItems::CENTER;
    visual.style.size.width = taffy::Dimension::percent(1.0);
    match state.tab {
        Tab::Qr => match &state.qr {
            Qr::Ready { modules, side } => {
                visual = visual
                    .child(
                        qr_modules(keys::qr(), modules, *side, QR_SIDE).label(copy::adb::QR_NAME),
                    )
                    .child(view::text(
                        Key::named("magnetita-adb-clock"),
                        &copy::adb::expires(state.seconds_left),
                        TextStyle {
                            tabular: true,
                            ..style(scale.mini, Weight::Regular, Role::TextLo)
                        },
                    ));
            }
            Qr::Asking => {}
            Qr::Failed(reason) => {
                visual = visual.child(line(
                    "magnetita-adb-qr-failed",
                    view::icon(
                        Key::named("magnetita-adb-qr-failed-icon"),
                        "circle-alert",
                        icon::MD,
                    )
                    .tint(Role::Danger),
                    &copy::adb::qr_failed(reason),
                    Role::Danger,
                    cx,
                ));
            }
        },
        Tab::Code => {
            visual = visual.child(code_boxes(cx, typed));
            if matches!(state.phase, Phase::Found | Phase::Pairing) {
                let name = state
                    .device
                    .as_deref()
                    .map_or_else(|| copy::adb::FOUND_UNNAMED.to_owned(), copy::adb::found);
                visual = visual.child(line(
                    "magnetita-adb-found",
                    pulsing_dot(Key::named("magnetita-adb-pulse"), 8.0, Role::Success, cx),
                    &name,
                    Role::TextLo,
                    cx,
                ));
            }
        }
    }
    dialog = dialog.child(visual);
    let expired = state.tab == Tab::Qr
        && matches!(state.qr, Qr::Ready { .. })
        && state.seconds_left == 0
        && !matches!(state.phase, Phase::Done);
    let status = match &state.phase {
        Phase::Done => Some(line(
            "magnetita-adb-done-line",
            view::icon(Key::named("magnetita-adb-done-icon"), "check", icon::MD)
                .tint(Role::Success),
            copy::adb::DONE,
            Role::Success,
            cx,
        )),
        Phase::Failed(reason) => Some(line(
            "magnetita-adb-failed-line",
            view::icon(
                Key::named("magnetita-adb-failed-icon"),
                "circle-alert",
                icon::MD,
            )
            .tint(Role::Danger),
            copy::adb::failed(reason),
            Role::Danger,
            cx,
        )),
        _ if expired => Some(line(
            "magnetita-adb-expired-line",
            view::icon(
                Key::named("magnetita-adb-expired-icon"),
                "circle-alert",
                icon::MD,
            )
            .tint(Role::Danger),
            copy::adb::EXPIRED,
            Role::Danger,
            cx,
        )),
        Phase::Pairing => Some(line(
            "magnetita-adb-pairing-line",
            spinner(Key::named("magnetita-adb-spinner"), cx),
            copy::adb::PAIRING,
            Role::TextLo,
            cx,
        )),
        Phase::Waiting if matches!(state.qr, Qr::Ready { .. }) || state.tab == Tab::Code => {
            Some(line(
                "magnetita-adb-waiting-line",
                spinner(Key::named("magnetita-adb-spinner"), cx),
                copy::adb::WAITING,
                Role::TextLo,
                cx,
            ))
        }
        _ => None,
    };
    if let Some(status) = status {
        dialog = dialog.child(status);
    }
    let mut buttons = full(view::row(Key::named("magnetita-adb-buttons")).gap(cx.theme.spacing.sm));
    buttons.style.justify_content = JustifyContent::FLEX_END;
    buttons = buttons.child(button(
        keys::cancel(),
        copy::adb::CANCEL,
        ButtonKind::Cancel,
        true,
        cx,
    ));
    let finished = matches!(state.phase, Phase::Done);
    let failed_qr = state.tab == Tab::Qr
        && (expired
            || matches!(state.qr, Qr::Failed(_))
            || matches!(state.phase, Phase::Failed(_)));
    if finished {
        buttons = buttons.child(button(
            keys::done(),
            copy::adb::READY,
            ButtonKind::Main,
            true,
            cx,
        ));
    } else if failed_qr {
        buttons = buttons.child(button(
            keys::again(),
            copy::adb::NEW_QR,
            ButtonKind::Main,
            true,
            cx,
        ));
    } else if state.tab == Tab::Code {
        let ready = typed.chars().count() == CODE_DIGITS && !matches!(state.phase, Phase::Pairing);
        buttons = buttons.child(button(
            keys::pair(),
            copy::adb::PAIR,
            ButtonKind::Main,
            ready,
            cx,
        ));
    }
    dialog.child(buttons)
}
