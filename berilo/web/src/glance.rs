//! Glance (vistazo): the card over the page, what opens one (Alt+click on a link, Alt+Enter over
//! selected text) and what its header says.

use std::collections::HashMap;

use berilo_core::{confusables::KnownSites, SpaceId, TabId};
use berilo_engine::seam::ViewId;
use celestina_app::{controls, AreaInput, Modifiers, PointerPhase, ViewCx};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, Key, View, BTN_LEFT};
use url::Url;

use crate::{filled, hover::Capsule, web_inside};

/// The card's margins inside the page area, its corner and the header's top
/// (approved preview 1A).
const SIDE: f32 = 70.0;
const TOP: f32 = 48.0;
const BOTTOM: f32 = 30.0;
const RADIUS: f32 = 20.0;
const HEADER_TOP: f32 = 6.0;
const HEADER_RADIUS: f32 = 18.0;
/// How much of black covers the page behind the card.
const DIM: f32 = 0.5;

const XKB_RETURN: u32 = 0xff0d;
const XKB_TAB: u32 = 0xff09;
const XKB_LEFT_TAB: u32 = 0xfe20;
const XKB_F6: u32 = 0xffc3;
const XKB_KP_ENTER: u32 = 0xff8d;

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

/// The header button F6 moves to from the glance's page, which keeps Tab.
pub fn to_header(keysym: u32, focused: Option<Key>) -> Option<Key> {
    (keysym == XKB_F6 && focused == Some(k_area())).then(k_promote)
}

/// The page area around a card area of `size`, for when no page is under it.
pub fn page_around((w, h): (f32, f32)) -> (f32, f32) {
    (w + 2.0 * SIDE, h + TOP + BOTTOM)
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
                let link = self.links.get(&view).filter(|url| openable(url));
                let Some(url) = link.filter(|_| only_alt(held)) else {
                    self.selections.remove(&view);
                    return None;
                };
                self.release = true;
                Some(Gesture::Link(url.clone()))
            }
            AreaInput::Button {
                button: BTN_LEFT,
                pressed: false,
                ..
            } => std::mem::take(&mut self.release).then_some(Gesture::Taken),
            AreaInput::Key {
                keysym: XKB_RETURN | XKB_KP_ENTER,
                mods,
                pressed: true,
                repeat,
                ..
            } if only_alt(*mods) => {
                let text = self.selections.get(&view)?;
                Some(if *repeat {
                    Gesture::Taken
                } else {
                    Gesture::Search(text.clone())
                })
            }
            _ => None,
        }
    }
}

