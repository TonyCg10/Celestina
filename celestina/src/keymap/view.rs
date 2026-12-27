//! The keymap card's look: the geometry of the dot that becomes the card,
//! the regions the surface asks for, the card's content as a
//! [`celestina_ui`] view and the paint of one frame.
//!
//! Everything is in logical px of the keymap surface, whose right and bottom
//! edges are the output's. Colours, radii and type are theme roles; the
//! measures the theme has no token for are the constants here, from the
//! design. The words come from [`crate::copy`].
#![forbid(unsafe_code)]

use std::time::Instant;

use celestina_paint::{
    silhouette_slices, Caster, Color, Painter, Rect, Role, Shadow, TextStyle, Theme, Weight,
};
use celestina_ui::{fit_middle, view, Key, Tree, View, ELLIPSIS};
use taffy::{prelude::length, JustifyContent};

use super::{
    describe::chord_label,
    model::{Menu, ESCAPE_KEY},
    state::Look,
};
use crate::{
    copy,
    island::{
        state::SILHOUETTE_STEP,
        view::{centred, text_style},
    },
};

/// The surface's width.
pub const SURFACE_W: f32 = 504.0;
/// How much shorter than its output the surface is.
pub const SURFACE_TRIM: f32 = 48.0;
/// The tallest the surface gets.
pub const SURFACE_MAX_H: f32 = 720.0;

/// The mark at rest: a capsule, the card's margin from both edges.
const MARK_W: f32 = 44.0;
const MARK_H: f32 = 24.0;
/// The pill inside it, shaped as the bar's active workspace.
const PILL_W: f32 = 18.0;
const PILL_H: f32 = 6.0;
/// The side of the corner square that opens the card: it holds the mark.
const CORNER: f32 = 56.0;
/// The card's width, at least and at most.
const CARD_MIN_W: f32 = 280.0;
const CARD_MAX_W: f32 = 480.0;
/// The accent dot beside the mode's name.
const HEAD_DOT: f32 = 8.0;
/// A row's height, the count's and the footer's.
const ROW_H: f32 = 32.0;
/// The room between the keys' column and the description's padding.
const KEY_RIGHT: f32 = 6.0;
/// A key chip's height, which is also its least width, and its padding.
const CHIP_H: f32 = 22.0;
const CHIP_PAD: f32 = 7.0;
/// The footer's hairline and the room above and below it.
const LINE_H: f32 = 1.0;
const LINE_ROOM: f32 = 6.0;
/// Between the Escape chip and its words.
const FOOT_GAP: f32 = 10.0;
/// The widest a note's text runs before it wraps.
const NOTE_W: f32 = 280.0;
/// The room a description keeps however many keys its row has.
const LABEL_MIN: f32 = 120.0;

/// The card's shadow: how far below it, its CSS blur radius and its black's
/// alpha.
const SHADOW_OFFSET: f32 = 10.0;
const SHADOW_BLUR: f32 = 28.0;
const SHADOW_ALPHA: f32 = 0.40;
/// The mark's shadow, which grows into the card's.
const MARK_SHADOW_OFFSET: f32 = 4.0;
const MARK_SHADOW_BLUR: f32 = 14.0;
const MARK_SHADOW_ALPHA: f32 = 0.28;
/// A card below this opacity leaves the compositor's blur region, as a faint
/// window of the Island does (`island::sheets`): the blur cannot fade, so
/// under nearly clear glass it shows as a sharp blurred box.
const BLUR_MIN_PRESENCE: f32 = 0.35;

/// The compositor regions of one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Regions {
    pub blur: Vec<Rect>,
    pub input: Vec<Rect>,
}

/// The square at the output's corner whose entry opens the card.
#[must_use]
pub fn corner(surface: (f32, f32)) -> Rect {
    Rect {
        x: surface.0 - CORNER,
        y: surface.1 - CORNER,
        w: CORNER,
        h: CORNER,
    }
}

/// The mark at rest.
fn mark_rect(surface: (f32, f32)) -> Rect {
    card_rect(surface, (MARK_W, MARK_H))
}

/// Whether the closed mark, still smaller than its place as it appears, waits
/// for its blur: the compositor's would show around it.
#[must_use]
pub fn blur_waits(open: f32, scale: f32) -> bool {
    open <= 0.0 && scale < 1.0
}

/// The open card of size `card`.
fn card_rect(surface: (f32, f32), card: (f32, f32)) -> Rect {
    let margin = Theme::dark().spacing.md;
    Rect {
        x: surface.0 - margin - card.0,
        y: surface.1 - margin - card.1,
        w: card.0,
        h: card.1,
    }
}

