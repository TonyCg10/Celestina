//! The check's own tests: each fault it names, and a page it passes.

use celestina_paint::{Role, Theme};
use celestina_tokens::{generated::spacing, Density};
use celestina_ui::{view, Key, Tree, View};

use super::*;

fn window(size: (f32, f32)) -> View {
    view::col(Key::named("root")).size(size.0, size.1)
}

fn faults_of(build: impl Fn(&Theme, (f32, f32)) -> View, radius: f32) -> Vec<FitFault> {
    check_fit_at(&build, (720.0, 600.0), radius)
}

#[test]
fn a_page_in_the_middle_passes() {
    let page = |_: &Theme, size| {
        window(size).child(
            view::col(Key::named("card"))
                .size(300.0, 100.0)
                .absolute(200.0, 100.0)
                .fill(Role::HairlineControl),
        )
    };
    assert_eq!(faults_of(page, 48.0), vec![]);
}

#[test]
fn check_fit_ignores_scrolled_content_at_the_bottom_edge() {
    let page = |_: &Theme, size: (f32, f32)| {
        window(size).child(
            view::col(Key::named("area"))
                .size(size.0, size.1 - 100.0)
                .absolute(0.0, 100.0)
                .clip()
                .child(
                    view::col(Key::named("row"))
                        .size(40.0, 40.0)
                        .absolute(size.0 - 42.0, size.1 - 142.0)
                        .fill(Role::HairlineControl),
                ),
        )
    };
    assert_eq!(faults_of(page, 48.0), vec![]);
}

#[test]
fn check_fit_reports_a_box_in_the_corner() {
    let corner = |_: &Theme, size| {
        window(size).child(
            view::col(Key::named("box"))
                .size(40.0, 40.0)
                .absolute(2.0, 2.0)
                .fill(Role::HairlineControl),
        )
    };
    let faults = faults_of(corner, 32.0);
    assert!(
        matches!(faults.as_slice(), [FitFault::InCorner(k, _)] if *k == Key::named("box")),
        "{faults:?}"
    );
    assert_eq!(faults_of(corner, 0.0), vec![]);
}

#[test]
fn a_rounded_box_may_sit_where_its_own_arc_clears_the_window_arc() {
    let card = |_: &Theme, size| {
        window(size).child(
            view::col(Key::named("card"))
                .size(200.0, 200.0)
                .radius(32.0)
                .absolute(16.0, 16.0)
                .fill(Role::HairlineControl),
        )
    };
    assert_eq!(faults_of(card, 32.0), vec![]);
}

#[test]
fn check_fit_reports_a_box_outside_the_window() {
    let out = |_: &Theme, size: (f32, f32)| {
        window(size).child(
            view::col(Key::named("wide"))
                .size(size.0 + 50.0, 40.0)
                .absolute(100.0, 100.0)
                .fill(Role::HairlineControl),
        )
    };
    let faults = faults_of(out, 0.0);
    assert!(
        matches!(faults.as_slice(), [FitFault::OutsideWindow(k, _)] if *k == Key::named("wide")),
        "{faults:?}"
    );
}

#[test]
fn check_fit_reports_a_slide() {
    // A `slides()` node handed to another parent when the size changes slides
    // even in a resize pass.
    let handed = |_: &Theme, size: (f32, f32)| {
        let plate = view::col(Key::named("plate")).size(20.0, 20.0).slides();
        let (a, b) = (
            view::col(Key::named("a")).size(100.0, 50.0),
            view::col(Key::named("b")).size(100.0, 50.0),
        );
        let (a, b) = if size.0 > 730.0 {
            (a, b.child(plate))
        } else {
            (a.child(plate), b)
        };
        window(size).child(view::row(Key::named("pair")).child(a).child(b))
    };
    let faults = faults_of(handed, 0.0);
    assert!(
        faults.contains(&FitFault::Slid(Key::named("plate"))),
        "{faults:?}"
    );
}

#[test]
fn check_fit_reports_zero_scroll() {
    let zero = |_: &Theme, size| {
        window(size).child(
            view::col(Key::named("scroll"))
                .size(0.0, 100.0)
                .absolute(100.0, 100.0)
                .clip()
                .child(view::col(Key::named("content")).size(50.0, 400.0)),
        )
    };
    let faults = faults_of(zero, 0.0);
    assert!(
        faults.contains(&FitFault::ZeroScroll(Key::named("scroll"))),
        "{faults:?}"
    );
}

#[test]
fn check_fit_reports_dialog_overflow() {
    let dialog = |theme: &Theme, size: (f32, f32)| {
        let card = view::col(Key::named("app-modal-card"))
            .padding(theme.spacing.lg)
            .width(300.0)
            .child(
                view::col(Key::named("wide-content"))
                    .size(400.0, 40.0)
                    .fill(Role::HairlineControl),
            );
        let mut layer = window(size).child(card);
        layer.style.align_items = taffy::AlignItems::CENTER;
        layer
    };
    let faults = faults_of(dialog, 0.0);
    assert!(
        faults.contains(&FitFault::DialogOverflow(Key::named("wide-content"))),
        "{faults:?}"
    );
}

#[test]
fn starts_at_title_reports_a_centred_page() {
    let width = 1280.0;
    let at = |x: f32| {
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(
            window((width, 600.0)).child(
                view::col(Key::named("content"))
                    .size(300.0, 100.0)
                    .absolute(x, 0.0),
            ),
            Instant::now(),
        );
        tree.layout_measured((width, 600.0), |text, _, max| measure(1.0, text, max));
        starts_at_title(&tree, Key::named("content"), width)
    };
    assert_eq!(at(content_start(&Theme::dark(), width)), None);
    assert!(matches!(
        at(content_start(&Theme::dark(), width) + spacing::LG),
        Some(FitFault::ContentStart { .. })
    ));
}

#[test]
fn fit_reports_an_overflow_at_roomy() {
    // Wider than the window only once the buttons are the roomy 42 px.
    let page = |theme: &Theme, size: (f32, f32)| {
        window(size).child(
            view::col(Key::named("wide"))
                .size(theme.metrics.button * 18.0, 40.0)
                .absolute(0.0, 100.0)
                .fill(Role::HairlineControl),
        )
    };
    let faults = check_fit(&page, (720.0, 600.0));
    assert!(!faults.is_empty());
    for fault in faults {
        let FitFault::At {
            size,
            density,
            scale,
            fault,
            ..
        } = fault
        else {
            panic!("unnamed: {fault:?}");
        };
        assert_eq!((size, density), ((720.0, 600.0), Density::Roomy));
        assert!(FIT_SCALES.contains(&scale));
        assert!(matches!(*fault, FitFault::OutsideWindow(key, _) if key == Key::named("wide")));
    }
}
