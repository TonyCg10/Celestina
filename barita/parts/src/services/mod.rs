//! Inicio: the units that start by themselves (or every unit), searchable, with a card for the
//! chosen one and the way into Hematita.

use calisto_client::{ActionKind, Area, Scope, ServiceItem};
use celestina_app::{
    controls::{segment_key, segmented, text_field, tool_switch, Label},
    table::{Align, Column, HeadKeys, Sort, Width},
    AppCx, FieldId, TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon, radius};
use celestina_ui::{view, Key};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto};

mod calls;
mod card;
mod dialog;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use crate::{
    activation, copy,
    source::{self, Env},
    widgets::{
        cell_key, id_of, list_viewport, note, page_area, style, table_row, table_row_height, tag,
        view_cell, Grid, GridEvent, GridSpec, Measured, FOOT_HEIGHT,
    },
};
pub use calls::{Handled, Job, Outcome, UNDO};
use card::Mine;
use dialog::Dialog;

const SEARCH: FieldId = FieldId(0x7002);
const SEARCH_WIDTH: f32 = 260.0;
/// The preview's row: the description over the unit. Token candidate: none names it.
const ROW: f32 = 46.0;
const UNIT: u64 = 1;
const PACKAGE: u64 = 2;
const SCOPE: u64 = 3;

const COLUMNS: [Column; 5] = [
    Column {
        id: 0,
        title: "",
        width: Width::Fixed(24.0),
        align: Align::Start,
        sortable: false,
    },
    Column {
        id: UNIT,
        title: copy::services::UNIT,
        width: Width::Flex(180.0),
        align: Align::Start,
        sortable: true,
    },
    Column {
        id: PACKAGE,
        title: copy::services::PACKAGE,
        width: Width::Fixed(150.0),
        align: Align::Start,
        sortable: true,
    },
    Column {
        id: SCOPE,
        title: copy::services::SCOPE,
        width: Width::Fixed(96.0),
        align: Align::End,
        sortable: true,
    },
    Column {
        id: 4,
        title: "",
        width: Width::Fixed(32.0),
        align: Align::Start,
        sortable: false,
    },
];

#[derive(Debug)]
pub struct Services {
    search: String,
    system: bool,
    user: bool,
    all: bool,
    selected: Option<String>,
    grid: Grid,
    /// The height the card of the selected unit had at the last layout.
    card: Measured,
    /// A unit call is on its way: the card's buttons are off. The page that makes the call sets it.
    pub pending: bool,
    dialog: Option<Dialog>,
    /// The generation of the newest call; a dry run's answer older than the dialog's is dropped.
    issued: u64,
    inflight: Option<calls::Inflight>,
    last: Option<calls::Last>,
}

impl Default for Services {
    fn default() -> Services {
        Services::new()
    }
}

fn dot_role(active: &str) -> Role {
    match active {
        "active" => Role::Success,
        "failed" => Role::Danger,
        "activating" | "deactivating" | "reloading" => Role::Warning,
        _ => Role::TextFaint,
    }
}

impl Services {
    /// Forgets the word of the page's search.
    pub fn clear_search(&mut self) {
        self.search.clear();
    }

    pub fn new() -> Services {
        Services {
            search: String::new(),
            system: true,
            user: true,
            all: false,
            selected: None,
            grid: Grid::new(Some(Sort {
                column: UNIT,
                ascending: true,
            })),
            card: Measured::default(),
            pending: false,
            dialog: None,
            issued: 0,
            inflight: None,
            last: None,
        }
    }

