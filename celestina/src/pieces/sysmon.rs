//! The System monitor piece: the CPU and memory icons, each with a vertical
//! meter coloured by how loaded its own figure is, and the System page. The
//! bar shows no figure; the page sheet's subtitle reads `CPU 23% · RAM 41%`.
//! A click opens the page. With no reading (no `/proc`, or the monitor
//! withdrew it) the piece is absent rather than showing zeros.

use celestina_paint::Role;
use celestina_shell::glance::Load;
use celestina_ui::{view, Key, Plate, View};

use super::{
    conn_glyph::ICON, BarCx, Face, Gesture, PageEntry, PageId, Piece, PieceAction, PieceId,
    PieceInput,
};
use crate::{
    copy, glance,
    island::{pages::sysmon::Sysmon as Page, view::centred},
};

/// The space around the groups that still counts as the widget.
const HIT_PAD: f32 = 5.0;
/// The space between the CPU group and the memory group.
const GROUP_GAP: f32 = 8.0;
/// The space between a group's icon and its meter.
const ICON_GAP: f32 = 4.0;
/// A meter's size and corner radius.
const METER_W: f32 = 4.0;
const METER_H: f32 = 14.0;
const METER_RADIUS: f32 = 2.0;
/// The least share of its track a meter fills, so that an idle one shows.
const METER_FLOOR: f32 = 0.06;

/// How tall a meter's fill is at `percent`: that share of the track, never
/// under [`METER_FLOOR`] and never over the whole of it.
fn fill_height(percent: u8) -> f32 {
    METER_H * (f32::from(percent.min(100)) / 100.0).max(METER_FLOOR)
}

/// The System monitor piece.
#[derive(Clone, Copy, Debug)]
pub struct Sysmon;

fn widget_key() -> Key {
    Key::named("sysmon")
}

/// The colour of a meter's icon and fill at `load`: the theme's accent for an
/// elevated meter and its danger colour for a critical one (the theme has no
/// warning role).
#[must_use]
pub fn load_role(load: Load) -> Role {
    match load {
        Load::Normal => Role::TextHi,
        Load::Elevated => Role::Accent,
        Load::Critical => Role::Danger,
    }
}

/// The readout the sheet's subtitle shows.
fn text_of(reading: &crate::providers::sysmon::SysReading) -> String {
    copy::bar_sysmon(reading.cpu, reading.ram)
}

/// Group `slot` (0 CPU, 1 memory): `icon` beside a meter filled to
/// `percent`, both in the colour of that value alone. The fill is a still
/// node: a new reading is a step, and the fill never leaves its track's floor.
fn group(slot: u64, icon: &'static str, percent: u8) -> View {
    let role = load_role(Load::of(percent));
    let height = fill_height(percent);
    let fill = view::row(Key::indexed("sysmon-fill", slot))
        .size(METER_W, height)
        .absolute(0.0, METER_H - height)
        .radius(METER_RADIUS)
        .fill(role)
        .still();
    let track = view::row(Key::indexed("sysmon-track", slot))
        .size(METER_W, METER_H)
        .radius(METER_RADIUS)
        .fill(Role::ControlFill)
        .clip()
        .child(fill);
    centred(view::row(Key::indexed("sysmon-group", slot)))
        .gap(ICON_GAP)
        .child(view::icon(Key::indexed("sysmon-icon", slot), icon, ICON).tint(role))
        .child(track)
}

impl Piece for Sysmon {
    fn id(&self) -> PieceId {
        PieceId(glance::SYSMON_PIECE)
    }

