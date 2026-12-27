use std::{cell::Cell, rc::Rc};

use celestina_paint::{Rect, Role, Seg, ShapePath};
use celestina_tokens::generated::{border, control, opacity};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, UiEvent, View, ViewKind};

use super::*;
use crate::controls::testing::{
    Bench, XKB_KEY_END, XKB_KEY_HOME, XKB_KEY_LEFT, XKB_KEY_RETURN, XKB_KEY_RIGHT, XKB_KEY_SPACE,
};
use crate::{App, AppCx};

fn key() -> Key {
    Key::named("volume")
}

fn mute() -> Key {
    slider_mute_key(&key())
}

/// The width the bench gives the slider: a 300 px row with 20 px of
/// padding.
const WIDTH: f32 = 260.0;

/// An app that is one slider in a padded row and keeps the level it is
/// asked for, as an app does. The test holds the spec, so it can mute the
/// slider as the app would after the glyph's click.
struct Mixer {
    spec: Rc<Cell<SliderSpec>>,
    enabled: bool,
    events: Vec<UiEvent>,
}

impl App for Mixer {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::row(Key::named("root"))
            .width(WIDTH + 40.0)
            .padding(20.0)
            .child(slider(key(), &self.spec.get(), self.enabled, cx))
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if let UiEvent::SliderChanged(_, level) = ev {
            let mut spec = self.spec.get();
            spec.level = level;
            self.spec.set(spec);
        }
        if !matches!(ev, UiEvent::HoverChanged(..)) {
            self.events.push(ev);
        }
        cx.redraw();
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}
}

/// Volume as the preview shows it: 0..=150 with a mark at 100 and the
/// speaker as the mute toggle.
fn volume(level: u8) -> SliderSpec {
    SliderSpec {
        level,
        max: 150,
        mark: Some(100),
        glyph: Some(SliderGlyph::Volume),
        muted: Some(false),
    }
}

fn microphone(muted: bool) -> SliderSpec {
    SliderSpec {
        level: 40,
        max: 100,
        mark: None,
        glyph: Some(SliderGlyph::Microphone),
        muted: Some(muted),
    }
}

fn mixer(spec: SliderSpec, enabled: bool) -> (Mixer, Rc<Cell<SliderSpec>>) {
    let shared = Rc::new(Cell::new(spec));
    let app = Mixer {
        spec: Rc::clone(&shared),
        enabled,
        events: Vec::new(),
    };
    (app, shared)
}

fn bench(spec: SliderSpec) -> (Bench<Mixer>, Rc<Cell<SliderSpec>>) {
    let (app, shared) = mixer(spec, true);
    (Bench::new(app), shared)
}

fn changed(level: u8) -> UiEvent {
    UiEvent::SliderChanged(key(), level)
}

fn events(bench: &Bench<Mixer>) -> &[UiEvent] {
    &bench.app().events
}

fn set_muted(bench: &mut Bench<Mixer>, spec: &Rc<Cell<SliderSpec>>, muted: bool) {
    let mut now = spec.get();
    now.muted = Some(muted);
    spec.set(now);
    bench.frame();
}

fn parts(view: &View) -> &[DrawPart] {
    match &view.kind {
        ViewKind::Draw { parts, .. } => parts,
        _ => &[],
    }
}

fn parts_of(bench: &Bench<Mixer>, key: Key) -> Vec<DrawPart> {
    bench
        .view_of(key)
        .map(|v| parts(v).to_vec())
        .unwrap_or_default()
}

fn capsule(bench: &Bench<Mixer>) -> Rect {
    bench.rect(capsule_key(key()))
}

/// The capsule's plate and rim inks.
fn capsule_inks(bench: &Bench<Mixer>) -> (Ink, Ink) {
    let all = parts_of(bench, capsule_key(key()));
    let find = |plate: bool| {
        all.iter()
            .find(|p| matches!(p.shape, DrawShape::Plate { .. }) == plate)
            .map(|p| p.ink)
            .unwrap_or(Ink::of(Role::Danger))
    };
    (find(true), find(false))
}

/// The share of `role` in `ink`'s colour, at its alpha.
fn share_of(ink: Ink, role: Role) -> f32 {
    let from = if ink.role == role { 1.0 - ink.mix } else { 0.0 };
    let to = if ink.toward == role { ink.mix } else { 0.0 };
    (from + to) * ink.alpha
}

