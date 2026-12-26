//! Inicio's unit card and the marks of Calisto's changes: protection, state, buttons, «mine» line.

use std::collections::HashMap;

use calisto_client::{
    unit_op_applies, valid_unit_name, ActionKind, JournalItem, JournalState, Scope, ServiceItem,
    UnitOp,
};
use celestina_app::{
    controls::{button_with_icon, card, ButtonKind},
    table::cut_to_width,
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, LengthPercentage};

use super::Services;
use crate::{
    clock::{self, Zone},
    copy,
    widgets::{chip, note_height, style},
};

/// What Calisto can do to a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Disable,
    Mask,
    Stop,
}

impl Op {
    fn of(kind: &ActionKind) -> Option<Op> {
        match kind {
            ActionKind::UnitDisable => Some(Op::Disable),
            ActionKind::UnitMask => Some(Op::Mask),
            ActionKind::UnitStop => Some(Op::Stop),
            _ => None,
        }
    }

    fn wire(self) -> UnitOp {
        match self {
            Op::Disable => UnitOp::Disable,
            Op::Mask => UnitOp::Mask,
            Op::Stop => UnitOp::Stop,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Op::Disable => "disable",
            Op::Mask => "mask",
            Op::Stop => "stop",
        }
    }
}

/// Why Calisto never touches a unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Protection {
    None,
    /// On Calisto's own list.
    Name,
    /// Protected units need it: their names, and how many more Calisto did not list.
    Rule(Vec<String>, u32),
}

pub fn protection(item: &ServiceItem) -> Protection {
    let by = item.protected_by.as_deref().unwrap_or_default();
    if item.protected {
        Protection::Name
    } else if by.is_empty() {
        Protection::None
    } else {
        Protection::Rule(by.to_vec(), item.protected_by_more)
    }
}

/// «Desactivar» works when the unit starts by itself or an enabled socket or timer starts it.
pub fn can_disable(item: &ServiceItem, all: &[&ServiceItem]) -> bool {
    unit_op_applies(&UnitOp::Disable, &item.enabled, &item.active)
        || item
            .triggered_by
            .iter()
            .flatten()
            .filter_map(|name| {
                all.iter()
                    .find(|other| other.scope == item.scope && other.unit == *name)
            })
            .any(|trigger| trigger.enabled == "enabled")
}

/// Whether `op` applies to the unit as it is now and its name can go to Calisto.
pub fn allows(op: Op, item: &ServiceItem) -> bool {
    valid_unit_name(&item.unit) && unit_op_applies(&op.wire(), &item.enabled, &item.active)
}

/// Whether the unit is still as `op` left it: a record that was undone, or a unit put back by
/// hand, no longer marks it.
pub fn holds(op: Op, item: &ServiceItem) -> bool {
    match op {
        Op::Disable => item.enabled == "disabled",
        Op::Mask => is_masked(item),
        Op::Stop => item.active != "active",
    }
}

pub fn is_masked(item: &ServiceItem) -> bool {
    item.enabled.starts_with("masked")
}

pub(super) fn can_mask(item: &ServiceItem) -> bool {
    unit_op_applies(&UnitOp::Mask, &item.enabled, &item.active)
}

/// A change of Calisto's that a unit is part of, still applied and undoable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mine {
    /// The journal record: what «Deshacer» undoes.
    pub id: String,
    pub op: Op,
    /// The record also stopped the unit (`op` is not a stop).
    pub and_stop: bool,
    /// ISO stamp of the record.
    pub at: String,
    /// The unit whose change took this one along, when the record's first unit is another.
    pub via: Option<String>,
    /// The other units changed the same way in the same record.
    pub also: Vec<String>,
}

fn bare(key: &str) -> String {
    key.split_once(':').map_or(key, |(_, unit)| unit).to_owned()
}

/// Record order: the number of `j-NNNNNN`, else the text.
fn record_order(a: &str, b: &str) -> std::cmp::Ordering {
    let number = |key: &str| {
        let digits: String = key.chars().filter(char::is_ascii_digit).collect();
        digits.parse::<u64>().ok()
    };
    match (number(a), number(b)) {
        (Some(x), Some(y)) => x.cmp(&y).then_with(|| a.cmp(b)),
        _ => a.cmp(b),
    }
}

