//! Sensores: every hwmon chip as a card, every channel as a row, in one list
//! the keyboard crosses by card (plan `2026-12-13-hematita-rust-plan.md`,
//! unit H4; the Qt build's `SensorsPage.qml`, `SensorChipCard.qml` and
//! `SensorRow.qml`).
//!
//! The page keeps the session's lowest and highest reading of every channel
//! (the Qt hub's `fold_extremes`), reads the load of a temperature against
//! its critical limit and of a power against its cap, and shows each row as
//! `label · extremes · limit` beside the value. Nothing here acts on the
//! machine: there is nothing to act on.

use std::{
    cell::Cell,
    collections::{hash_map::DefaultHasher, HashMap, HashSet},
    hash::{Hash, Hasher},
    sync::Arc,
};

use celestina_app::{
    controls::{card as card_surface, section_label},
    list::{list, ListOutcome, ListState, Rows},
    AppCx, Key, TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, spacing};
use celestina_ui::view;
use hematita_core::sensors::ChannelKind;
use hematita_engine::{
    publish,
    sampler::{Section, SensorSnapshot, Snapshot},
};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto};

use crate::{
    copy,
    processes::table::{cut_to_width, page_area, text_style},
    section::{SectionMessage, SectionView},
};

#[cfg(test)]
mod tests;

/// The eyebrow row naming a chip. Token candidate.
const EYEBROW_HEIGHT: f32 = 28.0;
/// The room between two cards.
const CARD_GAP: f32 = spacing::LG;
/// The window's height before the first frame says its own.
const FIRST_VIEWPORT: f32 = 400.0;
/// How wide a glyph is as a share of its type size, for cutting a text to
/// its cell (the toolkit's views have no measure).
const VALUE_GLYPH_SHARE: f32 = 0.6;

/// How hard a channel is working, from the engine's thresholds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Normal,
    Elevated,
    Critical,
}

impl Load {
    fn of(name: &str) -> Load {
        match name {
            "critical" => Load::Critical,
            "elevated" => Load::Elevated,
            _ => Load::Normal,
        }
    }
}

/// One channel as its row shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelRow {
    id: u64,
    pub kind: ChannelKind,
    pub label: String,
    pub value: String,
    pub extremes: String,
    pub limit: String,
    pub load: Load,
}

impl ChannelRow {
    /// The second line: the extremes, then the limit when the chip has one.
    pub fn detail(&self) -> String {
        if self.limit.is_empty() {
            self.extremes.clone()
        } else {
            format!("{} · {}", self.extremes, self.limit)
        }
    }
}

/// One chip as its card shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    id: u64,
    pub title: String,
    pub rows: Vec<ChannelRow>,
}

impl Card {
    fn height(&self) -> f32 {
        2.0 * spacing::CARD_INSET + EYEBROW_HEIGHT + self.rows.len() as f32 * spacing::ROW_HEIGHT
    }
}

/// The page of Sensores.
pub struct Sensors {
    cards: Vec<Card>,
    /// Why the chips cannot be listed at all, while they cannot.
    unavailable: Option<String>,
    /// `chip key/driver/kind/index` → the session's (lowest, highest).
    extremes: HashMap<String, (f64, f64)>,
    list: ListState,
    tops: Vec<f32>,
    viewport: Cell<f32>,
}

impl Default for Sensors {
    fn default() -> Self {
        Sensors::new()
    }
}

impl Sensors {
    pub fn new() -> Sensors {
        Sensors {
            cards: Vec::new(),
            unavailable: None,
            extremes: HashMap::new(),
            list: ListState::new(),
            tops: vec![0.0],
            viewport: Cell::new(FIRST_VIEWPORT),
        }
    }

    /// The cards, in the chips' order.
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    /// The reason the chips cannot be read, while they cannot.
    pub fn unavailable(&self) -> Option<&str> {
        self.unavailable.as_deref()
    }

    /// The card the cursor stands on.
    pub fn cursor(&self) -> Option<usize> {
        self.list.cursor()
    }