    fn spec() -> GridSpec<'static> {
        GridSpec {
            list_key: Key::named("barita-services-list"),
            head: HeadKeys {
                row: Key::named("barita-services-head"),
                header: "barita-services-header",
                cell: "barita-services-head-cell",
            },
            columns: &COLUMNS,
            row_height: ROW,
            panel: Key::named("barita-services-panel"),
        }
    }

    pub fn search_key() -> Key {
        Key::named("barita-services-search")
    }

    pub fn scope_key() -> Key {
        Key::named("barita-services-scope")
    }

    pub fn system_key() -> Key {
        Key::named("barita-services-system")
    }

    pub fn user_key() -> Key {
        Key::named("barita-services-user")
    }

    /// «Desactivar» of the card; a click or an activation is the page's to answer.
    pub fn disable_key() -> Key {
        Key::named("barita-services-disable")
    }

    pub fn mask_key() -> Key {
        Key::named("barita-services-mask")
    }

    /// «Detener hasta reiniciar».
    pub fn stop_key() -> Key {
        Key::named("barita-services-stop")
    }

    /// «Deshacer» of the «mine» line.
    pub fn undo_key() -> Key {
        Key::named("barita-services-undo")
    }

    /// The key of the unit the card shows (`<scope>:<unit>`).
    pub fn selected_key(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// The journal record Calisto's change of the selected unit is in: what «Deshacer» undoes.
    pub fn undo_target(&self, env: &Env) -> Option<String> {
        let marks = Self::marks(env);
        marks
            .get(self.selected.as_deref()?)
            .map(|mine| mine.id.clone())
    }

    /// Whether Calisto lists the unit actions: without them Inicio only looks.
    pub fn can_act(env: &Env) -> bool {
        let kinds = env.source.actions();
        [
            ActionKind::UnitDisable,
            ActionKind::UnitMask,
            ActionKind::UnitStop,
        ]
        .iter()
        .any(|kind| kinds.contains(kind))
    }

    /// Whether Calisto lists the action `op` asks for.
    pub fn can_act_op(op: card::Op, env: &Env) -> bool {
        env.source.actions().contains(&match op {
            card::Op::Disable => ActionKind::UnitDisable,
            card::Op::Mask => ActionKind::UnitMask,
            card::Op::Stop => ActionKind::UnitStop,
        })
    }

    fn marks(env: &Env) -> HashMap<String, Mine> {
        let journal = env.source.area(Area::Journal);
        let area = env.source.area(Area::Services);
        let items = source::services(&area);
        card::marks(&source::journal(&journal), |key, op| {
            items
                .iter()
                .find(|item| item.key == key)
                .is_some_and(|item| card::holds(op, item))
        })
    }

    pub fn hematita_key() -> Key {
        Key::named("barita-services-hematita")
    }

    pub fn row_key(item: &ServiceItem) -> Key {
        Key::indexed("barita-services-row", id_of(&item.key))
    }

    fn rows<'a>(&self, all: &[&'a ServiceItem]) -> Vec<&'a ServiceItem> {
        let word = self.search.to_lowercase();
        let mut rows: Vec<&ServiceItem> = all
            .iter()
            .copied()
            .filter(|item| self.all || item.at_boot)
            .filter(|item| match item.scope {
                Scope::System => self.system,
                Scope::User => self.user,
                _ => true,
            })
            .filter(|item| {
                word.is_empty()
                    || item.unit.to_lowercase().contains(&word)
                    || item.description.to_lowercase().contains(&word)
                    || item
                        .package
                        .as_deref()
                        .is_some_and(|p| p.to_lowercase().contains(&word))
            })
            .collect();
        let sort = self.grid.sort;
        rows.sort_by(|a, b| {
            let by = match sort.map_or(UNIT, |s| s.column) {
                PACKAGE => a.package.cmp(&b.package),
                SCOPE => a.scope.cmp(&b.scope),
                _ => a.unit.cmp(&b.unit),
            }
            .then_with(|| a.unit.cmp(&b.unit));
            if sort.is_some_and(|s| !s.ascending) {
                by.reverse()
            } else {
                by
            }
        });
        rows
    }

    /// The keys of the units shown now, in order.
    pub fn shown(&self, env: &Env) -> Vec<String> {
        let area = env.source.area(Area::Services);
        self.rows(&source::services(&area))
            .iter()
            .map(|item| item.key.clone())
            .collect()
    }

    pub fn status(env: &Env) -> Option<String> {
        let area = env.source.area(Area::Services);
        let items = source::services(&area);
        let count = |scope: Scope| {
            items
                .iter()
                .filter(|item| item.at_boot && item.scope == scope)
                .count() as u32
        };
        Some(copy::status::services(
            count(Scope::System),
            count(Scope::User),
        ))
    }

    pub fn event(&mut self, ev: &UiEvent, env: &Env, cx: &mut AppCx<'_>) -> bool {
        if self.act_event(ev, env, cx) {
            return true;
        }
        let area = env.source.area(Area::Services);
        let all = source::services(&area);
        let rows = self.rows(&all);
        match ev {
            UiEvent::FieldChanged(id) if *id == SEARCH => {
                self.search = cx.field_text(SEARCH).unwrap_or_default().to_owned();
                self.grid.list.set_cursor(None);
                return true;
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if *key == Self::system_key() {
                    self.system = !self.system;
                    return true;
                }
                if *key == Self::user_key() {
                    self.user = !self.user;
                    return true;
                }
                if *key == segment_key(&Self::scope_key(), 0) {
                    self.all = false;
                    return true;
                }
                if *key == segment_key(&Self::scope_key(), 1) {
                    self.all = true;
                    return true;
                }
                if *key == Self::hematita_key() {
                    let started = env
                        .workers
                        .spawn(activation::open_hematita, crate::message::Message::Hematita);
                    if !matches!(started, Ok(true)) {
                        cx.show_notice(celestina_app::Notice {
                            icon: "circle-alert",
                            text: copy::services::HEMATITA_FAILED.to_owned(),
                            kind: celestina_app::NoticeKind::Error,
                        });
                    }
                    return true;
                }
                if let Some(at) = rows.iter().position(|item| Self::row_key(item) == *key) {
                    self.grid.list.set_cursor(Some(at));
                    self.selected = Some(rows[at].key.clone());
                    return true;
                }
            }
            _ => {}
        }
        let spec = Self::spec();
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
        self.grid.tick(Self::spec().list_key, cx);
        self.card.take(card::detail_key(), cx);
    }

    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = page_area(cx);
        let area = env.source.area(Area::Services);
        let all = source::services(&area);
        let rows = self.rows(&all);
        let part = |n: u64| Key::indexed("barita-services-page", n);
        let marks = Self::marks(env);

        let search = text_field(
            Self::search_key(),
            SEARCH,
            copy::services::SEARCH,
            None,
            true,
            cx,
        )
        .width(SEARCH_WIDTH)
        // In a narrow window the field and the count give way to the switches.
        .shrink(1.0)
        .min_width(theme.metrics.large_row * 2.0);
        let count = view::text(
            part(1),
            &copy::services::count(rows.len(), all.len()),
            style(
                theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::TextFaint,
            ),
        )
        .elide()
        .min_width(0.0);
        let mut spacer = view::row(part(2)).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        let scopes = view::row(part(3)).gap(cx.theme.spacing.sm).children([
            tool_switch(
                Self::system_key(),
                "monitor",
                Label::new(copy::services::SYSTEM_LABEL),
                self.system,
                true,
                cx,
            ),
            tool_switch(
                Self::user_key(),
                "app-window",
                Label::new(copy::services::USER_LABEL),
                self.user,
                true,
                cx,
            ),
        ]);
        let reach = segmented(
            Self::scope_key(),
            &[copy::services::AT_BOOT, copy::services::ALL],
            usize::from(self.all),
            cx,
        );
        let bar_height = cx.theme.control.capsule_height;
        let mut bar = view::row(part(4))
            .height(bar_height)
            .gap(cx.theme.spacing.sm)
            .children([search, count, spacer, scopes.shrink(0.0), reach.shrink(0.0)]);
        bar.style.align_items = AlignItems::CENTER;

        let selected = self
            .selected
            .as_ref()
            .and_then(|key| all.iter().find(|item| &item.key == key));
        let (foot, foot_height) = match selected {
            Some(item) => {
                let input = card::Input {
                    item,
                    all: &all,
                    mine: marks.get(&item.key),
                    zone: &env.zone,
                    can_act: Self::can_act(env),
                    pending: self.pending,
                };
                // The table keeps three rows: a taller card joins its facts in one line.
                let room = height
                    - bar_height
                    - 2.0 * cx.theme.spacing.sm
                    - 2.0 * cx.theme.metrics.plate_padding
                    - table_row_height(theme)
                    - 1.0
                    - 3.0 * ROW;
                let (mut view, mut tall) = card::build(&input, width, false, cx);
                if tall > room {
                    (view, tall) = card::build(&input, width, true, cx);
                }
                (view, self.card.or(tall).min(room.max(FOOT_HEIGHT)))
            }
            None => (
                note(
                    Key::named("barita-services-note"),
                    "info",
                    copy::services::NOTE,
                    cx,
                )
                .width(width),
                FOOT_HEIGHT,
            ),
        };
        let foot = view::col(part(5)).height(foot_height).clip().child(foot);
        let inner = width - 2.0 * cx.theme.metrics.plate_padding;
        let above = bar_height + cx.theme.spacing.sm;
        let viewport = list_viewport(height - above, foot_height, theme);
        let panel = self.grid.view(
            &Self::spec(),
            rows.len(),
            (width, viewport),
            Some(copy::services::NO_MATCH),
            cx,
            |at, widths| match rows.get(at) {
                Some(item) => self.row(item, widths, inner, at, marks.get(&item.key), cx),
                None => view::row(part(9)).height(ROW),
            },
        );

        view::col(Key::named("barita-services-page"))
            .size(width, height)
            .gap(cx.theme.spacing.sm)
            .children([bar, panel, foot])
    }

    fn row(
        &self,
        item: &ServiceItem,
        widths: &[f32],
        inner: f32,
        at: usize,
        mine: Option<&Mine>,
        cx: &ViewCx<'_>,
    ) -> View {
        let theme = cx.theme;
        let id = id_of(&item.key);
        let w = |i: usize| widths.get(i).copied().unwrap_or(0.0);
        let dot = view::col(Key::indexed("barita-services-dot", id))
            .size(
                control::STATUS_INDICATOR_SIZE,
                control::STATUS_INDICATOR_SIZE,
            )
            .radius(radius::PILL)
            .fill(dot_role(&item.active));
        let dot_cell = view_cell(
            cell_key("barita-services", id, 0),
            w(0),
            ROW,
            vec![dot],
            theme,
        );

        let first = style(
            theme.type_scale.row_title,
            Weight::Regular,
            false,
            Role::TextHi,
        );
        let second = style(
            theme.type_scale.row_secondary,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        let leads = !item.description.is_empty() && item.description != item.unit;
        let mut names = view::col(Key::indexed("barita-services-names", id))
            .grow()
            .min_width(0.0)
            .clip();
        names.style.justify_content = JustifyContent::CENTER;
        names = names.child(
            view::text(
                Key::indexed("barita-services-name", id),
                if leads { &item.description } else { &item.unit },
                first,
            )
            .elide(),
        );
        let sub = match mine {
            Some(mine) => card::changed_sub(&item.unit, mine),
            None => format!(
                "{}{}",
                if leads { item.unit.as_str() } else { "" },
                if item.at_boot {
                    ""
                } else {
                    copy::services::NOT_ALONE
                }
            ),
        };
        let sub = sub.trim_start_matches(" · ").to_owned();
        if !sub.is_empty() {
            let second = if mine.is_some() {
                style(
                    theme.type_scale.row_secondary,
                    Weight::Regular,
                    false,
                    Role::AccentLink,
                )
            } else {
                second
            };
            names = names
                .child(view::text(Key::indexed("barita-services-sub", id), &sub, second).elide());
        }
        let unit_cell = view_cell(
            cell_key("barita-services", id, 1),
            w(1),
            ROW,
            vec![names],
            theme,
        );
        let package_cell = crate::widgets::text_cell(
            ("barita-services", id, 2),
            item.package
                .as_deref()
                .unwrap_or(copy::services::NO_PACKAGE),
            (w(2), ROW),
            Align::Start,
            Role::TextLo,
            true,
            theme,
        );
        let scope_word = match item.scope {
            Scope::System => copy::services::SYSTEM,
            _ => copy::services::USER,
        };
        let scope_chip = tag(
            Key::indexed("barita-services-chip", id),
            scope_word,
            Role::BadgeAccentFill,
            cx,
        );
        let mut scope_cell = view_cell(
            cell_key("barita-services", id, 3),
            w(3),
            ROW,
            vec![scope_chip],
            theme,
        );
        scope_cell.style.justify_content = JustifyContent::FLEX_END;
        let (mark, tip) = match (card::protection(item), mine) {
            (card::Protection::Name, _) => (Some("lock"), copy::services::PROTECTED_TIP),
            (card::Protection::Rule(..), _) => (Some("lock"), copy::services::PROTECTED_RULE_TIP),
            (card::Protection::None, Some(_)) => (Some("undo"), copy::services::CHANGED_TIP),
            (card::Protection::None, None) => (None, ""),
        };
        let lock: Vec<View> = mark
            .map(|name| {
                view::icon(Key::indexed("barita-services-lock", id), name, icon::SM)
                    .tint(Role::TextFaint)
                    .label(tip)
            })
            .into_iter()
            .collect();
        let lock_cell = view_cell(cell_key("barita-services", id, 4), w(4), ROW, lock, theme);
        table_row(
            Self::row_key(item),
            inner,
            ROW,
            vec![dot_cell, unit_cell, package_cell, scope_cell, lock_cell],
            self.selected.as_deref() == Some(item.key.as_str()),
            self.grid.list.cursor() == Some(at) && cx.lit(Self::spec().list_key).focused,
            theme,
        )
    }
}
