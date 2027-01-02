//! The steps of the network page on the Island (CEL-I-025): a row opens its
//! card or its password step, the keys of an open step go to the step and
//! nowhere else, a submit moves the secret out, and leaving the step by any
//! path clears what was typed.

use celestina_paint::Role;
use celestina_shell::connectivity::{
    Connectivity, Expected, Failure, NetKind, NetSection, NetSecurity, NetState, Resolution,
    Section, Service,
};
use celestina_ui::{SecretFieldState, ViewKind};

use super::*;
use crate::{
    connectivity::{
        self,
        state::{sample, RowStatus},
        ConnectivityEvent, Forwarded, JoinTarget,
    },
    island::{
        pages::steps::{self, SheetStep, StepFocus},
        step_state::StepState,
    },
    pieces::SheetKind,
    sheet::subtitle,
};
use celestina_shell::connectivity::NetRow;

const BACKSPACE: u32 = 0xff08;
const ISO_LEFT_TAB: u32 = 0xfe20;

fn bell() -> Key {
    Key::named("bell")
}

/// The sample's rows and an unsaved protected network: home (in use), cafe
/// (saved, open), work (enterprise, opens nothing), the VPN and `neigh`.
fn section() -> NetSection {
    let mut rows = sample::network().rows().to_vec();
    rows.push(sample::net(
        "neigh",
        NetKind::Wifi,
        "Neighbours",
        NetState::Disconnected,
        NetSecurity::Passphrase,
        false,
    ));
    NetSection::new(true, false, rows)
}

fn state_of(section: NetSection) -> ConnectivityState {
    let mut state = sample::ready();
    state.apply(&ConnectivityEvent::Network(Service::Ready(section)));
    state
}

/// The Island's Network page, open and laid out.
fn page_island() -> (Island, Instant) {
    let t0 = Instant::now();
    let mut island = Island::new("DP-1", (760.0, 560.0));
    island.set_reduced_motion(true);
    island.set_connectivity(&state_of(section()));
    island.open(PageId::NETWORK, t0);
    step(&mut island, t0);
    (island, t0)
}

/// The Network page as the bell's sheet, settled.
fn sheet_island() -> (Island, Instant) {
    let (mut island, t0) = bar_island(1920.0);
    island.set_connectivity(&state_of(section()));
    step(&mut island, t0);
    assert_eq!(
        island.sheet_request(
            bell(),
            SheetKind::Page(PageId::NETWORK),
            t0,
            &mut fake_measure
        ),
        None
    );
    let t = t0 + ms(500);
    step(&mut island, t);
    (island, t)
}

/// How many clicks the tests made: each is later than the one before.
static CLICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// A click on the node `key` of whatever shows the page, late enough after
/// `t` for a node that has just appeared to have faded in (a node at
/// opacity 0 takes no pointer).
pub(super) fn click(island: &mut Island, key: Key, t: Instant) -> Vec<IslandAction> {
    let n = CLICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // What changed is built first, then given time to fade in.
    step(island, t + ms(400 * n));
    let t = t + ms(400 * n + 300);
    step(island, t);
    let at = if island.state.is_open() {
        centre(page_rect(island, key))
    } else {
        let sheet = shown_rect(island, t);
        let Some(r) = island.sheets.body_node_rect(key) else {
            panic!("no sheet node {key:?}");
        };
        (sheet.x + r.x + r.w / 2.0, sheet.y + r.y + r.h / 2.0)
    };
    let out = click_at(island, at, BTN_LEFT, t);
    step(island, t);
    out
}

fn typed(c: char) -> InputEvent {
    InputEvent::Key {
        keysym: u32::from(c),
        code: 0,
        utf8: Some(c.to_string()),
        modifiers: celestina_wayland::Modifiers::default(),
        pressed: true,
        serial: 0,
    }
}

pub(super) fn type_text(island: &mut Island, text: &str, t: Instant) {
    for c in text.chars() {
        assert!(feed(island, typed(c), t).is_empty(), "typing sends nothing");
    }
}

fn shift_tab() -> InputEvent {
    InputEvent::Key {
        keysym: ISO_LEFT_TAB,
        code: 0,
        utf8: None,
        modifiers: celestina_wayland::Modifiers {
            shift: true,
            ..celestina_wayland::Modifiers::default()
        },
        pressed: true,
        serial: 0,
    }
}

fn open_step(island: &Island) -> Option<SheetStep> {
    island.step.as_ref().map(|open| open.step().clone())
}

fn focus_of(island: &Island) -> Option<StepFocus> {
    island.step.as_ref().map(StepState::focus)
}

fn field_of(island: &Island) -> Option<SecretFieldState> {
    island.step.as_ref().map(StepState::field_state)
}

fn password(row: &str, wrong: bool) -> SheetStep {
    SheetStep::Password {
        row: sample::id(row),
        wrong,
    }
}

fn card(row: &str) -> SheetStep {
    SheetStep::NetDetail(sample::id(row))
}

/// Every text the page shown draws.
fn texts(island: &Island) -> Vec<String> {
    let page = island.page_shown().unwrap_or(PageId::NETWORK);
    let view = island.page_cx_at_rest(|cx| page_view(page).view(cx));
    let mut out = Vec::new();
    let mut stack = vec![&view];
    while let Some(node) = stack.pop() {
        if let ViewKind::Text { text, .. } = &node.kind {
            out.push(text.clone());
        }
        stack.extend(node.children.iter());
    }
    out
}

/// The content of a secret, read as the lane reads it: test passwords only.
fn content(secret: &celestina_ui::Secret) -> String {
    let mut line = Vec::new();
    secret.write_line_to(&mut line).expect("a line");
    String::from_utf8(line).expect("text")
}

#[test]
fn a_click_on_an_unsaved_protected_row_opens_its_step() {
    for (mut island, t) in [page_island(), sheet_island()] {
        let sent = click(&mut island, network_page::row_key("neigh"), t);
        assert!(sent.is_empty(), "the click sends nothing");
        assert_eq!(open_step(&island), Some(password("neigh", false)));
        // The keyboard is in the field, which is empty.
        assert_eq!(focus_of(&island), Some(StepFocus::Field(0)));
        assert_eq!(field_of(&island), Some(SecretFieldState::Empty));
        assert!(texts(&island).contains(&crate::copy::STEP_SECRET_PROMPT.to_owned()));
    }
}

