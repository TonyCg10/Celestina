//! The Network page (CEL-I-024, assembled by CEL-I-025): the Wi-Fi and
//! airplane buttons of its header with the line that says why one is held or
//! what failed, the captive-portal notice while a login page stands in
//! the way, the section "connected" (active links and VPNs), the section
//! "available" (what can be joined, with its scan control), the hidden-network
//! row and the row that opens the full editor.
//!
//! A click or Enter on a network row (Wi-Fi, wired or VPN) never sends a
//! connectivity action: it opens the row's step ([`super::steps::opens`]).
//! That is the password step for an unsaved passphrase network, or one whose
//! saved password failed with no secret agent registered, and the row's card
//! for every other row; the card's buttons send the action. A row's trailing
//! is its state word (a VPN's too: it has no switch). An unsaved enterprise or
//! WEP network, or an unsaved wired one, has no button to offer: it opens
//! nothing and says `En ajustes avanzados`. The row lines still carry an action, but only so the row is
//! live: it is the first button of the step, and [`action_for`] never
//! returns it. [`action_for`] answers only for the switches, the scan
//! control and the advanced-settings row; the hidden-network row opens its
//! step too. While NetworkManager is absent the page shows only that, and
//! nothing else is drawn or clickable.

use celestina_app::controls::ToggleGlyph;
use celestina_paint::{Role, Theme};
use celestina_shell::connectivity::{
    validate, Action, Connectivity, Editor, Failure, NetKind, NetRow, NetSection, NetSecurity,
    NetState, Section,
};
use celestina_ui::{view, Key, View};

use super::{
    note_list,
    rows::{self, apply_status, Aside, Glyph, Item, Line, Notice, Switch, Trailing},
    steps::{self, DetailParts, SheetStep},
    PageCx, PageView,
};
use crate::{
    connectivity::state::{ConnectivityState, RowStatus},
    copy,
    island::{
        header::{self, Round, RoundGlyph},
        state::PAGE_SIZE,
    },
};

/// The Network page.
#[derive(Clone, Copy, Debug)]
pub struct Network;

/// The Wi-Fi button.
#[must_use]
pub fn wifi_key() -> Key {
    Key::named("net-wifi")
}

/// The airplane-mode button.
#[must_use]
pub fn airplane_key() -> Key {
    Key::named("net-airplane")
}

/// The captive-portal notice's control.
#[must_use]
pub fn portal_key() -> Key {
    Key::named("net-portal")
}

/// The "available" label's scan control.
#[must_use]
pub fn scan_key() -> Key {
    Key::named("net-scan")
}

/// The hidden-network row.
#[must_use]
pub fn hidden_key() -> Key {
    Key::named("net-hidden")
}

/// The advanced-settings row, which opens the editing program.
#[must_use]
pub fn edit_key() -> Key {
    Key::named("net-edit")
}

/// The row of network `id`.
#[must_use]
pub fn row_key(id: &str) -> Key {
    Key::named(&format!("net:{id}"))
}

fn glyph(row: &NetRow) -> Glyph {
    match row.kind() {
        NetKind::Wifi => Glyph::Bars(row.signal()),
        NetKind::Ethernet => Glyph::Icon("link"),
        NetKind::Vpn => Glyph::Icon("cloud"),
    }
}

/// The word that says what `row` is: its kind, or a Wi-Fi network's security.
pub(super) fn kind_word(row: &NetRow) -> &'static str {
    match (row.kind(), row.security()) {
        (NetKind::Ethernet, _) => copy::NET_WIRED,
        (NetKind::Vpn, _) => copy::NET_VPN,
        (NetKind::Wifi, NetSecurity::Open) => copy::NET_OPEN,
        (NetKind::Wifi, NetSecurity::Passphrase) => copy::NET_PASSPHRASE,
        (NetKind::Wifi, NetSecurity::Enterprise) => copy::NET_ENTERPRISE,
        (NetKind::Wifi, NetSecurity::Wep) => copy::NET_WEP,
    }
}

/// Whether `row` takes a typed password before it can be joined: a
/// passphrase network that is not saved, or whose saved password failed while
/// the shell's secret agent is not registered (registered, NetworkManager
/// asks the agent and the row joins plainly). `Some(true)` when the last
/// attempt was refused for its password.
pub(super) fn password_step(state: &ConnectivityState, row: &NetRow) -> Option<bool> {
    if row.kind() != NetKind::Wifi
        || row.security() != NetSecurity::Passphrase
        || row.state() != NetState::Disconnected
    {
        return None;
    }
    let status = state.net_status(row.id());
    // A row waiting for the system opens nothing.
    if status == RowStatus::Pending || (row.known() && state.agent_asks()) {
        return None;
    }
    let failed = matches!(
        status,
        RowStatus::Failed(Failure::WrongSecret | Failure::NeedsSecret)
    );
    (!row.known() || failed).then_some(status == RowStatus::Failed(Failure::WrongSecret))
}

/// The action that keeps the row of `row` live: the first button of the step
/// the row opens (what that button would send), `None` when the row opens
/// nothing. The page does not send it; see [`action_for`].
fn live_action(state: &ConnectivityState, row: &NetRow) -> Option<Action> {
    let id = row.id().clone();
    match steps::step_of_row(state, row)? {
        SheetStep::Password { .. } => Some(Action::JoinSecret(id)),
        _ => {
            let parts = DetailParts::of_row(state, row);
            Some(if parts.leave {
                Action::Leave(id)
            } else if parts.join {
                Action::Join(id)
            } else if let Some(active) = parts.vpn {
                Action::SetVpn(id, !active)
            } else {
                Action::Forget(id)
            })
        }
    }
}

/// Whether the page draws `action` without asking the shell for it: the
/// step it opens sends it.
fn opens_a_step(action: &Action) -> bool {
    matches!(action, Action::JoinHidden)
}

/// The line of `row`, as the list and a step's head draw it.
pub(super) fn net_line(state: &ConnectivityState, section: &NetSection, row: &NetRow) -> Line {
    let key = row_key(row.id().as_str());
    let address = row.address().map(|a| a.to_string());
    let opens = live_action(state, row);
    let behind_portal =
        row.kind() == NetKind::Wifi && section.connectivity() == Connectivity::Portal;
    let (word, role) = match (row.state(), row.known(), opens.is_some()) {
        (NetState::Connected, _, _) if behind_portal => (copy::NET_NO_INTERNET, Role::TextLo),
        (NetState::Connected, _, _) => (copy::NET_CONNECTED, Role::Accent),
        (NetState::Connecting, _, _) => (copy::NET_CONNECTING, Role::TextLo),
        (NetState::Disconnected, _, _) if row.kind() == NetKind::Vpn => {
            (copy::NET_DISCONNECTED_VPN, Role::TextLo)
        }
        (NetState::Disconnected, true, _) => (copy::NET_SAVED, Role::TextLo),
        (NetState::Disconnected, false, true) => ("", Role::TextLo),
        (NetState::Disconnected, false, false) => (copy::NET_ADVANCED_ONLY, Role::TextFaint),
    };
    let trailing = if word.is_empty() {
        Trailing::Nothing
    } else {
        Trailing::Text(word.to_owned(), role)
    };
    let mut line = Line {
        key,
        tag: format!("net:{}", row.id().as_str()),
        glyph: glyph(row),
        tint: if row.state() == NetState::Disconnected {
            Role::TextHi
        } else {
            Role::Accent
        },
        title: if row.name().is_empty() {
            copy::NET_UNNAMED.to_owned()
        } else {
            row.name().to_owned()
        },
        title_role: if opens.is_some() || row.state().is_active() {
            Role::TextHi
        } else {
            Role::TextLo
        },
        detail: Some(copy::net_detail(kind_word(row), address.as_deref())),
        trailing,
        action: None,
        note: None,
    };
    apply_status(&mut line, state.net_status(row.id()));
    // `opens` is None while the row waits for the system.
    line.action = opens;
    line
}

