//! The card's page: head, origin selector, screenshots, facts, permissions, the AUR block or
//! the technical card, in one scrolling column of the content measure.

use celestina_app::{
    controls::{button_with_icon, ButtonKind},
    page, UiEvent, ViewCx,
};
use celestina_app_pieces::{row as list_row, tile_selected, Cut, Lead, RowSpec, Tone};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, size};
use celestina_ui::{view, Align, Justify, Key, Plate, View};
use malaquita_core::{card::TechnicalCard, search::Origin};
use taffy::{LengthPercentage, LengthPercentageAuto};

use crate::{
    copy,
    leftovers::section::created_view,
    rows::{origin_label, origin_tone},
    source::OperateKind,
    widgets::{blank, chips, column, id_of, label, labelled, note, plate, style, tile},
};

use super::{Action, Calisto, Card, CardPage, Load, OriginFacts};

/// Between a name and its summary.
const LINE_GAP: f32 = 2.0;
const HEAD_HEIGHT: f32 = 84.0;
const OPTION_HEIGHT: f32 = 56.0;
const SHOT_HEIGHT: f32 = 96.0;
const FIELD_HEIGHT: f32 = 44.0;
/// The head puts the buttons beside the name from this width.
const WIDE: f32 = 560.0;
/// The technical card lists at most this many of a long list's entries.
const LIST_ITEMS: usize = 12;

pub fn scroll_key() -> Key {
    Key::named("malaquita-card-scroll")
}

pub fn install_key() -> Key {
    Key::named("malaquita-card-install")
}

pub fn remove_key() -> Key {
    Key::named("malaquita-card-remove")
}

pub fn deps_key() -> Key {
    Key::named("malaquita-card-deps")
}

pub fn barita_key() -> Key {
    Key::named("malaquita-card-barita")
}

pub fn origin_key(index: usize) -> Key {
    Key::indexed("malaquita-card-origin", index as u64)
}

