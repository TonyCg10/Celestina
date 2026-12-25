//! Inicio: the units that start by themselves (or every unit), searchable, with a card for the
//! chosen one and the way into Hematita.

use calisto_client::{Area, Scope, ServiceItem};
use celestina_app::{
    controls::{
        button_with_icon, icon_switch, segment_key, segmented, text_field, ButtonKind, Label,
    },
    table::{Align, Column, HeadKeys, Sort, Width},
    AppCx, FieldId, TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon, radius, spacing};
use celestina_ui::{view, Key};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto};

use crate::{
    activation, copy,
    source::{self, Env},
    widgets::{
        cell_key, chip, detail, hint, id_of, list_viewport, page_area, style, table_row, view_cell,
        Grid, GridEvent, GridSpec, FOOT_HEIGHT,
    },
};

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
                        .spawn(activation::open_hematita, crate::app::Message::Hematita);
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
    }

    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = page_area(cx.size);
        let area = env.source.area(Area::Services);
        let all = source::services(&area);
        let rows = self.rows(&all);
        let part = |n: u64| Key::indexed("barita-services-page", n);

        let search = text_field(
            Self::search_key(),
            SEARCH,
            copy::services::SEARCH,
            None,
            true,
            cx,
        )
        .width(SEARCH_WIDTH);
        let count = view::text(
            part(1),
            &copy::services::count(rows.len(), all.len()),
            style(
                theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::TextFaint,
            ),
        );
        let mut spacer = view::row(part(2)).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        let scopes = view::row(part(3)).children([
            icon_switch(
                Self::system_key(),
                "monitor",
                Label::new(copy::services::SYSTEM_LABEL),
                self.system,
                true,
                cx,
            ),
            icon_switch(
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
        let bar_height = control::FIELD_HEIGHT.max(control::ICON_BUTTON_SIZE);
        let mut bar = view::row(part(4))
            .height(bar_height)
            .gap(spacing::SM)
            .children([search, count, spacer, scopes, reach]);
        bar.style.align_items = AlignItems::CENTER;

        let inner = width - 2.0 * spacing::CARD_INSET;
        let viewport = list_viewport(height, bar_height);
        let panel = self.grid.view(
            &Self::spec(),
            rows.len(),
            (width, viewport),
            Some(copy::services::NO_MATCH),
            cx,
            |at, widths| match rows.get(at) {
                Some(item) => self.row(item, widths, inner, at, cx),
                None => view::row(part(9)).height(ROW),
            },
        );

        let selected = self
            .selected
            .as_ref()
            .and_then(|key| all.iter().find(|item| &item.key == key));
        let foot = match selected {
            Some(item) => {
                let mut lines = vec![format!(
                    "{}{}",
                    item.unit,
                    if item.protected {
                        copy::services::PROTECTED
                    } else {
                        ""
                    }
                )];
                lines.push(if item.required_by.is_empty() {
                    copy::services::NOBODY_ASKS.to_owned()
                } else {
                    copy::services::required_by(&item.required_by, item.required_by_more)
                });
                if !item.listens.is_empty() {
                    let addresses: Vec<String> = item
                        .listens
                        .iter()
                        .map(|text| {
                            text.split_once(':')
                                .map_or(text.clone(), |(_, rest)| rest.to_owned())
                        })
                        .collect();
                    lines.push(copy::services::listens(&addresses));
                }
                let open = button_with_icon(
                    Self::hematita_key(),
                    "toolbox",
                    copy::services::OPEN_IN_HEMATITA,
                    ButtonKind::Normal,
                    true,
                    cx,
                );
                detail(
                    Key::named("barita-services-detail"),
                    &lines,
                    width,
                    Some(open),
                    cx,
                )
            }
            None => hint(
                Key::named("barita-services-note"),
                "info",
                copy::services::NOTE,
                width,
                theme,
            ),
        };
        let foot = view::col(part(5)).height(FOOT_HEIGHT).child(foot);
        view::col(Key::named("barita-services-page"))
            .size(width, height)
            .gap(spacing::SM)
            .children([bar, panel, foot])
    }

    fn row(
        &self,
        item: &ServiceItem,
        widths: &[f32],
        inner: f32,
        at: usize,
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
        let dot_cell = view_cell(cell_key("barita-services", id, 0), w(0), ROW, vec![dot]);

        let room = (w(1) - 2.0 * spacing::SM).max(0.0);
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
            .width(room)
            .clip();
        names.style.justify_content = JustifyContent::CENTER;
        names = names.child(view::text(
            Key::indexed("barita-services-name", id),
            &celestina_app::table::cut_to_width(
                if leads { &item.description } else { &item.unit },
                first.size,
                room,
            ),
            first,
        ));
        let sub = format!(
            "{}{}",
            if leads { item.unit.as_str() } else { "" },
            if item.at_boot {
                ""
            } else {
                copy::services::NOT_ALONE
            }
        );
        let sub = sub.trim_start_matches(" · ").to_owned();
        if !sub.is_empty() {
            names = names.child(view::text(
                Key::indexed("barita-services-sub", id),
                &celestina_app::table::cut_to_width(&sub, second.size, room),
                second,
            ));
        }
        let unit_cell = view_cell(cell_key("barita-services", id, 1), w(1), ROW, vec![names]);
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
        let scope_chip = chip(
            Key::indexed("barita-services-chip", id),
            Key::indexed("barita-services-chip-text", id),
            scope_word,
            Role::BadgeAccentFill,
            theme,
        );
        let mut scope_cell = view_cell(
            cell_key("barita-services", id, 3),
            w(3),
            ROW,
            vec![scope_chip],
        );
        scope_cell.style.justify_content = JustifyContent::FLEX_END;
        let lock = if item.protected {
            vec![
                view::icon(Key::indexed("barita-services-lock", id), "lock", icon::SM)
                    .tint(Role::TextFaint),
            ]
        } else {
            Vec::new()
        };
        let lock_cell = view_cell(cell_key("barita-services", id, 4), w(4), ROW, lock);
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
