//! The vault list under a focused login field (BER-22): where the card goes over the page, its rows, and what a click on them asks. Native: the page neither draws nor sees it.

use std::mem::{discriminant, Discriminant};

use berilo_engine::bridge::FieldRect;
use berilo_vault_io::{
    focus::{CodeRow, FocusClick, FocusPage, FocusShown},
    menu::RowShown,
};
use celestina_app::{controls::ImageHandle, scroll_area, Key, Rect, ScrollState, TickCx, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};
use url::Url;

use crate::{
    kit::{centred, glyph, line, liquid_card, text_style},
    vault_menu,
};
use berilo_copy as copy;
use berilo_settings_ui as prefs_ui;

// The preview's measures (variant A); token candidates.
pub const WIDTH: f32 = 320.0;
/// Between the field and the card.
const FROM_FIELD: f32 = 10.0;
const PADDING: f32 = 8.0;
const GAP: f32 = 2.0;
const HEAD: f32 = 28.0;
const ROW: f32 = 44.0;
const DIVIDER: f32 = 9.0;
const SIDE: f32 = 10.0;
const ICON_BOX: f32 = 24.0;
const SITE_ICON: f32 = 24.0;
const GLYPH: f32 = 18.0;
const CHIP: f32 = 20.0;
/// Accounts on show at once; the rest scroll.
const ROWS: usize = 5;
/// Taken for the first-fill line until the layout measures it.
const LINE: f32 = 72.0;

pub fn k_card() -> Key {
    Key::named("focus-list")
}

fn k_catcher() -> Key {
    Key::named("focus-list-catcher")
}

fn k_scroll() -> Key {
    Key::named("focus-list-rows")
}

fn k_row(at: usize) -> Key {
    Key::indexed("focus-list-row", at as u64)
}

fn k_unlock() -> Key {
    Key::named("focus-list-unlock")
}

fn k_search() -> Key {
    Key::named("focus-list-search")
}

/// What a click on `key` asks, when it is one of the choices `shown` offers.
pub fn clicked(key: Key, shown: &FocusShown) -> Option<FocusClick> {
    if key == k_unlock() {
        return Some(FocusClick::Unlock);
    }
    if key == k_search() {
        return Some(FocusClick::Search);
    }
    let rows = form(&shown.page).1;
    let at = (0..rows).find(|at| key == k_row(*at))?;
    Some(FocusClick::Row(at))
}

/// The card's top left corner in a page area of `page` px: under the field,
/// left edges aligned; over it when it does not fit; always inside the area.
pub fn place(rect: FieldRect, page: (f32, f32), width: f32, height: f32) -> (f32, f32) {
    let right = (page.0 - width).max(0.0);
    let x = (rect.x() * page.0).clamp(0.0, right);
    let top = rect.y() * page.1;
    let under = (rect.y() + rect.h()) * page.1 + FROM_FIELD;
    let over = top - FROM_FIELD - height;
    let last = (page.1 - height).max(0.0);
    let y = if under <= last || over < 0.0 {
        under.min(last)
    } else {
        over
    };
    (x, y)
}

/// The card's width in a page area of `page` px at `scale` of the text.
fn width(page: (f32, f32), scale: f32) -> f32 {
    (WIDTH * scale).min(page.0)
}

/// The page of the tab the field is in, and the icon the tab already has.
#[derive(Clone, Copy)]
pub struct TabSite<'a> {
    pub url: &'a str,
    pub icon: ImageHandle,
}

impl TabSite<'_> {
    /// The icon, when the tab's page is of the field's `host`: a frame of
    /// another site never wears it.
    pub(crate) fn of(self, host: &str) -> Option<ImageHandle> {
        let url = Url::parse(self.url).ok()?;
        (url.host_str() == Some(host)).then_some(self.icon)
    }
}

/// What decides the card's height, so a change of it is a new card.
type Form = (Discriminant<FocusPage>, usize);

fn form(page: &FocusPage) -> Form {
    let rows = match page {
        FocusPage::Accounts(rows) => rows.len(),
        FocusPage::Codes(rows) => rows.len(),
        FocusPage::Confirm(_) => 1,
        _ => 0,
    };
    (discriminant(page), rows)
}

