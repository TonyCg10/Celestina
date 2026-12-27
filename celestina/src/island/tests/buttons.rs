//! The Island's text buttons on the suite's controls (SC4): every one is a
//! `controls::button` of the token height, in the kind its role asks, and
//! keeps its key and the action it sends.

use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::Role;
use celestina_shell::connectivity::{BtAddress, Section};
use celestina_tokens::generated::control;
use celestina_ui::{DrawShape, Ink, Interaction, SecretFieldState, ViewKind};

use super::network_steps::click;
use super::*;
use crate::{
    connectivity::state::{sample, ConnectivityState},
    island::pages::{
        at_rest,
        clipboard::{self, ClipboardPanel, ClipboardRow, RowBody},
        place::{self, PlacePicker},
        rows::{self, Aside, Item},
        steps::{self, DetailParts, DeviceParts, SheetStep, StepFocus, StepModel},
        NameOwner, PageCx, PageView,
    },
    providers::weather::WeatherReading,
};

const HEADSET: &str = "AA:BB:CC:DD:EE:01";

fn address(raw: &str) -> BtAddress {
    sample::address(raw)
}

/// The node keyed `key` of `view`.
fn node(view: &View, key: Key) -> &View {
    fn walk(view: &View, key: Key) -> Option<&View> {
        if view.key == key {
            return Some(view);
        }
        view.children.iter().find_map(|child| walk(child, key))
    }
    match walk(view, key) {
        Some(found) => found,
        None => panic!("no node {key:?}"),
    }
}

/// The ink of the plate a button draws.
fn plate(button: &View) -> Ink {
    let ViewKind::Draw { parts, .. } = &button.kind else {
        panic!("a button draws its own plate: {:?}", button.key);
    };
    match parts
        .iter()
        .find(|part| matches!(part.shape, DrawShape::Plate { .. }))
    {
        Some(part) => part.ink,
        None => panic!("a button has a plate"),
    }
}

fn laid_out(view: View, theme: &Theme) -> Tree {
    let mut tree = Tree::new(true, theme);
    tree.apply(view, Instant::now());
    tree.layout_measured((760.0, 560.0), fake_measure);
    tree
}

fn rect_of(tree: &Tree, key: Key) -> celestina_paint::Rect {
    match tree.node_by_key(key) {
        Some(id) => tree.rect(id),
        None => panic!("no node {key:?}"),
    }
}

/// The step `step` in `state`, drawn at rest with `secret` in its field.
fn step_view(
    theme: &Theme,
    state: &ConnectivityState,
    step: &SheetStep,
    secret: SecretFieldState,
) -> View {
    let model = StepModel {
        step,
        focus: StepFocus::Primary,
        secret,
        name: "",
        detail: DetailParts::of(state, step),
        device: DeviceParts::of(state, step),
    };
    at_rest(theme, |controls| {
        match steps::view_with(theme, controls, state, &model) {
            Some(view) => view,
            None => panic!("the step shows: {step:?}"),
        }
    })
}

fn page_cx<'a>(
    controls: &'a ViewCx<'a>,
    theme: &'a Theme,
    panel: &'a ClipboardPanel,
    weather: Option<&'a WeatherReading>,
    state: &'a ConnectivityState,
) -> PageCx<'a> {
    PageCx {
        controls,
        content_w: None,
        clipboard: panel,
        theme,
        max_size: (760.0, 560.0),
        model: None,
        output: "DP-1",
        owners: &NameOwner {
            notifications: None,
            tray: None,
        },
        do_not_disturb: false,
        history: &[],
        items: &[],
        tray_card: None,
        sysmon: None,
        weather,
        today: None,
        month_offset: 0,
        places: None,
        utc_offset: 0,
        connectivity: state,
        phone: &celestina_shell::phone::PhoneState::Absent,
        media: &pages::media::NO_MEDIA,
        step: None,
    }
}

