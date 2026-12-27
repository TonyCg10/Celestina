//! Tests of the link capsule and the page tooltip.

use celestina_app::controls::testing::rect_of;
use celestina_paint::Rect;
use celestina_ui::Tree;

use super::*;

const AREA: (f32, f32) = (800.0, 600.0);
const VIEW: ViewId = ViewId(1);

fn capsule(address: &str) -> Capsule {
    let mut known = KnownSites::default();
    known.extend(["paypal.com"]);
    let capsule = Capsule::of(address, &known, true);
    assert!(capsule.is_some(), "no capsule for {address}");
    capsule.unwrap_or_default()
}

#[test]
fn a_web_address_keeps_its_domain_apart() {
    let c = capsule("https://user:pw@docs.example.com/d/1?x=2#y");
    assert_eq!(
        (c.prefix.as_str(), c.site.as_str()),
        ("docs.", "example.com")
    );
    assert_eq!((c.lead.as_str(), c.path.as_str()), ("", "/d/1?x=2#y"));
    assert_eq!(capsule("http://router.local/").lead, "http://");
}

#[test]
fn a_confusable_is_punycode_and_warns() {
    let c = capsule("https://p\u{430}ypal.com/login");
    assert!(c.site.starts_with("xn--"), "{}", c.site);
    assert!(capsule("https://paypa1.com/")
        .warning
        .is_some_and(|w| w.contains("paypal.com")));
    let unwarned = Capsule::of("https://paypa1.com/", &KnownSites::house(), false);
    assert_eq!(unwarned.and_then(|c| c.warning), None);
}

#[test]
fn a_long_address_cuts_the_path_never_the_domain() {
    let address = format!(
        "https://{}.evil.com/{}",
        "w".repeat(60),
        "segment/".repeat(80)
    );
    let c = capsule(&address);
    assert_eq!(c.site, "evil.com");
    assert!(c.prefix.starts_with('\u{2026}'));
    assert!(c.prefix.chars().count() + c.site.chars().count() <= HOST_CHARS);
    assert_eq!(c.path.chars().count(), REST_CHARS);

    let mut hover = Hover::default();
    hover.set_area((300.0, 400.0));
    hover.link(VIEW, Some(c));
    let tree = lay(&hover, (300.0, 400.0));
    let site = rect(&tree, "link-site");
    let body = rect(&tree, "link-capsule");
    assert!(site.x + site.w <= body.x + body.w, "{site:?} {body:?}");
}

#[test]
fn code_and_data_are_named_and_not_shown() {
    let c = capsule("javascript:alert(document.cookie)");
    assert_eq!(c.lead, berilo_copy::LINK_RUNS_CODE);
    assert!(c.path.is_empty() && c.site.is_empty());
    let c = capsule("data:text/html,<b>secret</b>");
    assert_eq!(c.lead, berilo_copy::LINK_HOLDS_DATA);
    assert!(c.path.is_empty() && c.site.is_empty());
}

#[test]
fn mail_shows_who_it_writes_to() {
    let c = capsule("mailto:support@acme.es?subject=x");
    assert_eq!(
        (c.lead.as_str(), c.site.as_str()),
        ("mailto:", "support@acme.es")
    );
    assert!(c.path.is_empty());
}

#[test]
fn a_tooltip_loses_control_and_bidi_characters() {
    assert_eq!(sanitise("a\u{202e}b\u{2067}c\u{7}d\ne\u{200f}"), "abcd e");
    assert_eq!(sanitise(&"x".repeat(2000)).chars().count(), 1024);
}

#[test]
fn a_tooltip_waits_for_the_pointer_to_rest() {
    let t0 = Instant::now();
    let ms = Duration::from_millis;
    let mut hover = Hover::default();
    hover.set_area(AREA);
    hover.moved(10.0, 10.0, t0);
    hover.tooltip(VIEW, Some("tip"), t0);
    assert_eq!(hover.arm(t0), Some(LABEL_DELAY));
    hover.moved(12.0, 10.0, t0 + ms(300));
    assert_eq!(hover.arm(t0 + ms(300)), None, "one wake at a time");
    assert!(!hover.ripen(t0 + ms(500)));
    assert_eq!(hover.arm(t0 + ms(500)), Some(ms(300)));
    assert!(hover.ripen(t0 + ms(800)));
    assert!(!hover.ripen(t0 + ms(900)));
    assert!(hover.dismiss());
    hover.tooltip(VIEW, Some("tip"), t0 + ms(900));
    assert!(!hover.ripen(t0 + ms(2000)), "the same one stays away");
    assert!(hover.views(Some(VIEW), &Theme::dark()).is_empty());
}

