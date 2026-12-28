//! Zone geometry, in logical px and without GL: where the zone capsules and
//! the Island sit on an output `output_w` wide (spec §6.2, decision 3).
//!
//! The Island is centred on the output. The centre zone's other pieces sit
//! in capsules either side of it; `start` and `end` hug the output's edges.
//! A zone with nothing to show has no rect. When the zones do not fit, the
//! inner capsules keep their width and the outer ones give way, down to
//! nothing, so no capsule ever overlaps its neighbour or leaves the output.
//! The media capsule follows `start` and never narrows: without room for its
//! whole width it has no rect. The phone capsule follows it the same way,
//! in its compact form when only that fits (PHONE-BAR-1). The live capsules
//! end a gap before `end`, at their whole width; the last ones are left out
//! when they do not all fit (CEL-D-052).

use celestina_paint::{Rect, Theme};
use celestina_wayland::Anchoring;

use crate::{
    bar::view::LIVE_ZONE,
    island::state::{CAPSULE_H, TOP_GAP},
    pieces::live::MAX_CAPSULES,
};

/// The measured content width of each capsule, in logical px. A zone with
/// nothing to show is `0.0`; so is any width that is not a positive finite
/// number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ZoneWidths {
    pub start: f32,
    pub centre_left: f32,
    /// The Island capsule's current width (it grows with its page).
    pub island: f32,
    pub centre_right: f32,
    pub end: f32,
    pub media: f32,
    /// The recording capsule's width; `0.0` while nothing records.
    pub recording: f32,
    /// The phone capsule's width, whole and compact; `0.0` without a phone.
    pub phone: f32,
    pub phone_compact: f32,
    /// The transfer capsule's width; `0.0` while no file arrives.
    pub transfer: f32,
    /// The live capsules' widths, in order; `0.0` from the first unused one.
    pub live: [f32; MAX_CAPSULES],
}

/// Where each capsule sits. `None` is a zone that draws no capsule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub start: Option<Rect>,
    pub centre_left: Option<Rect>,
    pub island: Rect,
    pub centre_right: Option<Rect>,
    pub end: Option<Rect>,
    pub media: Option<Rect>,
    /// The recording capsule, left of the Island.
    pub recording: Option<Rect>,
    /// The phone capsule, after the media one; `phone_compact` when it is
    /// the compact form's rect.
    pub phone: Option<Rect>,
    pub phone_compact: bool,
    /// The transfer capsule, after the phone's.
    pub transfer: Option<Rect>,
    /// The live capsules, left to right, before the end one.
    pub live: [Option<Rect>; MAX_CAPSULES],
}

impl Placement {
    /// The rect of zone `zone`'s capsule, zones numbered as
    /// [`crate::bar::view::zone_key`] takes them. `None` for a zone with no
    /// capsule.
    #[must_use]
    pub fn zone(&self, zone: usize) -> Option<Rect> {
        if let Some(place) = zone.checked_sub(LIVE_ZONE) {
            return self.live.get(place).copied().flatten();
        }
        let zones: [_; LIVE_ZONE] = [
            self.start,
            self.centre_left,
            self.centre_right,
            self.end,
            self.media,
            self.recording,
            self.phone,
            self.transfer,
        ];
        zones.get(zone).copied().flatten()
    }

    /// Every placed capsule, left to right, the Island included.
    #[must_use]
    pub fn rects(&self) -> Vec<Rect> {
        [
            self.start,
            self.media,
            self.phone,
            self.transfer,
            self.centre_left,
            self.recording,
            Some(self.island),
            self.centre_right,
        ]
        .into_iter()
        .chain(self.live)
        .chain([self.end])
        .flatten()
        .collect()
    }
}

/// How the bar's layer surface is anchored. The wayland runtime maps this to
/// its own `Anchoring`; changing the bar's edge is this function's change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchors {
    pub top: bool,
    pub left: bool,
    pub right: bool,
    pub bottom: bool,
}

/// The surface anchoring: the top edge, across the whole output.
#[must_use]
pub const fn anchors() -> Anchors {
    Anchors {
        top: true,
        left: true,
        right: true,
        bottom: false,
    }
}

