//! The shared pieces laid out as a window would lay them out.

use std::time::Instant;

use celestina_app::controls::testing::{self, fit, laid_out, rect_of};
use celestina_app::controls::{
    button, segment_key, segmented, select, text_field, tool_button, tool_switch, ButtonKind, Label,
};
use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_app_kit::dialog::opening_focus;
use celestina_app_kit::nav::{self, NavEntry};
use celestina_app_kit::{page, selection};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::{Density, Roundness};
use celestina_ui::{view, FieldId, Key, TextFit, Tree, View, ViewKind};

use super::*;

const WINDOW: (f32, f32) = (720.0, 600.0);

fn theme(density: Density, roundness: Roundness, scale: f64) -> Theme {
    Theme::with_look(&Default::default(), density, roundness)
        .windowed()
        .scaled(scale)
}

fn normal() -> Theme {
    theme(Density::Normal, Roundness::Current, 1.0)
}

/// What `f` builds over `theme`, as a surface's owner does.
fn built(theme: &Theme, size: (f32, f32), f: impl FnOnce(&ViewCx<'_>) -> View) -> View {
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let tree = Tree::new(false, theme);
    ControlSurface::new().build(&look, &tree, Instant::now(), f)
}

fn in_width(view: View, width: f32) -> Tree {
    let root = view::col(Key::named("root")).size(width, 400.0).child(view);
    let mut tree = Tree::new(false, &normal());
    tree.apply(root, Instant::now());
    tree.layout_measured((width, 400.0), wrapping);
    tree
}

/// [`testing::measure`] that wraps at the width it is given, 16 px a line.
fn wrapping(text: &str, style: &TextStyle, max: Option<f32>) -> (f32, f32) {
    let (wide, line) = testing::measure(text, style, None);
    match max.filter(|m| *m > 0.0 && wide > *m) {
        Some(m) => (m, line * (wide / m).ceil()),
        None => (wide, line),
    }
}

pub(crate) fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn confirming(cx: &ViewCx<'_>) -> View {
    let spec = Confirm {
        title: "Delete the report?",
        body: Some("It cannot be undone."),
        verb: "Delete",
        busy: false,
    };
    confirm("t", spec, cx)
}

#[test]
fn confirm_focuses_cancel() {
    let view = built(&normal(), WINDOW, confirming);
    assert_eq!(opening_focus(&view, None), Some(cancel_key("t")));
}

#[test]
fn unsaved_focuses_save_and_discard_sits_left() {
    let theme = normal();
    let view = built(&theme, WINDOW, |cx| unsaved("t", "report.md", false, cx));
    assert_eq!(
        opening_focus(&view, Some(save_key("t"))),
        Some(save_key("t"))
    );
    assert_eq!(opening_focus(&view, None), Some(discard_key("t")));
    let tree = laid_out(fit::dialog(view, WINDOW, &theme), WINDOW);
    let x = |key| rect_of(&tree, key).x;
    assert!(x(discard_key("t")) < x(cancel_key("t")));
    assert!(x(cancel_key("t")) < x(save_key("t")));
}

#[test]
fn dialog_is_360_and_fits_at_roomy_130() {
    let build = |theme: &Theme, size| {
        let body = built(theme, size, |cx| {
            unsaved("t", "quarterly-report-final-version.md", false, cx)
        });
        fit::dialog(body, size, theme)
    };
    assert_eq!(fit::check_fit(&build, WINDOW), vec![]);
    let theme = theme(Density::Roomy, Roundness::Current, 1.3);
    let tree = laid_out(build(&theme, WINDOW), WINDOW);
    let card = rect_of(&tree, Key::named("app-modal-card"));
    assert_eq!(card.w, 360.0);
    for key in [discard_key("t"), cancel_key("t"), save_key("t")] {
        let button = rect_of(&tree, key);
        assert!(button.x >= card.x && button.x + button.w <= card.x + card.w);
    }
}

fn spec<'a>(detail: Option<&'a str>, cut: Cut, selected: bool) -> RowSpec<'a> {
    RowSpec {
        lead: Lead::Icon("info"),
        title: "report.md",
        detail,
        detail_cut: cut,
        selected,
        enabled: true,
        trailing: Vec::new(),
    }
}

