//! The shield's card: blocking on the site, what came of its cookie notice and how its pages are darkened; and the shield button with its failure dot.

use berilo_engine::consent::Notice;
use celestina_app::{
    controls::{button, check_capsule, icon_button, spinner_of, ButtonKind, Label},
    Key, Rect, ViewCx,
};
use celestina_app_kit::scroll::{scroll_area, wheel_key, Follow, ScrollState};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{
    address::k_shield,
    centred, floating_card, glyph, line,
    safety::{k_panel, Panel},
    text_style, Effect, Ui,
};
use crate::{copy, dark::SiteDark, guard::ShieldInfo, web::kit::BUTTON};

/// The approved preview's measures.
const WIDTH: f32 = 340.0;
const ICON: f32 = 18.0;
const DOT: f32 = 8.0;
const DOT_INSET: f32 = 3.0;
/// A dark choice's row; token candidate.
const ROW: f32 = 28.0;
/// The card scrolls in a window lower than this: with a failed notice and the
/// largest text it would not fit.
const LOW: f32 = 560.0;

const DARK: [(&str, &str, Option<SiteDark>); 4] = [
    (copy::SHIELD_BY_SETTING, "settings", None),
    (copy::SHIELD_DARK, "moon", Some(SiteDark::Dark)),
    (copy::SHIELD_DIMMED, "circle", Some(SiteDark::Dimmed)),
    (copy::SHIELD_ORIGINAL, "sun", Some(SiteDark::Original)),
];

pub fn k_blocking() -> Key {
    Key::named("shield-blocking")
}
pub fn k_dark(i: usize) -> Key {
    Key::indexed("shield-dark", i as u64)
}
fn k_scroll() -> Key {
    Key::named("shield-scroll")
}
fn k_body() -> Key {
    Key::named("shield-body")
}
pub fn k_not_here() -> Key {
    Key::named("shield-cookies-not-here")
}
pub fn k_clear() -> Key {
    Key::named("shield-cookies-clear")
}

/// What came of the cookie notice of the page in front, and the site it is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cookies {
    /// A registrable domain.
    pub site: String,
    pub notice: Notice,
}

/// What the card keeps beside the guard's [`ShieldInfo`].
#[derive(Default)]
pub(crate) struct State {
    pub(crate) cookies: Option<Cookies>,
    /// Where the button was last laid out.
    pub(crate) at: Option<Rect>,
    /// How tall the content was last laid out.
    body: Option<f32>,
    scroll: ScrollState,
}

/// What a state of the notice says and offers.
struct Said {
    icon: &'static str,
    role: Role,
    title: &'static str,
    text: &'static str,
    clear: bool,
    not_here: bool,
}

/// `None` while it runs: a spinner and a line say that.
fn said(notice: Notice) -> Option<Said> {
    let (icon, role, (title, text), clear, not_here) = match notice {
        Notice::Rejecting => return None,
        Notice::Rejected => ("check", Role::Success, copy::COOKIES_REJECTED, false, false),
        Notice::NotChecked => ("info", Role::TextLo, copy::COOKIES_NOT_CHECKED, false, true),
        Notice::Failed { accepted } => {
            let text = if accepted {
                copy::COOKIES_ACCEPTED_TEXT
            } else {
                copy::COOKIES_REFUSED_TEXT
            };
            let words = (copy::COOKIES_FAILED, text);
            ("circle-alert", Role::Warning, words, accepted, true)
        }
        Notice::PayOrAccept => (
            "circle-alert",
            Role::Warning,
            copy::COOKIES_PAY,
            false,
            false,
        ),
    };
    Some(Said {
        icon,
        role,
        title,
        text,
        clear,
        not_here,
    })
}

impl Ui {
    /// What came of the cookie notice of the page in front. True when the
    /// view changed.
    pub fn set_cookies(&mut self, cookies: Option<Cookies>) -> bool {
        let changed = self.safety.card.cookies != cookies;
        self.safety.card.cookies = cookies;
        changed
    }

