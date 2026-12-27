use std::time::Instant;

use celestina_greetd::machine::FatalKind;
use celestina_paint::TextStyle;
use celestina_tokens::{Density, Metrics, Rgba, Roundness, DARK};
use celestina_ui::{Tree, ViewKind, MAX_SECRET_DOTS};

use super::*;
use crate::backdrop::SCRIM;

fn account(name: &str, display: &str, uid: u32) -> Account {
    Account {
        name: name.to_owned(),
        display: display.to_owned(),
        uid,
    }
}

fn session(id: &str, name: &str) -> Session {
    Session {
        id: id.to_owned(),
        name: name.to_owned(),
        argv: vec![id.to_owned()],
        env: Vec::new(),
    }
}

fn all_can() -> PowerCan {
    PowerCan {
        suspend: true,
        reboot: true,
        power_off: true,
    }
}

fn scene() -> Scene {
    Scene {
        phase: Phase::Idle,
        user: 0,
        session: 0,
        lines: Vec::new(),
        armed: None,
        caps: false,
        shake_started: None,
    }
}

struct Fixture {
    accounts: Vec<Account>,
    sessions: Vec<Session>,
    clock: ClockText,
    now: Instant,
}

impl Fixture {
    fn new() -> Self {
        Fixture {
            accounts: vec![account("toni", "Toni", 1000)],
            sessions: vec![session("niri", "Niri")],
            clock: ClockText {
                time: "21:07".to_owned(),
                date: copy::date(5, 27, 11),
            },
            now: Instant::now(),
        }
    }

    fn model(&self) -> ScreenModel<'_> {
        ScreenModel {
            accounts: &self.accounts,
            sessions: &self.sessions,
            can: all_can(),
            clock: Some(&self.clock),
            field: SecretFieldState::Empty,
            focus: None,
            reduced_motion: false,
            now: self.now,
            card_lift: 0.0,
        }
    }
}

const SIZE: (f32, f32) = (2560.0, 1440.0);