impl CardPage {
    /// The wheel and the card's buttons.
    pub fn event(&mut self, ev: &UiEvent) -> Option<Action> {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => self.click(*key),
            _ => {
                self.scroller.event(ev);
                None
            }
        }
    }

    fn click(&mut self, key: Key) -> Option<Action> {
        let card = self.card()?;
        for index in 0..card.origins.len() {
            if key == origin_key(index) {
                self.selected = index;
                self.deps_open = false;
                return None;
            }
        }
        if key == install_key() {
            return self.operation(OperateKind::Install).map(Action::Operate);
        }
        if key == remove_key() {
            return self.operation(OperateKind::Remove).map(Action::Operate);
        }
        if key == deps_key() {
            self.deps_open = !self.deps_open;
            return None;
        }
        if key == barita_key() {
            return Some(Action::OpenBarita(card.id.clone()));
        }
        None
    }

    /// The page for an area `area` px.
    pub fn view(&self, area: (f32, f32), cx: &ViewCx<'_>) -> View {
        let missing = || {
            blank(
                "malaquita-card-missing",
                "circle-alert",
                false,
                copy::card::MISSING_TITLE,
                copy::card::MISSING_TEXT,
                None,
                cx,
            )
        };
        match &self.load {
            Load::Idle | Load::Loading => blank(
                "malaquita-card-loading",
                "package",
                true,
                copy::card::LOADING_TITLE,
                copy::card::LOADING_TEXT,
                None,
                cx,
            ),
            Load::Missing => missing(),
            Load::Ready(card) => {
                let Some(origin) = self.selected_origin() else {
                    return missing();
                };
                let width = area.0;
                let column = self.column(card, origin, width, cx);
                self.scroller.view(scroll_key(), column, area.1)
            }
        }
    }

    fn column(&self, card: &Card, origin: &OriginFacts, width: f32, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let wide = width >= WIDE;
        let inner = width - 2.0 * theme.metrics.plate_padding;
        let mut page_blocks = vec![plate(
            Key::named("malaquita-card-head-card"),
            vec![head(card, origin, inner, wide, cx)],
            width,
            cx,
        )];
        if !wide {
            page_blocks.push(actions(origin, cx));
        }
        // Each card with its weight for the column split, built once its width is known.
        type Block<'a> = (Box<dyn Fn(f32) -> View + 'a>, usize);
        let mut blocks: Vec<Block<'_>> = Vec::new();
        if card.origins.len() > 1 {
            let why = match origin.origin {
                Origin::Repo { .. } => copy::card::WHY_REPO,
                Origin::Flathub { .. } => copy::card::WHY_FLATPAK,
                Origin::Aur => copy::card::WHY_AUR,
            };
            let block = move |w: f32| {
                view::col(Key::named("malaquita-card-origin"))
                    .gap(cx.theme.spacing.sm)
                    .child(labelled(
                        Key::named("malaquita-card-where"),
                        copy::card::WHERE,
                        self.selector(card, w, cx),
                        cx,
                    ))
                    .child(note(Key::named("malaquita-card-why"), "info", why, w, cx))
            };
            blocks.push((Box::new(block), 3));
        }
        if card.has_card {
            let block = move |w: f32| {
                labelled(
                    Key::named("malaquita-card-shots-block"),
                    copy::card::SCREENSHOTS,
                    screenshots(w, cx),
                    cx,
                )
            };
            blocks.push((Box::new(block), 3));
        }
        blocks.push((Box::new(move |w| facts(origin, w, cx)), 3));
        if !origin.new_deps.is_empty() && !origin.installed {
            blocks.push((Box::new(move |w| self.deps(origin, w, cx)), 1));
        }
        if let Some(permissions) = &origin.permissions {
            let block = move |w| permissions_block(permissions, w, cx);
            blocks.push((Box::new(block), 4));
        }
        if matches!(origin.origin, Origin::Aur) {
            blocks.push((Box::new(move |w| aur_block(card, w, cx)), 4));
        }
        if let Some(technical) = &card.technical {
            blocks.push((Box::new(move |w| technical_block(technical, w, cx)), 3));
        }
        let each = page::column_width(width, blocks.len());
        let blocks = blocks
            .into_iter()
            .map(|(block, weight)| (block(each), weight))
            .collect();
        page_blocks.push(page::cards("malaquita-card", width, blocks));
        if let Some(created) = self.created.as_ref().filter(|_| origin.installed) {
            page_blocks.extend(created_view(created, width, cx));
        }
        if !card.has_card && !matches!(origin.origin, Origin::Aur) {
            page_blocks.push(note(
                Key::named("malaquita-card-unseen"),
                "info",
                copy::card::NO_APP_CARD,
                width,
                cx,
            ));
        }
        column(Key::named("malaquita-card-col"), width, theme).children(page_blocks)
    }

    /// The origin selector: one radio card per origin; the first says «Recomendado».
    fn selector(&self, card: &Card, width: f32, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let count = card.origins.len();
        let gap = theme.spacing.sm;
        let cell = (width - (count as f32 - 1.0) * gap) / count as f32;
        let mut row = view::row(Key::named("malaquita-card-selector")).gap(gap);
        for (index, origin) in card.origins.iter().enumerate() {
            let chosen = index == self.selected.min(count - 1);
            let seed = id_of(&format!("origin{index}"));
            let title = style(
                theme.type_scale.row_title,
                Weight::Semibold,
                false,
                Role::TextHi,
            );
            let second = style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            );
            let name = origin_label(&origin.origin);
            let mut first_line = view::row(Key::indexed("malaquita-card-option-head", seed))
                .gap(gap)
                .align(Align::Center)
                .child(
                    view::text(
                        Key::indexed("malaquita-card-option-name", seed),
                        &name,
                        title,
                    )
                    .elide()
                    .min_width(0.0),
                );
            if index == 0 && count > 1 {
                first_line = first_line.child(celestina_app_pieces::chip(
                    Key::indexed("malaquita-card-option-chip", seed),
                    copy::chip::RECOMMENDED,
                    Tone::Info,
                    cx,
                ));
            }
            let line = copy::card::option_line(
                &origin.origin,
                &origin.version,
                origin.download.as_deref(),
            );
            let mut option = view::col(origin_key(index))
                .width(cell)
                .radius(theme.radius_lg)
                .fill(Role::Card)
                .padding_xy(theme.spacing.md, theme.spacing.xs)
                .justify(Justify::Center)
                .clip()
                .plate(Plate::Row)
                .interactive()
                .focusable()
                .label(copy::card::option_label(&name, chosen))
                .child(first_line)
                .child(
                    view::text(
                        Key::indexed("malaquita-card-option-line", seed),
                        &line,
                        second,
                    )
                    .elide(),
                );
            option.style.min_size.height = LengthPercentageAuto::length(OPTION_HEIGHT);
            row = row.child(if chosen {
                tile_selected(option, theme)
            } else {
                option
            });
        }
        row
    }

    /// The "new packages" block: the new dependencies, a few or all.
    fn deps(&self, origin: &OriginFacts, width: f32, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let names = if self.deps_open {
            origin.new_deps.join(", ")
        } else {
            let shown: Vec<&str> = origin.new_deps.iter().take(5).map(String::as_str).collect();
            let more = if origin.new_deps.len() > 5 { "…" } else { "" };
            format!("{}{more}", shown.join(", "))
        };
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
        let text = view::col(Key::named("malaquita-card-deps-text"))
            .grow()
            .min_width(0.0)
            .child(
                view::text(
                    Key::named("malaquita-card-deps-title"),
                    copy::card::DEPS_TITLE,
                    first,
                )
                .elide(),
            )
            .child(view::text(Key::named("malaquita-card-deps-names"), &names, second).wrap());
        let row = view::row(Key::named("malaquita-card-deps-row"))
            .gap(theme.spacing.md)
            .padding_xy(theme.spacing.md, theme.spacing.xs)
            .align(Align::Center)
            .child(text)
            .child(
                celestina_app::controls::button(
                    deps_key(),
                    copy::card::deps_toggle(self.deps_open),
                    ButtonKind::Normal,
                    true,
                    cx,
                )
                .shrink(0.0),
            );
        plate(Key::named("malaquita-card-deps"), vec![row], width, cx)
    }
}