/// The Wi-Fi switch of `section`.
fn wifi_switch(state: &ConnectivityState, section: &NetSection) -> Switch {
    let airplane = section.airplane();
    let on = section.wifi_enabled() && !airplane;
    let blocked = section.wifi_hardware_blocked() && !section.wifi_enabled();
    let asked = Action::SetWifiEnabled(!section.wifi_enabled());
    let allowed = !airplane && validate(&asked, &state.inventory()).is_ok();
    let why = if airplane {
        Some(copy::NET_AIRPLANE_WIFI)
    } else {
        blocked.then_some(copy::NET_WIFI_BLOCKED)
    };
    Switch::new(on, asked, allowed, why, state.wifi_status())
}

/// The airplane-mode switch of `section`: the Network and Bluetooth headers
/// both show it.
pub(super) fn airplane_switch(state: &ConnectivityState, section: &NetSection) -> Switch {
    let on = section.airplane();
    Switch::new(
        on,
        Action::SetAirplane(!on),
        true,
        None,
        state.airplane_status(),
    )
}

/// The header button of the airplane switch.
pub(super) fn airplane_button(switch: &Switch) -> Round {
    switch.button(
        airplane_key(),
        copy::NET_AIRPLANE,
        RoundGlyph::Icon("plane"),
    )
}

/// The notice for a captive portal: only while NetworkManager says so and
/// has a page to open.
fn portal_notice(section: &NetSection) -> Option<Notice> {
    let has_page = section.portal_uri().is_some_and(|uri| !uri.is_empty());
    (section.connectivity() == Connectivity::Portal && has_page).then(|| Notice {
        tag: "net-portal".to_owned(),
        key: portal_key(),
        icon: "globe",
        title: copy::NET_PORTAL_TITLE.to_owned(),
        detail: copy::NET_PORTAL_DETAIL.to_owned(),
        button: copy::NET_PORTAL_OPEN.to_owned(),
    })
}

fn hidden_line(state: &ConnectivityState) -> Line {
    let asked = Action::JoinHidden;
    let allowed = validate(&asked, &state.inventory()).is_ok();
    Line {
        key: hidden_key(),
        tag: "net-hidden".to_owned(),
        glyph: Glyph::Icon("plus"),
        tint: Role::TextHi,
        title: copy::NET_HIDDEN.to_owned(),
        title_role: Role::TextHi,
        detail: None,
        trailing: Trailing::Nothing,
        action: allowed.then_some(asked),
        note: None,
    }
}

fn edit_line(state: &ConnectivityState) -> Line {
    let mut line = Line {
        key: edit_key(),
        tag: "net-edit".to_owned(),
        glyph: Glyph::Icon("settings"),
        tint: Role::TextHi,
        title: copy::NET_ADVANCED.to_owned(),
        title_role: Role::TextHi,
        detail: Some(copy::NET_ADVANCED_DETAIL.to_owned()),
        trailing: Trailing::Nothing,
        action: Some(Action::OpenEditor(Editor::Network)),
        note: None,
    };
    if state.editor_missing(Editor::Network) {
        line.note = Some((copy::EDITOR_NETWORK_MISSING.to_owned(), Role::Danger));
    }
    line
}

/// The scan control, or the word that says a scan runs.
fn scan_aside(state: &ConnectivityState, section: &NetSection) -> Aside {
    if section.scanning() {
        return Aside::Text(copy::NET_SEARCHING.to_owned());
    }
    let asked = Action::Scan(Section::Network);
    let allowed = validate(&asked, &state.inventory()).is_ok();
    Aside::Control {
        key: scan_key(),
        icon: "view-refresh",
        label: copy::NET_SCAN,
        action: allowed.then_some(asked),
    }
}

/// The items the page draws for `state` on a surface of `max_size`; `None`
/// while NetworkManager is absent.
fn shown(state: &ConnectivityState, theme: &Theme, max_size: (f32, f32)) -> Option<Vec<Item>> {
    let section = state.network().ready().copied()?;
    let off = !section.wifi_enabled() || section.airplane();
    let mut top: Vec<Item> =
        rows::switch_note(&[wifi_switch(state, section), airplane_switch(state, section)])
            .into_iter()
            .collect();
    top.extend(portal_notice(section).map(Item::Notice));
    // The active links and every VPN; a radio that is off hides its networks.
    let in_use = |row: &&NetRow| {
        (row.kind() == NetKind::Vpn || row.state() == NetState::Connected)
            && !(off && row.kind() == NetKind::Wifi)
    };
    let used: Vec<Item> = section
        .rows()
        .iter()
        .filter(in_use)
        .map(|row| Item::Row(net_line(state, section, row)))
        .collect();
    let mut body = Vec::new();
    if !used.is_empty() {
        body.push(rows::label(
            "net-label-used",
            copy::NET_SECTION_CONNECTED,
            Aside::Nothing,
        ));
        body.extend(used);
    }
    let mut bottom = Vec::new();
    if off {
        let text = if section.airplane() {
            copy::NET_AIRPLANE_ON
        } else {
            copy::NET_WIFI_OFF
        };
        body.push(Item::Row(Line::text("net-empty", text, Role::TextLo)));
    } else {
        body.push(rows::label(
            "net-label-free",
            copy::NET_SECTION_AVAILABLE,
            scan_aside(state, section),
        ));
        let free: Vec<Item> = section
            .rows()
            .iter()
            .filter(|row| !in_use(row))
            .map(|row| Item::Row(net_line(state, section, row)))
            .collect();
        if free.is_empty() {
            body.push(Item::Row(Line::text(
                "net-empty",
                copy::NET_EMPTY,
                Role::TextLo,
            )));
        }
        body.extend(free);
        bottom.push(Item::Row(hidden_line(state)));
    }
    bottom.push(Item::Row(edit_line(state)));
    Some(rows::fit(theme, max_size, top, body, bottom))
}

/// Whether `key` is the captive-portal notice's control and the page draws
/// the notice for `state` now. The Island asks the app to open the page
/// only then; the page to open is never read from a view.
#[must_use]
pub fn opens_portal(
    state: &ConnectivityState,
    theme: &Theme,
    max_size: (f32, f32),
    key: Key,
) -> bool {
    key == portal_key()
        && shown(state, theme, max_size).is_some_and(|items| {
            items
                .iter()
                .any(|item| matches!(item, Item::Notice(notice) if notice.key == key))
        })
}

/// What a click or Enter on the node `key` asks of the shell: the switches,
/// the scan control and the advanced-settings row, each only when the shell
/// would accept the request. A network row and the hidden-network row ask
/// nothing here: they open a step ([`steps::opens`]).
#[must_use]
pub fn action_for(
    state: &ConnectivityState,
    theme: &Theme,
    max_size: (f32, f32),
    key: Key,
) -> Option<Action> {
    let section = state.network().ready().copied()?;
    if section
        .rows()
        .iter()
        .any(|row| row_key(row.id().as_str()) == key)
    {
        return None;
    }
    if key == wifi_key() {
        return wifi_switch(state, section).action;
    }
    if key == airplane_key() {
        return airplane_switch(state, section).action;
    }
    shown(state, theme, max_size)?
        .iter()
        .find_map(|item| item.action_of(key))
        .filter(|action| !opens_a_step(action))
}