fn screen(scene: &Scene, model: &ScreenModel<'_>) -> View {
    primary(&Theme::dark(), SIZE, scene, model)
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn texts(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    collect(view, &mut out);
    out
}

fn collect(view: &View, out: &mut Vec<String>) {
    if let ViewKind::Text { text, .. } = &view.kind {
        out.push(text.clone());
    }
    for child in &view.children {
        collect(child, out);
    }
}

fn shows(view: &View, text: &str) -> bool {
    texts(view).iter().any(|t| t == text)
}

fn dots(view: &View) -> usize {
    fn walk(view: &View, count: &mut usize) {
        if (0..64).any(|i| view.key == Key::indexed("greeter-dot", i)) {
            *count += 1;
        }
        view.children.iter().for_each(|c| walk(c, count));
    }
    let mut count = 0;
    walk(view, &mut count);
    count
}

fn fake_measure(s: &str, style: &TextStyle, max: Option<f32>) -> (f32, f32) {
    let width = 0.55 * style.size * s.chars().count() as f32;
    let line = 1.25 * style.size;
    match max {
        Some(max) if width > max => (max, line * (width / max).ceil()),
        _ => (width, line),
    }
}

fn laid_out(view: View) -> Tree {
    let theme = Theme::dark();
    let mut tree = Tree::new(false, &theme);
    tree.apply(view, Instant::now());
    tree.layout_measured(SIZE, fake_measure);
    tree
}

#[test]
fn the_greeter_ignores_the_look() {
    let theme = crate::app::theme();
    assert_eq!(
        theme.metrics,
        Metrics::of(Density::Normal, Roundness::Current)
    );
    // Nothing that reads the person's settings is linked at all.
    assert!(!include_str!("../../tests/closure.allow")
        .lines()
        .any(|name| name == "celestina-settings"));

    let f = Fixture::new();
    let mut model = f.model();
    model.field = SecretFieldState::HasContent { dots: 2 };
    let tree = laid_out(primary(&theme, SIZE, &scene(), &model));
    let rect = |key: Key| tree.node_by_key(key).map(|id| tree.rect(id)).unwrap();
    assert_eq!(rect(card_key()).w, CARD_W);
    let field = rect(Hit::Field.key());
    assert_eq!((field.w, field.h), (FIELD_W, 52.0));
    assert_eq!(rect(Hit::Enter.key()).h, 38.0);
    assert_eq!(rect(Hit::Power(Power::Reboot).key()).h, 38.0);
    let (first, second) = (
        rect(Key::indexed("greeter-dot", 0)),
        rect(Key::indexed("greeter-dot", 1)),
    );
    assert_eq!(second.x - first.x - first.w, 4.0);
}

#[test]
fn long_names_are_cut_at_their_end() {
    let long = "Maximiliana ".repeat(12);
    let mut f = Fixture::new();
    f.accounts = vec![account("a", &long, 1000), account("b", &long, 1001)];
    let tree = laid_out(screen(&scene(), &f.model()));
    let rect = |key: Key| tree.node_by_key(key).map(|id| tree.rect(id)).unwrap();
    let card = rect(card_key());
    for key in [Key::named("greeter-name"), Hit::User(1).key()] {
        let r = rect(key);
        assert!(r.x >= card.x && r.x + r.w <= card.x + card.w, "{r:?}");
    }
}

#[test]
fn the_field_draws_one_dot_per_typed_character() {
    let f = Fixture::new();
    let mut typed = f.model();
    for count in [1, 9, MAX_SECRET_DOTS] {
        typed.field = SecretFieldState::HasContent { dots: count };
        assert_eq!(dots(&screen(&scene(), &typed)), count);
    }
    let view = screen(&scene(), &typed);
    // Nothing typed: no dots, the placeholder instead.
    let empty = screen(&scene(), &f.model());
    assert_eq!(dots(&empty), 0);
    assert!(shows(&empty, copy::FIELD));
    assert!(!shows(&view, copy::FIELD));
}

#[test]
fn twenty_dots_stay_clear_of_the_enter_button() {
    let f = Fixture::new();
    let mut model = f.model();
    model.field = SecretFieldState::HasContent {
        dots: MAX_SECRET_DOTS,
    };
    let tree = laid_out(screen(&scene(), &model));
    let rect = |key: Key| tree.node_by_key(key).map(|id| tree.rect(id)).unwrap();
    let last = rect(Key::indexed("greeter-dot", (MAX_SECRET_DOTS - 1) as u64));
    let first = rect(Key::indexed("greeter-dot", 0));
    let field = rect(Hit::Field.key());
    let enter = rect(Hit::Enter.key());
    assert!(last.x + last.w < enter.x, "{last:?} reaches {enter:?}");
    assert!(first.x > field.x, "{first:?} leaves {field:?}");
}

#[test]
fn the_enter_button_is_dimmed_while_empty() {
    let f = Fixture::new();
    let theme = Theme::dark();
    let enter = |has_text: bool| {
        let mut model = f.model();
        model.field = if has_text {
            SecretFieldState::HasContent { dots: 1 }
        } else {
            SecretFieldState::Empty
        };
        find(&screen(&scene(), &model), Hit::Enter.key())
            .map(|v| v.opacity)
            .unwrap_or(f32::NAN)
    };
    assert_eq!(enter(false), theme.disabled_opacity);
    assert!(enter(false) < 1.0);
    assert_eq!(enter(true), 1.0);
}

#[test]
fn the_user_selector_is_absent_with_one_account_and_present_with_two() {
    let mut f = Fixture::new();
    let one = screen(&scene(), &f.model());
    assert!(find(&one, Hit::User(0).key()).is_none());
    assert!(find(&one, Hit::User(1).key()).is_none());
    // The card names the one account.
    assert!(shows(&one, "Toni"));

    f.accounts.push(account("ines", "Ines", 1001));
    let two = screen(&scene(), &f.model());
    // The capsule is for the other account, never for the current one.
    assert!(find(&two, Hit::User(1).key()).is_some());
    assert!(find(&two, Hit::User(0).key()).is_none());
    assert!(shows(&two, "Ines"));
    assert!(shows(&two, "Toni"), "the card still names the current user");

    // Selecting the other one swaps the roles.
    let mut other = scene();
    other.user = 1;
    let swapped = screen(&other, &f.model());
    assert!(find(&swapped, Hit::User(0).key()).is_some());
    assert!(find(&swapped, Hit::User(1).key()).is_none());
}

#[test]
fn the_user_selector_never_indexes_past_the_list() {
    let mut f = Fixture::new();
    f.accounts.clear();
    let mut s = scene();
    s.user = 7;
    s.phase = Phase::Fatal(FatalKind::NoAccounts);
    let view = screen(&s, &f.model());
    assert!(find(&view, Hit::User(0).key()).is_none());
    // A stale index still draws something, the first account.
    let f = Fixture::new();
    let mut s = scene();
    s.user = 9;
    let view = screen(&s, &f.model());
    assert!(shows(&view, "Toni"));
}

#[test]
fn the_session_capsule_is_absent_with_one_session() {
    let mut f = Fixture::new();
    let one = screen(&scene(), &f.model());
    assert!(find(&one, Hit::Session.key()).is_none());
    assert!(!shows(&one, "Niri"));

    f.sessions.push(session("sway", "Sway"));
    let two = screen(&scene(), &f.model());
    assert!(find(&two, Hit::Session.key()).is_some());
    assert!(shows(&two, "Niri"));
    let mut next = scene();
    next.session = 1;
    assert!(shows(&screen(&next, &f.model()), "Sway"));
}

#[test]
fn a_power_button_logind_cannot_do_is_not_drawn() {
    let f = Fixture::new();
    let mut model = f.model();
    model.can = PowerCan {
        suspend: false,
        reboot: true,
        power_off: false,
    };
    let view = screen(&scene(), &model);
    assert!(find(&view, Hit::Power(Power::Suspend).key()).is_none());
    assert!(find(&view, Hit::Power(Power::Reboot).key()).is_some());
    assert!(find(&view, Hit::Power(Power::PowerOff).key()).is_none());
    assert!(shows(&view, copy::REBOOT));
    assert!(!shows(&view, copy::SUSPEND));
    assert!(!shows(&view, copy::POWER_OFF));
    // None at all: no row.
    model.can = PowerCan::default();
    let bare = screen(&scene(), &model);
    assert!(find(&bare, power_key()).is_none());
}

#[test]
fn the_armed_capsule_says_press_again() {
    let f = Fixture::new();
    let mut s = scene();
    s.armed = Some(Power::PowerOff);
    let view = screen(&s, &f.model());
    assert!(shows(&view, copy::ARMED_POWER_OFF));
    assert!(!shows(&view, copy::POWER_OFF));
    // Only the armed one changes.
    assert!(shows(&view, copy::REBOOT));
    assert!(shows(&view, copy::SUSPEND));
    let armed = find(&view, Hit::Power(Power::PowerOff).key());
    assert!(armed.is_some_and(|v| matches!(
        v.kind,
        ViewKind::Box {
            fill: Some(Role::DangerFill),
            ..
        }
    )));
    let calm = find(&view, Hit::Power(Power::Reboot).key());
    assert!(calm.is_some_and(|v| matches!(
        v.kind,
        ViewKind::Box {
            fill: Some(Role::ControlFill),
            ..
        }
    )));
    s.armed = Some(Power::Reboot);
    let view = screen(&s, &f.model());
    assert!(shows(&view, copy::ARMED_REBOOT));
    assert!(shows(&view, copy::POWER_OFF));
}

#[test]
fn fatal_draws_no_field_but_keeps_power() {
    let mut f = Fixture::new();
    f.accounts.clear();
    for (kind, line) in [
        (FatalKind::NoAccounts, Line::NoAccounts),
        (FatalKind::NoSessions, Line::NoSessions),
        (FatalKind::NotStartedByGreetd, Line::NotStartedByGreetd),
    ] {
        let mut s = scene();
        s.phase = Phase::Fatal(kind);
        s.lines = vec![line.clone()];
        let view = screen(&s, &f.model());
        assert!(find(&view, Hit::Field.key()).is_none(), "{kind:?}");
        assert!(find(&view, Hit::Enter.key()).is_none(), "{kind:?}");
        assert_eq!(dots(&view), 0);
        assert!(!shows(&view, copy::FIELD));
        for power in [Power::Suspend, Power::Reboot, Power::PowerOff] {
            assert!(find(&view, Hit::Power(power).key()).is_some(), "{kind:?}");
        }
        let words = match line {
            Line::NoAccounts => copy::NO_ACCOUNTS,
            Line::NoSessions => copy::NO_SESSIONS,
            _ => copy::NOT_STARTED_BY_GREETD,
        };
        assert!(shows(&view, words), "{kind:?}");
        assert_eq!(
            tab_order(&s, &f.model()),
            vec![
                Hit::Power(Power::Suspend),
                Hit::Power(Power::Reboot),
                Hit::Power(Power::PowerOff)
            ]
        );
    }
}

// ---- contrast (T-T1), the recipe of the lock's view tests, copied ----

#[derive(Clone, Copy)]
struct Rgb(f32, f32, f32);

impl Rgb {
    fn of(token: Rgba) -> Self {
        Self(f32::from(token.r), f32::from(token.g), f32::from(token.b))
    }
}

/// `top` (straight alpha) over an opaque `under`.
fn composite(top: Rgba, under: Rgb) -> Rgb {
    let mix = |t: u8, u: f32| f32::from(t) * top.a + u * (1.0 - top.a);
    Rgb(
        mix(top.r, under.0),
        mix(top.g, under.1),
        mix(top.b, under.2),
    )
}

fn luminance(c: Rgb) -> f32 {
    let lin = |v: f32| {
        let v = v / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2)
}

/// WCAG contrast ratio.
fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn token(theme: &Theme, role: Role) -> Rgba {
    let c = theme.color(role);
    Rgba {
        r: c.0,
        g: c.1,
        b: c.2,
        a: c.3,
    }
}

#[test]
fn status_text_on_the_card_reaches_4_5_to_1() {
    let theme = Theme::dark();
    // The card's fill, the translucent one the app paints under it, over the
    // scrim over the whitest possible backdrop.
    let white = Rgb(255.0, 255.0, 255.0);
    let under_card = composite(SCRIM, white);
    let on_card = composite(CARD_FILL, under_card);
    for (name, role) in [
        ("text", Role::TextHi),
        ("danger", Role::Danger),
        ("muted text", Role::TextLo),
    ] {
        let ratio = contrast(Rgb::of(token(&theme, role)), on_card);
        assert!(ratio >= 4.5, "{name} on the card over white: {ratio:.2}");
    }
    // The placeholder sits on the field's plate over the card.
    let plate = composite(token(&theme, Role::ControlFill), on_card);
    let hint = contrast(Rgb::of(token(&theme, Role::TextLo)), plate);
    assert!(hint >= 4.5, "placeholder on the field: {hint:.2}");
    // The clock and the date lie on the scrim itself.
    let on_scrim = composite(SCRIM, white);
    let ink = contrast(Rgb::of(DARK.text), on_scrim);
    assert!(
        ink >= 4.5,
        "clock and date on the scrim over white: {ink:.2}"
    );
    // Armed capsule: its ink on its fill, over the card.
    let armed = composite(token(&theme, Role::DangerFill), on_card);
    let armed_ink = contrast(Rgb::of(token(&theme, Role::DangerFillInk)), armed);
    assert!(armed_ink >= 4.5, "armed capsule: {armed_ink:.2}");
}

// ---- states ----

#[test]
fn dimmed_draws_black_and_nothing_else() {
    let f = Fixture::new();
    let mut s = scene();
    s.phase = Phase::Dimmed;
    s.lines = vec![Line::Refused];
    let view = screen(&s, &f.model());
    assert!(view.children.is_empty());
    assert!(texts(&view).is_empty());
    // The black is the app's, on every output: the view paints nothing.
    assert!(matches!(view.kind, ViewKind::Box { fill: None, .. }));
}

#[test]
fn checking_shows_its_word_and_a_field_that_refuses_input() {
    let f = Fixture::new();
    let mut s = scene();
    s.phase = Phase::Checking;
    let mut model = f.model();
    model.field = SecretFieldState::HasContent { dots: 3 };
    let view = screen(&s, &model);
    assert!(shows(&view, copy::CHECKING));
    assert!(!shows(&view, copy::FIELD));
    assert_eq!(dots(&view), 0, "the dots go while greetd checks");
    let field = find(&view, Hit::Field.key());
    assert!(field.is_some_and(|v| !v.interactive));
    let enter = find(&view, Hit::Enter.key());
    assert!(enter.is_some_and(|v| v.opacity < 1.0));
    // The progress piece moves, unless motion is reduced.
    let playing = |view: &View| {
        find(view, Key::named("greeter-progress"))
            .is_some_and(|v| matches!(v.kind, ViewKind::Waves { playing: true, .. }))
    };
    assert!(playing(&view));
    model.reduced_motion = true;
    assert!(!playing(&screen(&s, &model)));
}

#[test]
fn entering_shows_its_word() {
    let f = Fixture::new();
    let mut s = scene();
    s.phase = Phase::Entering;
    let view = screen(&s, &f.model());
    assert!(shows(&view, copy::ENTERING));
    assert!(!shows(&view, copy::CHECKING));
}

#[test]
fn waiting_counts_down_and_dims_the_field() {
    let f = Fixture::new();
    let mut s = scene();
    s.phase = Phase::Waiting { seconds: 8 };
    s.lines = vec![Line::Refused, Line::FaillockHint];
    let view = screen(&s, &f.model());
    assert!(shows(&view, &copy::wait(8)));
    assert!(shows(&view, copy::REFUSED));
    assert!(shows(&view, copy::FAILLOCK_HINT));
    let field = find(&view, Hit::Field.key());
    assert!(field.is_some_and(|v| !v.interactive && v.opacity < 1.0));
    s.phase = Phase::Waiting { seconds: 7 };
    assert!(shows(&screen(&s, &f.model()), &copy::wait(7)));
}

#[test]
fn every_line_of_the_machine_has_its_words() {
    let f = Fixture::new();
    let cases = [
        (Line::Refused, copy::REFUSED.to_owned()),
        (Line::Unavailable, copy::UNAVAILABLE.to_owned()),
        (Line::MoreThanPassword, copy::MORE_THAN_PASSWORD.to_owned()),
        (Line::FaillockHint, copy::FAILLOCK_HINT.to_owned()),
        (Line::Caps, copy::CAPS.to_owned()),
        (Line::Info("Enter code".to_owned()), "Enter code".to_owned()),
        (
            Line::PowerFailed(Power::Suspend),
            copy::SUSPEND_FAILED.to_owned(),
        ),
        (
            Line::PowerFailed(Power::Reboot),
            copy::REBOOT_FAILED.to_owned(),
        ),
        (
            Line::PowerFailed(Power::PowerOff),
            copy::POWER_OFF_FAILED.to_owned(),
        ),
    ];
    for (line, words) in cases {
        let mut s = scene();
        s.lines = vec![line.clone()];
        let view = screen(&s, &f.model());
        assert!(shows(&view, &words), "{line:?}");
    }
    // No line, no status block.
    let calm = screen(&scene(), &f.model());
    assert!(find(&calm, Key::named("greeter-status")).is_none());
    // Several lines keep the machine's order.
    let mut s = scene();
    s.lines = vec![Line::Refused, Line::FaillockHint, Line::Caps];
    let shown = texts(&screen(&s, &f.model()));
    let at = |w: &str| shown.iter().position(|t| t == w);
    assert!(at(copy::REFUSED) < at(copy::FAILLOCK_HINT));
    assert!(at(copy::FAILLOCK_HINT) < at(copy::CAPS));
}

#[test]
fn the_card_text_is_the_copy_the_accounts_and_the_clock_and_nothing_else() {
    let mut f = Fixture::new();
    f.sessions.push(session("sway", "Sway"));
    let view = screen(&scene(), &f.model());
    let mut expected = vec![
        f.clock.time.clone(),
        f.clock.date.clone(),
        "T".to_owned(),
        "Toni".to_owned(),
        copy::FIELD.to_owned(),
        "Niri".to_owned(),
        copy::SUSPEND.to_owned(),
        copy::REBOOT.to_owned(),
        copy::POWER_OFF.to_owned(),
    ];
    let mut found = texts(&view);
    expected.sort();
    found.sort();
    assert_eq!(found, expected);
}

// ---- keyboard and pointer ----

#[test]
fn focus_rings_exactly_the_focused_control() {
    let mut f = Fixture::new();
    f.accounts.push(account("ines", "Ines", 1001));
    f.sessions.push(session("sway", "Sway"));
    let ringed = |view: &View, hit: Hit| {
        find(view, hit.key()).is_some_and(|v| {
            matches!(
                v.kind,
                ViewKind::Box {
                    stroke: Some(Role::FocusRing),
                    stroke_width,
                    ..
                } if stroke_width == border::FOCUS
            )
        })
    };
    let all = [
        Hit::Field,
        Hit::Enter,
        Hit::User(1),
        Hit::Session,
        Hit::Power(Power::Suspend),
        Hit::Power(Power::Reboot),
        Hit::Power(Power::PowerOff),
    ];
    // No focus: no ring anywhere.
    let none = screen(&scene(), &f.model());
    assert!(all.iter().all(|h| !ringed(&none, *h)));
    for focus in all {
        let mut model = f.model();
        model.focus = Some(focus);
        let view = screen(&scene(), &model);
        for hit in all {
            assert_eq!(ringed(&view, hit), hit == focus, "{focus:?} / {hit:?}");
        }
    }
    // An armed capsule keeps its ring when it has the focus.
    let mut s = scene();
    s.armed = Some(Power::PowerOff);
    let mut model = f.model();
    model.focus = Some(Hit::Power(Power::PowerOff));
    assert!(ringed(&screen(&s, &model), Hit::Power(Power::PowerOff)));
}

#[test]
fn tab_order_is_what_the_view_draws() {
    let mut f = Fixture::new();
    assert_eq!(
        tab_order(&scene(), &f.model()),
        vec![
            Hit::Field,
            Hit::Enter,
            Hit::Power(Power::Suspend),
            Hit::Power(Power::Reboot),
            Hit::Power(Power::PowerOff)
        ]
    );
    f.accounts.push(account("ines", "Ines", 1001));
    f.sessions.push(session("sway", "Sway"));
    let order = tab_order(&scene(), &f.model());
    assert_eq!(
        order,
        vec![
            Hit::Field,
            Hit::Enter,
            Hit::User(1),
            Hit::Session,
            Hit::Power(Power::Suspend),
            Hit::Power(Power::Reboot),
            Hit::Power(Power::PowerOff)
        ]
    );
    let view = screen(&scene(), &f.model());
    for hit in order {
        assert!(find(&view, hit.key()).is_some(), "{hit:?} is drawn");
    }
    let mut model = f.model();
    model.can = PowerCan::default();
    assert_eq!(
        tab_order(&scene(), &model),
        vec![Hit::Field, Hit::Enter, Hit::User(1), Hit::Session]
    );
}

#[test]
fn a_key_names_its_control_back() {
    for hit in [
        Hit::Field,
        Hit::Enter,
        Hit::Session,
        Hit::Power(Power::Suspend),
        Hit::Power(Power::Reboot),
        Hit::Power(Power::PowerOff),
        Hit::User(0),
        Hit::User(3),
    ] {
        assert_eq!(Hit::of(hit.key(), 4), Some(hit));
    }
    assert_eq!(Hit::of(Hit::User(5).key(), 4), None);
    assert_eq!(Hit::of(card_key(), 4), None);
    assert_eq!(Hit::of(Key::named("anything"), 4), None);
}

#[test]
fn the_pressable_nodes_are_interactive() {
    let mut f = Fixture::new();
    f.accounts.push(account("ines", "Ines", 1001));
    f.sessions.push(session("sway", "Sway"));
    let view = screen(&scene(), &f.model());
    for hit in tab_order(&scene(), &f.model()) {
        assert!(
            find(&view, hit.key()).is_some_and(|v| v.interactive),
            "{hit:?}"
        );
    }
}

// ---- the shake ----

#[test]
fn the_shake_follows_the_preview_keyframes() {
    let ms = |n: u64| Duration::from_millis(n);
    let near = |got: f32, want: f32| assert!((got - want).abs() < 1e-3, "{got} vs {want}");
    near(shake_offset(ms(0)), 0.0);
    near(shake_offset(ms(70)), -10.0);
    near(shake_offset(ms(140)), 9.0);
    near(shake_offset(ms(210)), -6.0);
    near(shake_offset(ms(280)), 4.0);
    assert_eq!(shake_offset(SHAKE), 0.0);
    assert_eq!(shake_offset(SHAKE + ms(1)), 0.0);
    assert_eq!(shake_offset(Duration::from_secs(60)), 0.0);
    // Between keyframes it moves in a straight line.
    near(shake_offset(ms(35)), -5.0);
    assert_eq!(SHAKE, ms(350));
}

#[test]
fn a_refusal_shakes_the_field_for_the_shake_and_reduced_motion_does_not() {
    let f = Fixture::new();
    let start = f.now;
    let mut s = scene();
    s.shake_started = Some(start);
    let offset = |model: &ScreenModel<'_>| {
        let view = screen(&s, model);
        find(&view, Hit::Field.key())
            .map(|v| v.style.inset.left)
            .unwrap_or(LengthPercentageAuto::auto())
    };
    let mut model = f.model();
    model.now = start + Duration::from_millis(70);
    assert_eq!(offset(&model), LengthPercentageAuto::length(-10.0));
    model.now = start + SHAKE;
    assert_eq!(offset(&model), LengthPercentageAuto::auto());
    model.now = start + Duration::from_millis(70);
    model.reduced_motion = true;
    assert_eq!(offset(&model), LengthPercentageAuto::auto());
    // The field is still, so the tree moves it at once and not by sliding.
    let moving = {
        let mut m = f.model();
        m.now = start + Duration::from_millis(70);
        screen(&s, &m)
    };
    let field = find(&moving, Hit::Field.key());
    assert!(field.is_some_and(|v| v.still && v.children.iter().all(|c| c.still)));
}

