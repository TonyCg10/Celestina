//! The session menu's views: the list of rows and the list with one
//! dangerous row replaced by its confirmation card, the step that lists the
//! pending updates (CEL-I-043), and the sizes all three take.

use std::{collections::HashMap, ops::Range, time::Instant};

use celestina_app::{
    controls::{icon_button, Label},
    ControlSurface, SurfaceLook, ViewCx,
};
use celestina_paint::{Role, Theme, Weight};
use celestina_shell::updates::{self, Origin, Package, Snapshot, Split};
use celestina_ui::{view, Key, Plate, Tile, Tree, View};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto};

use super::{Mode, SessionAction, MENU_W, UPDATES_W};
use crate::{
    copy,
    island::{
        state::BASE_SURFACE_H,
        text_scale_of,
        view::{button_filled, centred, text_style, BUTTON_H},
    },
    pieces::session,
    sheet::{
        divider, geometry,
        subtitle::{self, subtitle_at_end, SUBTITLE_H},
        tile,
    },
};

/// A row's icon, logical px.
const ICON: f32 = 18.0;
/// The confirmation's buttons' height, logical px: pieces of glass beside the
/// bubbles.
const CONFIRM_BUTTON_H: f32 = 36.0;
/// A package row's icon box, logical px (a page row's).
const GLYPH_BOX: f32 = 24.0;
/// The terminal button's glyph, logical px.
const TERMINAL_ICON: f32 = 16.0;
/// A filter chip's height, logical px (the preview's `.chip`).
const CHIP_H: f32 = 24.0;
/// The recheck button's side, logical px.
const RECHECK_SIDE: f32 = 24.0;
/// The recheck button's glyph, and the spinner's, logical px.
const RECHECK_ICON: f32 = 14.0;
/// The gap between the age (or the spinner) and the recheck button, logical
/// px (the preview's `.lab span:last-child`).
const RECHECK_GAP: f32 = 6.0;

/// The menu card.
#[must_use]
pub fn menu_key() -> Key {
    Key::named("session-menu")
}

/// The gap after Suspender.
#[must_use]
pub fn divider_key() -> Key {
    Key::named("session-divider")
}

/// The confirmation card.
#[must_use]
pub fn confirm_key() -> Key {
    Key::named("session-confirm")
}

/// The confirmation card's question.
#[must_use]
pub fn ask_key() -> Key {
    Key::named("session-ask")
}

/// The confirmation card's Cancelar button.
#[must_use]
pub fn cancel_key() -> Key {
    Key::named("session-cancel")
}

/// The confirmation card's action button.
#[must_use]
pub fn do_key() -> Key {
    Key::named("session-do")
}

/// The updates row at the top of the list.
#[must_use]
pub fn updates_row_key() -> Key {
    Key::named("session-updates")
}

/// The divider under the updates row.
#[must_use]
pub fn updates_divider_key() -> Key {
    Key::named("session-updates-divider")
}

/// The step's back control.
#[must_use]
pub fn back_key() -> Key {
    Key::named("session-updates-back")
}

/// The error panel's Reintentar button.
#[must_use]
pub fn retry_key() -> Key {
    Key::named("session-updates-retry")
}

/// The step's system button, which opens the terminal to update the
/// repositories and the AUR.
#[must_use]
pub fn terminal_key() -> Key {
    Key::named("session-updates-terminal")
}

/// The step's Flatpak button, which opens the terminal to update Flatpak.
#[must_use]
pub fn flatpak_key() -> Key {
    Key::named("session-updates-flatpak")
}

/// The label line's icon button: check again now.
#[must_use]
pub fn recheck_key() -> Key {
    Key::named("session-updates-recheck")
}

/// The spinner that turns while a check runs.
#[must_use]
pub fn spinner_key() -> Key {
    Key::named("session-updates-spinner")
}

/// The label line's filter chips.
#[must_use]
pub fn chips_key() -> Key {
    Key::named("session-updates-chips")
}

/// The chip of `filter`.
#[must_use]
pub fn chip_key(filter: Filter) -> Key {
    Key::named(&format!("session-updates-chip-{}", filter.slug()))
}

/// The step's error panel.
#[must_use]
pub fn panel_key() -> Key {
    Key::named("session-updates-panel")
}

/// The step's label line: the split on the left, the age on the right.
#[must_use]
pub fn label_key() -> Key {
    Key::named("session-updates-label")
}