fn head(card: &Card, origin: &OriginFacts, width: f32, wide: bool, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let seed = id_of(&card.id);
    let name = style(
        theme.type_scale.display,
        Weight::Semibold,
        false,
        Role::TextHi,
    );
    let summary = style(theme.type_scale.body, Weight::Regular, false, Role::TextLo);
    let mut items: Vec<(String, Tone)> = card
        .origins
        .iter()
        .map(|o| (origin_label(&o.origin), origin_tone(&o.origin)))
        .collect();
    if origin.installed {
        items.push((copy::chip::INSTALLED.to_owned(), Tone::Good));
    }
    let text = view::col(Key::indexed("malaquita-card-head-text", seed))
        .grow()
        .min_width(0.0)
        .gap(LINE_GAP)
        .child(view::text(Key::indexed("malaquita-card-name", seed), &card.name, name).elide())
        .child(
            view::text(
                Key::indexed("malaquita-card-summary", seed),
                &card.summary,
                summary,
            )
            .wrap(),
        )
        .child(chips("malaquita-card-chips", seed, &items, cx));
    let mut head = view::row(Key::indexed("malaquita-card-head", seed))
        .width(width)
        .gap(theme.spacing.lg)
        .align(Align::Center)
        .child(tile(
            Key::indexed("malaquita-card-tile", seed),
            card.icon.as_ref(),
            if card.has_card {
                "app-window"
            } else {
                "package"
            },
            size::GLYPH_TILE_LG,
        ))
        .child(text);
    if wide {
        head = head.child(actions(origin, cx).shrink(0.0));
    }
    head.style.min_size.height = LengthPercentageAuto::length(HEAD_HEIGHT);
    head.style.padding.left = LengthPercentage::length(theme.spacing.sm);
    head
}