// ---- layout ----

#[test]
fn the_card_is_centred_across_and_sized_as_designed() {
    let f = Fixture::new();
    let tree = laid_out(screen(&scene(), &f.model()));
    let rect = |key: Key| {
        tree.node_by_key(key)
            .map(|id| tree.rect(id))
            .unwrap_or_else(|| panic!("laid out"))
    };
    let root = rect(surface_key());
    assert_eq!((root.w, root.h), SIZE);
    let card = rect(card_key());
    assert_eq!(card.w, CARD_W);
    assert!(((card.x + card.w / 2.0) - SIZE.0 / 2.0).abs() <= 1.0);
    assert!(((card.y + card.h / 2.0) - SIZE.1 / 2.0).abs() <= 1.0);
    let field = rect(Hit::Field.key());
    assert_eq!((field.w, field.h), (FIELD_W, 52.0));
    assert!(field.x >= card.x && field.x + field.w <= card.x + card.w);
    // The enter button sits inside the field, at its end.
    let enter = rect(Hit::Enter.key());
    assert_eq!((enter.w, enter.h), (38.0, 38.0));
    assert!(enter.x + enter.w <= field.x + field.w);
    assert!(enter.x > field.x + field.w - 60.0);
    assert!((enter.y + enter.h / 2.0 - (field.y + field.h / 2.0)).abs() <= 1.0);
}