/// The step's list: a clipped window on the rows.
#[must_use]
pub fn list_key() -> Key {
    Key::named("session-updates-list")
}

/// The row of pending update `i`.
#[must_use]
pub fn package_key(i: usize) -> Key {
    Key::indexed("session-updates-package", i as u64)
}

/// The name, versions and origin of the row of update `i`.
#[must_use]
pub fn package_part_key(part: &str, i: usize) -> Key {
    Key::indexed(&format!("session-updates-{part}"), i as u64)
}

/// The rows' viewport is at most this tall, logical px: what the page
/// lists take, `BASE_SURFACE_H` times `LIST_ROOM_SHARE` (a test holds the
/// two together).
pub const LIST_CAP: f32 = 392.0;
/// The step's label line, logical px (the section label of the pages).
const LABEL_H: f32 = 28.0;

/// What a row of the menu says about the updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// This many updates wait.
    Count(usize),
    /// The check failed and there is no list to show.
    Failed,
}

/// The updates row `snapshot` asks for; `None` while it asks for none (no
/// update, or no `checkupdates`).
#[must_use]
pub fn row_kind(snapshot: &Snapshot) -> Option<RowKind> {
    match (snapshot.count(), snapshot.has_error()) {
        (0, true) => Some(RowKind::Failed),
        (0, false) => None,
        (n, _) => Some(RowKind::Count(n)),
    }
}

/// Which updates the step lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    /// Every origin, each row with its origin's caption.
    All,
    /// The repositories only.
    Repo,
    /// The AUR only.
    Aur,
    /// Flatpak only.
    Flatpak,
}

impl Filter {
    /// The origins' filters, in the order of the chips and the list.
    pub const ORIGINS: [Filter; 3] = [Filter::Repo, Filter::Aur, Filter::Flatpak];

    /// The origin this filter keeps; `None` for [`Filter::All`].
    #[must_use]
    pub fn origin(self) -> Option<Origin> {
        match self {
            Filter::All => None,
            Filter::Repo => Some(Origin::Repo),
            Filter::Aur => Some(Origin::Aur),
            Filter::Flatpak => Some(Origin::Flatpak),
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Repo => "repo",
            Filter::Aur => "aur",
            Filter::Flatpak => "flatpak",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Filter::All => copy::UPDATES_ALL,
            Filter::Repo => copy::UPDATES_OFFICIAL,
            Filter::Aur => copy::UPDATES_AUR,
            Filter::Flatpak => copy::UPDATES_ORIGIN_FLATPAK,
        }
    }

    fn count(self, split: Split) -> usize {
        match self {
            Filter::All => split.repo + split.aur + split.flatpak,
            Filter::Repo => split.repo,
            Filter::Aur => split.aur,
            Filter::Flatpak => split.flatpak,
        }
    }
}

/// The origins with updates, in the order of the chips.
fn origins_present(split: Split) -> Vec<Filter> {
    Filter::ORIGINS
        .into_iter()
        .filter(|filter| filter.count(split) > 0)
        .collect()
}

/// The filter `snapshot` shows when `asked` is the one chosen: `asked` while
/// its origin has updates and there are chips to have chosen it, else
/// [`Filter::All`].
#[must_use]
pub fn effective(snapshot: &Snapshot, asked: Filter) -> Filter {
    let split = snapshot.split();
    if asked != Filter::All && asked.count(split) > 0 && origins_present(split).len() >= 2 {
        asked
    } else {
        Filter::All
    }
}

/// The updates `filter` lists, as indices into the snapshot's packages.
#[must_use]
pub fn shown_rows(snapshot: &Snapshot, filter: Filter) -> Vec<usize> {
    snapshot
        .packages
        .iter()
        .enumerate()
        .filter(|(_, package)| {
            filter
                .origin()
                .is_none_or(|origin| package.origin == origin)
        })
        .map(|(i, _)| i)
        .collect()
}

/// The rows of a list of `rows` the window builds when scrolled by
/// `scroll`: those it shows and one past each end.
#[must_use]
pub fn visible_rows(theme: &Theme, rows: usize, scroll: f32) -> Range<usize> {
    let step = theme.row_height;
    let first = ((scroll / step).floor().max(0.0) as usize).min(rows);
    let shown = (LIST_CAP / step).ceil() as usize + 1;
    first..(first + shown).min(rows)
}

