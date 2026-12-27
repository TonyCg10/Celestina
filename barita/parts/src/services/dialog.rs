//! Inicio's unit dialogs: the batch dialog built from the newest dry run, the wait for the
//! password, the failure and the missing-agent dialogs.

use std::cell::Cell;

use calisto_client::{Action, Area, Effect, Scope, ServiceItem};
use celestina_app::{
    controls::{button, check_capsule, spinner, ButtonKind},
    modal::{sized, DialogSize},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent};

use super::card::{self, Op};
use crate::{
    copy,
    source::{self, Env},
    widgets::style,
};

/// The rows a list of units shows before the "and N more" line; a short window shows fewer.
const ROWS: usize = 5;
const SHORT_ROWS: usize = 2;
/// Under this window height the lists drop the units' descriptions.
const ROOMY: f32 = 560.0;

/// One unit that starts the main one again (a socket, a timer) and may join the change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    pub unit: String,
    pub on: bool,
    pub active: bool,
    /// Neither enabled nor running: it cannot start the unit.
    pub inert: bool,
    /// The change applies to it as it is now.
    pub fit: bool,
    /// Why Calisto never touches it: the protected line.
    pub lock: Option<String>,
}

impl Trigger {
    fn free(&self) -> bool {
        self.fit && self.lock.is_none()
    }

    /// Whether it is in the batch.
    pub fn included(&self) -> bool {
        self.on && self.free()
    }
}

/// What the newest dry run said.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Pending,
    Ready(Vec<Effect>),
    /// Calisto refused the batch: the reason, in words.
    Refused(String),
    /// The call itself failed: Calisto's failure copy.
    Failed(String),
}

/// The change the person is looking at and the dry run that describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub op: Op,
    /// The unit's own action applies to it as it is (a socket may be the only thing to disable).
    pub own: bool,
    pub unit: String,
    pub scope: Scope,
    pub description: String,
    pub active: bool,
    pub now: bool,
    pub triggers: Vec<Trigger>,
    /// The generation of the newest dry run sent.
    pub tag: u64,
    /// The batch that dry run carried: what a confirmation sends.
    pub sent: Vec<Action>,
    pub answer: Answer,
}

impl Plan {
    pub fn new(op: Op, item: &ServiceItem, all: &[&ServiceItem]) -> Plan {
        let triggers = item
            .triggered_by
            .iter()
            .flatten()
            .map(|name| {
                let other = all
                    .iter()
                    .find(|other| other.scope == item.scope && other.unit == *name);
                let lock = other.and_then(|other| match card::protection(other) {
                    card::Protection::None => None,
                    card::Protection::Name => Some(copy::services::PROTECTED_BY_NAME.to_owned()),
                    card::Protection::Rule(names, more) => {
                        Some(copy::services::protected_by_rule(&names, more))
                    }
                });
                let fit = other.is_some_and(|other| card::allows(op, other));
                Trigger {
                    unit: name.clone(),
                    on: fit && lock.is_none(),
                    active: other.is_some_and(|other| other.active == "active"),
                    inert: other.is_some_and(|other| {
                        (name.ends_with(".socket") || name.ends_with(".timer"))
                            && !matches!(
                                other.enabled.as_str(),
                                "enabled" | "enabled-runtime" | "indirect"
                            )
                            && other.active != "active"
                    }),
                    fit,
                    lock,
                }
            })
            .collect();
        Plan {
            op,
            own: op != Op::Disable || card::allows(op, item),
            unit: item.unit.clone(),
            scope: item.scope.clone(),
            description: item.description.clone(),
            active: item.active == "active",
            now: true,
            triggers,
            tag: 0,
            sent: Vec::new(),
            answer: Answer::Pending,
        }
    }

    fn act(&self, op: Op, unit: &str) -> Action {
        let (scope, unit) = (self.scope.clone(), unit.to_owned());
        match op {
            Op::Disable => Action::UnitDisable { scope, unit },
            Op::Mask => Action::UnitMask { scope, unit },
            Op::Stop => Action::UnitStop { scope, unit },
        }
    }

