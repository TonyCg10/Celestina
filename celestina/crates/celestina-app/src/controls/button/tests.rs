use celestina_paint::Role;
use celestina_tokens::generated::{control, opacity};
use celestina_ui::{DrawShape, Key, TextFit, UiEvent, View, ViewKind};

use super::*;
use crate::controls::testing::{Bench, Stage, XKB_KEY_RETURN, XKB_KEY_SPACE};

fn key() -> Key {
    Key::named("button")
}

fn stage(kind: ButtonKind, enabled: bool) -> Stage {
    Stage::new(move |cx| button(key(), "Save", kind, enabled, cx))
}

fn icon_stage(enabled: bool) -> Stage {
    Stage::new(move |cx| {
        icon_button(
            key(),
            "check",
            Label::new("Check").off_because("Nothing"),
            enabled,
            cx,
        )
    })
}

const KINDS: [ButtonKind; 4] = [
    ButtonKind::Normal,
    ButtonKind::Main,
    ButtonKind::Cancel,
    ButtonKind::Destructive,
];

/// The parts a control draws.
fn parts(view: &View) -> &[celestina_ui::DrawPart] {
    match &view.kind {
        ViewKind::Draw { parts, .. } => parts,
        _ => &[],
    }
}

/// The share of `role` in the colour of `ink`.
fn share_of(ink: celestina_ui::Ink, role: Role) -> f32 {
    let from = if ink.role == role { 1.0 - ink.mix } else { 0.0 };
    let to = if ink.toward == role { ink.mix } else { 0.0 };
    (from + to) * ink.alpha
}

/// The share of `role` in the button's plate.
fn share(view: &View, role: Role) -> f32 {
    parts(view)
        .iter()
        .filter(|part| matches!(part.shape, DrawShape::Plate { .. }))
        .map(|part| share_of(part.ink, role))
        .sum()
}

fn plate(bench: &Bench<Stage>, role: Role) -> f32 {
    share(bench.view(), role)
}

/// The hairline the button strokes now: the role most of its rim is in.
fn edge(bench: &Bench<Stage>) -> Option<Role> {
    parts(bench.view()).iter().find_map(|part| {
        let ink = part.ink;
        let rim = matches!(part.shape, DrawShape::Rim { .. }) && ink.alpha > 0.0;
        rim.then_some(if ink.mix < 0.5 { ink.role } else { ink.toward })
    })
}

/// The roles a kind's plate takes at rest (if it has one), under the
/// pointer and held down.
fn roles(kind: ButtonKind) -> (Option<Role>, Role, Role) {
    match kind {
        ButtonKind::Normal => (
            Some(Role::ControlFill),
            Role::ControlHover,
            Role::ControlPressed,
        ),
        ButtonKind::Main => (Some(Role::Accent), Role::AccentHover, Role::AccentPressed),
        ButtonKind::Cancel => (
            Some(Role::ControlFill),
            Role::ControlHover,
            Role::ControlPressed,
        ),
        ButtonKind::Destructive => (Some(Role::Danger), Role::DangerHover, Role::DangerPressed),
    }
}

#[test]
fn button_has_the_token_size() {
    for kind in KINDS {
        for mut bench in [
            Bench::new(stage(kind, true)),
            Bench::larger(stage(kind, true)),
        ] {
            bench.frame();
            let rect = bench.rect(key());
            assert_eq!(rect.h, control::WINDOW_CAPSULE_BUTTON_HEIGHT, "{kind:?}");
            assert!(
                rect.w > 2.0 * control::WINDOW_BUTTON_PADDING_HORIZONTAL,
                "{kind:?}"
            );
        }
    }
}