/// The width a row's name and versions have, logical px: the step's width
/// less the card's padding, the row's padding, the icon box and the gaps,
/// and `origin` (the origin caption's width) when the row shows one.
#[must_use]
pub fn text_room(theme: &Theme, origin: Option<f32>) -> f32 {
    let origin = origin.map_or(0.0, |w| w + theme.spacing.md);
    UPDATES_W
        - 2.0 * theme.spacing.sm
        - 2.0 * theme.spacing.md
        - GLYPH_BOX
        - theme.spacing.md
        - origin
}

/// A row's name and versions cut to the text column.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    /// The width the cut was made for, as `f32` bits.
    pub width: u32,
    /// The name, cut at its end.
    pub name: String,
    /// The versions, cut in the middle.
    pub versions: String,
}

/// The cuts made so far, by package index and filter (the width is in the
/// [`Cut`]). Dropped when the snapshot, the theme or the measure changes.
#[derive(Clone, Debug, Default)]
pub struct Cuts(HashMap<(usize, Filter), Cut>);

/// How many cuts are kept before the cache starts again: the rows a window
/// builds are few, so only a long scroll gets here.
pub const CUTS_KEPT: usize = 512;

impl Cuts {
    /// The cut of package `i` under `filter`.
    #[must_use]
    pub fn get(&self, i: usize, filter: Filter) -> Option<&Cut> {
        self.0.get(&(i, filter))
    }

    /// Whether package `i` under `filter` has a cut for `width`.
    #[must_use]
    pub fn has(&self, i: usize, filter: Filter, width: f32) -> bool {
        self.get(i, filter)
            .is_some_and(|cut| cut.width == width.to_bits())
    }

    /// Keeps `cut` for package `i` under `filter`.
    pub fn put(&mut self, i: usize, filter: Filter, cut: Cut) {
        self.0.insert((i, filter), cut);
    }

    /// Forgets every cut.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// How many cuts are kept.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether no cut is kept.
    #[cfg(test)]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What the views read of the updates: the snapshot, the wall clock at the
/// time the view was built (for the ages), how far the list is scrolled, the
/// filter chosen, whether a check runs (and how far its spinner has turned)
/// and the cuts of the rows' texts.
#[derive(Clone, Copy, Debug)]
pub struct UpdatesCx<'a> {
    pub snapshot: &'a Snapshot,
    pub now_unix: u64,
    pub scroll: f32,
    /// The filter chosen; the view shows [`effective`] of it.
    pub filter: Filter,
    /// A check is running.
    pub checking: bool,
    /// The spinner's angle, degrees.
    pub angle: f32,
    /// The rows' cut texts; none until a measure made them (the row's full
    /// text is then clipped).
    pub cuts: Option<&'a Cuts>,
}

impl UpdatesCx<'static> {
    /// Nothing pending.
    #[must_use]
    pub fn none() -> UpdatesCx<'static> {
        UpdatesCx {
            snapshot: &crate::pieces::NO_UPDATES,
            now_unix: 0,
            scroll: 0.0,
            filter: Filter::All,
            checking: false,
            angle: 0.0,
            cuts: None,
        }
    }
}

/// What the updates row adds to the list: the row and its divider.
#[must_use]
pub fn updates_row_extra(theme: &Theme, snapshot: &Snapshot) -> f32 {
    if row_kind(snapshot).is_some() {
        theme.row_height + divider::height(theme)
    } else {
        0.0
    }
}

/// Everything in the step but the list: the subtitle, the body's padding,
/// the error panel when `panel`, the label line and the footer.
fn step_chrome(theme: &Theme, panel: bool) -> f32 {
    let mut h = SUBTITLE_H + theme.spacing.xs + theme.spacing.sm;
    if panel {
        h += BUTTON_H + 2.0 * theme.spacing.sm + 2.0 * theme.spacing.xs;
    }
    h + LABEL_H + theme.spacing.sm + BUTTON_H
}

/// The height of the step's list for `rows` updates: all of them, up to
/// [`LIST_CAP`] and never more than leaves the footer inside the tallest
/// window the sheet opens at rest ([`geometry::max_height`]).
#[must_use]
pub fn list_height(theme: &Theme, rows: usize, panel: bool) -> f32 {
    let room = geometry::max_height((0.0, BASE_SURFACE_H)) - step_chrome(theme, panel);
    (rows as f32 * theme.row_height).min(LIST_CAP.min(room).max(0.0))
}