fn a_panel(confirming: bool) -> ClipboardPanel {
    ClipboardPanel {
        on: true,
        rows: vec![ClipboardRow {
            index: 0,
            body: RowBody::Text("one".to_owned()),
            thumb: None,
        }],
        total: 1,
        confirming_clear: confirming,
        ..ClipboardPanel::default()
    }
}

fn clipboard_view(theme: &Theme, confirming: bool) -> View {
    let panel = a_panel(confirming);
    let state = ConnectivityState::default();
    at_rest(theme, |controls| {
        pages::clipboard::Clipboard.view(&page_cx(controls, theme, &panel, None, &state))
    })
}

fn a_reading() -> WeatherReading {
    WeatherReading {
        label: "Madrid".to_owned(),
        current: None,
    }
}

fn place_view(theme: &Theme, weather: Option<&WeatherReading>) -> View {
    let state = ConnectivityState::default();
    let panel = ClipboardPanel::default();
    at_rest(theme, |controls| {
        place::view(
            &page_cx(controls, theme, &panel, weather, &state),
            &PlacePicker::new(),
        )
    })
}

fn password_step() -> SheetStep {
    SheetStep::Password {
        row: sample::id("work"),
        wrong: false,
    }
}

fn device_step() -> SheetStep {
    SheetStep::DeviceDetail(address(HEADSET))
}

#[test]
fn buttons_have_the_token_height_at_text_scales_1_0_and_1_3() {
    for scale in [1.0, 1.3] {
        let theme = Theme::dark().scaled(scale);
        let state = sample::ready();
        let filled = SecretFieldState::HasContent { dots: 3 };
        // (what shows the button, the button's key)
        let shown = [
            // Main: the connect button of a password; Destructive and Main
            // on a device's card; Cancel: the passkey step's.
            (
                step_view(&theme, &state, &password_step(), filled),
                steps::primary_key(),
            ),
            (
                step_view(&theme, &state, &device_step(), SecretFieldState::Empty),
                steps::secondary_key(),
            ),
            (
                step_view(&theme, &state, &device_step(), SecretFieldState::Empty),
                steps::primary_key(),
            ),
            (
                step_view(
                    &theme,
                    &state,
                    &SheetStep::Passkey {
                        device: address(HEADSET),
                        passkey: 123_456,
                    },
                    SecretFieldState::Empty,
                ),
                steps::secondary_key(),
            ),
            // Normal and Cancel, then Main, of the clipboard's toolbar.
            (clipboard_view(&theme, false), clipboard::pause_key()),
            (clipboard_view(&theme, false), clipboard::clear_key()),
            (clipboard_view(&theme, true), clipboard::confirm_key()),
            (clipboard_view(&theme, true), clipboard::cancel_key()),
            // The place picker: Normal and Destructive.
            (place_view(&theme, Some(&a_reading())), place::back_key()),
            (place_view(&theme, Some(&a_reading())), place::remove_key()),
        ];
        for (view, key) in shown {
            let tree = laid_out(view, &theme);
            assert_eq!(
                rect_of(&tree, key).h,
                control::CAPSULE_BUTTON_HEIGHT,
                "{key:?} at {scale}"
            );
        }
    }
}

#[test]
fn connect_is_a_main_button_disabled_until_ready() {
    let theme = Theme::dark();
    let state = sample::ready();
    let empty = step_view(&theme, &state, &password_step(), SecretFieldState::Empty);
    let ready = step_view(
        &theme,
        &state,
        &password_step(),
        SecretFieldState::HasContent { dots: 4 },
    );
    let off = node(&empty, steps::primary_key());
    let on = node(&ready, steps::primary_key());
    assert_eq!(plate(on).role, Role::Accent, "the one accent fill");
    assert!(on.interactive && on.focusable, "ready: it acts");
    assert_eq!(plate(off).role, Role::AccentDisabledFill);
    assert!(!off.interactive && !off.focusable, "not ready: it is inert");
    // The label is the button's own node.
    let ViewKind::Text { text, .. } = &node(on, Key::named("label")).kind else {
        panic!("the label is a text");
    };
    assert_eq!(text, crate::copy::STEP_CONNECT);
}