/// Install or remove, for the origin the selector shows.
fn actions(origin: &OriginFacts, cx: &ViewCx<'_>) -> View {
    let row = view::row(Key::named("malaquita-card-actions"))
        .gap(cx.theme.spacing.sm)
        .align(Align::Center);
    if origin.installed {
        row.child(button_with_icon(
            remove_key(),
            "user-trash",
            copy::card::REMOVE,
            ButtonKind::Normal,
            true,
            cx,
        ))
    } else {
        row.child(button_with_icon(
            install_key(),
            "arrow-down",
            copy::card::INSTALL,
            ButtonKind::Main,
            true,
            cx,
        ))
    }
}

/// The screenshots' places: the catalog of this build carries no screenshot URLs, so the
/// boxes say so.
fn screenshots(width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let count = if width >= WIDE { 3 } else { 2 };
    let gap = theme.spacing.md;
    let cell = (width - (count as f32 - 1.0) * gap) / count as f32;
    let words = style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let mut row = view::row(Key::named("malaquita-card-shots")).gap(gap);
    for at in 0..count {
        row = row.child(
            view::col(Key::indexed("malaquita-card-shot", at as u64))
                .size(cell, SHOT_HEIGHT)
                .radius(theme.radius_lg)
                .fill(Role::ControlFill)
                .gap(theme.spacing.sm)
                .padding_xy(theme.spacing.md, 0.0)
                .align(Align::Center)
                .justify(Justify::Center)
                .child(
                    view::icon(
                        Key::indexed("malaquita-card-shot-icon", at as u64),
                        "file-image",
                        icon::MD,
                    )
                    .tint(Role::TextFaint),
                )
                .child(
                    view::text(
                        Key::indexed("malaquita-card-shot-text", at as u64),
                        copy::card::NO_SCREENSHOTS,
                        words,
                    )
                    .elide()
                    .max_width((cell - 2.0 * gap).max(0.0)),
                ),
        );
    }
    row
}

fn fact_cell(index: usize, name: &str, value: &str, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let caption = style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let strong = style(
        theme.type_scale.row_title,
        Weight::Semibold,
        false,
        Role::TextHi,
    );
    view::col(Key::indexed("malaquita-card-fact", index as u64))
        .width(width)
        .padding_sides(0.0, 0.0, theme.spacing.xs)
        .child(
            view::text(
                Key::indexed("malaquita-card-fact-name", index as u64),
                name,
                caption,
            )
            .elide(),
        )
        .child(
            view::text(
                Key::indexed("malaquita-card-fact-value", index as u64),
                value,
                strong,
            )
            .wrap_lines(2),
        )
}

/// The version, origin, sizes and new dependencies of the selected origin.
fn facts(origin: &OriginFacts, width: f32, cx: &ViewCx<'_>) -> View {
    let unknown = copy::card::UNKNOWN;
    let deps = if origin.installed {
        copy::card::ALREADY_INSTALLED.to_owned()
    } else if matches!(origin.origin, Origin::Aur) {
        copy::card::DEPS_AT_BUILD.to_owned()
    } else if matches!(origin.origin, Origin::Flathub { .. }) {
        copy::card::DEPS_RUNTIME.to_owned()
    } else if origin.new_deps.is_empty() {
        copy::card::NO_NEW_DEPS.to_owned()
    } else {
        copy::card::new_deps(origin.new_deps.len())
    };
    let version = if origin.version.is_empty() {
        unknown.to_owned()
    } else {
        origin.version.clone()
    };
    let cells = [
        (copy::card::VERSION, version),
        (copy::card::ORIGIN, origin_label(&origin.origin)),
        (
            copy::card::DOWNLOAD,
            origin
                .download
                .clone()
                .unwrap_or_else(|| unknown.to_owned()),
        ),
        (
            copy::card::INSTALLED_SIZE,
            origin
                .installed_size
                .clone()
                .unwrap_or_else(|| unknown.to_owned()),
        ),
        (copy::card::NEW_DEPS, deps),
    ];
    let theme = cx.theme;
    let inner = width - 2.0 * theme.metrics.plate_padding - 2.0 * theme.spacing.md;
    let columns = if width >= 640.0 {
        5
    } else if width >= 420.0 {
        3
    } else {
        2
    };
    let cell = inner / columns as f32;
    let mut grid = view::col(Key::named("malaquita-card-facts-grid"))
        .gap(theme.spacing.sm)
        .padding_xy(theme.spacing.md, theme.spacing.sm);
    for (line, group) in cells.chunks(columns).enumerate() {
        let mut row = view::row(Key::indexed("malaquita-card-facts-line", line as u64));
        for (offset, (name, value)) in group.iter().enumerate() {
            row = row.child(fact_cell(line * columns + offset, name, value, cell, cx));
        }
        grid = grid.child(row);
    }
    plate(Key::named("malaquita-card-facts"), vec![grid], width, cx)
}

