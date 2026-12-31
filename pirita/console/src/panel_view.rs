//! The options panel drawn at the right of console mode: title, list or cover
//! grid, and its hints.

use celestina_app::ViewCx;
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, ShadeAxis, View};
use pirita_core::activity::{Activity, Live};
use pirita_io::{
    library::{Library, ProgramRef},
    pad::LastInput,
};
use pirita_run::pad::glyph::{self, Action};
use taffy::{AlignItems, JustifyContent};

use crate::{
    copy,
    cover_search::{CoverSearch, Stage},
    covers::{Art, Covers},
    nav::Console,
    panel::{row_key, Level, Panel, Row, COLUMNS},
    ui,
    view::Hint,
};
use pirita_core::{ListSection, ProgramId, RunnerId};

// Design sizes at 2560×1440, from the approved preview.
const WIDTH: f32 = 747.0;
const INSET: f32 = 85.0;
const RADIUS: f32 = 64.0;
const PADDING: f32 = 32.0;
const GAP: f32 = 16.0;
/// Between a hint's glyph and words, under the title, and between hints.
const HINT_INNER: f32 = 12.0;
const HEAD_GAP: f32 = 8.0;
const HINT_GAP: f32 = 12.0;
const HINT_HEIGHT: f32 = 64.0;
const HINT_PADDING: f32 = 14.0;
const ROW_HEIGHT: f32 = 96.0;
const ROW_PADDING: f32 = 37.0;
const TITLE: f32 = 48.0;
const SUB: f32 = 29.0;
const TEXT: f32 = 35.0;
const HINT: f32 = 29.0;
const GLYPH: f32 = 52.0;
/// Floors that keep the panel readable in the smallest window.
const ROW_FLOOR: f32 = 38.0;
const TEXT_FLOOR: f32 = 15.0;
const TITLE_FLOOR: f32 = 20.0;
/// The veil between the console and the panel.
const VEIL: f32 = 0.72;

pub(crate) struct PanelData<'a> {
    pub console: &'a Console,
    pub panel: &'a Panel,
    pub library: &'a Library,
    pub activity: &'a Activity,
    pub covers: &'a Covers,
    pub input: &'a LastInput,
}

/// The panel's metrics for one window.
struct Sizes {
    k: f32,
    text: f32,
    scale: f32,
}

impl Sizes {
    fn of(cx: &ViewCx<'_>) -> Sizes {
        let k = (cx.size.0 / 2560.0).min(cx.size.1 / 1440.0).min(1.0);
        Sizes {
            k,
            text: (TEXT * k).max(TEXT_FLOOR),
            scale: cx.text_scale,
        }
    }

    fn px(&self, design: f32) -> f32 {
        design * self.k
    }

    fn row(&self) -> f32 {
        self.px(ROW_HEIGHT).max(ROW_FLOOR * self.scale)
    }
}

fn words(key: &str, index: u64, words: &str, size: f32, role: Role) -> View {
    ui::text(Key::indexed(key, index), words, size, Weight::Regular, role)
}

/// The words of a row and what stands at its right.
fn row_words(data: &PanelData<'_>, found: &ProgramRef<'_>, row: &Row) -> (String, String) {
    let environment = if found.entry.is_loose() {
        copy::HOME_LOOSE.to_owned()
    } else {
        found.entry.name().to_owned()
    };
    let runner = found.effective().runner.0;
    let mine = |id: &RunnerId| *id == found.effective().runner;
    match row {
        Row::Primary => {
            let words = match data.activity.live_of(&data.panel.program) {
                Some(Live::Paused) => copy::CENTRE_RESUME,
                Some(Live::Running) => copy::CONSOLE_GO_TO_GAME,
                Some(Live::Starting) => copy::STARTING,
                None => copy::PLAY,
            };
            (words.to_owned(), String::new())
        }
        Row::WithScript => (copy::PLAY.to_owned(), String::new()),
        Row::Close => (copy::CENTRE_CLOSE_GAME.to_owned(), String::new()),
        Row::Environment => (
            copy::PANEL_ENVIRONMENT.to_owned(),
            format!("{environment} ›"),
        ),
        Row::Runner => (copy::ROW_RUNNER.to_owned(), format!("{runner} ›")),
        Row::Cover => (copy::CHANGE_COVER.to_owned(), String::new()),
        Row::Window => (copy::PANEL_WINDOW.to_owned(), "↗".to_owned()),
        Row::Hide => {
            let words = if found.program.hidden_in.contains(&ListSection::Console) {
                copy::SHOW
            } else {
                copy::HIDE
            };
            (words.to_owned(), String::new())
        }
        Row::Pick(id) => {
            let mark = if mine(id) { "✓" } else { "" };
            (id.0.clone(), mark.to_owned())
        }
        Row::Here => (environment, "✓".to_owned()),
        Row::Loose => {
            let words = match data.panel.level {
                Level::Warning(_) => copy::DOWNGRADE_MAKE_LOOSE,
                _ => copy::MAKE_LOOSE,
            };
            (words.to_owned(), String::new())
        }
        Row::Cancel => (copy::DOWNGRADE_CANCEL.to_owned(), String::new()),
    }
}

