//! Rendimiento (plan `2026-12-13-hematita-rust-plan.md`, unit H2): every
//! resource in a list on the left, the chosen one large on the right, as the
//! approved preview draws it and the Qt build's `PerformancePage.qml` weaves
//! it. The rows are woven from each snapshot; the selection is a key, so a
//! disk that comes and goes never moves it.

pub mod cores;
pub mod graph;

use std::{cell::Cell, collections::HashMap, sync::Arc, time::Duration};

use celestina_app::{
    controls::{icon_button, row, Label, RowState},
    list::{list, ListOutcome, ListState, Rows},
    AppCx, Glide, TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::{control, opacity, size};
use celestina_ui::{view, Key, Plate};
use hematita_core::history::Ring;
use hematita_engine::{
    publish::{self, Kind},
    sampler::{Reason, ReasonKind, Section as Reading, Snapshot},
};
use taffy::AlignItems;

use self::graph::Load;
use crate::{
    copy::{self, performance as words},
    marks,
    processes::table::page_area,
    section::{SectionMessage, SectionView},
};

/// How long a curve takes to run a step left: the sampler's period.
const RUN: Duration = Duration::from_secs(1);

/// The share of the page the resource list takes (the Qt build's
/// `listFraction`). Token candidate.
const LIST_FRACTION: f32 = 0.32;
/// The sparkline of a row: two extra-large control heights wide, a small one
/// tall (the Qt build's).
const SPARK: (f32, f32) = (size::CONTROL_HEIGHT_XL * 2.0, size::CONTROL_HEIGHT_SM);
/// The line a text takes, in ems, when the detail's rows are sized.
const LINE_EM: f32 = 1.3;
/// A row and its gap before the first frame says the theme's.
const FIRST_STRIDE: f32 = 56.0;
/// The least the big graph is tall.
const MIN_GRAPH_HEIGHT: f32 = 48.0;
/// The warning mark of an unavailable row.
const MARK: f32 = 14.0;

/// What a row can say about its resource.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// A value is shown.
    Ready,
    /// The source is there but has no rate yet.
    Waiting,
    /// The source could not be read.
    Unavailable(Reason),
}

/// One resource of the list, woven from a snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// `cpu`, `memory`, `gpu`, `disk:NAME` or `net:NAME`.
    pub key: String,
    pub kind: Kind,
    pub label: String,
    pub state: State,
    pub load: Load,
    /// The engine's numbers of the kind, in the contract's order.
    pub numbers: Vec<f64>,
    /// A minute of fractions, oldest first; empty when unavailable.
    pub history: Vec<f32>,
}

/// What the page's handlers decided: whether a frame is due and which node
/// should take the keyboard focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Handled {
    pub redraw: bool,
    pub focus: Option<Key>,
}

/// The page of Rendimiento.
pub struct Performance {
    rows: Vec<Row>,
    rings: HashMap<String, Ring>,
    core_rings: Vec<Ring>,
    cpu_model: String,
    gpu_id: String,
    selected: String,
    show_cores: bool,
    list: ListState,
    /// The list's viewport of the last view, which the keys page by.
    viewport: Cell<f32>,
    /// A row and its gap in the last frame, for the keys.
    stride: Cell<f32>,
    /// How many samples the rings took in: the target the curves' run to
    /// the left glides to, a step for each.
    advanced: u64,
}

impl Default for Performance {
    fn default() -> Self {
        Performance::new()
    }
}

/// The key of the resource list.
pub fn list_key() -> Key {
    Key::named("hematita-resources")
}

/// The key of resource `index`'s row.
pub fn row_key(index: usize) -> Key {
    Key::indexed("hematita-resource-row", index as u64)
}

/// The key of the toggle between the one graph and the cores.
pub fn toggle_key() -> Key {
    Key::named("hematita-core-toggle")
}

/// The key of the big graph.
pub fn graph_key() -> Key {
    Key::named("hematita-big-graph")
}

fn spark_key(index: usize) -> Key {
    Key::indexed("hematita-resource-spark", index as u64)
}