#[test]
fn button_reports_hover_and_press() {
    for kind in KINDS {
        let (rest, hover, pressed) = roles(kind);
        let mut bench = Bench::new(stage(kind, true));
        if let Some(rest) = rest {
            assert_eq!(plate(&bench, rest), 1.0, "{kind:?} rests on its fill");
        }
        assert_eq!(plate(&bench, hover), 0.0, "{kind:?}");
        bench.hover(key());
        assert!(bench.is_animating(), "{kind:?} travels");
        bench.advance(150);
        assert_eq!(plate(&bench, hover), 1.0, "{kind:?} hovered");
        if let Some(rest) = rest {
            assert_eq!(plate(&bench, rest), 0.0, "{kind:?} hovered");
        }
        assert!(!bench.is_animating(), "{kind:?} landed");
        bench.press(key());
        bench.advance(150);
        assert_eq!(plate(&bench, pressed), 1.0, "{kind:?} pressed");
        bench.release(key());
        assert_eq!(clicks(&bench), 1, "{kind:?}");
    }
}

#[test]
fn a_button_hairline_is_the_ordinary_one_and_goes_when_pressed() {
    let mut bench = Bench::new(stage(ButtonKind::Normal, true));
    assert_eq!(edge(&bench), Some(Role::HairlineControl));
    bench.hover(key());
    bench.advance(150);
    assert_eq!(edge(&bench), Some(Role::HairlineControlHover));
    bench.press(key());
    bench.advance(150);
    assert_eq!(edge(&bench), None);
    for kind in [ButtonKind::Main, ButtonKind::Destructive] {
        let mut bench = Bench::new(stage(kind, true));
        assert_eq!(edge(&bench), None, "{kind:?}");
        bench.hover(key());
        assert_eq!(edge(&bench), None, "{kind:?}");
    }
    let cancel = Bench::new(stage(ButtonKind::Cancel, true));
    assert_eq!(edge(&cancel), Some(Role::HairlineControl));
}

#[test]
fn a_posed_button_shows_its_state_without_the_pointer() {
    let mut bench = Bench::new(Stage::new(|cx| {
        cx.pose(key(), crate::Pose::Pressed);
        button(key(), "Save", ButtonKind::Main, true, cx)
    }));
    bench.frame();
    assert_eq!(plate(&bench, Role::AccentPressed), 1.0);
    assert!(!bench.is_animating());
}

#[test]
fn button_is_reachable_and_activated_from_the_keyboard() {
    let mut bench = Bench::new(stage(ButtonKind::Normal, true));
    assert_eq!(bench.focused(), None);
    bench.tab();
    assert_eq!(bench.focused(), Some(key()));
    let view = bench.view_of(key()).expect("the button");
    assert!(view.interactive && view.focusable);
    assert!(view.ring_outset > 0.0, "the ring goes around the capsule");
    bench.key(XKB_KEY_RETURN);
    bench.key(XKB_KEY_SPACE);
    assert_eq!(
        bench.events(),
        [UiEvent::Activate(key()), UiEvent::Activate(key())]
    );
}

#[test]
fn button_disabled_takes_no_input_and_no_focus() {
    for kind in KINDS {
        let mut bench = Bench::new(stage(kind, false));
        let view = bench.view_of(key()).expect("the button");
        assert!(!view.interactive && !view.focusable, "{kind:?}");
        bench.hover(key());
        bench.click(key());
        bench.tab();
        bench.key(XKB_KEY_RETURN);
        assert!(bench.events().is_empty(), "{kind:?}");
        assert_eq!(bench.focused(), None, "{kind:?}");
        bench.advance(150);
        let (_, hover, _) = roles(kind);
        assert_eq!(plate(&bench, hover), 0.0, "{kind:?} stays at rest");
    }
}

#[test]
fn a_disabled_button_is_dimmed_and_a_disabled_main_one_has_its_own_colours() {
    let bench = Bench::new(stage(ButtonKind::Normal, false));
    assert_eq!(plate(&bench, Role::ControlFill), 1.0);
    assert_eq!(edge(&bench), None);
    assert_eq!(bench.view().opacity, opacity::DISABLED);
    let bench = Bench::new(stage(ButtonKind::Main, false));
    assert_eq!(plate(&bench, Role::AccentDisabledFill), 1.0);
    assert_eq!(plate(&bench, Role::Accent), 0.0);
    assert_eq!(bench.view().opacity, 1.0);
    let label = bench.view_of(Key::named("label")).expect("the label");
    assert!(matches!(
        label.kind,
        ViewKind::Text { ref style, .. } if style.role == Role::AccentDisabledInk
    ));
}