    /// Reads the last layout: where the button is, for the card to hang under
    /// it, and how much of the card there is to scroll.
    pub fn shield_tick(&mut self, cx: &mut impl Follow) {
        let open = self.safety.panel == Some(Panel::Shield);
        let card = &mut self.safety.card;
        let at = cx.rect_of(k_shield());
        let mut moved = std::mem::replace(&mut card.at, at) != at;
        if open {
            card.scroll.follow(k_scroll(), cx);
            let body = cx.rect_of(k_body()).map(|rect| rect.h);
            moved |= std::mem::replace(&mut card.body, body) != body;
        }
        if open && moved {
            cx.redraw();
        }
    }

    /// A wheel over `key`; `true` when it was the card's.
    pub(crate) fn shield_wheel(&mut self, key: Key, dy: f32) -> bool {
        let ours = self.safety.panel == Some(Panel::Shield)
            && ([wheel_key(k_scroll()), k_blocking(), k_clear(), k_not_here()].contains(&key)
                || (0..DARK.len()).any(|i| key == k_dark(i)));
        if ours {
            self.safety.card.scroll.wheel(dy);
        }
        ours
    }

    /// Puts the card up with the keyboard in it.
    pub(crate) fn open_shield(&mut self) -> Vec<Effect> {
        self.safety.panel = Some(Panel::Shield);
        self.safety.card.scroll = ScrollState::default();
        self.safety.card.body = None;
        let info = self.safety.shield.is_some();
        let first = if info && self.settings.values.blocker {
            k_blocking()
        } else {
            k_dark(0)
        };
        Vec::from_iter(info.then_some(Effect::FocusKey(first)))
    }

    /// A click on one of the card's controls, or on the capsule that leads
    /// to it.
    pub(crate) fn shield_click(&mut self, key: Key) -> Option<Vec<Effect>> {
        if key == k_shield() {
            if self.safety.panel == Some(Panel::Shield) {
                return Some(self.toggle_panel(Panel::Shield));
            }
            return Some(self.open_shield());
        }
        if key == crate::web::cookie_capsule::k_see() {
            self.web.cookies.close();
            return Some(self.open_shield());
        }
        let info = self.safety.shield.as_ref()?;
        if key == k_blocking() {
            return Some(vec![Effect::BlockingOff(!info.blocking_off)]);
        }
        if let Some(i) = (0..DARK.len()).find(|i| key == k_dark(*i)) {
            return Some(vec![Effect::Dark(DARK[i].2)]);
        }
        let cookies = self.safety.card.cookies.as_ref()?;
        let site = cookies.site.clone();
        match said(cookies.notice)? {
            said if said.clear && key == k_clear() => Some(vec![Effect::ClearSite(site)]),
            said if said.not_here && key == k_not_here() => Some(vec![Effect::CookiesByHand(site)]),
            _ => None,
        }
    }
}

/// The blocker's shield, with a dot while the page's notice was not rejected.
pub(super) fn shield_button(ui: &Ui, cx: &ViewCx<'_>) -> View {
    let failed = matches!(
        ui.safety.card.cookies,
        Some(Cookies {
            notice: Notice::Failed { .. },
            ..
        })
    );
    let label = if failed {
        copy::BLOCKER_FAILED
    } else {
        copy::BLOCKER
    };
    let mut node =
        icon_button(k_shield(), "shield", Label::new(label), true, cx).size(BUTTON, BUTTON);
    if failed {
        node.style.position = taffy::Position::Relative;
        node = node.child(
            view::row(Key::named("shield-dot"))
                .size(DOT, DOT)
                .radius(DOT / 2.0)
                .fill(Role::Warning)
                .absolute(BUTTON - DOT - DOT_INSET, DOT_INSET),
        );
    }
    node
}

