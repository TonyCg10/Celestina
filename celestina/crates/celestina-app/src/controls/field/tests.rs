use celestina_paint::Role;
use celestina_tokens::{control, icon, opacity};
use celestina_ui::{
    view, FieldId, Ink, Key, Secret, SecretField, SecretFieldState, SecretKey, UiEvent, View,
    ViewKind,
};
use celestina_wayland::{InputEvent, Modifiers};

use super::{
    error_key, icon_field, part, secret_text_field, secret_text_field_of,
    secret_text_field_of_enabled, select, text_field, text_field_of,
};
use crate::controls::testing::{Bench, Stage, XKB_KEY_RETURN};
use crate::{App, AppCx, Pose, SecretInput};

const FIELD: FieldId = FieldId(1);

/// `control` in a column as wide as a form's, as a form would place it.
fn wide(control: View) -> View {
    view::col(Key::named("form")).width(240.0).child(control)
}

fn field_key() -> Key {
    Key::named("name")
}

fn field_stage(error: Option<&'static str>) -> Stage {
    Stage::new(move |cx| wide(text_field(field_key(), FIELD, "Name", error, true, cx)))
}

fn disabled_field_stage() -> Stage {
    Stage::new(move |cx| wide(text_field(field_key(), FIELD, "Name", None, false, cx)))
}

fn select_key() -> Key {
    Key::named("profile")
}

fn select_stage(enabled: bool, pose: Option<Pose>) -> Stage {
    Stage::new(move |cx| {
        if let Some(pose) = pose {
            cx.pose(select_key(), pose);
        }
        select(select_key(), "Balanced", enabled, cx)
    })
}

/// An app that shows one password field.
struct Lock {
    input: SecretInput,
    events: Vec<UiEvent>,
}

impl Lock {
    fn new() -> Lock {
        Lock {
            input: SecretInput::new(Key::named("password")),
            events: Vec::new(),
        }
    }
}

impl App for Lock {
    type Message = ();

    fn view(&self, cx: &crate::ViewCx<'_>) -> View {
        wide(secret_text_field(&self.input, "Password", None, cx))
    }