#[test]
fn button_does_not_animate_under_reduced_motion() {
    for kind in KINDS {
        let (_, hover, pressed) = roles(kind);
        let mut bench = Bench::reduced(stage(kind, true));
        bench.hover(key());
        assert!(!bench.is_animating(), "{kind:?}");
        assert_eq!(plate(&bench, hover), 1.0, "{kind:?} at once");
        bench.press(key());
        assert!(!bench.is_animating(), "{kind:?}");
        assert_eq!(plate(&bench, pressed), 1.0, "{kind:?} at once");
    }
}

#[test]
fn the_main_button_is_the_only_solid_accent_fill() {
    fn accent(view: &View) -> bool {
        let own = match &view.kind {
            ViewKind::Draw { .. } => share(view, Role::Accent) > 0.0,
            ViewKind::Box { fill, .. } => *fill == Some(Role::Accent),
            _ => false,
        };
        own || view.children.iter().any(accent)
    }
    for kind in KINDS {
        let bench = Bench::new(stage(kind, true));
        assert_eq!(accent(bench.view()), kind == ButtonKind::Main, "{kind:?}");
    }
    let bench = Bench::new(stage(ButtonKind::Main, false));
    assert!(!accent(bench.view()), "a disabled one is not solid");
}

#[test]
fn the_destructive_button_is_a_danger_fill_with_its_own_ink() {
    let bench = Bench::new(stage(ButtonKind::Destructive, true));
    assert_eq!(plate(&bench, Role::Danger), 1.0);
    let label = bench.view_of(Key::named("label")).expect("the label");
    assert!(matches!(
        label.kind,
        ViewKind::Text { ref style, .. } if style.role == Role::DangerInk
    ));
}

#[test]
fn a_long_button_label_is_cut_with_an_ellipsis() {
    let long = "x".repeat(200);
    let mut bench = Bench::new(Stage::new(move |cx| {
        button(key(), &long, ButtonKind::Normal, true, cx)
    }));
    bench.frame();
    let label = bench.view_of(Key::named("label")).expect("the label");
    assert!(matches!(
        label.kind,
        ViewKind::Text {
            fit: TextFit::End,
            ..
        }
    ));
    let (capsule, text) = (bench.rect(key()), bench.rect(Key::named("label")));
    assert!(capsule.w <= crate::controls::testing::SIZE.0);
    assert!(text.x + text.w <= capsule.x + capsule.w, "{text:?}");
}

#[test]
fn buttons_follow_density() {
    use celestina_settings::{Appearance, Density};
    for (density, height) in [
        (Density::Compact, 30.0),
        (Density::Normal, 36.0),
        (Density::Roomy, 42.0),
    ] {
        let appearance = Appearance {
            density,
            ..Appearance::default()
        };
        let mut bench = Bench::with(stage(ButtonKind::Normal, true), appearance);
        bench.frame();
        assert_eq!(bench.rect(key()).h, height, "{density:?}");
    }
}

#[test]
fn icon_button_has_the_token_size() {
    for mut bench in [
        Bench::new(icon_stage(true)),
        Bench::larger(icon_stage(true)),
    ] {
        bench.frame();
        let rect = bench.rect(key());
        assert_eq!(
            (rect.w, rect.h),
            (control::ICON_BUTTON_SIZE, control::ICON_BUTTON_SIZE)
        );
    }
}

/// The clicks the button was told of.
fn clicks(bench: &Bench<Stage>) -> usize {
    bench
        .events()
        .iter()
        .filter(|ev| **ev == UiEvent::Click(key()))
        .count()
}

fn plate_ink(bench: &Bench<Stage>) -> celestina_ui::Ink {
    match &bench.view().kind {
        ViewKind::Draw { parts, .. } => parts[0].ink,
        other => panic!("not a drawing: {other:?}"),
    }
}

