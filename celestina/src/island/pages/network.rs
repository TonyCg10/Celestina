//! The Network page (CEL-I-024): the Wi-Fi and airplane switches, the
//! captive-portal notice while a login page stands in the way, the section
//! "connected" (active links and VPNs), the section "available" (what can
//! be joined, with its scan control), the hidden-network row and the row that
//! opens the full editor. A row's click asks for the one thing it can do:
//! join, leave, or (a VPN) switch. What needs a typed value opens a step of
//! the sheet instead ([`super::steps`]): an unsaved passphrase network or one
//! whose saved password failed, a hidden network, and a row's detail behind
//! its chevron. Until the Island holds a step (CEL-I-025) those nodes are
//! drawn and ask nothing: [`action_for`] answers `None` for them and
//! [`super::steps::opens`] answers what they would open. The one exception
//! is a saved network whose password failed: `opens` answers its password
//! step, and its click still asks for a plain join (a retry with the saved
//! password), so the row does not go dead before the step exists. While NetworkManager
//! is absent the page shows only that, and nothing else is drawn or clickable.

use celestina_paint::{Role, Theme};
use celestina_shell::connectivity::{
    validate, Action, Connectivity, Editor, Failure, NetKind, NetRow, NetSection, NetSecurity,
    NetState, Section,
};
use celestina_ui::{view, Key, SecretFieldState, View};

use super::{
    note_list,
    rows::{self, apply_status, Aside, Glyph, Item, Line, Notice, Trailing},
    steps::{self, StepFocus, StepModel},
    PageCx, PageView,
};
use crate::{
    connectivity::state::{ConnectivityState, RowStatus},
    copy,
    island::state::PAGE_SIZE,
};

/// The Network page.
#[derive(Clone, Copy, Debug)]
pub struct Network;

/// The Wi-Fi switch's row.
#[must_use]
pub fn wifi_key() -> Key {
    Key::named("net-wifi")
}

/// The airplane-mode switch's row.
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

