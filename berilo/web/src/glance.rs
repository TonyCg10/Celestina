//! Glance (vistazo): the card over the sunk page, what opens one (Alt+click on a link, or elsewhere
//! with text selected), its buttons and the domain pill.

use std::collections::HashMap;

use berilo_core::{confusables::KnownSites, SpaceId, TabId};
use berilo_engine::seam::ViewId;
use celestina_app::{controls, AreaInput, Modifiers, PointerPhase, Rect, ViewCx};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, Key, View, BTN_LEFT};
use url::Url;

use crate::{hover::Capsule, layer, stack, web_inside};

/// The card's margins inside the page area: each side is [`SIDE_SHARE`] of the
/// width within its bounds, which leave room for the buttons on the right.
const SIDE_SHARE: f32 = 0.13;
const SIDE_MIN: f32 = 64.0;
const SIDE_MAX: f32 = 190.0;
const EDGE: f32 = 30.0;
const RADIUS: f32 = 20.0;
/// The round buttons, the room between them and between them and the card.
const DISC: f32 = 36.0;
const DISC_GAP: f32 = 8.0;
const BESIDE: f32 = 14.0;
/// The height of the domain pill, centred on the card's bottom edge.
const PILL: f32 = 36.0;

const XKB_TAB: u32 = 0xff09;
const XKB_LEFT_TAB: u32 = 0xfe20;
const XKB_F6: u32 = 0xffc3;

/// The raw area the glance's page is drawn and clicked in.
pub fn k_area() -> Key {
    Key::named("glance")
}
pub fn k_scrim() -> Key {
    Key::named("glance-scrim")
}
pub fn k_promote() -> Key {
    Key::named("glance-promote")
}
pub fn k_close() -> Key {
    Key::named("glance-close")
}

/// What holds the focus while a glance has it, or nothing does: only then does
/// closing it move the focus back to the page.
pub fn focus_holders() -> [Key; 3] {
    [k_area(), k_promote(), k_close()]
}

/// The button F6 moves to from the glance's page, which keeps Tab.
pub fn to_header(keysym: u32, focused: Option<Key>) -> Option<Key> {
    (keysym == XKB_F6 && focused == Some(k_area())).then(k_promote)
}

fn side(width: f32) -> f32 {
    (width * SIDE_SHARE).clamp(SIDE_MIN, SIDE_MAX)
}

/// Where the card goes in a page area of `page`, in its px.
pub fn card_rect((w, h): (f32, f32)) -> Rect {
    Rect {
        x: side(w),
        y: EDGE,
        w: (w - 2.0 * side(w)).max(0.0),
        h: (h - 2.0 * EDGE).max(0.0),
    }
}

/// The page area around a card of `size`, for when no page is under it.
pub fn page_around((w, h): (f32, f32)) -> (f32, f32) {
    // The card widens with the page, so only one width gives it.
    let width = if w <= SIDE_MIN / SIDE_SHARE - 2.0 * SIDE_MIN {
        w + 2.0 * SIDE_MIN
    } else if w >= SIDE_MAX / SIDE_SHARE - 2.0 * SIDE_MAX {
        w + 2.0 * SIDE_MAX
    } else {
        w / (1.0 - 2.0 * SIDE_SHARE)
    };
    (width, h + 2.0 * EDGE)
}

/// Whether a glance may load `url`: the address can be page data, and only
/// the web opens (threat model 8.2).
pub fn openable(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
}

/// What the person's key or button asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Open this address in a glance.
    Link(String),
    /// Search this text in a glance.
    Search(String),
    /// Part of a gesture already taken: the page does not get it.
    Taken,
}