    pub fn list_key(&self) -> Key {
        Key::named("hematita-sensors-list")
    }

    /// The key of the card of the chip `key` (`hwmonN`).
    pub fn card_key(chip: &str) -> Key {
        Key::indexed("hematita-sensors-card", id_of(&[chip]))
    }

    /// The key of the row of one channel.
    pub fn row_key(chip: &str, kind: ChannelKind, index: u32) -> Key {
        Key::indexed(
            "hematita-sensors-row",
            id_of(&[chip, kind.as_str(), &index.to_string()]),
        )
    }

    /// Takes a snapshot's chips; true when what the page shows changed.
    pub fn weave(&mut self, snapshot: &Snapshot) -> bool {
        let chips = match &snapshot.sensors {
            Section::Unavailable(reason) => {
                // The extremes stay: a read that fails once is not a new
                // session.
                let changed = self.unavailable.as_deref() != Some(reason.path.as_str())
                    || !self.cards.is_empty();
                self.unavailable = Some(reason.path.clone());
                self.cards.clear();
                self.relayout();
                return changed;
            }
            Section::Available(SensorSnapshot { chips }) => chips,
        };
        self.unavailable = None;
        self.fold(chips);
        let mut totals: HashMap<&str, usize> = HashMap::new();
        for chip in chips {
            *totals.entry(chip.name.as_str()).or_default() += 1;
        }
        let mut ordinals: HashMap<&str, usize> = HashMap::new();
        let cards: Vec<Card> = chips
            .iter()
            .map(|chip| {
                let ordinal = ordinals.entry(chip.name.as_str()).or_default();
                *ordinal += 1;
                let total = totals.get(chip.name.as_str()).copied().unwrap_or(1);
                Card {
                    id: id_of(&[&chip.key]),
                    title: copy::sensors::chip_title(&chip.name, *ordinal, total),
                    rows: chip
                        .channels
                        .iter()
                        .map(|channel| self.row_of(&chip.key, &chip.name, channel))
                        .collect(),
                }
            })
            .collect();
        let changed = cards != self.cards;
        self.cards = cards;
        self.relayout();
        changed
    }

    /// Widens each channel's extremes with this tick's reading, and lets go of
    /// the extremes of a chip that left (an index handed to another device
    /// starts fresh).
    fn fold(&mut self, chips: &[hematita_core::sensors::Chip]) {
        let present: HashSet<String> = chips
            .iter()
            .map(|chip| extreme_prefix(&chip.key, &chip.name))
            .collect();
        self.extremes
            .retain(|key, _| present.iter().any(|prefix| key.starts_with(prefix)));
        for chip in chips {
            for channel in &chip.channels {
                let key = extreme_key(&chip.key, &chip.name, channel.kind, channel.index);
                let folded = fold_extremes(self.extremes.get(&key).copied(), channel.value);
                self.extremes.insert(key, folded);
            }
        }
    }

    fn row_of(
        &self,
        chip_key: &str,
        chip_name: &str,
        channel: &hematita_core::sensors::Channel,
    ) -> ChannelRow {
        let kind = channel.kind;
        let (min, max) = self
            .extremes
            .get(&extreme_key(chip_key, chip_name, kind, channel.index))
            .copied()
            .unwrap_or((channel.value, channel.value));
        let unit = kind.unit();
        let with_unit = |value: f64| format!("{} {unit}", number(kind, value));
        let limit = match (channel.limit_crit, channel.limit_max) {
            (Some(crit), _) if crit > 0.0 => copy::sensors::critical(&with_unit(crit)),
            (_, Some(max)) if max > 0.0 => copy::sensors::limit(&with_unit(max)),
            _ => String::new(),
        };
        let load = match kind {
            ChannelKind::Temperature => publish::thermal_load(channel.value, channel.limit_crit),
            // A power channel's cap is its `max`.
            ChannelKind::Power => publish::power_load(channel.value, channel.limit_max),
            _ => "normal",
        };
        ChannelRow {
            id: id_of(&[chip_key, kind.as_str(), &channel.index.to_string()]),
            kind,
            label: if channel.label.is_empty() {
                copy::sensors::kind_word(kind.as_str(), channel.index)
            } else {
                copy::sensors::label_word(&channel.label)
            },
            value: with_unit(channel.value),
            extremes: copy::sensors::extremes(&number(kind, min), &number(kind, max)),
            limit,
            load: Load::of(load),
        }
    }

