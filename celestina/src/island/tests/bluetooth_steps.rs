//! The Bluetooth steps on the Island (CEL-I-027): a device row opens its
//! card, the card's buttons ask, a pairing request shows its step (opening
//! the page when it is not shown), the answers reach the app, and leaving a
//! step that waits for an answer cancels it once.

use celestina_shell::connectivity::{Action, BtAddress, Section};

use super::network_steps::{click, type_text};
use super::*;
use crate::{
    connectivity::{state::sample, AskAgent, PairingAnswer, PairingAsk},
    island::{
        pages::{
            bluetooth::row_key,
            steps::{self, SheetStep, StepFocus},
        },
        step_state::StepState,
    },
    pieces::SheetKind,
};

fn bell() -> Key {
    Key::named("bell")
}

const HEADSET: &str = "AA:BB:CC:DD:EE:01";
const KEYBOARD: &str = "AA:BB:CC:DD:EE:02";
const STRANGER: &str = "AA:BB:CC:DD:EE:03";

fn address(raw: &str) -> BtAddress {
    sample::address(raw)
}

/// The Island's Bluetooth page, open and laid out.
fn page_island() -> (Island, Instant) {
    let t0 = Instant::now();
    let mut island = Island::new("DP-1", (760.0, 560.0));
    island.set_reduced_motion(true);
    island.set_connectivity(&sample::ready());
    island.open(PageId::BLUETOOTH, t0);
    step(&mut island, t0);
    (island, t0)
}

/// The Bluetooth page as the bell's sheet, settled.
fn sheet_island() -> (Island, Instant) {
    let (mut island, t0) = bar_island(1920.0);
    island.set_connectivity(&sample::ready());
    step(&mut island, t0);
    assert_eq!(
        island.sheet_request(
            bell(),
            SheetKind::Page(PageId::BLUETOOTH),
            t0,
            &mut fake_measure
        ),
        None
    );
    let t = t0 + ms(500);
    step(&mut island, t);
    (island, t)
}

/// An Island with no page open at all.
fn idle_island() -> (Island, Instant) {
    let t0 = Instant::now();
    let mut island = Island::new("DP-1", (760.0, 560.0));
    island.set_reduced_motion(true);
    island.set_connectivity(&sample::ready());
    step(&mut island, t0);
    (island, t0)
}

fn open_step(island: &Island) -> Option<SheetStep> {
    island.step.as_ref().map(|open| open.step().clone())
}

fn confirm(raw: &str) -> PairingAsk {
    PairingAsk::Confirm {
        device: address(raw),
        passkey: 123_456,
        request: 1,
    }
}

fn cancel(raw: &str) -> IslandAction {
    IslandAction::Pairing {
        device: address(raw),
        answer: PairingAnswer::Cancel,
    }
}

/// The cancel of a question that could not be shown: not the person's.
fn dropped(raw: &str) -> IslandAction {
    IslandAction::PairingDropped {
        device: address(raw),
    }
}

/// The sample state with the Stranger row `paired` or not, and the adapter
/// `powered` or not.
fn state_with(paired: bool, powered: bool) -> ConnectivityState {
    use celestina_shell::connectivity::{BtIcon, BtRow, BtSection, Service};
    let rows = sample::bluetooth()
        .rows()
        .iter()
        .filter(|row| row.address().as_str() != STRANGER)
        .cloned()
        .map(Some)
        .chain(std::iter::once(BtRow::new(
            STRANGER,
            "Stranger",
            BtIcon::Other,
            paired,
            false,
            paired,
            None,
        )))
        .flatten()
        .collect::<Vec<_>>();
    let mut state = sample::ready();
    state.apply(&crate::connectivity::ConnectivityEvent::Bluetooth(
        Service::Ready(BtSection::new(powered, false, rows)),
    ));
    state
}

/// What a key sends, with what the Island owes the app by itself.
fn feed_out(island: &mut Island, ev: InputEvent, t: Instant) -> Vec<IslandAction> {
    let mut sent = feed(island, ev, t);
    sent.extend(island.take_outbox());
    sent
}

#[test]
fn a_click_on_a_device_row_opens_its_card_and_sends_nothing() {
    for (mut island, t) in [page_island(), sheet_island()] {
        for raw in [HEADSET, KEYBOARD, STRANGER] {
            let sent = click(&mut island, row_key(raw), t);
            assert!(sent.is_empty(), "{raw}: a row never acts");
            assert_eq!(
                open_step(&island),
                Some(SheetStep::DeviceDetail(address(raw)))
            );
            assert!(island.take_outbox().is_empty());
            feed(&mut island, key_event(ESCAPE), t);
            assert_eq!(open_step(&island), None);
        }
    }
}

