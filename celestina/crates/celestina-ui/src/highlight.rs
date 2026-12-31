//! Highlights: which nodes draw hover, pressed and focus feedback, and how.
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use celestina_paint::{Rect, Role};

use crate::{
    anim::{Animated, Reduced},
    curve::LINEAR,
    tree::NodeId,
    view::Ink,
};

/// Which nodes draw hover, pressed and focus feedback; mirrored into the
/// tree by `Interaction` so the paint walk needs no other input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Highlight {
    pub hovered: Option<NodeId>,
    pub pressed: Option<NodeId>,
    pub focused: Option<NodeId>,
    /// Tab or Shift+Tab moved the focus and no pointer press came since:
    /// only then does the focused node draw its ring (focus-visible). A
    /// click, Space, an arrow or a shortcut leaves it off, so a click that
    /// hands the focus to a list, for its arrows to work, frames nothing.
    pub ring_shown: bool,
}

impl Highlight {
    /// Drops every entry `gone` says is no longer a live node.
    pub(crate) fn forget(&mut self, gone: impl Fn(NodeId) -> bool) {
        for field in [&mut self.hovered, &mut self.pressed, &mut self.focused] {
            if field.is_some_and(&gone) {
                *field = None;
            }
        }
    }
}

/// What a box is to the pointer, which picks the roles it lifts to
/// ([`crate::View::plate`]): a press reads below rest on a control and
/// above its hover on a piece or a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Plate {
    /// A button, field or other control: `ControlHover`, `ControlPressed`.
    #[default]
    Control,
    /// A piece of the bar: `PieceHover`, `PiecePressed`.
    Piece,
    /// A row of a list or a menu: `RowHover`, `RowPressed`.
    Row,
    /// An input box: a place to type, not a button. The pointer and a press
    /// change nothing by themselves: it draws its own states.
    Field,
}

impl Plate {
    /// The roles a box of this plate lifts to: (hover, pressed).
    fn lift(self) -> (Role, Role) {
        match self {
            Plate::Control | Plate::Field => (Role::ControlHover, Role::ControlPressed),
            Plate::Piece => (Role::PieceHover, Role::PiecePressed),
            Plate::Row => (Role::RowHover, Role::RowPressed),
        }
    }
}

/// The focus ring's stroke width.
pub const FOCUS_WIDTH: f32 = celestina_tokens::generated::border::FOCUS;
/// How far inside the node the ring's outer edge sits.
pub(crate) const FOCUS_INSET: f32 = 2.0;

/// Whether `fill` is the quiet plate the pointer lift replaces: no fill, or
/// the control fill on a control or a piece. Any other fill (the accent, the
/// danger tone) is the box's own colour and is kept under the pointer, as is
/// a row's control fill: that is the row's own selection.
fn is_plate(fill: Option<Role>, plate: Plate) -> bool {
    match fill {
        None => true,
        Some(Role::ControlFill) => plate != Plate::Row,
        Some(_) => false,
    }
}

/// The fill a box is drawn with: an interactive box with no fill or the
/// control fill lifts to its `plate`'s pressed role while pressed and its
/// hover role while hovered (the pointer lift); any other box keeps its
/// fill, and an interactive one gets [`box_wash`] on top.
pub(crate) fn box_fill(
    fill: Option<Role>,
    plate: Plate,
    interactive: bool,
    hovered: bool,
    pressed: bool,
) -> Option<Role> {
    if !interactive || plate == Plate::Field || !is_plate(fill, plate) {
        return fill;
    }
    let (hover, press) = plate.lift();
    if pressed {
        Some(press)
    } else if hovered {
        Some(hover)
    } else {
        fill
    }
}

/// The wash drawn over a box whose own fill is kept under the pointer: its
/// `plate`'s press and hover roles, so a coloured button still reacts and
/// keeps its colour. `None` for a plain box, a control plate (which
/// [`box_fill`] swaps instead) and an idle one.
pub(crate) fn box_wash(
    fill: Option<Role>,
    plate: Plate,
    interactive: bool,
    hovered: bool,
    pressed: bool,
) -> Option<Role> {
    if !interactive || plate == Plate::Field || is_plate(fill, plate) {
        return None;
    }
    let (hover, press) = plate.lift();
    if pressed {
        Some(press)
    } else if hovered {
        Some(hover)
    } else {
        None
    }
}