fn list_row(sizes: &Sizes, index: usize, label: &str, tail: &str, focused: bool) -> View {
    let (fill, ink, faint) = if focused {
        (Role::TextHi, Role::Canvas, Role::Canvas)
    } else {
        (Role::ControlFill, Role::TextHi, Role::TextLo)
    };
    let spoken = if tail.is_empty() {
        label.to_owned()
    } else {
        format!("{label} {tail}")
    };
    let mut node = view::row(row_key(index))
        .height(sizes.row())
        .radius(sizes.row() * 0.38)
        .fill(fill)
        .padding_xy(sizes.px(ROW_PADDING), 0.0)
        .gap(sizes.px(GAP))
        .interactive()
        .label(spoken);
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::SPACE_BETWEEN;
    node = node.child(
        words("console-panel-label", index as u64, label, sizes.text, ink)
            .elide()
            .min_width(0.0),
    );
    if !tail.is_empty() {
        node = node.child(
            words("console-panel-tail", index as u64, tail, sizes.text, faint)
                .elide()
                .min_width(0.0),
        );
    }
    node
}

/// The rows that fit `room`, the focused one among them.
fn list(sizes: &Sizes, rows: &[(String, String)], focus: usize, room: f32) -> View {
    let step = sizes.row() + sizes.px(GAP);
    let fit = ((room / step).floor() as usize).max(1);
    let first = (focus + 1).saturating_sub(fit);
    let mut column = view::col(Key::named("console-panel-list")).gap(sizes.px(GAP));
    for (index, (label, tail)) in rows.iter().enumerate().skip(first).take(fit) {
        column = column.child(list_row(sizes, index, label, tail, index == focus));
    }
    column
}

fn paragraph(sizes: &Sizes, key: &str, text: &str, role: Role) -> View {
    words(key, 0, text, sizes.text, role).wrap().min_width(0.0)
}