    fn name(&self) -> &'static str {
        copy::PAGE_SYSMON
    }

    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        let reading = cx.sysmon?;
        let groups = centred(view::row(Key::named("sysmon-groups")))
            .gap(GROUP_GAP)
            .child(group(0, "cpu", reading.cpu))
            .child(group(1, "memory-stick", reading.ram));
        Some(
            centred(view::row(widget_key()))
                .padding(HIT_PAD)
                .radius(cx.theme.radius_md)
                .interactive()
                .plate(Plate::Piece)
                .focusable()
                .child(groups),
        )
    }

    fn face(&self, cx: &BarCx<'_>) -> Option<Face> {
        Face::of_page(PageId::SYSMON, cx.sysmon.map(text_of))
    }

    fn page(&self) -> Option<PageEntry> {
        Some(PageEntry {
            id: PageId::SYSMON,
            view: &Page,
        })
    }

    /// Opens the page; the wheel and the other buttons do nothing.
    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        match (input.key == widget_key(), input.gesture) {
            (true, Gesture::Primary) => PieceAction::OpenPage(PageId::SYSMON),
            _ => PieceAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use celestina_paint::{IconKey, Theme};
    use celestina_ui::{NodeId, Tree, ViewKind};
    use taffy::{Dimension, LengthPercentage, LengthPercentageAuto};

    use super::*;
    use crate::{
        island::pages::NameOwner,
        pieces::{tests_support::sys_reading as reading, Axis, BarCx},
        providers::sysmon::SysReading,
    };

    fn with<R>(sysmon: Option<&SysReading>, f: impl FnOnce(&BarCx<'_>) -> R) -> R {
        let theme = Theme::dark();
        let owners = NameOwner::default();
        f(&BarCx {
            storage: &crate::pieces::NO_STORAGE,
            peripherals: &[],
            controls: None,
            theme: &theme,
            output: "DP-1",
            model: None,
            owners: &owners,
            do_not_disturb: false,
            history: &[],
            items: &[],
            tray_hidden: &[],
            tray_open: false,
            tray_peek: None,
            sysmon,
            weather: None,
            today: None,
            clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,
            connectivity: &crate::connectivity::state::ConnectivityState::default(),
            levels: crate::pieces::Levels::default(),
            phone: &celestina_shell::phone::PhoneState::Absent,
            media: &crate::island::pages::media::NO_MEDIA,
            updates: &crate::pieces::NO_UPDATES,
            recording: None,
            asking: None,
            live: &[],
        })
    }

    fn input<'a>(key: Key, gesture: Gesture, cx: &'a BarCx<'a>) -> PieceInput<'a> {
        PieceInput { key, gesture, cx }
    }

    #[test]
    fn without_a_reading_the_piece_is_absent() {
        assert!(with(None, |cx| Sysmon.bar(cx)).is_none());
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    fn node(v: &View, name: &str, slot: u64) -> View {
        find(v, Key::indexed(name, slot))
            .unwrap_or_else(|| panic!("{name} {slot}"))
            .clone()
    }

    fn widget(cpu: u8, ram: u8) -> View {
        let r = reading(cpu, ram);
        with(Some(&r), |cx| Sysmon.bar(cx)).expect("a widget")
    }

    fn any_text(v: &View) -> bool {
        matches!(v.kind, ViewKind::Text { .. }) || v.children.iter().any(any_text)
    }

    #[test]
    fn the_piece_shows_two_icons_with_meters_and_no_figure() {
        let v = widget(23, 41);
        assert_eq!(v.key, widget_key());
        assert!(v.interactive && v.focusable);
        assert!(!any_text(&v), "the bar shows no figure");
        let groups = find(&v, Key::named("sysmon-groups")).expect("the groups");
        assert_eq!(groups.style.gap.width, LengthPercentage::length(8.0));
        for (slot, name) in [(0, "cpu"), (1, "memory-stick")] {
            let group = node(&v, "sysmon-group", slot);
            assert_eq!(group.style.gap.width, LengthPercentage::length(4.0));
            assert_eq!(
                node(&v, "sysmon-icon", slot).kind,
                ViewKind::Icon {
                    key: IconKey::Semantic(name),
                    tint: Some(Role::TextHi),
                    size: 18.0,
                }
            );
            let track = node(&v, "sysmon-track", slot);
            assert_eq!(track.style.size.width, Dimension::length(4.0));
            assert_eq!(track.style.size.height, Dimension::length(14.0));
            assert!(matches!(
                track.kind,
                ViewKind::Box { fill: Some(Role::ControlFill), radius, .. } if radius == 2.0
            ));
            assert!(track.clip);
        }
    }

    #[test]
    fn each_group_takes_the_colour_of_its_own_value() {
        use Role::{Accent, Danger, TextHi};
        for (cpu, ram, roles) in [
            (79, 79, [TextHi, TextHi]),
            (79, 80, [TextHi, Accent]),
            (89, 90, [Accent, Danger]),
            (90, 10, [Danger, TextHi]),
            (100, 89, [Danger, Accent]),
        ] {
            let v = widget(cpu, ram);
            for (slot, role) in (0..).zip(roles) {
                let icon = node(&v, "sysmon-icon", slot);
                assert!(
                    matches!(icon.kind, ViewKind::Icon { tint, .. } if tint == Some(role)),
                    "icon {slot} at {cpu}, {ram}: {:?}",
                    icon.kind
                );
                let fill = node(&v, "sysmon-fill", slot);
                assert!(
                    matches!(fill.kind, ViewKind::Box { fill, radius, .. }
                        if fill == Some(role) && radius == 2.0),
                    "fill {slot} at {cpu}, {ram}: {:?}",
                    fill.kind
                );
            }
        }
    }

    #[test]
    fn a_meter_fills_to_its_percentage_with_a_six_percent_floor() {
        for (percent, height) in [(0, 0.84), (6, 0.84), (50, 7.0), (100, 14.0), (255, 14.0)] {
            let got = fill_height(percent);
            assert!((got - height).abs() < 0.001, "{percent}: {got}");
        }
        let v = widget(0, 50);
        for (slot, percent) in [(0, 0), (1, 50)] {
            let fill = node(&v, "sysmon-fill", slot);
            let height = fill_height(percent);
            assert_eq!(fill.style.size.height, Dimension::length(height));
            assert_eq!(
                fill.style.inset.top,
                LengthPercentageAuto::length(14.0 - height)
            );
        }
    }

    /// The node `name` of group `slot` in a laid-out tree.
    fn laid(tree: &Tree, name: &str, slot: u64) -> NodeId {
        tree.node_by_key(Key::indexed(name, slot))
            .unwrap_or_else(|| panic!("{name} {slot}"))
    }

    fn lay_out(tree: &mut Tree, view: View, at: Instant) {
        tree.apply(view, at);
        tree.layout_measured((400.0, 40.0), |_, _, _| (0.0, 0.0));
    }

    #[test]
    fn the_laid_out_fills_stand_on_their_tracks() {
        for (cpu, ram) in [(0, 23), (99, 100)] {
            let mut tree = Tree::new(false, &Theme::dark());
            lay_out(&mut tree, widget(cpu, ram), Instant::now());
            let groups = tree
                .node_by_key(Key::named("sysmon-groups"))
                .expect("the groups");
            assert_eq!(tree.rect(groups).w, 60.0);
            for slot in 0..2 {
                let track = tree.rect(laid(&tree, "sysmon-track", slot));
                let fill = tree.rect(laid(&tree, "sysmon-fill", slot));
                assert_eq!((track.w, track.h), (4.0, 14.0));
                assert_eq!((fill.x, fill.w), (track.x, track.w));
                assert_eq!(fill.y + fill.h, track.y + track.h, "at {cpu}, {ram}");
                assert!(fill.y >= track.y, "{fill:?} above {track:?}");
                assert!(fill.h >= 1.0, "{fill:?}");
            }
        }
    }

    #[test]
    fn a_falling_load_steps_the_meter() {
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_secs(10);
        let mut tree = Tree::new(false, &Theme::dark());
        lay_out(&mut tree, widget(90, 90), t0);
        lay_out(&mut tree, widget(10, 10), t1);
        for slot in 0..2 {
            let fill = laid(&tree, "sysmon-fill", slot);
            assert_eq!(tree.painted_rect(fill, t1), tree.rect(fill));
        }
        assert!(!tree.is_animating(t1), "a meter change is a step");
    }

    #[test]
    fn the_menu_subtitle_keeps_both_figures() {
        let r = reading(23, 41);
        let face = with(Some(&r), |cx| Sysmon.face(cx)).expect("a face");
        assert_eq!(face.text.as_deref(), Some("CPU 23% · RAM 41%"));
    }

    #[test]
    fn a_click_opens_the_page_and_nothing_else_does() {
        let r = reading(1, 1);
        with(Some(&r), |cx| {
            let act = |key, gesture| Sysmon.activate(&input(key, gesture, cx));
            assert_eq!(
                act(widget_key(), Gesture::Primary),
                PieceAction::OpenPage(PageId::SYSMON)
            );
            assert_eq!(act(widget_key(), Gesture::Middle), PieceAction::None);
            assert_eq!(act(widget_key(), Gesture::Context), PieceAction::None);
            assert_eq!(
                act(widget_key(), Gesture::Scroll(Axis::Vertical, 1)),
                PieceAction::None
            );
            assert_eq!(
                act(Key::named("other"), Gesture::Primary),
                PieceAction::None
            );
        });
    }

    #[test]
    fn the_piece_is_named_and_has_its_page() {
        assert_eq!(Sysmon.id().as_str(), "sysmon");
        assert_eq!(Sysmon.name(), "Sistema");
        assert_eq!(Sysmon.page().map(|e| e.id), Some(PageId::SYSMON));
    }
}