impl Performance {
    pub fn new() -> Performance {
        Performance {
            rows: Vec::new(),
            rings: HashMap::new(),
            core_rings: Vec::new(),
            cpu_model: String::new(),
            gpu_id: String::new(),
            selected: "cpu".to_owned(),
            show_cores: false,
            list: ListState::new(),
            viewport: Cell::new(0.0),
            stride: Cell::new(FIRST_STRIDE),
            advanced: 0,
        }
    }

    /// Fixes the viewport the keys page by, as a first view would.
    #[cfg(test)]
    fn page_viewport_for_test(&self) {
        self.viewport
            .set(Layout::of(&Theme::dark(), (1000.0, 680.0)).list_viewport());
    }

    /// The woven rows.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The key of the selected resource.
    pub fn selected(&self) -> &str {
        &self.selected
    }

    /// Whether the detail shows the cores' graphs.
    pub fn shows_cores(&self) -> bool {
        self.show_cores
    }

    fn index_of(&self, key: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.key == key)
    }

    fn selected_row(&self) -> Option<&Row> {
        self.index_of(&self.selected).map(|index| &self.rows[index])
    }

    /// How far of a step the curve keyed `key` still has to run left: 1 when
    /// a sample has just come in, down to 0 a second later, and 0 under
    /// reduced motion or before the first sample.
    fn run(&self, key: Key, cx: &ViewCx<'_>) -> f32 {
        let target = self.advanced as f32;
        let shown = cx.glide(key, 0, target, Glide::linear(RUN).paced());
        (target - shown).clamp(0.0, 1.0)
    }

    /// The minute of every core, oldest first.
    fn core_histories(&self) -> Vec<Vec<f32>> {
        self.core_rings.iter().map(Ring::values).collect()
    }

    // ── Weaving ────────────────────────────────────────────────────────

    /// Builds the rows of `snapshot` and advances the rings. Rings whose key
    /// is absent from it are dropped.
    fn weave(&mut self, snapshot: &Snapshot) {
        if let Some(identity) = &snapshot.identity {
            self.cpu_model.clone_from(&identity.cpu_model);
            self.gpu_id.clone_from(&identity.gpu_id);
        }
        // Rings advance only from the second snapshot on, so the CPU (which
        // has no rate on the first) and everything else stay aligned.
        let advance = snapshot.generation >= 2;
        if advance {
            self.advanced += 1;
        }
        let mut rows = Vec::new();
        let mut seen: Vec<String> = Vec::new();

        match &snapshot.cpu {
            Reading::Available(Some(reading)) => {
                let history =
                    self.push("cpu", publish::fraction(reading.aggregate_percent), advance);
                // The count the page shows comes from this second's reading,
                // so a hot-plugged core is not frozen at what the identity
                // read once.
                let cores = reading.core_percents.len();
                if self.core_rings.len() != cores {
                    self.core_rings = (0..cores).map(|_| Ring::new()).collect();
                }
                if advance {
                    for (ring, percent) in self.core_rings.iter_mut().zip(&reading.core_percents) {
                        ring.push(publish::fraction(*percent));
                    }
                }
                rows.push(Row {
                    key: "cpu".to_owned(),
                    kind: Kind::Cpu,
                    label: self.cpu_model.clone(),
                    state: State::Ready,
                    load: Load::of_percent(reading.aggregate_percent),
                    numbers: publish::cpu_numbers(reading, cores),
                    history,
                });
            }
            Reading::Available(None) => rows.push(Row {
                key: "cpu".to_owned(),
                kind: Kind::Cpu,
                label: self.cpu_model.clone(),
                state: State::Waiting,
                load: Load::Normal,
                numbers: Vec::new(),
                history: self.peek("cpu"),
            }),
            Reading::Unavailable(reason) => rows.push(Row::unavailable(
                "cpu".to_owned(),
                Kind::Cpu,
                self.cpu_model.clone(),
                reason,
            )),
        }
        seen.push("cpu".to_owned());

        match &snapshot.memory {
            Reading::Available(memory) => {
                let percent = memory.used_percent();
                let history = self.push("memory", publish::fraction(percent), advance);
                rows.push(Row {
                    key: "memory".to_owned(),
                    kind: Kind::Memory,
                    label: String::new(),
                    state: State::Ready,
                    load: Load::of_percent(percent),
                    numbers: publish::memory_numbers(memory),
                    history,
                });
            }
            Reading::Unavailable(reason) => rows.push(Row::unavailable(
                "memory".to_owned(),
                Kind::Memory,
                String::new(),
                reason,
            )),
        }
        seen.push("memory".to_owned());

        // A machine with no card has no GPU row: absence is not a failure.
        if let Some(section) = &snapshot.gpu {
            match section {
                Reading::Available(reading) => {
                    let history =
                        self.push("gpu", publish::fraction(reading.busy_percent), advance);
                    rows.push(Row {
                        key: "gpu".to_owned(),
                        kind: Kind::Gpu,
                        label: self.gpu_id.clone(),
                        state: State::Ready,
                        load: Load::of_percent(reading.busy_percent),
                        numbers: publish::gpu_numbers(reading),
                        history,
                    });
                }
                Reading::Unavailable(reason) => rows.push(Row::unavailable(
                    "gpu".to_owned(),
                    Kind::Gpu,
                    self.gpu_id.clone(),
                    reason,
                )),
            }
            seen.push("gpu".to_owned());
        }

        for disk in &snapshot.disks {
            let key = format!("disk:{}", disk.info.name);
            let label = if disk.info.model.is_empty() {
                disk.info.name.clone()
            } else {
                disk.info.model.clone()
            };
            match &disk.rate {
                Reading::Available(rate) => {
                    let history = self.push_throughput(&key, *rate, advance);
                    rows.push(Row {
                        key: key.clone(),
                        kind: Kind::Disk,
                        label,
                        state: if rate.is_some() {
                            State::Ready
                        } else {
                            State::Waiting
                        },
                        load: Load::Normal,
                        numbers: publish::disk_numbers(&disk.info, *rate),
                        history,
                    });
                }
                Reading::Unavailable(reason) => {
                    rows.push(Row::unavailable(key.clone(), Kind::Disk, label, reason));
                }
            }
            seen.push(key);
        }

        for interface in &snapshot.interfaces {
            let key = format!("net:{}", interface.info.name);
            let label = interface.info.name.clone();
            match &interface.rate {
                Reading::Available(rate) => {
                    let history = self.push_throughput(&key, *rate, advance);
                    rows.push(Row {
                        key: key.clone(),
                        kind: Kind::Network,
                        label,
                        state: if rate.is_some() {
                            State::Ready
                        } else {
                            State::Waiting
                        },
                        load: Load::Normal,
                        numbers: publish::network_numbers(&interface.info, *rate),
                        history,
                    });
                }
                Reading::Unavailable(reason) => {
                    rows.push(Row::unavailable(key.clone(), Kind::Network, label, reason));
                }
            }
            seen.push(key);
        }

        self.rings.retain(|key, _| seen.contains(key));
        self.rows = rows;
        if self.index_of(&self.selected).is_none() {
            if let Some(first) = self.rows.first() {
                self.selected.clone_from(&first.key);
            }
        }
        // The cursor is a place, the selection an identity: put the cursor
        // where the selected row is now.
        self.list.set_cursor(self.index_of(&self.selected));
    }

    /// Pushes a fraction into a row's ring and answers its values.
    fn push(&mut self, key: &str, value: f32, advance: bool) -> Vec<f32> {
        let ring = self.rings.entry(key.to_owned()).or_default();
        if advance {
            ring.push(value);
        }
        ring.values()
    }

    /// Pushes a throughput into a row's ring and answers it scaled by its
    /// own peak, the only ceiling for bytes per second.
    fn push_throughput(&mut self, key: &str, rate: Option<[f64; 2]>, advance: bool) -> Vec<f32> {
        let ring = self.rings.entry(key.to_owned()).or_default();
        if advance && rate.is_some() {
            ring.push(publish::throughput(rate));
        }
        ring.fractions()
    }

    fn peek(&self, key: &str) -> Vec<f32> {
        self.rings
            .get(key)
            .map_or_else(|| Ring::new().values(), Ring::values)
    }

    // ── Input ──────────────────────────────────────────────────────────

    fn select(&mut self, index: usize) -> bool {
        let Some(row) = self.rows.get(index) else {
            return false;
        };
        self.list.set_cursor(Some(index));
        if row.key == self.selected {
            return false;
        }
        self.selected = row.key.clone();
        true
    }

    /// What a click, an activation, a list key or a wheel turn does to the
    /// page.
    pub fn handle(&mut self, ev: &UiEvent) -> Handled {
        match *ev {
            UiEvent::Click(key) => {
                if key == toggle_key() {
                    self.show_cores = !self.show_cores;
                    return Handled {
                        redraw: true,
                        focus: None,
                    };
                }
                match (0..self.rows.len()).find(|index| row_key(*index) == key) {
                    Some(index) => {
                        self.select(index);
                        Handled {
                            redraw: true,
                            focus: Some(list_key()),
                        }
                    }
                    None => Handled::default(),
                }
            }
            UiEvent::Activate(key) if key == toggle_key() => {
                self.show_cores = !self.show_cores;
                Handled {
                    redraw: true,
                    focus: None,
                }
            }
            UiEvent::Activate(key) if key == list_key() => {
                let moved = self.list.cursor().is_some_and(|index| self.select(index));
                Handled {
                    redraw: moved,
                    focus: None,
                }
            }
            UiEvent::Key(key, list_key_pressed, mods) if key == list_key() => {
                let rows = Rows::Uniform {
                    count: self.rows.len(),
                    height: self.stride.get(),
                };
                let outcome = self
                    .list
                    .key(list_key_pressed, mods, rows, self.viewport.get());
                if outcome == ListOutcome::Moved {
                    if let Some(index) = self.list.cursor() {
                        self.select(index);
                    }
                }
                Handled {
                    redraw: outcome == ListOutcome::Moved,
                    focus: None,
                }
            }
            UiEvent::Scroll(key, _, dy) => Handled {
                // A turn over the toggle or the side list is not the
                // resource list's.
                redraw: key != toggle_key()
                    && crate::app::nav_section(key).is_none()
                    && self.list.scroll_mut().wheel(dy),
                focus: None,
            },
            _ => Handled::default(),
        }
    }

    // ── Words ──────────────────────────────────────────────────────────

    fn name_of(row: &Row) -> String {
        match row.kind {
            Kind::Cpu => words::CPU.to_owned(),
            Kind::Memory => words::MEMORY.to_owned(),
            Kind::Gpu => words::GPU.to_owned(),
            Kind::Disk => row.label.clone(),
            Kind::Network if row.label.is_empty() => words::NETWORK.to_owned(),
            Kind::Network => row.label.clone(),
        }
    }

    fn subtitle_of(row: &Row) -> String {
        match row.kind {
            Kind::Cpu => row.label.clone(),
            // The card's PCI identifier is a key, not something to read.
            Kind::Gpu | Kind::Memory => String::new(),
            Kind::Disk => row.key.strip_prefix("disk:").unwrap_or_default().to_owned(),
            Kind::Network => match row.state {
                State::Ready if number(row, 3) == 1.0 => words::WIRELESS.to_owned(),
                State::Ready => words::WIRED.to_owned(),
                _ => String::new(),
            },
        }
    }

    /// Why the resource cannot be read, or nothing.
    fn reason_of(row: &Row) -> String {
        let State::Unavailable(reason) = &row.state else {
            return String::new();
        };
        match reason.kind {
            ReasonKind::Unreadable => words::unreadable(&reason.path),
            ReasonKind::Malformed => words::malformed(&reason.path),
            ReasonKind::NoRate => words::no_rate(&reason.path),
        }
    }

    /// The value beside the name in the list.
    fn value_of(row: &Row) -> String {
        match row.state {
            State::Unavailable(_) => return words::UNAVAILABLE.to_owned(),
            State::Waiting => return words::WAITING.to_owned(),
            State::Ready => {}
        }
        match row.kind {
            Kind::Cpu | Kind::Gpu => percent_text(number(row, 0)),
            Kind::Memory => format!(
                "{} / {}",
                kib_text(number(row, 0)),
                kib_text(number(row, 1))
            ),
            Kind::Disk | Kind::Network => format!(
                "↓ {}  ↑ {}",
                rate_text(number(row, 0)),
                rate_text(number(row, 1))
            ),
        }
    }

    /// The facts under the graph: label and value pairs.
    pub fn facts_of(row: &Row) -> Vec<(String, String)> {
        if row.state != State::Ready {
            return Vec::new();
        }
        let pair = |label: &str, value: String| (label.to_owned(), value);
        let mhz = |mhz: f64| {
            if mhz > 0.0 {
                format!("{} MHz", mhz.round())
            } else {
                "—".to_owned()
            }
        };
        match row.kind {
            Kind::Cpu => vec![
                pair(words::USAGE, percent_text(number(row, 0))),
                pair(
                    words::FREQUENCY,
                    if number(row, 1) > 0.0 {
                        format!("{} GHz", decimal(number(row, 1) / 1000.0, 2))
                    } else {
                        "—".to_owned()
                    },
                ),
                pair(words::CORES, format!("{}", number(row, 2))),
            ],
            Kind::Memory => vec![
                pair(words::IN_USE, kib_text(number(row, 0))),
                pair(words::TOTAL, kib_text(number(row, 1))),
                pair(
                    words::SWAP,
                    format!(
                        "{} / {}",
                        kib_text(number(row, 2)),
                        kib_text(number(row, 3))
                    ),
                ),
            ],
            Kind::Gpu => vec![
                pair(words::USAGE, percent_text(number(row, 0))),
                pair(words::MEMORY_BUSY, percent_text(number(row, 1))),
                pair(
                    words::VRAM,
                    format!(
                        "{} / {}",
                        size_text(number(row, 2)),
                        size_text(number(row, 3))
                    ),
                ),
                pair(
                    words::GTT,
                    format!(
                        "{} / {}",
                        size_text(number(row, 4)),
                        size_text(number(row, 5))
                    ),
                ),
                pair(words::CLOCK, mhz(number(row, 6))),
                pair(words::MEMORY_CLOCK, mhz(number(row, 7))),
            ],
            Kind::Disk => vec![
                pair(words::READ, rate_text(number(row, 0))),
                pair(words::WRITE, rate_text(number(row, 1))),
                pair(words::CAPACITY, size_text(number(row, 2))),
                pair(
                    words::KIND,
                    if number(row, 3) == 1.0 {
                        words::SPINNING_DISK.to_owned()
                    } else {
                        words::SOLID_STATE.to_owned()
                    },
                ),
            ],
            Kind::Network => vec![
                pair(words::RECEIVED, rate_text(number(row, 0))),
                pair(words::SENT, rate_text(number(row, 1))),
                pair(
                    words::SPEED,
                    if number(row, 2) > 0.0 {
                        format!("{} Mbit/s", number(row, 2).round())
                    } else {
                        "—".to_owned()
                    },
                ),
                pair(
                    words::STATE,
                    if number(row, 4) == 1.0 {
                        words::ACTIVE.to_owned()
                    } else {
                        words::INACTIVE.to_owned()
                    },
                ),
            ],
        }
    }

    // ── View ───────────────────────────────────────────────────────────

    fn page(&self, cx: &ViewCx<'_>) -> View {
        let lay = Layout::of(cx.theme, cx.size);
        let theme = cx.theme;
        self.viewport.set(lay.list_viewport());
        self.stride.set(row_stride(theme));
        let rows = Rows::Uniform {
            count: self.rows.len(),
            height: row_stride(theme),
        };
        let list = list(list_key(), &self.list, rows, lay.list_viewport(), |index| {
            self.slot(index, &lay, cx)
        });
        let panel = view::col(Key::named("hematita-resources-panel"))
            .size(lay.list_w, lay.height)
            .fill(Role::Card)
            .glass_plate()
            .radius(cx.theme.radius_lg)
            .padding(theme.spacing.xs)
            .child(list);
        view::row(Key::named("hematita-performance"))
            .size(lay.width, lay.height)
            .gap(theme.spacing.lg)
            .child(panel)
            .child(self.detail(&lay, cx))
    }

    /// A row of the list and the gap under it.
    fn slot(&self, index: usize, lay: &Layout, cx: &ViewCx<'_>) -> View {
        let Some(row) = self.rows.get(index) else {
            return view::col(Key::indexed("hematita-resource-slot", index as u64));
        };
        let theme = cx.theme;
        let selected = row.key == self.selected;
        let room = lay.row_text_room();
        let load = row.load;
        let ink = match row.state {
            State::Ready => graph::trace_role(row.kind, load),
            _ => Role::TextFaint,
        };
        let name_style = TextStyle {
            size: theme.type_scale.row_title,
            weight: Weight::Semibold,
            tabular: false,
            role: Role::TextHi,
        };
        let value_style = TextStyle {
            size: theme.type_scale.row_secondary,
            weight: Weight::Regular,
            tabular: true,
            role: ink,
        };
        let name = Self::name_of(row);
        let value = Self::value_of(row);
        let name_line = view::text(
            Key::indexed("hematita-resource-name", index as u64),
            &name,
            name_style,
        )
        .elide()
        .max_width(room)
        .min_width(0.0);
        let mut value_line = view::row(Key::indexed("hematita-resource-value-line", index as u64))
            .gap(theme.spacing.xs)
            .opacity(opacity::MUTED_CONTENT);
        value_line.style.align_items = AlignItems::CENTER;
        if matches!(row.state, State::Unavailable(_)) {
            value_line = value_line.child(
                view::icon(
                    Key::indexed("hematita-resource-mark", index as u64),
                    "circle-alert",
                    MARK,
                )
                .tint(ink),
            );
        }
        value_line = value_line.child(
            view::text(
                Key::indexed("hematita-resource-value", index as u64),
                &value,
                value_style,
            )
            .elide()
            .min_width(0.0),
        );
        let mut labels = view::col(Key::indexed("hematita-resource-labels", index as u64))
            .width(room)
            .gap(theme.spacing.xs)
            .clip()
            .child(name_line)
            .child(value_line);
        labels.style.align_items = AlignItems::START;
        let mut node = view::row(row_key(index))
            .height(theme.metrics.large_row)
            .radius(cx.theme.radius_md)
            .padding_xy(theme.spacing.md, 0.0)
            .gap(theme.spacing.md)
            .plate(Plate::Row)
            .interactive()
            .child(labels)
            .child(graph::scrolled(
                theme,
                spark_key(index),
                &row.history,
                row.kind,
                load,
                SPARK,
                self.run(spark_key(index), cx),
            ));
        node.style.align_items = AlignItems::CENTER;
        if selected {
            node = marks::selected(node, theme);
        }
        view::col(Key::indexed("hematita-resource-slot", index as u64))
            .height(row_stride(theme))
            .padding_sides(0.0, 0.0, theme.spacing.xs)
            .child(node)
    }

    /// The selected resource, large: a title line, the minute graph (or the
    /// cores') and the facts under it.
    fn detail(&self, lay: &Layout, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let card = view::col(Key::named("hematita-detail"))
            .size(lay.detail_w, lay.height)
            .fill(Role::Card)
            .glass_plate()
            .radius(cx.theme.radius_lg)
            .padding(theme.spacing.xl)
            .gap(theme.spacing.lg);
        let Some(row) = self.selected_row() else {
            return card;
        };
        let inner_w = lay.detail_w - 2.0 * theme.spacing.xl;
        let inner_h = lay.height - 2.0 * theme.spacing.xl;

        let title_style = TextStyle {
            size: theme.type_scale.title,
            weight: Weight::Semibold,
            tabular: false,
            role: Role::TextHi,
        };
        let subtitle_style = TextStyle {
            size: theme.type_scale.body,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextLo,
        };
        let name = Self::name_of(row);
        let subtitle = Self::subtitle_of(row);
        let mut title = view::row(Key::named("hematita-detail-title"))
            .height(control::ICON_BUTTON_SIZE)
            .gap(theme.spacing.sm)
            .child(
                view::text(Key::named("hematita-detail-name"), &name, title_style)
                    .elide()
                    .min_width(0.0),
            );
        title.style.align_items = AlignItems::CENTER;
        let has_cores = row.kind == Kind::Cpu && !self.core_rings.is_empty();
        if has_cores {
            let (glyph, name) = if self.show_cores {
                ("gauge", copy::labels::SHOW_TOTAL)
            } else {
                ("view-grid", copy::labels::SHOW_CORES)
            };
            title = title.child(icon_button(toggle_key(), glyph, Label::new(name), true, cx));
        }
        title = title
            .child(view::row(Key::named("hematita-detail-gap")).grow())
            .child(
                view::text(
                    Key::named("hematita-detail-subtitle"),
                    &subtitle,
                    subtitle_style,
                )
                .elide()
                .max_width(inner_w / 2.0)
                .min_width(0.0),
            );

        let notice = Self::reason_of(row);
        let facts = Self::facts_of(row);
        let columns = facts_columns(inner_w, theme.spacing.lg);
        let facts_h = facts.len().div_ceil(columns) as f32 * theme.metrics.window_row;
        let mut taken = control::ICON_BUTTON_SIZE + theme.spacing.lg + facts_h;
        if !facts.is_empty() {
            taken += theme.spacing.lg;
        }
        if !notice.is_empty() {
            taken += line(theme.type_scale.body) + theme.spacing.lg;
        }
        let graph_h = celestina_app::page::graph_height(inner_w)
            .min(inner_h - taken)
            .max(MIN_GRAPH_HEIGHT);

        let body = if self.show_cores && has_cores {
            let histories = self.core_histories();
            let runs: Vec<f32> = (0..histories.len())
                .map(|index| self.run(cores::cell_key(index), cx))
                .collect();
            cores::grid(theme, &histories, &runs, row.load, (inner_w, graph_h))
        } else {
            graph::scrolled(
                theme,
                graph_key(),
                &row.history,
                row.kind,
                row.load,
                (inner_w, graph_h),
                self.run(graph_key(), cx),
            )
        };
        // The resource's own node: choosing another one swaps the card's
        // content (fade and blur) instead of changing its words in place.
        let mut content = view::col(Key::named(&format!("hematita-detail-{}", row.key)))
            .gap(theme.spacing.lg)
            .grow()
            .child(title)
            .child(body);
        if !notice.is_empty() {
            let style = TextStyle {
                size: theme.type_scale.body,
                weight: Weight::Regular,
                tabular: false,
                role: Role::Danger,
            };
            let words = view::text(Key::named("hematita-detail-notice"), &notice, style);
            // One line, as `taken` counts it; the path's end stays.
            content = content.child(words.elide_middle().max_width(inner_w).min_width(0.0));
        }
        if !facts.is_empty() {
            content = content.child(Self::facts_view(&facts, columns, cx));
        }
        card.child(content)
    }

    /// The facts as rows of a card in `columns` columns, the first share down
    /// the left and the rest after it.
    fn facts_view(facts: &[(String, String)], columns: usize, cx: &ViewCx<'_>) -> View {
        let scale = &cx.theme.type_scale;
        let label_style = TextStyle {
            size: scale.row_title,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextLo,
        };
        let value_style = TextStyle {
            size: scale.row_title,
            weight: Weight::Regular,
            tabular: true,
            role: Role::TextHi,
        };
        let half = facts.len().div_ceil(columns);
        let mut block = view::row(Key::named("hematita-facts")).gap(cx.theme.spacing.lg);
        for (side, chunk) in facts.chunks(half.max(1)).enumerate() {
            let mut column = view::col(Key::indexed("hematita-facts-column", side as u64)).grow();
            for (offset, (name, text)) in chunk.iter().enumerate() {
                let id = (side * half + offset) as u64;
                column = column.child(row(
                    Key::indexed("hematita-fact-row", id),
                    vec![
                        view::text(Key::indexed("hematita-fact-label", id), name, label_style)
                            .grow(),
                        view::text(Key::indexed("hematita-fact-value", id), text, value_style),
                    ],
                    RowState::Static,
                    cx,
                ));
            }
            block = block.child(column);
        }
        block
    }
}

