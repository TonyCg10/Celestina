//! The focus list's card: where it lands, and that every state fits it.

use std::time::Instant;

use berilo_vault_io::{items::ItemKind, menu::Text};
use celestina_app::{
    controls::testing::{laid_out, rect_of, texts},
    controls::ImageHandle,
    ControlSurface, SurfaceLook,
};
use celestina_paint::Theme;
use celestina_ui::Tree;

use super::*;

const PAGE: (f32, f32) = (900.0, 700.0);

fn field(x: f64, y: f64, w: f64, h: f64) -> FieldRect {
    match FieldRect::clamped(x, y, w, h) {
        Some(rect) => rect,
        None => unreachable!("a sane rectangle"),
    }
}

fn account(name: &str) -> RowShown {
    RowShown {
        id: name.into(),
        kind: ItemKind::Login,
        name: name.into(),
        user: Some("toni@mail.example".into()),
        fillable: true,
        deleted: None,
        icon: None,
    }
}

fn shown(page: FocusPage, selected: Option<usize>) -> FocusShown {
    FocusShown {
        host: "login.a-bank-with-a-very-long-name.example".into(),
        selected,
        page,
    }
}

fn code(name: &str, code: Option<&str>) -> CodeRow {
    CodeRow {
        name: name.into(),
        code: code.map(Text::new),
        left: 18,
    }
}

fn drawn(shown: &FocusShown, rect: FieldRect, page: (f32, f32)) -> (Tree, Vec<String>) {
    drawn_over(shown, rect, page, None)
}

/// As [`drawn`], with the tab's page and its icon.
fn drawn_over(
    shown: &FocusShown,
    rect: FieldRect,
    page: (f32, f32),
    tab: Option<TabSite<'_>>,
) -> (Tree, Vec<String>) {
    let mut state = State::default();
    state.set_page(page);
    let theme = Theme::dark().windowed();
    let look = SurfaceLook {
        theme: &theme,
        size: page,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let tree = Tree::new(false, &theme);
    let icons = vault_menu::State::default();
    let view = ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        view::raw_area(Key::named("page"))
            .size(page.0, page.1)
            .clip()
            .children(state.view(shown, rect, &icons, tab, cx))
    });
    let mut words = Vec::new();
    texts(&view, &mut words);
    (laid_out(view, page), words)
}

#[test]
fn the_card_hangs_under_the_field_and_goes_over_it_when_there_is_no_room() {
    let height = 200.0;
    let rect = field(0.25, 0.5, 0.2, 0.1);
    let (x, y) = place(rect, (800.0, 800.0), WIDTH, height);
    assert_eq!(x, 200.0);
    assert!((y - 490.0).abs() < 0.1, "{y}");
    let low = field(0.25, 0.8, 0.2, 0.1);
    let (_, y) = place(low, (800.0, 800.0), WIDTH, height);
    assert!((y - 430.0).abs() < 0.1, "{y}");
}

#[test]
fn the_card_stays_inside_the_page() {
    let many: Vec<RowShown> = (0..30).map(|i| account(&format!("c{i}"))).collect();
    let list = shown(FocusPage::Accounts(many), None);
    let corners = [
        field(0.0, 0.0, 0.05, 0.03),
        field(0.95, 0.0, 0.05, 0.03),
        field(0.0, 0.97, 0.05, 0.03),
        field(0.95, 0.97, 0.05, 0.03),
        field(0.0, 0.0, 1.0, 1.0),
    ];
    for page in [PAGE, (240.0, 700.0), (900.0, 260.0), (200.0, 180.0)] {
        for rect in corners {
            let (tree, _) = drawn(&list, rect, page);
            let card = rect_of(&tree, k_card());
            let inside = card.x >= 0.0
                && card.y >= 0.0
                && card.x + card.w <= page.0 + 0.5
                && card.y + card.h <= page.1 + 0.5;
            assert!(inside, "{page:?} {rect:?}: {card:?}");
        }
    }
}