/// The shape and corner radius `open` of the way from the mark to the card.
#[must_use]
pub fn morph(surface: (f32, f32), card: (f32, f32), open: f32, corner: f32) -> (Rect, f32) {
    let open = open.clamp(0.0, 1.0);
    let (from, to) = (mark_rect(surface), card_rect(surface, card));
    let between = |a: f32, b: f32| a + (b - a) * open;
    let rect = Rect {
        x: between(from.x, to.x),
        y: between(from.y, to.y),
        w: between(from.w, to.w),
        h: between(from.h, to.h),
    };
    let radius = between(MARK_H / 2.0, corner);
    (rect, radius.min(rect.w.min(rect.h) / 2.0))
}

/// The regions of a frame showing `look`: the blur under the shape, mark or
/// card, while it is seen well enough (none below [`BLUR_MIN_PRESENCE`]) and,
/// on a `live` surface (one whose mode has not ended), the pointer on the
/// corner square and, once it is opening, on the shape.
#[must_use]
pub fn regions(
    look: Look,
    surface: (f32, f32),
    card: (f32, f32),
    live: bool,
    corner_radius: f32,
) -> Regions {
    let (rect, radius) = morph(surface, card, look.open, corner_radius);
    let shape = silhouette_slices(rect, radius, SILHOUETTE_STEP);
    let blur = if look.presence >= BLUR_MIN_PRESENCE {
        shape.clone()
    } else {
        Vec::new()
    };
    let input = if live {
        let opening = if look.open > 0.0 { shape } else { Vec::new() };
        std::iter::once(corner(surface)).chain(opening).collect()
    } else {
        Vec::new()
    };
    Regions { blur, input }
}

/// The height of the footer: its hairline with the room around it, and its row.
const FOOT_H: f32 = LINE_ROOM + LINE_H + LINE_ROOM + ROW_H;

/// How many rows a card holds on a surface `surface_h` tall, the footer
/// counted; the line that counts the rest takes one of these places.
#[must_use]
pub fn rows_that_fit(surface_h: f32, theme: &Theme) -> usize {
    let fixed = theme.spacing.md + 2.0 * theme.spacing.sm + theme.row_height + FOOT_H;
    // A negative or non-finite room is no room: the cast saturates at 0.
    ((surface_h - fixed) / ROW_H).floor().max(0.0) as usize
}

fn chip_style(theme: &Theme) -> TextStyle {
    text_style(
        theme.type_scale.caption,
        Weight::Semibold,
        true,
        Role::TextHi,
    )
}

/// A key chip: its text and its width.
type Chip = (String, f32);

/// How text is measured: `(text, style, max_width)` to `(width, height)`, the
/// text system's in the product and a fixed advance in the tests.
pub trait Measure: FnMut(&str, &TextStyle, Option<f32>) -> (f32, f32) {}

impl<F: FnMut(&str, &TextStyle, Option<f32>) -> (f32, f32)> Measure for F {}

/// The width of `chips` side by side.
fn chips_width(chips: &[Chip], gap: f32) -> f32 {
    let gaps = chips.len().saturating_sub(1) as f32 * gap;
    chips.iter().map(|chip| chip.1).sum::<f32>() + gaps
}

/// The width of `text`, whole px.
fn wide(measure: &mut impl Measure, text: &str, style: &TextStyle) -> f32 {
    measure(text, style, None).0.ceil()
}

/// `text` cut to `room`, and its width.
fn cut(measure: &mut impl Measure, text: &str, style: &TextStyle, room: f32) -> (String, f32) {
    let fitted = fit_middle(text, room, |candidate| wide(measure, candidate, style));
    let width = wide(measure, &fitted, style);
    (fitted, width)
}

/// The chip of `text`: at least as wide as it is tall.
fn chip(measure: &mut impl Measure, text: String, style: &TextStyle) -> Chip {
    let width = (wide(measure, &text, style) + 2.0 * CHIP_PAD).max(CHIP_H);
    (text, width)
}

/// The chips of `keys` that fit in `room`: all of them, or the first ones and
/// an ellipsis chip for the rest; a first key too wide on its own is cut.
fn fit_keys(
    keys: &[String],
    room: f32,
    gap: f32,
    style: &TextStyle,
    measure: &mut impl Measure,
) -> Vec<Chip> {
    let mut chips = Vec::new();
    for key in keys {
        chips.push(chip(measure, key.clone(), style));
        // The rest cannot fit either, however many they are.
        if chips_width(&chips, gap) > room {
            break;
        }
    }
    if chips.len() == keys.len() && chips_width(&chips, gap) <= room {
        return chips;
    }
    let mark = chip(measure, ELLIPSIS.to_string(), style);
    while !chips.is_empty() {
        chips.push(mark.clone());
        if chips_width(&chips, gap) <= room {
            return chips;
        }
        chips.truncate(chips.len() - 2);
    }
    // Not even the first key fits beside the mark.
    let Some(first) = keys.first() else {
        return chips;
    };
    let marked = keys.len() > 1;
    let beside = if marked { mark.1 + gap } else { 0.0 };
    let (text, _) = cut(measure, first, style, room - beside - 2.0 * CHIP_PAD);
    chips.push(chip(measure, text, style));
    if marked {
        chips.push(mark);
    }
    chips
}