/// The hairline a box strokes 1 px inside its edge, from the fill it is
/// `shown` with ([`box_fill`]) on its `plate` (DESIGN.md §5.2): a card has
/// `HairlineCard`, a control at rest `HairlineControl` and under the pointer
/// `HairlineControlHover`; a pressed control drops below rest and loses it.
/// Only an `interactive` box is a control: a track, a meter or a scroll
/// thumb painted with a control fill has no hairline. A piece of the bar, a
/// row, any other fill and a box with a `stroke` of its own (that is its only
/// edge) have none either.
pub(crate) fn box_hairline(
    shown: Option<Role>,
    plate: Plate,
    interactive: bool,
    stroked: bool,
) -> Option<Role> {
    if stroked || plate != Plate::Control {
        return None;
    }
    match shown? {
        Role::Card => Some(Role::HairlineCard),
        Role::ControlFill if interactive => Some(Role::HairlineControl),
        Role::ControlHover if interactive => Some(Role::HairlineControlHover),
        _ => None,
    }
}

/// How far one box of a swapping tree is under the pointer and held down,
/// each 0..=1: an app's plates reach a new state over the fast step at
/// constant speed, as its controls' own parts do (`state_amounts`), where
/// the shell's swap at once.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lift {
    pub id: NodeId,
    hover: Animated,
    press: Animated,
}

impl Lift {
    /// The amounts at `now`: (hover, press).
    pub fn at(&self, now: Instant) -> (f32, f32) {
        (self.hover.value(now), self.press.value(now))
    }

    fn is_animating(&self, now: Instant) -> bool {
        self.hover.is_animating(now) || self.press.is_animating(now)
    }
}

/// Retargets `lifts` to the highlight `h` at `now` over `fast`: the hovered
/// and pressed boxes glide up, the others down (in one step under
/// `reduced`, as a control's glides); a box back at rest is forgotten.
pub(crate) fn glide_lifts(
    lifts: &mut Vec<Lift>,
    h: Highlight,
    (fast, reduced): (Duration, Reduced),
    now: Instant,
) {
    for id in [h.hovered, h.pressed].into_iter().flatten() {
        if !lifts.iter().any(|lift| lift.id == id) {
            lifts.push(Lift {
                id,
                hover: Animated::new(0.0),
                press: Animated::new(0.0),
            });
        }
    }
    let amount = |on: bool| if on { 1.0 } else { 0.0 };
    for lift in lifts.iter_mut() {
        let (hover, press) = (h.hovered == Some(lift.id), h.pressed == Some(lift.id));
        lift.hover
            .animate_to(amount(hover), fast, LINEAR, now, reduced);
        lift.press
            .animate_to(amount(press), fast, LINEAR, now, reduced);
    }
    lifts.retain(|lift| {
        lift.hover.target() > 0.0 || lift.press.target() > 0.0 || lift.is_animating(now)
    });
}

/// Whether a lift of `lifts` still glides at `now`.
pub(crate) fn lifts_moving(lifts: &[Lift], now: Instant) -> bool {
    lifts.iter().any(|lift| lift.is_animating(now))
}

/// The fill and the wash of a box whose lift glides, `hover` and `press` of
/// the way (0..=1): what [`box_fill`] and [`box_wash`] swap to, mixed in.
/// A box with no fill lifts from transparent.
pub(crate) fn gliding_inks(
    fill: Option<Role>,
    plate: Plate,
    (hover, press): (f32, f32),
) -> (Option<Ink>, Option<Ink>) {
    if plate == Plate::Field {
        return (fill.map(Ink::of), None);
    }
    let (up, down) = plate.lift();
    let lift = |rest: Option<Role>| {
        if press > 0.0 {
            Ink::mixed(up, down, press)
        } else {
            match rest {
                Some(rest) => Ink::mixed(rest, up, hover),
                None => Ink::of(up).alpha(hover),
            }
        }
    };
    if is_plate(fill, plate) {
        (Some(lift(fill)), None)
    } else {
        let wash = (hover > 0.0 || press > 0.0).then(|| lift(None));
        (fill.map(Ink::of), wash)
    }
}

/// The width of a box's hairline, px.
pub(crate) const HAIRLINE_WIDTH: f32 = 1.0;

/// The rect and radius the focus ring of a node at `rect` with corner
/// `radius` is stroked on: the stroke is centred on that rect, so its outer
/// edge is `FOCUS_INSET` inside the node. Public so a product that marks a
/// node the tree does not focus (the launcher's selected row) strokes the
/// same ring.
pub fn focus_ring(rect: Rect, radius: f32) -> (Rect, f32) {
    let inset = FOCUS_INSET + FOCUS_WIDTH / 2.0;
    let ring = Rect {
        x: rect.x + inset,
        y: rect.y + inset,
        w: (rect.w - 2.0 * inset).max(0.0),
        h: (rect.h - 2.0 * inset).max(0.0),
    };
    (ring, (radius - inset).max(0.0))
}

