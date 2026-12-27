//! The network piece: the `wifi` icon (or a wired or VPN glyph) for the link
//! that is up, dimmed when nothing is. A click opens the Network page.
//! Absent while NetworkManager is.

use celestina_app::controls::ToggleGlyph;
use celestina_paint::Role;
use celestina_shell::connectivity::{Connectivity, NetKind, NetSection, NetState};
use celestina_ui::{Key, View};

use super::{
    conn_glyph::{self, ICON},
    connecting, BarCx, Face, Gesture, PageEntry, PageId, Piece, PieceAction, PieceId, PieceInput,
};
use crate::{copy, island::pages::network::Network as Page};

/// The network piece.
#[derive(Clone, Copy, Debug)]
pub struct Network;

fn node_key() -> Key {
    Key::named("network")
}

/// What the piece shows of the section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Glance {
    Plane,
    Globe,
    Wifi,
    Ethernet,
    Vpn,
    Connecting,
    Idle,
    WifiOff,
}

/// The link that stands for the connection: airplane mode first, then a
/// captive portal, then the first active Wi-Fi or wired
/// row (the section lists the active ones first), else an active VPN, else
/// one being activated.
fn glance_of(section: &NetSection) -> Glance {
    if section.airplane() {
        return Glance::Plane;
    }
    if section.connectivity() == Connectivity::Portal {
        return Glance::Globe;
    }
    let up = |row: &&celestina_shell::connectivity::NetRow| row.state() == NetState::Connected;
    if let Some(row) = section
        .rows()
        .iter()
        .filter(up)
        .find(|row| row.kind() != NetKind::Vpn)
    {
        return match row.kind() {
            NetKind::Wifi => Glance::Wifi,
            _ => Glance::Ethernet,
        };
    }
    if section.rows().iter().any(|row| up(&row)) {
        return Glance::Vpn;
    }
    if section
        .rows()
        .iter()
        .any(|row| row.state() == NetState::Connecting)
    {
        return Glance::Connecting;
    }
    if section.wifi_enabled() {
        Glance::Idle
    } else {
        Glance::WifiOff
    }
}

/// Whether a VPN (`vpn`), or else any other link, is being activated.
fn starting(section: &NetSection, vpn: bool) -> bool {
    section
        .rows()
        .iter()
        .any(|row| row.state() == NetState::Connecting && (row.kind() == NetKind::Vpn) == vpn)
}

/// The icon the glance is drawn with, and the subtitle repeats.
fn glance_icon(glance: Glance) -> &'static str {
    match glance {
        Glance::Plane => "plane",
        Glance::Globe => "globe",
        Glance::Wifi | Glance::Connecting | Glance::Idle => "wifi",
        Glance::Ethernet => "link",
        Glance::Vpn => "cloud",
        Glance::WifiOff => "unplug",
    }
}

impl Piece for Network {
    fn id(&self) -> PieceId {
        PieceId("network")
    }

