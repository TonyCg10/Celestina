//! The Bluetooth page (CEL-2-F, CEL-I-026, CEL-I-027): the adapter and
//! airplane buttons of its header with the line that says what failed, the
//! section "my devices" (what is paired, connected first, with its
//! battery when it reports one) and the section "nearby" (what is in range
//! and not paired, with the word "searching" at its edge while the adapter
//! looks, and one line under its label while the shell has no pairing
//! agent).
//!
//! A device row never runs its action, whatever it is: its click or Enter
//! opens its card ([`super::steps::opens`]), whose buttons connect,
//! disconnect, pair or forget, and a pairing question of BlueZ shows its
//! own step on the page. Only the switch asks the shell for something on
//! one click. The page itself starts no discovery: it only says when one is
//! running. Opening it asks the app for one scan (not when a pairing
//! question opened it), which the shell stops after its limit.

use celestina_app::{
    controls::{button, ButtonKind, ToggleGlyph},
    ViewCx,
};
use celestina_paint::{Role, Theme, Weight};
use celestina_shell::connectivity::{validate, Action, BtIcon, BtRow, BtSection, Failure};
use celestina_ui::{view, Key, View};

use super::{
    fixed_page, network as network_page, note_list,
    rows::{self, apply_status, Aside, Glyph, Item, Line, Switch, Trailing},
    steps::{self, StepModel},
    PageCx, PageView,
};
use crate::{
    connectivity::{
        state::{ConnectivityState, RowStatus},
        TransferState,
    },
    copy,
    island::{
        header::{self, RoundGlyph},
        state::PAGE_SIZE,
        view::{centred, text_style},
    },
    pieces::transfer::short,
};

/// The transfer row's tile and its glyph, logical px.
const TRANSFER_TILE: f32 = 36.0;
const TRANSFER_GLYPH: f32 = 18.0;
/// The room the transfer row adds to the page: its tile and padding.
const TRANSFER_ROOM: f32 = TRANSFER_TILE + 2.0 * 10.0 + 8.0;
/// The wrap width of the transfer row's name: the page less the tile, the
/// button and the gaps.
/// Between the transfer's name and its progress.
const TRANSFER_LINE_GAP: f32 = 2.0;
const TRANSFER_NAME_W: f32 = PAGE_SIZE.0 - 64.0 - TRANSFER_TILE - 90.0 - 24.0;
/// The most characters of a file's name the row shows; the capsule's and
/// the step's own name carry the whole.
const TRANSFER_NAME_CHARS: usize = 36;

/// The transfer row's "Cancelar".
#[must_use]
pub fn cancel_key() -> Key {
    Key::named("bt-transfer-cancel")
}

/// The Bluetooth page.
#[derive(Clone, Copy, Debug)]
pub struct Bluetooth;

/// The adapter's button.
#[must_use]
pub fn power_key() -> Key {
    Key::named("bt-power")
}

/// The row of the device at `address`.
#[must_use]
pub fn row_key(address: &str) -> Key {
    Key::named(&format!("bt:{address}"))
}

/// What the node keys of the "my devices" label derive from.
const PAIRED_LABEL: &str = "bt-paired";
/// What the node keys of the "nearby" label derive from.
const NEARBY_LABEL: &str = "bt-nearby";
/// The row under the "nearby" label that says the shell cannot pair.
const PAIRING_UNAVAILABLE: &str = "bt-pairing-unavailable";

/// A device's name: its alias, or the word for a device with none.
pub(super) fn alias_of(row: &BtRow) -> String {
    if row.alias().is_empty() {
        copy::BT_UNNAMED.to_owned()
    } else {
        row.alias().to_owned()
    }
}

fn icon(row: &BtRow) -> &'static str {
    match row.icon() {
        BtIcon::Audio => "music",
        BtIcon::Phone => "phone",
        BtIcon::Computer => "monitor",
        BtIcon::Keyboard | BtIcon::Pointer | BtIcon::Other => "bluetooth",
    }
}

/// The sentence under a device that is not paired after a request for it
/// failed: pairing is what such a row is asked for.
fn pairing_failure(failure: Failure) -> &'static str {
    match failure {
        Failure::Timeout => copy::BT_PAIR_NO_ANSWER,
        Failure::NotFound => copy::FAIL_NOT_FOUND,
        _ => copy::BT_PAIR_FAILED,
    }
}

/// The row of a device. It has no action: the card it opens asks.
fn device_line(state: &ConnectivityState, row: &BtRow) -> Line {
    let trailing = match (row.connected(), row.paired()) {
        (true, _) => Trailing::Text(copy::BT_CONNECTED.to_owned(), Role::Accent),
        (false, true) => Trailing::Text(copy::BT_PAIRED.to_owned(), Role::TextLo),
        (false, false) => Trailing::Nothing,
    };
    let mut line = Line {
        key: row_key(row.address().as_str()),
        tag: format!("bt:{}", row.address().as_str()),
        glyph: Glyph::Icon(icon(row)),
        tint: if row.connected() {
            Role::Accent
        } else {
            Role::TextHi
        },
        title: alias_of(row),
        title_role: Role::TextHi,
        detail: row
            .battery()
            .filter(|_| row.paired())
            .map(copy::battery_percent),
        trailing,
        action: None,
        note: None,
    };
    let status = state.device_status(row.address());
    apply_status(&mut line, status);
    if let (false, RowStatus::Failed(failure)) = (row.paired(), status) {
        line.note = Some((pairing_failure(failure).to_owned(), Role::Danger));
    }
    line
}

/// The adapter's switch.
fn power_switch(state: &ConnectivityState, section: &BtSection) -> Switch {
    let on = section.powered();
    let asked = Action::SetBluetoothPowered(!on);
    let allowed = validate(&asked, &state.inventory()).is_ok();
    Switch::new(on, asked, allowed, None, state.powered_status())
}

/// The airplane switch, while NetworkManager has one to flip.
fn airplane(state: &ConnectivityState) -> Option<Switch> {
    let section = state.network().ready().copied()?;
    Some(network_page::airplane_switch(state, section))
}