#[test]
fn leaving_or_changing_tab_takes_both_away() {
    let now = Instant::now();
    let mut hover = Hover::default();
    hover.link(VIEW, Some(capsule("https://example.com/")));
    hover.tooltip(VIEW, Some("tip"), now);
    assert!(!hover.keep(Some(VIEW)));
    assert!(hover.views(Some(ViewId(2)), &Theme::dark()).is_empty());
    assert!(hover.keep(Some(ViewId(2))));
    assert!(hover.views(Some(VIEW), &Theme::dark()).is_empty());
    hover.link(VIEW, Some(capsule("https://example.com/")));
    assert!(hover.forget(VIEW));
}

fn lay(hover: &Hover, area: (f32, f32)) -> Tree {
    let theme = Theme::dark();
    let mut root = view::row(Key::named("area")).size(area.0, area.1);
    for child in hover.views(Some(VIEW), &theme) {
        root = root.child(child);
    }
    let mut tree = Tree::new(true, &theme);
    tree.apply(root, Instant::now());
    tree.layout_measured(area, |text, _, max| {
        let wide = text.chars().count() as f32 * 7.0;
        let room = max.unwrap_or(wide).max(1.0);
        (wide.min(room), 17.0 * (wide / room).ceil().clamp(1.0, 4.0))
    });
    tree
}

fn rect(tree: &Tree, key: &'static str) -> Rect {
    rect_of(tree, Key::named(key))
}

#[test]
fn a_tooltip_stays_inside_at_each_edge() {
    let long = "word ".repeat(60);
    for text in ["short", long.as_str()] {
        for at in [
            (0.0, 0.0),
            (799.0, 0.0),
            (0.0, 599.0),
            (799.0, 599.0),
            (400.0, 300.0),
        ] {
            let now = Instant::now();
            let mut hover = Hover::default();
            hover.set_area(AREA);
            hover.moved(at.0, at.1, now);
            hover.tooltip(VIEW, Some(text), now);
            assert!(hover.ripen(now + LABEL_DELAY));
            let tip = rect(&lay(&hover, AREA), "tooltip");
            let what = format!("{at:?} {tip:?}");
            assert!(tip.x >= MARGIN && tip.y >= 0.0, "{what}");
            assert!(tip.x + tip.w <= AREA.0 - MARGIN + 0.5, "{what}");
            assert!(tip.y + tip.h <= AREA.1, "{what}");
            assert!(tip.w <= TIP_WIDTH_MAX, "{what}");
            if at.1 > 500.0 {
                assert!(tip.y + tip.h <= at.1, "flips above: {what}");
            } else {
                assert!(tip.y >= at.1, "below: {what}");
            }
        }
    }
}

#[test]
fn the_capsule_moves_right_from_under_the_pointer() {
    let now = Instant::now();
    let mut hover = Hover::default();
    hover.set_area(AREA);
    hover.link(VIEW, Some(capsule("https://example.com/a")));
    hover.moved(400.0, 100.0, now);
    let body = rect(&lay(&hover, AREA), "link-capsule");
    assert_eq!((body.x, body.y + body.h), (MARGIN, AREA.1 - MARGIN));
    assert!(hover.moved(20.0, 590.0, now));
    let body = rect(&lay(&hover, AREA), "link-capsule");
    assert_eq!(body.x + body.w, AREA.0 - MARGIN);
}

#[test]
fn another_views_nothing_leaves_what_is_shown() {
    let now = Instant::now();
    let mut hover = Hover::default();
    hover.set_area(AREA);
    hover.link(VIEW, Some(capsule("https://example.com/")));
    hover.tooltip(VIEW, Some("tip"), now);
    hover.link(ViewId(2), None);
    hover.tooltip(ViewId(2), None, now);
    assert!(hover.forget(VIEW), "still there");
}
