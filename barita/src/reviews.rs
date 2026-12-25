//! AUR: the packages the person approved, and when (the preview's table of approvals).

use calisto_client::{Area, ReviewItem, ReviewState};
use celestina_app::{
    table::{Align, Column, HeadKeys, Width},
    TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::Role;
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key};

use crate::{
    clock::parse_iso,
    copy,
    source::{self, Env},
    widgets::{
        cell_key, chip, hint, id_of, note_height, page_area, table_row, text_cell, view_cell, Grid,
        GridEvent, GridSpec,
    },
};

const PREFIX: &str = "barita-reviews";
/// The preview's row: two lines tall. Token candidate: none names it.
const ROW: f32 = 46.0;

const COLUMNS: [Column; 5] = [
    Column {
        id: 0,
        title: copy::reviews::PACKAGE,
        width: Width::Flex(110.0),
        align: Align::Start,
        sortable: false,
    },
    Column {
        id: 1,
        title: copy::reviews::INSTALLED,
        width: Width::Flex(80.0),
        align: Align::Start,
        sortable: false,
    },
    Column {
        id: 2,
        title: copy::reviews::APPROVED,
        width: Width::Flex(130.0),
        align: Align::Start,
        sortable: false,
    },
    Column {
        id: 3,
        title: copy::reviews::STATE,
        width: Width::Fixed(150.0),
        align: Align::Start,
        sortable: false,
    },
    Column {
        id: 4,
        title: copy::reviews::ACCEPTED,
        width: Width::Flex(110.0),
        align: Align::Start,
        sortable: false,
    },
];

#[derive(Debug)]
pub struct Reviews {
    grid: Grid,
}

impl Default for Reviews {
    fn default() -> Reviews {
        Reviews::new()
    }
}

impl Reviews {
    pub fn new() -> Reviews {
        Reviews {
            grid: Grid::new(None),
        }
    }

    fn spec() -> GridSpec<'static> {
        GridSpec {
            list_key: Key::named("barita-reviews-list"),
            head: HeadKeys {
                row: Key::named("barita-reviews-head"),
                header: "barita-reviews-header",
                cell: "barita-reviews-head-cell",
            },
            columns: &COLUMNS,
            row_height: ROW,
            panel: Key::named("barita-reviews-panel"),
        }
    }

    /// How many packages have no approval of their installed version.
    pub fn pending(env: &Env) -> u32 {
        let area = env.source.area(Area::Reviews);
        source::reviews(&area)
            .iter()
            .filter(|item| item.state != ReviewState::Approved)
            .count() as u32
    }

    pub fn status(env: &Env) -> Option<String> {
        let area = env.source.area(Area::Reviews);
        let count = source::reviews(&area).len() as u32;
        Some(copy::status::reviews(count, Self::pending(env)))
    }

    pub fn event(&mut self, ev: &UiEvent, env: &Env) -> bool {
        let count = source::reviews(&env.source.area(Area::Reviews)).len();
        self.grid.event(ev, &Self::spec(), count) != GridEvent::No
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.grid.tick(Self::spec().list_key, cx);
    }

    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = page_area(cx.size);
        let area = env.source.area(Area::Reviews);
        let mut items = source::reviews(&area);
        items.sort_by(|a, b| a.pkgbase.cmp(&b.pkgbase));
        let inner = width - 2.0 * spacing::CARD_INSET;
        let notes = note_height(copy::reviews::HINT_TERMINAL, width, theme)
            + note_height(copy::reviews::HINT_OUTSIDE, width, theme);
        let room = (height
            - notes
            - 3.0 * spacing::SM
            - 2.0 * spacing::CARD_INSET
            - crate::widgets::TABLE_ROW
            - 1.0)
            .max(0.0);
        let viewport = room.min(items.len() as f32 * ROW);
        let panel = self.grid.view(
            &Self::spec(),
            items.len(),
            (width, viewport),
            Some(copy::reviews::EMPTY),
            cx,
            |at, widths| match items.get(at) {
                Some(item) => self.row(item, widths, inner, env, cx),
                None => view::row(Key::indexed("barita-reviews-gap", at as u64)).height(ROW),
            },
        );
        view::col(Key::named("barita-reviews-page"))
            .size(width, height)
            .gap(spacing::SM)
            .child(panel)
            .child(hint(
                Key::named("barita-reviews-hint-terminal"),
                "terminal",
                copy::reviews::HINT_TERMINAL,
                width,
                theme,
            ))
            .child(hint(
                Key::named("barita-reviews-hint-outside"),
                "info",
                copy::reviews::HINT_OUTSIDE,
                width,
                theme,
            ))
    }

    fn row(
        &self,
        item: &ReviewItem,
        widths: &[f32],
        inner: f32,
        env: &Env,
        cx: &ViewCx<'_>,
    ) -> View {
        let theme = cx.theme;
        let id = id_of(&item.key);
        let w = |i: usize| widths.get(i).copied().unwrap_or(0.0);
        let approved = match (
            &item.approved,
            item.approved_at.as_deref().and_then(parse_iso),
        ) {
            (Some(version), Some(at)) => format!("{version} · {}", env.zone.day(at)),
            (Some(version), None) => version.clone(),
            (None, _) => copy::reviews::NEVER.to_owned(),
        };
        let accepted: Vec<&str> = item
            .accepted
            .iter()
            .map(|word| copy::reviews::rule(word))
            .chain(item.payload.iter().map(|word| copy::reviews::payload(word)))
            .chain(
                item.network_in_build
                    .then_some(copy::reviews::BUILDS_ONLINE),
            )
            .collect();
        let accepted = if accepted.is_empty() {
            copy::reviews::NOTHING.to_owned()
        } else {
            accepted.join(", ")
        };
        let state_role = if item.state == ReviewState::Approved {
            Role::BadgeAccentFill
        } else {
            Role::Warning
        };
        let tag = chip(
            Key::indexed("barita-reviews-chip", id),
            Key::indexed("barita-reviews-chip-text", id),
            copy::reviews::state(&item.state),
            state_role,
            theme,
        );
        let cells = vec![
            text_cell(
                (PREFIX, id, 0),
                &item.pkgbase,
                (w(0), ROW),
                Align::Start,
                Role::TextHi,
                false,
                theme,
            ),
            text_cell(
                (PREFIX, id, 1),
                item.installed.as_deref().unwrap_or("—"),
                (w(1), ROW),
                Align::Start,
                Role::TextLo,
                true,
                theme,
            ),
            text_cell(
                (PREFIX, id, 2),
                &approved,
                (w(2), ROW),
                Align::Start,
                Role::TextLo,
                true,
                theme,
            ),
            view_cell(cell_key(PREFIX, id, 3), w(3), ROW, vec![tag]),
            text_cell(
                (PREFIX, id, 4),
                &accepted,
                (w(4), ROW),
                Align::Start,
                Role::TextLo,
                true,
                theme,
            ),
        ];
        table_row(
            Key::indexed("barita-reviews-row", id),
            inner,
            ROW,
            cells,
            false,
            false,
            theme,
        )
    }
}