#[test]
fn the_cards_buttons_send_connect_disconnect_pair_and_forget() {
    let (mut island, t) = sheet_island();
    click(&mut island, row_key(HEADSET), t);
    assert_eq!(
        click(&mut island, steps::primary_key(), t),
        [IslandAction::Connectivity(Action::DisconnectDevice(
            address(HEADSET)
        ))]
    );
    assert_eq!(open_step(&island), None);
    click(&mut island, row_key(KEYBOARD), t);
    assert_eq!(
        click(&mut island, steps::primary_key(), t),
        [IslandAction::Connectivity(Action::ConnectDevice(address(
            KEYBOARD
        )))]
    );
    click(&mut island, row_key(KEYBOARD), t);
    assert_eq!(
        click(&mut island, steps::secondary_key(), t),
        [IslandAction::Connectivity(Action::ForgetDevice(address(
            KEYBOARD
        )))]
    );
    click(&mut island, row_key(STRANGER), t);
    assert_eq!(
        click(&mut island, steps::primary_key(), t),
        [IslandAction::Connectivity(Action::Pair(address(STRANGER)))]
    );
    assert_eq!(open_step(&island), None);
    // Back to the list, with the keyboard on the row that opened the card.
    assert!(island.sheets.is_open());
    assert!(island.take_outbox().is_empty(), "a card owes nothing");
}

#[test]
fn a_pairing_request_with_the_sheet_open_shows_its_step() {
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    assert_eq!(
        open_step(&island),
        Some(SheetStep::Confirm {
            device: address(STRANGER),
            passkey: 123_456
        })
    );
    assert_eq!(
        island.step.as_ref().map(StepState::focus),
        Some(StepFocus::Primary)
    );
    island.pairing_ask_at(
        &PairingAsk::Pin {
            device: address(KEYBOARD),
            request: 1,
        },
        t,
    );
    assert_eq!(open_step(&island), Some(SheetStep::Pin(address(KEYBOARD))));
    assert_eq!(
        island.step.as_ref().map(StepState::focus),
        Some(StepFocus::Field(0))
    );
    island.pairing_ask_at(
        &PairingAsk::Passkey {
            device: address(KEYBOARD),
            passkey: 7,
        },
        t,
    );
    assert_eq!(
        open_step(&island),
        Some(SheetStep::Passkey {
            device: address(KEYBOARD),
            passkey: 7
        })
    );
}

#[test]
fn a_pairing_request_with_no_bluetooth_page_opens_the_page_on_its_step() {
    // Nothing shown.
    let (mut island, t) = idle_island();
    assert_eq!(island.page_shown(), None);
    island.pairing_ask_at(&confirm(STRANGER), t);
    assert_eq!(island.page_shown(), Some(PageId::BLUETOOTH));
    assert!(island.state.is_open(), "the Island's page, not a sheet");
    assert!(matches!(
        open_step(&island),
        Some(SheetStep::Confirm { .. })
    ));
    assert!(island.take_outbox().is_empty());
    // Another page shown: it gives way.
    let (mut island, t) = page_island();
    island.open(PageId::NETWORK, t);
    island.pairing_ask_at(
        &PairingAsk::Pin {
            device: address(KEYBOARD),
            request: 1,
        },
        t,
    );
    assert_eq!(island.page_shown(), Some(PageId::BLUETOOTH));
    assert_eq!(open_step(&island), Some(SheetStep::Pin(address(KEYBOARD))));
}

#[test]
fn a_request_that_cannot_be_shown_now_is_parked_and_one_for_an_unlisted_device_is_cancelled() {
    let (mut island, t) = idle_island();
    island.set_keyboard_claimed(true);
    island.pairing_ask_at(&confirm(STRANGER), t);
    assert_eq!(open_step(&island), None);
    assert!(island.take_outbox().is_empty(), "parked, not cancelled");
    assert!(island.parked.is_some());
    // The prompt ends: the step opens.
    island.set_keyboard_claimed(false);
    island.tick_asks(t);
    assert!(matches!(
        open_step(&island),
        Some(SheetStep::Confirm { .. })
    ));
    assert!(island.parked.is_none());
    // A device the list does not hold has no step to show.
    let (mut island, t) = page_island();
    island.pairing_ask_at(&confirm("AA:BB:CC:DD:EE:99"), t);
    assert_eq!(open_step(&island), None);
    assert_eq!(island.take_outbox(), [dropped("AA:BB:CC:DD:EE:99")]);
}

#[test]
fn a_request_that_cannot_be_shown_touches_nothing_on_screen() {
    // An unlisted device on an Island with nothing shown: no page opens.
    let (mut island, t) = idle_island();
    island.pairing_ask_at(&confirm("AA:BB:CC:DD:EE:99"), t);
    assert_eq!(island.page_shown(), None);
    assert!(!island.state.is_open());
    assert_eq!(island.take_outbox(), [dropped("AA:BB:CC:DD:EE:99")]);
    // Another sheet in the way: it stays.
    let (mut island, t) = bar_island(1920.0);
    island.set_connectivity(&sample::ready());
    step(&mut island, t);
    island.sheet_request(
        bell(),
        SheetKind::Page(PageId::NETWORK),
        t,
        &mut fake_measure,
    );
    let t = t + ms(500);
    step(&mut island, t);
    assert_eq!(island.page_shown(), Some(PageId::NETWORK));
    island.pairing_ask_at(&confirm(STRANGER), t);
    assert_eq!(island.page_shown(), Some(PageId::NETWORK));
    assert!(island.sheets.is_open());
    assert!(island.take_outbox().is_empty(), "parked behind the sheet");
    assert!(island.parked.is_some());
}