/// The newest applied, undoable record of each unit it names that `holds` still (the unit is as
/// the record left it), by unit key.
pub fn marks(journal: &[&JournalItem], holds: impl Fn(&str, Op) -> bool) -> HashMap<String, Mine> {
    let mut records: Vec<&&JournalItem> = journal
        .iter()
        .filter(|record| record.state == JournalState::Applied && record.undoable)
        .collect();
    records.sort_by(|a, b| record_order(&b.key, &a.key));
    let mut found: HashMap<String, Mine> = HashMap::new();
    for record in records {
        let entries: Vec<(&str, Op)> = record
            .summary
            .iter()
            .filter_map(|s| Some((s.unit.as_deref()?, Op::of(&s.kind)?)))
            .collect();
        let first = entries.first().map(|(unit, _)| *unit);
        for (unit, _) in &entries {
            if found.contains_key(*unit) {
                continue;
            }
            let mine_ops: Vec<Op> = entries
                .iter()
                .filter(|(other, _)| other == unit)
                .map(|(_, op)| *op)
                .collect();
            let op = mine_ops
                .iter()
                .copied()
                .find(|op| *op != Op::Stop)
                .unwrap_or(Op::Stop);
            if !holds(unit, op) {
                continue;
            }
            let and_stop = op != Op::Stop && mine_ops.contains(&Op::Stop);
            let via = first.filter(|first| first != unit).map(bare);
            let mut also: Vec<String> = Vec::new();
            if via.is_none() {
                for (other, other_op) in &entries {
                    let name = bare(other);
                    if other != unit && *other_op == op && !also.contains(&name) {
                        also.push(name);
                    }
                }
            }
            found.insert(
                (*unit).to_owned(),
                Mine {
                    id: record.key.clone(),
                    op,
                    and_stop,
                    at: record.at.clone(),
                    via,
                    also,
                },
            );
        }
    }
    found
}

/// The «mine» line's text, the time in `zone`.
pub fn mine_text(mine: &Mine, zone: &Zone) -> String {
    let at = clock::parse_iso(&mine.at).map_or_else(|| mine.at.clone(), |t| zone.day_time(t));
    copy::services::mine(
        mine.op.word(),
        mine.and_stop,
        &at,
        mine.via.as_deref(),
        &mine.also,
    )
}

/// The row's second line for a unit Calisto changed.
pub fn changed_sub(unit: &str, mine: &Mine) -> String {
    copy::services::changed(unit, mine.op.word())
}

/// What the card needs from the page.
pub struct Input<'a> {
    pub item: &'a ServiceItem,
    pub all: &'a [&'a ServiceItem],
    pub mine: Option<&'a Mine>,
    pub zone: &'a Zone,
    /// Calisto lists the unit actions.
    pub can_act: bool,
    /// A call is on its way: every button is off.
    pub pending: bool,
}

const BUTTON: f32 = celestina_tokens::generated::control::CAPSULE_BUTTON_HEIGHT;
const HEAD: f32 = 36.0;
const GAP: f32 = 4.0;
/// The room the «Deshacer» button takes beside its line.
const UNDO_ROOM: f32 = 140.0;

struct Note {
    icon: &'static str,
    text: String,
    undo: bool,
}

fn line_height(cx: &ViewCx<'_>) -> f32 {
    cx.theme.type_scale.caption * 1.45
}