impl PageView for Network {
    fn icon(&self) -> &'static str {
        "wifi"
    }

    fn title(&self) -> &str {
        copy::PAGE_NETWORK
    }

    fn view(&self, cx: &PageCx<'_>) -> View {
        if let Some(model) = &cx.step {
            // A step whose row vanished draws the list: the Island leaves
            // it at the same change of state.
            if let Some(content) = steps::view_with(cx.theme, cx.controls, cx.connectivity, model) {
                return view::col(Key::named("network")).child(content);
            }
        }
        let content = match shown(cx.connectivity, cx.theme, cx.max_size) {
            Some(items) => {
                rows::items_list(cx.theme, Key::named("network-rows"), cx.controls, &items)
            }
            None => note_list(cx.theme, Key::named("network-rows"), copy::NET_UNAVAILABLE),
        };
        view::col(Key::named("network")).child(content)
    }

    fn header(&self, cx: &PageCx<'_>) -> Option<View> {
        let section = cx.connectivity.network().ready().copied()?;
        let wifi = wifi_switch(cx.connectivity, section);
        let airplane = airplane_switch(cx.connectivity, section);
        let buttons = vec![
            wifi.button(
                wifi_key(),
                copy::NET_WIFI,
                RoundGlyph::Toggle(ToggleGlyph::Wifi, wifi.on),
            ),
            airplane_button(&airplane),
        ];
        header::bar(cx.theme, cx.controls, buttons)
    }

    /// The default size, taller when the rows need it, up to the surface. A
    /// step keeps the default.
    fn wants(&self, cx: &PageCx<'_>) -> (f32, f32) {
        match shown(cx.connectivity, cx.theme, cx.max_size) {
            Some(items) if cx.step.is_none() => {
                (PAGE_SIZE.0, PAGE_SIZE.1.max(rows::needed(cx.theme, &items)))
            }
            _ => PAGE_SIZE,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use celestina_shell::connectivity::{Expected, NetDraft, Resolution, RowId, Service};
    use celestina_ui::ViewKind;
    use taffy::Dimension;

    use super::*;
    use crate::{
        connectivity::{
            state::{sample, RowStatus},
            ConnectivityEvent,
        },
        island::pages::{
            steps::{self, SheetStep, StepAsk, StepFocus, StepModel},
            wants_of, NameOwner,
        },
        polkit::view::{self as polkit, CardModel, Focus, Phase},
    };

    const BIG: (f32, f32) = (760.0, 900.0);

    fn cx<'a>(
        state: &'a ConnectivityState,
        theme: &'a Theme,
        owners: &'a NameOwner,
        max: (f32, f32),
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
            clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,
            connectivity: state,
            phone: &celestina_shell::phone::PhoneState::Absent,
            media: &crate::island::pages::media::NO_MEDIA,
            // A step as the Island opens it: nothing typed, the keyboard in
            // its first field.
            step: step.map(|step| StepModel {
                step,
                focus: StepFocus::Field(0),
                secret: celestina_ui::SecretFieldState::Empty,
                name: "",
                detail: DetailParts::of(state, step),
                device: steps::DeviceParts::default(),
            }),
            live: crate::island::pages::live::nothing(),
        }
    }

    fn page_with(state: &ConnectivityState, max: (f32, f32), step: Option<&SheetStep>) -> View {
        let owners = NameOwner::default();
        crate::island::pages::at_rest(&Theme::dark(), |controls| {
            Network.view(&cx(state, &Theme::dark(), &owners, max, step, controls))
        })
    }

    fn page(state: &ConnectivityState, max: (f32, f32)) -> View {
        page_with(state, max, None)
    }

    fn head(state: &ConnectivityState) -> View {
        let owners = NameOwner::default();
        crate::island::pages::at_rest(&Theme::dark(), |controls| {
            Network
                .header(&cx(state, &Theme::dark(), &owners, BIG, None, controls))
                .expect("header buttons")
        })
    }

    fn wants(state: &ConnectivityState, max: (f32, f32)) -> (f32, f32) {
        let owners = NameOwner::default();
        crate::island::pages::at_rest(&Theme::dark(), |controls| {
            Network.wants(&cx(state, &Theme::dark(), &owners, max, None, controls))
        })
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

    fn id(raw: &str) -> RowId {
        sample::id(raw)
    }

    fn net(
        raw: &str,
        kind: NetKind,
        name: &str,
        state: NetState,
        security: NetSecurity,
        known: bool,
        signal: u8,
    ) -> NetRow {
        NetRow::new(NetDraft {
            id: raw,
            kind,
            name,
            state,
            signal,
            security,
            known,
            address: (state == NetState::Connected)
                .then_some(std::net::Ipv4Addr::new(192, 168, 1, 20)),
        })
        .expect("fixture row")
    }

    /// The preview's rows: an active Wi-Fi, a wired link, a VPN, a saved
    /// network, an unsaved protected one, an open one and an enterprise one.
    fn rows() -> Vec<NetRow> {
        use NetKind::{Ethernet, Vpn, Wifi};
        use NetSecurity::{Enterprise, Open, Passphrase};
        use NetState::{Connected, Disconnected};
        vec![
            net("home", Wifi, "Home5G", Connected, Passphrase, true, 90),
            net("wired", Ethernet, "Wired 1", Connected, Open, true, 100),
            net("vpn", Vpn, "Office VPN", Disconnected, Open, true, 100),
            net("cafe", Wifi, "Cafe", Disconnected, Passphrase, true, 70),
            net(
                "neigh",
                Wifi,
                "Neighbours",
                Disconnected,
                Passphrase,
                false,
                60,
            ),
            net("lib", Wifi, "Library", Disconnected, Open, false, 40),
            net(
                "campus",
                Wifi,
                "Campus",
                Disconnected,
                Enterprise,
                false,
                35,
            ),
        ]
    }

    fn with(section: NetSection) -> ConnectivityState {
        let mut state = ConnectivityState::default();
        state.apply(&ConnectivityEvent::Network(Service::Ready(section)));
        state
    }

    fn preview() -> ConnectivityState {
        with(NetSection::new(true, false, rows()))
    }

    #[test]
    fn an_absent_service_shows_its_explanation_and_nothing_to_click() {
        let state = ConnectivityState::default();
        let v = page(&state, BIG);
        assert_eq!(texts(&v), [copy::NET_UNAVAILABLE]);
        assert!(nodes(&v).iter().all(|n| !n.interactive && !n.focusable));
        assert_eq!(act(&state, wifi_key()), None);
        assert_eq!(act(&state, edit_key()), None);
        assert_eq!(wants_of(&Network, None, BIG), PAGE_SIZE);
    }

    #[test]
    fn connected_lists_both_sections_and_what_each_row_does() {
        let state = preview();
        let v = page(&state, BIG);
        for expected in [
            &copy::NET_SECTION_CONNECTED.to_uppercase(),
            &copy::NET_SECTION_AVAILABLE.to_uppercase(),
            "Home5G",
            copy::NET_CONNECTED,
            "Wired 1",
            "Office VPN",
            copy::NET_DISCONNECTED_VPN,
            "Cafe",
            copy::NET_SAVED,
            "Neighbours",
            "Library",
            "Campus",
            copy::NET_ADVANCED_ONLY,
            copy::NET_HIDDEN,
            copy::NET_ADVANCED,
            copy::NET_ADVANCED_DETAIL,
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        assert!(!shows(&v, copy::NET_PORTAL_TITLE));
        assert!(!shows(&v, copy::NET_SEARCHING));
        assert!(texts(&v).iter().any(|t| t.contains("192.168.1.20")));
        assert_eq!(live(&head(&state)), [wifi_key(), airplane_key()].into());
        let want: HashSet<Key> = [
            scan_key(),
            hidden_key(),
            edit_key(),
            row_key("home"),
            row_key("wired"),
            row_key("vpn"),
            row_key("cafe"),
            row_key("neigh"),
            row_key("lib"),
        ]
        .into();
        assert_eq!(live(&v), want, "only the enterprise row is inert");
        assert!(
            find(&v, Key::named("net:vpn:switch")).is_none(),
            "no switch"
        );
        let (w, h) = wants(&state, BIG);
        assert_eq!(w, PAGE_SIZE.0);
        let items = shown(&state, &Theme::dark(), BIG).expect("items");
        assert_eq!(h, PAGE_SIZE.1.max(rows::needed(&Theme::dark(), &items)));
    }

    #[test]
    fn wifi_and_airplane_are_header_buttons_and_no_longer_rows() {
        let state = preview();
        let (v, h) = (page(&state, BIG), head(&state));
        for name in [copy::NET_WIFI, copy::NET_AIRPLANE] {
            assert!(find(&h, Key::named(&format!("header-glyph:{name}"))).is_some());
        }
        for key in [wifi_key(), airplane_key()] {
            assert!(find(&v, key).is_none());
            assert!(find(&h, key).is_some_and(|n| n.interactive && n.focusable));
        }
    }

    #[test]
    fn no_network_row_asks_for_an_action_and_the_controls_still_do() {
        let state = preview();
        for row in ["home", "wired", "vpn", "cafe", "neigh", "lib", "campus"] {
            assert_eq!(act(&state, row_key(row)), None, "{row}");
        }
        assert_eq!(act(&state, hidden_key()), None);
        assert_eq!(act(&state, wifi_key()), Some(Action::SetWifiEnabled(false)));
        assert_eq!(act(&state, airplane_key()), Some(Action::SetAirplane(true)));
        assert_eq!(
            act(&state, scan_key()),
            Some(Action::Scan(Section::Network))
        );
        assert_eq!(
            act(&state, edit_key()),
            Some(Action::OpenEditor(Editor::Network))
        );
        assert_eq!(act(&state, Key::named("nowhere")), None);
    }

    #[test]
    fn a_row_opens_its_card_or_its_password_step_and_the_enterprise_row_nothing() {
        let state = preview();
        assert_eq!(
            steps::opens(&state, row_key("neigh")),
            Some(SheetStep::Password {
                row: id("neigh"),
                wrong: false
            })
        );
        assert_eq!(steps::opens(&state, hidden_key()), Some(SheetStep::Hidden));
        for row in ["home", "wired", "vpn", "cafe", "lib"] {
            assert_eq!(
                steps::opens(&state, row_key(row)),
                Some(SheetStep::NetDetail(id(row))),
                "{row}"
            );
        }
        assert_eq!(steps::opens(&state, row_key("campus")), None);
        assert_eq!(steps::opens(&state, row_key("nowhere")), None);
        assert_eq!(steps::opens(&state, wifi_key()), None);
    }

    #[test]
    fn a_saved_enterprise_row_opens_a_card_that_only_forgets_and_an_unsaved_wired_one_nothing() {
        use NetSecurity::{Enterprise, Open};
        use NetState::Disconnected;
        let list = vec![
            net(
                "work",
                NetKind::Wifi,
                "Work",
                Disconnected,
                Enterprise,
                true,
                50,
            ),
            net(
                "cable",
                NetKind::Ethernet,
                "Cable",
                Disconnected,
                Open,
                false,
                100,
            ),
        ];
        let state = with(NetSection::new(true, false, list));
        let step = SheetStep::NetDetail(id("work"));
        assert_eq!(steps::opens(&state, row_key("work")), Some(step.clone()));
        assert_eq!(
            steps::DetailParts::of(&state, &step),
            steps::DetailParts {
                forget: true,
                ..steps::DetailParts::default()
            }
        );
        assert_eq!(steps::opens(&state, row_key("cable")), None);
        assert!(!live(&page(&state, BIG)).contains(&row_key("cable")));
    }

    #[test]
    fn searching_says_so_instead_of_offering_the_scan() {
        let state = with(NetSection::new(true, false, rows()).with_scanning(true));
        let v = page(&state, BIG);
        assert!(shows(&v, copy::NET_SEARCHING));
        assert!(find(&v, scan_key()).is_none());
        assert_eq!(act(&state, scan_key()), None);
    }

    #[test]
    fn connecting_shows_its_word_on_the_row() {
        let mut list = rows();
        list.push(net(
            "joining",
            NetKind::Wifi,
            "Joining",
            NetState::Connecting,
            NetSecurity::Passphrase,
            true,
            50,
        ));
        let state = with(NetSection::new(true, false, list));
        assert!(shows(&page(&state, BIG), copy::NET_CONNECTING));
    }

    #[test]
    fn the_password_step_asks_and_a_refused_password_says_so() {
        let state = preview();
        let ask = SheetStep::Password {
            row: id("neigh"),
            wrong: false,
        };
        let v = page_with(&state, BIG, Some(&ask));
        for expected in [
            "Neighbours",
            copy::NET_PASSPHRASE,
            copy::STEP_SECRET_PROMPT,
            copy::POLKIT_CANCEL,
            copy::STEP_CONNECT,
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        assert!(!shows(&v, copy::STEP_WRONG_SECRET));
        assert!(find(&v, row_key("cafe")).is_none(), "the list is not drawn");
        // Nothing typed: the button that sends is dim and takes nothing.
        let want: HashSet<Key> = [steps::field_key(0), steps::secondary_key()].into();
        assert_eq!(live(&v), want);
        let wrong = SheetStep::Password {
            row: id("neigh"),
            wrong: true,
        };
        assert!(shows(
            &page_with(&state, BIG, Some(&wrong)),
            copy::STEP_WRONG_SECRET
        ));
    }

    #[test]
    fn a_saved_row_whose_password_failed_opens_the_step_with_the_reason() {
        let mut state = preview();
        state.apply(&ConnectivityEvent::Resolved(Resolution::Failed(
            Expected::NetActive {
                id: id("cafe"),
                active: true,
            },
            Failure::WrongSecret,
        )));
        assert_eq!(
            steps::opens(&state, row_key("cafe")),
            Some(SheetStep::Password {
                row: id("cafe"),
                wrong: true
            })
        );
        assert_eq!(act(&state, row_key("cafe")), None);
        assert!(shows(&page(&state, BIG), copy::FAIL_WRONG_SECRET));
        // The same for a saved password NetworkManager no longer holds.
        state.apply(&ConnectivityEvent::Resolved(Resolution::Failed(
            Expected::NetActive {
                id: id("cafe"),
                active: true,
            },
            Failure::NeedsSecret,
        )));
        assert_eq!(
            steps::opens(&state, row_key("cafe")),
            Some(SheetStep::Password {
                row: id("cafe"),
                wrong: false
            })
        );
        assert_eq!(act(&state, row_key("cafe")), None);
    }

    #[test]
    fn the_hidden_step_asks_a_name_and_a_password() {
        let state = preview();
        let step = SheetStep::Hidden;
        let v = page_with(&state, BIG, Some(&step));
        for expected in [
            copy::STEP_HIDDEN_NAME,
            copy::STEP_HIDDEN_SECRET,
            copy::STEP_CONNECT,
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        // No name typed: the button that sends is dim and takes nothing.
        let want: HashSet<Key> = [
            steps::field_key(0),
            steps::field_key(1),
            steps::secondary_key(),
        ]
        .into();
        assert_eq!(live(&v), want);
    }

    /// The card of `row` in the preview state, with the model the Island
    /// builds for it.
    fn card_of<'a>(
        state: &ConnectivityState,
        step: &'a SheetStep,
        focus: steps::StepFocus,
    ) -> steps::StepModel<'a> {
        steps::StepModel {
            step,
            focus,
            secret: celestina_ui::SecretFieldState::Empty,
            name: "",
            detail: steps::DetailParts::of(state, step),
            device: steps::DeviceParts::default(),
        }
    }

    fn card(state: &ConnectivityState, row: &str) -> View {
        let step = SheetStep::NetDetail(id(row));
        let model = card_of(state, &step, steps::StepFocus::Back);
        steps::view(&Theme::dark(), state, &model).expect("a card")
    }

    fn primary_asks(state: &ConnectivityState, row: &str) -> Option<StepAsk> {
        let step = SheetStep::NetDetail(id(row));
        steps::ask_for(
            &card_of(state, &step, steps::StepFocus::Back),
            steps::primary_key(),
        )
    }

    fn secondary_asks(state: &ConnectivityState, row: &str) -> Option<StepAsk> {
        let step = SheetStep::NetDetail(id(row));
        steps::ask_for(
            &card_of(state, &step, steps::StepFocus::Back),
            steps::secondary_key(),
        )
    }

    #[test]
    fn a_connected_wifi_card_shows_its_facts_and_leaves_or_forgets() {
        let state = preview();
        let step = SheetStep::NetDetail(id("home"));
        let v = page_with(&state, BIG, Some(&step));
        for expected in [
            copy::STEP_DETAIL_STATE,
            copy::NET_CONNECTED,
            copy::STEP_DETAIL_SECURITY,
            copy::NET_PASSPHRASE,
            copy::STEP_DETAIL_SIGNAL,
            copy::STEP_SIGNAL_VERY_GOOD,
            copy::STEP_DETAIL_ADDRESS,
            "192.168.1.20",
            copy::STEP_FORGET,
            copy::STEP_DISCONNECT,
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        assert!(!shows(&v, copy::STEP_CONNECT));
        let want: HashSet<Key> = [steps::primary_key(), steps::secondary_key()].into();
        assert_eq!(live(&v), want);
        assert_eq!(
            primary_asks(&state, "home"),
            Some(StepAsk::Leave(id("home")))
        );
        assert_eq!(
            secondary_asks(&state, "home"),
            Some(StepAsk::Forget(id("home")))
        );
    }

    #[test]
    fn a_saved_wifi_card_joins_or_forgets_and_has_no_address() {
        let state = preview();
        let v = card(&state, "cafe");
        for expected in [
            copy::NET_SAVED,
            copy::NET_PASSPHRASE,
            copy::STEP_SIGNAL_GOOD,
            copy::STEP_CONNECT,
            copy::STEP_FORGET,
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        assert!(!shows(&v, copy::STEP_DETAIL_ADDRESS));
        assert!(!shows(&v, copy::STEP_DISCONNECT));
        assert_eq!(
            primary_asks(&state, "cafe"),
            Some(StepAsk::Join(id("cafe")))
        );
        assert_eq!(
            secondary_asks(&state, "cafe"),
            Some(StepAsk::Forget(id("cafe")))
        );
    }

    #[test]
    fn an_open_unsaved_wifi_card_warns_and_only_joins() {
        let state = preview();
        let v = card(&state, "lib");
        for expected in [
            copy::STEP_STATE_IN_RANGE,
            copy::STEP_OPEN_WARNING,
            copy::STEP_SIGNAL_FAIR,
            copy::STEP_CONNECT,
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        assert!(!shows(&v, copy::STEP_FORGET));
        assert_eq!(live(&v), [steps::primary_key()].into());
        assert_eq!(primary_asks(&state, "lib"), Some(StepAsk::Join(id("lib"))));
        assert_eq!(secondary_asks(&state, "lib"), None);
    }

    #[test]
    fn a_wired_card_has_no_signal_and_no_forget() {
        let state = preview();
        let v = card(&state, "wired");
        assert!(!shows(&v, copy::STEP_DETAIL_SIGNAL));
        assert!(!shows(&v, copy::STEP_DETAIL_SECURITY));
        assert!(!shows(&v, copy::STEP_FORGET));
        assert!(shows(&v, copy::STEP_DISCONNECT));
        assert!(shows(&v, copy::STEP_DETAIL_ADDRESS));
        assert_eq!(
            primary_asks(&state, "wired"),
            Some(StepAsk::Leave(id("wired")))
        );
        assert_eq!(secondary_asks(&state, "wired"), None);
        // A saved wired link that is down offers to connect.
        let list = vec![net(
            "cable",
            NetKind::Ethernet,
            "Cable",
            NetState::Disconnected,
            NetSecurity::Open,
            true,
            100,
        )];
        let down = with(NetSection::new(true, false, list));
        assert_eq!(
            primary_asks(&down, "cable"),
            Some(StepAsk::Join(id("cable")))
        );
        assert_eq!(secondary_asks(&down, "cable"), None);
    }

    #[test]
    fn a_vpn_card_switches_it_and_forgets_it_only_when_the_domain_allows() {
        let state = preview();
        let v = card(&state, "vpn");
        for expected in [
            copy::NET_DISCONNECTED_VPN,
            copy::STEP_DETAIL_TYPE,
            copy::NET_VPN,
            copy::STEP_CONNECT,
            copy::STEP_FORGET_VPN,
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        assert!(!shows(&v, copy::STEP_DETAIL_SIGNAL));
        assert_eq!(
            primary_asks(&state, "vpn"),
            Some(StepAsk::SetVpn(id("vpn"), true))
        );
        assert_eq!(
            secondary_asks(&state, "vpn"),
            Some(StepAsk::Forget(id("vpn")))
        );
        let mut list = rows();
        list[2] = net(
            "vpn",
            NetKind::Vpn,
            "Office VPN",
            NetState::Connected,
            NetSecurity::Open,
            false,
            100,
        );
        let on = with(NetSection::new(true, false, list));
        let v = card(&on, "vpn");
        assert!(shows(&v, copy::NET_CONNECTED));
        assert!(shows(&v, copy::STEP_DISCONNECT));
        assert!(
            !shows(&v, copy::STEP_FORGET_VPN),
            "an unsaved VPN: no forget"
        );
        assert_eq!(
            primary_asks(&on, "vpn"),
            Some(StepAsk::SetVpn(id("vpn"), false))
        );
        assert_eq!(secondary_asks(&on, "vpn"), None);
    }

    #[test]
    fn a_vpn_row_has_no_switch_and_says_its_state() {
        let state = preview();
        let v = page(&state, BIG);
        assert!(find(&v, Key::named("net:vpn:switch")).is_none());
        let word = find(&v, Key::named("net:vpn:state")).expect("the state word");
        assert!(matches!(
            &word.kind,
            ViewKind::Text { text, .. } if text == copy::NET_DISCONNECTED_VPN
        ));
        assert!(live(&v).contains(&row_key("vpn")));
        assert_eq!(act(&state, row_key("vpn")), None);
    }

    #[test]
    fn the_portal_notice_is_drawn_only_for_a_portal_with_a_page_to_open() {
        let portal = |connectivity, uri: &str| {
            with(
                NetSection::new(true, false, rows())
                    .with_connectivity(connectivity)
                    .with_portal_uri(uri),
            )
        };
        let state = portal(Connectivity::Portal, "http://portal.test/");
        let v = page(&state, BIG);
        for expected in [
            copy::NET_PORTAL_TITLE,
            copy::NET_PORTAL_DETAIL,
            copy::NET_PORTAL_OPEN,
            copy::NET_NO_INTERNET,
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        assert!(live(&v).contains(&portal_key()));
        assert_eq!(act(&state, portal_key()), None, "the Island opens the page");
        for state in [
            portal(Connectivity::Portal, ""),
            portal(Connectivity::Full, "http://portal.test/"),
            portal(Connectivity::Limited, "http://portal.test/"),
        ] {
            assert!(!shows(&page(&state, BIG), copy::NET_PORTAL_TITLE));
        }
        let full = portal(Connectivity::Full, "http://portal.test/");
        assert!(!shows(&page(&full, BIG), copy::NET_NO_INTERNET));
    }

    #[test]
    fn airplane_mode_hides_the_radio_and_keeps_the_cable() {
        let state = with(NetSection::new(true, false, rows()).with_airplane(true));
        let v = page(&state, BIG);
        for expected in [
            copy::NET_AIRPLANE_WIFI,
            copy::NET_AIRPLANE_ON,
            "Wired 1",
            "Office VPN",
        ] {
            assert!(shows(&v, expected), "{expected}: {:?}", texts(&v));
        }
        for gone in ["Home5G", "Cafe", copy::NET_HIDDEN] {
            assert!(!shows(&v, gone), "{gone}");
        }
        assert!(!shows(&v, &copy::NET_SECTION_AVAILABLE.to_uppercase()));
        assert!(!live(&v).contains(&wifi_key()), "the radio switch is held");
        assert_eq!(act(&state, wifi_key()), None);
        assert_eq!(
            act(&state, airplane_key()),
            Some(Action::SetAirplane(false))
        );
    }

    #[test]
    fn wifi_off_says_so_and_the_switch_turns_it_on() {
        let state = with(NetSection::new(false, false, rows()));
        let v = page(&state, BIG);
        assert!(shows(&v, copy::NET_WIFI_OFF));
        assert!(!shows(&v, "Home5G"));
        assert!(!shows(&v, copy::NET_HIDDEN));
        assert_eq!(act(&state, wifi_key()), Some(Action::SetWifiEnabled(true)));
        assert_eq!(steps::opens(&state, hidden_key()), None);
    }

    #[test]
    fn section_labels_are_28_high_or_the_scan_controls_mini_upper_case_and_faint() {
        let state = preview();
        let v = page(&state, BIG);
        let theme = Theme::dark();
        for (tag, word) in [
            ("net-label-used", copy::NET_SECTION_CONNECTED),
            ("net-label-free", copy::NET_SECTION_AVAILABLE),
        ] {
            let row = find(&v, Key::named(&format!("{tag}:label"))).expect("label row");
            // The label with the scan control makes room for its 32 px icon
            // button over the bottom padding.
            let high = if tag == "net-label-free" {
                28.0_f32
                    .max(celestina_tokens::generated::control::ICON_BUTTON_SIZE + theme.spacing.xs)
            } else {
                28.0
            };
            assert_eq!(row.style.size.height, Dimension::length(high), "{tag}");
            let text = find(&v, Key::named(&format!("{tag}:text"))).expect("label text");
            match &text.kind {
                ViewKind::Text { text, style, .. } => {
                    assert_eq!(*text, word.to_uppercase());
                    assert_eq!(style.size, theme.type_scale.mini);
                    assert_eq!(style.role, Role::TextFaint);
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn the_password_field_is_the_polkit_fields_box_and_one_dot_per_character() {
        use crate::polkit::view::field_probe::{self, part};
        let state = preview();
        let theme = Theme::dark();
        let step = SheetStep::Password {
            row: id("neigh"),
            wrong: false,
        };
        let typed = steps::StepModel {
            step: &step,
            focus: steps::StepFocus::Primary,
            secret: celestina_ui::SecretFieldState::HasContent { dots: 5 },
            name: "",
            detail: steps::DetailParts::default(),
            device: steps::DeviceParts::default(),
        };
        let ours = steps::view(&theme, &state, &typed).expect("view");
        let field = find(&ours, steps::field_key(0)).expect("field");
        assert!(field.interactive && field.focusable);
        let card = polkit::card_surface(
            &theme,
            (1280.0, 800.0),
            &CardModel {
                message: "m",
                action_id: "a",
                account: "u",
                pam_prompt: None,
                pam_line: None,
                failure: None,
                field: celestina_ui::SecretFieldState::HasContent { dots: 5 },
                focus: Focus::Field,
                phase: Phase::Asking,
            },
        );
        let plate = find(&ours, part(steps::field_key(0), "plate")).expect("box");
        let theirs = find(&card, part(polkit::field_key(), "plate")).expect("polkit box");
        assert_eq!(plate.kind, theirs.kind);
        assert_eq!(plate.style, theirs.style);
        assert_eq!(
            plate.style.size.height,
            Dimension::length(celestina_tokens::generated::control::FIELD_HEIGHT)
        );
        match plate.kind {
            ViewKind::Box { fill, radius, .. } => {
                assert_eq!(fill, Some(Role::InputFill));
                assert_eq!(radius, celestina_tokens::generated::control::FIELD_RADIUS);
            }
            ref other => panic!("{other:?}"),
        }
        assert_eq!(
            field_probe::dots(&ours, steps::field_key(0)),
            5,
            "one dot per typed character"
        );
        assert_eq!(
            field_probe::shown(&ours, steps::field_key(0)),
            field_probe::shown(&card, polkit::field_key())
        );
        let empty = steps::StepModel {
            secret: celestina_ui::SecretFieldState::Empty,
            ..typed
        };
        let bare = steps::view(&theme, &state, &empty).expect("view");
        assert_eq!(
            field_probe::shown(&bare, steps::field_key(0)).as_deref(),
            Some(""),
            "nothing typed: no dot"
        );
    }

    #[test]
    fn a_step_for_a_row_that_vanished_goes_back() {
        let state = with(NetSection::new(true, false, rows()));
        let theme = Theme::dark();
        for step in [
            SheetStep::Password {
                row: id("gone"),
                wrong: false,
            },
            SheetStep::NetDetail(id("gone")),
        ] {
            let model = steps::StepModel {
                step: &step,
                focus: steps::StepFocus::Primary,
                secret: celestina_ui::SecretFieldState::Empty,
                name: "",
                detail: steps::DetailParts::default(),
                device: steps::DeviceParts::default(),
            };
            assert!(steps::view(&theme, &state, &model).is_none());
            let v = page_with(&state, BIG, Some(&step));
            assert!(
                find(&v, row_key("home")).is_some(),
                "the page draws its list"
            );
        }
    }

    #[test]
    fn steps_answer_their_nodes_and_only_when_ready() {
        let step = SheetStep::Password {
            row: id("neigh"),
            wrong: false,
        };
        let model = |secret| steps::StepModel {
            step: &step,
            focus: steps::StepFocus::Field(0),
            secret,
            name: "",
            detail: steps::DetailParts::default(),
            device: steps::DeviceParts::default(),
        };
        let empty = model(celestina_ui::SecretFieldState::Empty);
        let typed = model(celestina_ui::SecretFieldState::HasContent { dots: 1 });
        assert_eq!(steps::ask_for(&empty, steps::primary_key()), None);
        assert_eq!(
            steps::ask_for(&typed, steps::primary_key()),
            Some(StepAsk::Submit)
        );
        assert_eq!(
            steps::ask_for(&typed, steps::secondary_key()),
            Some(StepAsk::Back)
        );
        assert_eq!(
            steps::ask_for(&typed, steps::back_key()),
            Some(StepAsk::Back)
        );
        assert_eq!(steps::ask_for(&typed, steps::field_key(0)), None);
        assert_eq!(typed.tab(false), steps::StepFocus::Primary);
        assert_eq!(typed.tab(true), steps::StepFocus::Secondary);
        let detail = SheetStep::NetDetail(id("home"));
        let model = steps::StepModel {
            step: &detail,
            focus: steps::StepFocus::Primary,
            secret: celestina_ui::SecretFieldState::Empty,
            name: "",
            detail: steps::DetailParts::of(&preview(), &detail),
            device: steps::DeviceParts::default(),
        };
        assert_eq!(
            steps::ask_for(&model, steps::primary_key()),
            Some(StepAsk::Leave(id("home")))
        );
        assert_eq!(
            steps::ask_for(&model, steps::secondary_key()),
            Some(StepAsk::Forget(id("home")))
        );
        let hidden = SheetStep::Hidden;
        let named = steps::StepModel {
            step: &hidden,
            name: "x",
            ..empty
        };
        let nameless = steps::StepModel {
            step: &hidden,
            ..empty
        };
        assert_eq!(
            steps::ask_for(&named, steps::primary_key()),
            Some(StepAsk::Submit)
        );
        assert_eq!(steps::ask_for(&nameless, steps::primary_key()), None);
    }

    #[test]
    fn the_hidden_step_sends_only_a_name_the_lane_would_take() {
        let hidden = SheetStep::Hidden;
        let ready = |name: &str| {
            let model = steps::StepModel {
                step: &hidden,
                focus: steps::StepFocus::Field(0),
                secret: celestina_ui::SecretFieldState::Empty,
                name,
                detail: steps::DetailParts::default(),
                device: steps::DeviceParts::default(),
            };
            steps::ask_for(&model, steps::primary_key()) == Some(StepAsk::Submit)
        };
        // Spaces are part of a name.
        assert!(ready("Attic") && ready(" guest") && ready("Lab  5G"));
        assert!(ready(&"a".repeat(32)));
        assert!(!ready(""));
        assert!(!ready(&"a".repeat(33)), "longer than a name can be");
        assert!(!ready("At\u{7}tic") && !ready("Attic\u{202e}"));
    }

    #[test]
    fn a_detail_walks_and_answers_only_for_the_buttons_it_draws() {
        let state = preview();
        let theme = Theme::dark();
        // An active saved Wi-Fi, a saved one that is not active, an open
        // unsaved one, a wired link, a VPN that is off.
        for (row, parts) in [
            (
                "home",
                steps::DetailParts {
                    leave: true,
                    forget: true,
                    ..steps::DetailParts::default()
                },
            ),
            (
                "cafe",
                steps::DetailParts {
                    join: true,
                    forget: true,
                    ..steps::DetailParts::default()
                },
            ),
            (
                "lib",
                steps::DetailParts {
                    join: true,
                    ..steps::DetailParts::default()
                },
            ),
            (
                "wired",
                steps::DetailParts {
                    leave: true,
                    ..steps::DetailParts::default()
                },
            ),
            (
                "vpn",
                steps::DetailParts {
                    vpn: Some(false),
                    forget: true,
                    ..steps::DetailParts::default()
                },
            ),
        ] {
            let primary = parts.leave || parts.join || parts.vpn.is_some();
            let forget = parts.forget;
            let step = SheetStep::NetDetail(id(row));
            let model = steps::StepModel {
                step: &step,
                focus: steps::StepFocus::Back,
                secret: celestina_ui::SecretFieldState::Empty,
                name: "",
                detail: steps::DetailParts::of(&state, &step),
                device: steps::DeviceParts::default(),
            };
            assert_eq!(model.detail, parts, "{row}");
            let drawn = live(&steps::view(&theme, &state, &model).expect("view"));
            assert_eq!(drawn.contains(&steps::primary_key()), primary, "{row}");
            assert_eq!(drawn.contains(&steps::secondary_key()), forget, "{row}");
            assert_eq!(
                steps::ask_for(&model, steps::primary_key()).is_some(),
                primary,
                "{row}"
            );
            assert_eq!(
                steps::ask_for(&model, steps::secondary_key()),
                forget.then(|| StepAsk::Forget(id(row))),
                "{row}"
            );
            assert_eq!(
                steps::ask_for(&model, steps::back_key()),
                Some(StepAsk::Back)
            );
            // Tab, either way, walks exactly what is drawn.
            for backwards in [false, true] {
                let mut walked = HashSet::new();
                let mut focus = model.focus;
                for _ in 0..4 {
                    focus = steps::StepModel { focus, ..model }.tab(backwards);
                    walked.insert(steps::focus_key(focus));
                }
                assert_eq!(walked, drawn, "{row}");
            }
        }
        // A row that is gone has no buttons: nothing to walk or to ask.
        let gone = SheetStep::NetDetail(id("nowhere"));
        let model = steps::StepModel {
            step: &gone,
            focus: steps::StepFocus::Back,
            secret: celestina_ui::SecretFieldState::Empty,
            name: "",
            detail: steps::DetailParts::of(&state, &gone),
            device: steps::DeviceParts::default(),
        };
        assert_eq!(model.tab(false), steps::StepFocus::Back);
        assert_eq!(steps::ask_for(&model, steps::primary_key()), None);
        assert_eq!(steps::ask_for(&model, steps::secondary_key()), None);
    }

    #[test]
    fn the_bluetooth_steps_are_not_drawn_here() {
        let state = preview();
        let device =
            celestina_shell::connectivity::BtAddress::parse("AA:BB:CC:DD:EE:01").expect("address");
        let step = SheetStep::Pin(device);
        let model = steps::StepModel {
            step: &step,
            focus: steps::StepFocus::Primary,
            secret: celestina_ui::SecretFieldState::Empty,
            name: "",
            detail: steps::DetailParts::default(),
            device: steps::DeviceParts::default(),
        };
        assert!(steps::view(&Theme::dark(), &state, &model).is_none());
        assert_eq!(steps::ask_for(&model, steps::primary_key()), None);
    }

    #[test]
    fn every_action_the_page_offers_passes_the_domains_validation() {
        let state = preview();
        let items = shown(&state, &Theme::dark(), BIG).expect("items");
        let mut offered = Vec::new();
        for item in &items {
            match item {
                Item::Row(line) => offered.extend(line.action.clone()),
                Item::Label(rows::Label {
                    aside: Aside::Control { action, .. },
                    ..
                }) => {
                    offered.extend(action.clone());
                }
                _ => {}
            }
        }
        // The header's buttons ask through the same `action_for`.
        offered.extend([wifi_key(), airplane_key()].map(|key| act(&state, key).expect("action")));
        assert!(offered.len() >= 10);
        for action in offered {
            assert!(validate(&action, &state.inventory()).is_ok(), "{action:?}");
        }
    }

    /// The domain action a card's answer would send; `None` for an answer
    /// that sends none (back, submit).
    fn sent_by(ask: StepAsk) -> Option<Action> {
        match ask {
            StepAsk::Leave(row) => Some(Action::Leave(row)),
            StepAsk::Forget(row) => Some(Action::Forget(row)),
            StepAsk::Join(row) => Some(Action::Join(row)),
            StepAsk::SetVpn(row, on) => Some(Action::SetVpn(row, on)),
            _ => None,
        }
    }

    #[test]
    fn every_button_a_card_draws_passes_the_domains_validation() {
        let state = preview();
        let mut checked = 0;
        for row in ["home", "wired", "vpn", "cafe", "lib"] {
            for ask in [primary_asks(&state, row), secondary_asks(&state, row)]
                .into_iter()
                .flatten()
            {
                let action = sent_by(ask).expect("a card button sends an action");
                assert!(validate(&action, &state.inventory()).is_ok(), "{action:?}");
                checked += 1;
            }
        }
        assert_eq!(checked, 8);
    }

    #[test]
    fn a_card_the_domain_no_longer_takes_draws_no_button() {
        // The same rows with Wi-Fi off: a join is refused, a leave is not.
        let state = with(NetSection::new(false, false, rows()));
        assert_eq!(primary_asks(&state, "cafe"), None);
        assert_eq!(primary_asks(&state, "lib"), None);
        assert_eq!(
            primary_asks(&state, "home"),
            Some(StepAsk::Leave(id("home")))
        );
        assert!(!live(&card(&state, "lib")).contains(&steps::primary_key()));
    }

    #[test]
    fn keys_are_unique() {
        let v = page(&preview(), BIG);
        let all: Vec<Key> = nodes(&v).iter().map(|n| n.key).collect();
        let unique: HashSet<Key> = all.iter().copied().collect();
        assert_eq!(unique.len(), all.len(), "one key per node");
    }

    #[test]
    fn a_pending_row_shows_it() {
        let mut state = preview();
        assert_eq!(state.begin(&Action::Join(id("lib"))), Ok(()));
        assert!(shows(&page(&state, BIG), copy::APPLYING));
        assert_eq!(act(&state, row_key("lib")), None);
        assert_eq!(state.net_status(&id("lib")), RowStatus::Pending);
    }

    #[test]
    fn a_pending_row_opens_nothing_and_its_line_is_inert() {
        let mut state = preview();
        // A saved row and an unsaved protected one.
        for row in ["cafe", "lib"] {
            assert_eq!(state.begin(&Action::Join(id(row))), Ok(()));
            let v = page(&state, BIG);
            assert!(shows(&v, copy::APPLYING));
            assert!(!live(&v).contains(&row_key(row)), "{row} is inert");
            assert_eq!(steps::opens(&state, row_key(row)), None, "{row}");
        }
    }

    #[test]
    fn an_open_step_of_a_row_that_turns_pending_asks_nothing() {
        let mut state = preview();
        let card = SheetStep::NetDetail(id("cafe"));
        let password = SheetStep::Password {
            row: id("lib"),
            wrong: false,
        };
        let asks = |state: &ConnectivityState, step: &SheetStep, secret| {
            let model = steps::StepModel {
                step,
                focus: steps::StepFocus::Primary,
                secret,
                name: "",
                detail: steps::DetailParts::of(state, step),
                device: steps::DeviceParts::default(),
            };
            [steps::primary_key(), steps::secondary_key()].map(|key| steps::ask_for(&model, key))
        };
        let typed = celestina_ui::SecretFieldState::HasContent { dots: 1 };
        assert_ne!(asks(&state, &card, typed), [None, None]);
        assert_ne!(asks(&state, &password, typed)[0], None);
        assert_eq!(state.begin(&Action::Join(id("cafe"))), Ok(()));
        assert_eq!(state.begin(&Action::Join(id("lib"))), Ok(()));
        assert_eq!(
            steps::DetailParts::of(&state, &card),
            steps::DetailParts::default()
        );
        assert_eq!(asks(&state, &card, typed), [None, None]);
        assert_eq!(asks(&state, &password, typed)[0], None);
    }

    #[test]
    fn a_failure_is_a_sentence_by_kind_under_its_row_and_the_row_still_opens_its_card() {
        let mut state = preview();
        state.apply(&ConnectivityEvent::Resolved(Resolution::Failed(
            Expected::NetActive {
                id: id("lib"),
                active: true,
            },
            Failure::Timeout,
        )));
        let v = page(&state, BIG);
        assert!(shows(&v, copy::FAIL_TIMEOUT));
        assert!(texts(&v).iter().all(|t| !t.contains("Resolution")));
        assert!(live(&v).contains(&row_key("lib")));
        assert_eq!(
            steps::opens(&state, row_key("lib")),
            Some(SheetStep::NetDetail(id("lib")))
        );
    }

    #[test]
    fn an_empty_list_of_networks_says_why() {
        let state = with(NetSection::new(true, false, Vec::new()));
        assert!(shows(&page(&state, BIG), copy::NET_EMPTY));
    }

    #[test]
    fn a_missing_editor_is_said_under_its_row() {
        let mut state = preview();
        state.set_editor_missing(Editor::Network, true);
        assert!(shows(&page(&state, BIG), copy::EDITOR_NETWORK_MISSING));
    }

    #[test]
    fn the_page_never_draws_past_the_surface_or_the_row_bound() {
        let list: Vec<NetRow> = (0..40)
            .map(|n| {
                sample::net(
                    &format!("n{n}"),
                    NetKind::Wifi,
                    &format!("Net {n}"),
                    NetState::Disconnected,
                    NetSecurity::Open,
                    true,
                )
            })
            .collect();
        let state = with(NetSection::new(true, false, list));
        let theme = Theme::dark();
        for height in [0.0, 120.0, 200.0, 300.0, 420.0, 560.0, 4000.0] {
            let max = (760.0, height);
            let items = shown(&state, &theme, max).expect("items");
            let free = (height - crate::island::view::chrome_height(&theme)).max(0.0);
            let used = rows::needed(&theme, &items) - crate::island::view::chrome_height(&theme);
            assert!(used <= free, "{height}: {used} > {free}");
            let wanted = wants(&state, max).1;
            assert!(wanted <= height.max(PAGE_SIZE.1), "{height}: {wanted}");
            let drawn = items
                .iter()
                .filter(|i| matches!(i, Item::Row(l) if l.tag.starts_with("net:")))
                .count();
            assert!(drawn <= celestina_shell::connectivity::MAX_ROWS);
            if drawn < 24 {
                let cut = row_key(&format!("n{drawn}"));
                assert_eq!(action_for(&state, &theme, max, cut), None);
            }
        }
    }

    #[test]
    fn a_hostile_name_is_shown_as_a_name_and_nothing_more() {
        let row = sample::net(
            "x",
            NetKind::Wifi,
            "\u{202e}Evil %s {0} \n network",
            NetState::Disconnected,
            NetSecurity::Open,
            true,
        );
        let state = with(NetSection::new(true, false, [row]));
        let said = texts(&page(&state, BIG));
        assert!(said.iter().any(|t| t.contains("Evil")), "{said:?}");
        assert!(said
            .iter()
            .all(|t| !t.contains('\u{202e}') && !t.contains('\n')));
    }
}
