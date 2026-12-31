//! The save offer's card: every state fits a page, and what the page wrote stays on its line.

use std::time::Instant;

use berilo_engine::seam::ViewId;
use celestina_app::{
    controls::testing::{laid_out, rect_of, texts},
    ControlSurface, SurfaceLook,
};
use celestina_paint::Theme;
use celestina_ui::Tree;

use super::*;

const PAGES: [OfferPage; 5] = [
    OfferPage::Ask,
    OfferPage::Busy,
    OfferPage::Failed,
    OfferPage::Saved,
    OfferPage::Known,
];

fn shown(page: OfferPage, user: &str) -> OfferShown {
    OfferShown {
        view: ViewId(1),
        host: "www.tienda.example".into(),
        name: "tienda.example".into(),
        user: user.into(),
        page,
    }
}

fn drawn(shown: &OfferShown, page: (f32, f32), scale: f32) -> (Tree, Vec<String>) {
    let theme = Theme::dark().windowed();
    let look = SurfaceLook {
        theme: &theme,
        size: page,
        text_scale: scale,
        reduced_motion: true,
    };
    let tree = Tree::new(false, &theme);
    let view = ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        view::raw_area(Key::named("page"))
            .size(page.0, page.1)
            .clip()
            .child(view(shown, None, page.0, cx))
    });
    let mut words = Vec::new();
    texts(&view, &mut words);
    (laid_out(view, page), words)
}

#[test]
fn the_card_sits_at_the_top_right_inside_the_page() {
    let long = "a".repeat(4000);
    for page in PAGES {
        for (size, scale, width) in [
            ((900.0, 700.0), 1.0, WIDTH),
            ((900.0, 700.0), 1.5, WIDTH * 1.5),
            ((240.0, 700.0), 1.0, 240.0 - 2.0 * MARGIN),
        ] {
            let (tree, _) = drawn(&shown(page, &long), size, scale);
            let card = rect_of(&tree, k_card());
            assert!((card.w - width).abs() < 0.5, "{page:?} {card:?}");
            assert!((card.x + card.w + MARGIN - size.0).abs() < 0.5, "{card:?}");
            assert_eq!(card.y, MARGIN);
            assert!(card.h < 260.0, "one line each: {card:?}");
        }
    }
}

#[test]
fn each_state_says_its_line_and_offers_its_answers() {
    for (page, title, answers) in [
        (OfferPage::Ask, copy::OFFER_ASK, Some(copy::OFFER_SAVE)),
        (OfferPage::Busy, copy::OFFER_ASK, Some(copy::OFFER_SAVE)),
        (
            OfferPage::Failed,
            copy::OFFER_FAILED,
            Some(copy::OFFER_RETRY),
        ),
        (OfferPage::Saved, copy::OFFER_SAVED, None),
        (OfferPage::Known, copy::OFFER_KNOWN, None),
    ] {
        let (tree, words) = drawn(&shown(page, "ana"), (900.0, 700.0), 1.0);
        let has = |text: &str| words.iter().any(|w| w == text);
        assert!(
            has(title) && has("tienda.example") && has("ana"),
            "{words:?}"
        );
        assert_eq!(answers.is_some_and(has), answers.is_some());
        for key in [k_save(), k_not_now(), k_never()] {
            assert_eq!(tree.node_by_key(key).is_some(), answers.is_some());
        }
        assert_eq!(has(copy::OFFER_NEVER), answers.is_some());
    }
    let (_, words) = drawn(&shown(OfferPage::Ask, ""), (900.0, 700.0), 1.0);
    assert!(words.iter().any(|w| w == copy::OFFER_NO_USER));
}

#[test]
fn what_the_page_wrote_neither_turns_nor_breaks_the_line() {
    let user = "ana\u{202e}\n\u{7}gro.live\u{2066}";
    let (_, words) = drawn(&shown(OfferPage::Ask, user), (900.0, 700.0), 1.0);
    assert!(words.iter().any(|w| w == "ana gro.live"), "{words:?}");
    let (_, words) = drawn(&shown(OfferPage::Ask, "\u{202e}"), (900.0, 700.0), 1.0);
    assert!(words.iter().any(|w| w == copy::OFFER_NO_USER));
}

/// The card is given no password, and these are all the words it has.
#[test]
fn the_offer_never_names_the_password() {
    let copies = [
        copy::OFFER_ASK,
        copy::OFFER_SAVE,
        copy::OFFER_NOT_NOW,
        copy::OFFER_NEVER,
        copy::OFFER_NO_USER,
        copy::OFFER_SAVED,
        copy::OFFER_KNOWN,
        copy::OFFER_FAILED,
        copy::OFFER_RETRY,
    ];
    for page in PAGES {
        let (_, words) = drawn(&shown(page, "ana"), (900.0, 700.0), 1.0);
        for word in words {
            // `T` is the letter of the tile.
            let known = ["tienda.example", "ana", "T"].contains(&word.as_str());
            assert!(known || copies.contains(&word.as_str()), "{word}");
        }
    }
}

#[test]
fn the_logo_is_the_tabs_only_on_the_sign_ups_own_host() {
    let icon = ImageHandle {
        id: celestina_paint::PixmapId(1),
        size: (32, 32),
    };
    for (url, same) in [
        ("https://www.tienda.example/hola", true),
        ("https://otra.example/", false),
    ] {
        let site = TabSite { url, icon };
        assert_eq!(site.of("www.tienda.example").is_some(), same);
    }
}

#[test]
fn only_its_answers_are_clicks() {
    assert_eq!(clicked(k_save()), Some(OfferClick::Save));
    assert_eq!(clicked(k_not_now()), Some(OfferClick::NotNow));
    assert_eq!(clicked(k_never()), Some(OfferClick::NeverHere));
    assert_eq!(clicked(k_catcher()), None);
    assert!(is_ground(k_catcher()) && !is_ground(k_save()));
}
