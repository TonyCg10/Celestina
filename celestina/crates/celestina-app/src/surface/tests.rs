use std::time::{Duration, Instant};

use celestina_paint::{TextStyle, Theme};
use celestina_tokens::generated::control;
use celestina_ui::{view, Interaction, Key, Tree, UiEvent, View, BTN_LEFT};
use celestina_wayland::{InputEvent, Modifiers};

use super::*;
use crate::controls::field::part;
use crate::controls::{
    button, check_capsule, icon_toggle, secret_text_field_of_enabled, slider, text_field,
    text_field_of, ButtonKind, Label, SliderSpec, ToggleGlyph,
};
use crate::motion::Glide;
use celestina_ui::{FieldId, SecretFieldState, ViewKind};

/// The surface's logical size in these tests.
const SIZE: (f32, f32) = (400.0, 200.0);
/// The width and height of a test row.
const ROW_W: f32 = 200.0;
const ROW_H: f32 = 40.0;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * s.chars().count() as f32, 16.0)
}

fn look(theme: &Theme, reduced_motion: bool) -> SurfaceLook<'_> {
    SurfaceLook {
        theme,
        size: SIZE,
        text_scale: 1.0,
        reduced_motion,
    }
}

/// An interactive, focusable row `ROW_W` by `ROW_H`.
fn row(key: Key) -> View {
    view::row(key)
        .width(ROW_W)
        .height(ROW_H)
        .interactive()
        .focusable()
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

fn key_event(keysym: u32, modifiers: Modifiers) -> InputEvent {
    InputEvent::Key {
        keysym,
        code: 0,
        utf8: None,
        modifiers,
        pressed: true,
        serial: 1,
    }
}

fn press(keysym: u32) -> InputEvent {
    key_event(keysym, Modifiers::default())
}

#[test]
fn a_surface_builds_a_view_that_reads_the_trees_highlight() {
    let theme = Theme::dark();
    let now = Instant::now();
    let (a, b) = (Key::named("a"), Key::named("b"));
    let mut tree = tree_of(&theme, column([row(a), row(b)]), now);
    let mut input = Interaction::new();
    // Over the middle of `a`, the first row.
    input.pointer(
        &mut tree,
        &InputEvent::PointerMotion {
            x: ROW_W / 2.0,
            y: ROW_H / 2.0,
        },
        now,
    );
    let surface = ControlSurface::new();
    let (lit_a, lit_b) = surface.build(&look(&theme, false), &tree, now, |cx| {
        (cx.lit(a), cx.lit(b))
    });
    assert!(lit_a.hovered);
    assert!(!lit_b.hovered);
}

#[test]
fn a_glide_asked_for_again_next_frame_travels_and_is_animating_until_it_lands() {
    let theme = Theme::dark();
    let t0 = Instant::now();
    let key = Key::named("glider");
    let tree = tree_of(&theme, column([row(key)]), t0);
    let surface = ControlSurface::new();
    let look = look(&theme, false);
    let glide = Glide::linear(ms(100));
    let at = |now: Instant, target: f32| {
        surface.build(&look, &tree, now, |cx| cx.glide(key, 0, target, glide))
    };
    assert_eq!(at(t0, 0.0), 0.0);
    assert!(!surface.is_animating(t0));
    assert_eq!(at(t0, 1.0), 0.0);
    assert!(surface.is_animating(t0));
    let half = at(t0 + ms(50), 1.0);
    assert!((half - 0.5).abs() < 1e-3, "{half}");
    assert!(surface.is_animating(t0 + ms(50)));
    assert_eq!(at(t0 + ms(150), 1.0), 1.0);
    assert!(!surface.is_animating(t0 + ms(150)));
}

#[test]
fn under_reduced_motion_a_changed_target_is_not_animating() {
    let theme = Theme::dark();
    let now = Instant::now();
    let key = Key::named("glider");
    let tree = tree_of(&theme, column([row(key)]), now);
    let surface = ControlSurface::new();
    let look = look(&theme, true);
    let glide = Glide::standard(ms(300));
    surface.build(&look, &tree, now, |cx| cx.glide(key, 0, 0.0, glide));
    let value = surface.build(&look, &tree, now, |cx| cx.glide(key, 0, 1.0, glide));
    assert_eq!(value, 1.0);
    assert!(!surface.is_animating(now));
}

#[test]
fn a_pointer_press_on_a_slider_node_emits_the_level_under_it_and_a_drag_past_the_end_pins_max() {
    let theme = Theme::dark();
    let now = Instant::now();
    let key = Key::named("slider");
    let surface = ControlSurface::new();
    let root = surface.build(&look(&theme, false), &Tree::new(false, &theme), now, |cx| {
        cx.slides(key, 3, 10);
        column([row(key)])
    });
    let mut tree = tree_of(&theme, root, now);
    let mut input = Interaction::new();
    let y = ROW_H / 2.0;
    // A press three quarters along asks for level 8 of 10 (7.5 rounded).
    let x = ROW_W * 0.75;
    input.pointer(&mut tree, &InputEvent::PointerMotion { x, y }, now);
    let ev = InputEvent::PointerPress {
        x,
        y,
        button: BTN_LEFT,
        serial: 1,
    };
    let events = input.pointer(&mut tree, &ev, now);
    let events = surface.pointer(&ev, &tree, events);
    assert!(
        events.contains(&UiEvent::SliderChanged(key, 8)),
        "{events:?}"
    );
    // Dragged past the right end: the level pins at max.
    let ev = InputEvent::PointerMotion { x: ROW_W * 3.0, y };
    let events = input.pointer(&mut tree, &ev, now);
    let events = surface.pointer(&ev, &tree, events);
    assert!(
        events.contains(&UiEvent::SliderChanged(key, 10)),
        "{events:?}"
    );
    // Further out asks for nothing new.
    let ev = InputEvent::PointerMotion { x: ROW_W * 4.0, y };
    let events = input.pointer(&mut tree, &ev, now);
    let events = surface.pointer(&ev, &tree, events);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, UiEvent::SliderChanged(..))),
        "{events:?}"
    );
    // The release ends the drag; the slider's click is not reported.
    let ev = InputEvent::PointerRelease {
        x: ROW_W / 2.0,
        y,
        button: BTN_LEFT,
        serial: 2,
    };
    let events = input.pointer(&mut tree, &ev, now);
    let events = surface.pointer(&ev, &tree, events);
    assert!(!events.contains(&UiEvent::Click(key)), "{events:?}");
    let ev = InputEvent::PointerMotion { x: 0.0, y };
    let events = input.pointer(&mut tree, &ev, now);
    let events = surface.pointer(&ev, &tree, events);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, UiEvent::SliderChanged(..))),
        "{events:?}"
    );
}