/// The Flatpak permissions of the selected origin as chips and the way to Barita.
fn permissions_block(
    permissions: &malaquita_core::flatpak::Permissions,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let items: Vec<(String, Tone)> = copy::card::permission_chips(permissions)
        .into_iter()
        .map(|(text, broad)| (text, if broad { Tone::Warn } else { Tone::Plain }))
        .collect();
    let body = if items.is_empty() {
        view::text(
            Key::named("malaquita-card-perms-none"),
            copy::card::NO_PERMISSIONS,
            style(
                theme.type_scale.row_secondary,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        )
        .wrap()
    } else {
        chips("malaquita-card-perms-chips", 0, &items, cx)
    };
    let mut lines = view::col(Key::named("malaquita-card-perms-lines"))
        .padding_xy(theme.spacing.md, 0.0)
        .child(body);
    lines.style.padding.bottom = LengthPercentage::length(theme.spacing.sm);
    let title = view::text(
        Key::named("malaquita-card-perms-title"),
        copy::card::PERMISSIONS,
        style(
            theme.type_scale.row_title,
            Weight::Semibold,
            false,
            Role::TextHi,
        ),
    )
    .elide()
    .grow()
    .min_width(0.0);
    let mut head = view::row(Key::named("malaquita-card-perms-head"))
        .height(theme.metrics.button + theme.spacing.sm)
        .gap(theme.spacing.md)
        .align(Align::Center)
        .child(title)
        .child(
            button_with_icon(
                barita_key(),
                "shield",
                copy::card::OPEN_BARITA,
                ButtonKind::Normal,
                true,
                cx,
            )
            .shrink(0.0),
        );
    head.style.padding.left = LengthPercentage::length(theme.spacing.md);
    head.style.padding.right = LengthPercentage::length(theme.spacing.sm);
    plate(
        Key::named("malaquita-card-perms"),
        vec![head, lines],
        width,
        cx,
    )
}

/// Calisto's state and the AUR facts.
fn aur_block(card: &Card, width: f32, cx: &ViewCx<'_>) -> View {
    let (title, sub) = copy::card::calisto(card.calisto.as_ref());
    let tone = match card.calisto {
        Some(Calisto::Approved { .. }) => Role::Success,
        Some(_) => Role::Warning,
        None => Role::TextLo,
    };
    let inner = width - 2.0 * cx.theme.metrics.plate_padding;
    let line = |at: u64, glyph, tone, first: &str, second: &str, cut| {
        let spec = RowSpec {
            lead: Lead::View(
                view::icon(Key::indexed("malaquita-card-aur-icon", at), glyph, icon::MD).tint(tone),
            ),
            title: first,
            detail: Some(second),
            detail_cut: cut,
            selected: false,
            enabled: true,
            trailing: Vec::new(),
        };
        let mut row = list_row(Key::indexed("malaquita-card-aur", at), spec, cx).width(inner);
        row.interactive = false;
        row.focusable = false;
        row
    };
    let mut rows = vec![line(0, "shield", tone, &title, &sub, Cut::Wrap)];
    if let Some(info) = &card.aur {
        let mut facts: Vec<(&str, String, Cut)> = Vec::new();
        if let Some(maintainer) = &info.maintainer {
            facts.push((copy::card::MAINTAINER, maintainer.clone(), Cut::End));
        }
        if let Some(votes) = info.votes {
            facts.push((copy::card::VOTES, votes.to_string(), Cut::End));
        }
        if let Some(date) = &info.out_of_date {
            facts.push((
                copy::card::OUT_OF_DATE,
                copy::card::flagged_on(date),
                Cut::End,
            ));
        }
        if let Some(url) = &info.url {
            facts.push((copy::card::PAGE, url.clone(), Cut::Middle));
        }
        for (at, (name, value, cut)) in facts.iter().enumerate() {
            rows.push(line(at as u64 + 1, "info", Role::TextLo, name, value, *cut));
        }
    }
    plate(Key::named("malaquita-card-aur-card"), rows, width, cx)
}

/// The technical card of a package with no application card: the fields of `pacman -Si`/`-Qi`.
fn technical_block(technical: &TechnicalCard, width: f32, cx: &ViewCx<'_>) -> View {
    let inner = width - 2.0 * cx.theme.metrics.plate_padding;
    let mut fields: Vec<(&str, String, bool)> = Vec::new();
    if let Some(repo) = &technical.repo {
        fields.push((copy::card::REPOSITORY, repo.clone(), false));
    }
    if !technical.licenses.is_empty() {
        fields.push((copy::card::LICENSES, technical.licenses.join(", "), false));
    }
    if let Some(url) = &technical.url {
        fields.push((copy::card::PAGE, url.clone(), true));
    }
    if let Some(reason) = technical.install_reason {
        fields.push((
            copy::card::REASON,
            copy::card::reason(reason).to_owned(),
            false,
        ));
    }
    let lists: [(&str, &Vec<String>); 4] = [
        (copy::card::DEPENDS, &technical.depends),
        (copy::card::OPTIONAL_DEPS, &technical.optional_deps),
        (copy::card::REQUIRED_BY, &technical.required_by),
        (copy::card::OPTIONAL_FOR, &technical.optional_for),
    ];
    for (name, list) in lists {
        if !list.is_empty() {
            fields.push((name, listed(list), false));
        }
    }
    if !technical.files.is_empty() {
        fields.push((copy::card::FILES, listed(&technical.files), true));
    }
    let rows: Vec<View> = fields
        .iter()
        .enumerate()
        .map(|(at, (name, value, path))| field_row(at as u64, name, value, *path, inner, cx.theme))
        .collect();
    let mut all = vec![label_row(copy::card::TECHNICAL, cx)];
    all.extend(rows);
    plate(Key::named("malaquita-card-technical"), all, width, cx)
}

fn label_row(text: &str, cx: &ViewCx<'_>) -> View {
    label(Key::named("malaquita-card-technical-label"), text, cx)
}

/// The first items of a long list and how many more there are.
fn listed(list: &[String]) -> String {
    let shown: Vec<&str> = list.iter().take(LIST_ITEMS).map(String::as_str).collect();
    let rest = list.len().saturating_sub(LIST_ITEMS);
    if rest == 0 {
        shown.join(", ")
    } else {
        format!("{}, {}", shown.join(", "), copy::card::and_more(rest))
    }
}

/// A field's name over its value; a path or an address is cut in the middle.
fn field_row(
    at: u64,
    name: &str,
    value: &str,
    path: bool,
    width: f32,
    theme: &celestina_paint::Theme,
) -> View {
    let first = style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let second = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let value = view::text(
        Key::indexed("malaquita-card-field", at * 4 + 2),
        value,
        second,
    );
    let mut row = view::col(Key::indexed("malaquita-card-field", at * 4))
        .width(width)
        .padding_xy(theme.spacing.md, 0.0)
        .justify(Justify::Center)
        .child(
            view::text(
                Key::indexed("malaquita-card-field", at * 4 + 1),
                name,
                first,
            )
            .elide(),
        )
        .child(if path {
            value.elide_middle()
        } else {
            value.elide()
        });
    row.style.min_size.height = LengthPercentageAuto::length(FIELD_HEIGHT);
    row
}
