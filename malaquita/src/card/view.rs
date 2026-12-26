//! The card's page: head, origin selector, screenshots, facts, permissions, the AUR block or
//! the technical card, in one scrolling column of the content measure.

use celestina_app::{
    controls::{button_with_icon, ButtonKind},
    table::cut_to_width,
    UiEvent, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, size, spacing};
use celestina_ui::{view, Key, Plate, View};
use malaquita_core::{card::TechnicalCard, search::Origin};
use taffy::{AlignItems, LengthPercentage};

use crate::{
    copy,
    rows::{origin_label, origin_role},
    source::OperateKind,
    widgets::{
        blank, chip_width, chips, column_width, hint, id_of, label, note_height, plate, style,
        tile, Stack, LABEL_HEIGHT, TALL_ROW,
    },
};

use super::{Action, Calisto, Card, CardPage, Load, OriginFacts};

const HEAD_HEIGHT: f32 = 84.0;
const OPTION_HEIGHT: f32 = 56.0;
const SHOT_HEIGHT: f32 = 96.0;
const FACT_HEIGHT: f32 = 48.0;
const FIELD_HEIGHT: f32 = 44.0;
const PERMISSION_LINE: f32 = 28.0;
const BUTTON_HEIGHT: f32 = 38.0;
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
        let theme = cx.theme;
        match &self.load {
            Load::Idle | Load::Loading => blank(
                "malaquita-card-loading",
                "loader-circle",
                copy::card::LOADING_TITLE,
                copy::card::LOADING_TEXT,
                Vec::new(),
                area,
                theme,
            ),
            Load::Missing => blank(
                "malaquita-card-missing",
                "circle-alert",
                copy::card::MISSING_TITLE,
                copy::card::MISSING_TEXT,
                Vec::new(),
                area,
                theme,
            ),
            Load::Ready(card) => {
                let Some(origin) = self.selected_origin() else {
                    return blank(
                        "malaquita-card-missing",
                        "circle-alert",
                        copy::card::MISSING_TITLE,
                        copy::card::MISSING_TEXT,
                        Vec::new(),
                        area,
                        theme,
                    );
                };
                let width = column_width(area.0);
                let (column, height) = self.column(card, origin, width, cx);
                self.scroller.view(scroll_key(), column, height, area.1)
            }
        }
    }

    fn column(
        &self,
        card: &Card,
        origin: &OriginFacts,
        width: f32,
        cx: &ViewCx<'_>,
    ) -> (View, f32) {
        let theme = cx.theme;
        let mut stack = Stack::new(Key::named("malaquita-card-col"), width);
        let wide = width >= WIDE;
        stack.push(head(card, origin, width, wide, cx), HEAD_HEIGHT);
        if !wide {
            stack.push(actions(card, origin, cx), BUTTON_HEIGHT);
        }
        if card.origins.len() > 1 {
            stack.push(
                label(
                    Key::named("malaquita-card-where-label"),
                    copy::card::WHERE,
                    cx,
                ),
                LABEL_HEIGHT,
            );
            stack.push(self.selector(card, width, cx), OPTION_HEIGHT);
            let why = match origin.origin {
                Origin::Repo { .. } => copy::card::WHY_REPO,
                Origin::Flathub { .. } => copy::card::WHY_FLATPAK,
                Origin::Aur => copy::card::WHY_AUR,
            };
            stack.push(
                hint(Key::named("malaquita-card-why"), "info", why, width, theme),
                note_height(why, width, theme),
            );
        }
        if card.has_card {
            stack.push(
                label(
                    Key::named("malaquita-card-shots-label"),
                    copy::card::SCREENSHOTS,
                    cx,
                ),
                LABEL_HEIGHT,
            );
            stack.push(screenshots(width, cx), SHOT_HEIGHT);
        }
        let (facts_view, facts_height) = facts(card, origin, width, cx);
        stack.push(facts_view, facts_height);
        if !origin.new_deps.is_empty() && !origin.installed {
            let (view, height) = self.deps(origin, width, cx);
            stack.push(view, height);
        }
        if let Some(permissions) = &origin.permissions {
            let (view, height) = permissions_block(permissions, width, cx);
            stack.push(view, height);
        }
        if matches!(origin.origin, Origin::Aur) {
            let (view, height) = aur_block(card, width, cx);
            stack.push(view, height);
        }
        if let Some(technical) = &card.technical {
            let (view, height) = technical_block(technical, width, cx);
            stack.push(view, height);
        }
        if !card.has_card && !matches!(origin.origin, Origin::Aur) {
            stack.push(
                hint(
                    Key::named("malaquita-card-unseen"),
                    "info",
                    copy::card::NO_APP_CARD,
                    width,
                    theme,
                ),
                note_height(copy::card::NO_APP_CARD, width, theme),
            );
        }
        stack.finish()
    }

    /// The origin selector: one radio card per origin; the first says «Recomendado».
    fn selector(&self, card: &Card, width: f32, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let count = card.origins.len();
        let cell = (width - (count as f32 - 1.0) * spacing::SM) / count as f32;
        let mut row = view::row(Key::named("malaquita-card-selector")).gap(spacing::SM);
        for (index, origin) in card.origins.iter().enumerate() {
            let chosen = index == self.selected.min(count - 1);
            let seed = id_of(&format!("origin{index}"));
            let room = (cell - 2.0 * spacing::MD).max(0.0);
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
                .gap(spacing::SM)
                .child(view::text(
                    Key::indexed("malaquita-card-option-name", seed),
                    &name,
                    title,
                ));
            first_line.style.align_items = AlignItems::CENTER;
            if index == 0 && count > 1 {
                first_line = first_line.child(crate::widgets::chip(
                    Key::indexed("malaquita-card-option-chip", seed),
                    Key::indexed("malaquita-card-option-chip-text", seed),
                    copy::chip::RECOMMENDED,
                    Role::BadgeAccentFill,
                    theme,
                ));
            }
            let line = copy::card::option_line(
                &origin.origin,
                &origin.version,
                origin.download.as_deref(),
            );
            let mut option = view::col(origin_key(index))
                .width(cell)
                .height(OPTION_HEIGHT)
                .radius(theme.radius_lg)
                .fill(if chosen {
                    Role::SurfaceSelected
                } else {
                    Role::Card
                })
                .clip()
                .plate(Plate::Row)
                .interactive()
                .focusable()
                .label(copy::card::option_label(&name, chosen))
                .child(first_line)
                .child(view::text(
                    Key::indexed("malaquita-card-option-line", seed),
                    &cut_to_width(&line, second.size, room),
                    second,
                ));
            option.style.justify_content = taffy::JustifyContent::CENTER;
            option.style.padding.left = LengthPercentage::length(spacing::MD);
            option.style.padding.right = LengthPercentage::length(spacing::MD);
            row = row.child(option);
        }
        row
    }

    /// The "new packages" block: the new dependencies, a few or all.
    fn deps(&self, origin: &OriginFacts, width: f32, cx: &ViewCx<'_>) -> (View, f32) {
        let theme = cx.theme;
        let names = if self.deps_open {
            origin.new_deps.join(", ")
        } else {
            let shown: Vec<&str> = origin.new_deps.iter().take(5).map(String::as_str).collect();
            let more = if origin.new_deps.len() > 5 { "…" } else { "" };
            format!("{}{more}", shown.join(", "))
        };
        let button = copy::card::deps_toggle(self.deps_open);
        let room = (width - 2.0 * spacing::CARD_INSET - 2.0 * spacing::MD - 120.0).max(0.0);
        let lines = ((names.chars().count() as f32 * theme.type_scale.row_secondary * 0.58)
            / room.max(1.0))
        .ceil()
        .clamp(1.0, 6.0);
        let text_height =
            theme.type_scale.row_title * 1.4 + lines * theme.type_scale.row_secondary * 1.4;
        let height = text_height.max(TALL_ROW);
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
            .width(room)
            .child(view::text(
                Key::named("malaquita-card-deps-title"),
                copy::card::DEPS_TITLE,
                first,
            ))
            .child(
                view::text(Key::named("malaquita-card-deps-names"), &names, second).max_width(room),
            );
        let mut spacer = view::row(Key::named("malaquita-card-deps-spacer")).grow();
        spacer.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        let mut row = view::row(Key::named("malaquita-card-deps-row"))
            .height(height)
            .gap(spacing::MD)
            .child(text)
            .child(spacer)
            .child(celestina_app::controls::button(
                deps_key(),
                button,
                ButtonKind::Normal,
                true,
                cx,
            ));
        row.style.align_items = AlignItems::CENTER;
        row.style.padding.left = LengthPercentage::length(spacing::MD);
        row.style.padding.right = LengthPercentage::length(spacing::MD);
        (
            plate(Key::named("malaquita-card-deps"), vec![row], width, cx),
            height + 2.0 * spacing::CARD_INSET,
        )
    }
}