/// The step's size for `rows` updates, with the error panel above the list
/// when `panel`. With no list, the panel stands alone.
#[must_use]
pub fn step_size(theme: &Theme, rows: usize, panel: bool) -> (f32, f32) {
    let h = if rows > 0 || !panel {
        step_chrome(theme, panel) + list_height(theme, rows, panel)
    } else {
        SUBTITLE_H
            + theme.spacing.xs
            + theme.spacing.sm
            + BUTTON_H
            + 2.0 * theme.spacing.sm
            + 2.0 * theme.spacing.xs
    };
    (UPDATES_W, h)
}

/// The step's size for `rows` updates and no error: 420 wide, the subtitle,
/// the label line, the rows up to [`LIST_CAP`] and the footer.
#[must_use]
pub fn updates_size(theme: &Theme, rows: usize) -> (f32, f32) {
    step_size(theme, rows, false)
}

/// The step's size for `snapshot` under `filter`: the rows it lists.
#[must_use]
pub fn step_size_of(theme: &Theme, snapshot: &Snapshot, filter: Filter) -> (f32, f32) {
    let rows = effective(snapshot, filter).count(snapshot.split());
    step_size(theme, rows, snapshot.has_error())
}

/// The width the question wraps at.
#[must_use]
pub fn question_width(theme: &Theme) -> f32 {
    MENU_W - 2.0 * theme.spacing.sm - 2.0 * theme.spacing.md
}

/// The list's size: the subtitle, five bubbles, the gap after Suspender (`xs`
/// and one more space) and the body's padding (`xs` on top and under the
/// subtitle, `sm` below and at the sides).
#[must_use]
pub fn list_size(theme: &Theme) -> (f32, f32) {
    (
        MENU_W,
        SUBTITLE_H
            + 5.0 * tile::BUBBLE
            + 5.0 * tile::GAP
            + 3.0 * theme.spacing.xs
            + theme.spacing.sm,
    )
}

/// The confirmation card's height for a question `question_h` tall.
#[must_use]
pub fn card_height(theme: &Theme, question_h: f32) -> f32 {
    2.0 * theme.spacing.md + question_h.max(question_min_h(theme)) + tile::GAP + CONFIRM_BUTTON_H
}

/// The least height the question takes: enough that the card's buttons start
/// below the bubble the card replaced, so a second click of a double-click on
/// it lands on the question, never on the action.
#[must_use]
pub fn question_min_h(theme: &Theme) -> f32 {
    let clear = tile::BUBBLE - 2.0 * theme.spacing.md - tile::GAP;
    (theme.row_height - theme.spacing.md - theme.spacing.sm).max(clear)
}

/// The menu's size with a confirmation card for a question `question_h`
/// tall: the list with one row given over to the card.
#[must_use]
pub fn confirm_size(theme: &Theme, question_h: f32) -> (f32, f32) {
    let (w, h) = list_size(theme);
    (w, h - tile::BUBBLE + card_height(theme, question_h))
}

/// The menu in `mode`, with no update pending; `question_h` is the wrapped
/// question's height.
#[must_use]
pub fn view(theme: &Theme, mode: Mode, question_h: f32) -> View {
    view_with(theme, mode, question_h, &UpdatesCx::none())
}

/// The menu in `mode` with the updates `up` reads; `question_h` is the
/// wrapped question's height.
#[must_use]
pub fn view_with(theme: &Theme, mode: Mode, question_h: f32, up: &UpdatesCx<'_>) -> View {
    let look = SurfaceLook {
        theme,
        size: (UPDATES_W, 0.0),
        text_scale: text_scale_of(theme),
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &Tree::new(true, theme), Instant::now(), |cx| {
        view_over(cx, mode, question_h, up)
    })
}

/// [`view_with`] over the controls of the menu's own tree.
pub(crate) fn view_over(cx: &ViewCx<'_>, mode: Mode, question_h: f32, up: &UpdatesCx<'_>) -> View {
    let theme = cx.theme;
    if mode == Mode::Updates {
        return step(cx, up);
    }
    let extra = updates_row_extra(theme, up.snapshot);
    let (w, h) = match mode {
        Mode::Confirm(_) => confirm_size(theme, question_h),
        Mode::List | Mode::Updates => list_size(theme),
    };
    let mut card = view::col(menu_key()).size(w, h + extra).padding_sides(
        theme.spacing.xs,
        theme.spacing.sm,
        theme.spacing.sm,
    );
    card = card.child(subtitle_at_end(
        theme,
        &session::face(),
        copy::PIECE_SESSION,
    ));
    if let Some(kind) = row_kind(up.snapshot) {
        card = card
            .child(updates_row(theme, kind, mode == Mode::List))
            .child(divider::divider(theme, updates_divider_key()));
    }
    let mut list = view::col(Key::named("session-list"))
        .gap(tile::GAP)
        .padding_sides(theme.spacing.xs, 0.0, 0.0);
    list.style.align_items = AlignItems::FLEX_END;
    for action in SessionAction::ROWS {
        if mode == Mode::Confirm(action) {
            list = list.child(confirm(theme, action));
        } else {
            list = list.child(action_bubble(theme, action));
        }
        if action == SessionAction::Suspend {
            list = list.child(view::row(divider_key()).height(theme.spacing.xs));
        }
    }
    card.child(list)
}

