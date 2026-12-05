//! The session menu's views: the list of rows and the list with one
//! dangerous row replaced by its confirmation card, the step that lists the
//! pending updates (CEL-I-043), and the sizes all three take.

use celestina_paint::{Role, Theme, Weight};
use celestina_shell::updates::{self, Origin, Package, Snapshot};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto};

use super::{Mode, SessionAction, MENU_W, UPDATES_W};
use crate::{
    copy,
    island::{
        state::BASE_SURFACE_H,
        view::{back_control, button_filled, centred, text_style, BUTTON_H},
    },
    pieces::session,
    sheet::{
        geometry,
        subtitle::{self, subtitle, SUBTITLE_H},
    },
};

/// A row's icon, logical px.
const ICON: f32 = 18.0;
/// The divider's thickness, logical px.
const DIVIDER_H: f32 = 1.0;
/// A package row's icon box, logical px (a page row's).
const GLYPH_BOX: f32 = 24.0;
/// The terminal button's glyph, logical px.
const TERMINAL_ICON: f32 = 16.0;

/// The menu card.
#[must_use]
pub fn menu_key() -> Key {
    Key::named("session-menu")
}

/// The divider after Suspender (with its margins).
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

/// The step's accent button, which opens the terminal to update.
#[must_use]
pub fn terminal_key() -> Key {
    Key::named("session-updates-terminal")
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

/// What the views read of the updates: the snapshot, the wall clock at the
/// time the view was built (for the ages) and how far the list is scrolled.
#[derive(Clone, Copy, Debug)]
pub struct UpdatesCx<'a> {
    pub snapshot: &'a Snapshot,
    pub now_unix: u64,
    pub scroll: f32,
}

impl UpdatesCx<'static> {
    /// Nothing pending.
    #[must_use]
    pub fn none() -> UpdatesCx<'static> {
        UpdatesCx {
            snapshot: &crate::pieces::NO_UPDATES,
            now_unix: 0,
            scroll: 0.0,
        }
    }
}