fn stacked(rows: usize) -> f32 {
    rows as f32 * (ROW + GAP) - GAP
}

/// The height of the rows that scroll, in a page area `room` px tall.
fn rows_height(page: &FocusPage, room: f32) -> f32 {
    let (rows, below) = match page {
        FocusPage::Accounts(rows) => (rows.len(), 2.0 * GAP + DIVIDER + ROW),
        FocusPage::Codes(rows) => (rows.len(), 0.0),
        _ => return 0.0,
    };
    let left = room - 2.0 * PADDING - HEAD - GAP - below;
    stacked(rows.min(ROWS)).min(left).max(0.0)
}

/// One window's card between frames.
#[derive(Default)]
pub struct State {
    /// The page area's size at the last layout.
    page: (f32, f32),
    scroll: ScrollState,
    selected: Option<usize>,
    /// The form the last tick asked a frame of.
    asked: Option<Form>,
    /// The form and place the person sees.
    seen: Option<(Form, Rect)>,
}

impl State {
    /// Takes the page area's size; `true` when it changed.
    pub fn set_page(&mut self, page: (f32, f32)) -> bool {
        let changed = self.page != page;
        self.page = page;
        changed
    }

    /// No list in this window.
    pub fn clear(&mut self) {
        *self = Self {
            page: self.page,
            ..Self::default()
        };
    }

    /// A scroll over `key`; `true` when it was the card's.
    pub fn wheel(&mut self, key: Key, shown: &FocusShown, dy: f32) -> bool {
        let ours = clicked(key, shown).is_some()
            || key == k_catcher()
            || key == celestina_app::wheel_key(k_scroll());
        if ours {
            self.scroll.wheel(dy);
        }
        ours
    }

    /// Reads the last layout. `true` when the card appeared, moved or changed
    /// its rows: it was not where the person aimed until now.
    pub fn tick(&mut self, shown: &FocusShown, cx: &mut TickCx<'_>) -> bool {
        if shown.page == FocusPage::Loading {
            return false;
        }
        let form = form(&shown.page);
        let rect = cx.rect_of(k_card());
        // The layout is the one before this form until the next frame.
        let Some(rect) = rect.filter(|_| self.asked == Some(form)) else {
            self.asked = Some(form);
            cx.redraw();
            return false;
        };
        if let FocusPage::Accounts(rows) = &shown.page {
            let moved = shown.selected != self.selected;
            if let Some(at) = shown.selected.filter(|at| moved && *at < rows.len()) {
                let top = at as f32 * (ROW + GAP);
                self.scroll.scroll_to_show(top, top + ROW);
            }
        }
        self.selected = shown.selected;
        self.scroll.follow(k_scroll(), cx);
        let now = Some((form, rect));
        let moved = self.seen != now;
        if moved {
            self.seen = now;
            cx.redraw();
        }
        moved
    }

    fn height(&self, page: &FocusPage) -> f32 {
        if let Some((_, rect)) = self.seen.filter(|(seen, _)| *seen == form(page)) {
            return rect.h;
        }
        let body = match page {
            FocusPage::Accounts(_) => rows_height(page, self.page.1) + 2.0 * GAP + DIVIDER + ROW,
            FocusPage::Codes(_) => rows_height(page, self.page.1),
            FocusPage::Confirm(_) => LINE,
            FocusPage::Empty => ROW + GAP + ROW,
            _ => ROW,
        };
        2.0 * PADDING + HEAD + GAP + body
    }