fn main_role(ink: Ink) -> Role {
    if ink.mix < 0.5 {
        ink.role
    } else {
        ink.toward
    }
}

/// The knob as drawn: its ink and the side of its disc.
fn knob(bench: &Bench<Mixer>) -> (Ink, f32) {
    parts_of(bench, part(key(), "knob"))
        .iter()
        .find_map(|p| match p.shape {
            DrawShape::Fill { rect, .. } => Some((p.ink, rect.h)),
            _ => None,
        })
        .unwrap_or((Ink::of(Role::Danger), -1.0))
}

fn fill_ink(bench: &Bench<Mixer>) -> Ink {
    parts_of(bench, part(key(), "fill"))
        .first()
        .map(|p| p.ink)
        .unwrap_or(Ink::of(Role::Danger))
}

/// The glyph's strokes, in order: body first.
fn lines(bench: &Bench<Mixer>) -> Vec<(ShapePath, Ink)> {
    parts_of(bench, mute())
        .into_iter()
        .filter_map(|p| match p.shape {
            DrawShape::Line { path, .. } => Some((path, p.ink)),
            _ => None,
        })
        .collect()
}

fn length(path: &ShapePath) -> f32 {
    let mut at = (0.0, 0.0);
    let mut total = 0.0;
    for seg in path.segs() {
        match *seg {
            Seg::Move(x, y) => at = (x, y),
            Seg::Line(x, y) => {
                total += (x - at.0).hypot(y - at.1);
                at = (x, y);
            }
            Seg::Cubic { to, .. } => at = to,
            Seg::Close => {}
        }
    }
    total
}

/// The leftmost x a path reaches at its points.
fn left(path: &ShapePath) -> f32 {
    path.segs()
        .iter()
        .filter_map(|seg| match *seg {
            Seg::Move(x, _) | Seg::Line(x, _) => Some(x),
            Seg::Cubic { to, .. } => Some(to.0),
            Seg::Close => None,
        })
        .fold(f32::MAX, f32::min)
}

/// A point on the slider's capsule, `share` of the way along it, away from
/// the glyph.
fn along(bench: &Bench<Mixer>, share: f32) -> (f32, f32) {
    let rect = bench.rect(key());
    (rect.x + rect.w * share, rect.y + rect.h / 2.0)
}

// --- the plan's tests ------------------------------------------------------

#[test]
fn slider_has_the_token_size() {
    for larger in [false, true] {
        let (app, _) = mixer(volume(75), true);
        let mut bench = if larger {
            Bench::larger(app)
        } else {
            Bench::new(app)
        };
        bench.frame();
        let node = bench.rect(part(key(), "slider"));
        assert_eq!((node.w, node.h), (WIDTH, control::SLIDER_HEIGHT_HOVER));
        let rest = capsule(&bench);
        assert_eq!((rest.w, rest.h), (WIDTH, control::SLIDER_HEIGHT));
        // Centred in the node.
        assert_eq!(rest.y - node.y, (node.h - rest.h) / 2.0);
        // The slider's own node is the capsule.
        assert_eq!(bench.rect(key()), rest);
    }
}

#[test]
fn slider_reports_hover_and_press() {
    let (mut bench, spec) = bench(volume(30));
    let (plate, _) = capsule_inks(&bench);
    assert_eq!(share_of(plate, Role::ControlFill), 1.0);
    let (x, y) = along(&bench, 0.5);
    bench.move_to(x, y);
    assert!(bench.is_animating());
    bench.advance(150);
    let (plate, rim) = capsule_inks(&bench);
    assert_eq!(share_of(plate, Role::ControlHover), 1.0);
    assert_eq!(main_role(rim), Role::HairlineControlStrongHover);
    bench.press_at(x, y);
    bench.release_at(x, y);
    // A press is a level, never a click.
    assert_eq!(events(&bench), [changed(75)]);
    assert_eq!(spec.get().level, 75);
}