#[test]
fn icon_button_reports_hover_and_press() {
    let mut bench = Bench::new(icon_stage(true));
    assert_eq!(plate_ink(&bench).alpha, 0.0, "no plate at rest");
    bench.hover(key());
    bench.advance(150);
    let ink = plate_ink(&bench);
    assert_eq!(
        (ink.toward, ink.mix, ink.alpha),
        (Role::SurfaceHover, 1.0, 1.0)
    );
    bench.press(key());
    bench.advance(150);
    let ink = plate_ink(&bench);
    assert_eq!(
        (ink.toward, ink.mix, ink.alpha),
        (Role::ControlPressed, 1.0, 1.0)
    );
    bench.release(key());
    assert_eq!(clicks(&bench), 1);
    bench.leave();
    bench.advance(150);
    assert_eq!(plate_ink(&bench).alpha, 0.0);
}

#[test]
fn icon_button_is_reachable_and_activated_from_the_keyboard() {
    let mut bench = Bench::new(icon_stage(true));
    bench.tab();
    assert_eq!(bench.focused(), Some(key()));
    assert!(bench.view().ring_outset > 0.0);
    bench.key(XKB_KEY_RETURN);
    assert_eq!(bench.events(), [UiEvent::Activate(key())]);
}

#[test]
fn icon_button_disabled_takes_no_input_and_no_focus() {
    let mut bench = Bench::new(icon_stage(false));
    assert!(!bench.view().interactive && !bench.view().focusable);
    assert_eq!(bench.view().opacity, opacity::DISABLED);
    bench.click(key());
    bench.tab();
    bench.key(XKB_KEY_RETURN);
    assert!(
        bench
            .events()
            .iter()
            .all(|ev| matches!(ev, UiEvent::HoverChanged(..))),
        "a hover is all a disabled control answers"
    );
    assert_eq!(bench.focused(), None);
    bench.advance(150);
    assert_eq!(plate_ink(&bench).alpha, 0.0);
}

#[test]
fn a_disabled_icon_button_is_hover_only() {
    let mut bench = Bench::new(icon_stage(false));
    assert!(bench.view().hover_only);
    assert_eq!(
        bench.tree().label_of(key()).map(|l| l.as_str()),
        Some("Check · Nothing")
    );
    bench.hover(key());
    bench.advance(150);
    assert_eq!(plate_ink(&bench).alpha, 0.0, "no hover plate while off");
    bench.press(key());
    bench.release(key());
    bench.tab();
    assert!(
        bench
            .events()
            .iter()
            .all(|ev| matches!(ev, UiEvent::HoverChanged(..))),
        "a hover is all a disabled control answers"
    );
    assert_eq!(bench.focused(), None);
    let on = Bench::new(icon_stage(true));
    assert!(!on.view().hover_only);
    assert_eq!(on.tree().label_of(key()).map(|l| l.as_str()), Some("Check"));
}

#[test]
fn icon_button_does_not_animate_under_reduced_motion() {
    let mut bench = Bench::reduced(icon_stage(true));
    bench.hover(key());
    assert!(!bench.is_animating());
    assert_eq!(plate_ink(&bench).alpha, 1.0);
    bench.press(key());
    assert!(!bench.is_animating());
}

#[test]
fn icon_button_draws_its_icon_in_the_middle() {
    let bench = Bench::new(icon_stage(true));
    let icon = bench.view_of(Key::named("icon")).expect("the icon");
    assert!(
        matches!(icon.kind, ViewKind::Icon { size, .. } if size == celestina_tokens::generated::icon::SM)
    );
    let (button, icon) = (bench.rect(key()), bench.rect(Key::named("icon")));
    let (cx, cy) = (button.x + button.w / 2.0, button.y + button.h / 2.0);
    assert!((icon.x + icon.w / 2.0 - cx).abs() < 0.01);
    assert!((icon.y + icon.h / 2.0 - cy).abs() < 0.01);
}

#[test]
fn a_button_label_sits_inside_the_capsule_padding() {
    let mut bench = Bench::new(stage(ButtonKind::Normal, true));
    bench.frame();
    let (capsule, label) = (bench.rect(key()), bench.rect(Key::named("label")));
    let pad = control::WINDOW_BUTTON_PADDING_HORIZONTAL;
    assert_eq!(label.x - capsule.x, pad);
    assert_eq!(capsule.x + capsule.w - (label.x + label.w), pad);
}