    /// The card under the field at `rect`; none while the vault is read.
    pub fn view(
        &self,
        shown: &FocusShown,
        rect: FieldRect,
        icons: &vault_menu::State,
        tab: Option<TabSite<'_>>,
        cx: &ViewCx<'_>,
    ) -> Option<View> {
        if shown.page == FocusPage::Loading || self.page.0 <= 0.0 {
            return None;
        }
        let width = width(self.page, cx.text_scale);
        let at = place(rect, self.page, width, self.height(&shown.page));
        // Between the row's icon and its chip.
        let room = (width - 2.0 * (PADDING + SIDE + SIDE) - ICON_BOX - CHIP).max(0.0);
        let chosen = |at| shown.selected == Some(at);
        let site = tab.and_then(|tab| tab.of(&shown.host));
        let mut card = liquid_card(view::col(k_card()), k_catcher(), cx)
            .padding(PADDING)
            .gap(GAP)
            .width(width)
            .fades_in()
            .absolute(at.0, at.1)
            .child(head(&shown.host, width, cx));
        let search = |at| {
            let words = title(copy::FOCUS_SEARCH, room, cx);
            row(k_search(), lead("search"), vec![words], chosen(at), cx)
        };
        match &shown.page {
            FocusPage::Loading => {}
            FocusPage::Accounts(rows) => {
                let all = rows.iter().enumerate().map(|(i, account)| {
                    let mut words = vec![title(account.name.as_str(), room, cx)];
                    if let Some(user) = &account.user {
                        words.push(sub(user.as_str(), room, cx));
                    }
                    row(
                        k_row(i),
                        account_icon(account, icons, site),
                        words,
                        chosen(i),
                        cx,
                    )
                });
                card = card
                    .child(self.rows(&shown.page, all.collect()))
                    .child(divider())
                    .child(search(rows.len()));
            }
            FocusPage::Codes(rows) => {
                let all = rows
                    .iter()
                    .enumerate()
                    .map(|(i, code)| code_row(i, code, room, chosen(i), cx));
                card = card.child(self.rows(&shown.page, all.collect()));
            }
            FocusPage::Confirm(text) => {
                let words = view::text(
                    Key::named("focus-list-line"),
                    text.as_str(),
                    text_style(
                        cx.theme.type_scale.row_secondary,
                        Weight::Regular,
                        Role::TextHi,
                    ),
                )
                .max_width(room)
                .wrap();
                card = card.child(
                    row(k_row(0), lead("key"), vec![words], chosen(0), cx)
                        .padding_xy(SIDE, PADDING),
                );
            }
            FocusPage::Locked { own } => {
                let mut words = vec![title(copy::FOCUS_UNLOCK, room, cx)];
                if *own {
                    words.push(sub(copy::FOCUS_UNLOCK_OWN, room, cx));
                }
                card = card.child(row(k_unlock(), lead("lock"), words, chosen(0), cx));
            }
            FocusPage::Empty => {
                card = card
                    .child(note(vec![sub(copy::FOCUS_EMPTY, width, cx)]))
                    .child(search(0));
            }
            FocusPage::Sharing => {
                card = card.child(note(vec![
                    lead("eye-off"),
                    view::col(Key::named("focus-list-sharing"))
                        .child(title(copy::FOCUS_SHARING, room + CHIP, cx))
                        .child(sub(copy::FOCUS_SHARING_HINT, room + CHIP, cx)),
                ]));
            }
        }
        Some(card)
    }

    fn rows(&self, page: &FocusPage, rows: Vec<View>) -> View {
        let list = view::col(Key::named("focus-list-all"))
            .gap(GAP)
            .children(rows);
        scroll_area(
            k_scroll(),
            &self.scroll,
            rows_height(page, self.page.1),
            list,
        )
    }
}

fn head(host: &str, width: f32, cx: &ViewCx<'_>) -> View {
    centred(view::row(Key::named("focus-list-head")))
        .height(HEAD)
        .padding_xy(SIDE, 0.0)
        .gap(PADDING)
        .child(glyph(
            Key::named("focus-list-key"),
            "key",
            14.0,
            Role::TextFaint,
        ))
        .child(line(
            Key::named("focus-list-host"),
            &copy::focus_head(host),
            (width - 2.0 * (PADDING + SIDE) - 20.0).max(0.0),
            cx.theme.type_scale.caption,
            Weight::Semibold,
            Role::TextFaint,
        ))
}

fn divider() -> View {
    view::row(Key::named("focus-list-divider"))
        .height(1.0)
        .margin(4.0, 8.0, 4.0, 8.0) // style: allow the preview's rule
        .fill(Role::Divider)
}

fn title(text: &str, room: f32, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_secondary;
    let key = Key::named("focus-list-title");
    line(key, text, room, size, Weight::Regular, Role::TextHi)
}