/// The runtime's anchoring for [`anchors`]: the top edge across the output
/// is [`Anchoring::TopWide`].
#[must_use]
pub const fn anchoring() -> Anchoring {
    let a = anchors();
    match (a.top, a.left, a.right, a.bottom) {
        (true, false, false, false) => Anchoring::Top,
        (true, true, true, true) => Anchoring::Fill,
        (false, false, false, false) => Anchoring::Centred,
        // The runtime knows no other set of edges; the bar's is top-wide.
        _ => Anchoring::TopWide,
    }
}

/// The space between the output's edge and the outermost capsule.
#[must_use]
pub fn edge_margin(_theme: &Theme) -> f32 {
    super::EDGE
}

/// The least space between two neighbouring capsules.
#[must_use]
pub fn min_gap(_theme: &Theme) -> f32 {
    super::APART
}

/// `w` if it is a positive finite number, else nothing.
fn sane(w: f32) -> f32 {
    if w.is_finite() && w > 0.0 {
        w
    } else {
        0.0
    }
}

/// The capsule's rect, or `None` when no width is left for it.
fn capsule(x: f32, w: f32) -> Option<Rect> {
    (w > 0.0).then_some(Rect {
        x,
        y: TOP_GAP,
        w,
        h: CAPSULE_H,
    })
}

/// Places the capsules on an output `output_w` logical px wide.
///
/// The Island keeps its width (up to the output's) and sits exactly in the
/// middle. The centre capsules come next to it, each a gap away; the outer
/// capsules take what is left between the margin and their inner neighbour.
/// The media capsule takes its whole width a gap after `start` (at the margin
/// without one), if it then still ends a gap before the capsules in the
/// middle.
#[must_use]
pub fn place(theme: &Theme, output_w: f32, widths: ZoneWidths) -> Placement {
    let output_w = sane(output_w);
    let margin = edge_margin(theme);
    let gap = min_gap(theme);

    let island_w = sane(widths.island).min(output_w);
    let island = Rect {
        x: (output_w - island_w) / 2.0,
        y: TOP_GAP,
        w: island_w,
        h: CAPSULE_H,
    };
    let island_right = island.x + island.w;

    // The left side, inner to outer. The recording capsule is the nearest
    // the Island and keeps its width; with no room for it whole it has no
    // rect.
    let recording = {
        let w = sane(widths.recording);
        capsule(island.x - gap - w, w).filter(|r| r.x >= margin)
    };
    let inner_left = recording.map_or(island.x, |r| r.x);
    let centre_left = {
        let w = sane(widths.centre_left).min(inner_left - gap - margin);
        capsule(inner_left - gap - w.max(0.0), w.max(0.0))
    };
    let left_edge = centre_left.map_or(inner_left, |r| r.x);
    let start = {
        let w = sane(widths.start).min(left_edge - gap - margin).max(0.0);
        capsule(margin, w)
    };
    let media = {
        let x = start.map_or(margin, |r| r.x + r.w + gap);
        capsule(x, sane(widths.media)).filter(|r| r.x + r.w <= left_edge - gap)
    };
    let (phone, phone_compact) = {
        let x = media.or(start).map_or(margin, |r| r.x + r.w + gap);
        let fits = |w: f32| capsule(x, sane(w)).filter(|r| r.x + r.w <= left_edge - gap);
        match fits(widths.phone) {
            Some(rect) => (Some(rect), false),
            None => (fits(widths.phone_compact), true),
        }
    };
    let transfer = {
        let x = phone
            .or(media)
            .or(start)
            .map_or(margin, |r| r.x + r.w + gap);
        capsule(x, sane(widths.transfer)).filter(|r| r.x + r.w <= left_edge - gap)
    };

    // The right side, mirrored.
    let centre_right = {
        let x = island_right + gap;
        let w = sane(widths.centre_right)
            .min(output_w - margin - x)
            .max(0.0);
        capsule(x, w)
    };
    let right_edge = centre_right.map_or(island_right, |r| r.x + r.w);
    let end = {
        let w = sane(widths.end)
            .min(output_w - margin - (right_edge + gap))
            .max(0.0);
        capsule(output_w - margin - w, w)
    };
    let live_right = end.map_or(output_w - margin, |r| r.x - gap);
    let live = place_live(widths.live, right_edge + gap, live_right, gap);

    Placement {
        start,
        centre_left,
        island,
        centre_right,
        end,
        media,
        recording,
        phone,
        phone_compact: phone.is_some() && phone_compact,
        transfer,
        live,
    }
}