/// The card under the shield, or from `fallback` while the button is not on
/// screen. It moves up rather than out of a low window.
pub(super) fn overlay(ui: &Ui, fallback: (f32, f32), cx: &ViewCx<'_>) -> View {
    let (w, h) = cx.size;
    let edge = cx.theme.spacing.sm;
    let width = (WIDTH * cx.text_scale).min(w - 2.0 * edge);
    let (x, y) = ui
        .safety
        .card
        .at
        .map_or(fallback, |at| (at.x + at.w - width, at.y + at.h + edge));
    let mut above = view::row(Key::named("shield-above"))
        .height((y - edge).max(0.0))
        .shrink(1.0);
    above.style.min_size.height = taffy::LengthPercentageAuto::length(0.0);
    let mut card = card(ui, width, cx).shrink(0.0);
    // Or its pointer catcher would cover the whole column.
    card.style.position = taffy::Position::Relative;
    let mut column = view::col(Key::named("shield-place"))
        .absolute(x.min(w - width - edge).max(edge), edge)
        .width(width)
        .height((h - 2.0 * edge).max(0.0))
        .child(above)
        .child(card);
    column.style.align_items = taffy::AlignItems::STRETCH;
    column
}

fn card(ui: &Ui, width: f32, cx: &ViewCx<'_>) -> View {
    let pad = cx.theme.metrics.plate_padding;
    let inner = width - 2.0 * pad - 2.0 * cx.theme.spacing.sm;
    let info = ui.safety.shield.as_ref();
    let mut body = view::col(k_body())
        .gap(cx.theme.spacing.xs)
        .child(head(ui, info, inner, cx))
        .child(rule("shield-rule", cx));
    if let Some(cookies) = &ui.safety.card.cookies {
        body = body
            .child(notice(cookies.notice, inner, cx))
            .child(rule("shield-rule-cookies", cx));
    }
    body = body.child(
        view::row(Key::named("shield-dark-title"))
            .padding_xy(cx.theme.spacing.sm, 0.0)
            .child(line(
                Key::named("shield-dark-words"),
                copy::SHIELD_DARK_GROUP,
                inner,
                cx.theme.type_scale.caption,
                Weight::Semibold,
                Role::TextLo,
            )),
    );
    body = body.child(
        view::col(Key::named("shield-darks"))
            .children((0..DARK.len()).map(|i| dark_row(i, info, inner, cx))),
    );
    if let Some(weeks) = ui.settings.engine_weeks {
        body = body.child(
            view::row(Key::named("shield-engine"))
                .padding_xy(cx.theme.spacing.sm, 0.0)
                .child(
                    view::text(
                        Key::named("shield-engine-words"),
                        &copy::engine_old(weeks),
                        text_style(cx.theme.type_scale.caption, Weight::Regular, Role::TextLo),
                    )
                    .wrap()
                    .max_width(inner),
                ),
        );
    }
    if cx.size.1 < LOW {
        let most = (cx.size.1 - 2.0 * (pad + cx.theme.spacing.sm)).max(0.0);
        let tall = ui.safety.card.body.map_or(most, |body| body.min(most));
        body = scroll_area(k_scroll(), &ui.safety.card.scroll, tall, body);
    }
    floating_card(view::col(k_panel()), cx)
        .padding(pad)
        .fades_in()
        .child(body)
}

fn rule(name: &str, cx: &ViewCx<'_>) -> View {
    view::row(Key::named(name))
        .height(1.0) // style: allow fixed geometry
        .fill(Role::Divider)
        .margin(cx.theme.spacing.xs, 0.0, cx.theme.spacing.xs, 0.0)
}

/// The site and its blocking switch.
fn head(ui: &Ui, info: Option<&ShieldInfo>, inner: f32, cx: &ViewCx<'_>) -> View {
    let scale = cx.theme.type_scale;
    let gap = cx.theme.spacing.sm;
    let global = ui.settings.values.blocker;
    let room = inner - celestina_tokens::control::CHECK_CAPSULE_WIDTH - gap;
    let blocking = if global {
        copy::SHIELD_BLOCKING
    } else {
        copy::SHIELD_BLOCKING_OFF
    };
    let mut row = centred(view::row(Key::named("shield-head")))
        .padding_xy(gap, cx.theme.spacing.xs)
        .gap(gap)
        .child(
            view::col(Key::named("shield-words"))
                .grow()
                .min_width(0.0)
                .child(line(
                    Key::named("shield-site"),
                    info.map_or(copy::SHIELD_NO_SITE, |i| i.site.as_str()),
                    room,
                    scale.row_secondary,
                    Weight::Semibold,
                    Role::TextHi,
                ))
                .child(line(
                    Key::named("shield-blocking-words"),
                    blocking,
                    room,
                    scale.caption,
                    Weight::Regular,
                    Role::TextLo,
                )),
        );
    if let Some(info) = info.filter(|_| global) {
        row = row.child(
            check_capsule(k_blocking(), !info.blocking_off, true, cx).label(copy::SHIELD_BLOCKING),
        );
    }
    row
}