#[test]
fn a_request_does_not_take_over_a_step_of_another_page() {
    let (mut island, t) = page_island();
    island.open(PageId::NETWORK, t);
    island.step = Some(StepState::opened(
        PageId::NETWORK,
        SheetStep::Hidden,
        &island.connectivity,
    ));
    island.pairing_ask_at(&confirm(STRANGER), t);
    assert_eq!(island.page_shown(), Some(PageId::NETWORK));
    assert_eq!(open_step(&island), Some(SheetStep::Hidden));
    assert!(island.take_outbox().is_empty(), "parked behind the step");
    assert!(island.parked.is_some());
}

#[test]
fn yes_and_no_reach_the_answer_and_cancel_nothing_after() {
    for (button, answer) in [
        (steps::primary_key(), PairingAnswer::Yes),
        (steps::secondary_key(), PairingAnswer::No),
    ] {
        let (mut island, t) = sheet_island();
        island.pairing_ask_at(&confirm(STRANGER), t);
        let sent = click(&mut island, button, t);
        assert_eq!(
            sent,
            [IslandAction::Pairing {
                device: address(STRANGER),
                answer
            }]
        );
        assert_eq!(open_step(&island), None);
        // Closing the sheet afterwards cancels nothing: it was answered.
        island.close_sheet(t);
        assert!(island.take_outbox().is_empty());
    }
}

#[test]
fn enter_on_confirm_answers_yes() {
    let (mut island, t) = page_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    assert_eq!(
        feed_out(&mut island, key_event(ENTER), t),
        [IslandAction::Pairing {
            device: address(STRANGER),
            answer: PairingAnswer::Yes
        }]
    );
}

#[test]
fn a_pin_submit_reaches_the_answer_and_is_never_printed() {
    let (mut island, t) = page_island();
    island.pairing_ask_at(
        &PairingAsk::Pin {
            device: address(KEYBOARD),
            request: 1,
        },
        t,
    );
    type_text(&mut island, "4821", t);
    let sent = feed_out(&mut island, key_event(ENTER), t);
    assert_eq!(
        sent,
        [IslandAction::Pairing {
            device: address(KEYBOARD),
            answer: PairingAnswer::Pin("4821".to_owned())
        }]
    );
    assert!(!format!("{sent:?}").contains("4821"));
    assert_eq!(open_step(&island), None);
    // Answered: leaving the page cancels nothing.
    island.close(t);
    assert!(island.take_outbox().is_empty());
}

#[test]
fn a_pin_the_agent_would_refuse_does_not_submit() {
    let (mut island, t) = page_island();
    island.pairing_ask_at(
        &PairingAsk::Pin {
            device: address(KEYBOARD),
            request: 1,
        },
        t,
    );
    // Nothing typed.
    assert!(feed_out(&mut island, key_event(ENTER), t).is_empty());
    // A character a PIN cannot hold.
    type_text(&mut island, "12-4", t);
    assert!(feed_out(&mut island, key_event(ENTER), t).is_empty());
    assert_eq!(open_step(&island), Some(SheetStep::Pin(address(KEYBOARD))));
    // The primary button asks nothing either.
    assert!(click(&mut island, steps::primary_key(), t).is_empty());
    assert_eq!(open_step(&island), Some(SheetStep::Pin(address(KEYBOARD))));
}

#[test]
fn a_withdrawn_request_returns_to_the_list_with_no_answer() {
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    assert!(island.pairing_withdrawn(AskAgent::Pairing, t));
    island.tick_asks(t + ms(1500));
    assert_eq!(open_step(&island), None);
    assert!(island.sheets.is_open(), "the list is shown again");
    assert!(island.take_outbox().is_empty());
    // Nor does closing the sheet afterwards.
    island.close_sheet(t);
    assert!(island.take_outbox().is_empty());
    // With no pairing step open, a withdrawal changes nothing.
    let (mut island, t) = sheet_island();
    click(&mut island, row_key(HEADSET), t);
    assert!(!island.pairing_withdrawn(AskAgent::Pairing, t));
    assert_eq!(
        open_step(&island),
        Some(SheetStep::DeviceDetail(address(HEADSET)))
    );
}