#[test]
fn a_capsule_with_an_icon_puts_it_before_the_label_in_its_ink() {
    for kind in KINDS {
        let mut bench = Bench::new(Stage::new(move |cx| {
            button_with_icon(key(), "folder-open", "Open", kind, true, cx)
        }));
        bench.frame();
        let view = bench.view();
        let (glyph, label) = match view.children.as_slice() {
            [glyph, label] => (glyph, label),
            other => panic!("{kind:?}: {} children", other.len()),
        };
        let ViewKind::Icon {
            key: icon,
            tint,
            size,
        } = &glyph.kind
        else {
            panic!("{kind:?}: the first child is not an icon");
        };
        let ViewKind::Text { style, .. } = &label.kind else {
            panic!("{kind:?}: the second child is not the label");
        };
        assert_eq!(
            *icon,
            celestina_paint::IconKey::Semantic("folder-open"),
            "{kind:?}"
        );
        assert_eq!((*tint, *size), (Some(style.role), CAPSULE_ICON), "{kind:?}");
        assert_eq!(
            bench.rect(key()).h,
            control::WINDOW_CAPSULE_BUTTON_HEIGHT,
            "{kind:?}"
        );
    }
}

#[test]
fn window_capsule_is_36_with_18_padding() {
    let mut bench = Bench::new(stage(ButtonKind::Normal, true));
    bench.frame();
    let (capsule, label) = (bench.rect(key()), bench.rect(Key::named("label")));
    assert_eq!(capsule.h, 36.0);
    assert_eq!(label.x - capsule.x, 18.0);
    let view = bench.view_of(Key::named("label")).expect("the label");
    assert!(matches!(&view.kind, ViewKind::Text { style, .. } if style.size == 14.0));
}

#[test]
fn shell_button_is_32_high() {
    use crate::{ControlSurface, SurfaceLook};
    use celestina_ui::Tree;
    let theme = celestina_paint::Theme::dark();
    let tree = Tree::new(false, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (400.0, 200.0),
        text_scale: 1.0,
        reduced_motion: false,
    };
    let view = ControlSurface::new().build(&look, &tree, std::time::Instant::now(), |cx| {
        button(key(), "Save", ButtonKind::Normal, true, cx)
    });
    let ViewKind::Draw { .. } = &view.kind else {
        panic!("a button is a draw node");
    };
    assert_eq!(
        view.style.size.height,
        taffy::Dimension::length(32.0),
        "the shell's capsule height"
    );
    let label = &view.children[0];
    assert!(matches!(&label.kind, ViewKind::Text { style, .. } if style.size == 12.0));
}

#[test]
fn cancel_has_a_plate_at_rest() {
    let cancel = Bench::new(stage(ButtonKind::Cancel, true));
    let normal = Bench::new(stage(ButtonKind::Normal, true));
    let rest = plate(&cancel, Role::ControlFill);
    assert!(rest > 0.0);
    assert_eq!(rest, plate(&normal, Role::ControlFill));
}

/// The text shown in the capsule keyed `key()` and its accessible name.
fn shown_and_named(bench: &Bench<Stage>) -> (String, Option<String>) {
    let label = bench.view_of(Key::named("label")).expect("the label");
    let ViewKind::Text { text, .. } = &label.kind else {
        panic!("the label is text");
    };
    let name = bench.view_of(key()).expect("the capsule").label.as_ref();
    (text.clone(), name.map(|l| l.as_str().to_owned()))
}

#[test]
fn footer_label_elides_at_larger_text() {
    let whole = "Add a music folder to the library…";
    let room = celestina_app_kit::nav::footer_room(&celestina_paint::Theme::dark());
    let mut bench = Bench::larger(Stage::new(move |cx| {
        button_within(
            key(),
            Some("folder-plus"),
            whole,
            ButtonKind::Normal,
            true,
            room,
            cx,
        )
    }));
    bench.frame();
    let (_, name) = shown_and_named(&bench);
    let (capsule, label) = (bench.rect(key()), bench.rect(Key::named("label")));
    assert!(label.x + label.w <= capsule.x + capsule.w, "{label:?}");
    assert_eq!(name.as_deref(), Some(whole));
    assert!(bench.rect(key()).w <= room + 0.5);
}