#[test]
fn the_clock_is_at_the_top_and_the_power_row_at_the_bottom() {
    let f = Fixture::new();
    let tree = laid_out(screen(&scene(), &f.model()));
    let rect = |key: Key| {
        tree.node_by_key(key)
            .map(|id| tree.rect(id))
            .unwrap_or_else(|| panic!("laid out"))
    };
    let clock = rect(clock_key());
    assert_eq!(clock.y, 72.0);
    assert!(((clock.x + clock.w / 2.0) - SIZE.0 / 2.0).abs() <= 1.0);
    let row = rect(power_key());
    assert!((row.y + row.h - (SIZE.1 - 72.0)).abs() <= 1.0, "{row:?}");
    assert!(
        ((row.x + row.w / 2.0) - SIZE.0 / 2.0).abs() <= 1.0,
        "{row:?}"
    );
    let suspend = rect(Hit::Power(Power::Suspend).key());
    assert_eq!(suspend.h, 38.0);
    // The card does not collide with the clock or the row.
    let card = rect(card_key());
    assert!(card.y > clock.y + clock.h);
    assert!(card.y + card.h < row.y);
}

#[test]
fn the_worst_card_still_fits_and_stays_clear_of_the_clock_and_the_row() {
    let mut f = Fixture::new();
    f.accounts = (0..12)
        .map(|i| account(&format!("user{i}"), &format!("User {i}"), 1000 + i))
        .collect();
    let mut s = scene();
    s.phase = Phase::Waiting { seconds: 30 };
    s.lines = vec![
        Line::Info("x".repeat(200)),
        Line::Info("y".repeat(200)),
        Line::Refused,
        Line::FaillockHint,
        Line::PowerFailed(Power::PowerOff),
        Line::Caps,
    ];
    let tree = laid_out(screen(&s, &f.model()));
    let rect = |key: Key| tree.node_by_key(key).map(|id| tree.rect(id));
    let (Some(card), Some(clock), Some(row)) =
        (rect(card_key()), rect(clock_key()), rect(power_key()))
    else {
        panic!("laid out");
    };
    assert!(card.y >= clock.y + clock.h, "{card:?} / {clock:?}");
    assert!(card.y + card.h <= row.y, "{card:?} / {row:?}");
    assert_eq!(card.w, CARD_W);
}