/// The chevron of network `id`: it opens the row's detail.
#[must_use]
pub fn more_key(id: &str) -> Key {
    Key::named(&format!("net-more:{id}"))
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
/// passphrase network that is not saved, or whose saved password failed.
/// `Some(true)` when the last attempt was refused for its password.
pub(super) fn password_step(state: &ConnectivityState, row: &NetRow) -> Option<bool> {
    if row.kind() != NetKind::Wifi
        || row.security() != NetSecurity::Passphrase
        || row.state() != NetState::Disconnected
    {
        return None;
    }
    let status = state.net_status(row.id());
    let failed = matches!(
        status,
        RowStatus::Failed(Failure::WrongSecret | Failure::NeedsSecret)
    );
    (!row.known() || failed).then_some(status == RowStatus::Failed(Failure::WrongSecret))
}

/// Whether `row` has a detail step behind a chevron: a saved or active
/// link that is not a VPN (a VPN is only switched).
pub(super) fn has_detail(row: &NetRow) -> bool {
    row.kind() != NetKind::Vpn && (row.known() || row.state() != NetState::Disconnected)
}

/// The one thing a click on `row` asks for. An unsaved passphrase row names
/// the join its step will send; the page does not send it. A saved row
/// always asks for a plain `Join`, a retry with the saved password, also
/// when that password failed: [`steps::opens`] answers the password step for
/// it, and the Island asks that first once it holds steps (CEL-I-025). Until
/// then the row stays as live as it was.
fn request(state: &ConnectivityState, row: &NetRow) -> Action {
    let id = row.id().clone();
    if row.kind() == NetKind::Vpn {
        Action::SetVpn(id, !row.state().is_active())
    } else if row.state().is_active() {
        Action::Leave(id)
    } else if !row.known() && password_step(state, row).is_some() {
        Action::JoinSecret(id)
    } else {
        Action::Join(id)
    }
}

/// Whether the page draws `action` without asking the shell for it: the
/// step it opens sends it.
fn opens_a_step(action: &Action) -> bool {
    matches!(action, Action::JoinSecret(_) | Action::JoinHidden)
}

/// The line of `row`, as the list and a step's head draw it.
pub(super) fn net_line(state: &ConnectivityState, section: &NetSection, row: &NetRow) -> Line {
    let key = row_key(row.id().as_str());
    let address = row.address().map(|a| a.to_string());
    let asked = request(state, row);
    let allowed = validate(&asked, &state.inventory()).is_ok();
    let behind_portal =
        row.kind() == NetKind::Wifi && section.connectivity() == Connectivity::Portal;
    let (word, role) = match (row.state(), row.known(), allowed) {
        (NetState::Connected, _, _) if behind_portal => (copy::NET_NO_INTERNET, Role::TextLo),
        (NetState::Connected, _, _) => (copy::NET_CONNECTED, Role::Accent),
        (NetState::Connecting, _, _) => (copy::NET_CONNECTING, Role::TextLo),
        (NetState::Disconnected, true, _) => (copy::NET_SAVED, Role::TextLo),
        (NetState::Disconnected, false, true) => ("", Role::TextLo),
        (NetState::Disconnected, false, false) => (copy::NET_ADVANCED_ONLY, Role::TextFaint),
    };
    let trailing = if row.kind() == NetKind::Vpn {
        Trailing::Switch {
            on: row.state().is_active(),
            enabled: allowed,
        }
    } else if has_detail(row) {
        Trailing::TextMore(word.to_owned(), role, more_key(row.id().as_str()))
    } else if word.is_empty() {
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
        title_role: if allowed || row.state().is_active() {
            Role::TextHi
        } else {
            Role::TextLo
        },
        detail: Some(copy::net_detail(kind_word(row), address.as_deref())),
        trailing,
        action: allowed.then_some(asked),
        note: None,
    };
    apply_status(&mut line, state.net_status(row.id()));
    line
}

fn wifi_line(state: &ConnectivityState, section: &NetSection) -> Line {
    let airplane = section.airplane();
    let on = section.wifi_enabled() && !airplane;
    let blocked = section.wifi_hardware_blocked() && !section.wifi_enabled();
    let asked = Action::SetWifiEnabled(!section.wifi_enabled());
    let allowed = !airplane && validate(&asked, &state.inventory()).is_ok();
    let detail = if airplane {
        Some(copy::NET_AIRPLANE_WIFI)
    } else {
        blocked.then_some(copy::NET_WIFI_BLOCKED)
    };
    let mut line = Line {
        key: wifi_key(),
        tag: "net-wifi".to_owned(),
        glyph: Glyph::Icon("wifi"),
        tint: if on { Role::Accent } else { Role::TextLo },
        title: copy::NET_WIFI.to_owned(),
        title_role: Role::TextHi,
        detail: detail.map(str::to_owned),
        trailing: Trailing::Switch {
            on,
            enabled: allowed,
        },
        action: allowed.then_some(asked),
        note: None,
    };
    apply_status(&mut line, state.wifi_status());
    line
}

fn airplane_line(state: &ConnectivityState, section: &NetSection) -> Line {
    let on = section.airplane();
    let asked = Action::SetAirplane(!on);
    let mut line = Line {
        key: airplane_key(),
        tag: "net-airplane".to_owned(),
        glyph: Glyph::Icon("plane"),
        tint: if on { Role::Accent } else { Role::TextLo },
        title: copy::NET_AIRPLANE.to_owned(),
        title_role: Role::TextHi,
        detail: None,
        trailing: Trailing::Switch { on, enabled: true },
        action: Some(asked),
        note: None,
    };
    apply_status(&mut line, state.airplane_status());
    line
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
        action: allowed.then_some(asked),
    }
}

