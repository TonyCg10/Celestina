//! Console mode's screen at the output's size: top bar, tile row, blurred cover background,
//! focused game's title, buttons, cards and key hints.

use std::{ops::Range, time::Duration};

use celestina_app::{Glide, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, ShadeAxis, View, ViewKind};
use pirita_io::library::{Library, ProgramRef};
use pirita_io::pad::{LastInput, PadKind};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto, Position};

use super::{
    all_hidden, cover_of, live_words,
    nav::{Console, Tab, TopItem, Zone},
    primary_action, shelf, ConsoleAction,
};
use crate::{
    copy,
    covers::Covers,
    panel_view::{panel_view, PanelData},
    ui, when,
};
use pirita_core::{
    activity::{Activity, Live},
    ListSection,
};
use pirita_run::pad::glyph::{self, Action};

/// A tile's side in the row. Token candidate.
const TILE: f32 = 176.0;
/// The focused tile's side. Token candidate.
const TILE_FOCUSED: f32 = 248.0;
/// Tile corner. Token candidate.
const TILE_RADIUS: f32 = 24.0;
/// Gap between tiles. Token candidate.
const TILE_GAP: f32 = 24.0;
/// The focus outline's width and its distance from the tile. Token candidate.
const OUTLINE: f32 = 4.0;
const OUTLINE_OFFSET: f32 = 6.0;
/// The focused game's title size. Token candidate.
const TITLE: f32 = 88.0;
/// The 2560×1440 design values of the pieces' sizes; `ConsoleMetrics::k` scales them.
const ART_SIZE: (f32, f32) = (480.0, 720.0);
/// The top bar's height, the row's offset below the top bar, and the row's block:
/// the focused tile plus the name under it.
const TOP_BAR_HEIGHT: f32 = TAB_HEIGHT + 16.0;
const ROW_OFFSET: f32 = 120.0;
const ROW_BLOCK: f32 = TILE_FOCUSED + 22.0 + 36.0;
/// Space below the row, between the title block and the cards, and from the cards to the hints.
const BODY_GAP: f32 = 48.0;
const SPARE: f32 = 32.0;
const CARDS_ABOVE_HINTS: f32 = 58.0;
/// The hint bar holds the pad glyph, which is taller than the key chip.
const HINTS_HEIGHT: f32 = 52.0;
const GLYPH: f32 = 52.0;
const KEY_CHIP: f32 = 44.0;
/// The title block: title line, gaps, meta line and the buttons.
const BODY_HEIGHT: f32 = TITLE * 1.25 + 18.0 + TEXT_META * 1.4 + 18.0 + BUTTON_HEIGHT;
const BODY_TEXT: f32 = TITLE * 1.25 + TEXT_META * 1.4;
const BODY_WIDTH: f32 = 1200.0;
/// The art shows only with this much text column and this much height.
const COLUMN_MIN: f32 = 900.0;
const ART_MIN_HEIGHT: f32 = 300.0;
/// The type floors, in px.
const TITLE_FLOOR: f32 = 63.0;
const HINT_FLOOR: f32 = 17.0;
/// The smallest scale of the empty shelf's button, which is pressed. Token
/// candidate.
const BUTTON_FLOOR: f32 = 0.45;
const ART_RADIUS: f32 = 28.0;
/// The veil over a frozen game, from the approved preview.
const VEIL: f32 = 0.72;
/// Background blur sigma. Token candidate.
const BG_BLUR: f32 = 60.0;
/// The background layer reaches this far past every edge so the blur has no rim.
const BG_BLEED: f32 = 80.0;
/// The share of the background layer's size its picture is decoded at.
const BG_DECODE: f32 = 0.25;
const CARD: (f32, f32) = (420.0, 200.0);
const CARD_RADIUS: f32 = 32.0;
const HINTS_BOTTOM: f32 = 48.0;
const BUTTON_HEIGHT: f32 = 84.0;
const TAB_HEIGHT: f32 = 56.0;
const MANAGE_HEIGHT: f32 = 64.0;
/// Type sizes. Token candidates.
const TEXT_TAB: f32 = 30.0;
const TEXT_META: f32 = 28.0;
const TEXT_BUTTON: f32 = 32.0;
const TEXT_MANAGE: f32 = 26.0;
const TEXT_CARD_LABEL: f32 = 20.0;
const TEXT_CARD_VALUE: f32 = 44.0;
const TEXT_CARD_SUB: f32 = 24.0;
const TEXT_HINT: f32 = 24.0;
const TEXT_KEY: f32 = 22.0;
/// The most tiles built at once; the row follows the focus.
const ROW_MAX: usize = 24;
/// Tiles kept to the left of the focused one.
const ROW_BEFORE: usize = 4;
/// A fading layer below this opacity is no longer drawn.
const GONE: f32 = 0.003;
/// The pulse of a tile whose game is opening.
const TILE_PULSE: Duration = Duration::from_millis(1400);
const TILE_PULSE_GROW: f32 = 0.04;
/// The line under the buttons: its gap and height, design px.
const EXTRA_LINE: f32 = 18.0 + TEXT_META * 1.4;
/// Between two hints' words, and inside a hint that is a button, design px.
const HINT_APART: f32 = 40.0;
const HINT_PADDING: f32 = 14.0;
/// The starting bar, design px.
const OPENING_BAR: (f32, f32) = (690.0, 8.0);

