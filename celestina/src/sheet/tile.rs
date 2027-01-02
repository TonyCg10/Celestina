//! The views of a menu's loose pieces: tiles with an icon over a name, round
//! bubbles that show their name under the pointer, and standing levels.

use celestina_paint::{Role, Theme, Weight};
use celestina_ui::{view, Key, Plate, Tile, View, BUBBLE_NAME, BUBBLE_WRAP};
use taffy::{Dimension, JustifyContent};

use crate::{
    copy,
    island::view::{centred, text_style},
    osd::popup::SLIDER_H,
};

/// A bubble's side.
pub const BUBBLE: f32 = 48.0;
/// The space between two pieces.
pub const GAP: f32 = 8.0;
/// A standing level's size.
pub const LEVEL: (f32, f32) = (68.0, 190.0);
/// The height of a tile with its icon over its name.
pub const TALL_H: f32 = 88.0;
/// The faces of a standing level: its percent and glyph over the empty part,
/// and over the fill.
pub const LIGHT_FACE: &str = "level-light";
pub const DARK_FACE: &str = "level-dark";
/// The ink of what lies over the fill of a level that is not muted.
pub const OVER_FILL: Role = Role::AccentInk;

/// The key of the letter a piece answers to, and of the tile's corner that
/// holds it.
pub const KEY_LETTER: &str = "tile-key";
pub const KEY_CORNER: &str = "tile-corner";

/// The box a tile's key letter stands against the right of.
const KEY_BOX: f32 = 16.0;
/// The glyph of a bubble and of a level.
const GLYPH: f32 = 20.0;
/// The space between a bubble's name and its glyph, and the longest a name
/// gets.
const NAME_GAP: f32 = 8.0;
const NAME_W: f32 = 320.0;
/// A tall tile's glyph, the space under it, and its corner beside the
/// theme's large one.
const TALL_GLYPH: f32 = 22.0;
const TALL_GAP: f32 = 6.0;
const TALL_ROUNDER: f32 = 1.1;
/// The space over a level's percent and under its glyph.
const LEVEL_PAD: f32 = 16.0;
/// How far up from a level's foot the pointer is on its glyph, and the glyph's middle there.
pub(super) const LEVEL_MUTE_REACH: f32 = LEVEL_PAD + GLYPH + 4.0;
pub(super) const LEVEL_GLYPH_AT: f32 = LEVEL_PAD + GLYPH / 2.0;
/// How far under the slider of the level before it a level's own lies: they
/// are wider than a level and would cover each other.
const SLIDER_LANE: f32 = 60.0;

/// The name a bubble of `side` shows to its left under the pointer, in `ink`.
fn name_in(theme: &Theme, text: &str, side: f32, ink: Role) -> View {
    let style = text_style(theme.type_scale.body, Weight::Semibold, false, ink);
    let mut words = view::text(Key::named(BUBBLE_NAME), text, style);
    words.style.flex_shrink = 0.0;
    // Right-aligned against the icon, however long.
    let mut wrap = centred(view::row(Key::named(BUBBLE_WRAP)))
        .size(NAME_W, side)
        .child(words);
    wrap.style.justify_content = JustifyContent::FLEX_END;
    wrap.style.flex_shrink = 0.0;
    wrap.absolute((side - GLYPH) / 2.0 - NAME_GAP - NAME_W, 0.0)
}

/// The name a bubble of `side` shows to its left under the pointer.
pub fn name(theme: &Theme, text: &str, side: f32) -> View {
    name_in(theme, text, side, Role::TextHi)
}

/// A round bubble: its `icon` in `inks.0`, its name in `inks.1`.
pub fn bubble(
    theme: &Theme,
    key: Key,
    icon: &'static str,
    inks: (Role, Role),
    text: &'static str,
) -> View {
    let mut v = centred(view::row(key))
        .size(BUBBLE, BUBBLE)
        .radius(BUBBLE / 2.0)
        .label(text)
        .interactive()
        .focusable()
        .child(view::icon(Key::named("bubble-icon"), icon, GLYPH).tint(inks.0))
        .child(name_in(theme, text, BUBBLE, inks.1))
        .tile(Tile::Bubble);
    v.style.justify_content = JustifyContent::CENTER;
    v.style.flex_shrink = 0.0;
    v
}