#[test]
fn the_shake_moves_the_field_alone() {
    let f = Fixture::new();
    let mut s = scene();
    s.shake_started = Some(f.now);
    let place = |at_ms: u64| {
        let mut model = f.model();
        model.now = f.now + Duration::from_millis(at_ms);
        let tree = laid_out(screen(&s, &model));
        let rect = |key: Key| tree.node_by_key(key).map(|id| tree.rect(id)).unwrap();
        (
            rect(Hit::Field.key()),
            rect(Hit::Enter.key()),
            rect(card_key()),
        )
    };
    let (rest_field, rest_enter, rest_card) = place(400);
    let (field, enter, card) = place(70);
    assert!((field.x - rest_field.x + 10.0).abs() < 0.01, "{field:?}");
    assert_eq!(field.y, rest_field.y);
    // What the field holds moves with it; the card does not.
    assert!((enter.x - rest_enter.x + 10.0).abs() < 0.01, "{enter:?}");
    assert_eq!(card, rest_card);
}

// ---- the other outputs ----

#[test]
fn a_secondary_screen_is_the_clock_alone() {
    let f = Fixture::new();
    let theme = Theme::dark();
    let view = secondary(&theme, SIZE, Some(&f.clock));
    assert_eq!(
        texts(&view),
        vec![f.clock.time.clone(), f.clock.date.clone()]
    );
    assert!(find(&view, card_key()).is_none());
    assert!(find(&view, power_key()).is_none());
    let tree = laid_out(view);
    let clock = tree.node_by_key(clock_key()).map(|id| tree.rect(id));
    assert!(clock.is_some_and(|r| r.y == 72.0));
    // No clock, nothing at all.
    let bare = secondary(&theme, SIZE, None);
    assert!(bare.children.is_empty());
    assert_eq!(bare.style.size.width, taffy::Dimension::length(SIZE.0));
}

