//! The Media page (CEL-2-D) as the Now Bar card (the Now Bar design,
//! "Menu"): the shown player's cover filling a card under a veil, with the
//! player's name, the title, the artist, the previous / play-pause / next
//! buttons and the waves as a read-only progress bar; with more than one
//! player, one row per player that pins it under the card. The Island's page
//! shows the card at its content width; the bar's window is the card itself
//! ([`sheet`]). While the media duty is off the page says so and nothing
//! else; with no player it says nothing plays. The page only describes: the
//! Island turns a press on a keyed node into an [`IslandAction::Media`] with
//! [`action_for`].

use celestina_paint::{PixmapId, Role, Theme, Weight};
use celestina_ui::{view, Key, Plate, ShadeAxis, View, WaveShape};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto, Position};
use unicode_segmentation::UnicodeSegmentation;

use super::{note_list, PageCx, PageView};
use crate::{
    copy,
    island::{
        state::PAGE_SIZE,
        view::{centred, chrome_height, text_style, PAGE_SHEET_W},
        IslandAction,
    },
    media::{cover::BACKDROP_SIZE, MediaCommand, PlayerView},
    notifications::banners::line,
};

/// The most player rows the page draws.
pub const MAX_PLAYER_ROWS: usize = 6;
/// The longest line of text the page shows, in grapheme clusters, the
/// ellipsis included.
pub const MAX_LINE_GRAPHEMES: usize = 48;
/// The longest title a marquee is given, in grapheme clusters, the ellipsis
/// included.
pub const MARQUEE_GRAPHEMES: usize = 96;
/// The glyph of a player row, logical px.
const ROW_GLYPH: f32 = 14.0;

/// The card's height, logical px.
pub const CARD_H: f32 = 272.0;
/// The width of the card's window, logical px: the widest page sheet's.
pub const SHEET_W: f32 = PAGE_SHEET_W;

// The card's parts, logical px from its top left corner.

/// The veil over the cover: offsets down the card and the share of the media
/// scrim's alpha there (black at 0.45, 0.10, 0.15, 0.72 and 0.80).
const VEIL: [(f32, f32); 5] = [
    (0.0, 0.5625),
    (0.24, 0.125),
    (0.36, 0.1875),
    (0.54, 0.9),
    (1.0, 1.0),
];
/// Where the middle colour of the placeholder lies.
const ARTWORK_MID: f32 = 0.55;
/// The note of a card without a cover: its side, top and alpha.
const NOTE: f32 = 48.0;
const NOTE_Y: f32 = 90.0 - NOTE / 2.0;
const NOTE_ALPHA: f32 = 0.8;
/// How far the player's chip and the overflow button sit from the card's
/// corners, and their height.
const CORNER: f32 = 12.0;
const CHIP_H: f32 = 28.0;
const CHIP_PADDING: f32 = 10.0;
const CHIP_ICON: f32 = 16.0;
/// The overflow button's width: fixed, so the chip knows its room.
const MORE_W: f32 = 52.0;
/// The side inset of the title, the artist and the progress.
const SIDE: f32 = 20.0;
const TITLE_Y: f32 = 152.0;
const ARTIST_Y: f32 = 173.0;
const TRANSPORT_Y: f32 = 192.0;
const TRANSPORT_GAP: f32 = 20.0;
/// The side buttons, the play-pause button and their glyphs.
const SKIP: f32 = 36.0;
const PLAY: f32 = 44.0;
const GLYPH: f32 = 22.0;
/// The progress row: its height and its distance from the card's bottom.
const PROGRESS_H: f32 = 24.0;
const PROGRESS_BOTTOM: f32 = 8.0;

/// What the shell knows of the players, as the bar and the page read it:
/// the one typed, read-only slice of the shell's state they share.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaState {
    /// The players on the bus, sorted by bus name.
    pub players: Vec<PlayerView>,
    /// The bus name of the shown player.
    pub active: Option<String>,
    /// The uploaded square cover of the shown player, if it has one.
    pub cover: Option<PixmapId>,
    /// The same art as the picture that fills the media card.
    pub backdrop: Option<PixmapId>,
    /// Whether the media duty is on.
    pub duty_on: bool,
    /// Whether the session bus cannot be followed right now: the players
    /// above are the last known ones and are not shown as live.
    pub unavailable: bool,
}

/// The state of a shell whose media duty is off, for a context that has no
/// players to show.
pub static NO_MEDIA: MediaState = MediaState {
    players: Vec::new(),
    active: None,
    cover: None,
    backdrop: None,
    duty_on: false,
    unavailable: false,
};

impl MediaState {
    /// The shown player, if the duty is on, the bus can be followed and one
    /// is on it.
    #[must_use]
    pub fn shown(&self) -> Option<&PlayerView> {
        if !self.duty_on || self.unavailable {
            return None;
        }
        let active = self.active.as_deref()?;
        self.players.iter().find(|p| p.bus_name == active)
    }
}

/// `text` whole up to `max` grapheme clusters, else its first `max - 1` and
/// an ellipsis, so the result never has more than `max`.
#[must_use]
pub fn ellipsise(text: &str, max: usize) -> String {
    let kept: Vec<&str> = text.graphemes(true).take(max + 1).collect();
    if kept.len() <= max {
        return text.to_owned();
    }
    let mut cut = kept[..max.saturating_sub(1)].concat();
    cut.push('\u{2026}');
    cut
}

/// A player's text as one line: every line break and control character a
/// space, at most `max` grapheme clusters ([`ellipsise`]).
#[must_use]
pub fn flat_line(text: &str, max: usize) -> String {
    let flat = text.replace(
        |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'),
        " ",
    );
    ellipsise(&flat, max)
}