fn sub(text: &str, room: f32, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.caption;
    let key = Key::named("focus-list-sub");
    line(key, text, room, size, Weight::Regular, Role::TextFaint)
}

/// A line that is no choice.
fn note(children: Vec<View>) -> View {
    centred(view::row(Key::named("focus-list-note")))
        .height(ROW)
        .padding_xy(SIDE, 0.0)
        .gap(SIDE)
        .children(children)
}

/// The box at a row's left, `side` px wide, the same for every kind of row.
fn boxed(child: View, side: f32) -> View {
    let mut held = centred(view::row(Key::named("focus-list-lead")))
        .size(side, side)
        .child(child);
    held.style.justify_content = taffy::JustifyContent::CENTER;
    held.style.flex_shrink = 0.0;
    held
}

fn lead(icon: &'static str) -> View {
    let key = Key::named("focus-list-icon");
    boxed(glyph(key, icon, GLYPH, Role::TextLo), ICON_BOX)
}

/// The site's icon when Berilo already has it (the vault's in memory, else
/// the tab's own), else the account's letter. Nothing is asked for.
fn account_icon(row: &RowShown, icons: &vault_menu::State, site: Option<ImageHandle>) -> View {
    let image = icons.icon(row.icon.as_deref()).or(site);
    site_tile(image, row.name.as_str(), SITE_ICON)
}

/// A site's `image`, `side` px wide, else the first letter of `name`.
pub(crate) fn site_tile(image: Option<ImageHandle>, name: &str, side: f32) -> View {
    if let Some(image) = image {
        let key = Key::named("focus-list-site");
        let picture = view::picture(key, image.id, image.size, side / 4.0);
        return boxed(picture.size(side, side), side);
    }
    let letter = name.chars().find(|c| c.is_alphanumeric());
    let letter: String = letter.into_iter().flat_map(char::to_uppercase).collect();
    boxed(
        view::text(
            Key::named("focus-list-letter"),
            &letter,
            text_style(14.0, Weight::Semibold, Role::TextHi),
        ),
        side,
    )
    .radius(8.0) // style: allow the preview's tile
    .fill(Role::ControlFill)
}

/// `481293` as `481 293`.
fn grouped(code: &str) -> String {
    let mut out = String::with_capacity(code.len() + code.len() / 3);
    for (i, digit) in code.chars().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(' ');
        }
        out.push(digit);
    }
    out
}

fn code_row(at: usize, code: &CodeRow, room: f32, chosen: bool, cx: &ViewCx<'_>) -> View {
    let digits = code.code.as_ref().map(|code| grouped(code.as_str()));
    let name = copy::focus_code(code.name.as_str(), digits.as_deref());
    let mut words = vec![title(&name, room, cx)];
    if digits.is_some() {
        words.push(sub(&copy::focus_left(code.left), room, cx));
    }
    row(k_row(at), lead("clock-arrow-up"), words, chosen, cx)
}

/// A choice: its icon, its words and, while it is the selected one, the key
/// that takes it.
fn row(key: Key, lead: View, words: Vec<View>, chosen: bool, cx: &ViewCx<'_>) -> View {
    let mut row = centred(view::row(key))
        .radius(cx.theme.radius_button)
        .padding_xy(SIDE, 0.0)
        .gap(SIDE)
        .interactive()
        .child(lead)
        .child(
            view::col(Key::named("focus-list-words"))
                .grow()
                .min_width(0.0)
                .children(words),
        );
    row.style.flex_shrink = 0.0;
    row.style.min_size.height = taffy::LengthPercentageAuto::length(ROW);
    if !chosen {
        return row;
    }
    let mut chip = centred(view::row(Key::named("focus-list-enter")))
        .size(CHIP, CHIP)
        .radius(5.0) // style: allow the preview's key cap
        .stroke(Role::DividerStrong)
        .child(glyph(
            Key::named("focus-list-enter-icon"),
            "corner-down-left",
            12.0,
            Role::TextLo,
        ));
    chip.style.justify_content = taffy::JustifyContent::CENTER;
    chip.style.flex_shrink = 0.0;
    prefs_ui::current(row.child(chip), cx.theme.radius_button)
}

#[cfg(test)]
mod tests;