#[test]
fn cancel_is_text_only() {
    let theme = Theme::dark();
    let state = sample::ready();
    let passkey = SheetStep::Passkey {
        device: address(HEADSET),
        passkey: 123_456,
    };
    let view = step_view(&theme, &state, &passkey, SecretFieldState::Empty);
    let cancel = node(&view, steps::secondary_key());
    assert_eq!(plate(cancel).alpha, 0.0, "no plate until the pointer comes");
    assert!(cancel.interactive && cancel.focusable);
    // The clipboard's confirmation has the same.
    let view = clipboard_view(&theme, true);
    assert_eq!(plate(node(&view, clipboard::cancel_key())).alpha, 0.0);
    // An ordinary button has its plate at rest.
    let view = clipboard_view(&theme, false);
    let pause = plate(node(&view, clipboard::pause_key()));
    assert_eq!((pause.role, pause.alpha), (Role::ControlFill, 1.0));
}

#[test]
fn a_dangerous_action_uses_the_destructive_kind() {
    let theme = Theme::dark();
    let state = sample::ready();
    let card = step_view(&theme, &state, &device_step(), SecretFieldState::Empty);
    assert_eq!(
        plate(node(&card, steps::secondary_key())).role,
        Role::Danger,
        "forget the device"
    );
    let ViewKind::Text { text, .. } = &node(&card, Key::named("label")).kind else {
        panic!("a label");
    };
    assert_eq!(text, crate::copy::STEP_FORGET_DEVICE);
    let picker = place_view(&theme, Some(&a_reading()));
    assert_eq!(
        plate(node(&picker, place::remove_key())).role,
        Role::Danger,
        "remove the place"
    );
    // The accent stays with the one action that acts, not the way out.
    assert_eq!(
        plate(node(&card, steps::primary_key())).role,
        Role::Accent,
        "the card's primary"
    );
}

