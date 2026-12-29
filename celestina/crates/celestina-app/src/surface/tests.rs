use std::time::Instant;

use celestina_paint::Theme;
use celestina_tokens::generated::control;
use celestina_ui::{view, Key, Tree, View};

use crate::controls::field::part;
use crate::controls::testing::measure;
use crate::controls::{
    button, check_capsule, icon_toggle, secret_text_field_of_enabled, slider, text_field,
    text_field_of, ButtonKind, Label, SliderSpec, ToggleGlyph,
};
use celestina_app_contract::surface::*;
use celestina_ui::{FieldId, SecretFieldState, ViewKind};

/// The surface's logical size in these tests.
const SIZE: (f32, f32) = (400.0, 200.0);
/// The width of a test row.
const ROW_W: f32 = 200.0;

fn look(theme: &Theme, reduced_motion: bool) -> SurfaceLook<'_> {
    SurfaceLook {
        theme,
        size: SIZE,
        text_scale: 1.0,
        reduced_motion,
    }
}

/// A column of `rows` at the origin, applied to a new tree and laid out.
fn tree_of(theme: &Theme, root: View, now: Instant) -> Tree {
    let mut tree = Tree::new(false, theme);
    tree.apply(root, now);
    tree.layout_measured(SIZE, measure);
    tree
}

fn column(rows: impl IntoIterator<Item = View>) -> View {
    view::col(Key::named("column")).children(rows)
}

/// The node keyed `key` under `view`.
fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

#[test]
fn the_seam_keeps_token_sizes_at_text_scale_1_3() {
    let now = Instant::now();
    let [action, level, name, wifi, quiet] =
        ["action", "level", "name", "wifi", "quiet"].map(Key::named);
    for scale in [1.0_f32, 1.3] {
        let theme = Theme::dark().scaled(f64::from(scale));
        let look = SurfaceLook {
            theme: &theme,
            size: SIZE,
            text_scale: scale,
            reduced_motion: false,
        };
        let surface = ControlSurface::new();
        let root = surface.build(&look, &Tree::new(false, &theme), now, |cx| {
            let spec = SliderSpec {
                level: 40,
                max: 100,
                mark: None,
                glyph: None,
                muted: None,
            };
            view::col(Key::named("form"))
                .width(ROW_W)
                .child(button(action, "Connect", ButtonKind::Main, true, cx))
                .child(slider(level, &spec, true, cx))
                .child(text_field(name, FieldId(1), "Name", None, true, cx))
                .child(icon_toggle(
                    wifi,
                    ToggleGlyph::Wifi,
                    Label::new("Wi-Fi"),
                    true,
                    true,
                    cx,
                ))
                .child(check_capsule(quiet, false, true, cx))
        });
        let tree = tree_of(&theme, root, now);
        let size = |key| {
            let rect = tree.rect(tree.node_by_key(key).expect("the control is in the tree"));
            (rect.w, rect.h)
        };
        assert_eq!(size(action).1, control::CAPSULE_BUTTON_HEIGHT, "x{scale}");
        assert_eq!(size(level), (ROW_W, control::SLIDER_HEIGHT), "x{scale}");
        assert_eq!(size(name).1, control::FIELD_HEIGHT, "x{scale}");
        assert_eq!(
            size(wifi),
            (control::ICON_TOGGLE_SIZE, control::ICON_TOGGLE_SIZE),
            "x{scale}"
        );
        assert_eq!(
            size(quiet),
            (control::CHECK_CAPSULE_WIDTH, control::CHECK_CAPSULE_HEIGHT),
            "x{scale}"
        );
    }
}

#[test]
fn build_focused_draws_the_focus_line_of_a_field_the_owner_focuses() {
    let theme = Theme::dark();
    let now = Instant::now();
    let (name, password) = (Key::named("name"), Key::named("password"));
    let tree = Tree::new(false, &theme);
    let surface = ControlSurface::new();
    let share = |root: &View, key: Key| match find(root, part(key, "line")) {
        Some(line) => line.style.size.width.value(),
        None => panic!("the field draws its line"),
    };
    for focused in [name, password] {
        let root = surface.build_focused(&look(&theme, true), &tree, now, Some(focused), |cx| {
            column([
                text_field_of(name, "Ada", "Name", None, true, cx),
                secret_text_field_of_enabled(
                    password,
                    SecretFieldState::Empty,
                    "Password",
                    None,
                    true,
                    cx,
                ),
            ])
        });
        let other = if focused == name { password } else { name };
        assert_eq!(share(&root, focused), 1.0);
        assert_eq!(share(&root, other), 0.0);
        assert!(matches!(
            find(&root, part(focused, "line")).map(|line| &line.kind),
            Some(ViewKind::Box { .. })
        ));
    }
}

#[test]
fn the_shell_fields_keep_their_token_size_at_text_scale_1_3() {
    let now = Instant::now();
    let [name, password] = ["name", "password"].map(Key::named);
    for scale in [1.0_f32, 1.3] {
        let theme = Theme::dark().scaled(f64::from(scale));
        let look = SurfaceLook {
            theme: &theme,
            size: SIZE,
            text_scale: scale,
            reduced_motion: false,
        };
        for error in [None, Some("Wrong password")] {
            for enabled in [true, false] {
                let surface = ControlSurface::new();
                let root =
                    surface.build_focused(&look, &Tree::new(false, &theme), now, None, |cx| {
                        view::col(Key::named("form"))
                            .width(ROW_W)
                            .child(text_field_of(name, "Ada", "Name", error, enabled, cx))
                            .child(secret_text_field_of_enabled(
                                password,
                                SecretFieldState::HasContent { dots: 3 },
                                "Password",
                                error,
                                enabled,
                                cx,
                            ))
                    });
                let tree = tree_of(&theme, root, now);
                let size = |key| {
                    let rect =
                        tree.rect(tree.node_by_key(key).expect("the control is in the tree"));
                    (rect.w, rect.h)
                };
                for key in [name, password] {
                    let at = format!("x{scale} {error:?} {enabled}");
                    assert_eq!(size(key), (ROW_W, control::FIELD_HEIGHT), "{at}");
                    assert_eq!(
                        size(part(key, "plate")),
                        (ROW_W, control::FIELD_HEIGHT),
                        "{at}"
                    );
                }
            }
        }
    }
}