/// What the console's layout derives from the window size: the scale applied to every
/// design size, the margin, the top bar's offset, and whether the cards and the art show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConsoleMetrics {
    pub k: f32,
    pub margin: f32,
    pub top: f32,
    pub cards: bool,
    pub art: Option<(f32, f32)>,
}

/// Where the pieces that depend on the window's height sit.
struct Frame {
    row_top: f32,
    body_top: f32,
    cards_top: f32,
    hints_top: f32,
    /// Width of the text column: the window inside the margins, less the art.
    column: f32,
}

/// `extra` is what the title block holds below its buttons, in design px.
fn layout(size: (f32, f32), text_scale: f32, extra: f32) -> (ConsoleMetrics, Frame) {
    let (w, h) = size;
    let k = (h / 1440.0).min(w / 2560.0 * 1.25).clamp(0.72, 1.0);
    let margin = (w * 0.0375).clamp(40.0, 96.0).round();
    let top = (h * 0.033).clamp(24.0, 48.0).round();
    let row_top = top + ROW_OFFSET * k;
    let body_top = row_top + (ROW_BLOCK + BODY_GAP) * k;
    let hints_top = h - (HINTS_BOTTOM + HINTS_HEIGHT) * k;
    let art_height = (hints_top - body_top - SPARE * k).min(ART_SIZE.1 * k);
    let art_width = art_height * ART_SIZE.0 / ART_SIZE.1;
    let with_art = w - 2.0 * margin - art_width - SPARE * k;
    let art = (art_height >= ART_MIN_HEIGHT && with_art >= COLUMN_MIN * k)
        .then_some((art_width, art_height));
    let column = if art.is_some() {
        with_art
    } else {
        w - 2.0 * margin
    };
    let cards_top = hints_top - (CARDS_ABOVE_HINTS + CARD.1) * k;
    let cards_width = (3.0 * CARD.0 + 2.0 * 24.0) * k;
    let cards = cards_top >= body_top + (body_height(text_scale) + extra + SPARE) * k
        && cards_width <= column;
    let metrics = ConsoleMetrics {
        k,
        margin,
        top,
        cards,
        art,
    };
    let frame = Frame {
        row_top,
        body_top,
        cards_top,
        hints_top,
        column,
    };
    (metrics, frame)
}

/// The title block's height at the text size `scale`.
fn body_height(scale: f32) -> f32 {
    BODY_HEIGHT + (scale - 1.0).max(0.0) * BODY_TEXT
}

pub fn metrics(size: (f32, f32)) -> ConsoleMetrics {
    layout(size, 1.0, 0.0).0
}

pub fn tile_key(index: usize) -> Key {
    Key::indexed("console-tile", index as u64)
}

pub fn tab_key(tab: Tab) -> Key {
    Key::indexed("console-tab", tab as u64)
}

pub fn manage_key() -> Key {
    Key::named("console-manage")
}

pub fn primary_key() -> Key {
    Key::named("console-primary")
}

pub fn options_key() -> Key {
    Key::named("console-options")
}

pub fn secondary_key() -> Key {
    Key::named("console-secondary")
}

/// The key of the background layer of tile `index`.
pub fn background_key(index: usize) -> Key {
    Key::indexed("console-bg", index as u64)
}

/// The tiles built for a shelf of `len` with the focus on `focus`.
pub fn row_window(focus: usize, len: usize) -> Range<usize> {
    let start = focus.saturating_sub(ROW_BEFORE);
    start..len.min(start + ROW_MAX)
}

fn tab_words(tab: Tab) -> &'static str {
    match tab {
        Tab::Games => copy::CONSOLE_TAB_GAMES,
        Tab::Recent => copy::FILTER_RECENT,
        Tab::Bottles => copy::CONSOLE_TAB_BOTTLES,
        Tab::Hidden => copy::HIDDEN,
    }
}

fn text(key: &str, words: &str, size: f32, weight: Weight, role: Role) -> View {
    ui::text(Key::named(key), words, size, weight, role)
}

fn indexed_text(key: &str, index: u64, words: &str, size: f32, role: Role) -> View {
    ui::text(Key::indexed(key, index), words, size, Weight::Regular, role)
}

/// A ring `OUTLINE` wide whose inner edge is `OUTLINE_OFFSET` outside the node
/// that holds it, whatever its size; that node is positioned relative.
fn outline(key: Key, radius: f32, role: Role, k: f32) -> View {
    let grow = (OUTLINE_OFFSET + OUTLINE) * k;
    let mut ring = view::col(key)
        .radius(radius + grow)
        .stroke(role)
        .stroke_width(OUTLINE * k)
        .absolute(-grow, -grow);
    ring.style.inset.right = LengthPercentageAuto::length(-grow);
    ring.style.inset.bottom = LengthPercentageAuto::length(-grow);
    ring
}

fn ringed_by(mut node: View, ring: View) -> View {
    node.style.position = Position::Relative;
    node.child(ring)
}

