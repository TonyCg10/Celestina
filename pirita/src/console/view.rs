//! Console mode's screen at the output's size: top bar, tile row, blurred cover background,
//! focused game's title, buttons, cards and key hints.

use std::{ops::Range, time::Duration};

use celestina_app::{Glide, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, ShadeAxis, View};
use taffy::{AlignItems, JustifyContent};

use super::{
    cover_of,
    nav::{Console, Tab, TopItem, Zone},
    primary_action, shelf, ConsoleAction,
};
use crate::{
    app::{
        covers::Covers,
        state::{when, Activity, Library, Live, ProgramRef},
        ui,
    },
    copy,
};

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
/// Left margin of the whole scene and top of the row, title block and art. Token candidate.
const MARGIN: f32 = 96.0;
const TOP_BAR_TOP: f32 = 48.0;
const ROW_TOP: f32 = 176.0;
const BODY_TOP: f32 = 600.0;
const ART_TOP: f32 = 500.0;
const ART_RIGHT: f32 = 200.0;
const ART_SIZE: (f32, f32) = (480.0, 720.0);
const ART_RADIUS: f32 = 28.0;
/// Background blur sigma. Token candidate.
const BG_BLUR: f32 = 60.0;
/// The background layer reaches this far past every edge so the blur has no rim.
const BG_BLEED: f32 = 80.0;
/// The share of the background layer's size its picture is decoded at.
const BG_DECODE: f32 = 0.25;
const CARD: (f32, f32) = (420.0, 200.0);
const CARD_RADIUS: f32 = 32.0;
const CARDS_BOTTOM: f32 = 150.0;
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
/// Durations of the two motions.
const TILE_MOTION: Duration = Duration::from_millis(250);
const BACKGROUND_MOTION: Duration = Duration::from_millis(350);
/// A fading layer below this opacity is no longer drawn.
const GONE: f32 = 0.003;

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
    }
}

fn text(key: &str, words: &str, size: f32, weight: Weight, role: Role) -> View {
    ui::text(Key::named(key), words, size, weight, role)
}

fn indexed_text(key: &str, index: u64, words: &str, size: f32, role: Role) -> View {
    ui::text(Key::indexed(key, index), words, size, Weight::Regular, role)
}