/// A card's content and size.
#[derive(Debug)]
pub struct Card {
    /// The view of the whole surface, the card in its bottom right corner.
    pub view: View,
    /// The card's width and height.
    pub size: (f32, f32),
}

/// The text styles of a card.
struct Styles {
    title: TextStyle,
    enter: TextStyle,
    label: TextStyle,
    quiet: TextStyle,
    chip: TextStyle,
}

impl Styles {
    fn of(theme: &Theme) -> Styles {
        let scale = theme.type_scale;
        Styles {
            title: text_style(scale.row_title, Weight::Semibold, false, Role::TextHi),
            enter: text_style(scale.caption, Weight::Regular, true, Role::TextLo),
            label: text_style(scale.body, Weight::Regular, true, Role::TextHi),
            quiet: text_style(scale.body, Weight::Regular, true, Role::TextLo),
            chip: chip_style(theme),
        }
    }
}

/// The card of `menu` on a surface of `surface`, its text measured by
/// `measure`. It is as wide as its content between the design's bounds; what
/// does not fit the widest card is cut.
#[must_use]
pub fn card(menu: &Menu, theme: &Theme, surface: (f32, f32), mut measure: impl Measure) -> Card {
    let measure = &mut measure;
    let styles = Styles::of(theme);
    let space = theme.spacing;
    let padding = space.sm;
    let inner_min = CARD_MIN_W - 2.0 * padding;
    let inner_max = CARD_MAX_W - 2.0 * padding;

    // The keys' column: as wide as the widest row's chips.
    let key_extra = space.md + KEY_RIGHT;
    let keys_max = inner_max - key_extra - 2.0 * space.md - LABEL_MIN;
    let chips: Vec<Vec<Chip>> = menu
        .rows
        .iter()
        .map(|row| fit_keys(&row.keys, keys_max, space.xs, &styles.chip, measure))
        .collect();
    let key_cell = key_extra
        + chips
            .iter()
            .map(|c| chips_width(c, space.xs))
            .fold(0.0, f32::max);

    // What each part would like, which sizes the card.
    let head_extra = 2.0 * space.md + HEAD_DOT + space.sm;
    let enter = menu
        .enter
        .as_deref()
        .map(|chain| cut(measure, chain, &styles.enter, inner_max / 2.0));
    let enter_room = enter.as_ref().map_or(0.0, |(_, w)| space.xxl + w);
    let more = (menu.more > 0).then(|| copy::keymap_more(menu.more));
    let esc = menu
        .esc
        .then(|| chip(measure, chord_label(ESCAPE_KEY), &styles.chip));
    let note = menu.note.map(|note| {
        let (w, h) = measure(note, &styles.quiet, Some(NOTE_W));
        (note, w.ceil(), h.ceil())
    });
    let mut wanted = head_extra + wide(measure, &menu.title, &styles.title) + enter_room;
    for row in &menu.rows {
        let label = wide(measure, &row.label, &styles.label);
        wanted = wanted.max(key_cell + 2.0 * space.md + label);
    }
    if let Some(more) = &more {
        wanted = wanted.max(2.0 * space.md + wide(measure, more, &styles.quiet));
    }
    if let Some((_, chip_w)) = &esc {
        let words = wide(measure, copy::KEYMAP_EXIT, &styles.quiet);
        wanted = wanted.max(2.0 * space.md + chip_w + FOOT_GAP + words);
    }
    if let Some((_, w, _)) = note {
        wanted = wanted.max(2.0 * space.md + w);
    }
    let inner = wanted.clamp(inner_min, inner_max);

    let (title, _) = cut(
        measure,
        &menu.title,
        &styles.title,
        inner - head_extra - enter_room,
    );
    let chain = enter.map(|(chain, _)| view::text(enter_key(), &chain, styles.enter));
    let mut body = view::col(card_key()).child(head(theme, &title, styles.title, chain));
    let mut height = 2.0 * padding + theme.row_height;
    let label_room = inner - key_cell - 2.0 * space.md;
    for (at, (row, chips)) in menu.rows.iter().zip(&chips).enumerate() {
        let (label, _) = cut(measure, &row.label, &styles.label, label_room);
        body = body.child(row_view(theme, at, chips, key_cell, &label, styles.label));
        height += ROW_H;
    }
    if let Some(more) = more {
        body = body.child(
            centred(view::row(more_key()))
                .height(ROW_H)
                .padding_xy(space.md, 0.0)
                .child(view::text(
                    Key::named("keymap-more-text"),
                    &more,
                    styles.quiet,
                )),
        );
        height += ROW_H;
    }
    if let Some((note, _, text_h)) = note {
        let tall = text_h + 2.0 * space.sm;
        body = body.child(
            view::row(note_key())
                .height(tall)
                .padding_xy(space.md, space.sm)
                .child(view::text(note_text_key(), note, styles.quiet).max_width(NOTE_W)),
        );
        height += tall;
    }
    if let Some(esc) = esc {
        body = body.children(footer(theme, &esc, styles.quiet));
        height += FOOT_H;
    }

    let size = ((inner + 2.0 * padding).ceil(), height.ceil());
    let place = card_rect(surface, size);
    let body = body
        .padding(padding)
        .size(size.0, size.1)
        .absolute(place.x, place.y);
    Card {
        view: view::col(Key::named("keymap"))
            .size(surface.0, surface.1)
            .child(body),
        size,
    }
}