#[test]
fn slider_is_reachable_and_activated_from_the_keyboard() {
    let (mut bench, _) = bench(volume(30));
    bench.tab();
    assert_eq!(bench.focused(), Some(key()));
    let node = bench
        .view_of(key())
        .cloned()
        .unwrap_or_else(|| view::row(key()));
    assert!(node.interactive && node.focusable);
    assert_eq!(
        node.ring_outset,
        border::FOCUS,
        "the ring goes around the capsule"
    );
    bench.key(XKB_KEY_RIGHT);
    // The mute glyph is next in the Tab order, and a button.
    bench.tab();
    assert_eq!(bench.focused(), Some(mute()));
    let glyph = bench
        .view_of(mute())
        .cloned()
        .unwrap_or_else(|| view::row(mute()));
    assert!(glyph.interactive && glyph.focusable && glyph.ring_outset > 0.0);
    bench.key(XKB_KEY_RETURN);
    bench.key(XKB_KEY_SPACE);
    assert_eq!(
        events(&bench),
        [
            changed(31),
            UiEvent::Activate(mute()),
            UiEvent::Activate(mute())
        ]
    );
}

#[test]
fn slider_disabled_takes_no_input_and_no_focus() {
    let (app, spec) = mixer(volume(30), false);
    let mut bench = Bench::new(app);
    let node = bench.view_of(part(key(), "slider")).cloned();
    assert_eq!(node.map(|n| n.opacity), Some(opacity::DISABLED));
    for k in [key(), mute()] {
        let v = bench.view_of(k).cloned().unwrap_or_else(|| view::row(k));
        assert!(!v.interactive && !v.focusable, "{k:?}");
    }
    let (x, y) = along(&bench, 0.8);
    bench.press_at(x, y);
    bench.move_to(x + 20.0, y);
    bench.release_at(x + 20.0, y);
    bench.click(mute());
    bench.tab();
    bench.key(XKB_KEY_RIGHT);
    bench.key(XKB_KEY_RETURN);
    assert!(events(&bench).is_empty());
    assert_eq!(bench.focused(), None);
    assert_eq!(spec.get().level, 30);
    bench.advance(150);
    assert_eq!(
        capsule(&bench).h,
        control::SLIDER_HEIGHT,
        "it does not grow"
    );
}

#[test]
fn slider_does_not_animate_under_reduced_motion() {
    let (app, spec) = mixer(volume(30), true);
    let mut bench = Bench::reduced(app);
    let (x, y) = along(&bench, 0.5);
    bench.move_to(x, y);
    assert!(!bench.is_animating(), "hovered");
    assert_eq!(capsule(&bench).h, control::SLIDER_HEIGHT_HOVER);
    assert_eq!(knob(&bench).0.alpha, 1.0);
    set_muted(&mut bench, &spec, true);
    assert!(!bench.is_animating(), "muted");
    assert_eq!(
        lines(&bench).len(),
        5,
        "the body, the waves and the whole cross"
    );
    set_muted(&mut bench, &spec, false);
    assert!(!bench.is_animating(), "unmuted");
    assert_eq!(lines(&bench).len(), 3);
    bench.leave();
    assert!(!bench.is_animating(), "left");
}

#[test]
fn the_slider_grows_under_the_pointer_and_shows_its_knob() {
    let (mut bench, _) = bench(volume(75));
    let (ink, side) = knob(&bench);
    assert_eq!(ink.alpha, 0.0, "no knob at rest");
    assert_eq!(share_of(ink.alpha(1.0), Role::SliderKnob), 1.0);
    assert!((side - KNOB_REST_SCALE * control::SLIDER_HEIGHT).abs() < 1e-3);
    let (x, y) = along(&bench, 0.5);
    bench.move_to(x, y);
    bench.advance(15);
    let half = capsule(&bench).h;
    assert!(
        half > control::SLIDER_HEIGHT && half < control::SLIDER_HEIGHT_HOVER,
        "{half}"
    );
    bench.advance(95);
    assert_eq!(capsule(&bench).h, control::SLIDER_HEIGHT_HOVER);
    let (ink, side) = knob(&bench);
    assert_eq!(ink.alpha, 1.0);
    assert_eq!(side, control::SLIDER_HEIGHT_HOVER, "as tall as the capsule");
    // The knob sits at the right end of the fill.
    let (fill, knob_rect) = (
        bench.rect(part(key(), "fill")),
        bench.rect(part(key(), "knob")),
    );
    assert_eq!(knob_rect.x + knob_rect.w, fill.x + fill.w);
    assert!(!bench.is_animating());
    // Over the glyph the slider stays grown.
    bench.hover(mute());
    bench.advance(150);
    assert_eq!(capsule(&bench).h, control::SLIDER_HEIGHT_HOVER);
    bench.leave();
    bench.advance(150);
    assert_eq!(capsule(&bench).h, control::SLIDER_HEIGHT);
    assert_eq!(knob(&bench).0.alpha, 0.0);
}