fn grid(
    cx: &ViewCx<'_>,
    sizes: &Sizes,
    data: &PanelData<'_>,
    search: &CoverSearch,
    (width, room): (f32, f32),
) -> View {
    let mut column = view::col(Key::named("console-panel-covers")).gap(sizes.px(GAP));
    let grids = match &search.stage {
        Stage::Choices(grids) if !grids.is_empty() => grids,
        other => {
            let (title, body) = match other {
                Stage::Searching => (copy::COVER_SEARCHING.to_owned(), ""),
                Stage::NoKey => (copy::COVER_NO_KEY_TITLE.to_owned(), copy::COVER_NO_KEY_BODY),
                Stage::Offline => (
                    copy::COVER_OFFLINE_TITLE.to_owned(),
                    copy::COVER_OFFLINE_BODY,
                ),
                Stage::Rejected => (copy::COVER_REJECTED.to_owned(), ""),
                Stage::Choices(_) | Stage::NotFound => (
                    copy::cover_none_title(&search.term),
                    copy::COVER_NOT_FOUND_BODY,
                ),
            };
            column = column.child(paragraph(
                sizes,
                "console-panel-state",
                &title,
                Role::TextHi,
            ));
            if !body.is_empty() {
                column = column.child(paragraph(sizes, "console-panel-body", body, Role::TextLo));
            }
            if *other == Stage::Offline {
                column = column.child(list_row(sizes, 0, copy::PANEL_RETRY, "", true));
            }
            return column;
        }
    };
    let gap = sizes.px(GAP);
    let cell = ((width - (COLUMNS as f32 - 1.0) * gap) / COLUMNS as f32).floor();
    // As tall as a cover, or what one row of them has room for.
    let height = (cell * 1.5).floor().min(room.max(ROW_FLOOR));
    let size = ((height / 1.5).floor().min(cell), height);
    let fit = (((room + gap) / (height + gap)).floor() as usize).max(1);
    let focus = data.panel.focus();
    let first = (focus / COLUMNS + 1).saturating_sub(fit);
    let total = grids.len();
    for row_at in first..total.div_ceil(COLUMNS).min(first + fit) {
        let mut row = view::row(Key::indexed("console-panel-cover-row", row_at as u64)).gap(gap);
        for index in (row_at * COLUMNS)..total.min((row_at + 1) * COLUMNS) {
            let picture = grids.get(index).and_then(|grid| {
                let path = search.thumbs.get(&grid.id)?;
                let id = ProgramId(format!("{}#t{}", search.program.0, grid.id));
                data.covers.show(&id, path, size, cx.scale).map(Art::Cover)
            });
            let radius = sizes.px(24.0);
            let mut tile = view::col(row_key(index))
                .label(copy::cover_thumb_label(index + 1, total, index == focus))
                .radius(radius)
                .interactive()
                .child(ui::cover(
                    Key::indexed("console-panel-cover", index as u64),
                    size,
                    radius,
                    cx.scale,
                    picture,
                ));
            if index == focus {
                tile = tile
                    .stroke(Role::TextHi)
                    .stroke_width(sizes.px(6.0).max(2.0));
            }
            row = row.child(tile);
        }
        column = column.child(row);
    }
    column
}

/// The key of the panel's own "Elegir" or "Volver", apart from the shelf's
/// hints beneath it.
pub fn panel_hint_key(hint: Hint) -> Key {
    Key::indexed("console-panel-hint-button", hint as u64)
}

fn hint(sizes: &Sizes, input: &LastInput, index: u64, action: Action, label: &str) -> View {
    let size = sizes.px(HINT).max(TEXT_FLOOR);
    let pressed = if action == Action::Accept {
        Hint::Accept
    } else {
        Hint::Back
    };
    let height = sizes.px(HINT_HEIGHT).max(size * 2.0);
    let mut node = view::row(panel_hint_key(pressed))
        .gap(sizes.px(HINT_INNER))
        .height(height)
        .radius(height / 2.0)
        .padding_xy(sizes.px(HINT_PADDING), 0.0)
        .interactive()
        .label(label.to_owned());
    node.style.align_items = AlignItems::CENTER;
    node = match glyph::pad_of(input.device()) {
        Some(kind) => node.child(glyph::glyph_view(
            Key::indexed("console-panel-glyph", index),
            glyph::glyph(kind, action),
            sizes.px(GLYPH).max(size),
            Role::TextHi,
            index,
        )),
        None => {
            let key = if action == Action::Accept {
                copy::CENTRE_KEY_ENTER
            } else {
                copy::CENTRE_KEY_ESCAPE
            };
            node.child(words("console-panel-key", index, key, size, Role::TextHi))
        }
    };
    node.child(words(
        "console-panel-hint-text",
        index,
        label,
        size,
        Role::TextLo,
    ))
}