/// What came of the cookie notice, and what the person can do about it.
fn notice(notice: Notice, inner: f32, cx: &ViewCx<'_>) -> View {
    let scale = cx.theme.type_scale;
    let gap = cx.theme.spacing.sm;
    let room = inner - ICON - gap;
    let icon = Key::named("shield-cookies-icon");
    let block = view::row(Key::named("shield-cookies"))
        .padding_xy(gap, cx.theme.spacing.xs)
        .gap(gap);
    let title = |words| {
        view::text(
            Key::named("shield-cookies-title"),
            words,
            text_style(scale.row_secondary, Weight::Semibold, Role::TextHi),
        )
        .wrap()
        .max_width(room)
    };
    let Some(said) = said(notice) else {
        return block
            .child(spinner_of(icon, ICON, Role::TextLo, cx))
            .child(title(copy::COOKIES_REJECTING));
    };
    let mut words = view::col(Key::named("shield-cookies-words"))
        .grow()
        .min_width(0.0)
        .gap(cx.theme.spacing.xs)
        .child(title(said.title))
        .child(
            view::text(
                Key::named("shield-cookies-text"),
                said.text,
                text_style(scale.caption, Weight::Regular, Role::TextLo),
            )
            .wrap()
            .max_width(room),
        );
    if said.clear || said.not_here {
        let act = |key, words| button(key, words, ButtonKind::Normal, true, cx);
        words = words.child(
            view::row(Key::named("shield-cookies-acts"))
                .wrap_items()
                .gap(cx.theme.spacing.xs)
                .children(said.clear.then(|| act(k_clear(), copy::COOKIES_CLEAR)))
                .children(
                    said.not_here
                        .then(|| act(k_not_here(), copy::COOKIES_NOT_HERE)),
                ),
        );
    }
    block
        .child(glyph(icon, said.icon, ICON, said.role))
        .child(words)
}

/// One dark choice, checked when it is the site's.
fn dark_row(i: usize, info: Option<&ShieldInfo>, inner: f32, cx: &ViewCx<'_>) -> View {
    let (label, icon, value) = DARK[i];
    let gap = cx.theme.spacing.sm;
    let (key, chosen) = (k_dark(i), info.is_some_and(|i| i.dark == value));
    // What following the setting would give; checked, the site has it already.
    let gives = info
        .filter(|i| value.is_none() && i.dark.is_some())
        .map(|i| copy::dark_choice(i.dark_setting));
    let scale = cx.theme.type_scale;
    let ink = if info.is_some() {
        Role::TextHi
    } else {
        Role::TextFaint
    };
    let named = |part: &str| Key::indexed(&format!("shield-dark-{part}"), i as u64);
    let mut row = centred(view::row(key))
        .height(ROW)
        .radius(cx.theme.radius_button)
        .padding_xy(gap, 0.0)
        .gap(gap)
        .child(glyph(named("icon"), icon, ICON, Role::TextLo))
        .child(
            line(
                named("label"),
                label,
                inner,
                scale.row_secondary,
                Weight::Regular,
                ink,
            )
            .grow(),
        )
        .children(gives.map(|gives| {
            line(
                named("gives"),
                gives,
                inner,
                scale.caption,
                Weight::Regular,
                Role::TextLo,
            )
        }))
        .children(chosen.then(|| glyph(named("check"), "check", ICON, Role::TextHi)));
    if info.is_none() {
        return row;
    }
    if cx.lit(key).hovered {
        row = row.fill(Role::RowHover);
    }
    row.interactive().focusable()
}