fn head(card: &Card, origin: &OriginFacts, width: f32, wide: bool, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let seed = id_of(&card.id);
    let buttons_room = if wide { 220.0 } else { 0.0 };
    let room = (width - size::GLYPH_TILE_LG - 2.0 * spacing::LG - buttons_room).max(0.0);
    let name = style(
        theme.type_scale.display,
        Weight::Semibold,
        false,
        Role::TextHi,
    );
    let summary = style(theme.type_scale.body, Weight::Regular, false, Role::TextLo);
    let mut items: Vec<(String, Role)> = card
        .origins
        .iter()
        .map(|o| (origin_label(&o.origin), origin_role(&o.origin)))
        .collect();
    if origin.installed {
        items.push((copy::chip::INSTALLED.to_owned(), Role::Success));
    }
    let text = view::col(Key::indexed("malaquita-card-head-text", seed))
        .width(room)
        .gap(2.0)
        .clip()
        .child(view::text(
            Key::indexed("malaquita-card-name", seed),
            &cut_to_width(&card.name, name.size, room),
            name,
        ))
        .child(view::text(
            Key::indexed("malaquita-card-summary", seed),
            &cut_to_width(&card.summary, summary.size, room),
            summary,
        ))
        .child(chips("malaquita-card-chips", seed, &items, theme));
    let mut spacer = view::row(Key::indexed("malaquita-card-head-spacer", seed)).grow();
    spacer.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let mut head = view::row(Key::indexed("malaquita-card-head", seed))
        .width(width)
        .height(HEAD_HEIGHT)
        .gap(spacing::LG)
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
        .child(text)
        .child(spacer);
    if wide {
        head = head.child(actions(card, origin, cx));
    }
    head.style.align_items = AlignItems::CENTER;
    head.style.padding.left = LengthPercentage::length(spacing::SM);
    head
}