/// `ev` over the glance's area, in the page area's px: what the tooltip is
/// placed by.
pub fn in_page(ev: &AreaInput) -> AreaInput {
    let mut ev = ev.clone();
    if let AreaInput::Pointer { x, y, .. } = &mut ev {
        *x += SIDE;
        *y += TOP;
    }
    ev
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

fn header(head: Option<&Head>, cx: &ViewCx<'_>) -> View {
    let button =
        |key, icon, label| controls::icon_button(key, icon, controls::Label::new(label), true, cx);
    // It takes the presses over its own gaps, which would else reach the scrim.
    let mut capsule = view::row(Key::named("glance-header"))
        .interactive()
        .haze(HEADER_RADIUS)
        .stroke(Role::HairlineCard)
        .radius(HEADER_RADIUS)
        .padding_xy(6.0, 2.0) // style: allow preview padding
        .gap(cx.theme.spacing.xs)
        .children(head.map(|head| domain(head, cx)))
        .child(button(
            k_promote(),
            "app-window",
            berilo_copy::GLANCE_OPEN_AS_TAB,
        ))
        .child(button(k_close(), "x", berilo_copy::GLANCE_CLOSE));
    capsule.style.align_items = taffy::AlignItems::CENTER;
    let mut band = view::row(Key::named("glance-band")).absolute(0.0, HEADER_TOP);
    band.style.size.width = taffy::Dimension::percent(1.0);
    band.style.justify_content = taffy::JustifyContent::CENTER;
    band.child(capsule)
}

/// The glance over the page area: the scrim, the card holding `page` (the
/// view's picture, its open list and its veil) and the header.
pub fn view(head: Option<&Head>, page: Vec<View>, cx: &ViewCx<'_>) -> View {
    // The scrim is the theme's black; its own alpha is scaled out.
    let opacity = DIM / cx.theme.color(Role::Scrim).3;
    let scrim = filled(view::row(k_scrim()))
        .fill(Role::Scrim)
        .opacity(opacity)
        .at_once()
        .interactive()
        .absolute(0.0, 0.0);
    let area = view::raw_area(k_area())
        .grow()
        .radius(RADIUS)
        .clip()
        .children(page);
    let mut card = view::row(Key::named("glance-card"))
        .fill(Role::Card)
        .stroke(Role::HairlineCard)
        .radius(RADIUS)
        .clip()
        .absolute(SIDE, TOP)
        .child(area);
    let edge = taffy::LengthPercentageAuto::length;
    card.style.inset.right = edge(SIDE);
    card.style.inset.bottom = edge(BOTTOM);
    filled(view::row(Key::named("glance-over")))
        .absolute(0.0, 0.0)
        .child(scrim)
        .child(card)
        .child(header(head, cx))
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

    fn enter(mods: Modifiers, repeat: bool) -> AreaInput {
        AreaInput::Key {
            keysym: XKB_RETURN,
            code: 28,
            text: None,
            mods,
            pressed: true,
            repeat,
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
    fn alt_enter_searches_the_selection_and_else_reaches_the_page() {
        let mut glance = Glance::default();
        assert_eq!(glance.gesture(VIEW, &enter(ALT, false), ALT), None);
        glance.selected(VIEW, " \n ".into());
        assert_eq!(glance.gesture(VIEW, &enter(ALT, false), ALT), None);
        glance.selected(VIEW, "unas palabras".into());
        let none = Modifiers::default();
        assert_eq!(glance.gesture(VIEW, &enter(none, false), none), None);
        assert_eq!(glance.gesture(ViewId(2), &enter(ALT, false), ALT), None);
        assert_eq!(
            glance.gesture(VIEW, &enter(ALT, false), ALT),
            Some(Gesture::Search("unas palabras".into()))
        );
        assert_eq!(
            glance.gesture(VIEW, &enter(ALT, true), ALT),
            Some(Gesture::Taken)
        );
        glance.forget(VIEW);
        assert_eq!(glance.gesture(VIEW, &enter(ALT, false), ALT), None);
        // A press the page gets may have collapsed the selection unsaid.
        glance.selected(VIEW, "otra".into());
        assert_eq!(glance.gesture(VIEW, &button(true), none), None);
        assert_eq!(glance.gesture(VIEW, &enter(ALT, false), ALT), None);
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

    #[test]
    fn the_card_takes_the_areas_input_and_the_rest_is_scrim() {
        const SIZE: (f32, f32) = (900.0, 700.0);
        let theme = Theme::dark();
        let tree = Tree::new(true, &theme);
        let look = SurfaceLook {
            theme: &theme,
            size: SIZE,
            text_scale: 1.0,
            reduced_motion: true,
        };
        let now = Instant::now();
        let page_key = Key::named("page");
        let shown = ControlSurface::new().build(&look, &tree, now, |cx| {
            let head = Head::of("https://a.example/", &KnownSites::default(), true, false);
            let over = super::view(head.as_ref(), Vec::new(), cx);
            let page = view::raw_area(page_key).grow().clip().child(over);
            view::row(Key::named("root"))
                .size(SIZE.0, SIZE.1)
                .child(page)
        });
        let tree = laid_out(shown, SIZE);
        let card = rect_of(&tree, k_area());
        assert_eq!((card.x, card.y, card.w, card.h), (70.0, 48.0, 760.0, 622.0));
        assert_eq!(tree.raw_area_at(400.0, 300.0, now), Some(k_area()));
        // Around the card the scrim takes the press: neither page gets it.
        assert_eq!(tree.raw_area_at(20.0, 300.0, now), None);
        assert_eq!(tree.keys_at(20.0, 300.0, now).first(), Some(&k_scrim()));
        for button in [k_promote(), k_close()] {
            let at = rect_of(&tree, button);
            assert!(at.y >= HEADER_TOP && at.y + at.h <= TOP, "{at:?}");
            let centre = (at.x + at.w / 2.0, at.y + at.h / 2.0);
            assert!(tree.keys_at(centre.0, centre.1, now).contains(&button));
        }
    }

    #[test]
    fn the_pointer_is_moved_into_the_page_areas_px() {
        let motion = |x, y| AreaInput::Pointer {
            x,
            y,
            phase: PointerPhase::Motion,
        };
        assert_eq!(in_page(&motion(1.0, 2.0)), motion(71.0, 50.0));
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