/// The header: the accent dot, the mode's name and, at the right, the chain
/// that enters it.
fn head(theme: &Theme, title: &str, style: TextStyle, chain: Option<View>) -> View {
    centred(view::row(head_key()))
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0)
        .child(
            view::row(head_dot_key())
                .size(HEAD_DOT, HEAD_DOT)
                .radius(HEAD_DOT / 2.0)
                .fill(Role::Accent),
        )
        .child(view::row(Key::named("keymap-head-gap")).width(theme.spacing.sm))
        .child(view::text(title_key(), title, style))
        .child(view::row(Key::named("keymap-head-room")).grow())
        .children(chain)
}

/// The footer: a hairline, then the Escape chip and what it does, both in the
/// quiet ink of `style`.
fn footer(theme: &Theme, esc: &Chip, style: TextStyle) -> [View; 2] {
    let line = view::col(Key::named("keymap-line-room"))
        .height(FOOT_H - ROW_H)
        .padding_xy(theme.spacing.md, LINE_ROOM)
        .child(view::row(line_key()).height(LINE_H).fill(Role::Divider));
    let row = centred(view::row(foot_key()))
        .height(ROW_H)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(FOOT_GAP)
        .child(chip_view(theme, esc_key(), &esc.0, esc.1, style.role))
        .child(view::text(
            Key::named("keymap-exit"),
            copy::KEYMAP_EXIT,
            style,
        ));
    [line, row]
}

/// One row: its chips in the keys' column, then its description.
fn row_view(
    theme: &Theme,
    at: usize,
    chips: &[Chip],
    key_cell: f32,
    label: &str,
    style: TextStyle,
) -> View {
    let space = theme.spacing;
    let mut keys = centred(view::row(keys_key(at)))
        .size(key_cell, ROW_H)
        .gap(space.xs);
    keys.style.padding.left = length(space.md);
    keys.style.padding.right = length(KEY_RIGHT);
    for (n, (text, wide)) in chips.iter().enumerate() {
        keys = keys.child(chip_view(theme, chip_key(at, n), text, *wide, Role::TextHi));
    }
    centred(view::row(row_key(at)))
        .height(ROW_H)
        .child(keys)
        .child(
            centred(view::row(Key::indexed("keymap-what", at as u64)))
                .height(ROW_H)
                .padding_xy(space.md, 0.0)
                .child(view::text(label_key(at), label, style)),
        )
}

/// A key chip of `width`, its text in `ink`.
fn chip_view(theme: &Theme, key: Key, text: &str, width: f32, ink: Role) -> View {
    let mut chip = centred(view::row(key))
        .size(width, CHIP_H)
        .radius(theme.radius_sm)
        .fill(Role::ControlFill);
    chip.style.justify_content = JustifyContent::CENTER;
    let style = TextStyle {
        role: ink,
        ..chip_style(theme)
    };
    chip.child(view::text(Key::named("keymap-chip-text"), text, style))
}