    fn name(&self) -> &'static str {
        copy::PAGE_NETWORK
    }

    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        let section = cx.connectivity.network().ready().copied()?;
        let glyph = Key::named("network-glyph");
        let joining = starting(section, false);
        // Wi-Fi's own glyph moves as the radio gains or loses its link; the
        // others are the plain icons.
        let wifi = |on, role| conn_glyph::glyph(cx, glyph, ToggleGlyph::Wifi, on, role);
        let child = match glance_of(section) {
            Glance::Plane => conn_glyph::icon(glyph, glance_icon(Glance::Plane), Role::TextHi),
            Glance::Globe => conn_glyph::icon(glyph, glance_icon(Glance::Globe), Role::Accent),
            Glance::Wifi => wifi(true, Role::TextHi),
            Glance::Ethernet => {
                conn_glyph::icon(glyph, glance_icon(Glance::Ethernet), Role::TextHi)
            }
            Glance::Vpn => conn_glyph::icon(glyph, glance_icon(Glance::Vpn), Role::TextHi),
            Glance::Connecting => match cx.controls {
                Some(controls) if joining => {
                    connecting::wifi(glyph, ICON, Role::Accent, controls.0)
                }
                _ => wifi(true, Role::Accent),
            },
            Glance::Idle => wifi(false, Role::TextFaint),
            Glance::WifiOff => {
                conn_glyph::icon(glyph, glance_icon(Glance::WifiOff), Role::TextFaint)
            }
        };
        // A VPN on its way pulses whatever glyph stands for the link.
        let child = match cx.controls {
            Some(controls) if starting(section, true) => {
                child.opacity(connecting::pulse(controls.0))
            }
            _ => child,
        };
        Some(conn_glyph::tap(cx.theme, node_key(), [child]))
    }

    /// The glyph the bar shows (the `wifi` icon for a connected Wi-Fi); the
    /// page's icon while the service has no reading.
    fn face(&self, cx: &BarCx<'_>) -> Option<Face> {
        let icon = cx
            .connectivity
            .network()
            .ready()
            .copied()
            .map_or("wifi", |section| glance_icon(glance_of(section)));
        Some(Face { icon, text: None })
    }

    fn page(&self) -> Option<PageEntry> {
        Some(PageEntry {
            id: PageId::NETWORK,
            view: &Page,
        })
    }

    /// Opens the page; the wheel and the other buttons do nothing.
    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        match (input.key == node_key(), input.gesture) {
            (true, Gesture::Primary) => PieceAction::OpenPage(PageId::NETWORK),
            _ => PieceAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_shell::connectivity::{NetSecurity, Service};
    use celestina_ui::ViewKind;

    use super::*;
    use crate::{
        connectivity::{
            state::{sample, ConnectivityState},
            ConnectivityEvent,
        },
        pieces::{conn_glyph::tests_support::ink_of, tests_support::with_state, Axis},
    };

    fn state_with(section: NetSection) -> ConnectivityState {
        let mut state = ConnectivityState::default();
        state.apply(&ConnectivityEvent::Network(Service::Ready(section)));
        state
    }

    fn row(kind: NetKind, state: NetState, id: &str) -> celestina_shell::connectivity::NetRow {
        sample::net(id, kind, id, state, NetSecurity::Open, true)
    }

    fn keys(v: &View) -> Vec<Key> {
        let mut out = Vec::new();
        let mut stack = vec![v];
        while let Some(n) = stack.pop() {
            out.push(n.key);
            stack.extend(n.children.iter().rev());
        }
        out
    }

    fn icon_name(v: &View) -> Option<&'static str> {
        let mut stack = vec![v];
        while let Some(n) = stack.pop() {
            if let ViewKind::Icon {
                key: celestina_paint::IconKey::Semantic(name),
                ..
            } = &n.kind
            {
                return Some(name);
            }
            stack.extend(n.children.iter());
        }
        None
    }

    /// The first node keyed `key` in `v`'s subtree.
    fn find(v: &View, key: Key) -> Option<&View> {
        let mut stack = vec![v];
        while let Some(n) = stack.pop() {
            if n.key == key {
                return Some(n);
            }
            stack.extend(n.children.iter());
        }
        None
    }

    /// A connected Wi-Fi row at `signal`.
    fn wifi_at(signal: u8) -> celestina_shell::connectivity::NetRow {
        celestina_shell::connectivity::NetRow::new(celestina_shell::connectivity::NetDraft {
            id: "w",
            kind: NetKind::Wifi,
            name: "w",
            state: NetState::Connected,
            signal,
            security: NetSecurity::Open,
            known: true,
            address: None,
        })
        .expect("fixture row")
    }

    #[test]
    fn the_piece_is_absent_until_networkmanager_answers() {
        let state = ConnectivityState::default();
        with_state(&state, |cx| {
            assert!(Network.bar(cx).is_none());
        });
        let gone = {
            let mut s = state_with(sample::network());
            s.apply(&ConnectivityEvent::Network(Service::Unavailable));
            s
        };
        with_state(&gone, |cx| assert!(Network.bar(cx).is_none()));
    }

    #[test]
    fn each_state_has_its_own_glyph() {
        let cases = [
            (
                NetSection::new(true, false, [row(NetKind::Wifi, NetState::Connected, "w")]),
                Glance::Wifi,
            ),
            (
                NetSection::new(
                    true,
                    false,
                    [row(NetKind::Ethernet, NetState::Connected, "e")],
                ),
                Glance::Ethernet,
            ),
            (
                NetSection::new(true, false, [row(NetKind::Vpn, NetState::Connected, "v")]),
                Glance::Vpn,
            ),
            (
                NetSection::new(true, false, [row(NetKind::Wifi, NetState::Connecting, "c")]),
                Glance::Connecting,
            ),
            (
                NetSection::new(
                    true,
                    false,
                    [row(NetKind::Wifi, NetState::Disconnected, "d")],
                ),
                Glance::Idle,
            ),
            (NetSection::new(false, false, Vec::new()), Glance::WifiOff),
        ];
        let mut shapes = Vec::new();
        for (section, glance) in cases {
            assert_eq!(glance_of(&section), glance);
            let state = state_with(section);
            with_state(&state, |cx| {
                let v = Network.bar(cx).expect("piece");
                assert!(v.interactive && v.focusable);
                assert_eq!(v.key, Key::named("network"));
                shapes.push((icon_name(&v), keys(&v).len()));
            });
        }
        // Wi-Fi is the drawn glyph, which moves; the others are icons.
        assert_eq!(shapes[0].0, None);
        assert_eq!(shapes[1].0, Some("link"));
        assert_eq!(shapes[2].0, Some("cloud"));
        assert_eq!(shapes[5].0, Some("unplug"));
    }

    #[test]
    fn a_connected_wifi_shows_the_wifi_icon_in_text_hi() {
        let state = state_with(NetSection::new(true, false, [wifi_at(95)]));
        with_state(&state, |cx| {
            let v = Network.bar(cx).expect("piece");
            let glyph = find(&v, Key::named("network-glyph")).expect("glyph");
            assert!(matches!(glyph.kind, ViewKind::Draw { .. }));
            assert_eq!(ink_of(glyph), Some(Role::TextHi));
            assert!(glyph.children.is_empty());
        });
    }

    #[test]
    fn the_bar_does_not_show_signal_strength() {
        let weak = state_with(NetSection::new(true, false, [wifi_at(5)]));
        let strong = state_with(NetSection::new(true, false, [wifi_at(95)]));
        let a = with_state(&weak, |cx| Network.bar(cx));
        let b = with_state(&strong, |cx| Network.bar(cx));
        assert_eq!(a, b);
    }

    #[test]
    fn the_other_states_keep_their_tint() {
        let cases = [
            (
                NetSection::new(true, false, [row(NetKind::Wifi, NetState::Connecting, "c")]),
                "wifi",
                Role::Accent,
            ),
            (
                NetSection::new(
                    true,
                    false,
                    [row(NetKind::Wifi, NetState::Disconnected, "d")],
                ),
                "wifi",
                Role::TextFaint,
            ),
            (
                NetSection::new(false, false, Vec::new()),
                "unplug",
                Role::TextFaint,
            ),
            (
                NetSection::new(
                    true,
                    false,
                    [row(NetKind::Ethernet, NetState::Connected, "e")],
                ),
                "link",
                Role::TextHi,
            ),
            (
                NetSection::new(true, false, [row(NetKind::Vpn, NetState::Connected, "v")]),
                "cloud",
                Role::TextHi,
            ),
        ];
        for (section, name, role) in cases {
            let state = state_with(section);
            with_state(&state, |cx| {
                let v = Network.bar(cx).expect("piece");
                let glyph = find(&v, Key::named("network-glyph")).expect("glyph");
                if name == "wifi" {
                    assert!(matches!(glyph.kind, ViewKind::Draw { .. }));
                    assert_eq!(ink_of(glyph), Some(role));
                } else {
                    assert_eq!(
                        glyph.kind,
                        ViewKind::Icon {
                            key: celestina_paint::IconKey::Semantic(name),
                            tint: Some(role),
                            size: 18.0,
                        }
                    );
                }
            });
        }
    }

    #[test]
    fn a_wired_link_wins_over_a_vpn() {
        let section = NetSection::new(
            true,
            false,
            [
                row(NetKind::Vpn, NetState::Connected, "VPNNAME"),
                row(NetKind::Ethernet, NetState::Connected, "WIREDNAME"),
            ],
        );
        assert_eq!(glance_of(&section), Glance::Ethernet);
    }

    #[test]
    fn keys_are_unique() {
        let state = state_with(sample::network());
        with_state(&state, |cx| {
            let ks = keys(&Network.bar(cx).expect("piece"));
            let set: std::collections::HashSet<Key> = ks.iter().copied().collect();
            assert_eq!(set.len(), ks.len());
        });
    }

    #[test]
    fn a_primary_input_opens_the_page_and_nothing_else_does_anything() {
        let state = state_with(sample::network());
        with_state(&state, |cx| {
            let act = |key, gesture| Network.activate(&PieceInput { key, gesture, cx });
            assert_eq!(
                act(node_key(), Gesture::Primary),
                PieceAction::OpenPage(PageId::NETWORK)
            );
            for gesture in [
                Gesture::Middle,
                Gesture::Context,
                Gesture::Scroll(Axis::Vertical, 2),
            ] {
                assert_eq!(act(node_key(), gesture), PieceAction::None);
            }
            assert_eq!(
                act(Key::named("other"), Gesture::Primary),
                PieceAction::None
            );
        });
    }

    #[test]
    fn the_piece_opens_the_network_page() {
        assert_eq!(Network.page().map(|e| e.id), Some(PageId::NETWORK));
        assert_eq!(Network.id().as_str(), "network");
    }

    #[test]
    fn the_face_shows_the_glyph_the_bar_shows() {
        let section = NetSection::new(
            true,
            false,
            [row(NetKind::Ethernet, NetState::Connected, "WIRED")],
        );
        let state = state_with(section);
        let icon = with_state(&state, |cx| Network.face(cx).map(|f| f.icon));
        assert_eq!(icon, Some("link"));
        // No reading yet: the page's own icon.
        let none = with_state(&ConnectivityState::default(), |cx| {
            Network.face(cx).map(|f| f.icon)
        });
        assert_eq!(none, Some("wifi"));
    }

    #[test]
    fn airplane_shows_the_plane_even_with_a_wifi_up() {
        let section = NetSection::new(true, false, [wifi_at(90)]).with_airplane(true);
        assert_eq!(glance_of(&section), Glance::Plane);
        let state = state_with(section);
        with_state(&state, |cx| {
            let v = Network.bar(cx).expect("piece");
            let glyph = find(&v, Key::named("network-glyph")).expect("glyph");
            assert_eq!(
                glyph.kind,
                ViewKind::Icon {
                    key: celestina_paint::IconKey::Semantic("plane"),
                    tint: Some(Role::TextHi),
                    size: 18.0,
                }
            );
        });
    }

    #[test]
    fn a_captive_portal_shows_the_globe_over_the_wifi() {
        let section =
            NetSection::new(true, false, [wifi_at(90)]).with_connectivity(Connectivity::Portal);
        assert_eq!(glance_of(&section), Glance::Globe);
        let state = state_with(section);
        with_state(&state, |cx| {
            let v = Network.bar(cx).expect("piece");
            let glyph = find(&v, Key::named("network-glyph")).expect("glyph");
            assert_eq!(
                glyph.kind,
                ViewKind::Icon {
                    key: celestina_paint::IconKey::Semantic("globe"),
                    tint: Some(Role::Accent),
                    size: 18.0,
                }
            );
        });
    }

    #[test]
    fn airplane_beats_a_portal() {
        let section = NetSection::new(true, false, [wifi_at(90)])
            .with_airplane(true)
            .with_connectivity(Connectivity::Portal);
        assert_eq!(glance_of(&section), Glance::Plane);
    }

    #[test]
    fn the_face_repeats_the_plane_and_the_globe() {
        let plane = state_with(NetSection::new(true, false, []).with_airplane(true));
        let globe = state_with(
            NetSection::new(true, false, [wifi_at(90)]).with_connectivity(Connectivity::Portal),
        );
        assert_eq!(
            with_state(&plane, |cx| Network.face(cx).map(|f| f.icon)),
            Some("plane")
        );
        assert_eq!(
            with_state(&globe, |cx| Network.face(cx).map(|f| f.icon)),
            Some("globe")
        );
    }

    /// The bar piece built with controls, and whether they want another frame.
    fn moving(row_state: NetState, kind: NetKind, reduced_motion: bool) -> (View, bool) {
        use celestina_app::{ControlSurface, SurfaceLook};
        use celestina_ui::Tree;
        use std::time::Instant;

        let state = state_with(NetSection::new(true, false, [row(kind, row_state, "c")]));
        let surface = ControlSurface::new();
        let now = Instant::now();
        let mut built = None;
        with_state(&state, |base| {
            let look = SurfaceLook {
                theme: base.theme,
                size: (ICON, ICON),
                text_scale: 1.0,
                reduced_motion,
            };
            built = surface.build(&look, &Tree::new(true, base.theme), now, |vcx| {
                Network.bar(&BarCx {
                    controls: Some(crate::pieces::BarControls(vcx)),
                    ..*base
                })
            });
        });
        (built.expect("piece"), surface.is_animating(now))
    }

    #[test]
    fn frames_are_asked_only_while_something_connects_and_motion_is_on() {
        for kind in [NetKind::Wifi, NetKind::Vpn] {
            assert!(moving(NetState::Connecting, kind, false).1, "{kind:?}");
            assert!(!moving(NetState::Connecting, kind, true).1, "{kind:?}");
        }
        assert!(!moving(NetState::Connected, NetKind::Wifi, false).1);
    }
}