    /// The unit's action, its stop, then each included trigger's the same way.
    pub fn batch(&self) -> Vec<Action> {
        let stops_too = self.op != Op::Stop && self.now;
        let mut out = Vec::new();
        if self.own {
            out.push(self.act(self.op, &self.unit));
        }
        if stops_too && self.active {
            out.push(self.act(Op::Stop, &self.unit));
        }
        for trigger in self.triggers.iter().filter(|t| t.included()) {
            out.push(self.act(self.op, &trigger.unit));
            if stops_too && trigger.active {
                out.push(self.act(Op::Stop, &trigger.unit));
            }
        }
        out
    }

    /// A new dry run `tag`: the batch it carries, and the dialog waits for its answer.
    pub fn resend(&mut self, tag: u64) -> Vec<Action> {
        self.tag = tag;
        self.sent = self.batch();
        self.answer = if self.sent.is_empty() {
            Answer::Refused(copy::services::NOTHING_TO_DISABLE.to_owned())
        } else {
            Answer::Pending
        };
        self.sent.clone()
    }

    pub fn ready(&self) -> bool {
        matches!(self.answer, Answer::Ready(_))
    }

    /// Whether the batch stops the unit as well.
    pub fn stops_unit(&self) -> bool {
        self.sent
            .iter()
            .any(|a| matches!(a, Action::UnitStop { unit, .. } if *unit == self.unit))
            && self.op != Op::Stop
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// The change before it is made.
    Batch(Plan),
    /// The password is being asked in Celestina's own window.
    Wait { title: String },
    /// Nobody asked for the password: the command that does it from a terminal.
    NoAgent { command: String },
    /// A change or an undo that did not happen.
    Failed {
        title: String,
        text: String,
        detail: Option<String>,
        /// The commands that do an undo by hand.
        manual: Option<String>,
    },
}

pub fn cancel_key() -> Key {
    Key::named("barita-svc-dialog-cancel")
}

pub fn ok_key() -> Key {
    Key::named("barita-svc-dialog-ok")
}

pub fn copy_key() -> Key {
    Key::named("barita-svc-dialog-copy")
}

pub fn now_key() -> Key {
    Key::named("barita-svc-dialog-now")
}

pub fn trigger_key(at: usize) -> Key {
    Key::indexed("barita-svc-dialog-trigger", at as u64)
}

/// The units each group of the answer lists, with how many Calisto cut off.
#[derive(Default)]
struct Reach {
    stops_with: (Vec<String>, u32),
    cannot_start: (Vec<String>, u32),
    wanted_by: (Vec<String>, u32),
    triggered_by: (Vec<String>, u32),
}

fn merge(into: &mut (Vec<String>, u32), names: &[String], more: u32, inside: &[&str]) {
    for name in names {
        if !into.0.contains(name) && !inside.contains(&name.as_str()) {
            into.0.push(name.clone());
        }
    }
    into.1 += more;
}

fn reach(effects: &[Effect], inside: &[&str]) -> Reach {
    let mut out = Reach::default();
    for effect in effects {
        if let Effect::Unit {
            stops_with,
            stops_with_more,
            cannot_start,
            cannot_start_more,
            wanted_by,
            wanted_by_more,
            triggered_by,
            triggered_by_more,
            ..
        } = effect
        {
            merge(&mut out.stops_with, stops_with, *stops_with_more, inside);
            merge(
                &mut out.cannot_start,
                cannot_start,
                *cannot_start_more,
                inside,
            );
            merge(&mut out.wanted_by, wanted_by, *wanted_by_more, &[]);
            merge(
                &mut out.triggered_by,
                triggered_by,
                *triggered_by_more,
                inside,
            );
        }
    }
    out
}

/// Numbers the nodes of a dialog.
struct Ids(Cell<u64>);

impl Ids {
    fn next(&self) -> Key {
        self.0.set(self.0.get() + 1);
        Key::indexed("barita-svc-dialog", self.0.get())
    }
}

struct Paint<'a, 'b> {
    ids: Ids,
    cx: &'a ViewCx<'b>,
    room: f32,
}

impl Paint<'_, '_> {
    fn text(&self, text: &str, size: f32, weight: Weight, role: Role, width: f32) -> View {
        view::text(self.ids.next(), text, style(size, weight, false, role)).max_width(width)
    }