impl Row {
    fn unavailable(key: String, kind: Kind, label: String, reason: &Reason) -> Row {
        Row {
            key,
            kind,
            label,
            state: State::Unavailable(reason.clone()),
            load: Load::Normal,
            numbers: Vec::new(),
            history: Vec::new(),
        }
    }
}

impl SectionView for Performance {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        self.page(cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) -> bool {
        let handled = self.handle(&ev);
        if let Some(key) = handled.focus {
            cx.focus(key);
        }
        handled.redraw
    }

    fn message(&mut self, _msg: SectionMessage, _cx: &mut AppCx<'_>) {}

    fn snapshot(&mut self, snapshot: &Arc<Snapshot>) -> bool {
        self.weave(snapshot);
        true
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.list.scroll_mut().follow(list_key(), cx);
    }
}

// ── Geometry ───────────────────────────────────────────────────────────

/// The width a fact column needs for a label and its value.
const FACT_COLUMN_MIN: f32 = 180.0;

/// How many columns of facts fit `inner_w`: two, or one in a narrow card.
fn facts_columns(inner_w: f32, gap: f32) -> usize {
    if inner_w >= 2.0 * FACT_COLUMN_MIN + gap {
        2
    } else {
        1
    }
}

/// A row of the resource list and the gap under it.
fn row_stride(theme: &Theme) -> f32 {
    theme.metrics.large_row + theme.spacing.xs
}

/// The room the page has in a window of the given size.
struct Layout {
    /// The page's room, as [`page_area`] says it.
    width: f32,
    height: f32,
    list_w: f32,
    detail_w: f32,
    /// The list panel's inset and a row's padding.
    inset: f32,
    pad: f32,
}

impl Layout {
    fn of(theme: &Theme, window: (f32, f32)) -> Layout {
        let (width, height) = page_area(theme, window);
        let (inset, pad) = (theme.spacing.xs, theme.spacing.md);
        // The list's least width: a row's paddings, its sparkline and room for
        // a name. At 720 px the fraction alone leaves the labels no width.
        let least = 2.0 * inset + 3.0 * pad + SPARK.0 + 96.0;
        let list_w = (width * LIST_FRACTION).max(least);
        Layout {
            width,
            height,
            list_w,
            detail_w: (width - list_w - theme.spacing.lg).max(0.0),
            inset,
            pad,
        }
    }