#[test]
fn a_slider_key_steps_and_page_keys_move_a_tenth() {
    let theme = Theme::dark();
    let now = Instant::now();
    let key = Key::named("slider");
    let surface = ControlSurface::new();
    let root = surface.build(&look(&theme, false), &Tree::new(false, &theme), now, |cx| {
        cx.slides(key, 50, 100);
        column([row(key)])
    });
    let mut tree = tree_of(&theme, root, now);
    // Unfocused, the surface takes nothing.
    assert_eq!(surface.key(&press(XKB_KEY_RIGHT), &mut tree), None);
    assert!(Interaction::new().focus_key(&mut tree, key));
    let changed = |level| Some(vec![UiEvent::SliderChanged(key, level)]);
    assert_eq!(surface.key(&press(XKB_KEY_RIGHT), &mut tree), changed(51));
    assert_eq!(surface.key(&press(XKB_KEY_PAGE_UP), &mut tree), changed(61));
    assert_eq!(
        surface.key(&press(XKB_KEY_PAGE_DOWN), &mut tree),
        changed(51)
    );
    assert_eq!(surface.key(&press(XKB_KEY_DOWN), &mut tree), changed(50));
    assert_eq!(surface.key(&press(XKB_KEY_END), &mut tree), changed(100));
    // At the end a step is taken and asks for nothing.
    assert_eq!(surface.key(&press(XKB_KEY_UP), &mut tree), Some(Vec::new()));
    assert_eq!(surface.key(&press(XKB_KEY_HOME), &mut tree), changed(0));
    // Enter is taken and does nothing; a modifier leaves the key alone.
    assert_eq!(
        surface.key(&press(XKB_KEY_RETURN), &mut tree),
        Some(Vec::new())
    );
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    assert_eq!(
        surface.key(&key_event(XKB_KEY_RIGHT, ctrl), &mut tree),
        None
    );
}