#[test]
fn closing_the_sheet_during_a_request_answers_cancel() {
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    island.close_sheet(t);
    assert_eq!(island.take_outbox(), [cancel(STRANGER)]);
    assert!(island.take_outbox().is_empty(), "taken once");
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(
        &PairingAsk::Pin {
            device: address(KEYBOARD),
            request: 1,
        },
        t,
    );
    island.close_sheet(t);
    assert_eq!(island.take_outbox(), [cancel(KEYBOARD)]);
}

#[test]
fn every_way_out_of_a_request_cancels_it_once() {
    // Escape, the back control and the cancel button.
    for leave in [0, 1, 2] {
        let (mut island, t) = sheet_island();
        island.pairing_ask_at(
            &PairingAsk::Pin {
                device: address(KEYBOARD),
                request: 1,
            },
            t,
        );
        let sent = match leave {
            0 => feed_out(&mut island, key_event(ESCAPE), t),
            1 => click(&mut island, steps::back_key(), t),
            _ => click(&mut island, steps::secondary_key(), t),
        };
        let mut all = sent;
        all.extend(island.take_outbox());
        assert_eq!(all, [cancel(KEYBOARD)], "way {leave}");
        island.close_sheet(t);
        assert!(island.take_outbox().is_empty(), "way {leave}: once");
    }
    // The page switched.
    let (mut island, t) = page_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    island.open(PageId::NETWORK, t);
    assert_eq!(island.take_outbox(), [cancel(STRANGER)]);
    // The keyboard left.
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    feed(&mut island, InputEvent::FocusLost, t);
    assert_eq!(island.take_outbox(), [cancel(STRANGER)]);
    island.close_sheet(t);
    assert!(island.take_outbox().is_empty());
}

#[test]
fn leaving_a_passkey_step_cancels_the_pairing_itself() {
    let (mut island, t) = sheet_island();
    let ask = PairingAsk::Passkey {
        device: address(KEYBOARD),
        passkey: 42,
    };
    island.pairing_ask_at(&ask, t);
    // Its one button only goes back.
    assert!(click(&mut island, steps::secondary_key(), t).is_empty());
    assert_eq!(open_step(&island), None);
    assert_eq!(
        island.take_outbox(),
        [IslandAction::Connectivity(Action::CancelPair(address(
            KEYBOARD
        )))]
    );
    assert!(island.take_outbox().is_empty());
}

#[test]
fn a_passkey_step_closes_without_a_cancel_once_the_device_is_paired() {
    let (mut island, t) = sheet_island();
    let ask = PairingAsk::Passkey {
        device: address(STRANGER),
        passkey: 42,
    };
    island.pairing_ask_at(&ask, t);
    let mut state = sample::ready();
    let others = sample::bluetooth()
        .rows()
        .iter()
        .filter(|row| row.address().as_str() != STRANGER)
        .cloned()
        .map(Some)
        .collect::<Vec<_>>();
    let now_paired = celestina_shell::connectivity::BtRow::new(
        STRANGER,
        "Stranger",
        celestina_shell::connectivity::BtIcon::Other,
        true,
        false,
        true,
        None,
    );
    let paired = celestina_shell::connectivity::BtSection::new(
        true,
        false,
        others
            .into_iter()
            .chain(std::iter::once(now_paired))
            .flatten(),
    );
    state.apply(&crate::connectivity::ConnectivityEvent::Bluetooth(
        celestina_shell::connectivity::Service::Ready(paired),
    ));
    island.set_connectivity(&state);
    assert_eq!(open_step(&island), None);
    assert!(island.take_outbox().is_empty());
}

#[test]
fn a_passkey_step_of_a_device_listed_as_paired_stays_until_it_pairs_again() {
    let (mut island, t) = sheet_island();
    island.set_connectivity(&state_with(true, true));
    let ask = PairingAsk::Passkey {
        device: address(STRANGER),
        passkey: 42,
    };
    island.pairing_ask_at(&ask, t);
    // An unrelated update (the adapter's discovery, a battery level...).
    island.set_connectivity(&state_with(true, false));
    island.set_connectivity(&state_with(true, true));
    assert!(matches!(
        open_step(&island),
        Some(SheetStep::Passkey { .. })
    ));
    // It is dropped and pairs again: the step ends then.
    island.set_connectivity(&state_with(false, true));
    assert!(matches!(
        open_step(&island),
        Some(SheetStep::Passkey { .. })
    ));
    island.set_connectivity(&state_with(true, true));
    assert_eq!(open_step(&island), None);
    assert!(island.take_outbox().is_empty());
}

#[test]
fn a_second_request_cancels_the_first_of_another_device() {
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    island.pairing_ask_at(
        &PairingAsk::Pin {
            device: address(KEYBOARD),
            request: 1,
        },
        t,
    );
    assert_eq!(island.take_outbox(), [cancel(STRANGER)]);
    assert_eq!(open_step(&island), Some(SheetStep::Pin(address(KEYBOARD))));
}