#[test]
fn row_details_cut_in_the_middle() {
    let theme = normal();
    let key = Key::named("r");
    let path = "/home/someone/documents/work/2026/reports/report.md";
    let node = built(&theme, WINDOW, |cx| {
        row(key, spec(Some(path), Cut::Middle, false), cx)
    });
    let detail = part(key, "detail");
    let fit = find(&node, detail).map(|v| match v.kind {
        ViewKind::Text { fit, .. } => fit,
        _ => TextFit::Natural,
    });
    assert_eq!(fit, Some(TextFit::Middle));
    let tree = in_width(node, 200.0);
    assert!(rect_of(&tree, detail).x + rect_of(&tree, detail).w <= 200.0);
    assert_eq!(rect_of(&tree, key).h, theme.metrics.large_row);
}

#[test]
fn selected_row_has_a_3px_bar() {
    let theme = normal();
    let key = Key::named("r");
    let node = |selected| {
        built(&theme, WINDOW, |cx| {
            row(key, spec(None, Cut::End, selected), cx)
        })
    };
    let mark = part(key, "selected");
    let tree = in_width(node(true), 200.0);
    let (row, bar) = (
        rect_of(&tree, key),
        rect_of(&tree, selection::bar_key(mark)),
    );
    assert_eq!((bar.x, bar.w, bar.h), (row.x, 3.0, row.h));
    assert_eq!(row.h, theme.metrics.window_row);
    assert!(find(&node(false), mark).is_none());
}

#[test]
fn state_centres_and_wraps() {
    let theme = normal();
    let long = "The application on the phone has to be open and on the same \
                network as this computer for it to show here.";
    let node = built(&theme, WINDOW, |cx| {
        let spec = State {
            icon: "info",
            busy: false,
            phrase: "No devices",
            explanation: Some(long),
            action: None,
        };
        state("t", spec, cx)
    });
    let key = Key::named("t/state");
    let tree = in_width(node, 500.0);
    for name in ["tile", "phrase", "explanation"] {
        let rect = rect_of(&tree, part(key, name));
        assert!((rect.x + rect.w / 2.0 - 250.0).abs() < 1.0, "{name}");
    }
    let text = rect_of(&tree, part(key, "explanation"));
    assert!(text.w <= 360.0 && text.h >= 32.0, "{text:?}");
}

#[test]
fn chip_is_a_capsule_at_straight() {
    let theme = theme(Density::Normal, Roundness::Straight, 1.0);
    let node = built(&theme, WINDOW, |cx| {
        chip(Key::named("c"), "Active", Tone::Good, cx)
    });
    match node.kind {
        ViewKind::Box { radius, .. } => assert_eq!(radius, theme.metrics.control / 2.0),
        other => panic!("not a box: {other:?}"),
    }
}

#[test]
fn banner_and_hint_grow_with_their_words() {
    let theme = normal();
    let long = "This program can read and change all your files and use the network.";
    let view = built(&theme, WINDOW, |cx| {
        view::col(Key::named("both"))
            .child(banner(Key::named("b"), Tone::Warn, long, None, cx))
            .child(hint(Key::named("h"), "info", long, cx))
    });
    let tree = in_width(view, 240.0);
    for key in ["b", "h"] {
        assert!(rect_of(&tree, Key::named(key)).h >= 48.0, "{key}");
    }
    testing::assert_no_cut_labels(
        built(&theme, WINDOW, |cx| {
            chip(Key::named("c"), "Active", Tone::Plain, cx)
        }),
        240.0,
        &[],
    );
}

#[test]
fn a_chosen_tile_is_washed_and_outlined_and_can_be_unchosen() {
    let theme = normal();
    let key = Key::named("tile");
    let tile = || view::col(key).size(80.0, 45.0).radius(8.0);
    let mut tree = Tree::new(false, &theme);
    for chosen in [false, true, false, true] {
        let node = if chosen {
            tile_selected(tile(), &theme)
        } else {
            tile()
        };
        let pane = view::row(Key::named("pane")).child(node);
        tree.apply(pane, Instant::now());
        tree.layout_measured(WINDOW, testing::measure);
    }
    let over = rect_of(&tree, part(key, "chosen"));
    assert_eq!((over.w, over.h), (80.0, 45.0));
    let chosen = tile_selected(tile(), &theme);
    assert!(matches!(
        chosen.children[0].kind,
        ViewKind::Box {
            fill: Some(Role::SelectedWash),
            stroke: None,
            ..
        }
    ));
    let outline = &chosen.children[1];
    assert!(matches!(
        outline.kind,
        ViewKind::Box { stroke: Some(Role::SelectedBar), stroke_width, .. } if stroke_width == 1.0
    ));
    assert_eq!(outline.opacity, 0.5);
}