/// Install or remove, for the origin the selector shows.
fn actions(card: &Card, origin: &OriginFacts, cx: &ViewCx<'_>) -> View {
    let _ = card;
    let mut row = view::row(Key::named("malaquita-card-actions")).gap(spacing::SM);
    row.style.align_items = AlignItems::CENTER;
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
    let cell = (width - (count as f32 - 1.0) * spacing::MD) / count as f32;
    let mut row = view::row(Key::named("malaquita-card-shots")).gap(spacing::MD);
    for at in 0..count {
        let mut shot = view::col(Key::indexed("malaquita-card-shot", at as u64))
            .size(cell, SHOT_HEIGHT)
            .radius(theme.radius_lg)
            .fill(Role::ControlFill)
            .gap(spacing::SM)
            .child(
                view::icon(
                    Key::indexed("malaquita-card-shot-icon", at as u64),
                    "file-image",
                    icon::MD,
                )
                .tint(Role::TextFaint),
            )
            .child(view::text(
                Key::indexed("malaquita-card-shot-text", at as u64),
                &cut_to_width(
                    copy::card::NO_SCREENSHOTS,
                    theme.type_scale.caption,
                    cell - 2.0 * spacing::MD,
                ),
                style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            ));
        shot.style.align_items = AlignItems::CENTER;
        shot.style.justify_content = taffy::JustifyContent::CENTER;
        row = row.child(shot);
    }
    row
}

fn fact_cell(index: usize, name: &str, value: &str, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let room = (width - spacing::MD).max(0.0);
    view::col(Key::indexed("malaquita-card-fact", index as u64))
        .width(width)
        .height(FACT_HEIGHT)
        .clip()
        .child(view::text(
            Key::indexed("malaquita-card-fact-name", index as u64),
            name,
            style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        ))
        .child(view::text(
            Key::indexed("malaquita-card-fact-value", index as u64),
            &cut_to_width(value, theme.type_scale.row_title, room),
            style(
                theme.type_scale.row_title,
                Weight::Semibold,
                false,
                Role::TextHi,
            ),
        ))
}

/// The version, origin, sizes and new dependencies of the selected origin.
fn facts(card: &Card, origin: &OriginFacts, width: f32, cx: &ViewCx<'_>) -> (View, f32) {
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
    let _ = card;
    let inner = width - 2.0 * spacing::CARD_INSET - 2.0 * spacing::MD;
    let columns = if width >= 640.0 {
        5
    } else if width >= 420.0 {
        3
    } else {
        2
    };
    let cell = inner / columns as f32;
    let mut grid = view::col(Key::named("malaquita-card-facts-grid")).gap(spacing::SM);
    let mut lines = 0;
    for (line, group) in cells.chunks(columns).enumerate() {
        let mut row = view::row(Key::indexed("malaquita-card-facts-line", line as u64));
        for (offset, (name, value)) in group.iter().enumerate() {
            row = row.child(fact_cell(line * columns + offset, name, value, cell, cx));
        }
        grid = grid.child(row);
        lines += 1;
    }
    grid.style.padding.left = LengthPercentage::length(spacing::MD);
    grid.style.padding.top = LengthPercentage::length(spacing::SM);
    grid.style.padding.bottom = LengthPercentage::length(spacing::SM);
    let height = lines as f32 * FACT_HEIGHT
        + (lines as f32 - 1.0).max(0.0) * spacing::SM
        + 2.0 * spacing::SM
        + 2.0 * spacing::CARD_INSET;
    (
        plate(Key::named("malaquita-card-facts"), vec![grid], width, cx),
        height,
    )
}