#[test]
fn enter_on_a_row_opens_its_step_too() {
    let (mut island, t) = page_island();
    tab_to(&mut island, network_page::row_key("neigh"), t);
    assert!(feed(&mut island, key_event(ENTER), t).is_empty());
    assert_eq!(open_step(&island), Some(password("neigh", false)));
    let (mut island, t) = page_island();
    tab_to(&mut island, network_page::hidden_key(), t);
    assert!(feed(&mut island, key_event(ENTER), t).is_empty());
    assert_eq!(open_step(&island), Some(SheetStep::Hidden));
    assert_eq!(focus_of(&island), Some(StepFocus::Field(0)));
}

#[test]
fn a_click_on_a_connected_row_opens_its_card_and_sends_nothing() {
    for (mut island, t) in [page_island(), sheet_island()] {
        let sent = click(&mut island, network_page::row_key("home"), t);
        assert!(sent.is_empty());
        assert_eq!(open_step(&island), Some(card("home")));
        // The keyboard is on the button that acts; Enter presses it.
        assert_eq!(focus_of(&island), Some(StepFocus::Primary));
        assert!(texts(&island).contains(&crate::copy::STEP_DISCONNECT.to_owned()));
    }
}

#[test]
fn the_cards_primary_button_sends_leave_and_returns_to_the_list() {
    let (mut island, t) = sheet_island();
    click(&mut island, network_page::row_key("home"), t);
    let sent = click(&mut island, steps::primary_key(), t);
    assert_eq!(
        sent,
        [IslandAction::Connectivity(Action::Leave(sample::id(
            "home"
        )))]
    );
    assert_eq!(open_step(&island), None);
    assert!(island.sheets.is_open(), "the sheet shows its list again");
    // The keyboard does the same: Enter on the card presses its primary.
    let (mut island, t) = page_island();
    click(&mut island, network_page::row_key("home"), t);
    assert_eq!(
        feed(&mut island, key_event(ENTER), t),
        [IslandAction::Connectivity(Action::Leave(sample::id(
            "home"
        )))]
    );
    assert_eq!(open_step(&island), None);
    assert!(island.state.is_open());
}

#[test]
fn a_saved_rows_card_sends_join_and_its_secondary_forget() {
    let (mut island, t) = page_island();
    click(&mut island, network_page::row_key("cafe"), t);
    assert_eq!(open_step(&island), Some(card("cafe")));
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
    assert_eq!(open_step(&island), None);
}

#[test]
fn a_vpn_card_sends_set_vpn() {
    let (mut island, t) = page_island();
    click(&mut island, network_page::row_key("vpn"), t);
    assert_eq!(open_step(&island), Some(card("vpn")));
    assert_eq!(
        feed(&mut island, key_event(ENTER), t),
        [IslandAction::Connectivity(Action::SetVpn(
            sample::id("vpn"),
            true
        ))]
    );
}

#[test]
fn a_row_with_nothing_to_offer_opens_nothing() {
    let (mut island, t) = page_island();
    assert_eq!(
        island.page_action(PageId::NETWORK, network_page::row_key("work"), t),
        None
    );
    assert_eq!(open_step(&island), None);
}

#[test]
fn typing_goes_to_the_secret_field_only() {
    for (mut island, t) in [page_island(), sheet_island()] {
        click(&mut island, network_page::row_key("neigh"), t);
        let focused_before = island
            .shown_page_input()
            .map(|(tree, _)| tree.highlight().focused);
        type_text(&mut island, "hunter2", t);
        assert!(matches!(
            field_of(&island),
            Some(SecretFieldState::HasContent { .. })
        ));
        // No other node saw a key: nothing is focused or activated, the
        // plain value is empty and no text of the page holds a typed
        // character run.
        let focused = island
            .shown_page_input()
            .map(|(tree, _)| tree.highlight().focused);
        assert_eq!(focused, focused_before);
        assert_eq!(island.step.as_ref().map(StepState::typed), Some(""));
        assert!(texts(&island).iter().all(|text| !text.contains("hunter")));
        assert_eq!(open_step(&island), Some(password("neigh", false)));
        // A space is a character of the password, not a button press.
        assert!(feed(&mut island, typed(' '), t).is_empty());
        assert_eq!(open_step(&island), Some(password("neigh", false)));
        // Backspace edits the secret and nothing else.
        for _ in 0..8 {
            assert!(feed(&mut island, key_event(BACKSPACE), t).is_empty());
        }
        assert_eq!(field_of(&island), Some(SecretFieldState::Empty));
        assert_eq!(open_step(&island), Some(password("neigh", false)));
    }
}

fn paste_chord() -> InputEvent {
    InputEvent::Key {
        keysym: u32::from('v'),
        code: 0,
        utf8: Some("\u{16}".to_owned()),
        modifiers: celestina_wayland::Modifiers {
            ctrl: true,
            ..Default::default()
        },
        pressed: true,
        serial: 0,
    }
}

#[test]
fn a_paste_is_typed_into_the_password_and_the_input_methods_text_never_is() {
    let (mut island, t) = page_island();
    click(&mut island, network_page::row_key("neigh"), t);
    for ev in [
        InputEvent::CommitText("committed".to_owned()),
        InputEvent::Preedit {
            text: "pre".to_owned(),
            cursor: 0,
        },
    ] {
        assert!(feed(&mut island, ev, t).is_empty());
    }
    assert_eq!(field_of(&island), Some(SecretFieldState::Empty));
    assert!(feed(&mut island, paste_chord(), t).is_empty());
    assert!(feed(&mut island, InputEvent::Paste("pasted".to_owned()), t).is_empty());
    assert_eq!(
        field_of(&island),
        Some(SecretFieldState::HasContent { dots: 6 })
    );
}