fn side_list(theme: &Theme, width: f32) -> View {
    let entry = NavEntry::Item {
        icon: "info",
        title: "Summary",
        badge: 0,
    };
    nav::side_list_entries(theme, "t", &[entry], 0, width, None)
}

/// A frame of an app with a list, a long title, a status and a search.
fn framed(cx: &ViewCx<'_>, open: bool) -> View {
    framed_with(cx, open, None, 0.0)
}

fn framed_with(cx: &ViewCx<'_>, open: bool, leading: Option<View>, taken: f32) -> View {
    let field = text_field(search_field(), FieldId(1), "Find", None, true, cx);
    let spec = Frame {
        brand: Some("Demo"),
        leading,
        title: "A section with a rather long title",
        search: Some(field),
        search_open: open,
        trailing: Some(view::text(
            Key::named("status"),
            "12 items",
            style(12.0, Weight::Regular, Role::TextLo),
        )),
        trailing_width: taken,
        nav: Some(side_list(cx.theme, cx.size.0)),
        content: view::col(Key::named("body"))
            .grow()
            .child(view::col(Key::named("first")).height(40.0).fill(Role::Card)),
    };
    frame("t", spec, cx)
}

fn search_field() -> Key {
    Key::named("t-field")
}

fn title_key() -> Key {
    Key::named("t-heading-title-A section with a rather long title")
}

#[test]
fn title_and_content_share_an_axis() {
    for density in Density::ALL {
        let theme = theme(density, Roundness::Current, 1.0);
        for width in [1280.0, 600.0] {
            let size = (width, 600.0);
            let tree = laid_out(built(&theme, size, |cx| framed(cx, false)), size);
            let title = rect_of(&tree, title_key()).x;
            assert_eq!(title, rect_of(&tree, Key::named("first")).x, "{density:?}");
            assert_eq!(title, page::content_start(&theme, width), "{density:?}");
        }
    }
}

#[test]
fn search_collapses_before_it_overlaps() {
    let theme = normal();
    let button = search_button_key("t");
    for step in 0..=90 {
        let size = (420.0 + 10.0 * step as f32, 600.0);
        let tree = laid_out(built(&theme, size, |cx| framed(cx, false)), size);
        let heading = rect_of(&tree, Key::named("t-heading"));
        let shown = tree.node_by_key(search_field()).is_some();
        assert_ne!(shown, tree.node_by_key(button).is_some(), "{size:?}");
        let end = rect_of(&tree, if shown { search_field() } else { button });
        assert!(heading.x + heading.w <= end.x + 0.5, "{size:?}");
        assert!(end.x + end.w <= size.0, "{size:?}");
        if shown {
            let slot = rect_of(&tree, Key::named("t/search"));
            assert!(
                slot.w >= 170.0 && slot.x + slot.w <= size.0,
                "{size:?} {slot:?}"
            );
        }
    }
    // Opened where only the button fits, the field takes the title's place.
    let size = (420.0, 600.0);
    let tree = laid_out(built(&theme, size, |cx| framed(cx, true)), size);
    assert!(tree.node_by_key(title_key()).is_none());
    let slot = rect_of(&tree, Key::named("t/search"));
    assert_eq!(
        slot.x + page::inset(&theme),
        page::content_start(&theme, size.0)
    );
}

#[test]
fn frame_fits_the_smallest_window() {
    let build = |theme: &Theme, size| built(theme, size, |cx| framed(cx, false));
    assert_eq!(fit::check_fit(&build, WINDOW), vec![]);
}

#[test]
fn search_is_ctrl_f() {
    let shortcut = search_shortcut(7);
    assert_eq!((shortcut.id, shortcut.keysym), (7, u32::from('f')));
    assert!(shortcut.ctrl && !shortcut.shift && !shortcut.alt);
}