/// The bubble of `action`: a dangerous one is red on its glyph, on its name
/// too only with `danger_glyph_only` off.
fn action_bubble(theme: &Theme, action: SessionAction) -> View {
    let glyph = if action.needs_confirm() {
        Role::Danger
    } else {
        Role::TextHi
    };
    let name = if theme.material.danger_glyph_only {
        Role::TextHi
    } else {
        glyph
    };
    tile::bubble(
        theme,
        action.key(),
        action.icon(),
        (glyph, name),
        action.label(),
    )
}

/// The question of a dangerous `action` in its bubble's place, over Cancelar
/// and the action's own button: three pieces.
fn confirm(theme: &Theme, action: SessionAction) -> View {
    let radius = theme.radius_lg.min(CONFIRM_BUTTON_H / 2.0);
    let piece = |button: View| {
        button
            .height(CONFIRM_BUTTON_H)
            .radius(radius)
            .tile(Tile::Plain { radius })
    };
    let ask = action.ask().unwrap_or_default();
    let mut actions = view::row(Key::named("session-actions")).gap(tile::GAP);
    actions.style.justify_content = JustifyContent::FLEX_END;
    let actions = actions
        .child(piece(button_filled(
            theme,
            cancel_key(),
            "session-cancel-label",
            copy::SESSION_CANCEL,
            Role::RowHover,
            Role::TextHi,
        )))
        .child(piece(button_filled(
            theme,
            do_key(),
            "session-do-label",
            action.label(),
            Role::Danger,
            Role::DangerInk,
        )));
    let mut question = view::text(
        ask_key(),
        ask,
        text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi),
    )
    .max_width(question_width(theme));
    question.style.min_size.height = LengthPercentageAuto::length(question_min_h(theme));
    let ask = view::row(Key::named("session-question"))
        .radius(theme.radius_lg)
        .padding(theme.spacing.md)
        .child(question)
        .tile(Tile::Plain {
            radius: theme.radius_lg,
        });
    let mut card = view::col(confirm_key())
        .gap(tile::GAP)
        .child(ask)
        .child(actions);
    card.style.align_items = AlignItems::FLEX_END;
    card
}

/// The first row of the list: the updates, or the failed check, with a
/// chevron that says it opens a step. `active` only in the list (under a
/// confirmation it is shown but neither pressed nor reached by the keyboard).
fn updates_row(theme: &Theme, kind: RowKind, active: bool) -> View {
    let (icon, tint, text, ink) = match kind {
        RowKind::Count(n) => (
            "package",
            Role::Accent,
            copy::updates_count(n),
            Role::TextHi,
        ),
        RowKind::Failed => (
            "circle-alert",
            Role::TextLo,
            copy::UPDATES_NOT_CHECKED.to_owned(),
            Role::TextLo,
        ),
    };
    let mut row = centred(view::row(updates_row_key()))
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .radius(theme.metrics.radius.row);
    if active {
        row = row.interactive().plate(Plate::Row).focusable();
    }
    row.child(view::icon(Key::named("session-updates-icon"), icon, ICON).tint(tint))
        .child(
            view::text(
                Key::named("session-updates-text"),
                &text,
                text_style(theme.type_scale.body, Weight::Regular, false, ink),
            )
            .grow(),
        )
        .child(
            view::icon(Key::named("session-updates-chevron"), "chevron-right", ICON)
                .tint(Role::TextFaint),
        )
}