/// `piece` with the key `letter` that does what it does: in the top right
/// corner of a tile, over its layout; after a bubble's name, which shows it.
/// The accessible name says it too. No letter leaves the piece as it is.
/// `width` is the tile's: laid out from the right, a node inside a tile that
/// grows takes the card's width for the tile's.
pub fn keyed(theme: &Theme, mut piece: View, letter: &str, width: f32) -> View {
    if letter.is_empty() {
        return piece;
    }
    if let Some(name) = &piece.label {
        piece.label = Some(format!("{} {letter}", name.as_str()).into());
    }
    let style = text_style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let mut text = view::text(Key::named(KEY_LETTER), letter, style);
    text.style.flex_shrink = 0.0;
    if piece.tile == Some(Tile::Bubble) {
        let wrap = Key::named(BUBBLE_WRAP);
        if let Some(wrap) = piece.children.iter_mut().find(|c| c.key == wrap) {
            wrap.style.gap.width = taffy::LengthPercentage::length(theme.spacing.xs);
            wrap.children.push(text);
        }
    } else {
        let pad = theme.spacing.sm;
        let mut corner = view::row(Key::named(KEY_CORNER))
            .width(KEY_BOX)
            .absolute(width - pad - KEY_BOX, pad);
        corner.style.justify_content = JustifyContent::FLEX_END;
        piece.children.push(corner.child(text));
    }
    piece
}

/// The corner of a tall tile.
#[must_use]
pub fn tall_radius(theme: &Theme) -> f32 {
    theme.radius_lg * TALL_ROUNDER
}

/// A tile with its `icon` over its name, whose second word on goes to a
/// second line.
pub fn tall(theme: &Theme, key: Key, icon: &'static str, tint: Role, text: &'static str) -> View {
    let radius = tall_radius(theme);
    let style = text_style(theme.type_scale.body, Weight::Semibold, false, tint);
    let (first, rest) = text
        .split_once(' ')
        .map_or((text, None), |(first, rest)| (first, Some(rest)));
    let lines = [Some(first), rest].into_iter().flatten().enumerate();
    let words = centred(view::col(Key::named("tile-lines")))
        .children(lines.map(|(i, line)| view::text(line_key(i), line, style)));
    let mut v = centred(view::col(key))
        .height(TALL_H)
        .gap(TALL_GAP)
        .radius(radius)
        .label(text)
        .grow()
        .interactive()
        .plate(Plate::Row)
        .focusable()
        .child(view::icon(Key::named("tile-icon"), icon, TALL_GLYPH).tint(tint))
        .child(words)
        .tile(Tile::Plain { radius });
    v.style.justify_content = JustifyContent::CENTER;
    v.style.flex_basis = Dimension::length(0.0);
    v
}

/// Line `i` of a tall tile's name.
#[must_use]
pub fn line_key(i: usize) -> Key {
    Key::indexed("tile-line", i as u64)
}

/// A row of pieces, against the right end when `end`.
pub fn line(key: Key, end: bool) -> View {
    let mut v = view::row(key).gap(GAP);
    if end {
        v.style.justify_content = JustifyContent::FLEX_END;
    }
    v
}

/// What a standing level shows and what takes its input.
pub struct LevelSpec {
    pub key: Key,
    pub name: &'static str,
    /// `None` with no reading: no percent, no fill.
    pub percent: Option<u8>,
    pub muted: bool,
    pub glyph: &'static str,
    /// The slider's key and view: it is laid out but not drawn, and the
    /// pointer over the level is taken along it.
    pub slider: (Key, View),
    /// The mute toggle inside that slider, which the glyph stands for.
    pub mute: Key,
    /// The level's place among the ones beside it.
    pub place: usize,
}

/// A standing level.
pub fn level(theme: &Theme, spec: LevelSpec) -> View {
    let shown = spec.percent.map(|percent| percent.min(100));
    let face = |name: &'static str, ink: Role| {
        let style = text_style(theme.type_scale.body, Weight::Semibold, true, ink);
        // With no reading there is no percent, but the glyph stays below.
        let percent = match shown {
            Some(shown) => view::text(
                Key::named("level-percent"),
                &copy::osd_percent(shown),
                style,
            ),
            None => view::row(Key::named("level-unread")),
        };
        let mut col = centred(view::col(Key::named(name)))
            .size(LEVEL.0, LEVEL.1)
            .absolute(0.0, 0.0)
            .padding_xy(0.0, LEVEL_PAD);
        col.style.justify_content = JustifyContent::SPACE_BETWEEN;
        col.child(percent)
            .child(view::icon(Key::named("level-glyph"), spec.glyph, GLYPH).tint(ink))
    };
    let (light, dark) = (face(LIGHT_FACE, Role::TextHi), face(DARK_FACE, OVER_FILL));
    let (slider_key, slider) = spec.slider;
    let mut v = view::col(spec.key)
        .size(LEVEL.0, LEVEL.1)
        .radius(LEVEL.0 / 2.0)
        .label(spec.name)
        .child(light)
        .child(dark)
        .child(
            view::row(Key::named("level-hidden-slider"))
                .size(LEVEL.1, SLIDER_H)
                .absolute(0.0, spec.place as f32 * SLIDER_LANE)
                .child(slider),
        )
        .tile(Tile::Level {
            percent: shown.unwrap_or(0),
            slider: slider_key,
            mute: spec.mute,
            muted: spec.muted,
        });
    v.style.flex_shrink = 0.0;
    v
}