    fn caption(&self, text: &str, role: Role, width: f32) -> View {
        self.text(
            text,
            self.cx.theme.type_scale.caption,
            Weight::Regular,
            role,
            width,
        )
    }

    /// A line of notes under a group: an icon and a wrapped text.
    fn note(&self, name: &'static str, text: &str, ink: Role) -> View {
        let width = (self.room - icon::SM - self.cx.theme.spacing.sm).max(1.0);
        let mut row = view::row(self.ids.next())
            .gap(self.cx.theme.spacing.sm)
            .children([
                view::icon(self.ids.next(), name, icon::SM).tint(ink),
                self.caption(text, Role::TextLo, width),
            ]);
        row.style.align_items = AlignItems::FLEX_START;
        row
    }

    fn boxed(&self, rows: Vec<View>) -> View {
        view::col(self.ids.next())
            .radius(self.cx.theme.radius_md)
            .fill(Role::ControlFill)
            .padding(self.cx.theme.spacing.md)
            .gap(self.cx.theme.spacing.sm)
            .children(rows)
    }

    /// The unit's name with its description under it.
    fn named(&self, name: &str, description: Option<&str>, width: f32) -> View {
        let mut col = view::col(self.ids.next()).child(self.caption(name, Role::TextHi, width));
        if let Some(text) = description {
            col = col.child(self.caption(text, Role::TextFaint, width));
        }
        col
    }

