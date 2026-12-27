//! Vulnerabilidades: the advisories of Arch's tracker for the installed packages, searchable, with
//! a filter by fix and a card for the chosen one.

use calisto_client::{Area, Severity, VulnerabilityItem};
use celestina_app::{
    controls::{segment_key, segmented, text_field},
    table::{Align, Column, HeadKeys, Sort, Width},
    AppCx, FieldId, TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, radius};
use celestina_ui::{view, Key};
use taffy::{AlignItems, LengthPercentageAuto};

use crate::{
    copy,
    source::{self, Env},
    widgets::{
        cell_key, detail, id_of, list_viewport, note, page_area, style, table_row, text_cell,
        view_cell, Grid, GridEvent, GridSpec, FOOT_HEIGHT,
    },
};

/// A row of the table.
const ROW: f32 = 34.0;
const PREFIX: &str = "barita-vulns";
const SEARCH: FieldId = FieldId(0x7001);
const SEARCH_WIDTH: f32 = 260.0;

const PACKAGE: u64 = 0;
const INSTALLED: u64 = 1;
const FIX: u64 = 2;
const SEVERITY: u64 = 3;
const ADVISORY: u64 = 4;

const COLUMNS: [Column; 5] = [
    Column {
        id: PACKAGE,
        title: copy::vulnerabilities::PACKAGE,
        width: Width::Flex(120.0),
        align: Align::Start,
        sortable: true,
    },
    Column {
        id: INSTALLED,
        title: copy::vulnerabilities::INSTALLED,
        width: Width::Flex(90.0),
        align: Align::Start,
        sortable: true,
    },
    Column {
        id: FIX,
        title: copy::vulnerabilities::FIX,
        width: Width::Fixed(110.0),
        align: Align::Start,
        sortable: true,
    },
    Column {
        id: SEVERITY,
        title: copy::vulnerabilities::SEVERITY,
        width: Width::Fixed(104.0),
        align: Align::Start,
        sortable: true,
    },
    Column {
        id: ADVISORY,
        title: copy::vulnerabilities::ADVISORY,
        width: Width::Flex(110.0),
        align: Align::Start,
        sortable: true,
    },
];

/// Which advisories the filter lets through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    WithFix,
    WithoutFix,
}

impl Filter {
    const ALL: [Filter; 3] = [Filter::All, Filter::WithFix, Filter::WithoutFix];

    fn lets(self, item: &VulnerabilityItem) -> bool {
        match self {
            Filter::All => true,
            Filter::WithFix => item.fixed.is_some(),
            Filter::WithoutFix => item.fixed.is_none(),
        }
    }
}

fn rank(severity: &Severity) -> u8 {
    match severity {
        Severity::Critical => 0,
        Severity::High => 1,
        Severity::Medium => 2,
        Severity::Low => 3,
        _ => 4,
    }
}

fn severity_role(severity: &Severity) -> Role {
    match severity {
        Severity::Critical | Severity::High => Role::Danger,
        Severity::Medium => Role::Warning,
        Severity::Low => Role::TextLo,
        _ => Role::TextFaint,
    }
}

#[derive(Debug)]
pub struct Vulnerabilities {
    search: String,
    filter: Filter,
    selected: Option<String>,
    grid: Grid,
}

impl Default for Vulnerabilities {
    fn default() -> Vulnerabilities {
        Vulnerabilities::new()
    }
}

impl Vulnerabilities {
    /// Forgets the word of the page's search.
    pub fn clear_search(&mut self) {
        self.search.clear();
    }

    pub fn new() -> Vulnerabilities {
        Vulnerabilities {
            search: String::new(),
            filter: Filter::All,
            selected: None,
            grid: Grid::new(Some(Sort {
                column: SEVERITY,
                ascending: true,
            })),
        }
    }