/// The step: the subtitle with its back control, the error panel when the
/// last check failed, and while there is a list the label line, the rows in
/// a clipped window and the footer with the buttons that update.
fn step(cx: &ViewCx<'_>, up: &UpdatesCx<'_>) -> View {
    let theme = cx.theme;
    let snapshot = up.snapshot;
    let filter = effective(snapshot, up.filter);
    let shown = shown_rows(snapshot, filter);
    let (w, h) = step_size_of(theme, snapshot, filter);
    let title = if snapshot.count() > 0 {
        copy::updates_count(snapshot.count())
    } else {
        copy::UPDATES_TITLE.to_owned()
    };
    let mut card = view::col(menu_key()).size(w, h).padding_sides(
        theme.spacing.xs,
        theme.spacing.sm,
        theme.spacing.sm,
    );
    card = card.child(subtitle::led_by(
        theme,
        icon_button(
            back_key(),
            "chevron-left",
            Label::new(copy::UPDATES_BACK),
            true,
            cx,
        ),
        &title,
        false,
        None,
    ));
    if snapshot.has_error() {
        card = card.child(panel(theme, snapshot, up.now_unix, up.checking));
    }
    if snapshot.count() > 0 || !snapshot.has_error() {
        card = card
            .child(label_line(theme, up, filter))
            .child(list(theme, up, filter, &shown))
            .child(footer(theme, snapshot));
    }
    card
}

/// The label line: the filter chips (the split of the count when only one
/// origin has updates), and at the right when it was checked, or the spinner
/// while a check runs, and the button that checks again.
fn label_line(theme: &Theme, up: &UpdatesCx<'_>, filter: Filter) -> View {
    let snapshot = up.snapshot;
    let split = snapshot.split();
    let origins = origins_present(split);
    let mut row = view::row(label_key()).height(LABEL_H).padding_sides(
        0.0,
        theme.spacing.md,
        theme.spacing.xs,
    );
    row.style.align_items = AlignItems::FLEX_END;
    row.style.flex_shrink = 0.0;
    let left = if origins.len() >= 2 {
        // The chips' own padding puts their text where the label's was.
        row.style.padding.left = LengthPercentage::length(theme.spacing.xs);
        let mut chips = view::row(chips_key()).gap(theme.spacing.xs).grow();
        chips.style.align_items = AlignItems::CENTER;
        let all = std::iter::once(Filter::All).chain(origins);
        chips.children(all.map(|chip| chip_view(theme, split, chip, chip == filter)))
    } else {
        view::text(
            Key::named("session-updates-split"),
            &split_text(split).to_uppercase(),
            text_style(
                theme.type_scale.mini,
                Weight::Regular,
                false,
                Role::TextFaint,
            ),
        )
        .grow()
    };
    row.child(left).child(recheck_group(theme, up))
}

/// What the label line says when one origin has updates: its count.
fn split_text(split: Split) -> String {
    if split.flatpak > 0 {
        copy::updates_split_flatpak(split.flatpak)
    } else if split.aur > 0 {
        copy::updates_split_aur(split.aur)
    } else {
        copy::updates_split_repo(split.repo)
    }
}

/// One filter chip: its name and count, with the accent-soft fill and border
/// while it is the filter shown.
fn chip_view(theme: &Theme, split: Split, chip: Filter, pressed: bool) -> View {
    let part = |name: &str| Key::named(&format!("session-updates-chip-{name}-{}", chip.slug()));
    let ink = if pressed { Role::TextHi } else { Role::TextLo };
    let mut view = centred(view::row(chip_key(chip)))
        .height(CHIP_H)
        .padding_xy(theme.spacing.sm, 0.0)
        .gap(theme.spacing.xs)
        .radius(theme.radius_sm)
        .interactive()
        .focusable();
    view.style.flex_shrink = 0.0;
    if pressed {
        view = view.fill(Role::SelectedWash);
    }
    view.child(view::text(
        part("label"),
        chip.label(),
        text_style(theme.type_scale.caption, Weight::Regular, false, ink),
    ))
    .child(view::text(
        part("count"),
        &chip.count(split).to_string(),
        text_style(
            theme.type_scale.caption,
            Weight::Regular,
            true,
            Role::TextFaint,
        ),
    ))
}