/// Every text of `view` at the person's text size.
fn scale_texts(view: &mut View, scale: f32) {
    if let ViewKind::Text { style, .. } = &mut view.kind {
        style.size *= scale;
    }
    for child in &mut view.children {
        scale_texts(child, scale);
    }
}

/// Draws the picture of `program` at `w` × `h`, or the placeholder while it
/// decodes or when it has none.
fn cover_view(
    key: Key,
    program: &ProgramRef<'_>,
    (w, h): (f32, f32),
    radius: f32,
    covers: &Covers,
    cx: &ViewCx<'_>,
) -> View {
    let picture = covers.of(program.program, (w, h), cx.scale);
    ui::cover(key, (w, h), radius, cx.scale, picture)
}

/// A tile's cover-sized background: the cover scaled to cover and blurred,
/// or the placeholder's gradient over the card colour.
fn background_layer(
    index: usize,
    program: &ProgramRef<'_>,
    size: (f32, f32),
    opacity: f32,
    covers: &Covers,
    scale: f32,
) -> View {
    let (w, h) = (size.0 + 2.0 * BG_BLEED, size.1 + 2.0 * BG_BLEED);
    let key = background_key(index);
    // The blur hides detail: decode at a quarter of the layer's size.
    let picture = cover_of(program).and_then(|path| {
        covers.show(
            &program.program.id,
            path,
            (w * BG_DECODE, h * BG_DECODE),
            scale,
        )
    });
    let art = match picture {
        Some(handle) => view::picture(
            Key::indexed("console-bg-picture", index as u64),
            handle.id,
            handle.size,
            0.0,
        )
        .size(w, h),
        None => view::shade(
            Key::indexed("console-bg-art", index as u64),
            ShadeAxis::Diagonal,
            vec![
                (0.0, Role::MediaArtworkStart, 1.0),
                (0.45, Role::MediaArtworkMid, 1.0),
                (1.0, Role::MediaArtworkEnd, 1.0),
            ],
            0.0,
        )
        .size(w, h),
    };
    ui::backdrop(key, BG_BLEED, BG_BLUR, art)
        .fill(Role::Canvas)
        .opacity_now(opacity)
}

/// What darkens the frozen frame under the console.
fn veil(size: (f32, f32)) -> View {
    view::shade(
        veil_key(),
        ShadeAxis::Down,
        vec![(0.0, Role::Canvas, VEIL), (1.0, Role::Canvas, VEIL)],
        0.0,
    )
    .size(size.0, size.1)
    .absolute(0.0, 0.0)
}

pub fn veil_key() -> Key {
    Key::named("console-veil")
}

/// The two gradients over the background: dark to the left, dark at the bottom.
fn shades(size: (f32, f32)) -> Vec<View> {
    vec![
        view::shade(
            Key::named("console-shade-left"),
            ShadeAxis::Right,
            vec![
                (0.0, Role::Canvas, 0.78),
                (0.55, Role::Canvas, 0.35),
                (1.0, Role::Canvas, 0.0),
            ],
            0.0,
        )
        .size(size.0, size.1)
        .absolute(0.0, 0.0),
        view::shade(
            Key::named("console-shade-bottom"),
            ShadeAxis::Down,
            vec![(0.55, Role::Canvas, 0.0), (1.0, Role::Canvas, 0.7)],
            0.0,
        )
        .size(size.0, size.1)
        .absolute(0.0, 0.0),
    ]
}

/// What a focused program's meta line and cards say about its bottle.
struct Home {
    bottle: String,
    runner: String,
}

fn home_of(program: &ProgramRef<'_>) -> Home {
    if program.program.native {
        return Home {
            bottle: copy::HOME_NATIVE.to_owned(),
            runner: String::new(),
        };
    }
    let bottle = if program.entry.is_loose() {
        copy::HOME_LOOSE.to_owned()
    } else {
        program.entry.name().to_owned()
    };
    Home {
        bottle,
        runner: program.effective().runner.0,
    }
}

fn button(key: Key, glyph: &'static str, words: &str, primary: bool, ringed: bool, k: f32) -> View {
    let tag = key_tag(key);
    let (fill, ink) = if primary {
        (Role::TextHi, Role::Canvas)
    } else {
        (Role::ControlFill, Role::TextHi)
    };
    let mut node = view::row(key)
        .height(BUTTON_HEIGHT * k)
        .radius(BUTTON_HEIGHT * k / 2.0)
        .fill(fill)
        .padding_xy(48.0 * k, 0.0)
        .gap(16.0 * k)
        .interactive()
        .label(words.to_owned());
    node.style.align_items = AlignItems::CENTER;
    node = node
        .child(
            view::icon(
                Key::indexed("console-button-icon", tag),
                glyph,
                TEXT_BUTTON * k,
            )
            .tint(ink),
        )
        .child(ui::text(
            Key::indexed("console-button-text", tag),
            words,
            TEXT_BUTTON * k,
            Weight::Regular,
            ink,
        ));
    if ringed {
        let ring = Key::indexed("console-button-ring", tag);
        node = ringed_by(
            node,
            outline(ring, BUTTON_HEIGHT * k / 2.0, Role::FocusRing, k),
        );
    }
    node
}