#[test]
fn the_slider_fill_never_gets_narrower_than_its_glyph() {
    for (level, width) in [
        (0, control::SLIDER_FILL_MIN),
        (1, control::SLIDER_FILL_MIN),
        (75, WIDTH / 2.0),
        (150, WIDTH),
    ] {
        let (bench, _) = bench(volume(level));
        let fill = bench.rect(part(key(), "fill"));
        assert!((fill.w - width).abs() < 1e-3, "level {level}: {fill:?}");
        assert_eq!(fill.x, capsule(&bench).x);
        assert_eq!(share_of(fill_ink(&bench), Role::Accent), 1.0);
    }
}

#[test]
fn slider_arrow_keys_step_and_the_mark_sits_at_its_level() {
    let (mut bench, _) = bench(volume(149));
    bench.tab();
    for keysym in [
        XKB_KEY_RIGHT,
        XKB_KEY_RIGHT,
        XKB_KEY_HOME,
        XKB_KEY_LEFT,
        XKB_KEY_RIGHT,
        XKB_KEY_END,
    ] {
        bench.key(keysym);
    }
    assert_eq!(
        events(&bench),
        [changed(150), changed(0), changed(1), changed(150)]
    );
    let (cap, mark) = (capsule(&bench), bench.rect(part(key(), "mark")));
    // Layout rounds to whole px.
    assert!(
        (mark.x - (cap.x + cap.w * 100.0 / 150.0)).abs() <= 0.5,
        "{mark:?}"
    );
    assert_eq!(mark.w, border::HAIRLINE);
    assert_eq!(mark.y - cap.y, MARK_INSET);
    assert_eq!(mark.h, cap.h - 2.0 * MARK_INSET);
    let ink = parts_of(&bench, part(key(), "mark")).first().map(|p| p.ink);
    assert_eq!(ink, Some(Ink::of(Role::DividerStrong)));
    // No mark asked for, none drawn.
    let (bench, _) = bench_of(microphone(false));
    assert!(bench.view_of(part(key(), "mark")).is_none());
}

fn bench_of(spec: SliderSpec) -> (Bench<Mixer>, Rc<Cell<SliderSpec>>) {
    bench(spec)
}

#[test]
fn a_click_on_the_slider_glyph_asks_to_mute_and_moves_no_level() {
    let (mut bench, spec) = bench(volume(90));
    let glyph = bench.rect(mute());
    let cap = capsule(&bench);
    assert!(glyph.x >= cap.x && glyph.x + glyph.w <= cap.x + control::SLIDER_FILL_MIN);
    bench.click(mute());
    assert_eq!(events(&bench), [UiEvent::Click(mute())]);
    // A press on the glyph starts no drag.
    bench.press(mute());
    let (x, y) = along(&bench, 0.9);
    bench.move_to(x, y);
    bench.release_at(x, y);
    assert_eq!(events(&bench), [UiEvent::Click(mute())]);
    assert_eq!(spec.get().level, 90);
}

#[test]
fn a_muted_slider_keeps_its_level() {
    let (mut bench, spec) = bench(volume(90));
    let before = bench.rect(part(key(), "fill"));
    set_muted(&mut bench, &spec, true);
    assert_eq!(bench.rect(part(key(), "fill")), before);
    assert_eq!(
        share_of(fill_ink(&bench), Role::SliderFillMuted),
        1.0,
        "the fill dims"
    );
    assert!(events(&bench).is_empty());
    // It still takes a level.
    bench.tab();
    bench.key(XKB_KEY_LEFT);
    assert_eq!(events(&bench), [changed(89)]);
    assert_eq!(spec.get().muted, Some(true));
}