/// The right of the label line: the age, or the spinner and "Comprobando…"
/// while a check runs, and the recheck button, which is off meanwhile.
fn recheck_group(theme: &Theme, up: &UpdatesCx<'_>) -> View {
    let caption = |key: &str, text: &str| {
        view::text(
            Key::named(key),
            text,
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        )
    };
    let mut group =
        centred(view::row(Key::named("session-updates-recheck-group"))).gap(RECHECK_GAP);
    group.style.flex_shrink = 0.0;
    if up.checking {
        group = group
            .child(
                view::icon(spinner_key(), "loader-circle", RECHECK_ICON)
                    .tint(Role::TextLo)
                    .rotate(up.angle)
                    .at_once(),
            )
            .child(caption("session-updates-age", copy::UPDATES_CHECKING));
    } else if let Some(at) = up.snapshot.checked_at_unix {
        group = group.child(caption(
            "session-updates-age",
            &copy::updates_age(updates::age_minutes(up.now_unix, at)),
        ));
    }
    let mut button = centred(view::row(recheck_key()))
        .size(RECHECK_SIDE, RECHECK_SIDE)
        .radius(theme.radius_sm);
    button.style.justify_content = JustifyContent::CENTER;
    button.style.flex_shrink = 0.0;
    if !up.checking {
        button = button.interactive().focusable();
    }
    let ink = if up.checking {
        Role::TextFaint
    } else {
        Role::TextLo
    };
    group.child(
        button.child(
            view::icon(
                Key::named("session-updates-recheck-icon"),
                "rotate-ccw",
                RECHECK_ICON,
            )
            .tint(ink),
        ),
    )
}

/// The rows' window: [`list_height`] tall, clipped, holding only the rows
/// the scroll shows (a list of thousands stays a few dozen nodes). `shown`
/// are the packages `filter` lists.
fn list(theme: &Theme, up: &UpdatesCx<'_>, filter: Filter, shown: &[usize]) -> View {
    let snapshot = up.snapshot;
    let step = theme.row_height;
    let window = visible_rows(theme, shown.len(), up.scroll);
    let mut inner = view::col(Key::named("session-updates-rows"));
    inner.style.flex_shrink = 0.0;
    inner.style.margin.top = LengthPercentageAuto::length(window.start as f32 * step - up.scroll);
    let height = list_height(theme, shown.len(), snapshot.has_error());
    let below = shown.len() as f32 * step - height - up.scroll;
    let inner = inner.scroll_edges(up.scroll, below);
    let inner = inner.children(shown[window].iter().map(|&i| {
        let cut = up.cuts.and_then(|cuts| cuts.get(i, filter));
        package_row(theme, i, &snapshot.packages[i], filter == Filter::All, cut)
    }));
    let mut window = view::col(list_key()).height(height).clip().child(inner);
    window.style.flex_shrink = 0.0;
    window
}

/// One pending update: its name, `from -> to` under it, and under
/// [`Filter::All`] (`origin`) its origin at the right. `cut` holds the texts
/// cut to the column; without it the full texts are clipped.
fn package_row(
    theme: &Theme,
    i: usize,
    package: &Package,
    origin: bool,
    cut: Option<&Cut>,
) -> View {
    let (origin_text, ink) = match package.origin {
        Origin::Repo => (copy::UPDATES_OFFICIAL, Role::TextFaint),
        Origin::Aur => (copy::UPDATES_AUR, Role::Warning),
        Origin::Flatpak => (copy::UPDATES_ORIGIN_FLATPAK, Role::TextFaint),
    };
    let caption = |key: &str, text: &str, tabular: bool, role: Role| {
        view::text(
            package_part_key(key, i),
            text,
            text_style(theme.type_scale.caption, Weight::Regular, tabular, role),
        )
    };
    let mut glyph = centred(view::row(package_part_key("glyph", i))).size(GLYPH_BOX, GLYPH_BOX);
    glyph.style.justify_content = JustifyContent::CENTER;
    let glyph = glyph.child(
        view::icon(package_part_key("icon", i), "package", GLYPH_BOX * 0.75).tint(Role::TextLo),
    );
    let versions = copy::updates_versions(&package.from, &package.to);
    let (name, versions) = match cut {
        Some(cut) => (cut.name.as_str(), cut.versions.as_str()),
        None => (package.name.as_str(), versions.as_str()),
    };
    // The texts give way to the origin: they may shrink to nothing. The
    // core cuts them to the column with the sheet's measure (the ellipsis);
    // the clip is the guard for a row it has not cut yet.
    let mut texts = view::col(package_part_key("texts", i))
        .grow()
        .clip()
        .child(view::text(
            package_part_key("name", i),
            name,
            text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi),
        ))
        .child(caption("versions", versions, true, Role::TextLo));
    texts.style.min_size.width = LengthPercentageAuto::length(0.0);
    let row = centred(view::row(package_key(i)))
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .radius(theme.metrics.radius.row)
        .child(glyph)
        .child(texts);
    if !origin {
        return row;
    }
    let mut origin = caption("origin", origin_text, false, ink);
    origin.style.flex_shrink = 0.0;
    row.child(origin)
}