/// "Ver ocultos", the button of a shelf that hides everything.
pub fn show_hidden_key() -> Key {
    Key::named("console-show-hidden")
}

fn key_tag(key: Key) -> u64 {
    if key == show_hidden_key() {
        return 3;
    }
    if key == primary_key() {
        1
    } else if key == options_key() {
        2
    } else {
        0
    }
}

fn top_bar(cx: &ViewCx<'_>, console: &Console, library: &Library, m: &ConsoleMetrics) -> View {
    let k = m.k;
    let focus = match console.zone() {
        Zone::Top(item) => Some(item),
        Zone::Shelf => None,
    };
    let mut bar = view::row(Key::named("console-top"))
        .size(cx.size.0 - 2.0 * m.margin, TOP_BAR_HEIGHT * k)
        .gap(16.0 * k)
        .absolute(m.margin, m.top);
    bar.style.align_items = AlignItems::CENTER;
    for tab in Tab::offered(library) {
        let words = tab_words(tab);
        let selected = tab == console.tab();
        let mut node = view::row(tab_key(tab))
            .height(TAB_HEIGHT * k)
            .radius(TAB_HEIGHT * k / 2.0)
            .padding_xy(28.0 * k, 0.0)
            .interactive()
            .label(words);
        if selected {
            node = node.fill(Role::ControlFill);
        }
        node.style.align_items = AlignItems::CENTER;
        node = node.child(ui::text(
            Key::indexed("console-tab-text", tab as u64),
            words,
            TEXT_TAB * k,
            Weight::Regular,
            if selected { Role::TextHi } else { Role::TextLo },
        ));
        if focus == Some(TopItem::Tab(tab)) {
            let ring = Key::indexed("console-tab-ring", tab as u64);
            node = ringed_by(
                node,
                outline(ring, TAB_HEIGHT * k / 2.0, Role::FocusRing, k),
            );
        }
        bar = bar.child(node);
    }
    let clock = console.clock();
    let mut right = view::row(Key::named("console-top-right"))
        .gap(20.0 * k)
        .grow();
    right.style.justify_content = JustifyContent::FLEX_END;
    right.style.align_items = AlignItems::CENTER;
    right = right.child(text(
        "console-clock",
        &format!("{:02}:{:02}", clock.hour, clock.minute),
        TEXT_TAB * k,
        Weight::Regular,
        Role::TextHi,
    ));
    if console.over() {
        return bar.child(right);
    }
    let mut manage = view::row(manage_key())
        .height(MANAGE_HEIGHT * k)
        .radius(MANAGE_HEIGHT * k / 2.0)
        .fill(Role::ControlFill)
        .padding_xy(28.0 * k, 0.0)
        .gap(12.0 * k)
        .interactive()
        .label(copy::CONSOLE_MANAGE);
    manage.style.align_items = AlignItems::CENTER;
    manage = manage
        .child(
            view::icon(Key::named("console-manage-icon"), "view-grid", 30.0 * k).tint(Role::TextHi),
        )
        .child(text(
            "console-manage-text",
            copy::CONSOLE_MANAGE,
            TEXT_MANAGE * k,
            Weight::Regular,
            Role::TextHi,
        ));
    if focus == Some(TopItem::Manage) {
        let ring = Key::named("console-manage-ring");
        manage = ringed_by(
            manage,
            outline(ring, MANAGE_HEIGHT * k / 2.0, Role::FocusRing, k),
        );
    }
    bar.child(right.child(manage))
}

fn badge(index: usize, live: Live, k: f32) -> View {
    let glyph = match live {
        Live::Paused => "media-pause",
        Live::Starting | Live::Running => "circle",
    };
    ui::middle(
        view::row(Key::indexed("console-badge", index as u64))
            .height(44.0 * k)
            .radius(22.0 * k)
            .fill(Role::GlassTint)
            .padding_xy(16.0 * k, 0.0)
            .gap(8.0 * k)
            .absolute(12.0 * k, 12.0 * k)
            .child(
                view::icon(
                    Key::indexed("console-badge-icon", index as u64),
                    glyph,
                    22.0 * k,
                )
                .tint(Role::TextHi),
            )
            .child(indexed_text(
                "console-badge-text",
                index as u64,
                live_words(live),
                20.0 * k,
                Role::TextHi,
            )),
    )
}