/// Draws one frame of a dot at `look`, `scale` times its size about the
/// mark's centre while it appears: the shadow, the glass with its hairline,
/// the mark's pill, which leaves as it opens, and the card's content, cut to
/// the shape.
pub fn paint(
    painter: &mut Painter,
    surface: (f32, f32),
    card: (f32, f32),
    look: Look,
    scale: f32,
    content: &mut Tree,
    now: Instant,
) {
    if look.presence <= 0.0 {
        return;
    }
    let (shape, radius) = morph(surface, card, look.open, painter.theme().radius_lg);
    let open = look.open.clamp(0.0, 1.0);
    let between = |a: f32, b: f32| a + (b - a) * open;
    let mark = mark_rect(surface);
    painter.push_state();
    painter.scale_about(mark.x + mark.w / 2.0, mark.y + mark.h / 2.0, scale);

    // The shadow falls outside the shape alone, as a box shadow does: what it
    // paints under it is erased before the glass.
    painter.push_state();
    painter.opacity(look.presence);
    let shadow = Shadow {
        offset_y: between(MARK_SHADOW_OFFSET, SHADOW_OFFSET),
        blur: between(MARK_SHADOW_BLUR, SHADOW_BLUR),
        color: Color(0, 0, 0, between(MARK_SHADOW_ALPHA, SHADOW_ALPHA)),
    };
    let caster = Caster {
        rect: shape,
        radius,
        weight: 1.0,
    };
    // The surface and the widest blur's reach around it: the scale about
    // the mark may carry the shape's shadow past the surface's own edges.
    let bounds = grown(Rect::whole(surface), 3.0 * SHADOW_BLUR / 2.0);
    painter.shadow(&shadow, &[caster], bounds);
    painter.pop_state();
    painter.erase_rounded(shape, radius);

    painter.opacity(look.presence);
    painter.haze(shape, radius);
    painter.set_ink(true);
    // Gone by a third of the way, before the content is seen over it.
    let pill = (1.0 - 3.0 * open).max(0.0);
    if pill > 0.0 {
        let accent = painter.theme().color(Role::Accent);
        let rect = Rect {
            x: mark.x + (mark.w - PILL_W) / 2.0,
            y: mark.y + (mark.h - PILL_H) / 2.0,
            w: PILL_W,
            h: PILL_H,
        };
        painter.fill_rounded(rect, PILL_H / 2.0, accent.with_alpha(pill));
    }
    if look.content > 0.0 {
        painter.push_clip(shape, radius);
        painter.opacity(look.content);
        content.paint(painter, now);
        painter.pop_clip();
    }
    painter.pop_state();
}

/// `rect` grown by `by` on every side.
fn grown(rect: Rect, by: f32) -> Rect {
    Rect {
        x: rect.x - by,
        y: rect.y - by,
        w: rect.w + 2.0 * by,
        h: rect.h + 2.0 * by,
    }
}

fn card_key() -> Key {
    Key::named("keymap-card")
}

fn head_key() -> Key {
    Key::named("keymap-head")
}

fn head_dot_key() -> Key {
    Key::named("keymap-head-dot")
}

fn title_key() -> Key {
    Key::named("keymap-title")
}

fn enter_key() -> Key {
    Key::named("keymap-enter")
}

fn row_key(at: usize) -> Key {
    Key::indexed("keymap-row", at as u64)
}

fn keys_key(at: usize) -> Key {
    Key::indexed("keymap-keys", at as u64)
}

fn chip_key(row: usize, chip: usize) -> Key {
    Key::indexed("keymap-chip", ((row as u64) << 32) | chip as u64)
}

fn label_key(at: usize) -> Key {
    Key::indexed("keymap-label", at as u64)
}

fn more_key() -> Key {
    Key::named("keymap-more")
}

fn note_key() -> Key {
    Key::named("keymap-note")
}

fn note_text_key() -> Key {
    Key::named("keymap-note-text")
}

fn line_key() -> Key {
    Key::named("keymap-line")
}

fn foot_key() -> Key {
    Key::named("keymap-foot")
}