/// What one window keeps for its glance. The view itself lives with the tabs.
#[derive(Default)]
pub struct Glance {
    /// The tab and space in front when it opened; another one closes it.
    front: Option<(Option<TabId>, SpaceId)>,
    /// The link each view's pointer or focus is on. Page data, never logged.
    links: HashMap<ViewId, String>,
    /// The text selected in each view. Page data, never logged.
    selections: HashMap<ViewId, String>,
    /// Alt+click took a press: its release is taken too.
    release: bool,
    /// The page area the card was last laid out in.
    page: (f32, f32),
    /// Tab moved the focus since the pointer last moved: a link reported now
    /// is not under the pointer.
    keyed: bool,
    /// The last link reported for each view while the pointer led: a report
    /// of it after Tab is still the one under the pointer.
    pointed: HashMap<ViewId, String>,
    /// The glance page's icon, for the tab it may become.
    icon: Option<Icon>,
}

/// An icon and the view whose document sent it.
struct Icon {
    view: ViewId,
    rgba: Vec<u8>,
    size: (u32, u32),
}

impl Glance {
    pub fn link(&mut self, view: ViewId, url: Option<&str>) {
        if !self.keyed {
            match url {
                Some(url) => self.pointed.insert(view, url.to_owned()),
                None => self.pointed.remove(&view),
            };
        }
        let pointed = |url: &&str| self.pointed.get(&view).is_some_and(|p| p == url);
        match url.filter(pointed) {
            Some(url) => self.links.insert(view, url.to_owned()),
            None => self.links.remove(&view),
        };
    }

    pub fn selected(&mut self, view: ViewId, text: String) {
        if text.trim().is_empty() {
            self.selections.remove(&view);
        } else {
            self.selections.insert(view, text);
        }
    }

    /// The view left its document or closed.
    pub fn forget(&mut self, view: ViewId) {
        self.links.remove(&view);
        self.pointed.remove(&view);
        self.selections.remove(&view);
        self.forget_icon(view);
    }

    /// The card was laid out at `size`.
    pub fn laid_out(&mut self, size: (f32, f32)) {
        self.page = page_around(size);
    }

    /// `ev` over the glance's area, in the page area's px: what the tooltip is
    /// placed by.
    pub fn in_page(&self, ev: &AreaInput) -> AreaInput {
        let at = card_rect(self.page);
        let mut ev = ev.clone();
        if let AreaInput::Pointer { x, y, .. } = &mut ev {
            *x += at.x;
            *y += at.y;
        }
        ev
    }

    pub fn opened(&mut self, front: (Option<TabId>, SpaceId)) {
        self.front = Some(front);
        self.icon = None;
    }

    pub fn set_icon(&mut self, view: ViewId, rgba: Vec<u8>, size: (u32, u32)) {
        self.icon = Some(Icon { view, rgba, size });
    }

    pub fn forget_icon(&mut self, view: ViewId) {
        self.icon.take_if(|icon| icon.view == view);
    }

    pub fn take_icon(&mut self, view: ViewId) -> Option<(Vec<u8>, (u32, u32))> {
        let icon = self.icon.take().filter(|icon| icon.view == view)?;
        Some((icon.rgba, icon.size))
    }

    /// Whether one was open.
    pub fn closed(&mut self) -> bool {
        self.icon = None;
        self.front.take().is_some()
    }

    /// Whether what is in front is no longer what the glance opened over.
    pub fn stale(&self, front: (Option<TabId>, SpaceId)) -> bool {
        self.front.is_some_and(|then| then != front)
    }