    /// The cards' heights changed: the prefix sums and the cursor follow, the
    /// scroll offset stays (a refresh does not take the person's place).
    fn relayout(&mut self) {
        self.tops = Rows::tops(self.cards.iter().map(|card| card.height() + CARD_GAP));
        let last = self.cards.len().checked_sub(1);
        let cursor = self.list.cursor().and_then(|at| last.map(|l| at.min(l)));
        self.list.set_cursor(cursor);
    }

    // ── Events ──────────────────────────────────────────────────────────

    /// What the page does with an event; true when it asks for a frame.
    pub fn handle(&mut self, ev: &UiEvent) -> bool {
        match *ev {
            UiEvent::Scroll(_, _, dy) => {
                self.list.scroll_mut().wheel(dy);
                true
            }
            UiEvent::Key(key, listkey, mods) if key == self.list_key() => {
                let rows = Rows::Varied(&self.tops);
                self.list.key(listkey, mods, rows, self.viewport.get()) == ListOutcome::Moved
            }
            _ => false,
        }
    }

    // ── View ────────────────────────────────────────────────────────────

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let (width, height) = page_area(cx.size);
        self.viewport.set(height);
        let page = view::col(Key::named("hematita-sensors-page")).size(width, height);
        if let Some(path) = &self.unavailable {
            let style = text_style(
                cx.theme.type_scale.body,
                Weight::Regular,
                false,
                Role::Danger,
            );
            let cut = cut_to_width(&copy::sensors::unreadable(path), style.size, width);
            return page.child(view::text(Key::named("hematita-sensors-note"), &cut, style));
        }
        let rows = Rows::Varied(&self.tops);
        page.child(list(
            self.list_key(),
            &self.list,
            rows,
            height,
            |at| match self.cards.get(at) {
                Some(card) => self.card_view(card, width, cx),
                None => view::col(Key::indexed("hematita-sensors-card", u64::MAX)).height(0.0),
            },
        ))
    }

    fn card_view(&self, card: &Card, width: f32, cx: &ViewCx<'_>) -> View {
        let part = |n: u64| Key::indexed("hematita-sensors-part", card.id * 8 + n);
        let mut eyebrow = section_label(part(0), &card.title, cx).height(EYEBROW_HEIGHT);
        eyebrow.style.align_items = AlignItems::CENTER;
        let inner = width - 2.0 * spacing::CARD_INSET;
        let mut children = vec![eyebrow];
        children.extend(card.rows.iter().map(|row| self.row_view(row, inner, cx)));
        let body = card_surface(Key::indexed("hematita-sensors-card", card.id), children, cx);
        let mut entry = view::col(part(1))
            .width(width)
            .height(card.height() + CARD_GAP);
        entry.style.min_size.width = LengthPercentageAuto::length(0.0);
        entry.child(body.height(card.height()))
    }

    fn row_view(&self, row: &ChannelRow, inner: f32, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let part = |n: u64| Key::indexed("hematita-sensors-cell", row.id * 8 + n);
        let ink = match row.load {
            Load::Critical => Role::Danger,
            Load::Elevated => Role::Warning,
            Load::Normal => kind_role(row.kind),
        };
        let dot = view::col(part(0))
            .size(
                control::STATUS_INDICATOR_SIZE,
                control::STATUS_INDICATOR_SIZE,
            )
            .radius(control::STATUS_INDICATOR_SIZE / 2.0)
            .fill(ink);
        let value_style = text_style(theme.type_scale.row_title, Weight::Semibold, true, ink);
        let value_width = row.value.chars().count() as f32 * value_style.size * VALUE_GLYPH_SHARE;
        let room = (inner
            - 2.0 * spacing::LG
            - control::STATUS_INDICATOR_SIZE
            - value_width
            - 2.0 * spacing::MD)
            .max(0.0);
        let title = text_style(
            theme.type_scale.row_title,
            Weight::Regular,
            false,
            Role::TextHi,
        );
        let second = text_style(
            theme.type_scale.row_secondary,
            Weight::Regular,
            true,
            Role::TextLo,
        );
        let mut labels = view::col(part(1)).width(room).clip();
        labels.style.justify_content = JustifyContent::CENTER;
        let labels = labels
            .child(view::text(
                part(2),
                &cut_to_width(&row.label, title.size, room),
                title,
            ))
            .child(view::text(
                part(3),
                &cut_to_width(&row.detail(), second.size, room),
                second,
            ));
        let mut spacer = view::row(part(4)).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        let mut node = view::row(Key::indexed("hematita-sensors-row", row.id))
            .height(spacing::ROW_HEIGHT)
            .gap(spacing::MD)
            .clip()
            .children([
                dot,
                labels,
                spacer,
                view::text(part(5), &row.value, value_style),
            ]);
        node.style.align_items = AlignItems::CENTER;
        node.style.padding.left = LengthPercentage::length(spacing::LG);
        node.style.padding.right = LengthPercentage::length(spacing::LG);
        node
    }
}