/// The ring of a node that keeps what it holds clear of it
/// ([`crate::View::ring_outside`]): the stroke's outer edge sits `outset`
/// beyond the node, and its corners grow with it.
pub(crate) fn focus_ring_outside(rect: Rect, radius: f32, outset: f32) -> (Rect, f32) {
    let grow = outset - FOCUS_WIDTH / 2.0;
    let ring = Rect {
        x: rect.x - grow,
        y: rect.y - grow,
        w: (rect.w + 2.0 * grow).max(0.0),
        h: (rect.h + 2.0 * grow).max(0.0),
    };
    (ring, (radius + grow).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Rect = Rect {
        x: 10.0,
        y: 20.0,
        w: 100.0,
        h: 40.0,
    };

    /// Each plate and the roles it lifts to: (hover, pressed).
    const PLATES: [(Plate, Role, Role); 3] = [
        (Plate::Control, Role::ControlHover, Role::ControlPressed),
        (Plate::Piece, Role::PieceHover, Role::PiecePressed),
        (Plate::Row, Role::RowHover, Role::RowPressed),
    ];

    #[test]
    fn interactive_boxes_lift_on_hover_and_press() {
        let fill = Some(Role::ControlFill);
        let c = Plate::Control;
        assert_eq!(
            box_fill(fill, c, false, true, true),
            fill,
            "not interactive"
        );
        assert_eq!(box_fill(fill, c, true, false, false), fill);
        assert_eq!(box_fill(None, c, true, false, false), None);
        assert_eq!(
            box_fill(fill, c, true, true, false),
            Some(Role::ControlHover)
        );
        assert_eq!(
            box_fill(None, c, true, true, false),
            Some(Role::ControlHover)
        );
        assert_eq!(
            box_fill(fill, c, true, true, true),
            Some(Role::ControlPressed)
        );
        assert_eq!(
            box_fill(fill, c, true, false, true),
            Some(Role::ControlPressed)
        );
    }

    #[test]
    fn each_plate_lifts_to_its_own_hover_and_pressed_roles() {
        for (plate, hover, pressed) in PLATES {
            // A row's control fill is its selection, kept (see below).
            let fills: &[Option<Role>] = if plate == Plate::Row {
                &[None]
            } else {
                &[None, Some(Role::ControlFill)]
            };
            for &fill in fills {
                assert_eq!(box_fill(fill, plate, true, false, false), fill, "{plate:?}");
                assert_eq!(
                    box_fill(fill, plate, true, true, false),
                    Some(hover),
                    "{plate:?}"
                );
                assert_eq!(
                    box_fill(fill, plate, true, true, true),
                    Some(pressed),
                    "{plate:?}"
                );
                assert_eq!(
                    box_fill(fill, plate, true, false, true),
                    Some(pressed),
                    "{plate:?}"
                );
                assert_eq!(box_fill(fill, plate, false, true, true), fill, "{plate:?}");
            }
        }
        assert_eq!(Plate::default(), Plate::Control);
    }

    #[test]
    fn a_coloured_fill_keeps_its_colour_under_the_pointer_with_a_wash_on_top() {
        for (plate, hover, pressed) in PLATES {
            for fill in [Role::Accent, Role::Danger] {
                let some = Some(fill);
                for (hovered, held) in [(false, false), (true, false), (true, true), (false, true)]
                {
                    assert_eq!(box_fill(some, plate, true, hovered, held), some, "{fill:?}");
                }
                assert_eq!(box_wash(some, plate, true, false, false), None);
                assert_eq!(box_wash(some, plate, true, true, false), Some(hover));
                assert_eq!(box_wash(some, plate, true, true, true), Some(pressed));
                assert_eq!(box_wash(some, plate, true, false, true), Some(pressed));
                assert_eq!(
                    box_wash(some, plate, false, true, true),
                    None,
                    "not interactive"
                );
            }
            // A plate is swapped, never washed.
            assert_eq!(box_wash(None, plate, true, true, true), None);
            if plate != Plate::Row {
                let fill = Some(Role::ControlFill);
                assert_eq!(box_wash(fill, plate, true, true, true), None);
            }
        }
    }

    #[test]
    fn a_selected_row_keeps_its_control_fill_with_the_row_wash_on_top() {
        let fill = Some(Role::ControlFill);
        let row = Plate::Row;
        for (hovered, pressed) in [(false, false), (true, false), (true, true), (false, true)] {
            assert_eq!(box_fill(fill, row, true, hovered, pressed), fill);
        }
        assert_eq!(box_wash(fill, row, true, false, false), None);
        assert_eq!(box_wash(fill, row, true, true, false), Some(Role::RowHover));
        assert_eq!(
            box_wash(fill, row, true, true, true),
            Some(Role::RowPressed)
        );
        assert_eq!(
            box_wash(fill, row, true, false, true),
            Some(Role::RowPressed)
        );
        assert_eq!(
            box_wash(fill, row, false, true, true),
            None,
            "not interactive"
        );
    }

    #[test]
    fn a_control_or_card_strokes_the_hairline_of_its_level() {
        let c = Plate::Control;
        assert_eq!(
            box_hairline(Some(Role::ControlFill), c, true, false),
            Some(Role::HairlineControl)
        );
        assert_eq!(
            box_hairline(Some(Role::ControlHover), c, true, false),
            Some(Role::HairlineControlHover)
        );
        assert_eq!(
            box_hairline(Some(Role::ControlPressed), c, true, false),
            None,
            "a press drops the hairline"
        );
        assert_eq!(
            box_hairline(Some(Role::Card), c, true, false),
            Some(Role::HairlineCard)
        );
    }

    #[test]
    fn every_other_fill_has_no_hairline() {
        for fill in [
            None,
            Some(Role::Accent),
            Some(Role::AccentSoft),
            Some(Role::Danger),
            Some(Role::PieceHover),
            Some(Role::PiecePressed),
            Some(Role::RowHover),
            Some(Role::RowPressed),
            Some(Role::MediaScrim),
        ] {
            assert_eq!(
                box_hairline(fill, Plate::Control, true, false),
                None,
                "{fill:?}"
            );
        }
    }

    #[test]
    fn pieces_rows_and_stroked_boxes_get_no_hairline() {
        for fill in [Role::ControlFill, Role::ControlHover, Role::Card] {
            for plate in [Plate::Piece, Plate::Row] {
                assert_eq!(
                    box_hairline(Some(fill), plate, true, false),
                    None,
                    "{plate:?}"
                );
            }
            assert_eq!(
                box_hairline(Some(fill), Plate::Control, true, true),
                None,
                "an own stroke is the box's only edge"
            );
        }
    }

    #[test]
    fn a_control_hairline_follows_the_pointer_lift() {
        let c = Plate::Control;
        let shown = |fill, hovered, pressed| {
            let shown = box_fill(fill, c, true, hovered, pressed);
            box_hairline(shown, c, true, false)
        };
        let rest = Some(Role::ControlFill);
        assert_eq!(shown(rest, false, false), Some(Role::HairlineControl));
        assert_eq!(shown(rest, true, false), Some(Role::HairlineControlHover));
        assert_eq!(shown(rest, true, true), None);
        // A ghost control has no edge at rest and lifts to one.
        assert_eq!(shown(None, false, false), None);
        assert_eq!(shown(None, true, false), Some(Role::HairlineControlHover));
        assert_eq!(shown(None, false, true), None);
    }

    #[test]
    fn the_focus_ring_is_two_px_two_px_inside() {
        let (ring, radius) = focus_ring(R, 10.0);
        // The stroke is centred on the ring rect: its outer edge is 2 px in.
        assert_eq!((ring.x, ring.y, ring.w, ring.h), (13.0, 23.0, 94.0, 34.0));
        assert_eq!(radius, 7.0);
        assert_eq!(FOCUS_WIDTH, 2.0);
        let tiny = Rect {
            x: 0.0,
            y: 0.0,
            w: 2.0,
            h: 2.0,
        };
        let (ring, radius) = focus_ring(tiny, 0.0);
        assert_eq!((ring.w, ring.h, radius), (0.0, 0.0, 0.0));
    }

    #[test]
    fn a_ring_outside_a_node_lies_beyond_it_by_its_outset() {
        // The stroke is centred 3 px out, so its outer edge is 4 px out
        // and its inner edge 2 px out, with the corners following.
        let (ring, radius) = focus_ring_outside(R, 8.0, 4.0);
        assert_eq!((ring.x, ring.y, ring.w, ring.h), (7.0, 17.0, 106.0, 46.0));
        assert_eq!(radius, 11.0);
    }

    #[test]
    fn pruning_drops_only_the_removed_ids() {
        let mut h = Highlight {
            hovered: Some(1),
            pressed: Some(2),
            focused: Some(3),
            ring_shown: false,
        };
        h.forget(|id| id == 2);
        assert_eq!(
            h,
            Highlight {
                hovered: Some(1),
                pressed: None,
                focused: Some(3),
                ring_shown: false,
            }
        );
    }

    #[test]
    fn a_box_that_is_not_interactive_is_no_control_and_has_no_control_hairline() {
        for fill in [Role::ControlFill, Role::ControlHover] {
            assert_eq!(
                box_hairline(Some(fill), Plate::Control, false, false),
                None,
                "a track, a meter or a thumb: {fill:?}"
            );
        }
        assert_eq!(
            box_hairline(Some(Role::Card), Plate::Control, false, false),
            Some(Role::HairlineCard),
            "a card is a level whether or not it is interactive"
        );
    }
}