#[test]
fn a_second_request_of_the_same_device_replaces_without_cancelling_it() {
    // The agent already holds the new request: a cancel would kill it.
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    island.pairing_ask_at(&confirm(STRANGER), t);
    assert!(island.take_outbox().is_empty());
    assert!(matches!(
        open_step(&island),
        Some(SheetStep::Confirm { .. })
    ));
}

#[test]
fn opening_the_bluetooth_page_asks_for_one_scan() {
    let scan = IslandAction::Connectivity(Action::Scan(Section::Bluetooth));
    let (mut island, t) = sheet_island();
    assert_eq!(island.take_opening(), Some(scan));
    assert_eq!(island.take_opening(), None, "once per opening");
    // A card and its way back are the same opening.
    click(&mut island, row_key(HEADSET), t);
    feed(&mut island, key_event(ESCAPE), t);
    assert_eq!(island.take_opening(), None);
    let (mut island, t) = page_island();
    assert_eq!(
        island.take_opening(),
        Some(IslandAction::Connectivity(Action::Scan(Section::Bluetooth)))
    );
    // Network next: its own scan; and Bluetooth again: another.
    island.open(PageId::NETWORK, t);
    assert_eq!(
        island.take_opening(),
        Some(IslandAction::Connectivity(Action::Scan(Section::Network)))
    );
    island.open(PageId::BLUETOOTH, t);
    assert!(island.take_opening().is_some());
}

#[test]
fn the_scan_waits_for_the_adapter_and_is_still_asked_once() {
    let scan = IslandAction::Connectivity(Action::Scan(Section::Bluetooth));
    let (mut island, _) = page_island();
    island.set_connectivity(&state_with(false, false));
    assert_eq!(island.take_opening(), None, "the adapter is off");
    assert_eq!(island.take_opening(), None);
    island.set_connectivity(&state_with(false, true));
    assert_eq!(island.take_opening(), Some(scan));
    assert_eq!(island.take_opening(), None, "once per opening");
}

#[test]
fn a_page_opened_by_a_request_asks_for_no_scan() {
    let (mut island, t) = idle_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    assert_eq!(island.page_shown(), Some(PageId::BLUETOOTH));
    assert_eq!(island.take_opening(), None, "discovery hurts a pairing");
    assert!(island.take_pending().is_empty());
}

#[test]
fn what_the_island_owes_is_handed_out_with_the_openings() {
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    island.close_sheet(t);
    let pending = island.take_pending();
    assert!(pending.contains(&cancel(STRANGER)), "{pending:?}");
    assert!(island.take_pending().is_empty());
}

#[test]
fn a_refused_scan_does_not_swallow_the_next_pages_opening() {
    let net = || IslandAction::Connectivity(Action::Scan(Section::Network));
    let (mut island, t) = page_island();
    island.set_connectivity(&state_with(false, false));
    assert_eq!(island.take_opening(), None, "the adapter is off");
    island.open(PageId::NETWORK, t);
    assert_eq!(island.take_opening(), Some(net()));
    // Straight to Bluetooth, refused, then back: the Network page opened
    // again and asks again.
    island.open(PageId::BLUETOOTH, t);
    assert_eq!(island.take_opening(), None);
    island.open(PageId::NETWORK, t);
    assert_eq!(island.take_opening(), Some(net()));
}

// ---- BT-1: authorization, service and file steps -----------------------------

use celestina_shell::bluetooth_files::{FileKind, ServiceName};
use celestina_ui::ViewKind;

use crate::{
    connectivity::{ConnectivityEvent, PushAsk, TransferState},
    island::pages::bluetooth as bluetooth_page,
};

const UUID: &str = "0000110d-0000-1000-8000-00805f9b34fb";

fn push(name: &str) -> PairingAsk {
    PairingAsk::Push(PushAsk {
        push: 5,
        device: address(STRANGER),
        alias: "Pixel 8".to_owned(),
        name: name.to_owned(),
        size: Some(3_200_000),
        kind: FileKind::Image,
    })
}

fn pushed(accept: bool) -> IslandAction {
    IslandAction::Push {
        push: 5,
        device: address(STRANGER),
        accept,
    }
}

fn answer(raw: &str, answer: PairingAnswer) -> IslandAction {
    IslandAction::Pairing {
        device: address(raw),
        answer,
    }
}

fn focus_of(island: &Island) -> Option<StepFocus> {
    island.step.as_ref().map(StepState::focus)
}

/// The Network page as the bell's sheet, settled: another sheet in the way.
fn network_sheet_island() -> (Island, Instant) {
    let (mut island, t) = bar_island(1920.0);
    island.set_connectivity(&sample::ready());
    step(&mut island, t);
    island.sheet_request(
        bell(),
        SheetKind::Page(PageId::NETWORK),
        t,
        &mut fake_measure,
    );
    let t = t + ms(500);
    step(&mut island, t);
    (island, t)
}