/// A position or length as `m:ss` (`h:mm:ss` from an hour), or nothing
/// when it is unknown.
#[must_use]
pub fn clock(ms: i64) -> String {
    if ms < 0 {
        return String::new();
    }
    let secs = ms / 1000;
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// The share of the track played, 0..=1.
fn fraction(p: &PlayerView) -> f32 {
    if p.length_ms <= 0 || p.position_ms < 0 {
        return 0.0;
    }
    (p.position_ms as f64 / p.length_ms as f64).clamp(0.0, 1.0) as f32
}

/// The Media page.
#[derive(Clone, Copy, Debug)]
pub struct Media;

/// The key of the previous-track button.
#[must_use]
pub fn prev_key() -> Key {
    Key::named("media-prev")
}

/// The key of the play-pause button.
#[must_use]
pub fn play_key() -> Key {
    Key::named("media-play")
}

/// The key of the next-track button.
#[must_use]
pub fn next_key() -> Key {
    Key::named("media-next")
}

/// The key of the row of the player `bus_name`: stable per player (FNV-1a
/// of the bus name, which the worker bounds), not per position, so focus
/// and hover stay on the same player when another appears or leaves.
#[must_use]
pub fn player_key(bus_name: &str) -> Key {
    Key::indexed("media-player", player_tag(bus_name))
}

/// The number that tells a player's nodes apart from the others'.
fn player_tag(bus_name: &str) -> u64 {
    bus_name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The accessible name of the page's node `key`: a transport button, with
/// the play button naming what it does now.
#[must_use]
pub fn button_name(state: &MediaState, key: Key) -> Option<&'static str> {
    let shown = state.shown()?;
    if key == prev_key() {
        Some(copy::MEDIA_PREVIOUS)
    } else if key == next_key() {
        Some(copy::MEDIA_NEXT)
    } else if key == play_key() {
        Some(if shown.playing {
            copy::MEDIA_PAUSE
        } else {
            copy::MEDIA_PLAY
        })
    } else {
        None
    }
}

/// The height of `rows` player rows and the gaps between them.
fn list_height(theme: &Theme, rows: usize) -> f32 {
    rows as f32 * theme.row_height + rows.saturating_sub(1) as f32 * theme.spacing.xs
}

/// How many player rows the page draws on a surface of `max_size`: none
/// with a single player, else as many as fit, so no row is built that
/// could be focused unseen.
fn rows_fit(state: &MediaState, theme: &Theme, max_size: (f32, f32)) -> usize {
    if state.players.len() < 2 {
        return 0;
    }
    let room = max_size.1 - chrome_height(theme) - CARD_H - theme.spacing.sm;
    let each = theme.row_height + theme.spacing.xs;
    let fit = ((room + theme.spacing.xs) / each).floor().max(0.0) as usize;
    fit.min(MAX_PLAYER_ROWS).min(state.players.len())
}

impl PageView for Media {
    fn icon(&self) -> &'static str {
        "music"
    }

    fn title(&self) -> &str {
        copy::PAGE_MEDIA
    }

    fn view(&self, cx: &PageCx<'_>) -> View {
        let theme = cx.theme;
        let state = cx.media;
        let root = view::col(Key::named("media")).gap(theme.spacing.sm);
        if !state.duty_on {
            return root.child(note_list(
                theme,
                Key::named("media-rows"),
                copy::MEDIA_DUTY_OFF,
            ));
        }
        if state.unavailable {
            // The last players are stale: no buttons that would command one.
            return root.child(note_list(
                theme,
                Key::named("media-rows"),
                copy::MEDIA_UNAVAILABLE,
            ));
        }
        let Some(shown) = state.shown() else {
            return root.child(note_list(
                theme,
                Key::named("media-rows"),
                copy::MEDIA_NOTHING_PLAYING,
            ));
        };
        let rows = rows_fit(state, theme, cx.max_size);
        let width = cx.content_width();
        root.child(card(theme, shown, state, width, theme.radius_md))
            .children((rows > 0).then(|| chooser(theme, state, rows)))
    }

    /// The default size, taller when the player rows need it.
    fn wants(&self, cx: &PageCx<'_>) -> (f32, f32) {
        let theme = cx.theme;
        if cx.media.shown().is_none() {
            return PAGE_SIZE;
        }
        let rows = rows_fit(cx.media, theme, cx.max_size);
        let list = if rows == 0 {
            0.0
        } else {
            theme.spacing.sm + list_height(theme, rows)
        };
        let needed = chrome_height(theme) + CARD_H + list;
        (PAGE_SIZE.0, PAGE_SIZE.1.max(needed).min(cx.max_size.1))
    }
}

/// What a click or Enter on the node `key` asks of the shell, if it is a
/// button or row the page draws for `state` on a surface of `max_size`.
#[must_use]
pub fn action_for(
    state: &MediaState,
    theme: &Theme,
    max_size: (f32, f32),
    key: Key,
) -> Option<IslandAction> {
    state.shown()?;
    if key == prev_key() {
        return Some(IslandAction::Media(MediaCommand::Previous));
    }
    if key == play_key() {
        return Some(IslandAction::Media(MediaCommand::PlayPause));
    }
    if key == next_key() {
        return Some(IslandAction::Media(MediaCommand::Next));
    }
    let rows = rows_fit(state, theme, max_size);
    let player = state
        .players
        .iter()
        .take(rows)
        .find(|p| key == player_key(&p.bus_name))?;
    // Pressing the pinned player's row lets go of the pin.
    let pin = (!player.pinned).then(|| player.bus_name.clone());
    Some(IslandAction::Media(MediaCommand::Pin(pin)))
}

/// The window of a page opened from the bar while a player is shown: the
/// card from its top edge, no subtitle row, the overflow button `more` over
/// its top right corner and, with two or more players, their rows under it.
/// The size is the window's. `None` without a shown player.
#[must_use]
pub fn sheet(theme: &Theme, cx: &PageCx<'_>, mut more: View) -> Option<(View, (f32, f32))> {
    let state = cx.media;
    let shown = state.shown()?;
    let rows = rows_fit(state, theme, cx.max_size);
    let side = theme.spacing.lg;
    let list = (rows > 0).then(|| {
        chooser(theme, state, rows)
            .absolute(side, CARD_H + theme.spacing.sm)
            .width(SHEET_W - 2.0 * side)
    });
    let height = if rows == 0 {
        CARD_H
    } else {
        CARD_H + theme.spacing.sm + list_height(theme, rows) + side
    };
    more = more.size(MORE_W, CHIP_H);
    more.style.position = Position::Absolute;
    more.style.inset.right = LengthPercentageAuto::length(CORNER);
    more.style.inset.top = LengthPercentageAuto::length(CORNER);
    more.style.justify_content = JustifyContent::CENTER;
    // The card clips nothing: the window's own rounded corners cut it.
    let root = positioned(view::col(Key::named("page-sheet")))
        .size(SHEET_W, height)
        .child(card(theme, shown, state, SHEET_W, 0.0).absolute(0.0, 0.0))
        .children(list)
        .child(more);
    Some((root, (SHEET_W, height)))
}