#[test]
fn buttons_that_fit_exactly_share_a_line_at_fractional_widths() {
    let theme = theme(Density::Roomy, Roundness::Current, 1.3);
    for step in 0..400 {
        let (first, second) = (40.0 + step as f32 * 0.137, 90.0 - step as f32 * 0.071);
        let body = built(&theme, WINDOW, confirming);
        let mut tree = Tree::new(false, &theme);
        tree.apply(fit::dialog(body, WINDOW, &theme), Instant::now());
        tree.layout_measured(WINDOW, |text, _, _| {
            let wide = if text == copy::CANCEL { first } else { second };
            (wide, 16.0)
        });
        let cancel = rect_of(&tree, cancel_key("t"));
        let verb = rect_of(&tree, confirm_key("t"));
        if cancel.w + verb.w + theme.spacing.sm < 300.0 {
            assert_eq!(cancel.y, verb.y, "{first} {second} {cancel:?} {verb:?}");
        }
    }
}

#[test]
fn the_collapsed_search_clears_a_round_corner() {
    let build = |theme: &Theme, size| built(theme, size, |cx| framed(cx, false));
    let tree = laid_out(build(&normal(), (440.0, 480.0)), (440.0, 480.0));
    assert!(tree.node_by_key(search_button_key("t")).is_some());
    assert_eq!(fit::check_fit(&build, (440.0, 480.0)), vec![]);
}

#[test]
fn a_segmented_control_cuts_its_words_to_its_width() {
    let key = Key::named("seg");
    let options = ["From a folder on disk", "From an address", "Downloaded"];
    let view = built(&normal(), WINDOW, |cx| segmented(key, &options, 0, cx));
    let tree = in_width(view, 240.0);
    for index in 0..options.len() {
        let segment = rect_of(&tree, segment_key(&key, index));
        assert!(segment.x + segment.w <= 240.0, "{index} {segment:?}");
    }
}

#[test]
fn a_leading_button_takes_the_line_and_the_title_follows() {
    let theme = normal();
    let back = Key::named("back");
    for (width, open) in [(1280.0, false), (440.0, false), (440.0, true)] {
        let size = (width, 600.0);
        let view = built(&theme, size, |cx| {
            let button = view::col(back).size(32.0, 32.0);
            framed_with(cx, open, Some(button), 0.0)
        });
        let tree = laid_out(view, size);
        let lead = rect_of(&tree, back);
        let line = page::content_start(&theme, width);
        assert_eq!(lead.x, line, "{width} {open}");
        assert_eq!(rect_of(&tree, Key::named("first")).x, line);
        let next = if open {
            "t/search"
        } else {
            "t-heading-title-A section with a rather long title"
        };
        assert!(
            rect_of(&tree, Key::named(next)).x >= lead.x + lead.w,
            "{width} {open}"
        );
    }
}

/// One bar of every control a bar holds, keyed `bar-<name>`.
fn bar_of_controls(cx: &ViewCx<'_>) -> View {
    let name = |n: &str| Key::named(&format!("bar-{n}"));
    view::row(Key::named("bar"))
        .gap(cx.theme.spacing.sm)
        .child(button(name("button"), "Add", ButtonKind::Normal, true, cx))
        .child(segmented(name("segmented"), &["A", "B"], 0, cx))
        .child(select(name("select"), "Value", true, cx))
        .child(tool_button(
            name("tool"),
            "plus",
            Label::new("Add"),
            true,
            true,
            cx,
        ))
        .child(tool_switch(
            name("switch"),
            "plus",
            Label::new("On"),
            true,
            true,
            cx,
        ))
        .child(text_field(name("field"), FieldId(2), "Find", None, true, cx).width(120.0))
}

#[test]
fn bar_controls_share_one_height() {
    for density in Density::ALL {
        let theme = theme(density, Roundness::Current, 1.0);
        let tree = laid_out(built(&theme, WINDOW, bar_of_controls), WINDOW);
        for part in ["button", "segmented", "select", "field", "tool", "switch"] {
            let rect = rect_of(&tree, Key::named(&format!("bar-{part}")));
            assert_eq!(rect.h, theme.metrics.button, "{density:?} {part}");
        }
        assert_eq!(
            rect_of(&tree, Key::named("bar-tool")).w,
            theme.metrics.button,
            "{density:?}"
        );
    }
}

#[test]
fn bar_controls_are_8_apart() {
    let theme = normal();
    let tree = laid_out(
        built(&theme, (1200.0, 600.0), bar_of_controls),
        (1200.0, 600.0),
    );
    let parts = ["button", "segmented", "select", "tool", "switch"];
    for pair in parts.windows(2) {
        let before = rect_of(&tree, Key::named(&format!("bar-{}", pair[0])));
        let after = rect_of(&tree, Key::named(&format!("bar-{}", pair[1])));
        assert_eq!(
            after.x - (before.x + before.w),
            theme.spacing.sm,
            "{pair:?}"
        );
    }
}