    /// What `ev` over `view` asks for; `None` leaves it to the page. `held`
    /// are the modifiers at a button.
    ///
    /// A left press the page gets drops the stored selection: the engine does
    /// not always report the collapse, and a new selection reports itself.
    pub fn gesture(&mut self, view: ViewId, ev: &AreaInput, held: Modifiers) -> Option<Gesture> {
        let only_alt = |m: Modifiers| m.alt && !m.ctrl && !m.shift && !m.logo;
        match ev {
            AreaInput::Pointer {
                phase: PointerPhase::Motion,
                ..
            } => self.keyed = false,
            AreaInput::Key {
                keysym: XKB_TAB | XKB_LEFT_TAB,
                pressed: true,
                ..
            } => self.keyed = true,
            _ => {}
        }
        match ev {
            AreaInput::Button {
                button: BTN_LEFT,
                pressed: true,
                ..
            } => {
                // A release Berilo never saw does not eat this one's.
                self.release = false;
                let link = self.links.get(&view);
                let gesture = only_alt(held).then(|| match link {
                    // A link wins over a selection; one that does not open
                    // stays the page's.
                    Some(url) => openable(url).then(|| Gesture::Link(url.clone())),
                    None => self.selections.get(&view).cloned().map(Gesture::Search),
                });
                let gesture = gesture.flatten();
                if gesture.is_none() {
                    self.selections.remove(&view);
                }
                self.release = gesture.is_some();
                gesture
            }
            AreaInput::Button {
                button: BTN_LEFT,
                pressed: false,
                ..
            } => std::mem::take(&mut self.release).then_some(Gesture::Taken),
            _ => None,
        }
    }
}

/// Whose page the card shows, from its committed address.
pub struct Head {
    capsule: Capsule,
    /// A secure page on no certificate exception.
    locked: bool,
}

impl Head {
    pub fn of(url: &str, known: &KnownSites, lookalike: bool, exception: bool) -> Option<Head> {
        let url = web_inside(url)?;
        Some(Head {
            capsule: Capsule::of(url.as_str(), known, lookalike)?,
            locked: url.scheme() == "https" && !exception,
        })
    }
}

fn text(key: &'static str, words: &str, weight: Weight, role: Role, cx: &ViewCx<'_>) -> View {
    let style = TextStyle {
        size: cx.theme.type_scale.row_secondary,
        weight,
        tabular: false,
        role,
    };
    view::text(Key::named(key), words, style)
}

fn domain(head: &Head, cx: &ViewCx<'_>) -> View {
    let (prefix, site, warning) = head.capsule.domain();
    let mut row = view::row(Key::named("glance-domain")).padding_xy(cx.theme.spacing.sm, 0.0);
    row.style.align_items = taffy::AlignItems::CENTER;
    if head.locked {
        row = row.child(
            view::icon(Key::named("glance-lock"), "lock", 14.0).tint(Role::TextHi), // style: allow preview icon size
        );
        row = row.gap(cx.theme.spacing.xs);
    } else {
        row = row.child(text(
            "glance-insecure",
            berilo_copy::NOT_SECURE,
            Weight::Regular,
            Role::Danger,
            cx,
        ));
        row = row.gap(cx.theme.spacing.sm);
    }
    let mut host = view::row(Key::named("glance-host"));
    if !prefix.is_empty() {
        host = host.child(text(
            "glance-prefix",
            prefix,
            Weight::Regular,
            Role::TextHi,
            cx,
        ));
    }
    host = host.child(text(
        "glance-site",
        site,
        Weight::Semibold,
        Role::TextHi,
        cx,
    ));
    row = row.child(host);
    if let Some(warning) = warning {
        row = row.child(text(
            "glance-warning",
            warning,
            Weight::Regular,
            Role::Warning,
            cx,
        ));
    }
    row
}

/// One of the round buttons beside the card.
fn disc(key: Key, icon: &'static str, words: &'static str, cx: &ViewCx<'_>) -> View {
    let button = controls::icon_button(key, icon, controls::Label::new(words), true, cx);
    // It takes the presses over its rim, which would else reach the scrim.
    let mut disc = view::row(Key::named(words))
        .interactive()
        .fill(Role::Card)
        .stroke(Role::HairlineCard)
        .radius(DISC / 2.0)
        .size(DISC, DISC)
        .child(button);
    disc.style.align_items = taffy::AlignItems::CENTER;
    disc.style.justify_content = taffy::JustifyContent::CENTER;
    disc.style.flex_shrink = 0.0;
    disc
}