/// The view of the open step, from what the Island holds.
fn step_view(island: &Island) -> celestina_ui::View {
    let open = island.step.as_ref().expect("a step is open");
    let model = open.model(&island.connectivity);
    crate::island::pages::at_rest(&island.theme, |controls| {
        steps::view_with(&island.theme, controls, &island.connectivity, &model).expect("a view")
    })
}

fn texts(v: &celestina_ui::View) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![v];
    while let Some(n) = stack.pop() {
        if let ViewKind::Text { text, .. } = &n.kind {
            out.push(text.clone());
        }
        stack.extend(n.children.iter());
    }
    out
}

#[test]
fn push_step_focuses_reject() {
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&push("foto.jpg"), t);
    assert!(matches!(open_step(&island), Some(SheetStep::Push(_))));
    assert_eq!(focus_of(&island), Some(StepFocus::Secondary));
    let shown = texts(&step_view(&island));
    for word in [
        "Rechazar",
        "Aceptar",
        "Se guarda en",
        "Descargas",
        "foto.jpg",
    ] {
        assert!(shown.iter().any(|t| t == word), "{word} in {shown:?}");
    }
    assert!(
        shown.contains(&"3,2 MB \u{b7} Imagen".to_owned()),
        "{shown:?}"
    );
    // Enter on the focused part refuses; Aceptar is the other button.
    assert_eq!(feed_out(&mut island, key_event(ENTER), t), [pushed(false)]);
    island.pairing_ask_at(&push("foto.jpg"), t);
    assert_eq!(click(&mut island, steps::primary_key(), t), [pushed(true)]);
    assert!(
        island.take_outbox().is_empty(),
        "answered: nothing to cancel"
    );
}

#[test]
fn escape_on_push_rejects() {
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&push("foto.jpg"), t);
    assert_eq!(feed_out(&mut island, key_event(ESCAPE), t), [pushed(false)]);
    assert_eq!(open_step(&island), None);
    // Closing the sheet on it is a refusal too, once.
    island.pairing_ask_at(&push("foto.jpg"), t);
    island.close_sheet(t);
    assert_eq!(island.take_outbox(), [pushed(false)]);
    assert!(island.take_outbox().is_empty());
}

#[test]
fn authorize_step_answers_yes_on_emparejar() {
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(
        &PairingAsk::Authorize {
            device: address(STRANGER),
            request: 1,
        },
        t,
    );
    assert_eq!(
        open_step(&island),
        Some(SheetStep::Authorize(address(STRANGER)))
    );
    assert_eq!(focus_of(&island), Some(StepFocus::Secondary));
    let shown = texts(&step_view(&island));
    for word in [
        "Pide emparejarse sin c\u{f3}digo. Acepta solo si lo est\u{e1}s conectando t\u{fa}.",
        "No permitir",
        "Emparejar",
    ] {
        assert!(shown.iter().any(|t| t == word), "{word} in {shown:?}");
    }
    assert_eq!(
        click(&mut island, steps::primary_key(), t),
        [answer(STRANGER, PairingAnswer::Yes)]
    );
    // The negative control and Escape say no.
    for leave in [0, 1] {
        island.pairing_ask_at(
            &PairingAsk::Authorize {
                device: address(STRANGER),
                request: 1,
            },
            t,
        );
        let mut sent = if leave == 0 {
            click(&mut island, steps::secondary_key(), t)
        } else {
            feed(&mut island, key_event(ESCAPE), t)
        };
        sent.extend(island.take_outbox());
        assert_eq!(sent, [answer(STRANGER, PairingAnswer::No)], "way {leave}");
    }
}

#[test]
fn service_step_shows_name_and_uuid() {
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(
        &PairingAsk::Service {
            device: address(HEADSET),
            service: ServiceName::Audio,
            uuid: UUID.to_owned(),
            request: 1,
        },
        t,
    );
    assert!(matches!(
        open_step(&island),
        Some(SheetStep::Service { .. })
    ));
    assert_eq!(focus_of(&island), Some(StepFocus::Secondary));
    let shown = texts(&step_view(&island));
    for word in [
        "Servicio",
        "Audio",
        "Estado",
        "Sin emparejar",
        "Identificador",
        UUID,
        "No permitir",
        "Permitir esta vez",
    ] {
        assert!(shown.iter().any(|t| t == word), "{word} in {shown:?}");
    }
    assert_eq!(
        click(&mut island, steps::primary_key(), t),
        [answer(HEADSET, PairingAnswer::Yes)]
    );
}

#[test]
fn a_long_file_name_wraps_and_is_not_cut() {
    let name = "Captura de pantalla 2026-12-25 a las 16.40.12 (versi\u{f3}n para imprimir).pdf";
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&push(name), t);
    let view = step_view(&island);
    let mut stack = vec![&view];
    let mut found = None;
    while let Some(n) = stack.pop() {
        if let ViewKind::Text {
            text,
            style,
            max_width,
            ..
        } = &n.kind
        {
            if text == name {
                found = Some((*style, *max_width));
            }
        }
        stack.extend(n.children.iter());
    }
    let (style, max_width) = found.expect("the whole name is drawn");
    let width = max_width.expect("a wrap width");
    let one_line = crate::island::pages::measure_real(name, &style, None);
    let wrapped = crate::island::pages::measure_real(name, &style, Some(width));
    assert!(one_line.0 > width, "the name does not fit one line");
    assert!(wrapped.1 > one_line.1, "so it wraps instead of being cut");
    assert!(wrapped.0 <= width + 0.5);
}