    /// Lines of code in a box: wrapped, never cut, so a command can be read whole.
    fn lines(&self, lines: &str, width: f32) -> View {
        let mut code = view::col(self.ids.next())
            .radius(self.cx.theme.radius_md)
            .fill(Role::ControlFill)
            .padding(self.cx.theme.spacing.md);
        for line in lines.lines() {
            code = code.child(
                view::text(
                    self.ids.next(),
                    line,
                    style(
                        self.cx.theme.type_scale.caption,
                        Weight::Regular,
                        true,
                        Role::TextLo,
                    ),
                )
                .max_width(width),
            );
        }
        code
    }
}

fn describe(all: &[&ServiceItem], scope: &Scope, name: &str) -> Option<String> {
    all.iter()
        .find(|item| item.scope == *scope && item.unit == name)
        .map(|item| item.description.clone())
        .filter(|text| !text.is_empty() && text != name)
}

/// The dialog's card for `dialog` in a window of `cx.size`.
pub fn view(dialog: &Dialog, env: &Env, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let size = match dialog {
        Dialog::Batch(_) => DialogSize::Wide,
        _ => DialogSize::Base,
    };
    let room = (size.width(cx.size.0, theme) - 2.0 * theme.spacing.lg).max(0.0);
    let p = Paint {
        ids: Ids(Cell::new(0)),
        cx,
        room,
    };
    let title = |text: &str| {
        p.text(
            text,
            theme.type_scale.title,
            Weight::Semibold,
            Role::TextHi,
            room,
        )
    };
    let para = |text: &str| {
        p.text(
            text,
            theme.type_scale.body,
            Weight::Regular,
            Role::TextLo,
            room,
        )
    };
    let mut buttons = view::row(Key::named("barita-svc-dialog-buttons")).gap(cx.theme.spacing.sm);
    buttons.style.justify_content = JustifyContent::FLEX_END;
    let mut body = view::col(Key::named("barita-svc-dialog-body")).gap(cx.theme.spacing.md);
    match dialog {
        Dialog::Batch(plan) => {
            body = batch_body(body, plan, env, &p);
            buttons = buttons
                .child(button(
                    cancel_key(),
                    copy::services::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ))
                .child(button(
                    ok_key(),
                    match plan.op {
                        Op::Disable => copy::services::DISABLE,
                        Op::Mask => copy::services::MASK,
                        Op::Stop => copy::services::OK_STOP,
                    },
                    if matches!(plan.op, Op::Mask | Op::Stop) {
                        ButtonKind::Destructive
                    } else {
                        ButtonKind::Main
                    },
                    plan.ready(),
                    cx,
                ));
        }
        Dialog::Wait { title: text } => {
            let mut waiting =
                view::row(Key::named("barita-svc-dialog-waiting")).gap(cx.theme.spacing.sm);
            waiting.style.align_items = AlignItems::CENTER;
            waiting = waiting
                .child(spinner(Key::named("barita-svc-dialog-spinner"), cx))
                .child(p.text(
                    copy::services::WAITING,
                    theme.type_scale.body,
                    Weight::Regular,
                    Role::TextHi,
                    room,
                ));
            body = body
                .child(title(text))
                .child(waiting)
                .child(para(copy::services::WAIT_NOTE));
            buttons = buttons.child(button(
                cancel_key(),
                copy::services::CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            ));
        }
        Dialog::NoAgent { command } => {
            body = body
                .child(title(copy::services::NO_AGENT_TITLE))
                .child(para(copy::services::NO_AGENT_TEXT))
                .child(para(copy::services::NO_AGENT_HINT))
                .child(p.lines(command, room - 2.0 * cx.theme.spacing.md));
            buttons = buttons
                .child(button(
                    copy_key(),
                    copy::states::COPY_COMMAND,
                    ButtonKind::Normal,
                    true,
                    cx,
                ))
                .child(button(
                    ok_key(),
                    copy::services::UNDERSTOOD,
                    ButtonKind::Main,
                    true,
                    cx,
                ));
        }
        Dialog::Failed {
            title: text,
            text: reason,
            detail,
            manual,
        } => {
            body = body.child(title(text)).child(para(reason));
            if let Some(detail) = detail {
                body = body.child(p.lines(detail, room - 2.0 * cx.theme.spacing.md));
            }
            if let Some(manual) = manual {
                body = body
                    .child(para(copy::services::MANUAL_HINT))
                    .child(p.lines(manual, room - 2.0 * cx.theme.spacing.md));
            }
            buttons = buttons.child(button(
                ok_key(),
                copy::services::UNDERSTOOD,
                ButtonKind::Main,
                true,
                cx,
            ));
        }
    }
    sized(size, body.child(buttons))
}

fn batch_body(mut body: View, plan: &Plan, env: &Env, p: &Paint<'_, '_>) -> View {
    let theme = p.cx.theme;
    let room = p.room;
    let inner = (room - 2.0 * p.cx.theme.spacing.md).max(0.0);
    let (word, lead, group) = match plan.op {
        Op::Disable => (
            "disable",
            copy::services::LEAD_DISABLE,
            copy::services::GROUP_DISABLE,
        ),
        Op::Mask => (
            "mask",
            copy::services::LEAD_MASK,
            copy::services::GROUP_MASK,
        ),
        Op::Stop => (
            "stop",
            copy::services::LEAD_STOP,
            copy::services::GROUP_STOP,
        ),
    };
    let verb_icon = match plan.op {
        Op::Disable => "power",
        Op::Mask => "lock",
        Op::Stop => "circle-stop",
    };
    let area = env.source.area(Area::Services);
    let all = source::services(&area);
    let roomy = p.cx.size.1 >= ROOMY;
    let rows = if roomy { ROWS } else { SHORT_ROWS };
    let described = |name: &str| {
        if roomy {
            describe(&all, &plan.scope, name)
        } else {
            None
        }
    };

    body = body
        .child(p.text(
            &copy::services::dialog_title(word, &plan.unit),
            theme.type_scale.title,
            Weight::Semibold,
            Role::TextHi,
            room,
        ))
        .child(p.text(
            lead,
            theme.type_scale.body,
            Weight::Regular,
            Role::TextLo,
            room,
        ));

    // The changed group: the unit and a switch per trigger.
    let mut changed = vec![p.caption(group, Role::TextFaint, inner)];
    let mut first = view::row(p.ids.next())
        .gap(p.cx.theme.spacing.sm)
        .children([
            view::icon(p.ids.next(), verb_icon, icon::SM).tint(Role::TextLo),
            p.named(
                &plan.unit,
                Some(plan.description.as_str()).filter(|d| !d.is_empty() && *d != plan.unit),
                inner - icon::SM - p.cx.theme.spacing.sm,
            ),
        ]);
    first.style.align_items = AlignItems::CENTER;
    changed.push(first);
    let label_room = (inner - control::CHECK_CAPSULE_WIDTH - p.cx.theme.spacing.sm).max(1.0);
    for (at, trigger) in plan.triggers.iter().enumerate() {
        let note = trigger
            .lock
            .clone()
            .unwrap_or_else(|| copy::services::trigger_note(&trigger.unit));
        let mut row = view::row(p.ids.next())
            .gap(p.cx.theme.spacing.sm)
            .children([
                check_capsule(trigger_key(at), trigger.included(), trigger.free(), p.cx)
                    .label(copy::services::include(&trigger.unit)),
                p.named(&trigger.unit, Some(&note), label_room),
            ]);
        row.style.align_items = AlignItems::CENTER;
        changed.push(row);
    }
    body = body.child(p.boxed(changed));

    if plan.op != Op::Stop {
        let mut row = view::row(p.ids.next())
            .gap(p.cx.theme.spacing.sm)
            .children([
                check_capsule(now_key(), plan.now, true, p.cx).label(copy::services::NOW),
                p.caption(
                    if plan.active {
                        copy::services::NOW
                    } else {
                        copy::services::NOW_STOPPED
                    },
                    Role::TextHi,
                    (room - control::CHECK_CAPSULE_WIDTH - p.cx.theme.spacing.sm).max(1.0),
                ),
            ]);
        row.style.align_items = AlignItems::CENTER;
        body = body.child(row);
    }

    match &plan.answer {
        Answer::Pending => {
            body = body.child(p.caption(copy::services::CALCULATING, Role::TextFaint, room));
        }
        Answer::Refused(text) | Answer::Failed(text) => {
            body = body.child(p.note("circle-alert", text, Role::Danger));
        }
        Answer::Ready(effects) => {
            let mut inside = vec![plan.unit.as_str()];
            inside.extend(
                plan.triggers
                    .iter()
                    .filter(|t| t.included())
                    .map(|t| t.unit.as_str()),
            );
            let reach = reach(effects, &inside);
            for (label, (names, more)) in [
                (copy::services::STOPS_WITH, &reach.stops_with),
                (copy::services::CANNOT_START, &reach.cannot_start),
            ] {
                if names.is_empty() && *more == 0 {
                    continue;
                }
                let mut lines =
                    vec![view::row(p.ids.next())
                        .gap(p.cx.theme.spacing.sm)
                        .children([
                            view::icon(p.ids.next(), "circle-alert", icon::SM).tint(Role::Warning),
                            p.caption(label, Role::TextFaint, inner),
                        ])];
                for name in names.iter().take(rows) {
                    lines.push(p.named(name, described(name).as_deref(), inner));
                }
                let hidden = names.len().saturating_sub(rows) + *more as usize;
                if hidden > 0 {
                    lines.push(p.caption(&copy::services::more(hidden), Role::TextFaint, inner));
                }
                body = body.child(p.boxed(lines));
            }
            if plan.op != Op::Stop && !reach.wanted_by.0.is_empty() {
                body = body.child(p.note(
                    "info",
                    &copy::services::boot_line(&reach.wanted_by.0, reach.wanted_by.1),
                    Role::TextFaint,
                ));
            }
            // A trigger left out still starts the unit unless it is inert (not enabled, not
            // running); one Calisto never touches (no item, a path) stays in the warning.
            let left: Vec<String> = reach
                .triggered_by
                .0
                .iter()
                .filter(|name| {
                    plan.triggers
                        .iter()
                        .find(|t| t.unit == **name)
                        .is_none_or(|t| !t.inert)
                })
                .cloned()
                .collect();
            if plan.op != Op::Stop && !left.is_empty() {
                body = body.child(p.note(
                    "circle-alert",
                    &copy::services::without_triggers(&left, reach.triggered_by.1),
                    Role::Warning,
                ));
            }
        }
    }
    let system = plan.scope == Scope::System;
    body.child(p.note(
        if system { "key" } else { "info" },
        if system {
            copy::services::PASSWORD_SYSTEM
        } else {
            copy::services::PASSWORD_USER
        },
        Role::TextFaint,
    ))
}