/// The live capsules `gap` apart, the last one ending at `right`: as many as
/// fit whole from `left`, the first ones kept.
fn place_live(
    widths: [f32; MAX_CAPSULES],
    left: f32,
    right: f32,
    gap: f32,
) -> [Option<Rect>; MAX_CAPSULES] {
    let widths = widths.map(sane);
    let span = |kept: usize| widths[..kept].iter().map(|w| w + gap).sum::<f32>() - gap;
    let used = widths.iter().take_while(|w| **w > 0.0).count();
    let kept = (1..=used)
        .rev()
        .find(|&kept| span(kept) <= right - left)
        .unwrap_or(0);
    let mut x = right - span(kept);
    std::array::from_fn(|place| {
        let w = widths[place];
        let rect = (place < kept).then(|| capsule(x, w)).flatten();
        x += w + gap;
        rect
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bar::view::{NOW_BAR_W, ZONE_COUNT};

    fn theme() -> Theme {
        Theme::dark()
    }

    fn widths(start: f32, cl: f32, cr: f32, end: f32) -> ZoneWidths {
        ZoneWidths {
            start,
            centre_left: cl,
            island: 140.0,
            centre_right: cr,
            end,
            media: 0.0,
            recording: 0.0,
            phone: 0.0,
            phone_compact: 0.0,
            transfer: 0.0,
            live: [0.0; MAX_CAPSULES],
        }
    }

    /// [`widths`] with a Now Bar.
    fn with_now(start: f32, cl: f32, cr: f32, end: f32) -> ZoneWidths {
        ZoneWidths {
            media: NOW_BAR_W,
            ..widths(start, cl, cr, end)
        }
    }

    /// The output widths of 1920, 2560 and 3840 px at scale 1.0 and 1.5.
    fn outputs() -> Vec<f32> {
        let mut all = Vec::new();
        for physical in [1920.0_f32, 2560.0, 3840.0] {
            for scale in [1.0_f32, 1.5] {
                all.push(physical / scale);
            }
        }
        all
    }

    fn assert_island_centred(p: &Placement, w: f32) {
        let centre = p.island.x + p.island.w / 2.0;
        assert!((centre - w / 2.0).abs() < 1e-3, "{centre} vs {}", w / 2.0);
    }

    fn assert_clear(p: &Placement, w: f32, gap: f32) {
        let rects = p.rects();
        for r in &rects {
            assert!(r.x >= -1e-3 && r.x + r.w <= w + 1e-3, "{r:?} on {w}");
            assert_eq!((r.y, r.h), (TOP_GAP, CAPSULE_H));
        }
        for pair in rects.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            assert!(b.x - (a.x + a.w) >= gap - 1e-3, "{a:?} touches {b:?}");
        }
    }

    #[test]
    fn the_island_is_exactly_centred_at_every_output_size() {
        for w in outputs() {
            let p = place(&theme(), w, widths(200.0, 0.0, 0.0, 300.0));
            assert_island_centred(&p, w);
            assert_eq!(p.island.w, 140.0);
        }
    }

    #[test]
    fn the_outer_zones_hug_the_margins_and_clear_each_other() {
        let t = theme();
        for w in outputs() {
            let p = place(&t, w, widths(200.0, 90.0, 110.0, 300.0));
            let start = p.start.expect("start");
            let end = p.end.expect("end");
            assert_eq!(start.x, edge_margin(&t));
            assert!((end.x + end.w - (w - edge_margin(&t))).abs() < 1e-3);
            assert_eq!((start.w, end.w), (200.0, 300.0));
            assert_eq!(p.centre_left.map(|r| r.w), Some(90.0));
            assert_eq!(p.centre_right.map(|r| r.w), Some(110.0));
            assert_clear(&p, w, min_gap(&t));
            assert_island_centred(&p, w);
        }
    }

    #[test]
    fn a_zone_with_nothing_has_no_rect() {
        let p = place(&theme(), 1920.0, widths(0.0, 0.0, 0.0, 0.0));
        assert_eq!(
            (p.start, p.media, p.centre_left, p.centre_right, p.end),
            (None, None, None, None, None)
        );
        assert_eq!(p.rects(), [p.island]);
        for bad in [-5.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let widths = ZoneWidths {
                media: bad,
                ..widths(bad, bad, bad, bad)
            };
            let p = place(&theme(), 1920.0, widths);
            assert_eq!(p.rects().len(), 1, "{bad}");
        }
    }

    #[test]
    fn outer_zones_give_way_when_the_output_is_too_narrow() {
        let t = theme();
        let w = 600.0;
        let p = place(&t, w, widths(900.0, 0.0, 0.0, 900.0));
        let start = p.start.expect("start is clamped, not dropped");
        let end = p.end.expect("end is clamped, not dropped");
        assert!(start.w < 900.0 && end.w < 900.0);
        // The free space either side of the Island, minus margin and gap.
        let free = p.island.x - edge_margin(&t) - min_gap(&t);
        assert!((start.w - free).abs() < 1e-3);
        assert_clear(&p, w, min_gap(&t));
        assert_island_centred(&p, w);
    }

    #[test]
    fn the_inner_capsules_keep_their_width_and_the_outer_ones_yield_first() {
        let t = theme();
        let w = 700.0;
        let p = place(&t, w, widths(500.0, 120.0, 120.0, 500.0));
        assert_eq!(p.centre_left.map(|r| r.w), Some(120.0));
        assert_eq!(p.centre_right.map(|r| r.w), Some(120.0));
        assert_clear(&p, w, min_gap(&t));
        // Squeezed further, the outer zones vanish before the inner ones shrink.
        let p = place(&t, 440.0, widths(500.0, 120.0, 120.0, 500.0));
        assert!(p.start.is_none() && p.end.is_none());
        assert_eq!(p.centre_left.map(|r| r.w), Some(120.0));
        assert_clear(&p, 440.0, min_gap(&t));
    }

    #[test]
    fn a_hostile_width_never_leaves_the_output() {
        let t = theme();
        for w in [0.0, 1.0, 100.0, 1920.0] {
            let p = place(
                &t,
                w,
                ZoneWidths {
                    start: 1e9,
                    centre_left: 1e9,
                    island: 1e9,
                    centre_right: 1e9,
                    end: 1e9,
                    media: 1e9,
                    recording: 1e9,
                    phone: 1e9,
                    phone_compact: 1e9,
                    transfer: 1e9,
                    live: [1e9; MAX_CAPSULES],
                },
            );
            assert!(p.island.w <= w.max(0.0));
            assert_clear(&p, w, 0.0);
        }
    }

    #[test]
    fn the_now_bar_sits_after_the_start_capsule_at_the_gap() {
        let t = theme();
        let p = place(&t, 2560.0, with_now(150.0, 90.0, 110.0, 300.0));
        let media = p.media.expect("media");
        assert_eq!(media.x, 16.0 + 150.0 + 12.0);
        assert_eq!((media.y, media.w, media.h), (TOP_GAP, 282.0, CAPSULE_H));
        assert_eq!(p.rects()[1], media, "second from the left");
        let zones = [p.start, p.centre_left, p.centre_right, p.end, p.media];
        for (zone, rect) in zones.into_iter().enumerate() {
            assert_eq!(p.zone(zone), rect, "zone {zone}");
        }
        assert_eq!(p.zone(ZONE_COUNT), None);
        // The other capsules are where they are without it.
        let bare = place(&t, 2560.0, widths(150.0, 90.0, 110.0, 300.0));
        assert_eq!(Placement { media: None, ..p }, bare);
        assert_clear(&p, 2560.0, min_gap(&t));
    }

    #[test]
    fn without_a_start_capsule_it_sits_at_the_edge_margin() {
        let t = theme();
        let p = place(&t, 2560.0, with_now(0.0, 0.0, 0.0, 300.0));
        assert!(p.start.is_none());
        let media = p.media.expect("media");
        assert_eq!((media.x, media.w), (edge_margin(&t), NOW_BAR_W));
    }

    #[test]
    fn it_is_left_out_when_its_whole_width_does_not_fit() {
        let t = theme();
        // Before the Island (140 wide): 16 + 150 + 12 + 282 + 12 = 472 from
        // the left edge to the Island, so 1084 is the narrowest output.
        let widths_at = with_now(150.0, 0.0, 0.0, 0.0);
        assert_eq!(
            place(&t, 1084.0, widths_at).media.map(|r| r.w),
            Some(NOW_BAR_W)
        );
        let out = place(&t, 1083.0, widths_at);
        assert!(out.media.is_none(), "never narrower: left out");
        assert_eq!(out.start.map(|r| r.w), Some(150.0), "start is as today");
        // Before the centre-left capsule: 90 and its gap further.
        let widths_at = with_now(150.0, 90.0, 0.0, 0.0);
        assert!(place(&t, 1288.0, widths_at).media.is_some());
        assert!(place(&t, 1287.0, widths_at).media.is_none());
        // A start capsule that fills its side leaves no room.
        assert!(place(&t, 1920.0, with_now(5000.0, 0.0, 0.0, 0.0))
            .media
            .is_none());
    }

    #[test]
    fn no_capsules_overlap_on_any_output_width_with_a_now_bar() {
        let t = theme();
        let gap = min_gap(&t);
        let sweep = (0..=4000_u16).map(f32::from).chain(outputs());
        for w in sweep {
            for widths in [
                with_now(150.0, 90.0, 110.0, 300.0),
                with_now(0.0, 0.0, 0.0, 300.0),
                with_now(900.0, 120.0, 0.0, 0.0),
            ] {
                let p = place(&t, w, widths);
                assert_clear(&p, w, gap);
                let left_edge = p.centre_left.map_or(p.island.x, |r| r.x);
                let x = p.start.map_or(edge_margin(&t), |r| r.x + r.w + gap);
                let fits = x + NOW_BAR_W <= left_edge - gap;
                assert_eq!(p.media.is_some(), fits, "on {w}: {p:?}");
            }
        }
    }

    /// [`with_now`] with a phone: its whole capsule 297 wide, compact 113.
    fn with_phone(start: f32, cl: f32) -> ZoneWidths {
        ZoneWidths {
            phone: 297.0,
            phone_compact: 113.0,
            ..with_now(start, cl, 0.0, 0.0)
        }
    }

    #[test]
    fn the_phone_capsule_follows_the_now_bar_and_falls_back_to_compact() {
        let t = theme();
        let p = place(&t, 2560.0, with_phone(150.0, 90.0));
        let (media, phone) = (p.media.expect("media"), p.phone.expect("phone"));
        assert_eq!(phone.x, media.x + media.w + 12.0);
        assert_eq!((phone.w, p.phone_compact), (297.0, false));
        assert_eq!(p.zone(crate::bar::view::PHONE_ZONE), Some(phone));
        assert_eq!(p.rects()[2], phone, "third from the left");
        assert_clear(&p, 2560.0, min_gap(&t));
        // Without a Now Bar it follows start; without start, the margin.
        let alone = ZoneWidths {
            media: 0.0,
            ..with_phone(150.0, 0.0)
        };
        assert_eq!(
            place(&t, 2560.0, alone).phone.map(|r| r.x),
            Some(16.0 + 150.0 + 12.0)
        );
        let bare = ZoneWidths {
            start: 0.0,
            ..alone
        };
        assert_eq!(
            place(&t, 2560.0, bare).phone.map(|r| r.x),
            Some(edge_margin(&t))
        );
        // The Island (140) is at (w - 140) / 2; the media capsule ends at
        // 16 + 150 + 12 + 282 = 460, so the whole phone capsule needs
        // 460 + 12 + 297 + 12 = 781 to the Island's left, w >= 1702.
        let at = |w: f32| place(&t, w, with_phone(150.0, 0.0));
        assert_eq!(at(1702.0).phone.map(|r| r.w), Some(297.0));
        let squeezed = at(1701.0);
        assert_eq!(
            (squeezed.phone.map(|r| r.w), squeezed.phone_compact),
            (Some(113.0), true)
        );
        assert!(squeezed.media.is_some(), "the Now Bar keeps its place");
        // Compact needs 460 + 12 + 113 + 12 = 597, w >= 1334.
        assert!(at(1334.0).phone.is_some());
        let gone = at(1333.0);
        assert!(gone.phone.is_none() && !gone.phone_compact);
    }

    #[test]
    fn no_capsules_overlap_on_any_output_width_with_a_phone() {
        let t = theme();
        for w in (0..=4000_u16).map(f32::from).chain(outputs()) {
            for widths in [
                with_phone(150.0, 90.0),
                with_phone(0.0, 0.0),
                with_phone(900.0, 0.0),
            ] {
                assert_clear(&place(&t, w, widths), w, min_gap(&t));
            }
        }
    }

    #[test]
    fn the_bar_is_anchored_across_the_top() {
        assert_eq!(
            anchors(),
            Anchors {
                top: true,
                left: true,
                right: true,
                bottom: false
            }
        );
    }

    #[test]
    fn the_runtime_anchors_the_bar_top_wide() {
        assert_eq!(anchoring(), Anchoring::TopWide);
    }

    #[test]
    fn the_transfer_capsule_follows_the_phone_capsule_and_never_overlaps() {
        let t = theme();
        let widths = ZoneWidths {
            transfer: 222.0,
            ..with_phone(150.0, 0.0)
        };
        let p = place(&t, 2560.0, widths);
        let (phone, transfer) = (p.phone.expect("phone"), p.transfer.expect("transfer"));
        assert_eq!(transfer.x, phone.x + phone.w + 12.0);
        assert_eq!(p.zone(crate::bar::view::TRANSFER_ZONE), Some(transfer));
        // With no room for it whole it has no rect, and the others stay.
        let squeezed = place(&t, 900.0, widths);
        assert!(squeezed.transfer.is_none());
        let alone = place(
            &t,
            2560.0,
            ZoneWidths {
                transfer: 222.0,
                ..widths_none()
            },
        );
        assert_eq!(alone.transfer.map(|r| r.x), Some(edge_margin(&t)));
    }

    #[test]
    fn the_live_capsules_end_a_gap_before_the_end_one() {
        let t = theme();
        let gap = min_gap(&t);
        let widths = ZoneWidths {
            live: [90.0, 48.0, 0.0, 0.0],
            ..widths(150.0, 0.0, 110.0, 300.0)
        };
        let p = place(&t, 1920.0, widths);
        let end = p.end.expect("end");
        let [Some(first), Some(second), None, None] = p.live else {
            panic!("two capsules: {:?}", p.live);
        };
        assert_eq!((first.w, second.w), (90.0, 48.0));
        assert_eq!(second.x + second.w, end.x - gap);
        assert_eq!(first.x + first.w, second.x - gap);
        assert_eq!(p.zone(LIVE_ZONE), Some(first));
        assert_eq!(p.zone(LIVE_ZONE + 1), Some(second));
        assert_eq!(p.rects().last(), Some(&end));
        // The others are where they are without them.
        let bare = place(
            &t,
            1920.0,
            ZoneWidths {
                live: [0.0; 4],
                ..widths
            },
        );
        assert_eq!(
            Placement {
                live: [None; 4],
                ..p
            },
            bare
        );
        // Without an end capsule they end at the margin.
        let alone = place(&t, 1920.0, ZoneWidths { end: 0.0, ..widths });
        let last = alone.live[1].expect("the second");
        assert_eq!(last.x + last.w, 1920.0 - edge_margin(&t));
        // Narrower and narrower, the last leaves first and none overlaps.
        let mut most = 2;
        for w in (0..=1920_u16).rev().map(f32::from) {
            let p = place(&t, w, widths);
            assert_clear(&p, w, gap);
            let kept = p.live.iter().flatten().count();
            assert!(kept <= 2 && (kept == 0 || p.live[0].is_some()), "on {w}");
            most = most.min(kept);
        }
        assert_eq!(most, 0);
    }

    fn widths_none() -> ZoneWidths {
        ZoneWidths {
            island: 140.0,
            ..ZoneWidths::default()
        }
    }
}
