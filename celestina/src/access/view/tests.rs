//! The access card's view: its words are the shell's and the app id, by kind
//! and identity, and the grant button is off during the guard.

use std::time::Instant;

use celestina_paint::TextStyle;
use celestina_shell::access::AppId;
use celestina_ui::{Tree, ViewKind};

use super::*;

const SIZE: (f32, f32) = (1280.0, 800.0);

fn app_id(text: &str) -> AppId {
    match AppId::parse(text) {
        Ok(Some(id)) => id,
        other => panic!("not an app id: {other:?}"),
    }
}

fn verified() -> Identity {
    Identity::Verified {
        name: "Camera Tool".to_owned(),
        app_id: app_id("org.example.Camera"),
    }
}

fn request(identity: Identity, kind: Kind) -> Request {
    Request {
        identity,
        kind,
        modal: true,
        choices: Vec::new(),
    }
}

fn model(request: &Request) -> CardModel<'_> {
    CardModel {
        request,
        focus: Focus::Deny,
        phase: Phase::Asking,
        guard: false,
    }
}

fn collect<'a>(view: &'a View, f: &mut impl FnMut(&'a View)) {
    f(view);
    for child in &view.children {
        collect(child, f);
    }
}

fn texts(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    collect(view, &mut |v| {
        if let ViewKind::Text { text, .. } = &v.kind {
            out.push(text.clone());
        }
    });
    out.sort();
    out
}

fn sorted(items: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = items.iter().map(|s| (*s).to_owned()).collect();
    out.sort();
    out
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|c| find(c, key))
}

fn role_of(view: &View, wanted: &str) -> Option<Role> {
    let mut found = None;
    collect(view, &mut |v| {
        if let ViewKind::Text { text, style, .. } = &v.kind {
            if text == wanted {
                found = Some(style.role);
            }
        }
    });
    found
}

fn card_of(request: &Request) -> View {
    card_surface(&Theme::dark(), SIZE, &model(request), true)
}

/// 7 px per char, wrapped at the text's own width, 16 px a line.
fn wrapping(text: &str, _: &TextStyle, max: Option<f32>) -> (f32, f32) {
    let width = 7.0 * text.chars().count() as f32;
    match max {
        Some(max) if width > max => (max, 16.0 * (width / max).ceil()),
        _ => (width, 16.0),
    }
}

/// Fails for a text of `view` that, laid out `width` px wide with
/// [`wrapping`], is narrower or lower than its wrapped words or runs past an
/// ancestor's edge. `controls::testing::assert_no_cut_labels` is the suite's
/// check, but its measure does not wrap and the shell's tests cannot reach it
/// (`test-support` is not a feature of the shell's dev-dependency).
fn assert_not_cut(mut view: View, size: (f32, f32)) {
    fn probe(view: &mut View, out: &mut Vec<(Key, String, Option<f32>)>) {
        if let ViewKind::Text {
            text, max_width, ..
        } = &view.kind
        {
            let key = Key::indexed("cut-probe", out.len() as u64);
            out.push((key, text.clone(), *max_width));
            view.key = key;
        }
        for child in &mut view.children {
            probe(child, out);
        }
    }
    let mut found = Vec::new();
    probe(&mut view, &mut found);
    let theme = Theme::dark();
    let mut tree = Tree::new(true, &theme);
    tree.apply(view, Instant::now());
    tree.layout_measured(size, wrapping);
    let style = text_style(12.0, Weight::Regular, false, Role::TextHi);
    for (key, text, max) in found {
        let Some(id) = tree.node_by_key(key) else {
            continue;
        };
        let (w, h) = wrapping(&text, &style, max);
        let rect = tree.rect(id);
        assert!(
            rect.w + 0.5 >= w && rect.h + 0.5 >= h,
            "{text:?} has {}×{} for {w}×{h}",
            rect.w,
            rect.h
        );
        let mut up = tree.parent_of(id);
        while let Some(parent) = up {
            let outer = tree.rect(parent);
            assert!(
                rect.x + rect.w <= outer.x + outer.w + 0.5
                    && rect.y + rect.h <= outer.y + outer.h + 0.5,
                "{text:?} runs past an ancestor"
            );
            up = tree.parent_of(parent);
        }
    }
}