fn tile(
    cx: &ViewCx<'_>,
    index: usize,
    focused: bool,
    program: &ProgramRef<'_>,
    activity: &Activity,
    covers: &Covers,
    k: f32,
) -> View {
    let key = tile_key(index);
    let side = cx.glide(
        key,
        0,
        k * if focused { TILE_FOCUSED } else { TILE },
        Glide::standard(cx.theme.motion.normal_time()),
    );
    let mut node = view::col(key)
        .size(side, side)
        .radius(TILE_RADIUS * k)
        .interactive()
        .label(program.program.name.clone())
        .child(ui::dimmed(
            cover_view(
                Key::indexed("console-tile-cover", index as u64),
                program,
                (side, side),
                TILE_RADIUS * k,
                covers,
                cx,
            ),
            program.program.hidden_in.contains(&ListSection::Console),
        ));
    if let Some(live) = activity.live_of(&program.program.id) {
        node = node.child(badge(index, live, k));
    }
    let starting = activity.live_of(&program.program.id) == Some(Live::Starting);
    if starting {
        node.style.position = Position::Relative;
        // The ring breathes outwards; the cover keeps its size and picture.
        let breath = 1.0 - (2.0 * cx.phase(TILE_PULSE) - 1.0).abs();
        let grow = TILE_PULSE_GROW * side * breath / 2.0;
        node = node.child(
            view::col(Key::indexed("console-tile-opening", index as u64))
                .size(side + 2.0 * grow, side + 2.0 * grow)
                .radius(TILE_RADIUS * k + grow)
                .stroke(Role::Accent)
                .stroke_width(OUTLINE * k)
                .absolute(-grow, -grow),
        );
    }
    if focused {
        node.style.position = Position::Relative;
        if !starting {
            node = node.child(outline(
                Key::named("console-tile-outline"),
                TILE_RADIUS * k,
                Role::TextHi,
                k,
            ));
        }
        node = node.child(
            indexed_text(
                "console-tile-name",
                index as u64,
                &program.program.name,
                TEXT_META * k,
                Role::TextHi,
            )
            .absolute(0.0, side + 22.0 * k),
        );
    }
    node
}