/// The Flatpak permissions of the selected origin as chips and the way to Barita.
fn permissions_block(
    permissions: &malaquita_core::flatpak::Permissions,
    width: f32,
    cx: &ViewCx<'_>,
) -> (View, f32) {
    let theme = cx.theme;
    let items = copy::card::permission_chips(permissions);
    let inner = width - 2.0 * spacing::CARD_INSET - 2.0 * spacing::MD;
    let mut lines: Vec<Vec<(String, Role)>> = vec![Vec::new()];
    let mut used = 0.0;
    for (text, broad) in items {
        let need = chip_width(&text, theme) + spacing::XS;
        if used + need > inner && !lines.last().is_some_and(Vec::is_empty) {
            lines.push(Vec::new());
            used = 0.0;
        }
        used += need;
        let role = if broad {
            Role::Warning
        } else {
            Role::ControlFill
        };
        if let Some(line) = lines.last_mut() {
            line.push((text, role));
        }
    }
    let mut body = view::col(Key::named("malaquita-card-perms-lines")).gap(spacing::XS);
    for (at, line) in lines.iter().enumerate() {
        if line.is_empty() {
            body = body.child(view::text(
                Key::named("malaquita-card-perms-none"),
                copy::card::NO_PERMISSIONS,
                style(
                    theme.type_scale.row_secondary,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            ));
        } else {
            body = body.child(chips("malaquita-card-perms-chips", at as u64, line, theme));
        }
    }
    body.style.padding.left = LengthPercentage::length(spacing::MD);
    let title = view::text(
        Key::named("malaquita-card-perms-title"),
        copy::card::PERMISSIONS,
        style(
            theme.type_scale.row_title,
            Weight::Semibold,
            false,
            Role::TextHi,
        ),
    );
    let mut spacer = view::row(Key::named("malaquita-card-perms-spacer")).grow();
    spacer.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let mut head = view::row(Key::named("malaquita-card-perms-head"))
        .height(BUTTON_HEIGHT + spacing::SM)
        .child(title)
        .child(spacer)
        .child(button_with_icon(
            barita_key(),
            "shield",
            copy::card::OPEN_BARITA,
            ButtonKind::Normal,
            true,
            cx,
        ));
    head.style.align_items = AlignItems::CENTER;
    head.style.padding.left = LengthPercentage::length(spacing::MD);
    head.style.padding.right = LengthPercentage::length(spacing::SM);
    let height = BUTTON_HEIGHT
        + spacing::SM
        + lines.len() as f32 * PERMISSION_LINE
        + spacing::SM
        + 2.0 * spacing::CARD_INSET;
    (
        plate(
            Key::named("malaquita-card-perms"),
            vec![head, body],
            width,
            cx,
        ),
        height,
    )
}

/// Calisto's state and the AUR facts.
fn aur_block(card: &Card, width: f32, cx: &ViewCx<'_>) -> (View, f32) {
    let theme = cx.theme;
    let (title, sub) = copy::card::calisto(card.calisto.as_ref());
    let tone = match card.calisto {
        Some(Calisto::Approved { .. }) => Role::Success,
        Some(_) => Role::Warning,
        None => Role::TextLo,
    };
    let inner = width - 2.0 * spacing::CARD_INSET;
    let mut rows = vec![two_line_row(
        "malaquita-card-calisto",
        0,
        "shield",
        tone,
        &title,
        &sub,
        inner,
        theme,
    )];
    if let Some(info) = &card.aur {
        let mut facts: Vec<(String, String)> = Vec::new();
        if let Some(maintainer) = &info.maintainer {
            facts.push((copy::card::MAINTAINER.to_owned(), maintainer.clone()));
        }
        if let Some(votes) = info.votes {
            facts.push((copy::card::VOTES.to_owned(), votes.to_string()));
        }
        if let Some(date) = &info.out_of_date {
            facts.push((
                copy::card::OUT_OF_DATE.to_owned(),
                copy::card::flagged_on(date),
            ));
        }
        if let Some(url) = &info.url {
            facts.push((copy::card::PAGE.to_owned(), url.clone()));
        }
        for (at, (name, value)) in facts.iter().enumerate() {
            rows.push(two_line_row(
                "malaquita-card-aur",
                at as u64 + 1,
                "info",
                Role::TextLo,
                name,
                value,
                inner,
                theme,
            ));
        }
    }
    let height = rows.len() as f32 * TALL_ROW + 2.0 * spacing::CARD_INSET;
    (
        plate(Key::named("malaquita-card-aur-card"), rows, width, cx),
        height,
    )
}

/// A row of two lines with a leading icon.
#[allow(clippy::too_many_arguments)]
fn two_line_row(
    prefix: &'static str,
    at: u64,
    glyph: &'static str,
    tone: Role,
    first: &str,
    second: &str,
    width: f32,
    theme: &celestina_paint::Theme,
) -> View {
    let room = (width - 3.0 * spacing::MD - icon::MD).max(0.0);
    let first_style = style(
        theme.type_scale.row_title,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let second_style = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let text = view::col(Key::indexed(prefix, at * 8 + 1))
        .width(room)
        .clip()
        .child(view::text(
            Key::indexed(prefix, at * 8 + 2),
            &cut_to_width(first, first_style.size, room),
            first_style,
        ))
        .child(view::text(
            Key::indexed(prefix, at * 8 + 3),
            &cut_to_width(second, second_style.size, room),
            second_style,
        ));
    let mut row = view::row(Key::indexed(prefix, at * 8))
        .width(width)
        .height(TALL_ROW)
        .gap(spacing::MD)
        .child(view::icon(Key::indexed(prefix, at * 8 + 4), glyph, icon::MD).tint(tone))
        .child(text);
    row.style.align_items = AlignItems::CENTER;
    row.style.padding.left = LengthPercentage::length(spacing::MD);
    row
}

/// The technical card of a package with no application card: the fields of `pacman -Si`/`-Qi`.
fn technical_block(technical: &TechnicalCard, width: f32, cx: &ViewCx<'_>) -> (View, f32) {
    let theme = cx.theme;
    let inner = width - 2.0 * spacing::CARD_INSET;
    let mut fields: Vec<(&str, String)> = Vec::new();
    if let Some(repo) = &technical.repo {
        fields.push((copy::card::REPOSITORY, repo.clone()));
    }
    if !technical.licenses.is_empty() {
        fields.push((copy::card::LICENSES, technical.licenses.join(", ")));
    }
    if let Some(url) = &technical.url {
        fields.push((copy::card::PAGE, url.clone()));
    }
    if let Some(reason) = technical.install_reason {
        fields.push((copy::card::REASON, copy::card::reason(reason).to_owned()));
    }
    let lists: [(&str, &Vec<String>); 4] = [
        (copy::card::DEPENDS, &technical.depends),
        (copy::card::OPTIONAL_DEPS, &technical.optional_deps),
        (copy::card::REQUIRED_BY, &technical.required_by),
        (copy::card::OPTIONAL_FOR, &technical.optional_for),
    ];
    for (name, list) in lists {
        if !list.is_empty() {
            fields.push((name, listed(list)));
        }
    }
    if !technical.files.is_empty() {
        fields.push((copy::card::FILES, listed(&technical.files)));
    }
    let rows: Vec<View> = fields
        .iter()
        .enumerate()
        .map(|(at, (name, value))| field_row(at as u64, name, value, inner, theme))
        .collect();
    let height = rows.len() as f32 * FIELD_HEIGHT + 2.0 * spacing::CARD_INSET;
    let mut all = vec![label_row(copy::card::TECHNICAL, cx)];
    all.extend(rows);
    (
        plate(Key::named("malaquita-card-technical"), all, width, cx),
        height + LABEL_HEIGHT,
    )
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

fn field_row(at: u64, name: &str, value: &str, width: f32, theme: &celestina_paint::Theme) -> View {
    let room = (width - 2.0 * spacing::MD).max(0.0);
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
    let mut row = view::col(Key::indexed("malaquita-card-field", at * 4))
        .width(width)
        .height(FIELD_HEIGHT)
        .clip()
        .child(view::text(
            Key::indexed("malaquita-card-field", at * 4 + 1),
            name,
            first,
        ))
        .child(view::text(
            Key::indexed("malaquita-card-field", at * 4 + 2),
            &cut_to_width(value, second.size, room),
            second,
        ));
    row.style.justify_content = taffy::JustifyContent::CENTER;
    row.style.padding.left = LengthPercentage::length(spacing::MD);
    row
}