/// The items the page draws for `state` on a surface of `max_size`; `None`
/// while BlueZ or its adapter is absent.
fn shown(state: &ConnectivityState, theme: &Theme, max_size: (f32, f32)) -> Option<Vec<Item>> {
    let section = state.bluetooth().ready().copied()?;
    let mut body = Vec::new();
    if !section.powered() {
        body.push(Item::Row(Line::text(
            "bt-empty",
            copy::BT_OFF,
            Role::TextLo,
        )));
    } else if section.rows().is_empty() && !section.discovering() {
        body.push(Item::Row(Line::text(
            "bt-empty",
            copy::BT_EMPTY,
            Role::TextLo,
        )));
    } else {
        let (paired, nearby): (Vec<&BtRow>, Vec<&BtRow>) =
            section.rows().iter().partition(|row| row.paired());
        if !paired.is_empty() {
            body.push(rows::label(
                PAIRED_LABEL,
                copy::BT_SECTION_PAIRED,
                Aside::Nothing,
            ));
            body.extend(
                paired
                    .into_iter()
                    .map(|row| Item::Row(device_line(state, row))),
            );
        }
        if !nearby.is_empty() || section.discovering() {
            let aside = if section.discovering() {
                Aside::Text(copy::BT_NEARBY_SEARCHING.to_owned())
            } else {
                Aside::Nothing
            };
            body.push(rows::label(NEARBY_LABEL, copy::BT_SECTION_NEARBY, aside));
            // With no pairing agent the cards of these devices offer no
            // pairing ([`steps::DeviceParts`]): the section says why, once.
            if state.pairing_unavailable() {
                body.push(Item::Row(Line::text(
                    PAIRING_UNAVAILABLE,
                    copy::BT_PAIRING_UNAVAILABLE,
                    Role::TextLo,
                )));
            }
            body.extend(
                nearby
                    .into_iter()
                    .map(|row| Item::Row(device_line(state, row))),
            );
        }
    }
    let mut switches = vec![power_switch(state, section)];
    switches.extend(airplane(state));
    let top = rows::switch_note(&switches).into_iter().collect();
    Some(rows::fit(theme, max_size, top, body, Vec::new()))
}

/// The file that arrives: its name, how much came, and the way to stop it.
fn transfer_row(theme: &Theme, controls: &ViewCx<'_>, transfer: &TransferState) -> View {
    let mut tile = centred(view::row(Key::named("bt-transfer-tile")))
        .size(TRANSFER_TILE, TRANSFER_TILE)
        .radius(theme.radius_md)
        .fill(Role::AccentSoft);
    tile.style.justify_content = taffy::JustifyContent::CENTER;
    let tile = tile.child(
        view::icon(Key::named("bt-transfer-icon"), "bluetooth", TRANSFER_GLYPH)
            .tint(Role::AccentLink),
    );
    let text = view::col(Key::named("bt-transfer-text"))
        .gap(TRANSFER_LINE_GAP)
        .child(
            view::text(
                Key::named("bt-transfer-name"),
                &copy::bt_receiving(&short(&transfer.name, TRANSFER_NAME_CHARS)),
                text_style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi),
            )
            .max_width(TRANSFER_NAME_W),
        )
        .child(view::text(
            Key::named("bt-transfer-progress"),
            &copy::bt_receiving_progress(transfer.transferred, transfer.size),
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::TextLo,
            ),
        ));
    let cancel = button(
        cancel_key(),
        copy::BT_TRANSFER_CANCEL,
        ButtonKind::Cancel,
        true,
        controls,
    );
    centred(view::row(Key::named("bt-transfer")))
        .padding_xy(theme.spacing.xs, theme.spacing.xs)
        .gap(theme.spacing.md)
        .child(tile)
        .child(text)
        .child(view::row(Key::named("bt-transfer-spacer")).grow())
        .child(cancel)
}

/// What a click or Enter on the node `key` asks of the shell: the adapter
/// switch. A device row asks nothing: it opens its card, see
/// [`steps::opens`].
#[must_use]
pub fn action_for(
    state: &ConnectivityState,
    theme: &Theme,
    max_size: (f32, f32),
    key: Key,
) -> Option<Action> {
    let section = state.bluetooth().ready().copied()?;
    if key == power_key() {
        return power_switch(state, section).action;
    }
    if key == network_page::airplane_key() {
        return airplane(state)?.action;
    }
    shown(state, theme, max_size)?
        .iter()
        .find_map(|item| item.action_of(key))
}

/// The step this page draws, when `cx` holds one of its own.
fn step_of<'a>(cx: &PageCx<'a>) -> Option<StepModel<'a>> {
    cx.step.filter(|model| model.step.is_bluetooth())
}