fn shown_ids(shown: &[ProgramRef<'_>]) -> Vec<pirita_core::ProgramId> {
    shown.iter().map(|p| p.program.id.clone()).collect()
}

fn row(
    cx: &ViewCx<'_>,
    console: &Console,
    shown: &[ProgramRef<'_>],
    activity: &Activity,
    covers: &Covers,
    m: &ConsoleMetrics,
    row_top: f32,
) -> View {
    let at = console.focused(&shown_ids(shown));
    let tiles: Vec<View> = row_window(at, shown.len())
        .map(|i| tile(cx, i, i == at, &shown[i], activity, covers, m.k))
        .collect();
    let mut node = view::row(Key::named("console-row"))
        .gap(TILE_GAP * m.k)
        .height(ROW_BLOCK * m.k)
        .absolute(m.margin, row_top)
        .children(tiles);
    node.style.align_items = AlignItems::FLEX_START;
    node
}

fn card(index: u64, label: &str, value: &str, sub: &str, k: f32) -> View {
    view::col(Key::indexed("console-card", index))
        .size(CARD.0 * k, CARD.1 * k)
        .radius(CARD_RADIUS * k)
        .fill(Role::GlassTint)
        .padding_xy(32.0 * k, 28.0 * k)
        .gap(8.0 * k)
        .child(indexed_text(
            "console-card-label",
            index,
            label,
            TEXT_CARD_LABEL * k,
            Role::TextLo,
        ))
        .child(indexed_text(
            "console-card-value",
            index,
            value,
            TEXT_CARD_VALUE * k,
            Role::TextHi,
        ))
        .child(indexed_text(
            "console-card-sub",
            index,
            sub,
            TEXT_CARD_SUB * k,
            Role::TextLo,
        ))
}

fn key_hint(index: u64, keys: &[&str], words: &str, k: f32) -> View {
    let hint_text = (TEXT_HINT * k).max(HINT_FLOOR);
    let mut node = view::row(Key::indexed("console-hint", index)).gap(10.0 * k);
    node.style.align_items = AlignItems::CENTER;
    for (n, name) in keys.iter().enumerate() {
        let mut chip = view::row(Key::indexed("console-hint-key", index * 4 + n as u64))
            .height(KEY_CHIP * k)
            .radius(12.0 * k)
            .stroke(Role::TextLo)
            .stroke_width(2.0 * k)
            .padding_xy(12.0 * k, 0.0);
        chip.style.min_size.width = taffy::LengthPercentageAuto::length(KEY_CHIP * k);
        chip.style.align_items = AlignItems::CENTER;
        chip.style.justify_content = JustifyContent::CENTER;
        node = node.child(chip.child(indexed_text(
            "console-hint-key-text",
            index * 4 + n as u64,
            name,
            (TEXT_KEY * k).max(HINT_FLOOR),
            Role::TextHi,
        )));
    }
    node.child(indexed_text("console-hint-text", index, words, hint_text, Role::TextLo).elide())
        .min_width(0.0)
}

fn glyph_hint(index: u64, glyph: glyph::Glyph, words: &str, k: f32) -> View {
    let mut node = view::row(Key::indexed("console-hint", index)).gap(10.0 * k);
    node.style.align_items = AlignItems::CENTER;
    node.child(glyph::glyph_view(
        Key::indexed("console-hint-glyph", index),
        glyph,
        GLYPH * k,
        Role::TextHi,
        index,
    ))
    .child(indexed_text(
        "console-hint-text",
        index,
        words,
        (TEXT_HINT * k).max(HINT_FLOOR),
        Role::TextLo,
    ))
}

/// A hint that is also a button, for the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    Accept,
    Options,
    /// Close the panel, leave console mode, go back to the game or cancel.
    Back,
    /// Resume the game paused last.
    Resume,
}

impl Hint {
    pub const ALL: [Hint; 4] = [Hint::Accept, Hint::Options, Hint::Back, Hint::Resume];
}

pub fn hint_key(hint: Hint) -> Key {
    Key::indexed("console-hint-button", hint as u64)
}

/// `node`, a hint's glyph or keys with its words, as the button for `hint`.
fn pressable(mut node: View, hint: Hint, words: &str, k: f32) -> View {
    node.key = hint_key(hint);
    node.height(HINTS_HEIGHT * k)
        .radius(HINTS_HEIGHT * k / 2.0)
        .padding_xy(HINT_PADDING * k, 0.0)
        .interactive()
        .label(words.to_owned())
}

/// The empty row of hints along the bottom.
fn hint_row(cx: &ViewCx<'_>, input: &LastInput, m: &ConsoleMetrics, top: f32) -> View {
    let k = m.k;
    let width = cx.size.0 - 2.0 * m.margin;
    let mut bar = view::row(Key::named("console-hints"))
        .size(width, HINTS_HEIGHT * k)
        .gap((HINT_APART - 2.0 * HINT_PADDING) * k)
        .absolute(m.margin - HINT_PADDING * k, top)
        .opacity_now(glyph::bar_opacity(
            cx,
            Key::named("console-hints-fade"),
            input,
        ));
    bar.style.align_items = AlignItems::CENTER;
    bar
}

/// The hints of a game still opening: there is one thing to do.
fn cancel_hint(cx: &ViewCx<'_>, input: &LastInput, m: &ConsoleMetrics, top: f32) -> View {
    let k = m.k;
    let hint = match glyph::pad_of(input.device()) {
        Some(kind) => glyph_hint(3, glyph::glyph(kind, Action::Back), copy::CANCEL, k),
        None => key_hint(3, &[copy::CENTRE_KEY_ESCAPE], copy::CANCEL, k),
    };
    hint_row(cx, input, m, top).child(pressable(hint, Hint::Back, copy::CANCEL, k))
}

fn hints(
    cx: &ViewCx<'_>,
    input: &LastInput,
    primary_words: &str,
    paused: Option<&str>,
    over: bool,
    m: &ConsoleMetrics,
    top: f32,
) -> View {
    let k = m.k;
    let bar = hint_row(cx, input, m, top);
    match glyph::pad_of(input.device()) {
        Some(kind) => {
            let mut bar = bar
                .child(glyph_hint(
                    0,
                    glyph::glyph(kind, Action::Move),
                    copy::CENTRE_HINT_MOVE,
                    k,
                ))
                .child(pressable(
                    glyph_hint(1, glyph::glyph(kind, Action::Accept), primary_words, k),
                    Hint::Accept,
                    primary_words,
                    k,
                ))
                .child(pressable(
                    glyph_hint(
                        2,
                        glyph::glyph(kind, Action::Menu),
                        copy::CONSOLE_OPTIONS,
                        k,
                    ),
                    Hint::Options,
                    copy::CONSOLE_OPTIONS,
                    k,
                ));
            if !over {
                bar = bar.child(pressable(
                    glyph_hint(3, glyph::glyph(kind, Action::Back), copy::CONSOLE_EXIT, k),
                    Hint::Back,
                    copy::CONSOLE_EXIT,
                    k,
                ));
            }
            let chip = match kind {
                PadKind::Sony => copy::CONSOLE_KEY_PS,
                PadKind::Generic => copy::CONSOLE_KEY_GUIDE,
            };
            match paused {
                _ if over => bar.child(pressable(
                    key_hint(4, &[chip], copy::CENTRE_HINT_RESUME, k),
                    Hint::Back,
                    copy::CENTRE_HINT_RESUME,
                    k,
                )),
                Some(name) => {
                    let words = copy::console_resume(name);
                    let hint = key_hint(4, &[chip], &words, k);
                    bar.child(pressable(hint, Hint::Resume, &words, k))
                }
                None => bar,
            }
        }
        None => {
            let back = if over {
                copy::CENTRE_HINT_RESUME
            } else {
                copy::CONSOLE_EXIT
            };
            bar.child(key_hint(
                0,
                &[copy::CENTRE_KEY_LEFT, copy::CENTRE_KEY_RIGHT],
                copy::CENTRE_HINT_MOVE,
                k,
            ))
            .child(pressable(
                key_hint(1, &[copy::CENTRE_KEY_ENTER], primary_words, k),
                Hint::Accept,
                primary_words,
                k,
            ))
            .child(pressable(
                key_hint(2, &[copy::CONSOLE_KEY_MENU], copy::CONSOLE_OPTIONS, k),
                Hint::Options,
                copy::CONSOLE_OPTIONS,
                k,
            ))
            .child(pressable(
                key_hint(3, &[copy::CENTRE_KEY_ESCAPE], back, k),
                Hint::Back,
                back,
                k,
            ))
        }
    }
}

fn primary_words(action: &ConsoleAction, over: bool) -> &'static str {
    match action {
        ConsoleAction::Resume(_) if over => copy::CENTRE_RESUME,
        ConsoleAction::Resume(_) | ConsoleAction::GoToGame(_) => copy::CONSOLE_GO_TO_GAME,
        ConsoleAction::Wait => copy::STARTING,
        ConsoleAction::PlayWithoutScript(_) => copy::PLAY_WITHOUT_SCRIPT,
        _ => copy::PLAY,
    }
}