/// A ring `OUTLINE` wide whose inner edge is `OUTLINE_OFFSET` outside a `w` × `h` node.
fn outline(key: Key, w: f32, h: f32, radius: f32, role: Role) -> View {
    let grow = OUTLINE_OFFSET + OUTLINE;
    view::col(key)
        .size(w + 2.0 * grow, h + 2.0 * grow)
        .radius(radius + grow)
        .stroke(role)
        .stroke_width(OUTLINE)
        .absolute(-grow, -grow)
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
    ui::cover(
        key,
        &program.program.name,
        (w, h),
        radius,
        false,
        picture,
        cx,
    )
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
    view::col(key)
        .size(w, h)
        .fill(Role::Canvas)
        .absolute(-BG_BLEED, -BG_BLEED)
        .blur_now(BG_BLUR)
        .opacity_now(opacity)
        .child(art)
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

fn button(key: Key, glyph: &'static str, words: &str, primary: bool, ringed: bool) -> View {
    let (fill, ink) = if primary {
        (Role::TextHi, Role::Canvas)
    } else {
        (Role::ControlFill, Role::TextHi)
    };
    let mut node = view::row(key)
        .height(BUTTON_HEIGHT)
        .radius(BUTTON_HEIGHT / 2.0)
        .fill(fill)
        .padding_xy(48.0, 0.0)
        .gap(16.0)
        .interactive()
        .label(words.to_owned());
    node.style.align_items = AlignItems::CENTER;
    node = node
        .child(
            view::icon(
                Key::indexed("console-button-icon", key_tag(primary)),
                glyph,
                TEXT_BUTTON,
            )
            .tint(ink),
        )
        .child(ui::text(
            Key::indexed("console-button-text", key_tag(primary)),
            words,
            TEXT_BUTTON,
            Weight::Regular,
            ink,
        ));
    if ringed {
        node = node.child(outline(
            Key::indexed("console-button-ring", key_tag(primary)),
            node_width_hint(words),
            BUTTON_HEIGHT,
            BUTTON_HEIGHT / 2.0,
            Role::FocusRing,
        ));
    }
    node
}

fn key_tag(primary: bool) -> u64 {
    u64::from(primary)
}

/// The ring needs the button's width; text is not measured here, so it is
/// estimated from the glyph count (a ring a few px off is the cost).
fn node_width_hint(words: &str) -> f32 {
    96.0 + TEXT_BUTTON + 16.0 + words.chars().count() as f32 * TEXT_BUTTON * 0.55
}

fn top_bar(cx: &ViewCx<'_>, console: &Console) -> View {
    let focus = match console.zone() {
        Zone::Top(item) => Some(item),
        Zone::Shelf => None,
    };
    let mut bar = view::row(Key::named("console-top"))
        .size(cx.size.0 - 2.0 * MARGIN, TAB_HEIGHT + 16.0)
        .gap(16.0)
        .absolute(MARGIN, TOP_BAR_TOP);
    bar.style.align_items = AlignItems::CENTER;
    for tab in Tab::ALL {
        let words = tab_words(tab);
        let selected = tab == console.tab();
        let mut node = view::row(tab_key(tab))
            .height(TAB_HEIGHT)
            .radius(TAB_HEIGHT / 2.0)
            .padding_xy(28.0, 0.0)
            .interactive()
            .label(words);
        if selected {
            node = node.fill(Role::ControlFill);
        }
        node.style.align_items = AlignItems::CENTER;
        node = node.child(ui::text(
            Key::indexed("console-tab-text", tab as u64),
            words,
            TEXT_TAB,
            Weight::Regular,
            if selected { Role::TextHi } else { Role::TextLo },
        ));
        if focus == Some(TopItem::Tab(tab)) {
            node = node.child(outline(
                Key::indexed("console-tab-ring", tab as u64),
                tab_width_hint(words),
                TAB_HEIGHT,
                TAB_HEIGHT / 2.0,
                Role::FocusRing,
            ));
        }
        bar = bar.child(node);
    }
    let clock = console.clock();
    let mut right = view::row(Key::named("console-top-right")).gap(20.0).grow();
    right.style.justify_content = JustifyContent::FLEX_END;
    right.style.align_items = AlignItems::CENTER;
    right = right.child(text(
        "console-clock",
        &format!("{:02}:{:02}", clock.hour, clock.minute),
        TEXT_TAB,
        Weight::Regular,
        Role::TextHi,
    ));
    let mut manage = view::row(manage_key())
        .height(MANAGE_HEIGHT)
        .radius(MANAGE_HEIGHT / 2.0)
        .fill(Role::ControlFill)
        .padding_xy(28.0, 0.0)
        .gap(12.0)
        .interactive()
        .label(copy::CONSOLE_MANAGE);
    manage.style.align_items = AlignItems::CENTER;
    manage = manage
        .child(view::icon(Key::named("console-manage-icon"), "grids", 30.0).tint(Role::TextHi))
        .child(text(
            "console-manage-text",
            copy::CONSOLE_MANAGE,
            TEXT_MANAGE,
            Weight::Regular,
            Role::TextHi,
        ));
    if focus == Some(TopItem::Manage) {
        manage = manage.child(outline(
            Key::named("console-manage-ring"),
            tab_width_hint(copy::CONSOLE_MANAGE) + 20.0,
            MANAGE_HEIGHT,
            MANAGE_HEIGHT / 2.0,
            Role::FocusRing,
        ));
    }
    bar.child(right.child(manage))
}

fn tab_width_hint(words: &str) -> f32 {
    56.0 + words.chars().count() as f32 * TEXT_TAB * 0.52
}

fn badge(index: usize, live: Live) -> View {
    let (glyph, words) = match live {
        Live::Paused => ("media-pause", copy::PAUSED),
        Live::Running => ("circle", copy::PLAYING),
    };
    ui::middle(
        view::row(Key::indexed("console-badge", index as u64))
            .height(44.0)
            .radius(22.0)
            .fill(Role::GlassTint)
            .padding_xy(16.0, 0.0)
            .gap(8.0)
            .absolute(12.0, 12.0)
            .child(
                view::icon(
                    Key::indexed("console-badge-icon", index as u64),
                    glyph,
                    22.0,
                )
                .tint(Role::TextHi),
            )
            .child(indexed_text(
                "console-badge-text",
                index as u64,
                words,
                20.0,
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
) -> View {
    let key = tile_key(index);
    let side = cx.glide(
        key,
        0,
        if focused { TILE_FOCUSED } else { TILE },
        Glide::standard(TILE_MOTION),
    );
    let mut node = view::col(key)
        .size(side, side)
        .radius(TILE_RADIUS)
        .interactive()
        .label(program.program.name.clone())
        .child(cover_view(
            Key::indexed("console-tile-cover", index as u64),
            program,
            (side, side),
            TILE_RADIUS,
            covers,
            cx,
        ));
    if let Some(live) = activity.live_of(&program.program.id) {
        node = node.child(badge(index, live));
    }
    if focused {
        node = node
            .child(outline(
                Key::named("console-tile-outline"),
                side,
                side,
                TILE_RADIUS,
                Role::TextHi,
            ))
            .child(
                indexed_text(
                    "console-tile-name",
                    index as u64,
                    &program.program.name,
                    TEXT_META,
                    Role::TextHi,
                )
                .absolute(0.0, side + 22.0),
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
) -> View {
    let at = console.focused(&shown_ids(shown));
    let tiles: Vec<View> = row_window(at, shown.len())
        .map(|i| tile(cx, i, i == at, &shown[i], activity, covers))
        .collect();
    let mut node = view::row(Key::named("console-row"))
        .gap(TILE_GAP)
        .absolute(MARGIN, ROW_TOP)
        .children(tiles);
    node.style.align_items = AlignItems::FLEX_START;
    node
}

fn card(index: u64, label: &str, value: &str, sub: &str) -> View {
    view::col(Key::indexed("console-card", index))
        .size(CARD.0, CARD.1)
        .radius(CARD_RADIUS)
        .fill(Role::GlassTint)
        .padding_xy(32.0, 28.0)
        .gap(8.0)
        .child(indexed_text(
            "console-card-label",
            index,
            label,
            TEXT_CARD_LABEL,
            Role::TextLo,
        ))
        .child(indexed_text(
            "console-card-value",
            index,
            value,
            TEXT_CARD_VALUE,
            Role::TextHi,
        ))
        .child(indexed_text(
            "console-card-sub",
            index,
            sub,
            TEXT_CARD_SUB,
            Role::TextLo,
        ))
}

fn key_hint(index: u64, keys: &[&str], words: &str) -> View {
    let mut node = view::row(Key::indexed("console-hint", index)).gap(10.0);
    node.style.align_items = AlignItems::CENTER;
    for (n, name) in keys.iter().enumerate() {
        let mut chip = view::row(Key::indexed("console-hint-key", index * 4 + n as u64))
            .height(44.0)
            .radius(12.0)
            .stroke(Role::TextLo)
            .stroke_width(2.0)
            .padding_xy(12.0, 0.0);
        chip.style.min_size.width = taffy::LengthPercentageAuto::length(44.0);
        chip.style.align_items = AlignItems::CENTER;
        chip.style.justify_content = JustifyContent::CENTER;
        node = node.child(chip.child(indexed_text(
            "console-hint-key-text",
            index * 4 + n as u64,
            name,
            TEXT_KEY,
            Role::TextHi,
        )));
    }
    node.child(indexed_text(
        "console-hint-text",
        index,
        words,
        TEXT_HINT,
        Role::TextLo,
    ))
}

fn hints(size: (f32, f32), primary_words: &str) -> View {
    let mut bar = view::row(Key::named("console-hints"))
        .size(size.0 - 2.0 * MARGIN, 44.0)
        .gap(40.0)
        .absolute(MARGIN, size.1 - HINTS_BOTTOM - 44.0)
        .child(key_hint(
            0,
            &[copy::CENTRE_KEY_LEFT, copy::CENTRE_KEY_RIGHT],
            copy::CENTRE_HINT_MOVE,
        ))
        .child(key_hint(1, &[copy::CENTRE_KEY_ENTER], primary_words))
        .child(key_hint(
            2,
            &[copy::CONSOLE_KEY_MENU],
            copy::CONSOLE_OPTIONS,
        ))
        .child(key_hint(3, &[copy::CENTRE_KEY_ESCAPE], copy::CONSOLE_EXIT));
    bar.style.align_items = AlignItems::CENTER;
    bar.child(text(
        "console-hints-pad",
        copy::CONSOLE_PAD_NOTE,
        TEXT_HINT,
        Weight::Regular,
        Role::TextLo,
    ))
}

fn primary_words(action: &ConsoleAction) -> &'static str {
    match action {
        ConsoleAction::Resume(_) => copy::CENTRE_RESUME,
        ConsoleAction::GoToGame(_) => copy::CONSOLE_GO_TO_GAME,
        _ => copy::PLAY,
    }
}

fn primary_glyph(action: &ConsoleAction) -> &'static str {
    match action {
        ConsoleAction::GoToGame(_) => "arrow-right",
        _ => "media-play-fill",
    }
}

fn empty(cx: &ViewCx<'_>) -> View {
    ui::centred(
        view::col(Key::named("console-empty"))
            .size(cx.size.0, cx.size.1)
            .absolute(0.0, 0.0)
            .child(text(
                "console-empty-title",
                copy::EMPTY_TITLE,
                TITLE * 0.6,
                Weight::Semibold,
                Role::TextHi,
            )),
    )
}

/// The console's root node, which keeps the keyboard focus.
pub fn root_key() -> Key {
    Key::named("console-root")
}

/// The console at the window's size. `now` is the time as seconds since the Unix epoch.
pub fn view(
    cx: &ViewCx<'_>,
    console: &Console,
    library: &Library,
    activity: &Activity,
    covers: &Covers,
    now: u64,
) -> View {
    let size = cx.size;
    let shown = shelf(library, activity, console.tab());
    // The root holds the keyboard focus: the arrows reach the window as list
    // keys, and assistive technology hears the focused program's name.
    let ids = shown_ids(&shown);
    let label = match shown.get(console.focused(&ids)) {
        Some(focused) => copy::tile_position(
            &focused.program.name,
            console.focused(&ids) + 1,
            shown.len(),
        ),
        None => copy::CONSOLE_MODE.to_owned(),
    };
    let mut root = view::col(root_key())
        .size(size.0, size.1)
        .fill(Role::Canvas)
        .clip()
        .interactive()
        .focusable()
        .label(label);
    if shown.is_empty() {
        return root.child(empty(cx)).child(top_bar(cx, console));
    }
    let at = console.focused(&ids);
    let focused = &shown[at];
    let id = &focused.program.id;
    // The focused layer sits under the one that just left, which fades out on top;
    // under reduced motion that layer is not built at all.
    root = root.child(background_layer(
        at,
        focused,
        size,
        cx.glide(background_key(at), 0, 1.0, Glide::linear(BACKGROUND_MOTION)),
        covers,
        cx.scale,
    ));
    if !cx.reduced_motion {
        if let Some(left) = console.previous(&ids) {
            let opacity = cx.glide(
                background_key(left),
                0,
                0.0,
                Glide::linear(BACKGROUND_MOTION),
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
    root = root.children(shades(size));
    root = root.child(
        cover_view(
            Key::named("console-art"),
            focused,
            ART_SIZE,
            ART_RADIUS,
            covers,
            cx,
        )
        .absolute(size.0 - ART_RIGHT - ART_SIZE.0, ART_TOP),
    );
    root = root
        .child(top_bar(cx, console))
        .child(row(cx, console, &shown, activity, covers));

    let home = home_of(focused);
    let live = activity.live_of(id);
    let state_words = live.map(|l| match l {
        Live::Paused => copy::PAUSED,
        Live::Running => copy::PLAYING,
    });
    let primary = primary_action(activity, id);
    let primary_label = primary_words(&primary);
    let secondary_label = if live.is_some() {
        copy::CENTRE_CLOSE_GAME
    } else {
        copy::CONSOLE_OPTIONS
    };
    let in_shelf = console.zone() == Zone::Shelf;
    let mut actions = view::row(Key::named("console-actions")).gap(20.0);
    actions.style.align_items = AlignItems::CENTER;
    actions = actions
        .child(button(
            primary_key(),
            primary_glyph(&primary),
            primary_label,
            true,
            in_shelf,
        ))
        .child(button(
            secondary_key(),
            if live.is_some() { "power" } else { "settings" },
            secondary_label,
            false,
            false,
        ));
    let body = view::col(Key::named("console-body"))
        .width(1200.0)
        .gap(18.0)
        .absolute(MARGIN, BODY_TOP)
        .child(text(
            "console-title",
            &focused.program.name,
            TITLE,
            Weight::Regular,
            Role::TextHi,
        ))
        .child(text(
            "console-meta",
            &copy::console_meta(state_words, &home.bottle, &home.runner),
            TEXT_META,
            Weight::Regular,
            Role::TextLo,
        ))
        .child(actions);
    let totals = activity.totals_of(id);
    let played = if totals.total_secs == 0 {
        copy::NEVER_PLAYED.to_owned()
    } else {
        copy::duration_short(totals.total_secs)
    };
    let last = match live {
        Some(_) => copy::days_ago(0),
        None => when(now, totals.last_unix).unwrap_or_else(|| copy::NEVER_PLAYED.to_owned()),
    };
    let cards = view::row(Key::named("console-cards"))
        .gap(24.0)
        .absolute(MARGIN, size.1 - CARDS_BOTTOM - CARD.1)
        .child(card(
            0,
            copy::CONSOLE_CARD_PLAYED,
            &played,
            copy::CONSOLE_CARD_PLAYED_NOTE,
        ))
        .child(card(1, copy::CONSOLE_CARD_LAST, &last, ""))
        .child(card(
            2,
            copy::CONSOLE_CARD_BOTTLE,
            &home.bottle,
            &home.runner,
        ));
    root.child(body)
        .child(cards)
        .child(hints(size, primary_label))
}