fn esc_key() -> Key {
    Key::named("keymap-esc")
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_ui::{Tree, ELLIPSIS};

    use super::*;
    use crate::keymap::model::Row;

    const SURFACE: (f32, f32) = (504.0, 720.0);

    /// 7 px per char, 16 px per line.
    fn fake_measure(s: &str, _: &TextStyle, max: Option<f32>) -> (f32, f32) {
        let natural = 7.0 * s.chars().count() as f32;
        match max.filter(|max| natural > *max) {
            Some(max) => (max, 16.0 * (natural / max).ceil()),
            None => (natural, 16.0),
        }
    }

    fn menu(rows: &[(&[&str], &str)]) -> Menu {
        Menu {
            title: "Zoom".to_owned(),
            enter: Some("Mod+H, Z".to_owned()),
            rows: rows
                .iter()
                .map(|(keys, label)| Row {
                    keys: keys.iter().map(|key| (*key).to_owned()).collect(),
                    label: (*label).to_owned(),
                })
                .collect(),
            more: 0,
            note: None,
            esc: true,
        }
    }

    fn zoom() -> Menu {
        menu(&[
            (&["Wheel up", "=", "Num +"], "Zoom in"),
            (&["0"], "Normal size"),
        ])
    }

    struct Laid {
        tree: Tree,
        size: (f32, f32),
    }

    impl Laid {
        fn rect(&self, key: Key) -> Rect {
            self.tree.rect(self.tree.node_by_key(key).expect("a node"))
        }

        fn has(&self, key: Key) -> bool {
            self.tree.node_by_key(key).is_some()
        }
    }

    fn laid_out(menu: &Menu) -> Laid {
        let theme = Theme::dark();
        let built = card(menu, &theme, SURFACE, fake_measure);
        let mut tree = Tree::new(false, &theme);
        tree.apply(built.view, Instant::now());
        tree.layout_measured(SURFACE, fake_measure);
        Laid {
            tree,
            size: built.size,
        }
    }

    fn look(presence: f32, open: f32) -> Look {
        Look {
            presence,
            open,
            content: open,
        }
    }

    const CARD: (f32, f32) = (320.0, 200.0);

    #[test]
    fn the_shape_goes_from_the_mark_to_the_card() {
        let theme = Theme::dark();
        let margins = |r: Rect| (SURFACE.0 - r.x - r.w, SURFACE.1 - r.y - r.h);
        let (mark, radius) = morph(SURFACE, CARD, 0.0, Theme::dark().radius_lg);
        assert_eq!((mark.w, mark.h, radius), (44.0, 24.0, 12.0));
        assert_eq!(margins(mark), (12.0, 12.0));
        let (full, radius) = morph(SURFACE, CARD, 1.0, Theme::dark().radius_lg);
        assert_eq!((full.w, full.h), CARD);
        assert_eq!(margins(full), (12.0, 12.0));
        assert_eq!(radius, theme.radius_lg);
        let (half, radius) = morph(SURFACE, CARD, 0.5, Theme::dark().radius_lg);
        assert_eq!((half.w, half.h), (182.0, 112.0));
        assert_eq!(radius, 16.0);
        // A value past either end is the end.
        assert_eq!(
            morph(SURFACE, CARD, -1.0, Theme::dark().radius_lg),
            morph(SURFACE, CARD, 0.0, Theme::dark().radius_lg)
        );
        assert_eq!(
            morph(SURFACE, CARD, 2.0, Theme::dark().radius_lg),
            morph(SURFACE, CARD, 1.0, Theme::dark().radius_lg)
        );
    }

    #[test]
    fn at_rest_the_corner_takes_the_pointer_and_the_mark_is_blurred() {
        let rest = regions(look(1.0, 0.0), SURFACE, CARD, true, Theme::dark().radius_lg);
        assert_eq!(
            rest.input,
            [Rect {
                x: 448.0,
                y: 664.0,
                w: 56.0,
                h: 56.0
            }]
        );
        let (mark, radius) = morph(SURFACE, CARD, 0.0, Theme::dark().radius_lg);
        assert_eq!(rest.blur, silhouette_slices(mark, radius, SILHOUETTE_STEP));
        let square = corner(SURFACE);
        assert!(square.contains(mark.x, mark.y), "the whole mark opens");
    }

    #[test]
    fn a_mark_still_growing_waits_for_its_blur() {
        assert!(blur_waits(0.0, 0.7), "smaller than its blur would be");
        assert!(!blur_waits(0.0, 1.0));
        assert!(!blur_waits(0.5, 0.7), "an opening card keeps its glass");
    }

    #[test]
    fn an_open_card_adds_its_shape_to_the_input_and_is_blurred() {
        let theme = Theme::dark();
        let (shape, radius) = morph(SURFACE, CARD, 1.0, Theme::dark().radius_lg);
        let slices = silhouette_slices(shape, radius, SILHOUETTE_STEP);
        assert_eq!(radius, theme.radius_lg);
        let open = regions(look(1.0, 1.0), SURFACE, CARD, true, Theme::dark().radius_lg);
        assert_eq!(open.blur, slices);
        assert_eq!(open.input[0], corner(SURFACE));
        assert_eq!(open.input[1..], slices);
        // On its way the shape is the one drawn.
        let half = regions(look(1.0, 0.5), SURFACE, CARD, true, Theme::dark().radius_lg);
        let (shape, radius) = morph(SURFACE, CARD, 0.5, Theme::dark().radius_lg);
        assert_eq!(half.blur, silhouette_slices(shape, radius, SILHOUETTE_STEP));
    }

    #[test]
    fn a_leaving_card_takes_no_pointer_and_is_blurred_while_seen() {
        let leaving = regions(
            look(0.5, 1.0),
            SURFACE,
            CARD,
            false,
            Theme::dark().radius_lg,
        );
        assert!(leaving.input.is_empty());
        assert!(!leaving.blur.is_empty());
        let gone = regions(
            look(0.0, 1.0),
            SURFACE,
            CARD,
            false,
            Theme::dark().radius_lg,
        );
        assert_eq!(gone, Regions::default());
    }

    #[test]
    fn a_nearly_clear_card_leaves_the_blur_region() {
        // The compositor's blur cannot fade: under faint glass it is a sharp box.
        let faint = regions(
            look(0.34, 1.0),
            SURFACE,
            CARD,
            false,
            Theme::dark().radius_lg,
        );
        assert_eq!(faint, Regions::default());
        let seen = regions(
            look(0.35, 1.0),
            SURFACE,
            CARD,
            false,
            Theme::dark().radius_lg,
        );
        assert!(!seen.blur.is_empty());
        // The pointer's region does not follow the opacity.
        let appearing = regions(look(0.1, 1.0), SURFACE, CARD, true, Theme::dark().radius_lg);
        assert!(appearing.blur.is_empty());
        assert!(appearing.input.len() > 1);
    }

    #[test]
    fn the_card_sits_in_the_corner_as_wide_as_its_content_within_bounds() {
        let narrow = laid_out(&menu(&[(&["A"], "Go")]));
        assert_eq!(narrow.size.0, 280.0);
        let wide = laid_out(&menu(&[(&["A"], &"word ".repeat(12))]));
        // 8 + (12 + 22 + 6) + (12 + 420 + 12) + 8
        assert_eq!(wide.size.0, 480.0);
        let middle = laid_out(&menu(&[(&["A"], &"x".repeat(40))]));
        assert_eq!(middle.size.0, 8.0 + 40.0 + 12.0 + 280.0 + 12.0 + 8.0);
        for laid in [narrow, wide, middle] {
            let rect = laid.rect(card_key());
            assert_eq!((rect.w, rect.h), laid.size);
            assert_eq!(
                (SURFACE.0 - rect.x - rect.w, SURFACE.1 - rect.y - rect.h),
                (12.0, 12.0)
            );
        }
    }

    #[test]
    fn the_parts_have_the_designs_heights_and_the_keys_one_column() {
        let theme = Theme::dark();
        let laid = laid_out(&zoom());
        let card = laid.rect(card_key());
        let head = laid.rect(head_key());
        assert_eq!((head.y - card.y, head.x - card.x), (8.0, 8.0));
        assert_eq!(head.h, theme.row_height);
        for at in 0..2 {
            let row = laid.rect(row_key(at));
            assert_eq!((row.h, row.y), (32.0, head.y + 40.0 + 32.0 * at as f32));
        }
        // 12, the widest row's chips (70 + 4 + 22 + 4 + 49), 6.
        let widest = 70.0 + 4.0 + 22.0 + 4.0 + 49.0;
        for at in 0..2 {
            assert_eq!(laid.rect(keys_key(at)).w, 12.0 + widest + 6.0);
            let label = laid.rect(label_key(at));
            assert_eq!(label.x, laid.rect(keys_key(at)).x + widest + 18.0 + 12.0);
        }
        let first = laid.rect(chip_key(0, 0));
        let second = laid.rect(chip_key(0, 1));
        assert_eq!((first.w, first.h), (7.0 * 8.0 + 14.0, 22.0));
        assert_eq!(second.w, 22.0, "at least as wide as tall");
        assert_eq!(second.x - (first.x + first.w), 4.0);
        assert_eq!(first.x - laid.rect(row_key(0)).x, 12.0);
        let line = laid.rect(line_key());
        assert_eq!(line.h, 1.0);
        assert_eq!(line.y, laid.rect(row_key(1)).y + 32.0 + 6.0);
        assert_eq!(line.x - head.x, 12.0);
        let foot = laid.rect(foot_key());
        assert_eq!((foot.h, foot.y), (32.0, line.y + 1.0 + 6.0));
        assert_eq!(laid.rect(esc_key()).h, 22.0);
        assert_eq!(foot.y + foot.h + 8.0, card.y + card.h);
        assert_eq!(card.h, 8.0 + 40.0 + 64.0 + 45.0 + 8.0);
    }

    #[test]
    fn the_chain_stands_at_the_right_at_least_24_from_the_name() {
        let mut long = zoom();
        long.title = "n".repeat(64);
        for menu in [zoom(), long] {
            let laid = laid_out(&menu);
            let head = laid.rect(head_key());
            let title = laid.rect(title_key());
            let enter = laid.rect(enter_key());
            assert!(enter.x - (title.x + title.w) >= 24.0, "{title:?} {enter:?}");
            assert_eq!(head.x + head.w - (enter.x + enter.w), 12.0);
            let dot = laid.rect(head_dot_key());
            assert_eq!((dot.w, dot.h, dot.x - head.x), (8.0, 8.0, 12.0));
        }
    }

    #[test]
    fn a_map_that_binds_escape_has_no_footer() {
        let mut bound = zoom();
        bound.esc = false;
        let laid = laid_out(&bound);
        assert!(!laid.has(foot_key()) && !laid.has(line_key()));
        assert_eq!(laid.size.1, 8.0 + 40.0 + 64.0 + 8.0);
    }

    #[test]
    fn a_note_and_the_count_of_the_rest_take_their_lines() {
        let mut empty = menu(&[]);
        empty.note = Some(copy::SHORTCUTS_TOO_LARGE);
        let laid = laid_out(&empty);
        let note = laid.rect(note_key());
        assert!(note.w <= laid.size.0 - 16.0);
        assert!(laid.rect(note_text_key()).w <= 280.0);
        assert_eq!(laid.rect(line_key()).y, note.y + note.h + 6.0);
        let mut cut = zoom();
        cut.more = 31;
        let laid = laid_out(&cut);
        let more = laid.rect(more_key());
        assert_eq!((more.h, more.y), (32.0, laid.rect(row_key(1)).y + 32.0));
        // Nothing read yet: the header and the footer.
        let waiting = laid_out(&menu(&[]));
        assert_eq!(waiting.size.1, 8.0 + 40.0 + 45.0 + 8.0);
    }

    #[test]
    fn the_rows_that_fit_keep_the_card_inside_the_surface() {
        let theme = Theme::dark();
        let fit = rows_that_fit(720.0, &theme);
        assert_eq!(fit, 18);
        let rows: Vec<(&[&str], &str)> = (0..fit).map(|_| (&["A"][..], "Go")).collect();
        let laid = laid_out(&menu(&rows));
        assert!(laid.size.1 <= 708.0, "{}", laid.size.1);
        assert!(laid.rect(card_key()).y >= 0.0);
        assert_eq!(rows_that_fit(0.0, &theme), 0);
        assert_eq!(rows_that_fit(f32::NAN, &theme), 0);
    }

    #[test]
    fn nothing_hostile_leaves_the_card() {
        let chord = "Ctrl Alt Shift WheelScrollDown Extra";
        let keys = [chord; 40];
        let long = "z".repeat(64);
        let mut hostile = menu(&[(&keys, &long), (&[&"k".repeat(200)], &long)]);
        hostile.title = "t".repeat(64);
        hostile.enter = Some("Mod+Ctrl+Shift+Alt+H, ".repeat(3));
        let laid = laid_out(&hostile);
        assert_eq!(laid.size.0, 480.0);
        let card = laid.rect(card_key());
        let right = card.x + card.w - 8.0;
        let inside = |key: Key| {
            let rect = laid.rect(key);
            assert!(
                rect.x >= card.x + 8.0 && rect.x + rect.w <= right + 0.5,
                "{rect:?} in {card:?}"
            );
        };
        for at in 0..2 {
            inside(label_key(at));
            inside(keys_key(at));
            assert!(laid.rect(label_key(at)).w >= 60.0, "labels keep room");
            let keys_right = laid.rect(keys_key(at)).x + laid.rect(keys_key(at)).w;
            for chip in 0..40 {
                if laid.has(chip_key(at, chip)) {
                    let rect = laid.rect(chip_key(at, chip));
                    assert!(rect.x + rect.w <= keys_right - 6.0 + 0.5, "{rect:?}");
                }
            }
        }
        inside(title_key());
        inside(enter_key());
        assert!(
            !laid.has(chip_key(0, 39)),
            "chips that do not fit are dropped"
        );
    }

    #[test]
    fn chips_that_do_not_fit_leave_a_mark() {
        let style = chip_style(&Theme::dark());
        let mut measure = fake_measure;
        let keys: Vec<String> = (0..20).map(|n| format!("Key{n}")).collect();
        let fitted = fit_keys(&keys, 302.0, 4.0, &style, &mut measure);
        assert!(fitted.len() < keys.len() && fitted.len() > 1);
        assert_eq!(
            fitted.last().map(|chip| chip.0.clone()),
            Some(ELLIPSIS.to_string())
        );
        assert!(chips_width(&fitted, 4.0) <= 302.0);
        let alone = fit_keys(&["w".repeat(100)], 302.0, 4.0, &style, &mut measure);
        assert_eq!(alone.len(), 1);
        assert!(alone[0].0.contains(ELLIPSIS) && chips_width(&alone, 4.0) <= 302.0);
        let all = fit_keys(&keys[..3], 302.0, 4.0, &style, &mut measure);
        assert_eq!(all.len(), 3);
    }
}
