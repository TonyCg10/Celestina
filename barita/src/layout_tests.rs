//! Page columns follow the window's width and a bar is as tall as its controls, in a windowed theme.

use std::time::Instant;

use calisto_client::FakeSource;
use celestina_app::{
    controls::testing::{laid_out, rect_of},
    App, ControlSurface, SurfaceLook,
};
use celestina_paint::Theme;
use celestina_ui::{Key, Tree};

use crate::{
    app::{Barita, Section},
    drift::Drift,
    services::Services,
    source::{Env, Workers},
    vulnerabilities::Vulnerabilities,
};

fn tree_of(section: Section, size: (f32, f32)) -> (Tree, Theme) {
    let env = Env {
        source: std::sync::Arc::new(FakeSource::preview()),
        workers: Workers::new(),
        zone: crate::clock::Zone::utc(),
    };
    let mut app = Barita::new(env);
    app.select(section);
    let theme = Theme::dark().windowed();
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = ControlSurface::new().build(&look, &Tree::new(true, &theme), Instant::now(), |cx| {
        app.view(cx)
    });
    (laid_out(view, size), theme)
}

#[test]
fn sensors_cards_take_columns_as_the_window_widens() {
    let card = |at: u64| Key::indexed("barita-sensors-card", at);
    let (narrow, _) = tree_of(Section::Sensors, (960.0, 900.0));
    let (wide, _) = tree_of(Section::Sensors, (2560.0, 900.0));
    let (first, last) = (rect_of(&narrow, card(0)), rect_of(&narrow, card(2)));
    assert_eq!(first.x, last.x, "one column at 960");
    let (first, last) = (rect_of(&wide, card(0)), rect_of(&wide, card(2)));
    assert!(last.x > first.x, "columns at 2560");
    assert!(first.w >= 480.0, "{first:?}");
}

#[test]
fn a_single_card_page_takes_the_content_width() {
    let (tree, theme) = tree_of(Section::Summary, (2560.0, 900.0));
    let card = rect_of(&tree, Key::named("barita-summary-card"));
    let full = celestina_app_kit::page::content_width(&theme, 2560.0);
    assert!((card.w - full).abs() < 1.0, "{} vs {full}", card.w);
}

#[test]
fn a_bar_is_as_tall_as_its_controls() {
    let (tree, theme) = tree_of(Section::Drift, (1280.0, 800.0));
    let high = theme.control.capsule_height;
    assert_eq!(rect_of(&tree, Key::indexed("barita-drift-bar", 3)).h, high);
    assert_eq!(rect_of(&tree, Drift::mark_all_key()).h, high);

    let (tree, _) = tree_of(Section::Vulnerabilities, (1280.0, 800.0));
    assert_eq!(rect_of(&tree, Key::indexed("barita-vulns-page", 3)).h, high);
    assert_eq!(rect_of(&tree, Vulnerabilities::search_key()).h, high);
    assert_eq!(rect_of(&tree, Vulnerabilities::filter_key()).h, high);

    let (tree, _) = tree_of(Section::Services, (1280.0, 800.0));
    assert_eq!(
        rect_of(&tree, Key::indexed("barita-services-page", 4)).h,
        high
    );
    assert_eq!(rect_of(&tree, Services::search_key()).h, high);
    assert_eq!(rect_of(&tree, Services::system_key()).h, high);
}