#[test]
fn shell_controls_keep_their_heights() {
    for density in Density::ALL {
        let theme = Theme::with_look(&Default::default(), density, Roundness::Current);
        let tree = laid_out(built(&theme, WINDOW, bar_of_controls), WINDOW);
        let capsule = theme.control.capsule_height;
        for part in ["button", "segmented", "select"] {
            let rect = rect_of(&tree, Key::named(&format!("bar-{part}")));
            assert_eq!(rect.h, capsule, "{density:?} {part}");
        }
        assert_eq!(
            rect_of(&tree, Key::named("bar-field")).h,
            theme.metrics.field,
            "{density:?}"
        );
        if density == Density::Normal {
            assert_ne!(theme.metrics.field, theme.metrics.button);
        }
    }
}

#[test]
fn a_tall_row_pads_a_tall_lead() {
    let theme = normal();
    let lead = view::col(Key::named("cover")).size(48.0, 72.0);
    let row = |cx: &ViewCx<'_>| {
        celestina_app::controls::tall_row(
            Key::named("r"),
            vec![lead.clone()],
            celestina_app::controls::RowState::Static,
            cx,
        )
    };
    let tree = laid_out(built(&theme, WINDOW, row), WINDOW);
    assert_eq!(rect_of(&tree, Key::named("r")).h, 72.0 + 2.0 * 6.0);
}

#[test]
fn search_folds_before_trailing_controls_cut_the_title() {
    let theme = normal();
    let size = (900.0, 600.0);
    let shown = |taken| {
        let tree = laid_out(
            built(&theme, size, |cx| framed_with(cx, false, None, taken)),
            size,
        );
        tree.node_by_key(search_field()).is_some()
    };
    assert!(shown(0.0));
    assert!(!shown(300.0));
}

#[test]
fn a_long_title_elides_before_the_controls_after_it_shrink() {
    let theme = normal();
    let controls = || {
        view::row(Key::named("controls"))
            .gap(8.0)
            .child(view::col(Key::named("tabs")).size(225.0, 36.0))
            .child(view::col(Key::named("scope")).size(120.0, 36.0))
    };
    for width in [720.0, 800.0] {
        let size = (width, 600.0);
        let view = built(&theme, size, |cx| {
            let spec = Frame {
                brand: Some("Demo"),
                leading: None,
                title: "A section with a rather long title that cannot fit beside them",
                search: None,
                search_open: false,
                trailing: Some(controls()),
                trailing_width: 353.0,
                nav: Some(side_list(cx.theme, cx.size.0)),
                content: view::col(Key::named("body")).grow(),
            };
            frame("t", spec, cx)
        });
        let tree = laid_out(view, size);
        assert_eq!(rect_of(&tree, Key::named("tabs")).w, 225.0, "{width}");
        let scope = rect_of(&tree, Key::named("scope"));
        assert_eq!(scope.w, 120.0, "{width}");
        assert!(scope.x + scope.w <= width, "{width}: {scope:?}");
    }
}

#[test]
fn search_and_content_end_on_one_line() {
    for density in Density::ALL {
        for roundness in Roundness::ALL {
            let theme = theme(density, roundness, 1.0);
            let size = (1280.0, 600.0);
            let tree = laid_out(built(&theme, size, |cx| framed(cx, false)), size);
            let field = rect_of(&tree, Key::named("t/search"));
            let body = rect_of(&tree, Key::named("first"));
            assert_eq!(
                field.x + field.w,
                body.x + body.w,
                "{density:?} {roundness:?}"
            );
        }
    }
}

#[test]
fn a_text_area_is_a_wrapping_editor_without_a_gutter() {
    let theme = normal();
    let view = built(&theme, WINDOW, |cx| {
        text_area(Key::named("notes"), celestina_ui::EditorId(3), 88.0, cx)
    });
    let style = view.children.last().and_then(|v| match &v.kind {
        ViewKind::Editor { style, .. } => Some(*style),
        _ => None,
    });
    assert!(style.is_some_and(|s| s.wrap && !s.gutter));
}