/// The card of `shown`, `width` by [`CARD_H`], its cover's corners rounded
/// by `radius`.
fn card(theme: &Theme, shown: &PlayerView, state: &MediaState, width: f32, radius: f32) -> View {
    let inner = (width - 2.0 * SIDE).max(0.0);
    let artist = (!shown.artist.is_empty()).then(|| artist(theme, &shown.artist, inner));
    positioned(view::col(Key::named("media-card")))
        .size(width, CARD_H)
        .children(cover(state.backdrop, width, radius))
        .child(veil(width, radius))
        .child(chip(theme, &shown.identity, width))
        .child(title(theme, shown, inner))
        .children(artist)
        .child(transport(shown.playing, width))
        .child(progress(theme, shown, inner))
}

/// `v` as what its absolutely placed children are placed from.
fn positioned(mut v: View) -> View {
    v.style.position = Position::Relative;
    v
}

/// The cover filling the card or, without one, the gradient with a note. The
/// two take each other's place at once.
fn cover(backdrop: Option<PixmapId>, width: f32, radius: f32) -> Vec<View> {
    if let Some(id) = backdrop {
        let picture = view::picture(Key::named("media-backdrop"), id, BACKDROP_SIZE, radius)
            .size(width, CARD_H)
            .absolute(0.0, 0.0)
            .at_once();
        return vec![picture];
    }
    let stops = vec![
        (0.0, Role::MediaArtworkStart, 1.0),
        (ARTWORK_MID, Role::MediaArtworkMid, 1.0),
        (1.0, Role::MediaArtworkEnd, 1.0),
    ];
    let placeholder = view::shade(
        Key::named("media-placeholder"),
        ShadeAxis::Diagonal,
        stops,
        radius,
    )
    .size(width, CARD_H)
    .absolute(0.0, 0.0)
    .at_once();
    let note = view::icon(Key::named("media-cover-icon"), "music", NOTE)
        .tint(Role::TextHi)
        .opacity(NOTE_ALPHA)
        .absolute((width - NOTE) / 2.0, NOTE_Y)
        .at_once();
    vec![placeholder, note]
}

/// The dark veil that keeps the card's texts readable over any cover.
fn veil(width: f32, radius: f32) -> View {
    let stops = VEIL
        .iter()
        .map(|&(offset, share)| (offset, Role::MediaScrim, share))
        .collect();
    view::shade(Key::named("media-veil"), ShadeAxis::Down, stops, radius)
        .size(width, CARD_H)
        .absolute(0.0, 0.0)
}

/// The note and the player's name on their dark fill, never reaching the
/// overflow button's place.
fn chip(theme: &Theme, identity: &str, width: f32) -> View {
    let most = (width - 2.0 * CORNER - MORE_W - theme.spacing.sm).max(0.0);
    let room = (most - 2.0 * CHIP_PADDING - CHIP_ICON - theme.spacing.sm).max(0.0);
    let name = one_line(
        "media-chip-name",
        identity,
        room,
        theme.type_scale.body,
        Weight::Semibold,
        Role::TextHi,
    );
    let mut icon = view::icon(Key::named("media-chip-icon"), "music", CHIP_ICON).tint(Role::TextHi);
    icon.style.flex_shrink = 0.0;
    let mut chip = centred(view::row(Key::named("media-chip")))
        .absolute(CORNER, CORNER)
        .height(CHIP_H)
        .padding_xy(CHIP_PADDING, 0.0)
        .gap(theme.spacing.sm)
        .radius(theme.radius_button)
        .fill(Role::Scrim)
        .clip()
        .child(icon)
        .child(name);
    chip.style.max_size.width = LengthPercentageAuto::length(most);
    chip
}

/// The title, running while the player plays when it does not fit.
fn title(theme: &Theme, p: &PlayerView, width: f32) -> View {
    let text = if p.title.is_empty() {
        copy::MEDIA_UNTITLED
    } else {
        &p.title
    };
    let size = theme.type_scale.row_title;
    view::marquee(
        Key::named("media-title"),
        &flat_line(text, MARQUEE_GRAPHEMES),
        text_style(size, Weight::Semibold, false, Role::TextHi),
        p.playing,
    )
    .size(width, line(size))
    .absolute(SIDE, TITLE_Y)
}

/// The artist's line under the title.
fn artist(theme: &Theme, name: &str, width: f32) -> View {
    one_line(
        "media-artist",
        name,
        width,
        theme.type_scale.body,
        Weight::Regular,
        Role::MediaProgress,
    )
    .width(width)
    .absolute(SIDE, ARTIST_Y)
}

/// A player's `text` on one clipped line of at most `width`.
fn one_line(name: &str, text: &str, width: f32, size: f32, weight: Weight, role: Role) -> View {
    let mut line = view::col(Key::named(name)).height(line(size)).clip().child(
        view::text(
            Key::indexed(name, 1),
            &flat_line(text, MAX_LINE_GRAPHEMES),
            text_style(size, weight, false, role),
        )
        .max_width(width),
    );
    // It gives way to its parent rather than push past it.
    line.style.min_size.width = LengthPercentageAuto::length(0.0);
    line.style.max_size.width = LengthPercentageAuto::length(width);
    line
}

/// The read-only progress, `width` wide: elapsed, the waves up to the
/// position and the length. An unknown time is empty and an unknown share
/// zero. Nothing here clips: the waves' mark may overflow their end.
fn progress(theme: &Theme, p: &PlayerView, width: f32) -> View {
    let clock_text = |name: &str, text: String| {
        view::text(
            Key::named(name),
            &text,
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::MediaProgress,
            ),
        )
    };
    let waves = view::waves(
        Key::named("media-progress-waves"),
        p.playing,
        WaveShape::Progress {
            fraction: fraction(p),
        },
    )
    .height(PROGRESS_H)
    .grow();
    let mut row = view::row(Key::named("media-progress"))
        .absolute(SIDE, CARD_H - PROGRESS_BOTTOM - PROGRESS_H)
        .size(width, PROGRESS_H)
        .gap(theme.spacing.sm)
        .child(clock_text("media-elapsed", clock(p.position_ms)))
        .child(waves)
        .child(clock_text("media-length", clock(p.length_ms)));
    row.style.align_items = AlignItems::FLEX_END;
    row
}