/// The plate's alpha of the node `key` of what `build` draws: at rest, then
/// with the pointer over it.
fn plate_alphas(theme: &Theme, key: Key, build: impl Fn(&ViewCx<'_>) -> View) -> (f32, f32) {
    let surface = ControlSurface::new();
    let look = SurfaceLook {
        theme,
        size: (760.0, 560.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let now = Instant::now();
    let mut tree = Tree::new(true, theme);
    let drawn = surface.build(&look, &tree, now, &build);
    let rest = plate(node(&drawn, key)).alpha;
    tree.apply(drawn, now);
    tree.layout_measured((760.0, 560.0), fake_measure);
    let at = rect_of(&tree, key);
    let side = (at.w, at.h);
    assert_eq!(
        side,
        (control::ICON_BUTTON_SIZE, control::ICON_BUTTON_SIZE),
        "{key:?}"
    );
    let mut input = Interaction::new();
    input.pointer(
        &mut tree,
        &InputEvent::PointerMotion {
            x: at.x + at.w / 2.0,
            y: at.y + at.h / 2.0,
        },
        now,
    );
    let hovered = surface.build(&look, &tree, now, &build);
    (rest, plate(node(&hovered, key)).alpha)
}

#[test]
fn back_and_rescan_are_32_px_circles_with_a_plate_only_under_the_pointer() {
    let theme = Theme::dark();
    let back = plate_alphas(&theme, steps::back_key(), view::back_icon);
    assert_eq!(back, (0.0, 1.0), "the back control");
    let rescan = plate_alphas(&theme, Key::named("scan"), |cx| {
        rows::items_list(&theme, Key::named("list"), cx, &scan_items(true))
    });
    assert_eq!(rescan, (0.0, 1.0), "the rescan control");
    // A scan the policy does not allow shows dimmed and takes nothing.
    let view = at_rest(&theme, |cx| {
        rows::items_list(&theme, Key::named("list"), cx, &scan_items(false))
    });
    let control = node(&view, Key::named("scan"));
    assert!(!control.interactive, "no action: inert");
    assert!(control.opacity < 1.0, "and dimmed");
}

/// A section label with the scan control, which `allowed` or not.
fn scan_items(allowed: bool) -> Vec<Item> {
    vec![rows::label(
        "scan",
        "Wi-Fi",
        Aside::Control {
            key: Key::named("scan"),
            icon: "view-refresh",
            label: "Scan",
            action: allowed.then_some(celestina_shell::connectivity::Action::Scan(
                Section::Network,
            )),
        },
    )]
}

fn page_island() -> (Island, Instant) {
    let t0 = Instant::now();
    let mut island = Island::new("DP-1", (760.0, 560.0));
    island.set_reduced_motion(true);
    island.set_connectivity(&sample::ready());
    island.open(PageId::NETWORK, t0);
    step(&mut island, t0);
    (island, t0)
}

#[test]
fn every_button_keeps_its_key_and_its_action() {
    use crate::island::pages::network as network_page;
    use celestina_shell::connectivity::Action;
    let (mut island, t) = page_island();
    // The card of the link in use: leave (primary).
    click(&mut island, network_page::row_key("home"), t);
    assert!(island.page.node_by_key(steps::back_key()).is_some());
    assert_eq!(
        click(&mut island, steps::primary_key(), t),
        [IslandAction::Connectivity(Action::Leave(sample::id(
            "home"
        )))]
    );
    // A saved row's card: join (primary), forget (secondary).
    click(&mut island, network_page::row_key("cafe"), t);
    assert_eq!(
        click(&mut island, steps::primary_key(), t),
        [IslandAction::Connectivity(Action::Join(sample::id("cafe")))]
    );
    click(&mut island, network_page::row_key("cafe"), t);
    assert_eq!(
        click(&mut island, steps::secondary_key(), t),
        [IslandAction::Connectivity(Action::Forget(sample::id(
            "cafe"
        )))]
    );
    // The back control leaves the step and sends nothing.
    click(&mut island, network_page::row_key("cafe"), t);
    assert!(click(&mut island, steps::back_key(), t).is_empty());
    assert!(island.step.is_none());
    // The keys of the other pages' buttons are the ones the Island maps.
    let view = clipboard_view(&Theme::dark(), true);
    for key in [
        clipboard::pause_key(),
        clipboard::confirm_key(),
        clipboard::cancel_key(),
    ] {
        let button = node(&view, key);
        assert!(button.interactive && button.focusable, "{key:?}");
    }
    let picker = place_view(&Theme::dark(), Some(&a_reading()));
    for key in [place::back_key(), place::remove_key()] {
        assert!(node(&picker, key).interactive, "{key:?}");
    }
}

#[test]
fn a_dim_connect_is_left_out_of_the_tab_order() {
    let state = sample::ready();
    let step = password_step();
    let after_field = |secret| {
        StepModel {
            step: &step,
            focus: StepFocus::Field(0),
            secret,
            name: "",
            detail: DetailParts::of(&state, &step),
            device: DeviceParts::default(),
        }
        .tab(false)
    };
    assert_eq!(after_field(SecretFieldState::Empty), StepFocus::Secondary);
    assert_eq!(
        after_field(SecretFieldState::HasContent { dots: 2 }),
        StepFocus::Primary
    );
}

#[test]
fn the_clipboard_delete_is_danger_and_after_cancel() {
    let theme = Theme::dark();
    let view = clipboard_view(&theme, true);
    let bar = node(&view, Key::named("clip-bar"));
    let at = |key| bar.children.iter().position(|part| part.key == key);
    assert!(at(clipboard::cancel_key()) < at(clipboard::confirm_key()));
    assert_eq!(
        plate(node(&view, clipboard::confirm_key())).role,
        Role::Danger
    );
}
