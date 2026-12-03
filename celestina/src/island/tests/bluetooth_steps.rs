//! The Bluetooth steps on the Island (CEL-I-027): a device row opens its
//! card, the card's buttons ask, a pairing request shows its step (opening
//! the page when it is not shown), the answers reach the app, and leaving a
//! step that waits for an answer cancels it once.

use celestina_shell::connectivity::{Action, BtAddress, Section};

use super::network_steps::{click, type_text};
use super::*;
use crate::{
    connectivity::{state::sample, PairingAnswer, PairingAsk},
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
    island.pairing_ask_at(&PairingAsk::Pin(address(KEYBOARD)), t);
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
    island.pairing_ask_at(&PairingAsk::Pin(address(KEYBOARD)), t);
    assert_eq!(island.page_shown(), Some(PageId::BLUETOOTH));
    assert_eq!(open_step(&island), Some(SheetStep::Pin(address(KEYBOARD))));
}

#[test]
fn a_request_that_cannot_be_shown_is_cancelled() {
    let (mut island, t) = idle_island();
    island.set_keyboard_claimed(true);
    island.pairing_ask_at(&confirm(STRANGER), t);
    assert_eq!(open_step(&island), None);
    assert_eq!(island.take_outbox(), [dropped(STRANGER)]);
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
    assert_eq!(island.take_outbox(), [dropped(STRANGER)]);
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
    assert_eq!(island.take_outbox(), [dropped(STRANGER)]);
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
    island.pairing_ask_at(&PairingAsk::Pin(address(KEYBOARD)), t);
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
    island.pairing_ask_at(&PairingAsk::Pin(address(KEYBOARD)), t);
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
    assert!(island.pairing_withdrawn());
    assert_eq!(open_step(&island), None);
    assert!(island.sheets.is_open(), "the list is shown again");
    assert!(island.take_outbox().is_empty());
    // Nor does closing the sheet afterwards.
    island.close_sheet(t);
    assert!(island.take_outbox().is_empty());
    // With no pairing step open, a withdrawal changes nothing.
    let (mut island, t) = sheet_island();
    click(&mut island, row_key(HEADSET), t);
    assert!(!island.pairing_withdrawn());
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
    island.pairing_ask_at(&PairingAsk::Pin(address(KEYBOARD)), t);
    island.close_sheet(t);
    assert_eq!(island.take_outbox(), [cancel(KEYBOARD)]);
}

#[test]
fn every_way_out_of_a_request_cancels_it_once() {
    // Escape, the back control and the cancel button.
    for leave in [0, 1, 2] {
        let (mut island, t) = sheet_island();
        island.pairing_ask_at(&PairingAsk::Pin(address(KEYBOARD)), t);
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
    island.pairing_ask_at(&PairingAsk::Pin(address(KEYBOARD)), t);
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