/// The three transport buttons, centred.
fn transport(playing: bool, width: f32) -> View {
    let play_glyph = if playing {
        "media-pause-fill"
    } else {
        "media-play-fill"
    };
    let mut row = centred(view::row(Key::named("media-transport")))
        .absolute(0.0, TRANSPORT_Y)
        .size(width, PLAY)
        .gap(TRANSPORT_GAP);
    row.style.justify_content = JustifyContent::CENTER;
    row.child(button(prev_key(), "media-skip-back-fill", SKIP))
        .child(button(play_key(), play_glyph, PLAY).fill(Role::ControlHover))
        .child(button(next_key(), "media-skip-forward-fill", SKIP))
}

/// One round icon button: a control, focusable, Enter and Space act. Its name
/// is the accessible name ([`button_name`]), never a label (no tooltips).
fn button(key: Key, icon: &'static str, side: f32) -> View {
    let mut b = centred(view::row(key))
        .size(side, side)
        .radius(side / 2.0)
        .interactive()
        .focusable();
    b.style.justify_content = JustifyContent::CENTER;
    b.child(view::icon(Key::indexed("media-glyph", key_tag(key)), icon, GLYPH).tint(Role::TextHi))
}

/// A small number telling the three buttons' glyph keys apart.
fn key_tag(key: Key) -> u64 {
    [prev_key(), play_key(), next_key()]
        .iter()
        .position(|k| *k == key)
        .map_or(0, |i| i as u64)
}