/// Whose page it is, on the card's bottom edge.
fn pill(head: &Head, cx: &ViewCx<'_>) -> View {
    let mut pill = view::row(Key::named("glance-header"))
        .interactive()
        .fill(Role::Card)
        .stroke(Role::HairlineCard)
        .radius(PILL / 2.0)
        .height(PILL)
        .padding_xy(cx.theme.spacing.xs, 0.0)
        .child(domain(head, cx));
    pill.style.align_items = taffy::AlignItems::CENTER;
    let mut band = layer(view::row(Key::named("glance-band"))).height(PILL);
    band.style.align_self = Some(taffy::AlignSelf::END);
    band.style.margin.bottom = taffy::LengthPercentageAuto::length(EDGE - PILL / 2.0);
    band.style.justify_content = taffy::JustifyContent::CENTER;
    band.child(pill)
}

/// A column as wide as the card's side margin, laid out as [`card_rect`] says.
fn margin(key: &'static str) -> View {
    let mut margin = view::col(Key::named(key));
    margin.style.size.width = taffy::Dimension::percent(SIDE_SHARE);
    margin.style.min_size.width = taffy::LengthPercentageAuto::length(SIDE_MIN);
    margin.style.max_size.width = taffy::LengthPercentageAuto::length(SIDE_MAX);
    margin.style.flex_shrink = 0.0;
    margin
}