    /// The height the list's rows scroll in.
    fn list_viewport(&self) -> f32 {
        (self.height - 2.0 * self.inset).max(0.0)
    }

    /// How wide the name and value of a row may be.
    fn row_text_room(&self) -> f32 {
        (self.list_w - 2.0 * self.inset - 3.0 * self.pad - SPARK.0).max(0.0)
    }
}

// ── Words and numbers ──────────────────────────────────────────────────

/// `numbers[index]` of a row, 0 when the column is short.
fn number(row: &Row, index: usize) -> f64 {
    row.numbers
        .get(index)
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(0.0)
}

/// The estimated height of one line of text of `size`.
fn line(size: f32) -> f32 {
    (size * LINE_EM).ceil()
}

/// `value` with `digits` decimals and the Spanish comma.
fn decimal(value: f64, digits: usize) -> String {
    format!("{value:.digits$}").replace('.', ",")
}

fn percent_text(value: f64) -> String {
    format!("{} %", value.round())
}

/// Bytes in binary units up to TiB, one decimal from MiB up and none below
/// (the Qt build's `ByteUnits`).
fn size_text(bytes: f64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    const TIB: f64 = GIB * 1024.0;
    let bytes = if bytes.is_finite() {
        bytes.max(0.0)
    } else {
        0.0
    };
    if bytes >= TIB {
        format!("{} TiB", decimal(bytes / TIB, 1))
    } else if bytes >= GIB {
        format!("{} GiB", decimal(bytes / GIB, 1))
    } else if bytes >= MIB {
        format!("{} MiB", decimal(bytes / MIB, 1))
    } else if bytes >= KIB {
        format!("{} KiB", decimal(bytes / KIB, 0))
    } else {
        format!("{} B", bytes.round())
    }
}

fn rate_text(bytes_per_second: f64) -> String {
    format!("{}/s", size_text(bytes_per_second))
}

/// Memory arrives in kibibytes, as the kernel counts it.
fn kib_text(kib: f64) -> String {
    size_text(kib * 1024.0)
}

#[cfg(test)]
mod tests;