/// Each kind reads in its own colour; a load overrides it.
fn kind_role(kind: ChannelKind) -> Role {
    match kind {
        ChannelKind::Temperature => Role::GlyphAccentCoral,
        ChannelKind::Fan => Role::GlyphAccentCyan,
        ChannelKind::Voltage => Role::GlyphAccentViolet,
        ChannelKind::Power => Role::GlyphAccentGreen,
        ChannelKind::Current => Role::GlyphAccentAmber,
    }
}

/// A reading in the decimal comma and without a thousands separator.
pub fn number(kind: ChannelKind, value: f64) -> String {
    let digits = match kind {
        ChannelKind::Fan => 0,
        ChannelKind::Voltage => 3,
        _ => 1,
    };
    format!("{value:.digits$}").replace('.', ",")
}

/// The extremes after seeing `value`: the first reading is both ends and each
/// later one widens whichever end it passes.
fn fold_extremes(previous: Option<(f64, f64)>, value: f64) -> (f64, f64) {
    match previous {
        Some((min, max)) => (min.min(value), max.max(value)),
        None => (value, value),
    }
}

/// What every extremes key of one chip starts with. The driver's name is part
/// of it: the `hwmonN` index of a device that went away can be handed to the
/// next one to bind, which must not inherit the old one's extremes.
fn extreme_prefix(chip_key: &str, chip_name: &str) -> String {
    format!("{chip_key}/{chip_name}/")
}

fn extreme_key(chip_key: &str, chip_name: &str, kind: ChannelKind, index: u32) -> String {
    format!(
        "{}{}/{index}",
        extreme_prefix(chip_key, chip_name),
        kind.as_str()
    )
}

/// A stable id for a key's parts, small enough to be multiplied by 8.
fn id_of(parts: &[&str]) -> u64 {
    let mut hasher = DefaultHasher::new();
    parts.hash(&mut hasher);
    hasher.finish() % 1_000_000_000_000
}

impl SectionView for Sensors {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        Sensors::view(self, cx)
    }

    fn event(&mut self, ev: UiEvent, _cx: &mut AppCx<'_>) -> bool {
        self.handle(&ev)
    }

    fn message(&mut self, _msg: SectionMessage, _cx: &mut AppCx<'_>) {}

    fn snapshot(&mut self, snapshot: &Arc<Snapshot>) -> bool {
        self.weave(snapshot)
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        let key = self.list_key();
        self.list.scroll_mut().follow(key, cx);
    }
}