#[test]
fn enter_submits_and_empties_the_field() {
    for (mut island, t) in [page_island(), sheet_island()] {
        click(&mut island, network_page::row_key("neigh"), t);
        // Nothing typed: Enter sends nothing and the step stays.
        assert!(feed(&mut island, key_event(ENTER), t).is_empty());
        assert_eq!(open_step(&island), Some(password("neigh", false)));
        type_text(&mut island, "hunter2", t);
        let mut sent = feed(&mut island, key_event(ENTER), t);
        assert_eq!(sent.len(), 1);
        let Some(IslandAction::SecretJoin(join)) = sent.pop() else {
            panic!("Enter did not send the join");
        };
        // The field is empty at once and the list is back.
        assert_eq!(open_step(&island), None);
        assert_eq!(field_of(&island), None);
        // The join is the one of that row with a secret: the state takes
        // it as `JoinSecret` and marks the row.
        let mut state = state_of(section());
        let forwarded = connectivity::forward_secret(&mut state, None, join.into_join());
        assert!(matches!(forwarded, Forwarded::Undelivered(_)));
        assert_eq!(
            state.net_status(&sample::id("neigh")),
            RowStatus::Failed(Failure::Unreachable)
        );
    }
}

#[test]
fn the_submit_moves_the_typed_secret_out_and_leaves_an_empty_one() {
    let mut open = StepState::new(
        PageId::NETWORK,
        password("neigh", false),
        StepFocus::Field(0),
    );
    for c in "hunter2".chars() {
        open.key(typed(c), &ConnectivityState::default());
    }
    assert!(matches!(
        open.field_state(),
        SecretFieldState::HasContent { .. }
    ));
    let Some((JoinTarget::Row(row), Some(secret))) = open.take_join() else {
        panic!("no join of a row with a secret");
    };
    assert_eq!(row, sample::id("neigh"));
    assert_eq!(content(&secret), "hunter2\n");
    // What stays is empty, and a second submit has nothing to send.
    assert_eq!(open.field_state(), SecretFieldState::Empty);
    assert!(open.take_join().is_none());
}

#[test]
fn the_hidden_step_submits_with_and_without_a_password() {
    // An open hidden network: a name and no secret.
    let mut open = StepState::new(PageId::NETWORK, SheetStep::Hidden, StepFocus::Field(0));
    let state = state_of(section());
    assert!(open.take_join().is_none(), "no name yet");
    for c in "Attic".chars() {
        open.key(typed(c), &state);
    }
    assert_eq!(open.typed(), "Attic");
    assert_eq!(open.field_state(), SecretFieldState::Empty);
    let Some((JoinTarget::Hidden(_), None)) = open.take_join() else {
        panic!("no join of a hidden network without a secret");
    };
    // A protected one: the secret goes in the second field.
    let mut open = StepState::new(PageId::NETWORK, SheetStep::Hidden, StepFocus::Field(0));
    for c in "Attic".chars() {
        open.key(typed(c), &state);
    }
    open.key(key_event(TAB), &state);
    assert_eq!(open.focus(), StepFocus::Field(1));
    for c in "s3cret".chars() {
        open.key(typed(c), &state);
    }
    assert_eq!(open.typed(), "Attic", "the name took none of the secret");
    let Some((JoinTarget::Hidden(_), Some(secret))) = open.take_join() else {
        panic!("no join of a hidden network with a secret");
    };
    assert_eq!(content(&secret), "s3cret\n");
    assert_eq!(open.field_state(), SecretFieldState::Empty);
}

#[test]
fn the_hidden_step_on_the_island_sends_one_join_and_returns_to_the_list() {
    let (mut island, t) = sheet_island();
    click(&mut island, network_page::hidden_key(), t);
    assert_eq!(open_step(&island), Some(SheetStep::Hidden));
    // Enter with no name sends nothing.
    assert!(feed(&mut island, key_event(ENTER), t).is_empty());
    type_text(&mut island, "Attic", t);
    assert!(texts(&island).contains(&"Attic".to_owned()), "a name shows");
    // Backspace edits the name.
    feed(&mut island, key_event(BACKSPACE), t);
    assert_eq!(island.step.as_ref().map(StepState::typed), Some("Atti"));
    let mut sent = feed(&mut island, key_event(ENTER), t);
    let Some(IslandAction::SecretJoin(join)) = sent.pop() else {
        panic!("Enter did not send the join");
    };
    assert!(sent.is_empty());
    assert_eq!(open_step(&island), None);
    let mut state = state_of(section());
    let forwarded = connectivity::forward_secret(&mut state, None, join.into_join());
    assert!(matches!(forwarded, Forwarded::Undelivered(_)));
}

#[test]
fn tab_walks_the_field_the_primary_and_the_secondary() {
    let (mut island, t) = page_island();
    click(&mut island, network_page::row_key("neigh"), t);
    // Something typed, so the button that sends takes the focus too: a dim
    // one is left out of the walk (see `buttons.rs`).
    type_text(&mut island, "hunter2", t);
    let mut walked = Vec::new();
    for _ in 0..3 {
        assert!(feed(&mut island, key_event(TAB), t).is_empty());
        walked.extend(focus_of(&island));
    }
    assert_eq!(
        walked,
        [
            StepFocus::Primary,
            StepFocus::Secondary,
            StepFocus::Field(0)
        ]
    );
    assert!(feed(&mut island, shift_tab(), t).is_empty());
    assert_eq!(focus_of(&island), Some(StepFocus::Secondary));
    // The toolkit's ring follows the buttons.
    step(&mut island, t);
    assert_eq!(focused_key(&island), Some(steps::secondary_key()));
    // Enter on Cancel goes back; a key typed on a button edits nothing.
    let before = field_of(&island);
    assert!(feed(&mut island, typed('x'), t).is_empty());
    assert_eq!(field_of(&island), before);
    assert!(feed(&mut island, key_event(ENTER), t).is_empty());
    assert_eq!(open_step(&island), None);
    assert!(island.state.is_open());
}

#[test]
fn a_click_on_a_field_gives_it_the_keyboard() {
    let (mut island, t) = sheet_island();
    click(&mut island, network_page::hidden_key(), t);
    assert!(click(&mut island, steps::field_key(1), t).is_empty());
    assert_eq!(focus_of(&island), Some(StepFocus::Field(1)));
    type_text(&mut island, "pw", t);
    assert!(matches!(
        field_of(&island),
        Some(SecretFieldState::HasContent { .. })
    ));
    assert_eq!(island.step.as_ref().map(StepState::typed), Some(""));
}