#[test]
fn an_ask_behind_another_sheet_is_parked_and_pulses() {
    let (mut island, t) = network_sheet_island();
    island.set_reduced_motion(false);
    assert_eq!(island.bar_cx().asking, None);
    island.pairing_ask_at(&confirm(STRANGER), t);
    assert_eq!(open_step(&island), None);
    assert!(island.take_outbox().is_empty(), "no answer: the ask waits");
    assert_eq!(
        island.page_shown(),
        Some(PageId::NETWORK),
        "nothing replaced"
    );
    let wait = island.tick_asks(t);
    assert_eq!(island.bar_cx().asking, Some(true));
    assert!(wait.is_some(), "the pulse asks for frames");
    island.tick_asks(t + ms(700));
    assert_eq!(island.bar_cx().asking, Some(false));
    island.tick_asks(t + ms(1400));
    assert_eq!(island.bar_cx().asking, Some(true));
    // Reduced motion: steady, no half period.
    island.set_reduced_motion(true);
    island.tick_asks(t + ms(2100));
    assert_eq!(island.bar_cx().asking, Some(true));
}

#[test]
fn closing_the_other_sheet_shows_the_parked_step() {
    let (mut island, t) = network_sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    island.tick_asks(t);
    assert_eq!(open_step(&island), None);
    island.close_sheet(t);
    let later = t + ms(600);
    step(&mut island, later);
    island.tick_asks(later);
    assert!(matches!(
        open_step(&island),
        Some(SheetStep::Confirm { .. })
    ));
    assert_eq!(island.page_shown(), Some(PageId::BLUETOOTH));
    assert!(island.parked.is_none());
    assert_eq!(island.bar_cx().asking, None, "the pulse stops");
    assert!(island.take_outbox().is_empty());
}

#[test]
fn pressing_the_bluetooth_piece_shows_the_parked_step() {
    let (mut island, t) = network_sheet_island();
    island.pairing_ask_at(
        &PairingAsk::Authorize {
            device: address(STRANGER),
            request: 1,
        },
        t,
    );
    island.close_sheet(t);
    let t = t + ms(600);
    step(&mut island, t);
    island.sheet_request(
        bell(),
        SheetKind::Page(PageId::BLUETOOTH),
        t,
        &mut fake_measure,
    );
    let t = t + ms(500);
    step(&mut island, t);
    island.tick_asks(t);
    assert!(matches!(open_step(&island), Some(SheetStep::Authorize(_))));
}

#[test]
fn withdrawn_clears_a_parked_ask() {
    let (mut island, t) = network_sheet_island();
    island.pairing_ask_at(&push("foto.jpg"), t);
    assert!(island.parked.is_some());
    island.pairing_ask_at(&PairingAsk::Withdrawn(AskAgent::Files), t);
    assert!(island.parked.is_none());
    assert_eq!(open_step(&island), None, "no line for what nobody saw");
    assert!(island.take_outbox().is_empty(), "and no answer");
    island.tick_asks(t);
    assert_eq!(island.bar_cx().asking, None);
}

#[test]
fn a_parked_ask_is_replaced_only_by_a_withdrawal() {
    let (mut island, t) = network_sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    // Another device's ask is refused at once; the parked one stays.
    island.pairing_ask_at(
        &PairingAsk::Pin {
            device: address(KEYBOARD),
            request: 1,
        },
        t,
    );
    assert_eq!(island.take_outbox(), [dropped(KEYBOARD)]);
    island.pairing_ask_at(&push("foto.jpg"), t);
    assert_eq!(island.take_outbox(), [pushed(false)]);
    assert!(matches!(
        island.parked.as_ref().map(|(ask, _)| ask),
        Some(PairingAsk::Confirm { .. })
    ));
    // The same device's newer ask takes its place (the agent holds only it).
    island.pairing_ask_at(
        &PairingAsk::Authorize {
            device: address(STRANGER),
            request: 1,
        },
        t,
    );
    assert!(island.take_outbox().is_empty());
    assert!(matches!(
        island.parked.as_ref().map(|(ask, _)| ask),
        Some(PairingAsk::Authorize { .. })
    ));
    island.pairing_ask_at(&PairingAsk::Withdrawn(AskAgent::Pairing), t);
    assert!(island.parked.is_none());
}