    fn event(&mut self, ev: UiEvent, _cx: &mut AppCx<'_>) {
        self.events.push(ev);
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn secret(&mut self, key: Key) -> Option<&mut SecretInput> {
        (key == self.input.key()).then_some(&mut self.input)
    }
}

fn password() -> Key {
    Key::named("password")
}

/// The share of the frame's width the focus line of the control keyed `key`
/// covers.
fn line_share<A: App>(bench: &Bench<A>, key: Key) -> f32 {
    let line = bench
        .view_of(part(key, "edge"))
        .expect("the control draws its line");
    line.opacity
}

fn line_role<A: App>(bench: &Bench<A>, key: Key) -> Option<Role> {
    match bench.view_of(part(key, "edge"))?.kind {
        ViewKind::Box { stroke, .. } => stroke,
        _ => None,
    }
}

fn fill_ink<A: App>(bench: &Bench<A>, key: Key) -> Ink {
    match &bench
        .view_of(key)
        .expect("the control draws its plate")
        .kind
    {
        ViewKind::Draw { parts, .. } => parts[0].ink,
        other => panic!("not a drawing: {other:?}"),
    }
}

fn strings(view: &View, out: &mut Vec<String>) {
    match &view.kind {
        ViewKind::Text { text, .. } => out.push(text.clone()),
        ViewKind::Field { placeholder, .. } => out.push(placeholder.clone()),
        _ => {}
    }
    for child in &view.children {
        strings(child, out);
    }
}

#[test]
fn text_field_has_the_token_size() {
    for bench in [
        Bench::new(field_stage(None)),
        Bench::larger(field_stage(None)),
    ] {
        assert_eq!(bench.rect(field_key()).h, window_height());
        assert_eq!(bench.rect(part(field_key(), "plate")).h, window_height());
    }
}

#[test]
fn text_field_is_drawn_with_the_input_roles() {
    let bench = Bench::new(field_stage(None));
    match &bench.view_of(part(field_key(), "plate")).unwrap().kind {
        ViewKind::Box {
            fill,
            stroke,
            radius,
            ..
        } => {
            assert_eq!(*fill, Some(Role::InputFill));
            assert_eq!(*stroke, Some(Role::HairlineControlStrong));
            assert_eq!(*radius, control::FIELD_RADIUS);
        }
        other => panic!("not a box: {other:?}"),
    }
}

#[test]
fn text_field_reports_hover_and_press() {
    let mut bench = Bench::new(field_stage(None));
    bench.hover(field_key());
    assert!(bench
        .events()
        .contains(&UiEvent::HoverChanged(field_key(), true)));
    bench.press(field_key());
    assert_eq!(bench.focused(), Some(field_key()));
}

#[test]
fn text_field_is_reachable_and_activated_from_the_keyboard() {
    let mut bench = Bench::new(field_stage(None));
    bench.tab();
    assert_eq!(bench.focused(), Some(field_key()));
    bench.key(XKB_KEY_RETURN);
    assert_eq!(bench.events(), [UiEvent::Activate(field_key())]);
}

#[test]
fn typing_into_a_text_field_reaches_the_app_as_field_changed() {
    let mut bench = Bench::new(field_stage(None));
    bench.tab();
    bench.type_text("Ada");
    assert_eq!(bench.events(), vec![UiEvent::FieldChanged(FIELD); 3]);
    assert_eq!(bench.tree().field(FIELD).map(|f| f.text()), Some("Ada"));
}

#[test]
fn text_field_does_not_animate_under_reduced_motion() {
    let mut bench = Bench::reduced(field_stage(None));
    bench.tab();
    assert!(!bench.is_animating());
    assert_eq!(line_share(&bench, field_key()), 1.0);
}

#[test]
fn text_field_disabled_takes_no_input_and_no_focus() {
    let mut bench = Bench::new(disabled_field_stage());
    bench.hover(field_key());
    bench.click(field_key());
    bench.tab();
    bench.type_text("Ada");
    bench.key(XKB_KEY_RETURN);
    assert_eq!(bench.focused(), None);
    assert!(bench.events().is_empty());
    assert_eq!(bench.tree().field(FIELD).map(|f| f.text()), Some(""));
    let plate = bench.view_of(part(field_key(), "plate")).unwrap();
    assert_eq!(plate.opacity, opacity::DISABLED_CONTENT);
    let node = bench.view_of(field_key()).unwrap();
    assert!(!node.interactive && !node.focusable);
    assert_eq!(line_share(&bench, field_key()), 0.0);
}

#[test]
fn text_field_disabled_does_not_animate_under_reduced_motion() {
    let mut bench = Bench::reduced(disabled_field_stage());
    bench.tab();
    bench.click(field_key());
    assert!(!bench.is_animating());
    assert_eq!(line_share(&bench, field_key()), 0.0);
}

#[test]
fn the_focus_line_grows_over_the_normal_step() {
    let mut bench = Bench::new(field_stage(None));
    assert_eq!(line_share(&bench, field_key()), 0.0);
    assert_eq!(line_role(&bench, field_key()), Some(Role::Accent));
    bench.tab();
    assert!(bench.is_animating());
    bench.advance(100);
    let half = line_share(&bench, field_key());
    assert!(half > 0.0 && half < 1.0, "{half}");
    bench.advance(110);
    assert_eq!(line_share(&bench, field_key()), 1.0);
    assert!(!bench.is_animating());
}

#[test]
fn text_field_shows_its_error_line_and_keeps_its_height_without_one() {
    let calm = Bench::new(field_stage(None));
    assert!(calm.view_of(error_key(field_key())).is_none());
    assert_eq!(line_share(&calm, field_key()), 0.0);
    let calm_frame = calm.rect(part(field_key(), "frame"));
    assert_eq!(calm_frame.h, window_height());

    let bad = Bench::new(field_stage(Some("Already taken")));
    let text = bad
        .view_of(error_key(field_key()))
        .expect("the error shows");
    assert!(matches!(&text.kind, ViewKind::Text { text, .. } if text == "Already taken"));
    // The line stays under the field, in danger, without a focus.
    assert_eq!(line_share(&bad, field_key()), 1.0);
    assert_eq!(line_role(&bad, field_key()), Some(Role::Danger));
    let plate = bad.rect(part(field_key(), "plate"));
    assert_eq!(plate.h, window_height());
    let below = bad.rect(error_key(field_key()));
    assert!(below.y >= plate.y + plate.h, "{below:?} {plate:?}");
    assert!(bad.rect(part(field_key(), "frame")).h > calm_frame.h);
}

#[test]
fn a_secret_text_field_has_the_token_size() {
    for bench in [Bench::new(Lock::new()), Bench::larger(Lock::new())] {
        assert_eq!(bench.rect(password()).h, window_height());
        assert_eq!(bench.rect(part(password(), "plate")).h, window_height());
    }
}

#[test]
fn a_secret_text_field_shows_dots_and_never_its_text() {
    let mut bench = Bench::new(Lock::new());
    let mut seen = Vec::new();
    strings(bench.view(), &mut seen);
    assert_eq!(seen, ["Password"]);
    bench.tab();
    assert_eq!(bench.focused(), Some(password()));
    bench.type_text("hunter2");
    let mut seen = Vec::new();
    strings(bench.view(), &mut seen);
    assert_eq!(seen, ["\u{2022}".repeat(7)]);
    assert!(!format!("{:?}", bench.view()).contains("hunter"));
    assert!(!format!("{:?}", bench.tree().highlight()).contains("hunter"));
}

#[test]
fn a_secret_text_field_is_reachable_and_activated_from_the_keyboard() {
    let mut bench = Bench::new(Lock::new());
    bench.tab();
    assert_eq!(bench.focused(), Some(password()));
    // Nothing typed: Enter submits nothing.
    bench.key(XKB_KEY_RETURN);
    assert!(bench.app().events.is_empty());
    bench.type_text("a");
    bench.key(XKB_KEY_RETURN);
    assert_eq!(bench.app().events, [UiEvent::Activate(password())]);
}

#[test]
fn a_click_on_a_secret_text_field_focuses_it_and_its_line_follows() {
    let mut bench = Bench::new(Lock::new());
    bench.click(password());
    assert_eq!(bench.focused(), Some(password()));
    bench.advance(300);
    assert_eq!(line_share(&bench, password()), 1.0);
}

#[test]
fn a_secret_text_field_does_not_animate_under_reduced_motion() {
    let mut bench = Bench::reduced(Lock::new());
    bench.tab();
    assert!(!bench.is_animating());
    assert_eq!(line_share(&bench, password()), 1.0);
}

#[test]
fn select_has_the_token_size() {
    for bench in [
        Bench::new(select_stage(true, None)),
        Bench::larger(select_stage(true, None)),
    ] {
        assert_eq!(bench.rect(select_key()).h, window_height());
        // Its chevron is the label's neighbour, not a size of its own.
        assert_eq!(bench.rect(part(select_key(), "chevron")).w, icon::SM);
    }
}

#[test]
fn select_reports_hover_and_press() {
    let mut bench = Bench::new(select_stage(true, None));
    let rest = fill_ink(&bench, select_key());
    assert_eq!(rest.alpha, 0.0);
    bench.hover(select_key());
    assert!(bench
        .events()
        .contains(&UiEvent::HoverChanged(select_key(), true)));
    bench.advance(120);
    assert_eq!(
        fill_ink(&bench, select_key()),
        Ink::mixed(Role::SurfaceHover, Role::SurfaceHover, 1.0)
    );
    bench.press(select_key());
    bench.advance(120);
    assert_eq!(
        fill_ink(&bench, select_key()),
        Ink::mixed(Role::SurfaceHover, Role::ControlPressed, 1.0)
    );
    bench.release(select_key());
    assert!(bench.events().contains(&UiEvent::Click(select_key())));
}

#[test]
fn select_is_reachable_and_activated_from_the_keyboard() {
    let mut bench = Bench::new(select_stage(true, None));
    bench.tab();
    assert_eq!(bench.focused(), Some(select_key()));
    bench.key(XKB_KEY_RETURN);
    assert_eq!(bench.events(), [UiEvent::Activate(select_key())]);
    let node = bench.view_of(select_key()).unwrap();
    assert!(node.ring_outset > 0.0, "the ring goes around the control");
}

#[test]
fn select_disabled_takes_no_input_and_no_focus() {
    let mut bench = Bench::new(select_stage(false, None));
    bench.hover(select_key());
    bench.click(select_key());
    bench.tab();
    bench.key(XKB_KEY_RETURN);
    assert_eq!(bench.focused(), None);
    assert!(bench.events().is_empty());
    let node = bench.view_of(select_key()).unwrap();
    assert_eq!(node.opacity, opacity::DISABLED);
    assert_eq!(fill_ink(&bench, select_key()), Ink::of(Role::ControlFill));
}

#[test]
fn select_does_not_animate_under_reduced_motion() {
    let mut bench = Bench::reduced(select_stage(true, None));
    bench.hover(select_key());
    assert!(!bench.is_animating());
    assert_eq!(fill_ink(&bench, select_key()).alpha, 1.0);
}

#[test]
fn select_shows_a_pose_without_the_pointer() {
    let bench = Bench::new(select_stage(true, Some(Pose::Pressed)));
    assert_eq!(
        fill_ink(&bench, select_key()),
        Ink::mixed(Role::SurfaceHover, Role::ControlPressed, 1.0)
    );
    assert!(!bench.is_animating());
}

#[test]
fn the_field_fills_the_box_inside_its_padding_and_the_line_lies_on_its_lower_edge() {
    let bench = Bench::new(field_stage(Some("No")));
    let plate = bench.rect(part(field_key(), "plate"));
    assert_eq!(plate.w, 240.0);
    let input = bench.rect(field_key());
    assert_eq!(input.x, plate.x + control::TEXT_FIELD_PADDING_HORIZONTAL);
    assert_eq!(
        input.w,
        plate.w - 2.0 * control::TEXT_FIELD_PADDING_HORIZONTAL
    );
    let line = bench.rect(part(field_key(), "edge"));
    assert_eq!(
        (line.x, line.y, line.w, line.h),
        (plate.x, plate.y, plate.w, plate.h)
    );
}

#[test]
fn the_secret_node_covers_its_box() {
    let bench = Bench::new(Lock::new());
    let plate = bench.rect(part(password(), "plate"));
    assert_eq!(bench.rect(password()), plate);
    assert_eq!((plate.w, plate.h), (240.0, window_height()));
}

#[test]
fn secret_text_field_of_shows_the_dots_of_a_state_and_the_placeholder_when_empty() {
    let show = |state: SecretFieldState| {
        let mut bench = Bench::new(Stage::new(move |cx| {
            wide(secret_text_field_of(
                password(),
                state,
                "Password",
                None,
                cx,
            ))
        }));
        let mut seen = Vec::new();
        strings(bench.view(), &mut seen);
        // The node is the one `secret_field` makes: focusable and keyed.
        let node = bench.view_of(password()).expect("the node is keyed");
        assert!(node.interactive && node.focusable);
        assert_eq!(bench.rect(password()).h, window_height());
        bench.tab();
        assert_eq!(bench.focused(), Some(password()));
        seen
    };
    assert_eq!(show(SecretFieldState::Empty), ["Password"]);
    assert_eq!(
        show(SecretFieldState::HasContent { dots: 5 }),
        ["\u{2022}".repeat(5)]
    );
    // The state's own bound holds: no more dots than it allows.
    let many = show(SecretFieldState::HasContent { dots: 10_000 });
    assert_eq!(many.len(), 1);
    assert_eq!(
        many[0].chars().count(),
        SecretFieldState::HasContent { dots: 10_000 }.dots()
    );
    // The error keeps the line in danger below the box.
    let bench = Bench::new(Stage::new(|cx| {
        wide(secret_text_field_of(
            password(),
            SecretFieldState::Empty,
            "Password",
            Some("Wrong password"),
            cx,
        ))
    }));
    assert!(bench.view_of(error_key(password())).is_some());
    assert_eq!(line_role(&bench, password()), Some(Role::Danger));
}

fn plain_key() -> Key {
    Key::named("host")
}

fn plain_stage(text: &'static str, error: Option<&'static str>, enabled: bool) -> Stage {
    Stage::new(move |cx| wide(text_field_of(plain_key(), text, "Name", error, enabled, cx)))
}

fn secret_stage(state: SecretFieldState, error: Option<&'static str>, enabled: bool) -> Stage {
    Stage::new(move |cx| {
        wide(secret_text_field_of_enabled(
            password(),
            state,
            "Password",
            error,
            enabled,
            cx,
        ))
    })
}

/// The texts under `view` with the role each is drawn in.
fn styled(view: &View, out: &mut Vec<(String, Role)>) {
    if let ViewKind::Text { text, style, .. } = &view.kind {
        out.push((text.clone(), style.role));
    }
    for child in &view.children {
        styled(child, out);
    }
}

/// How many nodes under `view` are keyed `key`.
fn count_keyed(view: &View, key: Key) -> usize {
    usize::from(view.key == key)
        + view
            .children
            .iter()
            .map(|c| count_keyed(c, key))
            .sum::<usize>()
}

/// No node under `view` is the toolkit's editable field: no caret.
fn has_field(view: &View) -> bool {
    matches!(view.kind, ViewKind::Field { .. }) || view.children.iter().any(has_field)
}

#[test]
fn text_field_of_is_a_window_button_tall_box_with_or_without_an_error() {
    for error in [None, Some("Already taken")] {
        for bench in [
            Bench::new(plain_stage("", error, true)),
            Bench::larger(plain_stage("Ada", error, true)),
            Bench::new(plain_stage("Ada", error, false)),
        ] {
            assert_eq!(bench.rect(plain_key()).h, window_height());
            assert_eq!(bench.rect(part(plain_key(), "plate")).h, window_height());
            assert_eq!(
                bench.rect(plain_key()),
                bench.rect(part(plain_key(), "plate"))
            );
        }
    }
}

#[test]
fn a_secret_field_of_enabled_is_a_window_button_tall_box_with_or_without_an_error() {
    for error in [None, Some("Wrong password")] {
        for bench in [
            Bench::new(secret_stage(SecretFieldState::Empty, error, true)),
            Bench::larger(secret_stage(
                SecretFieldState::HasContent { dots: 3 },
                error,
                true,
            )),
            Bench::new(secret_stage(SecretFieldState::Empty, error, false)),
        ] {
            assert_eq!(bench.rect(password()).h, window_height());
            assert_eq!(bench.rect(part(password(), "plate")).h, window_height());
        }
    }
}

#[test]
fn text_field_of_shows_the_placeholder_faint_when_empty_and_its_text_otherwise() {
    let empty = Bench::new(plain_stage("", None, true));
    let mut seen = Vec::new();
    styled(empty.view(), &mut seen);
    assert_eq!(seen, [("Name".to_owned(), Role::TextFaint)]);

    let full = Bench::new(plain_stage("Ada", None, true));
    let mut seen = Vec::new();
    styled(full.view(), &mut seen);
    assert_eq!(seen, [("Ada".to_owned(), Role::TextHi)]);
    // A value the shell keeps itself: no toolkit field, so no caret.
    assert!(!has_field(full.view()));
    let node = full.view_of(plain_key()).unwrap();
    assert!(node.interactive && node.focusable);
}

#[test]
fn a_secret_field_of_enabled_shows_the_placeholder_faint_when_empty_and_dots_otherwise() {
    let empty = Bench::new(secret_stage(SecretFieldState::Empty, None, true));
    let mut seen = Vec::new();
    styled(empty.view(), &mut seen);
    assert_eq!(seen, [("Password".to_owned(), Role::TextFaint)]);

    let full = Bench::new(secret_stage(
        SecretFieldState::HasContent { dots: 4 },
        None,
        true,
    ));
    let mut seen = Vec::new();
    styled(full.view(), &mut seen);
    assert_eq!(seen, [("\u{2022}".repeat(4), Role::TextHi)]);
}

#[test]
fn text_field_of_grows_its_focus_line_to_the_full_width_under_the_focus() {
    let mut bench = Bench::new(plain_stage("Ada", None, true));
    assert_eq!(line_share(&bench, plain_key()), 0.0);
    bench.tab();
    assert_eq!(bench.focused(), Some(plain_key()));
    bench.advance(300);
    assert_eq!(line_share(&bench, plain_key()), 1.0);
    assert_eq!(line_role(&bench, plain_key()), Some(Role::Accent));
    let plate = bench.rect(part(plain_key(), "plate"));
    let line = bench.rect(part(plain_key(), "edge"));
    assert_eq!((line.w, line.h), (plate.w, plate.h));
}

#[test]
fn text_field_of_focus_line_is_instant_under_reduced_motion() {
    let mut bench = Bench::reduced(plain_stage("", None, true));
    bench.tab();
    assert!(!bench.is_animating());
    assert_eq!(line_share(&bench, plain_key()), 1.0);
}

#[test]
fn a_secret_field_of_enabled_focus_line_is_instant_under_reduced_motion() {
    let mut bench = Bench::reduced(secret_stage(SecretFieldState::Empty, None, true));
    bench.tab();
    assert!(!bench.is_animating());
    assert_eq!(line_share(&bench, password()), 1.0);
}

#[test]
fn an_error_keeps_the_line_in_danger_with_or_without_the_focus_and_one_message_below() {
    let check = |bench: &mut Bench<Stage>, key: Key| {
        // Without the focus: the whole line, in danger.
        assert_eq!(line_share(bench, key), 1.0);
        assert_eq!(line_role(bench, key), Some(Role::Danger));
        // With it: still danger, still one message, below the box.
        bench.tab();
        assert_eq!(bench.focused(), Some(key));
        bench.advance(300);
        assert_eq!(line_share(bench, key), 1.0);
        assert_eq!(line_role(bench, key), Some(Role::Danger));
        assert_eq!(count_keyed(bench.view(), error_key(key)), 1);
        let plate = bench.rect(part(key, "plate"));
        let below = bench.rect(error_key(key));
        assert!(below.y >= plate.y + plate.h, "{below:?} {plate:?}");
    };
    check(
        &mut Bench::new(plain_stage("Ada", Some("No"), true)),
        plain_key(),
    );
    check(
        &mut Bench::new(secret_stage(SecretFieldState::Empty, Some("No"), true)),
        password(),
    );
}

#[test]
fn text_field_of_disabled_takes_no_input_no_focus_and_shows_dimmed() {
    let mut bench = Bench::new(plain_stage("", None, false));
    bench.hover(plain_key());
    bench.click(plain_key());
    bench.tab();
    bench.type_text("Ada");
    bench.key(XKB_KEY_RETURN);
    assert_eq!(bench.focused(), None);
    assert!(bench.events().is_empty());
    let plate = bench.view_of(part(plain_key(), "plate")).unwrap();
    assert_eq!(plate.opacity, opacity::DISABLED_CONTENT);
    let node = bench.view_of(plain_key()).unwrap();
    assert!(!node.interactive && !node.focusable);
    assert_eq!(line_share(&bench, plain_key()), 0.0);
}

#[test]
fn a_secret_field_of_enabled_disabled_takes_no_input_no_focus_and_shows_dimmed() {
    let mut bench = Bench::new(secret_stage(SecretFieldState::Empty, None, false));
    bench.hover(password());
    bench.click(password());
    bench.tab();
    bench.type_text("hunter2");
    bench.key(XKB_KEY_RETURN);
    assert_eq!(bench.focused(), None);
    assert!(bench.events().is_empty());
    let plate = bench.view_of(part(password(), "plate")).unwrap();
    assert_eq!(plate.opacity, opacity::DISABLED_CONTENT);
    let node = bench.view_of(password()).unwrap();
    assert!(!node.interactive && !node.focusable);
    assert_eq!(line_share(&bench, password()), 0.0);
}

#[test]
fn secret_text_field_of_is_its_enabled_variant() {
    let state = SecretFieldState::HasContent { dots: 6 };
    let old = Bench::new(Stage::new(move |cx| {
        wide(secret_text_field_of(
            password(),
            state,
            "Password",
            Some("No"),
            cx,
        ))
    }));
    let new = Bench::new(secret_stage(state, Some("No"), true));
    assert_eq!(format!("{:?}", old.view()), format!("{:?}", new.view()));
}

#[test]
fn no_typed_secret_reaches_the_view_or_any_debug_output() {
    const CANARY: &str = "hunter2-leak-canary";
    let mut secret = Secret::new();
    let mut field = SecretField::new();
    for c in CANARY.chars() {
        let typed = field.handle(
            &mut secret,
            InputEvent::Key {
                keysym: u32::from(c),
                code: 0,
                utf8: Some(c.to_string()),
                modifiers: Modifiers::default(),
                pressed: true,
                serial: 1,
            },
        );
        assert_eq!(typed, SecretKey::Edited);
    }
    let state = field.state();
    assert_eq!(state.dots(), CANARY.chars().count());
    assert!(!format!("{state:?}").contains("hunter"));
    assert!(!format!("{field:?}").contains("hunter"));

    for enabled in [true, false] {
        for error in [None, Some("Wrong password")] {
            let mut bench = Bench::new(secret_stage(state, error, enabled));
            bench.tab();
            bench.advance(300);
            assert!(!format!("{:?}", bench.view()).contains("hunter"));
            assert!(!format!("{:?}", bench.tree().highlight()).contains("hunter"));
            let mut seen = Vec::new();
            strings(bench.view(), &mut seen);
            assert!(seen.iter().all(|s| !s.contains("hunter")), "{seen:?}");
            // The field's own node shows dots and nothing else.
            let node = bench.view_of(password()).expect("the node is keyed");
            let mut inside = Vec::new();
            strings(node, &mut inside);
            assert_eq!(inside, ["\u{2022}".repeat(CANARY.chars().count())]);
        }
    }
}

/// A window's field and select are as tall as its buttons.
fn window_height() -> f32 {
    celestina_paint::Theme::for_window(&Default::default())
        .metrics
        .button
}

#[test]
fn an_icon_field_wears_its_glyph_before_the_typed_text() {
    let bench = Bench::new(Stage::new(|cx| {
        wide(icon_field(field_key(), FIELD, "search", "Name", true, cx))
    }));
    let glyph = bench.rect(part(field_key(), "icon"));
    let input = bench.rect(field_key());
    let plate = bench.rect(part(field_key(), "plate"));
    assert!(
        glyph.x > plate.x && glyph.x + glyph.w <= input.x,
        "{glyph:?} {input:?}"
    );
    assert!(glyph.y > plate.y && glyph.y + glyph.h < plate.y + plate.h);
    assert_eq!(plate.h, bench.rect(part(field_key(), "frame")).h);
}