/// The panel over its veil, and what the focused node is called while it
/// shows; `None` when its program left the library.
pub(crate) fn panel_view(cx: &ViewCx<'_>, data: &PanelData<'_>) -> Option<(View, String)> {
    let found = data.library.program(&data.panel.program)?;
    let sizes = Sizes::of(cx);
    let over = data.console.over();
    let rows: Vec<(String, String)> = data
        .panel
        .rows(data.library, data.activity, data.console.runners(), over)
        .iter()
        .map(|row| row_words(data, &found, row))
        .collect();
    let inset = sizes.px(INSET).max(8.0);
    let width = sizes
        .px(WIDTH)
        .max(320.0 * sizes.scale)
        .min(cx.size.0 - 2.0 * inset);
    let height = cx.size.1 - 2.0 * inset;
    let padding = sizes.px(PADDING).max(10.0);
    let inner = width - 2.0 * padding;
    let title_size = sizes.px(TITLE).max(TITLE_FLOOR);
    let sub_size = sizes.px(SUB).max(TEXT_FLOOR);
    let environment = if found.entry.is_loose() {
        copy::HOME_LOOSE.to_owned()
    } else {
        found.entry.name().to_owned()
    };
    let (title, sub) = match &data.panel.level {
        Level::Warning(warning) => (
            copy::downgrade_title(&warning.chosen_wine),
            copy::downgrade_body(&warning.last_wine, &warning.place, warning.others),
        ),
        _ => (
            found.program.name.clone(),
            if found.program.native {
                copy::HOME_NATIVE.to_owned()
            } else {
                format!("{environment} · {}", found.effective().runner.0)
            },
        ),
    };
    let warning = matches!(data.panel.level, Level::Warning(_));
    let mut head = view::col(Key::named("console-panel-head")).gap(sizes.px(HEAD_GAP));
    let title_node = words(
        "console-panel-title",
        0,
        &title,
        if warning { sizes.text } else { title_size },
        Role::TextHi,
    )
    .min_width(0.0);
    let sub_node = words("console-panel-sub", 0, &sub, sub_size, Role::TextLo).min_width(0.0);
    head = head.child(if warning {
        title_node.wrap()
    } else {
        title_node.elide()
    });
    head = head.child(if warning {
        sub_node.wrap()
    } else {
        sub_node.elide()
    });
    // What the head, the hints and the padding leave to the list.
    let around = 2.0 * padding
        + (title_size + sub_size) * 1.4 * sizes.scale * if warning { 3.0 } else { 1.0 }
        + sizes.px(HINT_HEIGHT).max(sub_size * 1.4 * sizes.scale)
        + 2.0 * sizes.px(GAP);
    let room = (height - around).max(sizes.row());
    let body = match &data.panel.level {
        Level::Cover(search) => grid(cx, &sizes, data, search, (inner, room)),
        _ => list(&sizes, &rows, data.panel.focus(), room),
    };
    let mut foot = view::row(Key::named("console-panel-hints")).gap(sizes.px(HINT_GAP));
    foot.style.align_items = AlignItems::CENTER;
    foot = foot
        .child(hint(
            &sizes,
            data.input,
            0,
            Action::Accept,
            copy::CENTRE_HINT_PICK,
        ))
        .child(hint(&sizes, data.input, 1, Action::Back, copy::PANEL_BACK));
    let mut panel = view::col(Key::named("console-panel"))
        .size(width, height)
        .radius(sizes.px(RADIUS))
        .fill(Role::Card)
        .padding(padding)
        .gap(sizes.px(GAP))
        .clip()
        .absolute(cx.size.0 - inset - width, inset);
    panel = panel.child(head).child(body);
    panel = panel.child(view::col(Key::named("console-panel-spacer")).grow());
    panel = panel.child(foot);
    let label = match &data.panel.level {
        Level::Cover(CoverSearch {
            stage: Stage::Choices(grids),
            ..
        }) => copy::cover_thumb_label(data.panel.focus() + 1, grids.len(), true),
        _ => rows.get(data.panel.focus()).map_or_else(
            || title.clone(),
            |(label, tail)| format!("{label} {tail}").trim().to_owned(),
        ),
    };
    let layer = view::col(Key::named("console-panel-layer"))
        .size(cx.size.0, cx.size.1)
        .absolute(0.0, 0.0)
        .child(
            view::shade(
                Key::named("console-panel-veil"),
                ShadeAxis::Down,
                vec![(0.0, Role::Canvas, VEIL), (1.0, Role::Canvas, VEIL)],
                0.0,
            )
            .size(cx.size.0, cx.size.1)
            .absolute(0.0, 0.0),
        )
        .child(panel);
    Some((layer, label))
}