fn primary_glyph(action: &ConsoleAction) -> &'static str {
    match action {
        ConsoleAction::GoToGame(_) => "arrow-right",
        _ => "media-play-fill",
    }
}

fn empty(cx: &ViewCx<'_>, k: f32) -> View {
    ui::centred(
        view::col(Key::named("console-empty"))
            .size(cx.size.0, cx.size.1)
            .absolute(0.0, 0.0)
            .child(text(
                "console-empty-title",
                copy::EMPTY_TITLE,
                (TITLE * 0.6 * k).max(TITLE_FLOOR * 0.6),
                Weight::Semibold,
                Role::TextHi,
            )),
    )
}

/// A shelf with nothing on it because everything is hidden: what it says, and
/// the button to the hidden ones.
fn all_hidden_view(cx: &ViewCx<'_>, count: usize, ringed: bool, k: f32) -> View {
    let gap = (24.0 * k).max(8.0);
    let column = view::col(Key::named("console-empty"))
        .size(cx.size.0, cx.size.1)
        .absolute(0.0, 0.0)
        .gap(gap)
        .child(
            view::icon(
                Key::named("console-empty-icon"),
                "eye-off",
                (96.0 * k).max(32.0),
            )
            .tint(Role::TextLo),
        )
        .child(text(
            "console-empty-title",
            copy::ALL_HIDDEN_TITLE,
            (TITLE * 0.6 * k).max(TITLE_FLOOR * 0.6),
            Weight::Semibold,
            Role::TextHi,
        ))
        .child(text(
            "console-empty-lead",
            copy::ALL_HIDDEN_LEAD,
            (TEXT_META * k).max(HINT_FLOOR),
            Weight::Regular,
            Role::TextLo,
        ))
        .child(button(
            show_hidden_key(),
            "eye",
            &copy::show_hidden(count),
            false,
            ringed,
            k.max(BUTTON_FLOOR),
        ));
    ui::centred(column)
}

/// The console's root node, which keeps the keyboard focus.
pub fn root_key() -> Key {
    Key::named("console-root")
}

/// The console at the window's size, its words at the person's text size.
/// `now` is the time as seconds since the Unix epoch.
pub fn view(
    cx: &ViewCx<'_>,
    console: &Console,
    library: &Library,
    activity: &Activity,
    covers: &Covers,
    input: &LastInput,
    now: u64,
) -> View {
    let mut root = shelf_view(cx, console, library, activity, covers, input, now);
    if let Some(panel) = console.panel() {
        let data = PanelData {
            console,
            panel,
            library,
            activity,
            covers,
            input,
        };
        if let Some((layer, label)) = panel_view(cx, &data) {
            // The panel's words name the focused node while it shows.
            root = root.label(label).child(layer);
        }
    }
    scale_texts(&mut root, cx.text_scale);
    root
}