// --- beyond the plan ---------------------------------------------------------

#[test]
fn a_drag_changes_the_level_and_holds_the_slider_grown_off_the_node() {
    let (mut bench, spec) = bench(volume(30));
    let (x, y) = along(&bench, 0.5);
    bench.press_at(x, y);
    let (x2, _) = along(&bench, 0.6);
    bench.move_to(x2, y);
    // Off the node, the drag goes on and the slider stays held.
    bench.move_to(x2 + 400.0, y + 200.0);
    bench.advance(150);
    assert_eq!(capsule(&bench).h, control::SLIDER_HEIGHT_HOVER);
    assert_eq!(knob(&bench).0.alpha, 1.0);
    bench.release_at(x2 + 400.0, y + 200.0);
    assert_eq!(events(&bench), [changed(75), changed(90), changed(150)]);
    assert_eq!(spec.get().level, 150);
    bench.advance(150);
    assert_eq!(capsule(&bench).h, control::SLIDER_HEIGHT);
}

#[test]
fn the_capsule_does_not_sink_under_a_press() {
    let (mut bench, _) = bench(volume(30));
    let (x, y) = along(&bench, 0.5);
    bench.press_at(x, y);
    bench.advance(150);
    let tree = bench.tree();
    let scale = |k| {
        tree.node_by_key(k)
            .map(|id| tree.scale(id, std::time::Instant::now()))
    };
    // The tree recoils the pressed node, which draws nothing; the capsule
    // beside it stays as it is.
    assert_eq!(scale(capsule_key(key())), Some(1.0));
}

#[test]
fn the_slider_keeps_its_strong_edge_when_pressed() {
    let (mut bench, _) = bench(volume(30));
    let (_, rim) = capsule_inks(&bench);
    assert_eq!(
        (main_role(rim), rim.alpha),
        (Role::HairlineControlStrong, 1.0)
    );
    let (x, y) = along(&bench, 0.5);
    bench.press_at(x, y);
    bench.move_to(x, y + 300.0);
    bench.advance(150);
    let (_, rim) = capsule_inks(&bench);
    assert_eq!(
        (main_role(rim), rim.alpha),
        (Role::HairlineControlStrongHover, 1.0)
    );
}

#[test]
fn the_slider_glyph_sits_in_the_fill_in_the_accent_ink() {
    let (bench, _) = bench(volume(0));
    let all = lines(&bench);
    assert_eq!(all.len(), 3, "the body and two waves");
    for (_, ink) in &all {
        assert_eq!(share_of(*ink, Role::AccentInk), 1.0);
    }
    let parts = parts_of(&bench, mute());
    let width = parts.iter().find_map(|p| match p.shape {
        DrawShape::Line { width, .. } => Some(width),
        _ => None,
    });
    let want = crate::glyph::STROKE * GLYPH_SIZE / crate::glyph::GRID;
    assert!(width.is_some_and(|w| (w - want).abs() < 1e-5), "{width:?}");
    // No plate under the glyph, even under the pointer.
    assert!(parts
        .iter()
        .all(|p| matches!(p.shape, DrawShape::Line { .. })));
}

#[test]
fn muting_fades_and_shifts_the_waves_then_draws_the_cross_stroke_by_stroke() {
    let (mut bench, spec) = bench(volume(90));
    let rest = lines(&bench);
    set_muted(&mut bench, &spec, true);
    bench.advance(40);
    let now = lines(&bench);
    assert_eq!(now[1].1.alpha, 1.0, "the near wave waits 60 ms");
    assert!(now[2].1.alpha < 1.0, "the far wave fades at once");
    assert!(left(&now[2].0) < left(&rest[2].0), "and moves left");
    assert_eq!(now.len(), 3, "no cross yet");
    bench.advance(110);
    let now = lines(&bench);
    assert!(now[1].1.alpha < 1.0, "the near wave fades");
    assert_eq!(now.len(), 4, "the first stroke started at 120 ms");
    bench.advance(80);
    assert_eq!(
        lines(&bench).len(),
        5,
        "the second stroke started at 200 ms"
    );
    bench.advance(300);
    let done = lines(&bench);
    let scale = GLYPH_SIZE / crate::glyph::GRID;
    for i in [1, 2] {
        assert_eq!(done[i].1.alpha, 0.0, "wave {i}");
        let shift = left(&rest[i].0) - left(&done[i].0);
        assert!(
            (shift - WAVE_SHIFT * scale).abs() < 1e-3,
            "wave {i}: {shift}"
        );
    }
    let stroke = 6.0 * 2.0_f32.sqrt() * scale;
    for i in [3, 4] {
        assert!((length(&done[i].0) - stroke).abs() < 0.01, "stroke {i}");
    }
    assert!(!bench.is_animating());
    // Unmuting takes the cross back at once and brings the far wave late.
    set_muted(&mut bench, &spec, false);
    bench.advance(40);
    let now = lines(&bench);
    assert!(now[1].1.alpha > 0.0, "the near wave comes back at once");
    assert_eq!(now[2].1.alpha, 0.0, "the far wave waits 80 ms");
    assert!(length(&now[3].0) < stroke, "the cross is taken back");
    bench.advance(400);
    assert_eq!(lines(&bench).len(), 3);
    assert!(!bench.is_animating());
}

