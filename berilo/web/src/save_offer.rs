//! The card that offers to save the account of a sign-up (BER-24): what it says, where it sits over the page, and what a click on it answers. Native: the page neither draws nor sees it.

use berilo_engine::ViewId;
use berilo_vault_io::save_offer::{OfferClick, OfferPage, OfferShown};
use celestina_app::{
    controls::{button, ButtonKind, ImageHandle},
    Key, Rect, TickCx, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use crate::{
    focus_list::{site_tile, TabSite},
    hover::sanitise,
    kit::{centred, line, liquid_card},
};
use berilo_copy as copy;

/// The preview's width (variant A), scaled as the text is.
pub const WIDTH: f32 = 360.0;
/// Between the card and the page area's edges.
const MARGIN: f32 = 12.0;
const PADDING: f32 = 8.0;
const GAP: f32 = 12.0;
const SITE_ICON: f32 = 28.0;
/// The line that never asks again.
const LINE: f32 = 36.0;

pub fn k_card() -> Key {
    Key::named("save-offer")
}

fn k_catcher() -> Key {
    Key::named("save-offer-catcher")
}

pub fn k_save() -> Key {
    Key::named("save-offer-save")
}

pub fn k_not_now() -> Key {
    Key::named("save-offer-not-now")
}

pub fn k_never() -> Key {
    Key::named("save-offer-never")
}

/// What a click on `key` answers.
pub fn clicked(key: Key) -> Option<OfferClick> {
    [
        (k_save(), OfferClick::Save),
        (k_not_now(), OfferClick::NotNow),
        (k_never(), OfferClick::NeverHere),
    ]
    .into_iter()
    .find_map(|(k, click)| (k == key).then_some(click))
}

/// Whether `key` is the card's own ground.
pub fn is_ground(key: Key) -> bool {
    key == k_catcher() || key == k_card()
}

/// One window's card between frames.
#[derive(Default)]
pub struct State {
    /// The page area's width at the last layout.
    page: f32,
    /// The card the last tick asked a frame of.
    asked: Option<Card>,
    /// The card the person sees, and where.
    seen: Option<(Card, Rect)>,
}

/// One tab's card in one of its states: a change of either is a new card.
type Card = (ViewId, OfferPage);

fn card_of(shown: &OfferShown) -> Card {
    (shown.view, shown.page)
}

impl State {
    /// Takes the page area's width; `true` when it changed.
    pub fn set_page(&mut self, page: f32) -> bool {
        std::mem::replace(&mut self.page, page) != page
    }

    pub fn page(&self) -> f32 {
        self.page
    }

    /// Whether the last layout had the card.
    pub fn up(&self) -> bool {
        self.seen.is_some()
    }

    /// No card in this window.
    pub fn clear(&mut self) {
        self.asked = None;
        self.seen = None;
    }

    /// Whether the person can see `shown`: a click before that was aimed at
    /// something else.
    pub fn seen(&self, shown: &OfferShown) -> bool {
        self.seen.is_some_and(|(seen, _)| seen == card_of(shown))
    }

    /// Reads the last layout. `true` when the card appeared, moved, changed
    /// what it asks or is another tab's.
    pub fn tick(&mut self, shown: &OfferShown, cx: &mut TickCx<'_>) -> bool {
        let card = card_of(shown);
        let now = cx.rect_of(k_card()).map(|rect| (card, rect));
        let moved = self.seen != now;
        // One frame for each card: a page area with no room shows none.
        let asks = self.asked.replace(card) != Some(card);
        if moved || asks {
            self.seen = now;
            cx.redraw();
        }
        moved && now.is_some()
    }
}

/// The card, at the top right of a page area `page` px wide.
pub fn view(shown: &OfferShown, tab: Option<TabSite<'_>>, page: f32, cx: &ViewCx<'_>) -> View {
    let width = (WIDTH * cx.text_scale).min(page - 2.0 * MARGIN).max(0.0);
    let inner = (width - 4.0 * PADDING).max(0.0);
    let title = match shown.page {
        OfferPage::Ask | OfferPage::Busy => copy::OFFER_ASK,
        OfferPage::Failed => copy::OFFER_FAILED,
        OfferPage::Saved => copy::OFFER_SAVED,
        OfferPage::Known => copy::OFFER_KNOWN,
    };
    let scale = &cx.theme.type_scale;
    let title = line(
        Key::named("save-offer-title"),
        title,
        inner,
        scale.title,
        Weight::Semibold,
        Role::TextHi,
    );
    let mut card = liquid_card(view::col(k_card()), k_catcher(), cx)
        .padding(PADDING)
        .width(width)
        .fades_in()
        .absolute((page - MARGIN - width).max(0.0), MARGIN)
        .child(
            view::row(Key::named("save-offer-head"))
                .padding(PADDING)
                .child(title),
        )
        .child(account(
            shown,
            tab.and_then(|tab| tab.of(&shown.host)),
            inner,
            cx,
        ));
    let asks = matches!(shown.page, OfferPage::Ask | OfferPage::Failed);
    if asks || shown.page == OfferPage::Busy {
        card = card
            .child(answers(shown.page, asks, cx))
            .child(never(asks, inner, cx));
    }
    card
}

/// The site's logo, its name and the user, both cut to one line. The page
/// wrote the user: nothing in it turns or hides the rest.
fn account(shown: &OfferShown, icon: Option<ImageHandle>, inner: f32, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let room = (inner - SITE_ICON - GAP).max(0.0);
    let name = sanitise(&shown.name);
    let user = sanitise(shown.user.as_str());
    let user = if user.is_empty() {
        copy::OFFER_NO_USER
    } else {
        &user
    };
    centred(view::row(Key::named("save-offer-account")))
        .padding(PADDING)
        .gap(GAP)
        .child(site_tile(icon, &name, SITE_ICON))
        .child(
            view::col(Key::named("save-offer-words"))
                .grow()
                .min_width(0.0)
                .child(line(
                    Key::named("save-offer-name"),
                    &name,
                    room,
                    scale.row_secondary,
                    Weight::Semibold,
                    Role::TextHi,
                ))
                .child(line(
                    Key::named("save-offer-user"),
                    user,
                    room,
                    scale.caption,
                    Weight::Regular,
                    Role::TextLo,
                )),
        )
}

fn answers(page: OfferPage, live: bool, cx: &ViewCx<'_>) -> View {
    let save = if page == OfferPage::Failed {
        copy::OFFER_RETRY
    } else {
        copy::OFFER_SAVE
    };
    let not_now = copy::OFFER_NOT_NOW;
    let mut row = centred(view::row(Key::named("save-offer-answers")))
        .padding(PADDING)
        .gap(PADDING)
        .child(button(k_not_now(), not_now, ButtonKind::Normal, live, cx))
        .child(button(k_save(), save, ButtonKind::Main, live, cx));
    row.style.justify_content = taffy::JustifyContent::FLEX_END;
    row
}

fn never(live: bool, inner: f32, cx: &ViewCx<'_>) -> View {
    let ink = if live { Role::TextHi } else { Role::TextFaint };
    let mut row = centred(view::row(k_never()))
        .height(LINE)
        .radius(cx.theme.radius_button)
        .child(line(
            Key::named("save-offer-never-text"),
            copy::OFFER_NEVER,
            inner,
            cx.theme.type_scale.row_secondary,
            Weight::Semibold,
            ink,
        ));
    row.style.justify_content = taffy::JustifyContent::CENTER;
    if live {
        row.interactive()
    } else {
        row
    }
}

#[cfg(test)]
mod tests;