/// The panel above the list when the last check failed: what happened, when
/// it was tried, and the button that tries again, faint while a check runs
/// (it does nothing then).
fn panel(theme: &Theme, snapshot: &Snapshot, now_unix: u64, checking: bool) -> View {
    let minutes = snapshot
        .failed_at_unix
        .map_or(0, |at| updates::age_minutes(now_unix, at));
    let texts = view::col(Key::named("session-updates-panel-texts"))
        .grow()
        .child(view::text(
            Key::named("session-updates-panel-title"),
            copy::UPDATES_OFFLINE,
            text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi),
        ))
        .child(view::text(
            Key::named("session-updates-panel-detail"),
            &copy::updates_last_try(minutes),
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextHi,
            ),
        ));
    let card = centred(view::row(panel_key()))
        .height(BUTTON_H + 2.0 * theme.spacing.sm)
        .padding_sides(0.0, theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .radius(theme.radius_md)
        .fill(Role::DangerFill)
        .stroke(Role::DangerBorder)
        .child(
            view::icon(
                Key::named("session-updates-panel-icon"),
                "circle-alert",
                ICON,
            )
            .tint(Role::Danger),
        )
        .child(texts)
        .child(button_filled(
            theme,
            retry_key(),
            "session-updates-retry-label",
            copy::UPDATES_RETRY,
            Role::ControlFill,
            if checking {
                Role::TextFaint
            } else {
                Role::TextHi
            },
        ));
    let mut margin = view::col(Key::named("session-updates-panel-margin")).padding_sides(
        theme.spacing.xs,
        0.0,
        theme.spacing.xs,
    );
    margin.style.flex_shrink = 0.0;
    margin.child(card)
}

/// The footer, right-aligned: the Flatpak and the system buttons for the
/// groups that have updates. The group with more updates (the system on a
/// tie) has the accent and stands rightmost; with one group, only its button.
fn footer(theme: &Theme, snapshot: &Snapshot) -> View {
    let split = snapshot.split();
    let (system, flatpak) = (split.repo + split.aur, split.flatpak);
    let mut foot = view::row(Key::named("session-updates-footer"))
        .padding_sides(theme.spacing.sm, 0.0, 0.0)
        .gap(theme.spacing.sm);
    foot.style.justify_content = JustifyContent::FLEX_END;
    foot.style.flex_shrink = 0.0;
    let system_button = |accent| {
        update_button(
            theme,
            terminal_key(),
            "session-updates-terminal",
            copy::UPDATES_SYSTEM,
            accent,
        )
    };
    let flatpak_button = |accent| {
        update_button(
            theme,
            flatpak_key(),
            "session-updates-flatpak",
            copy::UPDATES_FLATPAK,
            accent,
        )
    };
    if flatpak == 0 {
        foot.child(system_button(true))
    } else if system == 0 {
        foot.child(flatpak_button(true))
    } else if flatpak > system {
        foot.child(system_button(false)).child(flatpak_button(true))
    } else {
        foot.child(flatpak_button(false)).child(system_button(true))
    }
}

/// A footer button: the terminal glyph and `label`, in the accent when
/// `accent`, else on the control fill.
fn update_button(theme: &Theme, key: Key, part: &str, label: &str, accent: bool) -> View {
    let (fill, ink) = if accent {
        (Role::Accent, Role::AccentInk)
    } else {
        (Role::ControlFill, Role::TextHi)
    };
    centred(view::row(key))
        .height(BUTTON_H)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.sm)
        .radius(theme.radius_button)
        .fill(fill)
        .interactive()
        .focusable()
        .child(
            view::icon(
                Key::named(&format!("{part}-icon")),
                "terminal",
                TERMINAL_ICON,
            )
            .tint(ink),
        )
        .child(view::text(
            Key::named(&format!("{part}-label")),
            label,
            text_style(theme.type_scale.body, Weight::Regular, false, ink),
        ))
}

#[cfg(test)]
mod tests {
    use crate::island::state::{BASE_SURFACE_H, LIST_ROOM_SHARE};

    #[test]
    fn the_list_cap_is_the_page_lists_room() {
        assert_eq!((BASE_SURFACE_H * LIST_ROOM_SHARE).round(), super::LIST_CAP);
    }
}