#[test]
fn no_clock_draws_no_clock_on_the_card_screen_either() {
    let f = Fixture::new();
    let mut model = f.model();
    model.clock = None;
    let view = screen(&scene(), &model);
    assert!(find(&view, clock_key()).is_none());
    assert!(!shows(&view, &f.clock.time));
}

// ---- copy and language ----

#[test]
fn the_date_line_names_weekday_and_month() {
    // Friday 27 November: Sunday is 0, January is 1.
    let date = copy::date(5, 27, 11);
    assert!(date.starts_with(copy::WEEKDAYS[5]), "{date}");
    assert!(
        date.contains("27") && date.ends_with(copy::MONTHS[10]),
        "{date}"
    );
    assert!(copy::date(0, 1, 1).starts_with(copy::WEEKDAYS[0]));
    // A weekday out of range leaves its word out; a month out of range too.
    let no_weekday = copy::date(9, 3, 12);
    assert!(no_weekday.starts_with('3') && no_weekday.ends_with(copy::MONTHS[11]));
    assert_eq!(copy::date(1, 3, 0), "3");
    assert!(copy::wait(8).contains('8'));
    assert_ne!(copy::wait(8), copy::wait(9));
    assert_eq!(copy::WEEKDAYS.len(), 7);
    assert_eq!(copy::MONTHS.len(), 12);
}