#[test]
fn escape_goes_back_one_level_then_closes() {
    let (mut island, t) = sheet_island();
    click(&mut island, network_page::row_key("neigh"), t);
    type_text(&mut island, "hunter2", t);
    assert!(feed(&mut island, key_event(ESCAPE), t).is_empty());
    assert_eq!(open_step(&island), None);
    assert!(island.sheets.is_open(), "the first Escape shows the list");
    assert!(feed(&mut island, key_event(ESCAPE), t).is_empty());
    assert!(!island.sheets.is_open(), "the second closes the sheet");

    let (mut island, t) = page_island();
    click(&mut island, network_page::row_key("home"), t);
    assert!(feed(&mut island, key_event(ESCAPE), t).is_empty());
    assert_eq!(open_step(&island), None);
    assert!(island.state.is_open());
    // The keyboard is back on the row that opened the card.
    step(&mut island, t);
    assert_eq!(focused_key(&island), Some(network_page::row_key("home")));
    assert!(feed(&mut island, key_event(ESCAPE), t).is_empty());
    assert!(!island.state.is_open());
}

/// An Island with the password step open and a secret typed.
fn typing(island: (Island, Instant)) -> (Island, Instant) {
    let (mut island, t) = island;
    click(&mut island, network_page::row_key("neigh"), t);
    type_text(&mut island, "hunter2", t);
    assert!(matches!(
        field_of(&island),
        Some(SecretFieldState::HasContent { .. })
    ));
    (island, t)
}

#[test]
fn leaving_the_step_clears_the_secret() {
    // The back control of the subtitle.
    let (mut island, t) = typing(sheet_island());
    assert!(click(&mut island, steps::back_key(), t).is_empty());
    assert!(island.step.is_none());
    assert!(island.sheets.is_open());
    // The same row again starts empty.
    click(&mut island, network_page::row_key("neigh"), t);
    assert_eq!(field_of(&island), Some(SecretFieldState::Empty));

    // The Cancel button.
    let (mut island, t) = typing(sheet_island());
    assert!(click(&mut island, steps::secondary_key(), t).is_empty());
    assert!(island.step.is_none());

    // The sheet closes.
    let (mut island, t) = typing(sheet_island());
    island.close_sheet(t);
    assert!(island.step.is_none());

    // The keyboard leaves.
    let (mut island, t) = typing(sheet_island());
    feed(&mut island, InputEvent::FocusLost, t);
    assert!(island.step.is_none());
    let (mut island, t) = typing(page_island());
    feed(&mut island, InputEvent::FocusLost, t);
    assert!(island.step.is_none());

    // Another sheet takes its place.
    let (mut island, t) = typing(sheet_island());
    island.sheet_request(
        bell(),
        SheetKind::Page(PageId::BLUETOOTH),
        t,
        &mut fake_measure,
    );
    assert!(island.step.is_none());

    // The Island's page closes, or shows another page.
    let (mut island, t) = typing(page_island());
    island.close(t);
    assert!(island.step.is_none());
    let (mut island, t) = typing(page_island());
    island.open(PageId::BLUETOOTH, t);
    assert!(island.step.is_none());

    // The page's state is forgotten.
    let (mut island, _) = typing(page_island());
    island.forget_page_state();
    assert!(island.step.is_none());

    // The output goes: the Island is dropped and the buffer wipes itself
    // (`celestina-ui`'s `Secret`); nothing is left to look at.
    let (island, _) = typing(page_island());
    std::mem::drop(island);
}

#[test]
fn a_step_never_outlives_the_page_it_belongs_to() {
    // A step left behind by a path that forgot it is not drawn on another
    // page and takes none of its keys.
    let (mut island, t) = typing(page_island());
    island.state.switch(PageId::BLUETOOTH, t, true);
    assert!(island.page_cx_at_rest(|cx| cx.step.is_none()));
    feed(&mut island, typed('x'), t);
    assert!(island.step.is_none());
}

#[test]
fn a_step_whose_row_vanished_goes_back_to_the_list() {
    let (mut island, t) = typing(sheet_island());
    // The scan no longer lists the network.
    island.set_connectivity(&state_of(sample::network()));
    assert!(island.step.is_none());
    assert!(island.sheets.is_open());
    let (mut island, _) = page_island();
    click(&mut island, network_page::row_key("cafe"), t);
    island.set_connectivity(&ConnectivityState::default());
    assert!(island.step.is_none());
}

#[test]
fn a_wrong_secret_reopens_the_step_with_its_reason() {
    for (mut island, t) in [page_island(), sheet_island()] {
        click(&mut island, network_page::row_key("neigh"), t);
        type_text(&mut island, "hunter2", t);
        assert_eq!(feed(&mut island, key_event(ENTER), t).len(), 1);
        assert_eq!(open_step(&island), None);
        // The request is under way: nothing reopens.
        let mut state = state_of(section());
        let asked = Action::JoinSecret(sample::id("neigh"));
        assert!(state.begin(&asked).is_ok());
        island.set_connectivity(&state);
        assert_eq!(open_step(&island), None);
        // NetworkManager refused the password.
        state.apply(&ConnectivityEvent::Resolved(Resolution::Failed(
            Expected::NetActive {
                id: sample::id("neigh"),
                active: true,
            },
            Failure::WrongSecret,
        )));
        island.set_connectivity(&state);
        assert_eq!(open_step(&island), Some(password("neigh", true)));
        assert_eq!(field_of(&island), Some(SecretFieldState::Empty));
        assert_eq!(focus_of(&island), Some(StepFocus::Field(0)));
        step(&mut island, t);
        assert!(texts(&island).contains(&crate::copy::STEP_WRONG_SECRET.to_owned()));
        // It reopens once: going back stays back.
        feed(&mut island, key_event(ESCAPE), t);
        island.set_connectivity(&state_of(section()));
        island.set_connectivity(&state);
        assert_eq!(open_step(&island), None);
    }
}

#[test]
fn a_wrong_secret_reopens_nothing_once_the_page_is_gone() {
    let (mut island, t) = sheet_island();
    click(&mut island, network_page::row_key("neigh"), t);
    type_text(&mut island, "hunter2", t);
    assert_eq!(feed(&mut island, key_event(ENTER), t).len(), 1);
    island.close_sheet(t);
    let mut state = state_of(section());
    state.apply(&ConnectivityEvent::Resolved(Resolution::Failed(
        Expected::NetActive {
            id: sample::id("neigh"),
            active: true,
        },
        Failure::WrongSecret,
    )));
    island.set_connectivity(&state);
    assert_eq!(open_step(&island), None);
}