#[test]
fn the_card_text_is_the_shells_and_the_id() {
    let cases = [
        (
            Kind::Camera,
            copy::ACCESS_TITLE_CAMERA,
            copy::ACCESS_BODY_REMEMBERED,
        ),
        (
            Kind::ScreenshotAlways,
            copy::ACCESS_TITLE_SCREENSHOT_ALWAYS,
            copy::ACCESS_BODY_SCREENSHOT_ALWAYS,
        ),
        (
            Kind::ScreenshotOnce,
            copy::ACCESS_TITLE_SCREENSHOT_ONCE,
            copy::ACCESS_BODY_SCREENSHOT_ONCE,
        ),
        (
            Kind::Location,
            copy::ACCESS_TITLE_LOCATION,
            copy::ACCESS_BODY_REMEMBERED,
        ),
        (
            Kind::Wallpaper,
            copy::ACCESS_TITLE_WALLPAPER,
            copy::ACCESS_BODY_REMEMBERED,
        ),
    ];
    for (kind, title, body) in cases {
        let r = request(verified(), kind);
        assert_eq!(
            texts(&card_of(&r)),
            sorted(&[
                title,
                copy::ACCESS_APP_LABEL,
                "Camera Tool",
                copy::ACCESS_ID_LABEL,
                "org.example.Camera",
                body,
                copy::ACCESS_DENY,
                copy::ACCESS_GRANT,
            ]),
            "{title}"
        );
    }
    let r = request(
        verified(),
        Kind::Generic {
            quote: "Run in the background".to_owned(),
        },
    );
    assert_eq!(
        texts(&card_of(&r)),
        sorted(&[
            copy::ACCESS_TITLE_GENERIC,
            copy::ACCESS_APP_LABEL,
            "Camera Tool",
            copy::ACCESS_ID_LABEL,
            "org.example.Camera",
            copy::ACCESS_QUOTE_LABEL,
            "Run in the background",
            copy::ACCESS_DENY,
            copy::ACCESS_GRANT,
        ])
    );
    // The id is Geist Mono and the glyph is the shell's.
    let view = card_of(&request(verified(), Kind::Camera));
    assert!(
        find(&view, Key::named("access-id")).is_some_and(|v| matches!(
            v.kind,
            ViewKind::Text {
                style: TextStyle {
                    weight: Weight::Mono,
                    ..
                },
                ..
            }
        ))
    );
    assert_eq!(glyph(&Kind::Camera), "video");
    assert_eq!(glyph(&Kind::ScreenshotOnce), "monitor");
    assert_eq!(glyph(&Kind::Location), "pin");
    assert_eq!(glyph(&Kind::Wallpaper), "image");
    assert_eq!(
        glyph(&Kind::Generic {
            quote: String::new()
        }),
        "shield"
    );
}

#[test]
fn unverified_shows_the_warning_line() {
    let r = request(
        Identity::Unverified(app_id("org.example.Camera")),
        Kind::Camera,
    );
    let view = card_of(&r);
    assert_eq!(
        texts(&view),
        sorted(&[
            copy::ACCESS_TITLE_CAMERA,
            copy::ACCESS_APP_LABEL,
            copy::ACCESS_UNVERIFIED,
            copy::ACCESS_ID_LABEL,
            "org.example.Camera",
            copy::ACCESS_BODY_REMEMBERED,
            copy::ACCESS_DENY,
            copy::ACCESS_GRANT,
        ])
    );
    assert_eq!(role_of(&view, copy::ACCESS_UNVERIFIED), Some(Role::Warning));
    assert!(
        find(&view, Key::named("access-name-glyph")).is_some_and(|v| matches!(
            v.kind,
            ViewKind::Icon {
                tint: Some(Role::Warning),
                ..
            }
        ))
    );
}