impl PageView for Bluetooth {
    fn icon(&self) -> &'static str {
        "bluetooth"
    }

    fn title(&self) -> &str {
        copy::PAGE_BLUETOOTH
    }

    fn header(&self, cx: &PageCx<'_>) -> Option<View> {
        let section = cx.connectivity.bluetooth().ready().copied()?;
        let power = power_switch(cx.connectivity, section);
        let mut buttons = vec![power.button(
            power_key(),
            copy::BT_SWITCH,
            RoundGlyph::Toggle(ToggleGlyph::Bluetooth, power.on),
        )];
        buttons.extend(
            airplane(cx.connectivity)
                .as_ref()
                .map(network_page::airplane_button),
        );
        header::bar(cx.theme, cx.controls, buttons)
    }

    fn view(&self, cx: &PageCx<'_>) -> View {
        if let Some(model) = step_of(cx) {
            if let Some(content) = steps::view_with(cx.theme, cx.controls, cx.connectivity, &model)
            {
                return view::col(Key::named("bluetooth")).child(content);
            }
        }
        let content = match shown(cx.connectivity, cx.theme, cx.max_size) {
            Some(items) => rows::items_list_opening(
                cx.theme,
                Key::named("bluetooth-rows"),
                cx.controls,
                &items,
                &|line| steps::opens(cx.connectivity, line.key).is_some(),
            ),
            None => note_list(cx.theme, Key::named("bluetooth-rows"), copy::BT_UNAVAILABLE),
        };
        let mut page = view::col(Key::named("bluetooth"));
        if let Some(transfer) = cx.connectivity.transfer() {
            page = page.child(transfer_row(cx.theme, cx.controls, transfer));
        }
        page.child(content)
    }

    /// The default size, taller when the rows need it, up to the surface. A
    /// step keeps the default.
    fn wants(&self, cx: &PageCx<'_>) -> (f32, f32) {
        match shown(cx.connectivity, cx.theme, cx.max_size) {
            Some(items) if step_of(cx).is_none() => {
                let room = if cx.connectivity.transfer().is_some() {
                    TRANSFER_ROOM
                } else {
                    0.0
                };
                (
                    PAGE_SIZE.0,
                    PAGE_SIZE.1.max(rows::needed(cx.theme, &items) + room),
                )
            }
            _ if step_of(cx).is_some() => fixed_page(cx.theme),
            _ => PAGE_SIZE,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use celestina_paint::Weight;
    use celestina_shell::connectivity::{Expected, Failure, Resolution, Service};
    use celestina_ui::{SecretFieldState, ViewKind};

    use super::steps::{SheetStep, StepFocus};
    use super::*;
    use crate::{
        connectivity::{state::sample, ConnectivityEvent},
        island::pages::{steps::StepAsk, NameOwner},
    };

    const BIG: (f32, f32) = (760.0, 900.0);
    const HEADSET: &str = "AA:BB:CC:DD:EE:01";
    const MOUSE: &str = "AA:BB:CC:DD:EE:02";
    const K380: &str = "AA:BB:CC:DD:EE:03";
    const PIXEL: &str = "AA:BB:CC:DD:EE:04";
    const KEYCHRON: &str = "AA:BB:CC:DD:EE:05";
    const JBL: &str = "AA:BB:CC:DD:EE:06";
    const STRANGER: &str = "AA:BB:CC:DD:EE:07";

    fn device(
        address: &str,
        alias: &str,
        icon: BtIcon,
        paired: bool,
        connected: bool,
        battery: Option<u8>,
    ) -> BtRow {
        BtRow::new(address, alias, icon, paired, connected, paired, battery).expect("row")
    }

    /// The preview's devices: three paired (one connected) and three near.
    fn devices() -> Vec<BtRow> {
        vec![
            device(HEADSET, "WH-1000XM5", BtIcon::Audio, true, true, Some(80)),
            device(MOUSE, "MX Master 3", BtIcon::Pointer, true, false, Some(55)),
            device(K380, "Keyboard K380", BtIcon::Keyboard, true, false, None),
            device(PIXEL, "Pixel 8", BtIcon::Phone, false, false, None),
            device(
                KEYCHRON,
                "Keychron K3",
                BtIcon::Keyboard,
                false,
                false,
                None,
            ),
            device(JBL, "JBL Flip 6", BtIcon::Audio, false, false, None),
        ]
    }

    fn with(powered: bool, discovering: bool, rows: Vec<BtRow>) -> ConnectivityState {
        let mut state = ConnectivityState::default();
        state.apply(&ConnectivityEvent::Bluetooth(Service::Ready(
            BtSection::new(powered, discovering, rows),
        )));
        state
    }

    fn preview() -> ConnectivityState {
        with(true, false, devices())
    }

    fn cx<'a>(
        state: &'a ConnectivityState,
        owners: &'a NameOwner,
        max: (f32, f32),
        theme: &'a Theme,
        step: Option<&'a SheetStep>,
        controls: &'a celestina_app::ViewCx<'a>,
    ) -> PageCx<'a> {
        PageCx {
            controls,
            content_w: None,
            theme,
            max_size: max,
            model: None,
            output: "DP-1",
            owners,
            do_not_disturb: false,
            history: &[],
            items: &[],
            tray_card: None,
            sysmon: None,
            weather: None,
            today: None,
            month_offset: 0,
            places: None,
            utc_offset: 0,
            clock: "",
            clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,

            connectivity: state,
            phone: &celestina_shell::phone::PhoneState::Absent,
            media: &crate::island::pages::media::NO_MEDIA,
            step: step.map(|step| crate::island::pages::steps::StepModel {
                step,
                focus: crate::island::pages::steps::StepFocus::Primary,
                secret: celestina_ui::SecretFieldState::Empty,
                name: "",
                detail: crate::island::pages::steps::DetailParts::default(),
                device: crate::island::pages::steps::DeviceParts::of(state, step),
            }),
            live: crate::island::pages::live::nothing(),
        }
    }

    fn page_with(state: &ConnectivityState, max: (f32, f32), step: Option<&SheetStep>) -> View {
        let (owners, theme) = (NameOwner::default(), Theme::dark());
        crate::island::pages::at_rest(&Theme::dark(), |controls| {
            Bluetooth.view(&cx(state, &owners, max, &theme, step, controls))
        })
    }

    fn page(state: &ConnectivityState, max: (f32, f32)) -> View {
        page_with(state, max, None)
    }

    fn head(state: &ConnectivityState) -> View {
        let (owners, theme) = (NameOwner::default(), Theme::dark());
        crate::island::pages::at_rest(&Theme::dark(), |controls| {
            Bluetooth
                .header(&cx(state, &owners, BIG, &theme, None, controls))
                .expect("header buttons")
        })
    }

    fn wants_with(
        state: &ConnectivityState,
        max: (f32, f32),
        step: Option<&SheetStep>,
    ) -> (f32, f32) {
        let (owners, theme) = (NameOwner::default(), Theme::dark());
        crate::island::pages::at_rest(&Theme::dark(), |controls| {
            Bluetooth.wants(&cx(state, &owners, max, &theme, step, controls))
        })
    }

    fn wants(state: &ConnectivityState, max: (f32, f32)) -> (f32, f32) {
        wants_with(state, max, None)
    }

    fn nodes(v: &View) -> Vec<&View> {
        let mut out = Vec::new();
        let mut stack = vec![v];
        while let Some(n) = stack.pop() {
            out.push(n);
            stack.extend(n.children.iter().rev());
        }
        out
    }

    fn texts(v: &View) -> Vec<String> {
        nodes(v)
            .into_iter()
            .filter_map(|n| match &n.kind {
                ViewKind::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn shows(v: &View, text: &str) -> bool {
        texts(v).iter().any(|t| t == text)
    }

    /// The role of the plate the button keyed `key` draws.
    fn plate_role(v: &View, key: Key) -> Option<Role> {
        match find(v, key).map(|n| &n.kind) {
            Some(ViewKind::Draw { parts, .. }) => parts
                .iter()
                .find(|part| matches!(part.shape, celestina_ui::DrawShape::Plate { .. }))
                .map(|part| part.ink.role),
            _ => None,
        }
    }

    fn live(v: &View) -> HashSet<Key> {
        nodes(v)
            .into_iter()
            .filter(|n| n.interactive)
            .map(|n| n.key)
            .collect()
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        nodes(v).into_iter().find(|n| n.key == key)
    }

    fn act(state: &ConnectivityState, key: Key) -> Option<Action> {
        action_for(state, &Theme::dark(), BIG, key)
    }

    fn at(raw: &str) -> celestina_shell::connectivity::BtAddress {
        sample::address(raw)
    }

    fn card(raw: &str) -> SheetStep {
        SheetStep::DeviceDetail(at(raw))
    }

    fn rows_of(raws: &[&str]) -> HashSet<Key> {
        raws.iter().map(|raw| row_key(raw)).collect()
    }

    /// The model the Island would hold for `step`, with `name` typed.
    fn model<'a>(
        state: &ConnectivityState,
        step: &'a SheetStep,
        focus: StepFocus,
        name: &'a str,
    ) -> StepModel<'a> {
        StepModel {
            step,
            focus,
            secret: SecretFieldState::Empty,
            name,
            detail: steps::DetailParts::default(),
            device: steps::DeviceParts::of(state, step),
        }
    }

    fn ask(state: &ConnectivityState, step: &SheetStep, key: Key, name: &str) -> Option<StepAsk> {
        steps::ask_for(&model(state, step, StepFocus::Primary, name), key)
    }

    fn tabs(state: &ConnectivityState, step: &SheetStep, start: StepFocus) -> Vec<StepFocus> {
        let mut walked = Vec::new();
        let mut focus = start;
        for _ in 0..4 {
            focus = model(state, step, focus, "").tab(false);
            walked.push(focus);
        }
        walked
    }

    #[test]
    fn an_absent_adapter_shows_its_explanation_and_nothing_to_click() {
        let state = ConnectivityState::default();
        let v = page(&state, BIG);
        assert_eq!(texts(&v), [copy::BT_UNAVAILABLE]);
        assert!(nodes(&v).iter().all(|n| !n.interactive && !n.focusable));
        assert_eq!(act(&state, power_key()), None);
        assert_eq!(wants(&state, BIG), PAGE_SIZE);
    }

    #[test]
    fn connected_state_lists_paired_devices_then_the_ones_nearby() {
        let state = preview();
        let v = page(&state, BIG);
        for expected in [
            copy::BT_SECTION_PAIRED,
            "WH-1000XM5",
            "MX Master 3",
            "Keyboard K380",
            copy::BT_SECTION_NEARBY,
            "Pixel 8",
            "Keychron K3",
            "JBL Flip 6",
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        let said = texts(&v);
        let count = |word: &str| said.iter().filter(|t| *t == word).count();
        assert_eq!(count(copy::BT_CONNECTED), 1);
        assert_eq!(count(copy::BT_PAIRED), 2, "the nearby rows carry no word");
        // Any paired row that reports a battery shows it, connected or not.
        assert_eq!(count(&copy::battery_percent(80)), 1);
        assert_eq!(count(&copy::battery_percent(55)), 1);
        assert!(!shows(&v, copy::BT_NEARBY_SEARCHING));
        // Every device row is live; the power button is in the header.
        let want = rows_of(&[HEADSET, MOUSE, K380, PIXEL, KEYCHRON, JBL]);
        assert_eq!(live(&head(&state)), [power_key()].into());
        assert_eq!(live(&v), want);
        let focusable: HashSet<Key> = nodes(&v)
            .into_iter()
            .filter(|n| n.focusable)
            .map(|n| n.key)
            .collect();
        assert_eq!(focusable, want);
        let keys: HashSet<Key> = nodes(&v).iter().map(|n| n.key).collect();
        assert_eq!(keys.len(), nodes(&v).len(), "keys are unique");
    }

    #[test]
    fn the_section_labels_are_the_network_pages_label() {
        let state = preview();
        let v = page(&state, BIG);
        let theme = Theme::dark();
        let label = find(&v, Key::named("bt-paired:label")).expect("label");
        assert_eq!(
            label.style.size.height,
            taffy::Dimension::length(rows::LABEL_H)
        );
        let text = find(&v, Key::named("bt-paired:text")).expect("text");
        let ViewKind::Text { style, .. } = &text.kind else {
            panic!("not text");
        };
        assert_eq!(
            (style.size, style.role),
            (theme.type_scale.body, Role::TextHi)
        );
    }

    #[test]
    fn searching_is_a_word_on_the_nearby_label_and_nothing_under_the_switch() {
        let state = with(true, true, devices().into_iter().take(4).collect());
        let v = page(&state, BIG);
        let aside = find(&v, Key::named("bt-nearby:aside")).expect("aside");
        assert!(matches!(
            &aside.kind,
            ViewKind::Text { text, .. } if text == copy::BT_NEARBY_SEARCHING
        ));
        // No spinner: the label holds its text and the word, nothing else.
        let label = find(&v, Key::named("bt-nearby:label")).expect("label");
        assert_eq!(label.children.len(), 2);
        assert!(shows(&v, "Pixel 8"));
        assert!(!shows(&v, "Keychron K3"), "not found yet");
        // Searching with nothing found yet still shows the label.
        let empty = with(true, true, Vec::new());
        let v = page(&empty, BIG);
        assert!(shows(&v, copy::BT_SECTION_NEARBY));
        assert!(shows(&v, copy::BT_NEARBY_SEARCHING));
        assert!(!shows(&v, copy::BT_EMPTY));
    }

    #[test]
    fn no_device_row_has_an_action_and_only_the_switch_asks() {
        let state = preview();
        let lines = shown(&state, &Theme::dark(), BIG).expect("items");
        for item in &lines {
            if let Item::Row(line) = item {
                if line.tag.starts_with("bt:") {
                    assert_eq!(line.action, None, "{}", line.tag);
                }
            }
        }
        for raw in [HEADSET, MOUSE, K380, PIXEL, KEYCHRON, JBL] {
            assert_eq!(act(&state, row_key(raw)), None, "{raw}");
        }
        assert_eq!(
            act(&state, power_key()),
            Some(Action::SetBluetoothPowered(false))
        );
        for item in &lines {
            if let Item::Row(Line {
                action: Some(action),
                ..
            }) = item
            {
                assert!(validate(action, &state.inventory()).is_ok(), "{action:?}");
            }
        }
    }

    #[test]
    fn a_device_row_opens_its_card() {
        let state = preview();
        for raw in [HEADSET, MOUSE, K380, PIXEL, KEYCHRON, JBL] {
            assert_eq!(steps::opens(&state, row_key(raw)), Some(card(raw)), "{raw}");
        }
        assert_eq!(steps::opens(&state, power_key()), None);
        assert_eq!(steps::opens(&state, row_key(STRANGER)), None, "not listed");
        assert_eq!(
            steps::opens(&ConnectivityState::default(), row_key(HEADSET)),
            None
        );
    }

    #[test]
    fn a_pending_device_is_applying_but_still_opens_its_card() {
        let mut state = preview();
        assert_eq!(state.begin(&Action::ConnectDevice(at(MOUSE))), Ok(()));
        let v = page(&state, BIG);
        assert!(shows(&v, copy::APPLYING));
        assert!(live(&v).contains(&row_key(MOUSE)));
        assert_eq!(steps::opens(&state, row_key(MOUSE)), Some(card(MOUSE)));
    }

    #[test]
    fn a_failed_pairing_says_why_under_its_row() {
        let mut state = preview();
        state.apply(&ConnectivityEvent::Resolved(Resolution::Failed(
            Expected::BtConnected {
                address: at(PIXEL),
                connected: true,
            },
            Failure::Timeout,
        )));
        let said = texts(&page(&state, BIG));
        assert!(
            said.iter().any(|t| t == copy::BT_PAIR_NO_ANSWER),
            "{said:?}"
        );
        state.apply(&ConnectivityEvent::Resolved(Resolution::Failed(
            Expected::BtConnected {
                address: at(PIXEL),
                connected: true,
            },
            Failure::Denied,
        )));
        let said = texts(&page(&state, BIG));
        assert!(said.iter().any(|t| t == copy::BT_PAIR_FAILED), "{said:?}");
        // A paired row keeps the generic sentence of the failure.
        state.apply(&ConnectivityEvent::Resolved(Resolution::Failed(
            Expected::BtConnected {
                address: at(MOUSE),
                connected: true,
            },
            Failure::NotFound,
        )));
        let said = texts(&page(&state, BIG));
        assert!(said.iter().any(|t| t == copy::FAIL_NOT_FOUND), "{said:?}");
        assert!(live(&page(&state, BIG)).contains(&row_key(PIXEL)));
    }

    #[test]
    fn the_header_power_button_holds_the_moving_glyph_and_the_page_has_no_row() {
        for powered in [false, true] {
            let state = with(powered, false, devices());
            let glyph = Key::named(&format!("header-glyph:{}", copy::BT_SWITCH));
            assert!(find(&head(&state), glyph).is_some());
            assert!(find(&page(&state, BIG), power_key()).is_none());
        }
    }

    #[test]
    fn an_off_adapter_shows_only_its_switch_and_the_reason() {
        let state = with(false, false, devices());
        let v = page(&state, BIG);
        assert!(shows(&v, copy::BT_OFF), "{:?}", texts(&v));
        for gone in ["WH-1000XM5", "Pixel 8"] {
            assert!(!shows(&v, gone), "{gone}");
        }
        assert_eq!(live(&v), [].into());
        assert_eq!(live(&head(&state)), [power_key()].into());
        assert_eq!(
            act(&state, power_key()),
            Some(Action::SetBluetoothPowered(true))
        );
        assert_eq!(steps::opens(&state, row_key(HEADSET)), Some(card(HEADSET)));
    }

    #[test]
    fn an_empty_list_says_so() {
        let state = with(true, false, Vec::new());
        assert!(shows(&page(&state, BIG), copy::BT_EMPTY));
    }

    #[test]
    fn the_connected_card_shows_its_facts_and_offers_disconnecting_and_forgetting() {
        let state = preview();
        let step = card(HEADSET);
        let v = page_with(&state, BIG, Some(&step));
        for expected in [
            copy::STEP_DETAIL_STATE,
            copy::BT_CONNECTED,
            copy::STEP_DETAIL_BATTERY,
            &copy::bt_battery_value(80),
            copy::STEP_DETAIL_KIND,
            copy::BT_KIND_AUDIO,
            copy::STEP_FORGET_DEVICE,
            copy::STEP_DISCONNECT,
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        assert!(
            find(&v, row_key(HEADSET)).is_none(),
            "the list is not drawn"
        );
        assert_eq!(
            live(&v),
            [steps::primary_key(), steps::secondary_key()].into()
        );
        assert_eq!(steps::title(&state, &step).as_deref(), Some("WH-1000XM5"));
        // The primary is the accent button, the secondary the destructive
        // one.
        assert_eq!(plate_role(&v, steps::primary_key()), Some(Role::Accent));
        assert_eq!(plate_role(&v, steps::secondary_key()), Some(Role::Danger));
        assert_eq!(
            wants_with(&state, BIG, Some(&step)),
            fixed_page(&Theme::dark())
        );
    }

    #[test]
    fn a_paired_card_connects_and_forgets_and_has_no_battery_line_without_one() {
        let state = preview();
        let v = page_with(&state, BIG, Some(&card(MOUSE)));
        for expected in [
            copy::BT_PAIRED,
            &copy::bt_battery_value(55),
            copy::BT_KIND_POINTER,
            copy::STEP_CONNECT,
            copy::STEP_FORGET_DEVICE,
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        assert!(!shows(&v, copy::STEP_DISCONNECT));
        assert_eq!(
            live(&v),
            [steps::primary_key(), steps::secondary_key()].into()
        );
        let v = page_with(&state, BIG, Some(&card(K380)));
        assert!(!shows(&v, copy::STEP_DETAIL_BATTERY));
        assert!(shows(&v, copy::BT_KIND_KEYBOARD));
    }

    #[test]
    fn a_nearby_card_only_pairs() {
        let state = preview();
        let v = page_with(&state, BIG, Some(&card(PIXEL)));
        for expected in [copy::BT_NEARBY_STATE, copy::BT_KIND_PHONE, copy::STEP_PAIR] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        for gone in [
            copy::STEP_FORGET_DEVICE,
            copy::STEP_CONNECT,
            copy::STEP_DISCONNECT,
            copy::STEP_DETAIL_BATTERY,
        ] {
            assert!(!shows(&v, gone), "{gone}");
        }
        assert_eq!(live(&v), [steps::primary_key()].into());
    }

    /// The preview's devices, with the pairing agent refused.
    fn without_pairing() -> ConnectivityState {
        let mut state = preview();
        assert!(state.apply(&ConnectivityEvent::PairingUnavailable));
        state
    }

    #[test]
    fn with_no_pairing_agent_a_nearby_card_offers_no_pairing() {
        let state = without_pairing();
        let (primary, secondary) = (steps::primary_key(), steps::secondary_key());
        for raw in [PIXEL, KEYCHRON, JBL] {
            let step = card(raw);
            assert_eq!(
                steps::DeviceParts::of(&state, &step),
                steps::DeviceParts::default(),
                "{raw}"
            );
            assert_eq!(ask(&state, &step, primary, ""), None, "{raw}");
            assert_eq!(ask(&state, &step, secondary, ""), None, "{raw}");
            // The card still says what the device is, with nothing to press.
            let v = page_with(&state, BIG, Some(&step));
            assert!(shows(&v, copy::BT_NEARBY_STATE), "{raw}");
            assert!(!shows(&v, copy::STEP_PAIR), "{raw}");
            assert_eq!(live(&v), HashSet::new(), "{raw}");
            assert_eq!(
                tabs(&state, &step, StepFocus::Primary),
                [StepFocus::Primary; 4]
            );
        }
        // A paired device needs no agent: its card is as before.
        assert_eq!(
            ask(&state, &card(HEADSET), primary, ""),
            Some(StepAsk::Disconnect(at(HEADSET)))
        );
        assert_eq!(
            ask(&state, &card(MOUSE), primary, ""),
            Some(StepAsk::Connect(at(MOUSE)))
        );
        assert_eq!(
            ask(&state, &card(MOUSE), secondary, ""),
            Some(StepAsk::ForgetDevice(at(MOUSE)))
        );
    }

    #[test]
    fn with_no_pairing_agent_the_nearby_section_says_so_once() {
        let note = Key::named(PAIRING_UNAVAILABLE);
        let said_under_nearby = |v: &View| {
            let said = texts(v);
            let label = said
                .iter()
                .position(|t| *t == copy::BT_SECTION_NEARBY)
                .expect("the nearby label");
            said.get(label + 1).cloned()
        };
        // With an agent the section says nothing of it.
        let v = page(&preview(), BIG);
        assert!(!shows(&v, copy::BT_PAIRING_UNAVAILABLE));
        // The section lists its devices by name.
        assert_eq!(said_under_nearby(&v).as_deref(), Some("JBL Flip 6"));

        let state = without_pairing();
        let v = page(&state, BIG);
        assert_eq!(
            said_under_nearby(&v).as_deref(),
            Some(copy::BT_PAIRING_UNAVAILABLE)
        );
        let said = texts(&v);
        let count = said
            .iter()
            .filter(|t| *t == copy::BT_PAIRING_UNAVAILABLE)
            .count();
        assert_eq!(count, 1, "{said:?}");
        // It is only read: the rows around it are live as before and still
        // open their cards.
        let want = rows_of(&[HEADSET, MOUSE, K380, PIXEL, KEYCHRON, JBL]);
        assert_eq!(live(&v), want);
        assert!(nodes(&v).iter().all(|n| n.key != note || !n.focusable));
        assert_eq!(act(&state, note), None);
        assert_eq!(steps::opens(&state, note), None);
        assert_eq!(steps::opens(&state, row_key(PIXEL)), Some(card(PIXEL)));
        let keys: HashSet<Key> = nodes(&v).iter().map(|n| n.key).collect();
        assert_eq!(keys.len(), nodes(&v).len(), "keys are unique");
        // The page asks for the room of one more row.
        assert_eq!(wants(&state, BIG).1, wants(&preview(), BIG).1 + rows::ROW_H);

        // It sits under the label while the adapter searches, too.
        let mut searching = with(true, true, Vec::new());
        searching.apply(&ConnectivityEvent::PairingUnavailable);
        let v = page(&searching, BIG);
        assert_eq!(
            said_under_nearby(&v).as_deref(),
            Some(copy::BT_NEARBY_SEARCHING)
        );
        assert!(shows(&v, copy::BT_PAIRING_UNAVAILABLE));

        // With no nearby section there is nothing to say it under.
        let mut paired = with(true, false, devices().into_iter().take(3).collect());
        paired.apply(&ConnectivityEvent::PairingUnavailable);
        assert!(!shows(&page(&paired, BIG), copy::BT_PAIRING_UNAVAILABLE));
        let mut off = with(false, false, devices());
        off.apply(&ConnectivityEvent::PairingUnavailable);
        assert!(!shows(&page(&off, BIG), copy::BT_PAIRING_UNAVAILABLE));
    }

    #[test]
    fn a_kind_the_shell_cannot_name_leaves_its_line_out() {
        let state = with(
            true,
            false,
            vec![device(
                STRANGER,
                "Stranger",
                BtIcon::Other,
                false,
                false,
                None,
            )],
        );
        let v = page_with(&state, BIG, Some(&card(STRANGER)));
        assert!(shows(&v, copy::BT_NEARBY_STATE));
        assert!(!shows(&v, copy::STEP_DETAIL_KIND));
    }

    #[test]
    fn each_card_asks_what_its_buttons_say_and_nothing_else() {
        let state = preview();
        let (primary, secondary) = (steps::primary_key(), steps::secondary_key());
        let a = |raw: &str| at(raw);
        let cases = [
            (
                HEADSET,
                Some(StepAsk::Disconnect(a(HEADSET))),
                Some(StepAsk::ForgetDevice(a(HEADSET))),
            ),
            (
                MOUSE,
                Some(StepAsk::Connect(a(MOUSE))),
                Some(StepAsk::ForgetDevice(a(MOUSE))),
            ),
            (
                K380,
                Some(StepAsk::Connect(a(K380))),
                Some(StepAsk::ForgetDevice(a(K380))),
            ),
            (PIXEL, Some(StepAsk::Pair(a(PIXEL))), None),
            (JBL, Some(StepAsk::Pair(a(JBL))), None),
        ];
        for (raw, first, second) in cases {
            let step = card(raw);
            assert_eq!(ask(&state, &step, primary, ""), first, "{raw}");
            assert_eq!(ask(&state, &step, secondary, ""), second, "{raw}");
            assert_eq!(
                ask(&state, &step, steps::back_key(), ""),
                Some(StepAsk::Back)
            );
            assert_eq!(ask(&state, &step, steps::field_key(0), ""), None);
            assert_eq!(ask(&state, &step, row_key(raw), ""), None);
        }
        // A card of a device that is gone asks only to go back.
        let gone = card(STRANGER);
        assert_eq!(ask(&state, &gone, primary, ""), None);
        assert_eq!(ask(&state, &gone, secondary, ""), None);
    }

    #[test]
    fn every_card_button_passes_the_domains_validation() {
        let state = preview();
        for raw in [HEADSET, MOUSE, K380, PIXEL, KEYCHRON, JBL] {
            let step = card(raw);
            for key in [steps::primary_key(), steps::secondary_key()] {
                let asked = match ask(&state, &step, key, "") {
                    Some(StepAsk::Disconnect(a)) => Action::DisconnectDevice(a),
                    Some(StepAsk::Connect(a)) => Action::ConnectDevice(a),
                    Some(StepAsk::Pair(a)) => Action::Pair(a),
                    Some(StepAsk::ForgetDevice(a)) => Action::ForgetDevice(a),
                    other => {
                        assert_eq!(other, None);
                        continue;
                    }
                };
                assert!(validate(&asked, &state.inventory()).is_ok(), "{asked:?}");
            }
        }
    }

    #[test]
    fn tab_walks_only_the_buttons_a_card_draws() {
        let state = preview();
        let (primary, secondary) = (StepFocus::Primary, StepFocus::Secondary);
        assert_eq!(
            tabs(&state, &card(HEADSET), primary),
            [secondary, primary, secondary, primary]
        );
        assert_eq!(
            tabs(&state, &card(MOUSE), secondary),
            [primary, secondary, primary, secondary]
        );
        assert_eq!(tabs(&state, &card(PIXEL), primary), [primary; 4]);
        let step = card(PIXEL);
        let backwards = model(&state, &step, primary, "").tab(true);
        assert_eq!(backwards, primary);
    }

    #[test]
    fn the_code_to_confirm_is_two_groups_of_three_digits_large_semibold_and_tabular() {
        let state = preview();
        let step = SheetStep::Confirm {
            device: at(PIXEL),
            passkey: 482_913,
        };
        let v = page_with(&state, BIG, Some(&step));
        for expected in [
            &copy::bt_confirm_prompt("Pixel 8"),
            "482 913",
            copy::STEP_CODE_NO,
            copy::STEP_CODE_YES,
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        let code = find(&v, Key::named("step-code")).expect("code");
        let ViewKind::Text { style, .. } = &code.kind else {
            panic!("not text");
        };
        assert_eq!(
            (style.size, style.weight, style.tabular, style.role),
            (
                Theme::dark().type_scale.header_expanded,
                Weight::Semibold,
                true,
                Role::TextHi
            )
        );
        assert_eq!(style.size, 30.0);
        assert_eq!(
            live(&v),
            [steps::primary_key(), steps::secondary_key()].into()
        );
        assert!(!shows(&v, "WH-1000XM5"), "the list is not drawn");
        assert_eq!(
            steps::title(&state, &step),
            Some(copy::bt_pair_title("Pixel 8"))
        );
        assert_eq!(
            wants_with(&state, BIG, Some(&step)),
            fixed_page(&Theme::dark())
        );
    }

    #[test]
    fn a_code_is_zero_padded_and_kept_to_six_digits() {
        let said = |code| {
            let state = preview();
            let step = SheetStep::Passkey {
                device: at(KEYCHRON),
                passkey: code,
            };
            texts(&page_with(&state, BIG, Some(&step)))
        };
        for (code, text) in [
            (482_913, "482 913"),
            (42, "000 042"),
            (0, "000 000"),
            (999_999, "999 999"),
            (u32::MAX, "999 999"),
        ] {
            assert!(
                said(code).iter().any(|t| t == text),
                "{code}: {:?}",
                said(code)
            );
        }
    }

    #[test]
    fn confirming_a_code_answers_yes_or_no_and_escape_goes_back() {
        let state = preview();
        let step = SheetStep::Confirm {
            device: at(PIXEL),
            passkey: 482_913,
        };
        assert_eq!(
            ask(&state, &step, steps::primary_key(), ""),
            Some(StepAsk::Yes)
        );
        assert_eq!(
            ask(&state, &step, steps::secondary_key(), ""),
            Some(StepAsk::No)
        );
        assert_eq!(
            ask(&state, &step, steps::back_key(), ""),
            Some(StepAsk::Back)
        );
        assert_eq!(ask(&state, &step, steps::field_key(0), ""), None);
        assert_eq!(
            tabs(&state, &step, StepFocus::Primary),
            [
                StepFocus::Secondary,
                StepFocus::Primary,
                StepFocus::Secondary,
                StepFocus::Primary
            ]
        );
    }

    #[test]
    fn the_code_to_type_on_the_device_only_cancels() {
        let state = preview();
        let step = SheetStep::Passkey {
            device: at(KEYCHRON),
            passkey: 482_913,
        };
        let v = page_with(&state, BIG, Some(&step));
        for expected in [copy::STEP_PASSKEY_PROMPT, "482 913", copy::POLKIT_CANCEL] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        assert_eq!(live(&v), [steps::secondary_key()].into());
        // There is nothing to answer yes or no to: cancelling is leaving.
        assert_eq!(
            ask(&state, &step, steps::secondary_key(), ""),
            Some(StepAsk::Back)
        );
        assert_eq!(
            ask(&state, &step, steps::back_key(), ""),
            Some(StepAsk::Back)
        );
        assert_eq!(ask(&state, &step, steps::primary_key(), "x"), None);
        assert_eq!(
            tabs(&state, &step, StepFocus::Secondary),
            [StepFocus::Secondary; 4]
        );
        assert_eq!(
            steps::title(&state, &step),
            Some(copy::bt_pair_title("Keychron K3"))
        );
    }

    #[test]
    fn the_pin_step_sends_only_a_pin_that_was_typed() {
        let state = preview();
        let step = SheetStep::Pin(at(PIXEL));
        let v = page_with(&state, BIG, Some(&step));
        for expected in [copy::STEP_PIN_PROMPT, copy::POLKIT_CANCEL, copy::STEP_PAIR] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        // With no PIN typed the button that sends is dim and takes nothing.
        assert_eq!(
            live(&v),
            [steps::field_key(0), steps::secondary_key()].into()
        );
        let primary = steps::primary_key();
        assert_eq!(ask(&state, &step, primary, ""), None);
        assert_eq!(ask(&state, &step, primary, "0000"), Some(StepAsk::Submit));
        assert_eq!(
            ask(&state, &step, steps::secondary_key(), ""),
            Some(StepAsk::Back)
        );
        assert_eq!(
            ask(&state, &step, steps::back_key(), ""),
            Some(StepAsk::Back)
        );
        assert_eq!(
            tabs(&state, &step, StepFocus::Field(0)),
            // No PIN typed: the button that sends is dim and left out.
            [
                StepFocus::Secondary,
                StepFocus::Field(0),
                StepFocus::Secondary,
                StepFocus::Field(0)
            ]
        );
        // The PIN is drawn as typed (it is not a secret) in the plain field.
        let typed = model(&state, &step, StepFocus::Field(0), "0000");
        let typed = steps::view(&Theme::dark(), &state, &typed).expect("view");
        assert!(shows(&typed, "0000"));
        assert!(!shows(&v, "0000"));
    }

    #[test]
    fn the_pin_step_sends_only_a_pin_the_agent_would_take() {
        let state = preview();
        let step = SheetStep::Pin(at(PIXEL));
        let theme = Theme::dark();
        let primary = steps::primary_key();
        // The plate of the button that sends, with `pin` typed.
        let fill = |pin: &str| {
            let typed = model(&state, &step, StepFocus::Field(0), pin);
            let v = steps::view(&theme, &state, &typed).expect("view");
            plate_role(&v, primary)
        };
        for sound in ["0", "0000", "Abc1234567890xyZ"] {
            assert_eq!(
                ask(&state, &step, primary, sound),
                Some(StepAsk::Submit),
                "{sound}"
            );
            assert_eq!(fill(sound), Some(Role::Accent), "{sound}");
        }
        // What the agent would cancel is not sent: too long, or not letters
        // and digits.
        for unsound in ["", "12345678901234567", "12 34", "12-34"] {
            assert_eq!(ask(&state, &step, primary, unsound), None, "{unsound}");
            assert_eq!(fill(unsound), Some(Role::AccentDisabledFill), "{unsound}");
        }
    }

    #[test]
    fn a_step_for_a_device_that_vanished_is_not_drawn() {
        let state = preview();
        let theme = Theme::dark();
        for step in [
            card(STRANGER),
            SheetStep::Confirm {
                device: at(STRANGER),
                passkey: 1,
            },
            SheetStep::Passkey {
                device: at(STRANGER),
                passkey: 1,
            },
            SheetStep::Pin(at(STRANGER)),
        ] {
            let held = model(&state, &step, StepFocus::Primary, "");
            assert!(steps::view(&theme, &state, &held).is_none(), "{step:?}");
            assert_eq!(steps::title(&state, &step), None, "{step:?}");
            // The page falls back to its list.
            assert!(shows(&page_with(&state, BIG, Some(&step)), "WH-1000XM5"));
        }
        let away = ConnectivityState::default();
        let step = card(HEADSET);
        let held = model(&away, &step, StepFocus::Primary, "");
        assert!(steps::view(&theme, &away, &held).is_none());
    }

    #[test]
    fn a_network_step_is_not_this_pages_to_draw() {
        let state = preview();
        let step = SheetStep::Hidden;
        assert!(shows(&page_with(&state, BIG, Some(&step)), "WH-1000XM5"));
    }

    #[test]
    fn keys_are_unique_across_the_steps() {
        let state = preview();
        for step in [
            card(HEADSET),
            card(PIXEL),
            SheetStep::Confirm {
                device: at(PIXEL),
                passkey: 7,
            },
            SheetStep::Pin(at(PIXEL)),
        ] {
            let v = page_with(&state, BIG, Some(&step));
            // Each button holds a label of the same fixed key.
            let all: Vec<&View> = nodes(&v)
                .into_iter()
                .filter(|n| n.key != Key::named("label"))
                .collect();
            let keys: HashSet<Key> = all.iter().map(|n| n.key).collect();
            assert_eq!(keys.len(), all.len(), "{step:?}");
        }
    }

    #[test]
    fn pending_and_failure_show_on_their_own_row() {
        let mut state = sample::ready();
        let keyboard = at("AA:BB:CC:DD:EE:02");
        assert_eq!(
            state.begin(&Action::ConnectDevice(keyboard.clone())),
            Ok(())
        );
        let row = row_key("AA:BB:CC:DD:EE:02");
        assert!(texts(&page(&state, BIG))
            .iter()
            .any(|t| t == copy::APPLYING));
        assert!(steps::opens(&state, row).is_some());
        state.apply(&ConnectivityEvent::Resolved(Resolution::Failed(
            Expected::BtConnected {
                address: keyboard,
                connected: true,
            },
            Failure::NotFound,
        )));
        let said = texts(&page(&state, BIG));
        assert!(said.iter().any(|t| t == copy::FAIL_NOT_FOUND), "{said:?}");
    }

    #[test]
    fn the_page_never_draws_past_the_surface_or_the_row_bound() {
        let rows: Vec<BtRow> = (0..40)
            .filter_map(|n| {
                BtRow::new(
                    &format!("AA:BB:CC:DD:{:02X}:{:02X}", n / 256, n % 256),
                    &format!("Device {n}"),
                    BtIcon::Other,
                    n % 2 == 0,
                    false,
                    true,
                    None,
                )
            })
            .collect();
        let state = with(true, true, rows);
        let theme = Theme::dark();
        for height in [0.0, 120.0, 200.0, 300.0, 420.0, 560.0, 4000.0] {
            let max = (760.0, height);
            let items = shown(&state, &theme, max).expect("items");
            let used: f32 = items
                .iter()
                .map(|item| rows::Tall::height(item, &theme))
                .sum();
            assert!(used <= (height - crate::island::view::chrome_height(&theme)).max(0.0));
            let (_, wanted) = wants(&state, max);
            assert!(wanted <= height.max(PAGE_SIZE.1), "{height}: {wanted}");
            let devices = items
                .iter()
                .filter(|item| matches!(item, Item::Row(l) if l.tag.starts_with("bt:")))
                .count();
            assert!(devices <= celestina_shell::connectivity::MAX_ROWS);
        }
    }
}