fn shelf_view(
    cx: &ViewCx<'_>,
    console: &Console,
    library: &Library,
    activity: &Activity,
    covers: &Covers,
    input: &LastInput,
    now: u64,
) -> View {
    let size = cx.size;
    let shown = shelf(library, activity, console.tab());
    // A game opening, or one that did not, says so under its buttons.
    let ids = shown_ids(&shown);
    let extra = shown
        .get(console.focused(&ids))
        .map(|focused| &focused.program.id)
        .filter(|id| {
            activity.live_of(id) == Some(Live::Starting) || activity.failure_of(id).is_some()
        })
        .map_or(0.0, |_| EXTRA_LINE);
    let (m, frame) = layout(size, cx.text_scale, extra);
    let k = m.k;
    // The root holds the keyboard focus: the arrows reach the window as list
    // keys, and assistive technology hears the focused program's name.
    let hidden =
        all_hidden(library, activity).filter(|_| shown.is_empty() && console.tab() != Tab::Hidden);
    let label = match shown.get(console.focused(&ids)) {
        Some(focused) => copy::tile_position(
            &focused.program.name,
            console.focused(&ids) + 1,
            shown.len(),
        ),
        None => hidden.map_or_else(
            || copy::CONSOLE_MODE.to_owned(),
            |count| format!("{}. {}", copy::ALL_HIDDEN_TITLE, copy::show_hidden(count)),
        ),
    };
    let mut root = view::col(root_key())
        .size(size.0, size.1)
        .clip()
        .interactive()
        .focusable()
        .label(label);
    // Over a game the root has no fill of its own: the frozen frame shows
    // through the veil.
    root = if console.over() {
        root.child(veil(size))
    } else {
        root.fill(Role::Canvas)
    };
    if shown.is_empty() {
        return root
            .child(match hidden {
                Some(count) => all_hidden_view(cx, count, console.zone() == Zone::Shelf, k),
                None => empty(cx, k),
            })
            .child(top_bar(cx, console, library, &m));
    }
    let at = console.focused(&ids);
    let focused = &shown[at];
    let id = &focused.program.id;
    // The focused layer sits under the one that just left, which fades out on top;
    // under reduced motion that layer is not built at all.
    if !console.over() {
        root = root.child(background_layer(
            at,
            focused,
            size,
            cx.glide(
                background_key(at),
                0,
                1.0,
                Glide::linear(cx.theme.motion.slow_time()),
            ),
            covers,
            cx.scale,
        ));
    }
    if !cx.reduced_motion && !console.over() {
        if let Some(left) = console.previous(&ids) {
            let opacity = cx.glide(
                background_key(left),
                0,
                0.0,
                Glide::linear(cx.theme.motion.slow_time()),
            );
            if opacity > GONE {
                root = root.child(background_layer(
                    left,
                    &shown[left],
                    size,
                    opacity,
                    covers,
                    cx.scale,
                ));
            }
        }
    }
    if !console.over() {
        root = root.children(shades(size));
    }
    if let Some((w, h)) = m.art {
        root = root.child(
            cover_view(
                Key::named("console-art"),
                focused,
                (w, h),
                ART_RADIUS * k,
                covers,
                cx,
            )
            .absolute(size.0 - m.margin - w, frame.body_top),
        );
    }
    root = root.child(top_bar(cx, console, library, &m)).child(row(
        cx,
        console,
        &shown,
        activity,
        covers,
        &m,
        frame.row_top,
    ));

    let home = home_of(focused);
    let live = activity.live_of(id);
    let state_words = live.map(live_words);
    let starting = live == Some(Live::Starting);
    let failure = activity.failure_of(id);
    let primary = primary_action(activity, id);
    let primary_label = primary_words(&primary, console.over());
    let secondary_label = if starting {
        copy::CANCEL
    } else if live.is_some() {
        copy::CENTRE_CLOSE_GAME
    } else {
        copy::CONSOLE_OPTIONS
    };
    let in_shelf = console.zone() == Zone::Shelf;
    let mut actions = view::row(Key::named("console-actions")).gap(20.0 * k);
    actions.style.align_items = AlignItems::CENTER;
    let mut first = button(
        primary_key(),
        primary_glyph(&primary),
        primary_label,
        true,
        in_shelf,
        k,
    );
    if starting {
        if let Some(icon) = first.children.first_mut() {
            *icon = ui::busy_ring(
                Key::named("console-opening-ring"),
                cx,
                TEXT_BUTTON * k,
                4.0 * k,
                Role::Canvas,
            );
        }
    }
    actions = actions.child(first).child(button(
        secondary_key(),
        if live.is_some() { "power" } else { "settings" },
        secondary_label,
        false,
        false,
        k,
    ));
    // A live game's second button closes it: the options need one of their own.
    if live.is_some() && !starting {
        actions = actions.child(button(
            options_key(),
            "settings",
            copy::CONSOLE_OPTIONS,
            false,
            false,
            k,
        ));
    }
    let totals = activity.totals_of(id);
    let played = if totals.total_secs == 0 {
        copy::NEVER_PLAYED.to_owned()
    } else {
        copy::duration_short(totals.total_secs)
    };
    let mut meta = copy::console_meta(state_words, &home.bottle, &home.runner);
    if !m.cards {
        meta = format!("{meta} · {played}");
    }
    let body = view::col(Key::named("console-body"))
        .size(
            BODY_WIDTH.min(frame.column / k) * k,
            (body_height(cx.text_scale) + extra) * k,
        )
        .gap(18.0 * k)
        .absolute(m.margin, frame.body_top)
        .child(text(
            "console-title",
            &focused.program.name,
            (TITLE * k).max(TITLE_FLOOR),
            Weight::Regular,
            Role::TextHi,
        ))
        .child(text(
            "console-meta",
            &meta,
            TEXT_META * k,
            Weight::Regular,
            Role::TextLo,
        ))
        .child(actions);
    let body = match failure {
        _ if starting => body.child(ui::busy_bar(
            Key::named("console-opening-bar"),
            cx,
            OPENING_BAR.0 * k,
            OPENING_BAR.1 * k,
        )),
        Some(failure) => body.child(text(
            "console-not-opened",
            &copy::not_opened(failure),
            TEXT_META * k,
            Weight::Regular,
            Role::Warning,
        )),
        None => body,
    };
    root = root.child(body);
    if m.cards {
        let last = match live {
            Some(_) => copy::days_ago(0),
            None => when(now, totals.last_unix).unwrap_or_else(|| copy::NEVER_PLAYED.to_owned()),
        };
        let cards = view::row(Key::named("console-cards"))
            .gap(24.0 * k)
            .absolute(m.margin, frame.cards_top)
            .child(card(
                0,
                copy::CONSOLE_CARD_PLAYED,
                &played,
                copy::CONSOLE_CARD_PLAYED_NOTE,
                k,
            ))
            .child(card(1, copy::CONSOLE_CARD_LAST, &last, "", k))
            .child(card(
                2,
                copy::CONSOLE_CARD_BOTTLE,
                &home.bottle,
                &home.runner,
                k,
            ));
        root = root.child(cards);
    }
    let paused = activity
        .paused_last()
        .and_then(|id| shown.iter().find(|p| p.program.id == *id))
        .map(|p| p.program.name.as_str());
    root.child(if starting {
        cancel_hint(cx, input, &m, frame.hints_top)
    } else {
        hints(
            cx,
            input,
            primary_label,
            paused,
            console.over(),
            &m,
            frame.hints_top,
        )
    })
}