/// The items the page draws for `state` on a surface of `max_size`; `None`
/// while NetworkManager is absent.
fn shown(state: &ConnectivityState, theme: &Theme, max_size: (f32, f32)) -> Option<Vec<Item>> {
    let section = state.network().ready().copied()?;
    let off = !section.wifi_enabled() || section.airplane();
    let mut top = vec![
        Item::Row(wifi_line(state, section)),
        Item::Row(airplane_line(state, section)),
    ];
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

/// What a click or Enter on the node `key` asks of the shell: only a row
/// the page draws with an action (and so a request the shell would accept).
/// A node that opens a step asks nothing here; see [`steps::opens`].
#[must_use]
pub fn action_for(
    state: &ConnectivityState,
    theme: &Theme,
    max_size: (f32, f32),
    key: Key,
) -> Option<Action> {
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
        if let Some(step) = cx.step {
            // The Island's field state arrives with CEL-I-025; until then a
            // step is drawn with nothing typed.
            let model = StepModel {
                step,
                focus: StepFocus::Field(0),
                secret: SecretFieldState::Empty,
                name: "",
                detail: steps::DetailParts::of(cx.connectivity, step),
                device: steps::DeviceParts::default(),
            };
            if let Some(content) = steps::view(cx.theme, cx.connectivity, &model) {
                return view::col(Key::named("network")).child(content);
            }
        }
        let content = match shown(cx.connectivity, cx.theme, cx.max_size) {
            Some(items) => rows::items_list(cx.theme, Key::named("network-rows"), &items),
            None => note_list(cx.theme, Key::named("network-rows"), copy::NET_UNAVAILABLE),
        };
        view::col(Key::named("network")).child(content)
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
            steps::{self, SheetStep, StepAsk},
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
    ) -> PageCx<'a> {
        PageCx {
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
            step,
        }
    }

    fn page_with(state: &ConnectivityState, max: (f32, f32), step: Option<&SheetStep>) -> View {
        let owners = NameOwner::default();
        Network.view(&cx(state, &Theme::dark(), &owners, max, step))
    }

    fn page(state: &ConnectivityState, max: (f32, f32)) -> View {
        page_with(state, max, None)
    }

    fn wants(state: &ConnectivityState, max: (f32, f32)) -> (f32, f32) {
        let owners = NameOwner::default();
        Network.wants(&cx(state, &Theme::dark(), &owners, max, None))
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
            copy::NET_WIFI,
            copy::NET_AIRPLANE,
            &copy::NET_SECTION_CONNECTED.to_uppercase(),
            &copy::NET_SECTION_AVAILABLE.to_uppercase(),
            "Home5G",
            copy::NET_CONNECTED,
            "Wired 1",
            "Office VPN",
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
        let want: HashSet<Key> = [
            wifi_key(),
            airplane_key(),
            scan_key(),
            hidden_key(),
            edit_key(),
            row_key("home"),
            row_key("wired"),
            row_key("vpn"),
            row_key("cafe"),
            row_key("neigh"),
            row_key("lib"),
            more_key("home"),
            more_key("wired"),
            more_key("cafe"),
        ]
        .into();
        assert_eq!(
            live(&v),
            want,
            "the enterprise row and unsaved chevrons are inert"
        );
        let (w, h) = wants(&state, BIG);
        assert_eq!(w, PAGE_SIZE.0);
        let items = shown(&state, &Theme::dark(), BIG).expect("items");
        assert_eq!(h, PAGE_SIZE.1.max(rows::needed(&Theme::dark(), &items)));
    }

    #[test]
    fn a_click_asks_the_one_thing_the_row_can_do() {
        let state = preview();
        assert_eq!(
            act(&state, row_key("home")),
            Some(Action::Leave(id("home")))
        );
        assert_eq!(act(&state, row_key("cafe")), Some(Action::Join(id("cafe"))));
        assert_eq!(act(&state, row_key("lib")), Some(Action::Join(id("lib"))));
        assert_eq!(
            act(&state, row_key("vpn")),
            Some(Action::SetVpn(id("vpn"), true))
        );
        assert_eq!(act(&state, row_key("campus")), None);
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
    fn nodes_that_open_a_step_are_drawn_and_inert_and_opens_answers_for_them() {
        let state = preview();
        for key in [
            row_key("neigh"),
            hidden_key(),
            more_key("home"),
            more_key("cafe"),
        ] {
            assert_eq!(act(&state, key), None);
        }
        assert_eq!(
            steps::opens(&state, row_key("neigh")),
            Some(SheetStep::Password {
                row: id("neigh"),
                wrong: false
            })
        );
        assert_eq!(steps::opens(&state, hidden_key()), Some(SheetStep::Hidden));
        assert_eq!(
            steps::opens(&state, more_key("home")),
            Some(SheetStep::NetDetail(id("home")))
        );
        for key in [
            more_key("neigh"),
            more_key("vpn"),
            row_key("lib"),
            row_key("cafe"),
        ] {
            assert_eq!(steps::opens(&state, key), None);
        }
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
        let want: HashSet<Key> = [
            steps::field_key(0),
            steps::primary_key(),
            steps::secondary_key(),
        ]
        .into();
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
        // Until the Island opens the step (CEL-I-025) the row stays live:
        // its click retries with the saved password.
        assert_eq!(act(&state, row_key("cafe")), Some(Action::Join(id("cafe"))));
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
        assert_eq!(act(&state, row_key("cafe")), Some(Action::Join(id("cafe"))));
        // An unsaved passphrase row has nothing to retry with: it is inert.
        assert_eq!(act(&state, row_key("neigh")), None);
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
        let want: HashSet<Key> = [
            steps::field_key(0),
            steps::field_key(1),
            steps::primary_key(),
            steps::secondary_key(),
        ]
        .into();
        assert_eq!(live(&v), want);
    }

    #[test]
    fn the_detail_step_shows_the_link_and_offers_leaving_and_forgetting() {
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
        let want: HashSet<Key> = [steps::primary_key(), steps::secondary_key()].into();
        assert_eq!(live(&v), want);
    }

    #[test]
    fn a_wired_detail_has_no_signal_and_no_forget() {
        let state = preview();
        let step = SheetStep::NetDetail(id("wired"));
        let v = page_with(&state, BIG, Some(&step));
        assert!(!shows(&v, copy::STEP_DETAIL_SIGNAL));
        assert!(!shows(&v, copy::STEP_FORGET));
        assert!(shows(&v, copy::STEP_DISCONNECT));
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
    fn a_vpn_rows_trailing_is_a_switch_that_asks_to_switch_it() {
        let state = preview();
        let v = page(&state, BIG);
        let switch = find(&v, Key::named("net:vpn:switch")).expect("a switch");
        assert!(switch.children.len() == 1, "the knob");
        assert_eq!(
            act(&state, row_key("vpn")),
            Some(Action::SetVpn(id("vpn"), true))
        );
        let mut list = rows();
        list[2] = net(
            "vpn",
            NetKind::Vpn,
            "Office VPN",
            NetState::Connected,
            NetSecurity::Open,
            true,
            100,
        );
        let state = with(NetSection::new(true, false, list));
        assert_eq!(
            act(&state, row_key("vpn")),
            Some(Action::SetVpn(id("vpn"), false))
        );
    }

    #[test]
    fn section_labels_are_28_high_mini_upper_case_and_faint() {
        let state = preview();
        let v = page(&state, BIG);
        let theme = Theme::dark();
        for (tag, word) in [
            ("net-label-used", copy::NET_SECTION_CONNECTED),
            ("net-label-free", copy::NET_SECTION_AVAILABLE),
        ] {
            let row = find(&v, Key::named(&format!("{tag}:label"))).expect("label row");
            assert_eq!(row.style.size.height, Dimension::length(28.0));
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
    fn the_password_field_has_the_polkit_fields_metrics_and_twelve_dots() {
        let state = preview();
        let theme = Theme::dark();
        let step = SheetStep::Password {
            row: id("neigh"),
            wrong: false,
        };
        let typed = steps::StepModel {
            step: &step,
            focus: steps::StepFocus::Primary,
            secret: celestina_ui::SecretFieldState::HasContent,
            name: "",
            detail: steps::DetailParts::default(),
            device: steps::DeviceParts::default(),
        };
        let ours = steps::view(&theme, &state, &typed).expect("view");
        let field = find(&ours, steps::field_key(0)).expect("field");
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
                field: celestina_ui::SecretFieldState::HasContent,
                focus: Focus::Field,
                phase: Phase::Asking,
            },
        );
        let theirs = find(&card, polkit::field_key()).expect("polkit field");
        assert_eq!(field.kind, theirs.kind);
        assert_eq!(field.style.size, theirs.style.size);
        assert_eq!(field.style.padding, theirs.style.padding);
        assert_eq!(field.style.size.height, Dimension::length(theme.top_bar));
        match field.kind {
            ViewKind::Box { fill, radius, .. } => {
                assert_eq!(fill, Some(Role::ControlFill));
                assert_eq!(radius, theme.top_bar / 2.0);
            }
            ref other => panic!("{other:?}"),
        }
        let dots: Vec<&View> = (0..13)
            .filter_map(|i| find(field, Key::indexed("step-dot", i)))
            .collect();
        assert_eq!(dots.len(), 12);
        assert!(dots.iter().all(|dot| {
            dot.style.size.width == Dimension::length(8.0)
                && dot.style.size.height == Dimension::length(8.0)
        }));
        let empty = steps::StepModel {
            secret: celestina_ui::SecretFieldState::Empty,
            ..typed
        };
        let bare = steps::view(&theme, &state, &empty).expect("view");
        assert!(find(&bare, steps::field_key(0)).is_some_and(|f| f.children.is_empty()));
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
            assert!(find(&v, wifi_key()).is_some(), "the page draws its list");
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
        let typed = model(celestina_ui::SecretFieldState::HasContent);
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
        // An active saved Wi-Fi, a saved one that is not active, a wired link.
        for (row, leave, forget) in [
            ("home", true, true),
            ("cafe", false, true),
            ("wired", true, false),
        ] {
            let step = SheetStep::NetDetail(id(row));
            let model = steps::StepModel {
                step: &step,
                focus: steps::StepFocus::Back,
                secret: celestina_ui::SecretFieldState::Empty,
                name: "",
                detail: steps::DetailParts::of(&state, &step),
                device: steps::DeviceParts::default(),
            };
            assert_eq!(model.detail, steps::DetailParts { leave, forget }, "{row}");
            let drawn = live(&steps::view(&theme, &state, &model).expect("view"));
            assert_eq!(drawn.contains(&steps::primary_key()), leave, "{row}");
            assert_eq!(drawn.contains(&steps::secondary_key()), forget, "{row}");
            assert_eq!(
                steps::ask_for(&model, steps::primary_key()),
                leave.then(|| StepAsk::Leave(id(row))),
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
        assert!(offered.len() >= 10);
        for action in offered {
            assert!(validate(&action, &state.inventory()).is_ok(), "{action:?}");
        }
    }

    #[test]
    fn keys_are_unique() {
        // Every switch's knob shares one key under its own track.
        let knob = Key::named("switch-knob");
        let v = page(&preview(), BIG);
        let all: Vec<Key> = nodes(&v)
            .iter()
            .map(|n| n.key)
            .filter(|key| *key != knob)
            .collect();
        let unique: HashSet<Key> = all.iter().copied().collect();
        assert_eq!(unique.len(), all.len(), "one key per node");
    }

    #[test]
    fn a_pending_row_shows_it_and_stops_offering_its_action() {
        let mut state = preview();
        assert_eq!(state.begin(&Action::Join(id("lib"))), Ok(()));
        assert!(shows(&page(&state, BIG), copy::APPLYING));
        assert_eq!(act(&state, row_key("lib")), None);
        assert_eq!(
            act(&state, row_key("home")),
            Some(Action::Leave(id("home")))
        );
        assert_eq!(state.net_status(&id("lib")), RowStatus::Pending);
    }

    #[test]
    fn a_pending_saved_row_keeps_its_chevron() {
        let mut state = preview();
        assert_eq!(state.begin(&Action::Join(id("cafe"))), Ok(()));
        let v = page(&state, BIG);
        assert!(shows(&v, copy::APPLYING));
        assert!(find(&v, more_key("cafe")).is_some());
    }

    #[test]
    fn a_failure_is_a_sentence_by_kind_under_its_row_and_the_row_stays_usable() {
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
        assert_eq!(act(&state, row_key("lib")), Some(Action::Join(id("lib"))));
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