/// The glance over the page area: the scrim that takes the presses around the
/// card, the card holding `page` (the view's picture, its open list and its
/// veil), its buttons and the domain pill. The page under it is sunk by
/// [`crate::behind`], not here.
pub fn view(head: Option<&Head>, page: Vec<View>, cx: &ViewCx<'_>) -> View {
    let scrim = layer(view::row(k_scrim())).at_once().interactive();
    let area = view::raw_area(k_area())
        .grow()
        .radius(RADIUS)
        .clip()
        .children(page);
    let mut card = view::row(Key::named("glance-card"))
        .grow()
        .fill(Role::Card)
        .stroke(Role::HairlineCard)
        .radius(RADIUS)
        .clip()
        .child(area);
    let edge = taffy::LengthPercentageAuto::length(EDGE);
    (card.style.margin.top, card.style.margin.bottom) = (edge, edge);
    card.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let mut buttons = margin("glance-buttons")
        .gap(DISC_GAP)
        .child(disc(k_close(), "x", berilo_copy::GLANCE_CLOSE, cx))
        .child(disc(
            k_promote(),
            "app-window",
            berilo_copy::GLANCE_OPEN_AS_TAB,
            cx,
        ));
    buttons.style.padding.left = taffy::LengthPercentage::length(BESIDE);
    buttons.style.padding.top = taffy::LengthPercentage::length(EDGE);
    buttons.style.align_items = taffy::AlignItems::FLEX_START;
    let frame = layer(view::row(Key::named("glance-frame")))
        .child(margin("glance-margin"))
        .child(card)
        .child(buttons);
    stack(Key::named("glance-over"))
        .grow()
        .child(scrim)
        .child(frame)
        .children(head.map(|head| pill(head, cx)))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_app::{
        controls::testing::{laid_out, rect_of},
        ControlSurface, SurfaceLook,
    };
    use celestina_paint::Theme;
    use celestina_ui::Tree;

    use super::*;

    const VIEW: ViewId = ViewId(1);
    const ALT: Modifiers = Modifiers {
        ctrl: false,
        alt: true,
        shift: false,
        logo: false,
        caps_lock: false,
    };

    fn button(pressed: bool) -> AreaInput {
        AreaInput::Button {
            button: BTN_LEFT,
            pressed,
            x: 1.0,
            y: 1.0,
        }
    }

    #[test]
    fn alt_click_on_a_web_link_is_taken_with_its_release() {
        let mut glance = Glance::default();
        assert_eq!(glance.gesture(VIEW, &button(true), ALT), None, "no link");
        glance.link(VIEW, Some("https://a.example/x"));
        for held in [
            Modifiers::default(),
            Modifiers { ctrl: true, ..ALT },
            Modifiers { shift: true, ..ALT },
        ] {
            assert_eq!(glance.gesture(VIEW, &button(true), held), None);
        }
        assert_eq!(glance.gesture(VIEW, &button(false), ALT), None);
        assert_eq!(
            glance.gesture(VIEW, &button(true), ALT),
            Some(Gesture::Link("https://a.example/x".into()))
        );
        assert_eq!(
            glance.gesture(VIEW, &button(false), ALT),
            Some(Gesture::Taken)
        );
        assert_eq!(glance.gesture(VIEW, &button(false), ALT), None);
    }

    fn key(keysym: u32) -> AreaInput {
        AreaInput::Key {
            keysym,
            code: 0,
            text: None,
            mods: Modifiers::default(),
            pressed: true,
            repeat: false,
        }
    }

    #[test]
    fn a_link_focused_by_tab_is_not_the_one_under_the_pointer() {
        let mut glance = Glance::default();
        assert_eq!(glance.gesture(VIEW, &key(XKB_TAB), ALT), None);
        glance.link(VIEW, Some("https://a.example/x"));
        assert_eq!(glance.gesture(VIEW, &button(true), ALT), None);
        let motion = AreaInput::Pointer {
            x: 1.0,
            y: 1.0,
            phase: PointerPhase::Motion,
        };
        glance.gesture(VIEW, &motion, ALT);
        glance.link(VIEW, Some("https://a.example/x"));
        assert!(glance.gesture(VIEW, &button(true), ALT).is_some());
    }

    #[test]
    fn a_release_never_seen_does_not_eat_the_next_one() {
        let mut glance = Glance::default();
        glance.link(VIEW, Some("https://a.example/x"));
        assert!(glance.gesture(VIEW, &button(true), ALT).is_some());
        assert_eq!(
            glance.gesture(VIEW, &button(true), Modifiers::default()),
            None
        );
        assert_eq!(
            glance.gesture(VIEW, &button(false), Modifiers::default()),
            None
        );
    }

    #[test]
    fn f6_leaves_the_page_for_the_header_and_only_from_it() {
        assert_eq!(to_header(XKB_F6, Some(k_area())), Some(k_promote()));
        assert_eq!(to_header(XKB_F6, Some(k_close())), None);
        assert_eq!(to_header(XKB_F6, None), None);
        assert_eq!(to_header(XKB_TAB, Some(k_area())), None);
    }

    #[test]
    fn a_blob_pages_header_names_the_origin_behind_it() {
        let known = KnownSites::default();
        let head = Head::of("blob:https://a.example/1", &known, true, false);
        assert!(head.is_some_and(|h| h.locked && h.capsule.domain().1 == "a.example"));
        assert!(Head::of("blob:null/1", &known, true, false).is_none());
    }

    #[test]
    fn only_the_web_opens_in_a_glance() {
        let mut glance = Glance::default();
        for url in [
            "file:///etc/passwd",
            "mailto:a@b.example",
            "javascript:alert(1)",
            "data:text/html,x",
            "about:blank",
            "chrome://version",
        ] {
            glance.link(VIEW, Some(url));
            assert_eq!(glance.gesture(VIEW, &button(true), ALT), None, "{url}");
        }
    }

    #[test]
    fn alt_click_searches_the_selection_and_else_reaches_the_page() {
        let none = Modifiers::default();
        let mut glance = Glance::default();
        assert_eq!(glance.gesture(VIEW, &button(true), ALT), None);
        glance.selected(VIEW, " \n ".into());
        assert_eq!(glance.gesture(VIEW, &button(true), ALT), None);
        glance.selected(VIEW, "unas palabras".into());
        assert_eq!(glance.gesture(ViewId(2), &button(true), ALT), None);
        let search = Some(Gesture::Search("unas palabras".into()));
        assert_eq!(glance.gesture(VIEW, &button(true), ALT), search);
        assert_eq!(
            glance.gesture(VIEW, &button(false), ALT),
            Some(Gesture::Taken)
        );
        // The page never saw the press: the selection stays.
        assert_eq!(glance.gesture(VIEW, &button(true), ALT), search);
        // A link wins, and one that does not open is the page's.
        glance.link(VIEW, Some("https://a.example/x"));
        assert_eq!(
            glance.gesture(VIEW, &button(true), ALT),
            Some(Gesture::Link("https://a.example/x".into()))
        );
        glance.link(VIEW, Some("mailto:a@b.example"));
        assert_eq!(glance.gesture(VIEW, &button(true), ALT), None);
        // A press the page gets may have collapsed the selection unsaid.
        glance.link(VIEW, None);
        glance.selected(VIEW, "otra".into());
        assert_eq!(glance.gesture(VIEW, &button(true), none), None);
        assert_eq!(glance.gesture(VIEW, &button(true), ALT), None);
        glance.selected(VIEW, "otra".into());
        glance.forget(VIEW);
        assert_eq!(glance.gesture(VIEW, &button(true), ALT), None);
    }

    #[test]
    fn alt_enter_reaches_the_page() {
        let mut glance = Glance::default();
        glance.selected(VIEW, "unas palabras".into());
        let enter = AreaInput::Key {
            keysym: 0xff0d,
            code: 28,
            text: None,
            mods: ALT,
            pressed: true,
            repeat: false,
        };
        assert_eq!(glance.gesture(VIEW, &enter, ALT), None);
    }

    #[test]
    fn another_tab_or_space_in_front_makes_it_stale() {
        let (one, two) = (SpaceId(1), SpaceId(2));
        let mut glance = Glance::default();
        assert!(!glance.stale((None, one)), "none open");
        glance.opened((Some(TabId(1)), one));
        assert!(!glance.stale((Some(TabId(1)), one)));
        assert!(glance.stale((Some(TabId(2)), one)));
        assert!(glance.stale((Some(TabId(1)), two)));
        glance.closed();
        assert!(!glance.stale((None, two)));
    }

    #[test]
    fn the_header_names_the_committed_web_site_and_locks_only_a_secure_one() {
        let known = KnownSites::default();
        let head = |url, exception| Head::of(url, &known, true, exception);
        let secure = head("https://html.duckduckgo.com/html/?q=x", false);
        assert_eq!(
            secure.as_ref().map(|h| (h.capsule.domain(), h.locked)),
            Some((("html.", "duckduckgo.com", None), true))
        );
        assert_eq!(
            head("https://a.example/", true).map(|h| h.locked),
            Some(false)
        );
        assert_eq!(
            head("http://a.example/", false).map(|h| h.locked),
            Some(false)
        );
        assert!(head("about:blank", false).is_none());
    }

    /// What stands left of the page in the test's window.
    const SIDEBAR: f32 = 280.0;

    #[test]
    fn the_card_is_centred_with_its_buttons_beside_and_the_pill_on_its_edge() {
        let theme = Theme::dark();
        let look = |size| SurfaceLook {
            theme: &theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        let now = Instant::now();
        let near = |a: f32, b: f32| (a - b).abs() <= 1.0;
        for (size, x) in [
            ((1440.0, 852.0), 187.2),
            ((640.0, 420.0), 83.2),
            ((420.0, 420.0), 64.0),
            ((2560.0, 1440.0), 190.0),
        ] {
            let window = (size.0 + SIDEBAR, size.1);
            let want = card_rect(size);
            assert!(near(want.x, x) && near(want.y, 30.0), "{want:?} {size:?}");
            let tree = Tree::new(true, &theme);
            let shown = ControlSurface::new().build(&look(window), &tree, now, |cx| {
                let head = Head::of("https://a.example/", &KnownSites::default(), true, false);
                let over = super::view(head.as_ref(), Vec::new(), cx);
                let page = view::raw_area(Key::named("page")).grow().clip();
                let stacked = stack(Key::named("page-stack"))
                    .grow()
                    .child(layer(page))
                    .child(layer(over));
                view::row(Key::named("root"))
                    .size(window.0, window.1)
                    .child(view::row(Key::named("side")).width(SIDEBAR))
                    .child(stacked)
            });
            let tree = laid_out(shown, window);
            let mut card = rect_of(&tree, Key::named("glance-card"));
            card.x -= SIDEBAR;
            let found = (card.x, card.y, card.w, card.h);
            assert!(
                near(card.x, want.x) && near(card.w, want.w) && near(card.h, want.h),
                "{found:?} {want:?}"
            );
            assert!(near(card.x + card.w / 2.0, size.0 / 2.0), "centred");
            let around = page_around((want.w, want.h));
            assert!(
                near(around.0, size.0) && near(around.1, size.1),
                "{around:?}"
            );
            let centre = (SIDEBAR + card.x + card.w / 2.0, card.y + card.h / 2.0);
            assert_eq!(tree.raw_area_at(centre.0, centre.1, now), Some(k_area()));
            // Around the card the scrim takes the press: neither page gets it.
            for at in [
                (SIDEBAR + 20.0, size.1 / 2.0),
                (window.0 - 5.0, size.1 / 2.0),
            ] {
                assert_eq!(tree.raw_area_at(at.0, at.1, now), None);
                assert!(tree.keys_at(at.0, at.1, now).contains(&k_scrim()));
            }
            let mut close = rect_of(&tree, k_close());
            let mut promote = rect_of(&tree, k_promote());
            (close.x, promote.x) = (close.x - SIDEBAR, promote.x - SIDEBAR);
            assert!(close.y < promote.y && near(close.x, promote.x));
            for (key, at) in [(k_close(), close), (k_promote(), promote)] {
                assert!(
                    at.x >= card.x + card.w + BESIDE && at.x + at.w <= size.0,
                    "{at:?}"
                );
                assert!(at.y >= 0.0 && at.y + at.h <= size.1, "{at:?}");
                let centre = (SIDEBAR + at.x + at.w / 2.0, at.y + at.h / 2.0);
                assert!(tree.keys_at(centre.0, centre.1, now).contains(&key));
            }
            let mut pill = rect_of(&tree, Key::named("glance-header"));
            pill.x -= SIDEBAR;
            assert!(near(pill.y + pill.h / 2.0, card.y + card.h), "{}", pill.y);
            assert!(near(pill.x + pill.w / 2.0, size.0 / 2.0));
        }
    }

    #[test]
    fn the_pointer_is_moved_into_the_page_areas_px() {
        let motion = |x, y| AreaInput::Pointer {
            x,
            y,
            phase: PointerPhase::Motion,
        };
        let mut glance = Glance::default();
        let card = card_rect((2560.0, 1440.0));
        glance.laid_out((card.w, card.h));
        assert_eq!(glance.in_page(&motion(1.0, 2.0)), motion(191.0, 32.0));
    }

    #[test]
    fn an_icon_goes_only_with_the_page_that_sent_it() {
        let mut glance = Glance::default();
        let other = ViewId(2);
        glance.set_icon(VIEW, vec![1], (1, 1));
        assert_eq!(glance.take_icon(other), None, "another glance view");
        glance.set_icon(VIEW, vec![1], (1, 1));
        glance.forget(VIEW);
        assert_eq!(glance.take_icon(VIEW), None, "a new document");
        glance.set_icon(VIEW, vec![1], (1, 1));
        assert_eq!(glance.take_icon(VIEW), Some((vec![1], (1, 1))));
    }
}