#[test]
fn a_parked_ask_whose_device_left_the_list_is_refused() {
    let (mut island, t) = network_sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    let mut state = sample::ready();
    state.apply(&ConnectivityEvent::Bluetooth(
        celestina_shell::connectivity::Service::Unavailable,
    ));
    island.set_connectivity(&state);
    island.close_sheet(t);
    let later = t + ms(600);
    step(&mut island, later);
    island.tick_asks(later);
    assert_eq!(island.take_outbox(), [dropped(STRANGER)]);
    assert!(island.parked.is_none());
}

#[test]
fn withdrawn_shows_the_line_then_the_list() {
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    let title = island.step_title(PageId::BLUETOOTH).expect("title");
    island.pairing_ask_at(&PairingAsk::Withdrawn(AskAgent::Pairing), t);
    let Some(SheetStep::Withdrawn { alias, .. }) = open_step(&island) else {
        panic!("the line of a withdrawn step");
    };
    assert_eq!(
        island.step_title(PageId::BLUETOOTH).as_deref(),
        Some(title.as_str()),
        "the open step's title stays"
    );
    assert!(texts(&step_view(&island)).contains(&crate::copy::bt_withdrawn(&alias)));
    assert!(island.take_outbox().is_empty(), "nothing to answer");
    island.tick_asks(t + ms(1400));
    assert!(matches!(
        open_step(&island),
        Some(SheetStep::Withdrawn { .. })
    ));
    island.tick_asks(t + ms(1500));
    assert_eq!(open_step(&island), None);
    assert!(island.sheets.is_open(), "the list is shown again");
    assert!(island.take_outbox().is_empty());
    // A device's push withdrawn says the same.
    island.pairing_ask_at(&push("foto.jpg"), t);
    island.pairing_ask_at(&PairingAsk::Withdrawn(AskAgent::Files), t);
    assert!(texts(&step_view(&island)).contains(&"Pixel 8 lo cancel\u{f3}".to_owned()));
    // Escape leaves the line at once.
    feed(&mut island, key_event(ESCAPE), t);
    assert_eq!(open_step(&island), None);
}

#[test]
fn a_locked_session_closes_the_step_and_the_parked_ask_with_no_line_and_no_answer() {
    let (mut island, t) = sheet_island();
    island.pairing_ask_at(&push("foto.jpg"), t);
    island.pairing_close_at();
    assert_eq!(open_step(&island), None, "no line either");
    assert!(island.take_outbox().is_empty(), "the app already answered");
    let (mut island, t) = network_sheet_island();
    island.pairing_ask_at(&confirm(STRANGER), t);
    island.pairing_close_at();
    assert!(island.parked.is_none());
    assert!(island.take_outbox().is_empty());
}

#[test]
fn a_lock_drops_the_answers_not_yet_handed_over() {
    for ask in [confirm(STRANGER), push("foto.jpg")] {
        let (mut island, t) = sheet_island();
        island.pairing_ask_at(&ask, t);
        // Left by a command: the answer waits in the outbox for a frame.
        island.open_for_test(PageId::NETWORK, t);
        island.pairing_close_at();
        assert_eq!(island.take_outbox(), [], "{ask:?}");
    }
}

#[test]
fn a_file_neither_takes_nor_closes_a_pairing_on_show() {
    let (mut island, t) = sheet_island();
    let passkey = PairingAsk::Passkey {
        device: address(KEYBOARD),
        passkey: 123_456,
    };
    island.pairing_ask_at(&passkey, t);
    island.pairing_ask_at(&push("foto.jpg"), t);
    assert_eq!(island.take_outbox(), [pushed(false)]);
    island.pairing_ask_at(&PairingAsk::Withdrawn(AskAgent::Files), t);
    assert!(matches!(
        open_step(&island),
        Some(SheetStep::Passkey { .. })
    ));
    // The lock hands the passkey over for the app to refuse.
    assert_eq!(island.pairing_close_at(), (true, Some(passkey)));
    assert_eq!(open_step(&island), None);
    assert_eq!(island.pairing_close_at(), (false, None));
}

fn with_transfer(transferred: u64, size: Option<u64>) -> ConnectivityState {
    let mut state = sample::ready();
    state.apply(&ConnectivityEvent::Transfer(TransferState {
        alias: "Pixel 8".to_owned(),
        name: "foto.jpg".to_owned(),
        transferred,
        size,
    }));
    state
}

#[test]
fn the_transfer_row_has_cancelar_and_it_cancels_the_transfer() {
    let (mut island, t) = sheet_island();
    assert!(island
        .page
        .node_by_key(bluetooth_page::cancel_key())
        .is_none());
    island.set_connectivity(&with_transfer(1_000_000, Some(3_200_000)));
    step(&mut island, t);
    let sent = click(&mut island, bluetooth_page::cancel_key(), t);
    assert_eq!(sent, [IslandAction::CancelTransfer]);
    // The transfer ends: the row goes.
    island.set_connectivity(&sample::ready());
    step(&mut island, t);
    assert!(island
        .page
        .node_by_key(bluetooth_page::cancel_key())
        .is_none());
}