#[test]
fn an_arrow_in_a_group_moves_the_focus_and_activates_the_neighbour() {
    let theme = Theme::dark();
    let now = Instant::now();
    let [a, b, c] = ["a", "b", "c"].map(Key::named);
    let surface = ControlSurface::new();
    let root = surface.build(&look(&theme, false), &Tree::new(false, &theme), now, |cx| {
        cx.neighbours(a, None, Some(b));
        cx.neighbours(b, Some(a), Some(c));
        cx.neighbours(c, Some(b), None);
        column([row(a), row(b), row(c)])
    });
    let mut tree = tree_of(&theme, root, now);
    let focused = |tree: &Tree| tree.highlight().focused.map(|id| tree.key_of(id));
    assert!(Interaction::new().focus_key(&mut tree, b));
    assert_eq!(
        surface.key(&press(XKB_KEY_LEFT), &mut tree),
        Some(vec![UiEvent::Activate(a)])
    );
    assert_eq!(focused(&tree), Some(a));
    // At the group's end the key is taken and nothing moves.
    assert_eq!(
        surface.key(&press(XKB_KEY_LEFT), &mut tree),
        Some(Vec::new())
    );
    assert_eq!(focused(&tree), Some(a));
    assert_eq!(
        surface.key(&press(XKB_KEY_RIGHT), &mut tree),
        Some(vec![UiEvent::Activate(b)])
    );
    assert_eq!(focused(&tree), Some(b));
    // Up is neither a group's key nor, here, a slider's.
    assert_eq!(surface.key(&press(XKB_KEY_UP), &mut tree), None);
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
fn build_focused_lights_the_given_key_and_not_the_trees_focus() {
    let theme = Theme::dark();
    let now = Instant::now();
    let (a, b) = (Key::named("a"), Key::named("b"));
    let mut tree = tree_of(&theme, column([row(a), row(b)]), now);
    let mut input = Interaction::new();
    assert!(input.focus_key(&mut tree, a));
    // The pointer over `a`, the first row.
    input.pointer(
        &mut tree,
        &InputEvent::PointerMotion {
            x: ROW_W / 2.0,
            y: ROW_H / 2.0,
        },
        now,
    );
    let surface = ControlSurface::new();
    let (lit_a, lit_b) = surface.build_focused(&look(&theme, false), &tree, now, Some(b), |cx| {
        (cx.lit(a), cx.lit(b))
    });
    assert!(!lit_a.focused, "the tree's focus is not the owner's");
    assert!(lit_b.focused);
    // Hover and press still come from the tree.
    assert!(lit_a.hovered);
    assert!(!lit_b.hovered);

    let (lit_a, lit_b) = surface.build_focused(&look(&theme, false), &tree, now, None, |cx| {
        (cx.lit(a), cx.lit(b))
    });
    assert!(!lit_a.focused && !lit_b.focused);
    assert!(lit_a.hovered);
}

/// The node keyed `key` under `view`.
fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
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