/// The card of `input` `width` wide and its height. `compact` joins the facts in one line.
pub fn build(input: &Input<'_>, width: f32, compact: bool, cx: &ViewCx<'_>) -> (View, f32) {
    let theme = cx.theme;
    let item = input.item;
    let inner = (width - 2.0 * spacing::CARD_INSET - 2.0 * spacing::MD).max(0.0);
    let masked = is_masked(item);
    let protection = protection(item);

    let mut facts = vec![if item.required_by.is_empty() {
        copy::services::NOBODY_ASKS.to_owned()
    } else {
        copy::services::required_by(&item.required_by, item.required_by_more)
    }];
    if let Some(units) = item.triggered_by.as_ref().filter(|u| !u.is_empty()) {
        facts.push(copy::services::triggered_by(units));
    }
    if !item.listens.is_empty() {
        let addresses: Vec<String> = item
            .listens
            .iter()
            .map(|text| {
                text.split_once(':')
                    .map_or(text.clone(), |(_, rest)| rest.to_owned())
            })
            .collect();
        facts.push(copy::services::listens(&addresses));
    }
    if compact {
        facts = vec![facts.join(" · ")];
    }

    let mut notes: Vec<Note> = Vec::new();
    match &protection {
        Protection::None => {}
        Protection::Name => notes.push(Note {
            icon: "lock",
            text: copy::services::PROTECTED_BY_NAME.to_owned(),
            undo: false,
        }),
        Protection::Rule(names, more) => notes.push(Note {
            icon: "lock",
            text: copy::services::protected_by_rule(names, *more),
            undo: false,
        }),
    }
    let protected = protection != Protection::None;
    if input.mine.is_none() && masked {
        notes.push(Note {
            icon: "info",
            text: copy::services::HAND_MASKED.to_owned(),
            undo: false,
        });
    }
    if !protected && input.mine.is_none() && !can_disable(item, input.all) && !masked {
        notes.push(Note {
            icon: "info",
            text: if item.enabled == "static" {
                copy::services::STATIC_NOTE
            } else {
                copy::services::NOTHING_TO_DISABLE
            }
            .to_owned(),
            undo: false,
        });
    }
    if let Some(mine) = input.mine {
        notes.push(Note {
            icon: "undo",
            text: mine_text(mine, input.zone),
            undo: input.can_act,
        });
    }
    if !input.can_act {
        notes.push(Note {
            icon: "info",
            text: copy::services::LOOK_ONLY.to_owned(),
            undo: false,
        });
    }

    let part = |n: u64| Key::indexed("barita-services-card", n);
    let caption = theme.type_scale.caption;
    let line = line_height(cx);
    let mut blocks: Vec<View> = Vec::new();
    let mut height = 0.0;

    let title = if item.description.is_empty() {
        &item.unit
    } else {
        &item.description
    };
    let sub = format!(
        "{} · {}",
        item.unit,
        item.package
            .as_deref()
            .unwrap_or(copy::services::NO_PACKAGE)
    );
    let chips_room = 3.0 * 96.0;
    let names_room = (inner - chips_room).max(0.0);
    let first = style(
        theme.type_scale.row_title,
        Weight::Semibold,
        false,
        Role::TextHi,
    );
    let second = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let names = view::col(part(10)).width(names_room).child(view::text(
        part(11),
        &cut_to_width(title, first.size, names_room),
        first,
    ));
    let names = names.child(view::text(
        part(12),
        &cut_to_width(&sub, second.size, names_room),
        second,
    ));
    let scope_word = match item.scope {
        Scope::System => copy::services::SYSTEM,
        _ => copy::services::USER,
    };
    let enabled_word = copy::services::enabled(&item.enabled);
    let running = item.active == "active";
    let chip_of = |n: u64, text: &str, role: Role| chip(part(n), part(n + 1), text, role, theme);
    let mut chips = view::row(part(13)).gap(spacing::SM).children([
        chip_of(20, scope_word, Role::BadgeAccentFill),
        chip_of(
            22,
            &enabled_word,
            if masked {
                Role::Warning
            } else {
                Role::ControlFill
            },
        ),
        chip_of(
            24,
            if running {
                copy::services::RUNNING
            } else {
                copy::services::STOPPED
            },
            if running {
                Role::Success
            } else {
                Role::ControlFill
            },
        ),
    ]);
    chips.style.align_items = AlignItems::CENTER;
    let mut spacer = view::row(part(14)).grow();
    spacer.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let mut head = view::row(part(15))
        .width(inner)
        .height(HEAD)
        .gap(spacing::SM)
        .children([names, spacer, chips]);
    head.style.align_items = AlignItems::CENTER;
    blocks.push(head);
    height += HEAD;

    for (at, text) in facts.iter().enumerate() {
        let ink = style(caption, Weight::Regular, false, Role::TextLo);
        blocks.push(view::text(
            Key::indexed("barita-services-fact", at as u64),
            &cut_to_width(text, ink.size, inner),
            ink,
        ));
        height += line + GAP;
    }

    for (at, note) in notes.iter().enumerate() {
        let undo_room = if note.undo { UNDO_ROOM } else { 0.0 };
        let room = (inner - undo_room).max(1.0);
        let text_height = note_height(&note.text, room, theme);
        let row_height = if note.undo {
            text_height.max(BUTTON)
        } else {
            text_height
        };
        let tag = at as u64;
        let mut row = view::row(Key::indexed("barita-services-note-row", tag))
            .width(inner)
            .height(row_height)
            .gap(spacing::SM);
        row = row
            .child(
                view::icon(
                    Key::indexed("barita-services-note-icon", tag),
                    note.icon,
                    icon::SM,
                )
                .tint(Role::TextFaint),
            )
            .child(
                view::text(
                    Key::indexed("barita-services-note-text", tag),
                    &note.text,
                    style(
                        caption,
                        Weight::Regular,
                        false,
                        if note.icon == "undo" {
                            Role::AccentLink
                        } else {
                            Role::TextLo
                        },
                    ),
                )
                .max_width((room - icon::SM - spacing::SM).max(1.0)),
            );
        if note.undo {
            let mut push = view::row(Key::indexed("barita-services-note-gap", tag)).grow();
            push.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
            row = row.child(push).child(button_with_icon(
                Services::undo_key(),
                "rotate-ccw",
                copy::services::UNDO,
                ButtonKind::Normal,
                !input.pending,
                cx,
            ));
        }
        row.style.align_items = if note.undo {
            AlignItems::CENTER
        } else {
            AlignItems::FLEX_START
        };
        blocks.push(row);
        height += row_height + GAP;
    }

    let mut actions = view::row(part(16))
        .width(inner)
        .height(BUTTON)
        .gap(spacing::SM);
    actions.style.align_items = AlignItems::CENTER;
    if input.can_act && !protected && input.mine.is_none() {
        // An unnamed-for-Calisto unit (a path, a template) never leaves the client.
        let off = input.pending || !valid_unit_name(&item.unit);
        actions = actions.child(button_with_icon(
            Services::disable_key(),
            "power",
            copy::services::DISABLE,
            ButtonKind::Normal,
            !off && can_disable(item, input.all),
            cx,
        ));
        if !masked {
            actions = actions.child(button_with_icon(
                Services::mask_key(),
                "lock",
                copy::services::MASK,
                ButtonKind::Normal,
                !off && can_mask(item),
                cx,
            ));
        }
        if running {
            actions = actions.child(button_with_icon(
                Services::stop_key(),
                "circle-stop",
                copy::services::STOP,
                ButtonKind::Normal,
                !off,
                cx,
            ));
        }
    }
    let mut push = view::row(part(17)).grow();
    push.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    actions = actions.child(push).child(button_with_icon(
        Services::hematita_key(),
        "toolbox",
        copy::services::OPEN_IN_HEMATITA,
        ButtonKind::Normal,
        true,
        cx,
    ));
    blocks.push(actions);
    height += BUTTON;

    let mut body = view::col(part(18)).gap(GAP).children(blocks);
    body.style.padding.left = LengthPercentage::length(spacing::MD);
    body.style.padding.right = LengthPercentage::length(spacing::MD);
    body.style.padding.top = LengthPercentage::length(spacing::SM);
    body.style.padding.bottom = LengthPercentage::length(spacing::SM);
    let total = height + 2.0 * (spacing::SM + spacing::CARD_INSET);
    (
        card(Key::named("barita-services-detail"), vec![body], cx).width(width),
        total,
    )
}