#[test]
fn host_has_no_id_row_and_the_suffix() {
    let r = request(Identity::Host, Kind::Camera);
    let view = card_of(&r);
    let body = format!(
        "{} {}",
        copy::ACCESS_BODY_REMEMBERED,
        copy::ACCESS_BODY_HOST_SUFFIX
    );
    assert_eq!(
        texts(&view),
        sorted(&[
            copy::ACCESS_TITLE_CAMERA,
            copy::ACCESS_APP_LABEL,
            copy::ACCESS_HOST,
            &body,
            copy::ACCESS_DENY,
            copy::ACCESS_GRANT,
        ])
    );
    assert_eq!(role_of(&view, copy::ACCESS_HOST), Some(Role::Warning));
    assert!(find(&view, Key::named("access-id")).is_none());
    // A host request of unknown kind has the suffix alone.
    let r = request(
        Identity::Host,
        Kind::Generic {
            quote: "Autostart".to_owned(),
        },
    );
    assert!(texts(&card_of(&r)).contains(&copy::ACCESS_BODY_HOST_SUFFIX.to_owned()));
}

#[test]
fn generic_quotes_the_request() {
    let r = request(
        verified(),
        Kind::Generic {
            quote: "Background — Keep running".to_owned(),
        },
    );
    let view = card_of(&r);
    assert!(find(&view, Key::named("access-body")).is_none(), "no body");
    assert_eq!(
        role_of(&view, "Background — Keep running"),
        Some(Role::TextLo)
    );
    assert!(
        find(&view, Key::named("access-quote-rule")).is_some_and(|v| matches!(
            v.kind,
            ViewKind::Box {
                fill: Some(Role::HairlineControlStrong),
                ..
            }
        ))
    );
    assert!(texts(&view).contains(&copy::ACCESS_QUOTE_LABEL.to_owned()));
}

#[test]
fn a_long_id_wraps_and_is_not_cut() {
    let long = format!("org.{}.App", "a".repeat(240));
    let r = request(
        Identity::Verified {
            name: "A".repeat(60),
            app_id: app_id(&long),
        },
        Kind::Generic {
            quote: "word ".repeat(60),
        },
    );
    let theme = Theme::dark();
    let view = card_surface(&theme, SIZE, &model(&r), true);
    let id = find(&view, Key::named("access-id"));
    assert!(id.is_some_and(|v| matches!(
        v.kind,
        ViewKind::Text {
            max_width: Some(w),
            ..
        } if w == CARD_W - 2.0 * theme.spacing.lg
    )));
    assert_not_cut(view, SIZE);
    // The non-modal surface is the card alone; the same holds.
    assert_not_cut(
        card_surface(&theme, (CARD_W, 600.0), &model(&r), false),
        (CARD_W, 600.0),
    );
}

#[test]
fn grant_is_disabled_during_the_guard() {
    let r = request(verified(), Kind::Camera);
    let theme = Theme::dark();
    let mut m = model(&r);
    let interactive = |view: &View, key: Key| find(view, key).is_some_and(|v| v.interactive);
    m.guard = true;
    let view = card_surface(&theme, SIZE, &m, true);
    assert!(!interactive(&view, grant_key()), "off in the guard");
    assert!(interactive(&view, deny_key()));
    m.guard = false;
    let view = card_surface(&theme, SIZE, &m, true);
    assert!(interactive(&view, grant_key()));
    // Before the keyboard: both off and the preparing line.
    m.phase = Phase::Preparing;
    let view = card_surface(&theme, SIZE, &m, true);
    assert!(!interactive(&view, grant_key()));
    assert!(!interactive(&view, deny_key()));
    assert!(texts(&view).contains(&copy::ACCESS_PREPARING.to_owned()));
}