#[test]
fn another_failure_of_the_submitted_row_reopens_nothing() {
    let (mut island, t) = page_island();
    click(&mut island, network_page::row_key("neigh"), t);
    type_text(&mut island, "hunter2", t);
    assert_eq!(feed(&mut island, key_event(ENTER), t).len(), 1);
    let mut state = state_of(section());
    state.apply(&ConnectivityEvent::Resolved(Resolution::Failed(
        Expected::NetActive {
            id: sample::id("neigh"),
            active: true,
        },
        Failure::Unreachable,
    )));
    island.set_connectivity(&state);
    assert_eq!(open_step(&island), None);
}

#[test]
fn the_subtitle_shows_the_back_control_and_the_steps_title() {
    let (mut island, t) = sheet_island();
    let subtitle_text = |island: &Island| {
        let natural = island.page_content_size(PageId::NETWORK, t, &mut fake_measure);
        let (body, _) = island
            .at_rest(|controls| island.page_sheet_view(bell(), PageId::NETWORK, natural, controls));
        // The title is nested beside the back control.
        body.children[0]
            .children
            .iter()
            .flat_map(|node| std::iter::once(node).chain(&node.children))
            .find(|node| node.key == subtitle::text_key())
            .and_then(|node| match &node.kind {
                ViewKind::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
    };
    // The list: the piece's face.
    assert!(island.sheets.body_node_rect(steps::back_key()).is_none());
    click(&mut island, network_page::row_key("neigh"), t);
    // The step: the back control and the network's name, as the preview
    // draws it.
    assert!(island.sheets.body_node_rect(steps::back_key()).is_some());
    let natural = island.page_content_size(PageId::NETWORK, t, &mut fake_measure);
    let (body, _) = island
        .at_rest(|controls| island.page_sheet_view(bell(), PageId::NETWORK, natural, controls));
    // The back control is a bubble; the title is bare text beside it.
    let head = &body.children[0].children;
    assert_eq!(head[0].key, steps::back_key());
    assert_eq!(head[1].children[0].key, subtitle::text_key());
    assert_eq!(subtitle_text(&island).as_deref(), Some("Neighbours"));
    // The subtitle row keeps its height, so the body does not jump.
    assert_eq!(
        island
            .sheets
            .body_node_rect(subtitle::row_key())
            .map(|r| r.h),
        Some(subtitle::SUBTITLE_H)
    );
    feed(&mut island, key_event(ESCAPE), t);
    click(&mut island, network_page::hidden_key(), t);
    assert_eq!(
        subtitle_text(&island).as_deref(),
        Some(crate::copy::STEP_HIDDEN_TITLE)
    );
    feed(&mut island, key_event(ESCAPE), t);
    assert_eq!(
        subtitle_text(&island).as_deref(),
        Some(view::page_title(PageId::NETWORK))
    );
}

#[test]
fn the_islands_title_row_shows_the_back_control_and_the_steps_title() {
    let (mut island, t) = page_island();
    assert!(island.page.node_by_key(steps::back_key()).is_none());
    assert_eq!(island.step_title(PageId::NETWORK), None);
    click(&mut island, network_page::row_key("home"), t);
    assert!(island.page.node_by_key(steps::back_key()).is_some());
    assert_eq!(
        island.step_title(PageId::NETWORK).as_deref(),
        Some("HomeNet")
    );
    assert!(click(&mut island, steps::back_key(), t).is_empty());
    assert_eq!(open_step(&island), None);
    assert_eq!(island.step_title(PageId::NETWORK), None);
}

fn portal(connectivity: Connectivity, uri: &str) -> ConnectivityState {
    state_of(
        section()
            .with_connectivity(connectivity)
            .with_portal_uri(uri),
    )
}

#[test]
fn the_portal_control_asks_to_open_the_page_only_while_the_notice_is_drawn() {
    let (mut island, t) = sheet_island();
    island.set_connectivity(&portal(Connectivity::Portal, "http://portal.test/"));
    step(&mut island, t);
    assert_eq!(
        click(&mut island, network_page::portal_key(), t),
        [IslandAction::OpenPortal]
    );
    assert!(island.sheets.is_open());
    // No notice, no request, whatever key arrives.
    for state in [
        portal(Connectivity::Portal, ""),
        portal(Connectivity::Full, "http://portal.test/"),
        state_of(section()),
    ] {
        island.set_connectivity(&state);
        assert_eq!(
            island.page_action(PageId::NETWORK, network_page::portal_key(), t),
            None
        );
    }
    // Nor from another page.
    island.set_connectivity(&portal(Connectivity::Portal, "http://portal.test/"));
    assert_eq!(
        island.page_action(PageId::BLUETOOTH, network_page::portal_key(), t),
        None
    );
}

#[test]
fn opening_the_network_page_asks_for_one_scan() {
    let scan = IslandAction::Connectivity(Action::Scan(Section::Network));
    // As a sheet.
    let (mut island, t) = sheet_island();
    assert_eq!(island.take_opening(), Some(scan));
    assert_eq!(island.take_opening(), None, "once per opening");
    // A step and its way back are the same opening.
    click(&mut island, network_page::row_key("home"), t);
    feed(&mut island, key_event(ESCAPE), t);
    assert_eq!(island.take_opening(), None);
    // Closed and opened again: another scan.
    island.close_sheet(t);
    assert_eq!(island.take_opening(), None);
    let later = t + ms(600);
    step(&mut island, later);
    island.sheet_request(
        bell(),
        SheetKind::Page(PageId::NETWORK),
        later,
        &mut fake_measure,
    );
    assert_eq!(
        island.take_opening(),
        Some(IslandAction::Connectivity(Action::Scan(Section::Network)))
    );
    // On the Island.
    let (mut island, t) = page_island();
    assert!(island.take_opening().is_some());
    // Another scanned page asks for its own scan.
    island.open(PageId::BLUETOOTH, t);
    assert_eq!(
        island.take_opening(),
        Some(IslandAction::Connectivity(Action::Scan(Section::Bluetooth)))
    );
    island.open(PageId::NETWORK, t);
    assert!(island.take_opening().is_some());
}

#[test]
fn opening_the_network_page_asks_for_no_scan_the_domain_would_refuse() {
    let t0 = Instant::now();
    for state in [
        state_of(NetSection::new(false, false, section().rows().to_vec())),
        ConnectivityState::default(),
    ] {
        let mut island = Island::new("DP-1", (760.0, 560.0));
        island.set_reduced_motion(true);
        island.set_connectivity(&state);
        island.open(PageId::NETWORK, t0);
        assert_eq!(island.take_opening(), None);
    }
}

#[test]
fn a_carried_join_prints_and_compares_nothing() {
    let (mut island, t) = typing(page_island());
    let sent = feed(&mut island, key_event(ENTER), t);
    let printed = format!("{sent:?}");
    assert_eq!(printed, "[SecretJoin(..)]");
    assert!(!printed.contains("hunter"));
    assert!(!printed.contains("neigh"));
    // Equal to nothing, itself included: no test can pass by comparing two.
    let (one, other) = (&sent, &sent);
    assert!(one != other);
    // The step's own print names its step and nothing typed.
    let (island, _) = typing(page_island());
    let printed = format!("{:?}", island.step);
    assert!(!printed.contains("hunter"), "{printed}");
    assert!(printed.contains("HasContent"), "{printed}");
}

#[test]
fn a_click_on_a_pending_row_opens_no_step() {
    for (mut island, t) in [page_island(), sheet_island()] {
        let mut state = state_of(section());
        for action in [
            celestina_shell::connectivity::Action::Join(sample::id("cafe")),
            celestina_shell::connectivity::Action::JoinSecret(sample::id("neigh")),
        ] {
            assert_eq!(state.begin(&action), Ok(()));
        }
        island.set_connectivity(&state);
        step(&mut island, t);
        for row in ["cafe", "neigh"] {
            let sent = click(&mut island, network_page::row_key(row), t);
            assert!(sent.is_empty());
            assert_eq!(open_step(&island), None, "{row}");
        }
    }
}

#[test]
fn commit_text_fills_the_hidden_name_only_and_a_paste_either_field() {
    let state = state_of(section());
    let mut open = StepState::new(PageId::NETWORK, SheetStep::Hidden, StepFocus::Field(0));
    open.key(InputEvent::CommitText("Att".to_owned()), &state);
    open.key(paste_chord(), &state);
    open.key(InputEvent::Paste("ic".to_owned()), &state);
    assert_eq!(open.typed(), "Attic");
    // Whole or nothing: a control character or too long a text enters none.
    open.key(paste_chord(), &state);
    open.key(InputEvent::Paste("a\nb".to_owned()), &state);
    open.key(InputEvent::CommitText("x".repeat(1000)), &state);
    // Preedit stays out.
    open.key(
        InputEvent::Preedit {
            text: "pre".to_owned(),
            cursor: 0,
        },
        &state,
    );
    assert_eq!(open.typed(), "Attic");
    // The secret field takes a paste and no input-method text.
    open.key(key_event(TAB), &state);
    assert_eq!(open.focus(), StepFocus::Field(1));
    open.key(InputEvent::CommitText("committed".to_owned()), &state);
    assert_eq!(open.field_state(), SecretFieldState::Empty);
    open.key(paste_chord(), &state);
    open.key(InputEvent::Paste("pasted".to_owned()), &state);
    assert_eq!(open.field_state(), SecretFieldState::HasContent { dots: 6 });
    assert_eq!(open.typed(), "Attic");
}

// ---- the fields (SC5) ----------------------------------------------------------------------

/// The canary typed by the tests that look for a leak of the secret.
const CANARY: &str = "hunter2-leak-canary";

fn plate_key(n: u8) -> Key {
    crate::polkit::view::field_probe::part(steps::field_key(n), "plate")
}

fn line_key(n: u8) -> Key {
    crate::polkit::view::field_probe::part(steps::field_key(n), "edge")
}

/// The rect of the node `key` of whatever shows the page: the Island's page
/// or the open sheet's body.
fn shown_node(island: &Island, key: Key) -> Option<Rect> {
    if island.state.is_open() {
        island.page.node_by_key(key).map(|id| island.page.rect(id))
    } else {
        island.sheets.body_node_rect(key)
    }
}

/// How strong the focus edge of field `n` is once it has landed, 0 to 1.
fn line_share(island: &Island, n: u8) -> f32 {
    let view = built_view(island, Instant::now() + Duration::from_secs(60));
    crate::polkit::view::field_probe::find(&view, line_key(n))
        .expect("the edge")
        .opacity
}

/// The page view as the Island builds it now (its controls lit as drawn).
fn built_view(island: &Island, t: Instant) -> View {
    let page = island.page_shown().unwrap_or(PageId::NETWORK);
    island.with_page_cx(t, |cx| page_view(page).view(cx))
}

#[test]
fn the_password_field_is_a_34_px_box_with_dots_and_a_focus_line() {
    use celestina_tokens::generated::control;
    for (mut island, t) in [page_island(), sheet_island()] {
        click(&mut island, network_page::row_key("neigh"), t);
        assert_eq!(focus_of(&island), Some(StepFocus::Field(0)));
        type_text(&mut island, "abc", t);
        let t = t + ms(5_000);
        step(&mut island, t);
        step(&mut island, t + ms(1_000));
        let plate = shown_node(&island, plate_key(0)).expect("the box");
        assert_eq!(plate.h, control::FIELD_HEIGHT);
        let line = shown_node(&island, line_key(0)).expect("the line");
        assert_eq!(line.h, plate.h);
        assert!(
            line.y + line.h <= plate.y + plate.h + 0.01,
            "within its box"
        );
        assert!(
            (line_share(&island, 0) - 1.0).abs() < 1e-3,
            "the field has the keyboard"
        );
        let view = island.page_cx_at_rest(|cx| page_view(PageId::NETWORK).view(cx));
        assert_eq!(
            crate::polkit::view::field_probe::dots(&view, steps::field_key(0)),
            3
        );
        // Tab to the button: the line goes, and the toolkit's ring is the
        // button's alone.
        feed(&mut island, key_event(TAB), t);
        assert_eq!(focus_of(&island), Some(StepFocus::Primary));
        // Frames at the pace of a display: a glide is sampled at each one.
        for k in 0..30 {
            step(&mut island, t + ms(2_000 + k * 50));
        }
        assert!(
            line_share(&island, 0) < 1e-3,
            "the line left with the keyboard"
        );
        // Back to the field by Tab: the line comes back.
        feed(&mut island, key_event(TAB), t);
        feed(&mut island, key_event(TAB), t);
        assert_eq!(focus_of(&island), Some(StepFocus::Field(0)));
        for k in 0..30 {
            step(&mut island, t + ms(4_000 + k * 50));
        }
        assert!((line_share(&island, 0) - 1.0).abs() < 1e-3);
        // The tree has no focused node while the field has the keyboard: no
        // second mark of the focus.
        let focused = island
            .shown_page_input()
            .and_then(|(tree, _)| tree.highlight().focused);
        assert_eq!(focused, None);
    }
}

#[test]
fn an_error_keeps_the_line_in_danger_and_shows_its_message_below() {
    use crate::polkit::view::field_probe;
    let (mut island, t) = page_island();
    click(&mut island, network_page::row_key("neigh"), t);
    // Reopened after a refused password.
    island.step = Some(StepState::new(
        PageId::NETWORK,
        password("neigh", true),
        StepFocus::Field(0),
    ));
    island.stale = true;
    let t = t + ms(5_000);
    step(&mut island, t);
    let view = built_view(&island, t);
    let key = steps::field_key(0);
    assert_eq!(field_probe::line_role(&view, key), Some(Role::Danger));
    assert_eq!(
        field_probe::error(&view, key).as_deref(),
        Some(crate::copy::STEP_WRONG_SECRET)
    );
    let shown = texts(&island);
    assert_eq!(
        shown
            .iter()
            .filter(|t| *t == crate::copy::STEP_WRONG_SECRET)
            .count(),
        1,
        "one message"
    );
    // Under the box, and lit in full with the focus or without it.
    let plate = page_rect(&island, plate_key(0));
    let error = page_rect(&island, field_probe::part(key, "error"));
    assert!(error.y >= plate.y + plate.h);
    assert!((line_share(&island, 0) - 1.0).abs() < 1e-3);
    feed(&mut island, key_event(TAB), t);
    step(&mut island, t + ms(1_000));
    let view = built_view(&island, t + ms(1_000));
    assert_eq!(field_probe::line_role(&view, key), Some(Role::Danger));
    assert!((line_share(&island, 0) - 1.0).abs() < 1e-3);
}

#[test]
fn focus_loss_wipes_the_secret_and_the_dots_vanish() {
    use crate::polkit::view::field_probe;
    for island in [page_island(), sheet_island()] {
        let (mut island, t) = typing(island);
        let before = island.page_cx_at_rest(|cx| page_view(PageId::NETWORK).view(cx));
        assert!(field_probe::dots(&before, steps::field_key(0)) > 0);
        feed(&mut island, InputEvent::FocusLost, t);
        assert!(island.step.is_none(), "the step and its secret are gone");
        step(&mut island, t + ms(5_000));
        let after = island.page_cx_at_rest(|cx| page_view(PageId::NETWORK).view(cx));
        assert_eq!(field_probe::dots(&after, steps::field_key(0)), 0);
        assert!(shown_node(&island, steps::field_key(0)).is_none());
    }
}

/// A key pressed with Ctrl, its text as the keyboard sends it.
fn ctrl(c: char) -> InputEvent {
    InputEvent::Key {
        keysym: u32::from(c),
        code: 0,
        utf8: Some(char::from(c as u8 & 0x1f).to_string()),
        modifiers: celestina_wayland::Modifiers {
            ctrl: true,
            ..celestina_wayland::Modifiers::default()
        },
        pressed: true,
        serial: 0,
    }
}

#[test]
fn ctrl_v_asks_for_the_clipboard_in_either_field() {
    let state = state_of(section());
    let mut open = StepState::new(PageId::NETWORK, SheetStep::Hidden, StepFocus::Field(0));
    for focus in [0, 1] {
        assert!(
            matches!(
                open.key(ctrl('v'), &state),
                crate::island::step_state::StepKey::Paste
            ),
            "field {focus}"
        );
        open.key(key_event(TAB), &state);
    }
}

#[test]
fn ctrl_c_ctrl_x_ctrl_a_and_input_method_text_do_nothing_and_wipe_the_text() {
    let state = state_of(section());
    for (step, n) in [(password("neigh", false), 0), (SheetStep::Hidden, 1)] {
        let mut open = StepState::new(PageId::NETWORK, step, StepFocus::Field(n));
        for c in "abc".chars() {
            open.key(typed(c), &state);
        }
        let dots = open.field_state();
        for ev in [
            InputEvent::CommitText("committed".to_owned()),
            InputEvent::Preedit {
                text: "pre".to_owned(),
                cursor: 0,
            },
            ctrl('c'),
            ctrl('x'),
            ctrl('a'),
        ] {
            assert!(matches!(
                open.key(ev, &state),
                crate::island::step_state::StepKey::Nothing
            ));
        }
        // Nothing was added, nothing taken, and the plain value took none of
        // it either.
        assert_eq!(open.field_state(), dots);
        assert_eq!(open.typed(), "");
        if n == 0 {
            let Some((_, Some(secret))) = open.take_join() else {
                panic!("the password step sends its secret");
            };
            assert_eq!(content(&secret), "abc\n", "the secret is what was typed");
        }
    }
}

#[test]
fn enter_on_an_empty_secret_submits_nothing() {
    for (mut island, t) in [page_island(), sheet_island()] {
        click(&mut island, network_page::row_key("neigh"), t);
        assert_eq!(field_of(&island), Some(SecretFieldState::Empty));
        assert!(feed(&mut island, key_event(ENTER), t).is_empty());
        assert!(
            feed(&mut island, key_event(0xff8d), t).is_empty(),
            "keypad Enter"
        );
        assert_eq!(open_step(&island), Some(password("neigh", false)));
        assert_eq!(focus_of(&island), Some(StepFocus::Field(0)));
    }
    let mut open = StepState::new(
        PageId::NETWORK,
        password("neigh", false),
        StepFocus::Field(0),
    );
    assert!(matches!(
        open.key(key_event(ENTER), &state_of(section())),
        crate::island::step_state::StepKey::Nothing
    ));
    assert!(open.take_join().is_none());
}

#[test]
fn no_secret_is_printed_by_the_views_debug_output() {
    let logging = crate::providers::polkit::testing::capture_logs();
    for island in [page_island(), sheet_island()] {
        let (mut island, t) = island;
        click(&mut island, network_page::row_key("neigh"), t);
        type_text(&mut island, CANARY, t);
        step(&mut island, t + ms(5_000));
        assert!(matches!(
            field_of(&island),
            Some(SecretFieldState::HasContent { .. })
        ));
        let state = island.connectivity.clone();
        let open = island.step.as_ref().expect("the step");
        let model = open.model(&state);
        let printed = [
            format!("{open:?}"),
            format!("{model:?}"),
            format!("{:?}", built_view(&island, t + ms(5_000))),
            format!(
                "{:?}",
                island.page_cx_at_rest(|cx| page_view(PageId::NETWORK).view(cx))
            ),
            texts(&island).join("\n"),
        ];
        for text in printed {
            assert!(!text.contains(CANARY), "{text}");
            assert!(!text.contains("hunter2"), "no part of it either");
        }
    }
    if logging {
        assert!(!crate::providers::polkit::testing::logged_line(&[CANARY]));
    }
}

#[test]
fn the_step_fields_keep_their_box_at_text_scale_1_and_1_3() {
    use celestina_tokens::generated::control;
    let state = state_of(section());
    for step in [password("neigh", true), SheetStep::Hidden] {
        for scale in [1.0, 1.3] {
            let theme = Theme::dark().scaled(scale);
            let model = steps::StepModel {
                step: &step,
                focus: StepFocus::Field(0),
                secret: SecretFieldState::HasContent { dots: 12 },
                name: "Attic",
                detail: steps::DetailParts::default(),
                device: steps::DeviceParts::default(),
            };
            let view = steps::view(&theme, &state, &model).expect("view");
            let root = view.key;
            let mut tree = Tree::new(true, &theme);
            tree.apply(view, Instant::now());
            tree.layout_measured((360.0, 1.0e5), |s, style, max| {
                let line = style.size * 1.3;
                let width = 0.6 * style.size * s.chars().count() as f32;
                match max {
                    Some(max) if width > max => (max, line * (width / max).ceil()),
                    _ => (width, line),
                }
            });
            let rect = |key| tree.node_by_key(key).map(|id| tree.rect(id));
            let sheet = rect(root).expect("the step");
            let fields: &[u8] = if step == SheetStep::Hidden {
                &[0, 1]
            } else {
                &[0]
            };
            for &n in fields {
                let plate = rect(plate_key(n)).expect("the box");
                let text = rect(crate::polkit::view::field_probe::part(
                    steps::field_key(n),
                    "text",
                ))
                .expect("the text");
                assert_eq!(plate.h, control::FIELD_HEIGHT, "{step:?} at {scale}");
                assert!(
                    plate.y >= sheet.y && plate.y + plate.h <= sheet.y + sheet.h,
                    "the box is inside the step at {scale}"
                );
                assert!(
                    text.y >= plate.y && text.y + text.h <= plate.y + plate.h,
                    "the text fits the box at {scale}: {text:?} in {plate:?}"
                );
            }
            if let Some(error) = rect(crate::polkit::view::field_probe::part(
                steps::field_key(0),
                "error",
            )) {
                assert!(
                    error.y + error.h <= sheet.y + sheet.h,
                    "the error is inside"
                );
            }
        }
    }
}

/// A saved passphrase network, `flat`, whose join NetworkManager refused for
/// its password.
fn refused_saved(agent_asks: bool) -> ConnectivityState {
    refused_among(section().rows().to_vec(), agent_asks)
}

/// [`refused_saved`] with `rows` around `flat`.
fn refused_among(mut rows: Vec<NetRow>, agent_asks: bool) -> ConnectivityState {
    rows.push(sample::net(
        "flat",
        NetKind::Wifi,
        "Flat",
        NetState::Disconnected,
        NetSecurity::Passphrase,
        true,
    ));
    let mut state = state_of(NetSection::new(true, false, rows));
    state.set_agent_asks(agent_asks);
    state.apply(&ConnectivityEvent::Resolved(Resolution::Failed(
        Expected::NetActive {
            id: sample::id("flat"),
            active: true,
        },
        Failure::WrongSecret,
    )));
    state
}

/// The saved row clicked and joined from its card, then refused; the Island
/// after that news.
fn join_flat(island: &mut Island, t: Instant, agent_asks: bool) {
    let mut before = refused_saved(agent_asks);
    assert!(before.begin(&Action::Forget(sample::id("flat"))).is_ok());
    before.apply(&ConnectivityEvent::Resolved(Resolution::Confirmed(
        Expected::NetForgotten(sample::id("flat")),
    )));
    island.set_connectivity(&before);
    click(island, network_page::row_key("flat"), t);
    assert_eq!(open_step(island), Some(card("flat")));
    assert_eq!(
        click(island, steps::primary_key(), t),
        [IslandAction::Connectivity(Action::Join(sample::id("flat")))]
    );
    island.set_connectivity(&refused_saved(agent_asks));
}

/// The instant the page has grown back to its list after a step.
fn grown(island: &mut Island, t: Instant) -> Instant {
    let t = t + ms(500);
    step(island, t);
    lay_fake(island, t);
    t
}

#[test]
fn a_registered_agent_turns_wrong_secret_into_a_plain_join() {
    for (mut island, t) in [page_island(), sheet_island()] {
        join_flat(&mut island, t, true);
        assert_eq!(open_step(&island), None, "no password step reopens");
        let t = grown(&mut island, t);
        // The row opens its card again, and the card joins the same profile.
        // The list holds only the rows that fit: keep `flat` among them.
        island.set_connectivity(&refused_among(Vec::new(), true));
        let t = grown(&mut island, t);
        click(&mut island, network_page::row_key("flat"), t);
        assert_eq!(open_step(&island), Some(card("flat")));
        assert_eq!(
            click(&mut island, steps::primary_key(), t),
            [IslandAction::Connectivity(Action::Join(sample::id("flat")))]
        );
    }
}

#[test]
fn without_the_agent_rejoin_stays() {
    for (mut island, t) in [page_island(), sheet_island()] {
        join_flat(&mut island, t, false);
        assert_eq!(open_step(&island), Some(password("flat", true)));
    }
}