#[test]
fn each_state_lays_out() {
    let long = copy::vault_first_fill("Bank with a long account name", "login.bank.example");
    let accounts = vec![
        account("Bank"),
        account("Another account with a very long name"),
    ];
    let codes = vec![code("Bank", Some("481293")), code("Other", None)];
    let digits = copy::focus_code("Bank", Some("481 293"));
    let cases: Vec<(FocusPage, usize, &str)> = vec![
        (FocusPage::Accounts(accounts), 3, copy::FOCUS_SEARCH),
        (FocusPage::Codes(codes), 2, &digits),
        (FocusPage::Confirm(long.as_str().into()), 1, &long),
        (FocusPage::Locked { own: true }, 1, copy::FOCUS_UNLOCK_OWN),
        (FocusPage::Locked { own: false }, 1, copy::FOCUS_UNLOCK),
        (FocusPage::Empty, 1, copy::FOCUS_EMPTY),
        (FocusPage::Sharing, 0, copy::FOCUS_SHARING),
    ];
    for (page, choices, words) in cases {
        for selected in std::iter::once(None).chain((0..choices).map(Some)) {
            let shown = shown(page.clone(), selected);
            let (tree, drawn) = drawn(&shown, field(0.1, 0.1, 0.3, 0.05), PAGE);
            assert!(drawn.iter().any(|t| t == words), "{drawn:?}");
            assert!(drawn[0].starts_with("Berilo · login."), "{drawn:?}");
            let card = rect_of(&tree, k_card());
            assert_eq!(card.w, WIDTH);
            let keys: Vec<Key> = (0..choices)
                .map(k_row)
                .chain([k_search(), k_unlock()])
                .filter(|key| tree.node_by_key(*key).is_some())
                .collect();
            assert_eq!(keys.len(), choices, "{words}");
            for key in keys {
                let row = rect_of(&tree, key);
                assert!(row.h >= ROW, "{words}: {row:?}");
                assert!(row.y + row.h <= card.y + card.h - PADDING + 0.5);
                assert!(clicked(key, &shown).is_some());
            }
            // The place is computed before the layout: both must agree.
            let mut state = State::default();
            state.set_page(PAGE);
            if !matches!(shown.page, FocusPage::Confirm(_)) {
                let height = state.height(&shown.page);
                assert!((height - card.h).abs() < 0.5, "{words}: {height} {card:?}");
            }
            let mark = tree.node_by_key(Key::named("focus-list-enter"));
            assert_eq!(mark.is_some(), selected.is_some(), "{words}");
        }
    }
    let (tree, words) = drawn(
        &shown(FocusPage::Loading, None),
        field(0.1, 0.1, 0.3, 0.05),
        PAGE,
    );
    assert!(tree.node_by_key(k_card()).is_none() && words.is_empty());
}

#[test]
fn an_unread_code_shows_no_digits_and_no_time() {
    let page = FocusPage::Codes(vec![code("Other", None)]);
    let (_, words) = drawn(&shown(page, None), field(0.1, 0.1, 0.3, 0.05), PAGE);
    assert!(
        words.iter().any(|t| *t == copy::focus_code("Other", None)),
        "{words:?}"
    );
    assert!(
        !words.iter().any(|t| *t == copy::focus_left(18)),
        "{words:?}"
    );
}

/// Whether a row of the list on a page of `url`, whose tab has an icon,
/// leads with that icon, and whether with a letter.
fn leads(url: &str) -> (bool, bool) {
    let accounts = shown(FocusPage::Accounts(vec![account("Bank")]), None);
    let tab = TabSite {
        url,
        icon: ImageHandle {
            id: celestina_paint::PixmapId(7),
            size: (32, 32),
        },
    };
    let rect = field(0.2, 0.2, 0.3, 0.05);
    let (tree, _) = drawn_over(&accounts, rect, PAGE, Some(tab));
    let has = |key| tree.node_by_key(Key::named(key)).is_some();
    (has("focus-list-site"), has("focus-list-letter"))
}

#[test]
fn the_list_shows_the_tabs_icon() {
    let host = shown(FocusPage::Empty, None).host;
    assert_eq!(leads(&format!("https://{host}/sign-in?a=1")), (true, false));
}

#[test]
fn a_frame_of_another_host_shows_the_letter() {
    let host = shown(FocusPage::Empty, None).host;
    for url in [
        "https://shop.example/pay".to_owned(),
        format!("https://{host}.evil.example/"),
        "about:blank".to_owned(),
    ] {
        assert_eq!(leads(&url), (false, true), "{url}");
    }
}