/// One row per player, the shown one lifted, each pinning its player.
fn chooser(theme: &Theme, state: &MediaState, rows: usize) -> View {
    let active = state.active.as_deref();
    view::col(Key::named("media-players"))
        .gap(theme.spacing.xs)
        .children(state.players.iter().take(rows).map(|p| {
            let mut row = centred(view::row(player_key(&p.bus_name)))
                .height(theme.row_height)
                .padding_xy(theme.spacing.md, 0.0)
                .gap(theme.spacing.md)
                .radius(theme.radius_md)
                .interactive()
                .plate(Plate::Row)
                .focusable();
            if active == Some(p.bus_name.as_str()) {
                row = row.fill(Role::ControlFill);
            }
            // A row only pins its player (it never plays or pauses), so its
            // glyph says what the player is doing; the transport button
            // of the card shows the action a press would take, which is the
            // opposite glyph. Two vocabularies, one per meaning.
            let glyph = if p.playing {
                "media-play"
            } else {
                "media-pause"
            };
            row.child(
                view::text(
                    Key::indexed("media-player-name", player_tag(&p.bus_name)),
                    &flat_line(&p.identity, 24),
                    text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi),
                )
                .grow(),
            )
            .child(
                view::icon(
                    Key::indexed("media-player-state", player_tag(&p.bus_name)),
                    glyph,
                    ROW_GLYPH,
                )
                .tint(Role::TextLo),
            )
        }))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_paint::{IconKey, Rect, TextStyle};
    use celestina_ui::{ShadeAxis, Tree, ViewKind, WaveShape};

    use super::*;
    use crate::{
        island::{
            pages::NameOwner,
            view::{button_filled, sheet_more_key},
        },
        media::cover::BACKDROP_SIZE,
    };

    fn player(n: usize, playing: bool) -> PlayerView {
        PlayerView {
            bus_name: bus(n),
            identity: format!("player {n}"),
            playing,
            title: format!("Title {n}"),
            artist: "Artist".to_owned(),
            album: "Album".to_owned(),
            art_url: String::new(),
            length_ms: 200_000,
            position_ms: 50_000,
            pinned: false,
        }
    }

    fn bus(n: usize) -> String {
        format!("org.mpris.MediaPlayer2.p{n}")
    }

    fn state(n: usize) -> MediaState {
        let players: Vec<PlayerView> = (0..n).map(|i| player(i, i == 0)).collect();
        MediaState {
            active: players.first().map(|p| p.bus_name.clone()),
            players,
            cover: None,
            backdrop: None,
            duty_on: true,
            unavailable: false,
        }
    }

    fn with_cx<R>(media: &MediaState, max: (f32, f32), f: impl FnOnce(&PageCx<'_>) -> R) -> R {
        let owners = NameOwner::default();
        crate::island::pages::at_rest(&Theme::dark(), |controls| {
            f(&PageCx {
                controls,
                content_w: None,
                theme: &Theme::dark(),
                max_size: max,
                model: None,
                output: "DP-1",
                owners: &owners,
                do_not_disturb: false,
                history: &[],
                items: &[],
                tray_card: None,
                media,
                sysmon: None,
                weather: None,
                today: None,
                month_offset: 0,
                places: None,
                utc_offset: 0,
                clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,
                connectivity: &crate::connectivity::state::ConnectivityState::default(),
                phone: &celestina_shell::phone::PhoneState::Absent,
                step: None,
            })
        })
    }

    fn view_of(media: &MediaState, max: (f32, f32)) -> View {
        with_cx(media, max, |cx| Media.view(cx))
    }

    fn wants_of(media: &MediaState, max: (f32, f32)) -> (f32, f32) {
        with_cx(media, max, |cx| Media.wants(cx))
    }

    /// The media sheet of `media`, with the overflow button its host hands.
    fn sheet_of(media: &MediaState, max: (f32, f32)) -> Option<(View, (f32, f32))> {
        with_cx(media, max, |cx| {
            let more = button_filled(
                cx.theme,
                sheet_more_key(),
                "sheet-more-label",
                copy::MORE,
                Role::Scrim,
                Role::TextHi,
            );
            sheet(cx.theme, cx, more)
        })
    }

    /// `view` laid out with 7 px per char, 16 px tall.
    fn laid(view: View) -> Tree {
        let mut tree = Tree::new(true, &Theme::dark());
        tree.apply(view, Instant::now());
        tree.layout_measured((760.0, 1_000.0), |s: &str, _: &TextStyle, _| {
            (7.0 * s.chars().count() as f32, 16.0)
        });
        tree
    }

    fn rect(tree: &Tree, key: Key) -> Rect {
        match tree.node_by_key(key) {
            Some(id) => tree.rect(id),
            None => panic!("no node {key:?}"),
        }
    }

    fn xywh(tree: &Tree, key: Key) -> (f32, f32, f32, f32) {
        let r = rect(tree, key);
        (r.x, r.y, r.w, r.h)
    }

    fn named(name: &str) -> Key {
        Key::named(name)
    }

    fn node<'a>(v: &'a View, name: &str) -> &'a View {
        match find(v, named(name)) {
            Some(n) => n,
            None => panic!("no node {name}"),
        }
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    fn texts(v: &View, out: &mut Vec<String>) {
        if let ViewKind::Text { text, .. } | ViewKind::Marquee { text, .. } = &v.kind {
            out.push(text.clone());
        }
        for c in &v.children {
            texts(c, out);
        }
    }

    fn all_texts(v: &View) -> Vec<String> {
        let mut out = Vec::new();
        texts(v, &mut out);
        out
    }

    const MAX: (f32, f32) = (760.0, 560.0);

    #[test]
    fn the_default_slice_is_empty_and_off() {
        let s = MediaState::default();
        assert!(s.players.is_empty() && s.active.is_none() && s.cover.is_none() && !s.duty_on);
        assert!(s.shown().is_none());
    }

    #[test]
    fn duty_off_and_no_player_each_say_one_line_and_draw_no_button() {
        let mut off = state(2);
        off.duty_on = false;
        assert_eq!(all_texts(&view_of(&off, MAX)), [copy::MEDIA_DUTY_OFF]);
        let none = MediaState {
            duty_on: true,
            ..MediaState::default()
        };
        assert_eq!(
            all_texts(&view_of(&none, MAX)),
            [copy::MEDIA_NOTHING_PLAYING]
        );
        let mut gone = state(1);
        gone.active = Some("org.mpris.MediaPlayer2.gone".to_owned());
        let v = view_of(&gone, MAX);
        for key in [prev_key(), play_key(), next_key()] {
            assert!(find(&v, key).is_none());
            assert_eq!(button_name(&gone, key), None);
        }
        assert_eq!(wants_of(&off, MAX), PAGE_SIZE);
        assert_eq!(wants_of(&none, MAX), PAGE_SIZE);
    }

    #[test]
    fn an_unavailable_bus_says_so_and_draws_no_button() {
        let mut s = state(2);
        s.unavailable = true;
        let v = view_of(&s, MAX);
        assert_eq!(all_texts(&v), [copy::MEDIA_UNAVAILABLE]);
        for key in [prev_key(), play_key(), next_key(), player_key(&bus(0))] {
            assert!(find(&v, key).is_none());
            assert_eq!(action_for(&s, &Theme::dark(), MAX, key), None);
        }
        assert_eq!(button_name(&s, play_key()), None);
        assert_eq!(wants_of(&s, MAX), PAGE_SIZE);
    }

    #[test]
    fn a_row_keeps_its_key_when_another_player_appears_or_leaves() {
        let two = state(2);
        let mut three = state(3);
        // A new player sorting first moves every other row down one place.
        three.players.rotate_right(1);
        let key_of = |s: &MediaState, n: usize| {
            let v = view_of(s, MAX);
            let row = find(&v, player_key(&bus(n))).expect("row").key;
            (row, row_position(&v, row))
        };
        let (key1, at_two) = key_of(&two, 1);
        let (key1_again, at_three) = key_of(&three, 1);
        assert_eq!(key1, key1_again, "the same player, the same key");
        assert_ne!(at_two, at_three, "although its place changed");
        assert_ne!(player_key(&bus(0)), player_key(&bus(1)));
    }

    fn row_position(v: &View, key: Key) -> usize {
        find(v, Key::named("media-players"))
            .and_then(|list| list.children.iter().position(|row| row.key == key))
            .unwrap_or(usize::MAX)
    }

    #[test]
    fn the_sheet_puts_every_part_of_the_card_where_the_design_says() {
        assert_eq!((CARD_H, SHEET_W), (272.0, 420.0));
        let theme = Theme::dark();
        let mut s = state(1);
        s.backdrop = Some(PixmapId(4));
        let (view, size) = sheet_of(&s, MAX).expect("sheet");
        assert_eq!(view.key, named("page-sheet"));
        assert_eq!(size, (420.0, 272.0));
        let tree = laid(view.clone());
        let card = (0.0, 0.0, 420.0, 272.0);
        for name in ["page-sheet", "media-card", "media-backdrop", "media-veil"] {
            assert_eq!(xywh(&tree, named(name)), card, "{name}");
        }
        // The chip: 12 in, 28 high, 10 of padding, the note and the name.
        assert_eq!(xywh(&tree, named("media-chip")), (12.0, 12.0, 100.0, 28.0));
        assert_eq!(
            xywh(&tree, named("media-chip-icon")),
            (22.0, 18.0, 16.0, 16.0)
        );
        assert_eq!(rect(&tree, named("media-chip-name")).x, 46.0);
        // The overflow button: 12 from the right and the top, 28 high.
        let more = rect(&tree, sheet_more_key());
        assert_eq!((more.x + more.w, more.y, more.h), (408.0, 12.0, 28.0));
        let title = line(theme.type_scale.row_title);
        assert_eq!(
            xywh(&tree, named("media-title")),
            (20.0, 152.0, 380.0, title)
        );
        let artist = line(theme.type_scale.body);
        assert_eq!(
            xywh(&tree, named("media-artist")),
            (20.0, 173.0, 380.0, artist)
        );
        // 36, 44 and 36 wide, 20 apart, centred.
        assert_eq!(
            xywh(&tree, named("media-transport")),
            (0.0, 192.0, 420.0, 44.0)
        );
        assert_eq!(xywh(&tree, prev_key()), (132.0, 196.0, 36.0, 36.0));
        assert_eq!(xywh(&tree, play_key()), (188.0, 192.0, 44.0, 44.0));
        assert_eq!(xywh(&tree, next_key()), (252.0, 196.0, 36.0, 36.0));
        // 8 above the bottom, 24 high, from 20 to 400.
        assert_eq!(
            xywh(&tree, named("media-progress")),
            (20.0, 240.0, 380.0, 24.0)
        );
        let elapsed = rect(&tree, named("media-elapsed"));
        let waves = rect(&tree, named("media-progress-waves"));
        let length = rect(&tree, named("media-length"));
        assert_eq!((elapsed.x, elapsed.y + elapsed.h), (20.0, 264.0));
        assert_eq!((waves.y, waves.h), (240.0, 24.0));
        assert_eq!((length.x + length.w, length.y + length.h), (400.0, 264.0));
        // The position's mark overflows the waves by 1.5 at the end: the gap
        // takes it and nothing around it clips.
        assert_eq!(waves.x, elapsed.x + elapsed.w + 8.0);
        assert_eq!(length.x, waves.x + waves.w + 8.0);
        for name in ["page-sheet", "media-card", "media-progress"] {
            assert!(!node(&view, name).clip, "{name}");
        }
    }

    #[test]
    fn the_cards_parts_take_the_designs_kinds_colours_and_sizes() {
        let theme = Theme::dark();
        let mut s = state(1);
        s.backdrop = Some(PixmapId(4));
        let (view, _) = sheet_of(&s, MAX).expect("sheet");
        assert_eq!(
            node(&view, "media-backdrop").kind,
            ViewKind::Picture {
                id: PixmapId(4),
                size: BACKDROP_SIZE,
                radius: 0.0
            }
        );
        assert_eq!(
            node(&view, "media-veil").kind,
            ViewKind::Shade {
                axis: ShadeAxis::Down,
                stops: vec![
                    (0.0, Role::MediaScrim, 0.5625),
                    (0.24, Role::MediaScrim, 0.125),
                    (0.36, Role::MediaScrim, 0.1875),
                    (0.54, Role::MediaScrim, 0.9),
                    (1.0, Role::MediaScrim, 1.0),
                ],
                radius: 0.0
            }
        );
        let fill = |v: &View| match v.kind {
            ViewKind::Box { fill, radius, .. } => (fill, radius),
            _ => panic!("not a box"),
        };
        assert_eq!(
            fill(node(&view, "media-chip")),
            (Some(Role::Scrim), theme.radius_button)
        );
        let more = find(&view, sheet_more_key()).expect("more");
        assert_eq!(fill(more), (Some(Role::Scrim), theme.radius_button));
        let style = |v: &View| match &v.kind {
            ViewKind::Text { style, .. } | ViewKind::Marquee { style, .. } => *style,
            _ => panic!("not text"),
        };
        let name = &node(&view, "media-chip-name").children[0];
        assert_eq!(
            style(name),
            text_style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi)
        );
        assert_eq!(
            node(&view, "media-title").kind,
            ViewKind::Marquee {
                text: "Title 0".to_owned(),
                style: text_style(
                    theme.type_scale.row_title,
                    Weight::Semibold,
                    false,
                    Role::TextHi
                ),
                playing: true
            }
        );
        let artist = &node(&view, "media-artist").children[0];
        assert_eq!(style(artist).role, Role::MediaProgress);
        assert_eq!(style(artist).size, theme.type_scale.body);
        for name in ["media-elapsed", "media-length"] {
            assert_eq!(
                style(node(&view, name)),
                text_style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    true,
                    Role::MediaProgress
                ),
                "{name}"
            );
        }
        assert_eq!(
            node(&view, "media-progress-waves").kind,
            ViewKind::Waves {
                playing: true,
                shape: WaveShape::Progress { fraction: 0.25 }
            }
        );
        for (key, side, plate) in [
            (prev_key(), 36.0, None),
            (play_key(), 44.0, Some(Role::ControlHover)),
            (next_key(), 36.0, None),
        ] {
            let b = find(&view, key).expect("button");
            assert!(b.interactive && b.focusable);
            assert_eq!(fill(b), (plate, side / 2.0));
            assert!(matches!(
                b.children[0].kind,
                ViewKind::Icon {
                    tint: Some(Role::TextHi),
                    size: 22.0,
                    ..
                }
            ));
        }
        let all = all_texts(&view);
        for want in ["player 0", "Title 0", "Artist", "0:50", "3:20", copy::MORE] {
            assert!(all.iter().any(|t| t == want), "{want}: {all:?}");
        }
        assert!(!all.iter().any(|t| t == "Album"), "the card has no album");
    }

    #[test]
    fn a_shown_player_has_no_subtitle_row_and_the_other_states_no_sheet() {
        let s = state(1);
        let (view, _) = sheet_of(&s, MAX).expect("sheet");
        assert!(find(&view, crate::sheet::subtitle::row_key()).is_none());
        let mut off = state(1);
        off.duty_on = false;
        let mut gone = state(1);
        gone.unavailable = true;
        let none = MediaState {
            duty_on: true,
            ..MediaState::default()
        };
        for s in [off, gone, none] {
            assert!(sheet_of(&s, MAX).is_none(), "{s:?}");
        }
    }

    #[test]
    fn the_chooser_follows_the_card_16_from_the_sheets_sides_and_bottom() {
        let theme = Theme::dark();
        let s = state(2);
        let (view, size) = sheet_of(&s, MAX).expect("sheet");
        let list = 2.0 * theme.row_height + theme.spacing.xs;
        assert_eq!(size, (420.0, 272.0 + 8.0 + list + 16.0));
        let tree = laid(view);
        assert_eq!(
            xywh(&tree, named("media-players")),
            (16.0, 280.0, 388.0, list)
        );
        assert_eq!(rect(&tree, named("page-sheet")).h, size.1);
    }

    #[test]
    fn the_islands_page_is_the_same_card_at_its_width_with_rounded_corners() {
        let theme = Theme::dark();
        let mut s = state(2);
        s.backdrop = Some(PixmapId(4));
        let view = view_of(&s, MAX);
        let names: Vec<Key> = view.children.iter().map(|c| c.key).collect();
        assert_eq!(names, [named("media-card"), named("media-players")]);
        let md = theme.radius_md;
        assert!(matches!(
            node(&view, "media-backdrop").kind,
            ViewKind::Picture { radius, .. } if radius == md
        ));
        assert!(matches!(
            node(&view, "media-veil").kind,
            ViewKind::Shade { radius, .. } if radius == md
        ));
        let tree = laid(view.width(388.0));
        assert_eq!(xywh(&tree, named("media-card")), (0.0, 0.0, 388.0, 272.0));
        assert_eq!(rect(&tree, named("media-title")).w, 348.0);
        assert_eq!(rect(&tree, named("media-players")).y, 280.0);
        assert!(find(&view_of(&s, MAX), sheet_more_key()).is_none());
    }

    #[test]
    fn without_a_cover_the_card_draws_the_placeholder_and_a_note() {
        let s = state(1);
        let (view, _) = sheet_of(&s, MAX).expect("sheet");
        assert!(find(&view, named("media-backdrop")).is_none());
        assert_eq!(
            node(&view, "media-placeholder").kind,
            ViewKind::Shade {
                axis: ShadeAxis::Diagonal,
                stops: vec![
                    (0.0, Role::MediaArtworkStart, 1.0),
                    (0.55, Role::MediaArtworkMid, 1.0),
                    (1.0, Role::MediaArtworkEnd, 1.0),
                ],
                radius: 0.0
            }
        );
        assert!(matches!(
            node(&view, "media-cover-icon").kind,
            ViewKind::Icon {
                key: IconKey::Semantic("music"),
                size: 48.0,
                ..
            }
        ));
        // The veil lies over it all the same.
        let card = node(&view, "media-card");
        let order: Vec<Key> = card.children.iter().take(3).map(|c| c.key).collect();
        assert_eq!(
            order,
            [
                named("media-placeholder"),
                named("media-cover-icon"),
                named("media-veil")
            ]
        );
        let tree = laid(view);
        assert_eq!(
            xywh(&tree, named("media-placeholder")),
            (0.0, 0.0, 420.0, 272.0)
        );
        // 48 square, centred across and at 90.
        assert_eq!(
            xywh(&tree, named("media-cover-icon")),
            (186.0, 66.0, 48.0, 48.0)
        );
        let mut covered = state(1);
        covered.backdrop = Some(PixmapId(9));
        let (view, _) = sheet_of(&covered, MAX).expect("sheet");
        assert!(find(&view, named("media-placeholder")).is_none());
        assert!(find(&view, named("media-cover-icon")).is_none());
        assert!(find(&view, named("media-backdrop")).is_some());
    }

    #[test]
    fn an_unknown_length_or_position_draws_an_empty_clock_and_no_progress() {
        for (length, position, elapsed, total) in [
            (-1, -1, "", ""),
            (-1, 50_000, "0:50", ""),
            (200_000, -1, "", "3:20"),
            (0, 0, "0:00", "0:00"),
        ] {
            let mut s = state(1);
            s.players[0].length_ms = length;
            s.players[0].position_ms = position;
            let (view, _) = sheet_of(&s, MAX).expect("sheet");
            let text = |name| match &node(&view, name).kind {
                ViewKind::Text { text, .. } => text.clone(),
                _ => panic!("not a text"),
            };
            assert_eq!(
                (text("media-elapsed"), text("media-length")),
                (elapsed.to_owned(), total.to_owned())
            );
            assert!(matches!(
                node(&view, "media-progress-waves").kind,
                ViewKind::Waves {
                    shape: WaveShape::Progress { fraction },
                    ..
                } if fraction == 0.0
            ));
            let _ = laid(view);
        }
    }

    #[test]
    fn a_position_tick_changes_the_elapsed_time_and_the_progress_alone() {
        fn changed(a: &View, b: &View, out: &mut Vec<Key>) {
            assert_eq!(a.key, b.key);
            assert_eq!(a.style, b.style, "{:?}", a.key);
            assert_eq!(a.children.len(), b.children.len(), "{:?}", a.key);
            if a.kind != b.kind {
                out.push(a.key);
            }
            for (a, b) in a.children.iter().zip(&b.children) {
                changed(a, b, out);
            }
        }
        let mut s = state(2);
        let (before, _) = sheet_of(&s, MAX).expect("sheet");
        s.players[0].position_ms += 1_000;
        let (after, _) = sheet_of(&s, MAX).expect("sheet");
        let mut out = Vec::new();
        changed(&before, &after, &mut out);
        assert_eq!(out, [named("media-elapsed"), named("media-progress-waves")]);
    }

    #[test]
    fn a_paused_player_stands_still_and_an_untitled_one_says_so() {
        let mut s = state(1);
        s.players[0].playing = false;
        s.players[0].title = String::new();
        s.players[0].artist = String::new();
        let (view, _) = sheet_of(&s, MAX).expect("sheet");
        assert!(matches!(
            &node(&view, "media-title").kind,
            ViewKind::Marquee { text, playing: false, .. } if text == copy::MEDIA_UNTITLED
        ));
        assert!(matches!(
            node(&view, "media-progress-waves").kind,
            ViewKind::Waves { playing: false, .. }
        ));
        assert!(find(&view, named("media-artist")).is_none());
    }

    #[test]
    fn long_strings_stay_on_one_line_and_clear_of_the_overflow_button() {
        let mut s = state(1);
        let long = "line one\nline two\u{2028}".repeat(500);
        s.players[0].identity = long.clone();
        s.players[0].title = long.clone();
        s.players[0].artist = long;
        let (view, _) = sheet_of(&s, MAX).expect("sheet");
        for t in all_texts(&view) {
            assert!(
                !t.chars().any(|c| c.is_control() || c == '\u{2028}'),
                "{t:?}"
            );
            assert!(
                t.graphemes(true).count() <= MARQUEE_GRAPHEMES,
                "{}",
                t.len()
            );
        }
        assert!(matches!(
            &node(&view, "media-title").kind,
            ViewKind::Marquee { text, .. } if text.graphemes(true).count() == MARQUEE_GRAPHEMES
        ));
        assert!(node(&view, "media-chip").clip && node(&view, "media-artist").clip);
        let tree = laid(view.clone());
        let chip = rect(&tree, named("media-chip"));
        let more = rect(&tree, sheet_more_key());
        // The card less its two margins, the overflow button and the 8 between.
        assert_eq!(chip.w, 420.0 - 12.0 - 12.0 - more.w - 8.0);
        assert!(chip.x + chip.w + 8.0 <= more.x, "{chip:?} {more:?}");
        let name = rect(&tree, named("media-chip-name"));
        assert!(name.x + name.w <= chip.x + chip.w - 10.0, "{name:?}");
        assert_eq!(name.h, line(Theme::dark().type_scale.body));
        assert_eq!(rect(&tree, named("media-artist")).w, 380.0);
        assert_eq!(rect(&tree, named("media-title")).w, 380.0);
    }

    #[test]
    fn a_players_name_in_a_row_is_one_line_too() {
        let mut s = state(2);
        s.players[1].identity = "two\nlines".to_owned();
        let shown = all_texts(&view_of(&s, MAX));
        assert!(shown.iter().any(|t| t == "two lines"), "{shown:?}");
    }

    #[test]
    fn the_play_button_names_and_draws_what_it_does_now() {
        let mut s = state(1);
        let glyph = |s: &MediaState, key| {
            let v = view_of(s, MAX);
            let b = find(&v, key).expect("button");
            match &b.children[0].kind {
                ViewKind::Icon {
                    key: IconKey::Semantic(name),
                    ..
                } => *name,
                _ => "",
            }
        };
        assert_eq!(glyph(&s, play_key()), "media-pause-fill");
        assert_eq!(glyph(&s, prev_key()), "media-skip-back-fill");
        assert_eq!(glyph(&s, next_key()), "media-skip-forward-fill");
        assert_eq!(button_name(&s, play_key()), Some(copy::MEDIA_PAUSE));
        s.players[0].playing = false;
        assert_eq!(glyph(&s, play_key()), "media-play-fill");
        assert_eq!(button_name(&s, play_key()), Some(copy::MEDIA_PLAY));
        assert_eq!(button_name(&s, prev_key()), Some(copy::MEDIA_PREVIOUS));
        assert_eq!(button_name(&s, next_key()), Some(copy::MEDIA_NEXT));
        assert_eq!(button_name(&s, Key::named("x")), None);
    }

    #[test]
    fn several_players_get_one_row_each_up_to_the_bound() {
        let s = state(3);
        let v = view_of(&s, MAX);
        for i in 0..3 {
            let row = find(&v, player_key(&bus(i))).expect("row");
            assert!(row.interactive && row.focusable);
        }
        assert!(find(&v, player_key(&bus(3))).is_none());
        let many = state(10);
        let v = view_of(&many, (760.0, 900.0));
        assert!(find(&v, player_key(&bus(MAX_PLAYER_ROWS - 1))).is_some());
        assert!(find(&v, player_key(&bus(MAX_PLAYER_ROWS))).is_none());
    }

    #[test]
    fn rows_that_do_not_fit_are_not_built_and_the_page_never_outgrows_the_surface() {
        let theme = Theme::dark();
        let s = state(6);
        let tight = (760.0, chrome_height(&theme) + CARD_H + 60.0);
        let v = view_of(&s, tight);
        assert!(find(&v, player_key(&bus(0))).is_some());
        assert!(
            find(&v, player_key(&bus(1))).is_none(),
            "no room for a second"
        );
        assert!(wants_of(&s, tight).1 <= tight.1);
        let (sheet, size) = sheet_of(&s, tight).expect("sheet");
        assert!(find(&sheet, player_key(&bus(0))).is_some());
        assert!(find(&sheet, player_key(&bus(1))).is_none());
        assert_eq!(size.1, CARD_H + 8.0 + theme.row_height + 16.0);
        // No room for one: the sheet is the card alone.
        let none = (760.0, chrome_height(&theme) + CARD_H);
        let (sheet, size) = sheet_of(&s, none).expect("sheet");
        assert!(find(&sheet, named("media-players")).is_none());
        assert_eq!(size, (SHEET_W, CARD_H));
        assert_eq!(
            action_for(&s, &theme, tight, player_key(&bus(1))),
            None,
            "an unbuilt row cannot be pressed"
        );
        // Roomy: the default width, tall enough for the rows.
        let (w, h) = wants_of(&s, MAX);
        assert_eq!(w, PAGE_SIZE.0);
        assert!(h >= PAGE_SIZE.1 && h <= MAX.1);
        assert_eq!(
            wants_of(&state(1), MAX),
            (PAGE_SIZE.0, chrome_height(&theme) + CARD_H)
        );
    }

    #[test]
    fn presses_become_media_commands() {
        let theme = Theme::dark();
        let mut s = state(2);
        let ask = |s: &MediaState, k| action_for(s, &theme, MAX, k);
        assert_eq!(
            ask(&s, prev_key()),
            Some(IslandAction::Media(MediaCommand::Previous))
        );
        assert_eq!(
            ask(&s, play_key()),
            Some(IslandAction::Media(MediaCommand::PlayPause))
        );
        assert_eq!(
            ask(&s, next_key()),
            Some(IslandAction::Media(MediaCommand::Next))
        );
        assert_eq!(
            ask(&s, player_key(&bus(1))),
            Some(IslandAction::Media(MediaCommand::Pin(Some(
                "org.mpris.MediaPlayer2.p1".to_owned()
            ))))
        );
        // Pressing the pinned player's row lets go.
        s.players[1].pinned = true;
        assert_eq!(
            ask(&s, player_key(&bus(1))),
            Some(IslandAction::Media(MediaCommand::Pin(None)))
        );
        assert_eq!(ask(&s, player_key(&bus(2))), None);
        assert_eq!(ask(&s, Key::named("close")), None);
        s.duty_on = false;
        assert_eq!(ask(&s, play_key()), None);
        assert_eq!(ask(&MediaState::default(), play_key()), None);
    }

    #[test]
    fn long_text_is_cut_with_an_ellipsis_on_a_grapheme_boundary() {
        assert_eq!(ellipsise("short", 8), "short");
        assert_eq!(ellipsise("abcdefgh", 8), "abcdefgh");
        assert_eq!(ellipsise("abcdefghi", 8), "abcdefg\u{2026}");
        assert_eq!(ellipsise("e\u{301}e\u{301}e\u{301}", 2), "e\u{301}\u{2026}");
        let cut = ellipsise(&"y".repeat(500), MAX_LINE_GRAPHEMES);
        assert_eq!(cut.chars().count(), MAX_LINE_GRAPHEMES);
    }

    #[test]
    fn times_and_fractions_are_defensive() {
        assert_eq!(clock(-1), "");
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(59_999), "0:59");
        assert_eq!(clock(61_000), "1:01");
        assert_eq!(clock(3_661_000), "1:01:01");
        let mut p = player(0, true);
        assert_eq!(fraction(&p), 0.25);
        p.position_ms = 999_999;
        assert_eq!(fraction(&p), 1.0);
        p.length_ms = -1;
        assert_eq!(fraction(&p), 0.0);
        p.length_ms = 0;
        assert_eq!(fraction(&p), 0.0);
        p.length_ms = 10;
        p.position_ms = -1;
        assert_eq!(fraction(&p), 0.0);
    }
}