/// What the updates row adds to the list: the row and its divider.
#[must_use]
pub fn updates_row_extra(theme: &Theme, snapshot: &Snapshot) -> f32 {
    if row_kind(snapshot).is_some() {
        theme.row_height + DIVIDER_H + 2.0 * theme.spacing.xs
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

/// The step's size for `snapshot`.
#[must_use]
pub fn step_size_of(theme: &Theme, snapshot: &Snapshot) -> (f32, f32) {
    step_size(theme, snapshot.count(), snapshot.has_error())
}

/// The width the question wraps at.
#[must_use]
pub fn question_width(theme: &Theme) -> f32 {
    MENU_W - 2.0 * theme.spacing.sm - 2.0 * theme.spacing.md
}

/// The list's size: the subtitle, five rows, the divider (with its margins)
/// and the body's padding (`xs` on top, `sm` below and at the sides).
#[must_use]
pub fn list_size(theme: &Theme) -> (f32, f32) {
    (
        MENU_W,
        SUBTITLE_H
            + 5.0 * theme.row_height
            + DIVIDER_H
            + 2.0 * theme.spacing.xs
            + theme.spacing.xs
            + theme.spacing.sm,
    )
}

/// The confirmation card's height for a question `question_h` tall.
#[must_use]
pub fn card_height(theme: &Theme, question_h: f32) -> f32 {
    2.0 * theme.spacing.md + question_h.max(question_min_h(theme)) + theme.spacing.sm + BUTTON_H
}

/// The least height the question takes: enough that the card's buttons start
/// below the row the card replaced, so a second click of a double-click on
/// that row lands on the question, never on the action.
#[must_use]
pub fn question_min_h(theme: &Theme) -> f32 {
    theme.row_height - theme.spacing.md - theme.spacing.sm
}

/// The menu's size with a confirmation card for a question `question_h`
/// tall: the list with one row given over to the card.
#[must_use]
pub fn confirm_size(theme: &Theme, question_h: f32) -> (f32, f32) {
    let (w, h) = list_size(theme);
    (w, h - theme.row_height + card_height(theme, question_h))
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
    if mode == Mode::Updates {
        return step(theme, up);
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
    card = card.child(subtitle(theme, &session::face(), copy::PIECE_SESSION, None));
    if let Some(kind) = row_kind(up.snapshot) {
        card = card
            .child(updates_row(theme, kind, mode == Mode::List))
            .child(divider_keyed(theme, updates_divider_key()));
    }
    for action in SessionAction::ROWS {
        if mode == Mode::Confirm(action) {
            card = card.child(confirm(theme, action));
        } else {
            card = card.child(row(theme, action));
        }
        if action == SessionAction::Suspend {
            card = card.child(divider(theme));
        }
    }
    card
}

fn row(theme: &Theme, action: SessionAction) -> View {
    centred(view::row(action.key()))
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .radius(theme.radius_button)
        .interactive()
        .focusable()
        .child(view::icon(Key::named("session-icon"), action.icon(), ICON).tint(Role::TextHi))
        .child(
            view::text(
                Key::named("session-label"),
                action.label(),
                text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi),
            )
            .grow(),
        )
}

fn divider(theme: &Theme) -> View {
    divider_keyed(theme, divider_key())
}

fn divider_keyed(theme: &Theme, key: Key) -> View {
    view::col(key).padding_xy(0.0, theme.spacing.xs).child(
        view::row(Key::named("session-divider-line"))
            .height(DIVIDER_H)
            .fill(Role::Divider),
    )
}

fn confirm(theme: &Theme, action: SessionAction) -> View {
    let ask = action.ask().unwrap_or_default();
    let mut actions = view::row(Key::named("session-actions")).gap(theme.spacing.xs);
    actions.style.justify_content = JustifyContent::FLEX_END;
    let actions = actions
        .child(button_filled(
            theme,
            cancel_key(),
            "session-cancel-label",
            copy::SESSION_CANCEL,
            Role::ControlFill,
            Role::TextHi,
        ))
        .child(button_filled(
            theme,
            do_key(),
            "session-do-label",
            action.label(),
            Role::Danger,
            Role::DangerInk,
        ));
    let mut question = view::text(
        ask_key(),
        ask,
        text_style(
            theme.type_scale.body,
            Weight::Regular,
            false,
            Role::DangerFillInk,
        ),
    )
    .max_width(question_width(theme));
    question.style.min_size.height = LengthPercentageAuto::length(question_min_h(theme));
    view::col(confirm_key())
        .fill(Role::DangerFill)
        .stroke(Role::DangerBorder)
        .radius(theme.radius_button)
        .padding(theme.spacing.md)
        .gap(theme.spacing.sm)
        .child(question)
        .child(actions)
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
        .radius(theme.radius_button);
    if active {
        row = row.interactive().focusable();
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
/// a clipped window and the footer with the button that updates.
fn step(theme: &Theme, up: &UpdatesCx<'_>) -> View {
    let snapshot = up.snapshot;
    let (w, h) = step_size_of(theme, snapshot);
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
        back_control(theme, back_key()),
        &title,
        false,
        None,
    ));
    if snapshot.has_error() {
        card = card.child(panel(theme, snapshot, up.now_unix));
    }
    if snapshot.count() > 0 || !snapshot.has_error() {
        card = card
            .child(label_line(theme, snapshot, up.now_unix))
            .child(list(theme, snapshot, up.scroll))
            .child(footer(theme));
    }
    card
}

/// The label line: the split of the count, and when it was checked.
fn label_line(theme: &Theme, snapshot: &Snapshot, now_unix: u64) -> View {
    let (repo, aur) = snapshot.split();
    let mut row = view::row(label_key()).height(LABEL_H).padding_sides(
        0.0,
        theme.spacing.md,
        theme.spacing.xs,
    );
    row.style.align_items = AlignItems::FLEX_END;
    row.style.flex_shrink = 0.0;
    row.child(
        view::text(
            Key::named("session-updates-split"),
            &copy::updates_split(repo, aur).to_uppercase(),
            text_style(
                theme.type_scale.mini,
                Weight::Regular,
                false,
                Role::TextFaint,
            ),
        )
        .grow(),
    )
    .children(snapshot.checked_at_unix.map(|at| {
        view::text(
            Key::named("session-updates-age"),
            &copy::updates_checked(updates::age_minutes(now_unix, at)),
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        )
    }))
}

/// The rows' window: [`list_height`] tall, clipped, holding only the rows
/// the scroll shows (a list of thousands stays a few dozen nodes).
fn list(theme: &Theme, snapshot: &Snapshot, scroll: f32) -> View {
    let rows = snapshot.count();
    let step = theme.row_height;
    let first = ((scroll / step).floor().max(0.0) as usize).min(rows);
    let shown = (LIST_CAP / step).ceil() as usize + 1;
    let last = (first + shown).min(rows);
    let mut inner = view::col(Key::named("session-updates-rows"));
    inner.style.flex_shrink = 0.0;
    inner.style.margin.top = LengthPercentageAuto::length(first as f32 * step - scroll);
    let inner = inner.children(
        snapshot.packages[first..last]
            .iter()
            .enumerate()
            .map(|(at, package)| package_row(theme, first + at, package)),
    );
    let mut window = view::col(list_key())
        .height(list_height(theme, rows, snapshot.has_error()))
        .clip()
        .child(inner);
    window.style.flex_shrink = 0.0;
    window
}

/// One pending update: its name, `from -> to` under it, its origin at the
/// right.
fn package_row(theme: &Theme, i: usize, package: &Package) -> View {
    let (origin, ink) = match package.origin {
        Origin::Repo => (copy::UPDATES_OFFICIAL, Role::TextFaint),
        Origin::Aur => (copy::UPDATES_AUR, Role::Warning),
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
    // The texts give way to the origin: they may shrink to nothing and are
    // clipped (the toolkit's cut to an ellipsis needs a measure the view
    // does not have), so a long name or version never pushes it out.
    let mut texts = view::col(package_part_key("texts", i))
        .grow()
        .clip()
        .child(view::text(
            package_part_key("name", i),
            &package.name,
            text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi),
        ))
        .child(caption(
            "versions",
            &copy::updates_versions(&package.from, &package.to),
            true,
            Role::TextLo,
        ));
    texts.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut origin = caption("origin", origin, false, ink);
    origin.style.flex_shrink = 0.0;
    centred(view::row(package_key(i)))
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .radius(theme.radius_md)
        .child(glyph)
        .child(texts)
        .child(origin)
}

/// The panel above the list when the last check failed: what happened, when
/// it was tried, and the button that tries again.
fn panel(theme: &Theme, snapshot: &Snapshot, now_unix: u64) -> View {
    let minutes = snapshot
        .failed_at_unix
        .map_or(0, |at| updates::age_minutes(now_unix, at));
    let texts = view::col(Key::named("session-updates-panel-texts"))
        .grow()
        .child(view::text(
            Key::named("session-updates-panel-title"),
            copy::UPDATES_OFFLINE,
            text_style(
                theme.type_scale.body,
                Weight::Regular,
                false,
                Role::DangerFillInk,
            ),
        ))
        .child(view::text(
            Key::named("session-updates-panel-detail"),
            &copy::updates_last_try(minutes),
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::DangerFillInk,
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
            Role::TextHi,
        ));
    let mut margin = view::col(Key::named("session-updates-panel-margin")).padding_sides(
        theme.spacing.xs,
        0.0,
        theme.spacing.xs,
    );
    margin.style.flex_shrink = 0.0;
    margin.child(card)
}

/// The footer: the accent button that opens the terminal to update.
fn footer(theme: &Theme) -> View {
    let mut foot =
        view::row(Key::named("session-updates-footer")).padding_sides(theme.spacing.sm, 0.0, 0.0);
    foot.style.justify_content = JustifyContent::FLEX_END;
    foot.style.flex_shrink = 0.0;
    foot.child(
        centred(view::row(terminal_key()))
            .height(BUTTON_H)
            .padding_xy(theme.spacing.md, 0.0)
            .gap(theme.spacing.sm)
            .radius(theme.radius_button)
            .fill(Role::Accent)
            .interactive()
            .focusable()
            .child(
                view::icon(
                    Key::named("session-updates-terminal-icon"),
                    "terminal",
                    TERMINAL_ICON,
                )
                .tint(Role::AccentInk),
            )
            .child(view::text(
                Key::named("session-updates-terminal-label"),
                copy::UPDATES_IN_TERMINAL,
                text_style(
                    theme.type_scale.body,
                    Weight::Regular,
                    false,
                    Role::AccentInk,
                ),
            )),
    )
}

#[cfg(test)]
mod tests {
    use crate::island::state::{BASE_SURFACE_H, LIST_ROOM_SHARE};

    #[test]
    fn the_list_cap_is_the_page_lists_room() {
        assert_eq!((BASE_SURFACE_H * LIST_ROOM_SHARE).round(), super::LIST_CAP);
    }
}