#[test]
fn a_muted_microphone_dims_and_is_struck_through() {
    let (mut bench, spec) = bench(microphone(false));
    let all = lines(&bench);
    assert_eq!(all.len(), 3, "stand, cradle and capsule");
    set_muted(&mut bench, &spec, true);
    bench.advance(100);
    let now = lines(&bench);
    assert_eq!(now.len(), 4, "the slash is on its way");
    assert!((now[0].1.alpha - 0.75).abs() < 0.02, "{:?}", now[0].1);
    bench.advance(250);
    let now = lines(&bench);
    for (_, ink) in &now[..3] {
        assert!((ink.alpha - BODY_MUTED_OPACITY).abs() < 1e-4);
    }
    let whole = 18.0 * 2.0_f32.sqrt() * GLYPH_SIZE / crate::glyph::GRID;
    assert!((length(&now[3].0) - whole).abs() < 0.01);
    assert!(!bench.is_animating());
}

#[test]
fn a_slider_without_a_mute_toggle_shows_its_glyph_as_no_button() {
    let spec = SliderSpec {
        muted: None,
        ..volume(40)
    };
    let (mut bench, _) = bench(spec);
    let glyph = bench
        .view_of(mute())
        .cloned()
        .unwrap_or_else(|| view::row(mute()));
    assert!(!glyph.interactive && !glyph.focusable);
    assert_eq!(lines(&bench).len(), 3);
    // A press there is the slider's.
    let rect = bench.rect(mute());
    bench.press_at(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    assert!(matches!(events(&bench), [UiEvent::SliderChanged(..)]));
    let spec = SliderSpec {
        glyph: None,
        ..volume(40)
    };
    let (bench, _) = bench_of(spec);
    assert!(bench.view_of(mute()).is_none());
}

#[test]
fn the_capsule_cuts_what_it_holds_to_its_shape() {
    // The knob is wider than the narrowest fill: a clipped box keeps it in.
    let mut bench = Bench::new(Mixer {
        spec: Rc::new(Cell::new(volume(0))),
        enabled: true,
        events: Vec::new(),
    });
    bench.frame();
    let inside = bench
        .view_of(part(key(), "inside"))
        .expect("the capsule's inside");
    assert!(inside.clip);
    assert!(
        matches!(inside.kind, ViewKind::Box { radius, .. } if radius == control::SLIDER_HEIGHT / 2.0)
    );
    assert_eq!(
        bench.rect(part(key(), "inside")),
        bench.rect(part(key(), "capsule"))
    );
    let fill = part(key(), "fill");
    assert!(inside.children.iter().any(|child| child.key == fill));
}

#[test]
fn muted_slider_uses_white_thirty() {
    let (mut bench, spec) = bench(volume(90));
    set_muted(&mut bench, &spec, true);
    assert_eq!(fill_ink(&bench), Ink::of(Role::SliderFillMuted));
    assert_eq!(knob(&bench).0.role, Role::TextHi);
    let fill = celestina_paint::Theme::dark().color(Role::SliderFillMuted);
    assert!((fill.3 - 0.3).abs() < 0.01 && fill.0 == fill.2, "{fill:?}");
}