    fn spec(&self) -> GridSpec<'static> {
        GridSpec {
            list_key: Key::named("barita-vulns-list"),
            head: HeadKeys {
                row: Key::named("barita-vulns-head"),
                header: "barita-vulns-header",
                cell: "barita-vulns-head-cell",
            },
            columns: &COLUMNS,
            row_height: ROW,
            panel: Key::named("barita-vulns-panel"),
        }
    }

    pub fn search_key() -> Key {
        Key::named("barita-vulns-search")
    }

    pub fn filter_key() -> Key {
        Key::named("barita-vulns-filter")
    }

    pub fn row_key(item: &VulnerabilityItem) -> Key {
        Key::indexed("barita-vulns-row", id_of(&item.key))
    }

    /// The keys of the rows shown now, in order.
    pub fn shown(&self, env: &Env) -> Vec<String> {
        let area = env.source.area(Area::Vulnerabilities);
        self.rows(&source::vulnerabilities(&area))
            .iter()
            .map(|item| item.key.clone())
            .collect()
    }

    fn rows<'a>(&self, all: &[&'a VulnerabilityItem]) -> Vec<&'a VulnerabilityItem> {
        let word = self.search.to_lowercase();
        let mut rows: Vec<&VulnerabilityItem> = all
            .iter()
            .copied()
            .filter(|item| self.filter.lets(item))
            .filter(|item| {
                word.is_empty()
                    || item.package.to_lowercase().contains(&word)
                    || item
                        .advisories
                        .iter()
                        .any(|advisory| advisory.to_lowercase().contains(&word))
            })
            .collect();
        let sort = self.grid.sort;
        rows.sort_by(|a, b| {
            let by = match sort.map_or(SEVERITY, |s| s.column) {
                PACKAGE => a.package.cmp(&b.package),
                INSTALLED => a.installed.cmp(&b.installed),
                FIX => a
                    .fixed
                    .is_none()
                    .cmp(&b.fixed.is_none())
                    .then(a.fixed.cmp(&b.fixed)),
                ADVISORY => a.advisories.first().cmp(&b.advisories.first()),
                _ => rank(&a.severity).cmp(&rank(&b.severity)),
            }
            .then_with(|| a.package.cmp(&b.package));
            if sort.is_some_and(|s| !s.ascending) {
                by.reverse()
            } else {
                by
            }
        });
        rows
    }

    pub fn status(env: &Env) -> Option<String> {
        let area = env.source.area(Area::Vulnerabilities);
        let items = source::vulnerabilities(&area);
        let fixable = items.iter().filter(|item| item.fixed.is_some()).count();
        Some(copy::status::vulnerabilities(
            fixable as u32,
            items.len() as u32,
        ))
    }

    pub fn event(&mut self, ev: &UiEvent, env: &Env, cx: &mut AppCx<'_>) -> bool {
        let area = env.source.area(Area::Vulnerabilities);
        let all = source::vulnerabilities(&area);
        let rows = self.rows(&all);
        match ev {
            UiEvent::FieldChanged(id) if *id == SEARCH => {
                self.search = cx.field_text(SEARCH).unwrap_or_default().to_owned();
                self.grid.list.set_cursor(None);
                return true;
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if let Some(at) =
                    (0..Filter::ALL.len()).find(|i| segment_key(&Self::filter_key(), *i) == *key)
                {
                    self.filter = Filter::ALL[at];
                    return true;
                }
                if let Some(at) = rows.iter().position(|item| Self::row_key(item) == *key) {
                    let item = rows[at];
                    self.grid.list.set_cursor(Some(at));
                    self.selected = if self.selected.as_deref() == Some(item.key.as_str()) {
                        None
                    } else {
                        Some(item.key.clone())
                    };
                    return true;
                }
            }
            _ => {}
        }
        let spec = self.spec();
        match self.grid.event(ev, &spec, rows.len()) {
            GridEvent::No => false,
            GridEvent::Changed => true,
            GridEvent::Cursor(at) => {
                self.selected = rows.get(at).map(|item| item.key.clone());
                true
            }
        }
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        let key = self.spec().list_key;
        self.grid.tick(key, cx);
    }

    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = page_area(cx);
        let area = env.source.area(Area::Vulnerabilities);
        let all = source::vulnerabilities(&area);
        let rows = self.rows(&all);
        let part = |n: u64| Key::indexed("barita-vulns-page", n);

        let search = text_field(
            Self::search_key(),
            SEARCH,
            copy::vulnerabilities::SEARCH,
            None,
            true,
            cx,
        )
        .width(SEARCH_WIDTH);
        let count = view::text(
            part(1),
            &copy::vulnerabilities::count(rows.len(), all.len()),
            style(
                theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::TextFaint,
            ),
        );
        let mut spacer = view::row(part(2)).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        let filter = segmented(
            Self::filter_key(),
            &[
                copy::vulnerabilities::ALL,
                copy::vulnerabilities::WITH_FIX,
                copy::vulnerabilities::WITHOUT_FIX,
            ],
            Filter::ALL
                .iter()
                .position(|f| *f == self.filter)
                .unwrap_or(0),
            cx,
        );
        let bar_height = cx.theme.metrics.field.max(control::ICON_BUTTON_SIZE);
        let mut bar = view::row(part(3))
            .height(bar_height)
            .gap(cx.theme.spacing.sm)
            .children([search, count, spacer, filter]);
        bar.style.align_items = AlignItems::CENTER;

        let spec = self.spec();
        let inner = width - 2.0 * cx.theme.metrics.plate_padding;
        let empty = if self.filter == Filter::WithFix && self.search.is_empty() {
            copy::vulnerabilities::NOTHING_TO_INSTALL
        } else {
            copy::vulnerabilities::NO_MATCH
        };
        let above = bar_height + theme.spacing.sm;
        let viewport = list_viewport(height - above, FOOT_HEIGHT, theme);
        let panel = self.grid.view(
            &spec,
            rows.len(),
            (width, viewport),
            Some(empty),
            cx,
            |at, widths| {
                let Some(item) = rows.get(at) else {
                    return view::row(part(9)).height(ROW);
                };
                self.row(item, widths, inner, at, cx)
            },
        );

        let selected = self
            .selected
            .as_ref()
            .and_then(|key| all.iter().find(|item| &item.key == key));
        let foot = match selected {
            Some(item) => detail(
                Key::named("barita-vulns-detail"),
                &[
                    copy::vulnerabilities::detail_title(
                        &item.package,
                        copy::vulnerabilities::kind(
                            item.kinds.first().map_or("unknown", String::as_str),
                        ),
                    ),
                    item.advisories.join(" · "),
                    copy::vulnerabilities::detail_fix(
                        item.key.split(':').next().unwrap_or_default(),
                        item.fixed.as_deref(),
                    ),
                ],
                width,
                None,
                cx,
            ),
            None => {
                let day_time = all
                    .first()
                    .and_then(|item| crate::clock::parse_iso(&item.data_as_of))
                    .map(|at| env.zone.day_time(at))
                    .unwrap_or_default();
                note(
                    Key::named("barita-vulns-note"),
                    "info",
                    &copy::vulnerabilities::note(&day_time),
                    cx,
                )
                .width(width)
            }
        };
        let foot = view::col(part(4)).height(FOOT_HEIGHT).child(foot);
        view::col(Key::named("barita-vulns-page"))
            .size(width, height)
            .gap(cx.theme.spacing.sm)
            .children([bar, panel, foot])
    }

    fn row(
        &self,
        item: &VulnerabilityItem,
        widths: &[f32],
        inner: f32,
        at: usize,
        cx: &ViewCx<'_>,
    ) -> View {
        let theme = cx.theme;
        let id = id_of(&item.key);
        let w = |i: usize| widths.get(i).copied().unwrap_or(0.0);
        let fix = item.fixed.as_deref();
        let advisory = match (item.advisories.first(), item.advisories.len()) {
            (Some(first), n) if n > 1 => format!("{first} +{}", n - 1),
            (Some(first), _) => first.clone(),
            (None, _) => String::new(),
        };
        let dot = view::col(Key::indexed("barita-vulns-dot", id))
            .size(
                control::STATUS_INDICATOR_SIZE,
                control::STATUS_INDICATOR_SIZE,
            )
            .radius(radius::PILL)
            .fill(severity_role(&item.severity));
        let word = view::text(
            Key::indexed("barita-vulns-sev", id),
            copy::severity(&item.severity),
            style(
                theme.type_scale.row_secondary,
                Weight::Regular,
                false,
                Role::TextHi,
            ),
        );
        let cells = vec![
            text_cell(
                (PREFIX, id, 0),
                &item.package,
                (w(0), ROW),
                Align::Start,
                Role::TextHi,
                false,
                theme,
            ),
            text_cell(
                (PREFIX, id, 1),
                &item.installed,
                (w(1), ROW),
                Align::Start,
                Role::TextLo,
                true,
                theme,
            ),
            text_cell(
                (PREFIX, id, 2),
                fix.unwrap_or(copy::vulnerabilities::NO_FIX),
                (w(2), ROW),
                Align::Start,
                if fix.is_some() {
                    Role::TextHi
                } else {
                    Role::TextLo
                },
                fix.is_none(),
                theme,
            ),
            view_cell(cell_key(PREFIX, id, 3), w(3), ROW, vec![dot, word], theme),
            text_cell(
                (PREFIX, id, 4),
                &advisory,
                (w(4), ROW),
                Align::Start,
                Role::TextLo,
                true,
                theme,
            ),
        ];
        table_row(
            Self::row_key(item),
            inner,
            ROW,
            cells,
            self.selected.as_deref() == Some(item.key.as_str()),
            self.grid.list.cursor() == Some(at) && cx.lit(self.spec().list_key).focused,
            theme,
        )
    }
}