#[test]
fn only_the_copy_file_holds_spanish() {
    // The letters are built from code points so this test does not hold
    // what it looks for.
    const POINTS: [u32; 9] = [0xe1, 0xe9, 0xed, 0xf3, 0xfa, 0xf1, 0xfc, 0xbf, 0xa1];
    let letters: Vec<char> = POINTS.into_iter().filter_map(char::from_u32).collect();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut offenders = Vec::new();
    let mut pending = vec![dir.clone()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if path.extension().is_none_or(|ext| ext != "rs") || path.ends_with("copy.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap().to_lowercase();
            // Leading zeros in the braces are the same escape.
            let squeezed = text.replace("\\u{00", "\\u{0").replace("\\u{0", "\\u{");
            let escaped = POINTS
                .iter()
                .any(|cp| squeezed.contains(&format!("\\u{{{cp:x}}}")));
            if text.chars().any(|c| letters.contains(&c)) || escaped {
                offenders.push(path.display().to_string());
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "Spanish outside copy.rs: {offenders:?}"
    );
    let head = std::fs::read_to_string(dir.join("copy.rs")).unwrap();
    assert!(head.starts_with("// language-contract: product-copy"));
}

#[test]
fn the_icons_the_screen_names_are_the_ones_it_lists() {
    // Every icon the view draws is in ICONS (the install copies exactly
    // those) and in the style's folder.
    let f = Fixture::new();
    let mut s = scene();
    s.phase = Phase::Waiting { seconds: 3 };
    s.lines = vec![Line::Refused];
    let mut seen = Vec::new();
    fn walk(view: &View, seen: &mut Vec<&'static str>) {
        if let ViewKind::Icon {
            key: celestina_paint::IconKey::Semantic(name),
            ..
        } = &view.kind
        {
            seen.push(*name);
        }
        view.children.iter().for_each(|c| walk(c, seen));
    }
    walk(&screen(&s, &f.model()), &mut seen);
    assert!(!seen.is_empty());
    assert!(seen.iter().all(|name| ICONS.contains(name)), "{seen:?}");
    let icons =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../celestina-style/icons");
    for name in ICONS {
        assert!(icons.join(format!("{name}.svg")).is_file(), "{name}");
    }
}

// ---- the card's fill and its place (the approved preview) ----

#[test]
fn the_card_has_the_strong_hairline_and_leaves_its_fill_to_the_app() {
    let f = Fixture::new();
    let view = screen(&scene(), &f.model());
    let card = find(&view, card_key()).map(|v| v.kind.clone());
    assert!(
        matches!(
            card,
            Some(ViewKind::Box {
                fill: None,
                stroke: Some(Role::DividerStrong),
                ..
            })
        ),
        "{card:?}"
    );
    // The fill the app paints is the token, and it lets the backdrop through.
    assert_eq!(CARD_FILL, DARK.surface);
    let alpha = CARD_FILL.a;
    assert!(alpha > 0.5 && alpha < 1.0, "{alpha}");
}

#[test]
fn the_lift_is_six_percent_of_the_height_in_whole_px() {
    assert_eq!(card_lift(400.0), 24.0);
    assert_eq!(card_lift(410.0), 25.0);
    assert_eq!(card_lift(0.0), 0.0);
    assert_eq!(card_lift(-10.0), 0.0);
    assert_eq!(card_lift(f32::NAN), 0.0);
    assert_eq!(card_lift(f32::INFINITY), 0.0);
}

#[test]
fn the_card_sits_six_percent_of_its_height_above_the_centre() {
    let f = Fixture::new();
    let card_of = |model: &ScreenModel<'_>| {
        let tree = laid_out(screen(&scene(), model));
        tree.node_by_key(card_key())
            .map(|id| tree.rect(id))
            .unwrap_or_else(|| panic!("laid out"))
    };
    // The app's two passes: lay out, read the height, lay out raised.
    let flat = card_of(&f.model());
    let lift = card_lift(flat.h);
    assert!(lift > 0.0);
    let mut model = f.model();
    model.card_lift = lift;
    let raised = card_of(&model);
    assert_eq!(raised.h, flat.h, "the lift does not change the card's size");
    assert_eq!((raised.x, raised.w), (flat.x, flat.w));
    let centre = raised.y + raised.h / 2.0;
    assert!(
        (centre - (SIZE.1 / 2.0 - CARD_LIFT * raised.h)).abs() <= 1.0,
        "{raised:?}"
    );
    // What is inside the card rises with it.
    let field_of = |model: &ScreenModel<'_>| {
        let tree = laid_out(screen(&scene(), model));
        tree.node_by_key(Hit::Field.key())
            .map(|id| tree.rect(id))
            .unwrap_or_else(|| panic!("laid out"))
    };
    assert_eq!(field_of(&model).y, field_of(&f.model()).y - lift);
}

#[test]
fn a_raised_card_jumps_to_its_place_and_nothing_in_it_slides() {
    // Applied flat and then raised, as the first frame does: the tree must
    // not animate the difference.
    let f = Fixture::new();
    let theme = Theme::dark();
    let mut tree = Tree::new(false, &theme);
    let now = Instant::now();
    tree.apply(screen(&scene(), &f.model()), now);
    tree.layout_measured(SIZE, fake_measure);
    let mut model = f.model();
    model.card_lift = 24.0;
    tree.apply(screen(&scene(), &model), now);
    tree.layout_measured(SIZE, fake_measure);
    assert!(!tree.is_animating(now), "no slide for the lift");
    let card = tree.node_by_key(card_key()).unwrap();
    assert_eq!(tree.painted_rect(card, now), tree.rect(card));
}

#[test]
fn the_worst_card_raised_still_stays_clear_of_the_clock() {
    let mut f = Fixture::new();
    f.accounts = (0..12)
        .map(|i| account(&format!("user{i}"), &format!("User {i}"), 1000 + i))
        .collect();
    let mut s = scene();
    s.phase = Phase::Waiting { seconds: 30 };
    s.lines = vec![
        Line::Info("x".repeat(200)),
        Line::Info("y".repeat(200)),
        Line::Refused,
        Line::FaillockHint,
        Line::PowerFailed(Power::PowerOff),
        Line::Caps,
    ];
    let flat = laid_out(screen(&s, &f.model()));
    let height = flat
        .node_by_key(card_key())
        .map(|id| flat.rect(id).h)
        .unwrap();
    let mut model = f.model();
    model.card_lift = card_lift(height);
    let tree = laid_out(screen(&s, &model));
    let rect = |key: Key| tree.node_by_key(key).map(|id| tree.rect(id)).unwrap();
    let (card, clock, row) = (rect(card_key()), rect(clock_key()), rect(power_key()));
    assert!(card.y >= clock.y + clock.h, "{card:?} / {clock:?}");
    assert!(card.y + card.h <= row.y, "{card:?} / {row:?}");
}
