//! The zone capsules as views: one [`View`] per non-empty zone, built from
//! the pieces table and the layout's zones (spec §6.4).
//!
//! A zone lists piece ids. An id the table does not have is ignored and
//! logged once per layout generation; an id listed twice (in any zone) keeps
//! its first place; a zone keeps at most [`MAX_ZONE_IDS`] ids; a piece with
//! nothing to show is absent, and a zone whose pieces are all absent has no
//! capsule. The centre zone is split at the literal id [`ISLAND_MARK`]: ids
//! before it flank the Island on the left, ids after it (or all of them,
//! with no mark) on the right. The `media` piece is the exception: whichever
//! zone lists it, it has a capsule of its own, the Now Bar's, in
//! [`MEDIA_ZONE`] (CEL-D-035). So is the `phone` piece, in [`PHONE_ZONE`]
//! after it (PHONE-BAR-1), with a compact form the layout falls back to. Each
//! activity of the `live` piece has a capsule too, in the zones from
//! [`LIVE_ZONE`] on (CEL-D-052).

use std::collections::{hash_map::Entry, HashMap, HashSet};

use celestina_paint::Theme;
use celestina_settings::shell_file::{BarLayout, MAX_ZONE_IDS};
use celestina_shell::live::{Kind, Place, Places};
use celestina_ui::{view, Key, View};

use crate::{
    island::{
        state::{CAPSULE_H, PILL_H},
        view::{centred, CAPSULE_PADDING},
    },
    pieces::{self, BarCx, Piece},
    recording::view::{RecordingPiece, PIECE_ID},
};

/// The id in the centre zone that stands for the Island.
pub const ISLAND_MARK: &str = "island";

/// The id of the piece that has a capsule of its own.
pub(crate) const MEDIA_PIECE: &str = "media";

/// The media capsule's zone, as [`zone_key`] numbers them.
pub const MEDIA_ZONE: usize = 4;

/// The recording capsule's zone (Selenita in Rust): drawn while Selenita
/// records, left of the Island, never named by the layout.
pub const RECORDING_ZONE: usize = 5;

/// The phone capsule's zone (PHONE-BAR-1).
pub const PHONE_ZONE: usize = 6;

/// The id of the piece with the phone capsule.
const PHONE_PIECE: &str = "phone";

/// The transfer capsule's zone (BT-1): the file that arrives over Bluetooth,
/// after the phone's capsule, never named by the layout.
pub const TRANSFER_ZONE: usize = 7;

/// The first of the live capsules' zones (CEL-D-052): one per activity the bar
/// has no other piece for, before the end capsule, never named by the layout.
pub const LIVE_ZONE: usize = 8;

/// How many zones there are, so how many capsules at most.
pub const ZONE_COUNT: usize = LIVE_ZONE + pieces::live::MAX_CAPSULES;

/// The media capsule's width, logical px.
pub const NOW_BAR_W: f32 = 282.0;

/// The zone capsules, each `None` when it has nothing to show, and which
/// piece drew each node in them.
#[derive(Debug, Default)]
pub struct ZoneViews {
    pub start: Option<View>,
    pub centre_left: Option<View>,
    pub centre_right: Option<View>,
    pub end: Option<View>,
    /// The Now Bar: the media piece's capsule.
    pub media: Option<View>,
    /// The recording capsule, while Selenita records.
    pub recording: Option<View>,
    /// The phone capsule, whole, and its compact form (the same keys less
    /// the player's), with their widths.
    pub phone: Option<View>,
    pub phone_compact: Option<View>,
    pub phone_w: f32,
    pub phone_compact_w: f32,
    /// The transfer capsule while a file arrives, with its width.
    pub transfer: Option<View>,
    pub transfer_w: f32,
    /// The live capsules in order, with their widths.
    pub live: Vec<View>,
    pub live_w: [f32; pieces::live::MAX_CAPSULES],
    /// Every key of a piece's view, with the id of the piece that drew it;
    /// a key two pieces draw is the first one's.
    owners: HashMap<Key, String>,
    /// Each zone's hit nodes, left to right ([`ZoneViews::cells`]).
    cells: [Vec<Key>; ZONE_COUNT],
}

impl ZoneViews {
    /// The id of the piece that drew the node `key`: the one piece input
    /// on that node goes to.
    #[must_use]
    pub fn owner(&self, key: Key) -> Option<&str> {
        self.owners.get(&key).map(String::as_str)
    }

    /// The hit nodes of zone `zone`'s capsule (numbered as [`zone_key`]),
    /// left to right, each of which gets a cell of it ([`super::cells`]): for
    /// each piece its root when it is interactive, else the topmost
    /// interactive nodes under it. None for a zone with no capsule.
    #[must_use]
    pub fn cells(&self, zone: usize) -> &[Key] {
        self.cells.get(zone).map_or(&[], Vec::as_slice)
    }
}

/// Adds the topmost interactive nodes of `view`, itself included, in order.
fn hit_nodes(keys: &mut Vec<Key>, view: &View) {
    if view.interactive {
        keys.push(view.key);
        return;
    }
    for child in &view.children {
        hit_nodes(keys, child);
    }
}

/// Records `view` and every node under it as `id`'s; a key already owned
/// stays with its first piece, and that is logged once per build.
fn own(owners: &mut HashMap<Key, String>, view: &View, id: &str, clashed: &mut bool) {
    match owners.entry(view.key) {
        Entry::Vacant(slot) => {
            slot.insert(id.to_owned());
        }
        Entry::Occupied(first) if first.get() != id && !*clashed => {
            *clashed = true;
            tracing::warn!(first = %first.get(), second = %id, "bar: two pieces draw the same node key; the first one gets its input");
        }
        Entry::Occupied(_) => {}
    }
    for child in &view.children {
        own(owners, child, id, clashed);
    }
}

/// Builds the zones' views for one layout, remembering which unknown ids it
/// has already logged so each is reported once per layout generation.
#[derive(Debug, Default)]
pub struct Zones {
    unknown_logged: HashSet<String>,
    /// Where each activity shows. `None` until the Island is told: every
    /// capsule is the bar's.
    places: Option<Places>,
}

impl Zones {
    #[must_use]
    pub fn new() -> Zones {
        Zones::default()
    }

    /// A new layout is in force (the file changed): unknown ids are reported
    /// again.
    pub fn new_generation(&mut self) {
        self.unknown_logged.clear();
    }

    /// Takes where the activities show (CEL-D-049); whether that changed.
    pub fn set_places(&mut self, places: Places) -> bool {
        self.places.replace(places) != Some(places)
    }

    /// Whether the capsule of the activity `kind` is the bar's to draw.
    fn in_bar(&self, kind: Kind) -> bool {
        self.places
            .is_none_or(|places| places.get(kind) == Place::Bar)
    }

    /// The zones of `layout` as views, from the pieces table.
    pub fn build(&mut self, layout: &BarLayout, cx: &BarCx<'_>) -> ZoneViews {
        self.build_with(layout, cx, &|id| pieces::piece(id).map(|p| p.bar(cx)))
    }

    /// [`Zones::build`] over any resolver: `None` for an unknown id,
    /// `Some(None)` for a piece with nothing to show.
    fn build_with(
        &mut self,
        layout: &BarLayout,
        cx: &BarCx<'_>,
        resolve: &dyn Fn(&str) -> Option<Option<View>>,
    ) -> ZoneViews {
        let mut seen: HashSet<String> = HashSet::new();
        let mut owners = HashMap::new();
        let mut clashed = false;
        let (centre_left, centre_right) = split_centre(&layout.centre);
        let mut cells: [Vec<Key>; ZONE_COUNT] = Default::default();
        let mut media = None;
        let mut phone = None;
        // The recording capsule first: no layout id can take its keys.
        let recording = self
            .in_bar(Kind::Recording)
            .then(|| RecordingPiece.bar(cx))
            .flatten()
            .map(|piece| {
                own(&mut owners, &piece, PIECE_ID, &mut clashed);
                hit_nodes(&mut cells[RECORDING_ZONE], &piece);
                recording_capsule(cx.theme, piece)
            });
        let transfer = self
            .in_bar(Kind::Transfer)
            .then(|| pieces::transfer::Transfer.bar(cx))
            .flatten()
            .map(|piece| {
                own(
                    &mut owners,
                    &piece,
                    pieces::transfer::PIECE_ID,
                    &mut clashed,
                );
                hit_nodes(&mut cells[TRANSFER_ZONE], &piece);
                fixed_capsule(cx.theme, TRANSFER_ZONE, pieces::transfer::width(cx), piece)
            });
        // A layout that names the live piece adds nothing.
        seen.insert(pieces::live::PIECE_ID.to_owned());
        let mut live_w = [0.0; pieces::live::MAX_CAPSULES];
        let live = pieces::live::Live
            .bar(cx)
            .map_or_else(Vec::new, |row| row.children)
            .into_iter()
            .zip(cx.live)
            .zip(live_w.iter_mut().enumerate())
            .map(|((piece, activity), (place, w))| {
                let zone = LIVE_ZONE + place;
                own(&mut owners, &piece, pieces::live::PIECE_ID, &mut clashed);
                hit_nodes(&mut cells[zone], &piece);
                *w = pieces::live::width(activity, cx.theme);
                fixed_capsule(cx.theme, zone, *w, piece)
            })
            .collect();
        let media_in_bar = self.in_bar(Kind::Music);
        let mut zone = |name: &str, ids: &[String]| -> Option<View> {
            let mut children = Vec::new();
            for id in ids.iter().take(MAX_ZONE_IDS) {
                if !seen.insert(id.clone()) || (id == MEDIA_PIECE && !media_in_bar) {
                    continue;
                }
                match resolve(id) {
                    Some(Some(piece)) => {
                        own(&mut owners, &piece, id, &mut clashed);
                        if id == MEDIA_PIECE {
                            hit_nodes(&mut cells[MEDIA_ZONE], &piece);
                            media = Some(media_capsule(cx.theme, piece));
                        } else if id == PHONE_PIECE {
                            // The whole capsule's hit nodes cover the
                            // compact one's: a node not drawn takes no cell.
                            hit_nodes(&mut cells[PHONE_ZONE], &piece);
                            phone = Some(piece);
                        } else {
                            hit_nodes(&mut cells[zone_index(name)], &piece);
                            children.push(piece);
                        }
                    }
                    Some(None) => {}
                    None => {
                        if self.unknown_logged.insert(id.clone()) {
                            tracing::warn!(id = %id.escape_debug(), "bar: ignoring a piece the shell does not have");
                        }
                    }
                }
            }
            capsule(cx.theme, name, children)
        };
        let (start, centre_left, centre_right, end) = (
            zone("start", &layout.start),
            zone("centre-left", centre_left),
            zone("centre-right", centre_right),
            zone("end", &layout.end),
        );
        let phone_compact = phone
            .is_some()
            .then(|| pieces::phone::compact(cx))
            .flatten()
            .map(|piece| {
                own(&mut owners, &piece, PHONE_PIECE, &mut clashed);
                fixed_capsule(
                    cx.theme,
                    PHONE_ZONE,
                    pieces::phone::compact_width(cx),
                    piece,
                )
            });
        let phone_w = if phone.is_some() {
            pieces::phone::width(cx)
        } else {
            0.0
        };
        ZoneViews {
            start,
            centre_left,
            centre_right,
            end,
            media,
            recording,
            phone: phone.map(|piece| fixed_capsule(cx.theme, PHONE_ZONE, phone_w, piece)),
            phone_compact_w: phone_compact
                .as_ref()
                .map_or(0.0, |_| pieces::phone::compact_width(cx)),
            phone_compact,
            phone_w,
            transfer_w: transfer
                .as_ref()
                .map_or(0.0, |_| pieces::transfer::width(cx)),
            transfer,
            live,
            live_w,
            owners,
            cells,
        }
    }
}

/// The centre zone's ids either side of the Island: before the mark, after
/// it. With no mark they are all on the right. The mark itself is in neither
/// half, and a second one is ignored.
#[must_use]
pub fn split_centre(centre: &[String]) -> (&[String], &[String]) {
    match centre.iter().position(|id| id == ISLAND_MARK) {
        Some(i) => (&centre[..i], &centre[i + 1..]),
        None => (&[], centre),
    }
}

/// The capsule of zone `name` around its pieces, or `None` with no piece.
/// Each piece is centred in it, [`PILL_H`] tall. Unplaced: the Island sets
/// the rect from `bar::layout`.
fn capsule(theme: &Theme, name: &str, pieces: Vec<View>) -> Option<View> {
    if pieces.is_empty() {
        return None;
    }
    Some(
        centred(view::row(zone_key(zone_index(name) as u64)))
            .height(CAPSULE_H)
            .padding_xy(CAPSULE_PADDING, 0.0)
            .gap(super::PIECE_GAP)
            .haze(theme.radius_lg)
            .children(pieces.into_iter().map(|piece| piece.height(PILL_H))),
    )
}

/// The media capsule around the media piece's view: [`NOW_BAR_W`] by
/// [`CAPSULE_H`] with no padding, the piece filling it.
fn media_capsule(theme: &Theme, piece: View) -> View {
    fixed_capsule(theme, MEDIA_ZONE, NOW_BAR_W, piece)
}

/// Zone `zone`'s capsule, `w` by [`CAPSULE_H`] with no padding, around a
/// piece that fills it.
fn fixed_capsule(theme: &Theme, zone: usize, w: f32, piece: View) -> View {
    view::row(zone_key(zone as u64))
        .size(w, CAPSULE_H)
        .haze(theme.radius_lg)
        .child(piece.size(w, CAPSULE_H))
}

/// The recording capsule around its piece's row, padded as a zone capsule.
fn recording_capsule(theme: &Theme, piece: View) -> View {
    centred(view::row(zone_key(RECORDING_ZONE as u64)))
        .height(CAPSULE_H)
        .padding_xy(CAPSULE_PADDING, 0.0)
        .haze(theme.radius_lg)
        .child(piece.height(PILL_H))
}

/// The key of zone capsule `index` (0 start, 1 centre left, 2 centre right,
/// 3 end, [`MEDIA_ZONE`] media, [`RECORDING_ZONE`] recording, [`PHONE_ZONE`]
/// phone, [`TRANSFER_ZONE`] transfer, [`LIVE_ZONE`] on live): what the Island
/// finds the capsules by.
#[must_use]
pub fn zone_key(index: u64) -> Key {
    Key::indexed("bar-zone", index)
}

/// A stable index per zone name, so each capsule keeps its identity (hover,
/// focus) across rebuilds.
fn zone_index(name: &str) -> usize {
    match name {
        "start" => 0,
        "centre-left" => 1,
        "centre-right" => 2,
        _ => 3,
    }
}

#[cfg(test)]
mod tests {
    use celestina_ui::ViewKind;

    use super::*;
    use crate::{island::pages::NameOwner, pieces::phone::COMPACT_W};

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    fn layout(start: &[&str], centre: &[&str], end: &[&str]) -> BarLayout {
        BarLayout {
            start: ids(start),
            centre: ids(centre),
            end: ids(end),
            tray_hidden: Vec::new(),
        }
    }

    /// A resolver with three pieces: `a` and `b` draw a 10 px box keyed by
    /// their name, `quiet` has nothing to show; anything else is unknown.
    fn fake(id: &str) -> Option<Option<View>> {
        match id {
            "a" | "b" => Some(Some(view::row(Key::named(id)).size(10.0, 10.0))),
            "quiet" => Some(None),
            _ => None,
        }
    }

    fn with_cx<R>(f: impl FnOnce(&BarCx<'_>) -> R) -> R {
        let theme = Theme::dark();
        let owners = NameOwner::default();
        let cx = BarCx {
            storage: &crate::pieces::NO_STORAGE,
            peripherals: &[],
            controls: None,
            clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,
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
            sysmon: None,
            weather: None,
            today: None,
            connectivity: &crate::connectivity::state::ConnectivityState::default(),
            levels: crate::pieces::Levels::default(),
            phone: &celestina_shell::phone::PhoneState::Absent,
            media: &crate::island::pages::media::NO_MEDIA,
            updates: &crate::pieces::NO_UPDATES,
            recording: None,
            asking: None,
            live: &[],
        };
        f(&cx)
    }

    fn child_keys(v: &View) -> Vec<Key> {
        v.children.iter().map(|c| c.key).collect()
    }

    #[test]
    fn a_zone_becomes_one_haze_capsule_with_its_pieces_in_order() {
        with_cx(|cx| {
            let z = Zones::new().build_with(&layout(&["a", "b"], &[], &[]), cx, &fake);
            let start = z.start.expect("start");
            assert_eq!(child_keys(&start), [Key::named("a"), Key::named("b")]);
            assert!(matches!(start.kind, ViewKind::Box { haze: true, .. }));
            assert!(z.centre_left.is_none() && z.centre_right.is_none() && z.end.is_none());
        });
    }

    #[test]
    fn bar_capsule_only_when_place_is_bar() {
        let mut connectivity = crate::connectivity::state::ConnectivityState::default();
        connectivity.apply(&crate::connectivity::ConnectivityEvent::Transfer(
            crate::connectivity::TransferState {
                alias: String::new(),
                name: "foto.jpg".to_owned(),
                transferred: 1,
                size: Some(4),
            },
        ));
        // A media piece stands in for the real one: any box will do.
        let resolve = |id: &str| {
            (id == MEDIA_PIECE).then(|| Some(view::row(Key::named("m")).size(10.0, 10.0)))
        };
        with_cx(|base| {
            let cx = BarCx {
                connectivity: &connectivity,
                recording: Some(crate::recording::view::CapsuleFace {
                    phase: crate::recording::Phase::Recording,
                    elapsed: 1,
                    armed: false,
                    spin: 0.0,
                }),
                ..*base
            };
            let shown = |places: Places| {
                let mut zones = Zones::new();
                zones.set_places(places);
                let z = zones.build_with(&layout(&[MEDIA_PIECE], &[], &[]), &cx, &resolve);
                (
                    z.media.is_some(),
                    z.recording.is_some(),
                    z.transfer.is_some(),
                    z.transfer_w > 0.0,
                )
            };
            // Music, the recording and the file default to the Island.
            assert_eq!(shown(Places::default()), (false, false, false, false));
            let mut bar = Places::default();
            for kind in [Kind::Music, Kind::Recording, Kind::Transfer] {
                bar.set(kind, Place::Bar);
            }
            assert_eq!(shown(bar), (true, true, true, true));
            for kind in [Kind::Music, Kind::Recording, Kind::Transfer] {
                bar.set(kind, Place::Hidden);
            }
            assert_eq!(shown(bar), (false, false, false, false));
        });
    }

    #[test]
    fn empty_zones_and_all_absent_zones_have_no_capsule() {
        with_cx(|cx| {
            let z = Zones::new().build_with(&layout(&[], &[], &["quiet", "ghost"]), cx, &fake);
            assert!(z.start.is_none() && z.end.is_none());
        });
    }

    #[test]
    fn unknown_ids_are_ignored_and_logged_once_per_generation() {
        with_cx(|cx| {
            let mut zones = Zones::new();
            let l = layout(&["a", "ghost", "ghost"], &[], &["ghost", "b"]);
            let z = zones.build_with(&l, cx, &fake);
            assert_eq!(child_keys(&z.start.expect("start")), [Key::named("a")]);
            assert_eq!(child_keys(&z.end.expect("end")), [Key::named("b")]);
            assert_eq!(zones.unknown_logged.len(), 1);
            // Rebuilding with the same layout does not log it again.
            zones.build_with(&l, cx, &fake);
            assert_eq!(zones.unknown_logged.len(), 1);
            // A new generation reports it again.
            zones.new_generation();
            assert!(zones.unknown_logged.is_empty());
            zones.build_with(&l, cx, &fake);
            assert_eq!(zones.unknown_logged.len(), 1);
        });
    }

    #[test]
    fn a_layout_naming_bubbles_ignores_it_and_logs_once() {
        with_cx(|cx| {
            let mut zones = Zones::new();
            let l = layout(&[], &[], &["bubbles"]);
            let z = zones.build(&l, cx);
            assert!(z.end.is_none(), "the piece is gone: nothing is drawn");
            assert_eq!(zones.unknown_logged.len(), 1);
            assert!(zones.unknown_logged.contains("bubbles"));
            zones.build(&l, cx);
            assert_eq!(zones.unknown_logged.len(), 1, "logged once per generation");
        });
    }

    #[test]
    fn a_piece_listed_twice_shows_once_in_its_first_place() {
        with_cx(|cx| {
            let l = layout(&["a", "a"], &["a", "b"], &["b"]);
            let z = Zones::new().build_with(&l, cx, &fake);
            assert_eq!(child_keys(&z.start.expect("start")), [Key::named("a")]);
            assert_eq!(
                child_keys(&z.centre_right.expect("right")),
                [Key::named("b")]
            );
            assert!(z.end.is_none(), "b was already placed in the centre");
        });
    }

    #[test]
    fn the_centre_splits_at_the_island_mark() {
        let c = ids(&["a", "island", "b", "island"]);
        let (left, right) = split_centre(&c);
        assert_eq!((left, right), (&c[..1], &c[2..]));
        let none = ids(&["a", "b"]);
        let (left, right) = split_centre(&none);
        assert!(left.is_empty());
        assert_eq!(right, none.as_slice());
        with_cx(|cx| {
            let z = Zones::new().build_with(&layout(&[], &["a", "island", "b"], &[]), cx, &fake);
            assert_eq!(child_keys(&z.centre_left.expect("left")), [Key::named("a")]);
            assert_eq!(
                child_keys(&z.centre_right.expect("right")),
                [Key::named("b")]
            );
        });
    }

    #[test]
    fn a_hostile_zone_is_bounded() {
        with_cx(|cx| {
            // Sixteen distinct unknown ids, then a known one past the bound,
            // and a thousand known duplicates.
            let mut start: Vec<String> = (0..16).map(|i| format!("ghost{i}")).collect();
            start.push("a".to_owned());
            let mut zones = Zones::new();
            let z = zones.build_with(
                &BarLayout {
                    start,
                    centre: Vec::new(),
                    end: vec!["b".to_owned(); 1000],
                    tray_hidden: Vec::new(),
                },
                cx,
                &fake,
            );
            assert!(z.start.is_none(), "the 17th id is beyond the bound");
            assert_eq!(zones.unknown_logged.len(), 16);
            assert_eq!(child_keys(&z.end.expect("end")), [Key::named("b")]);
        });
    }

    #[test]
    fn capsules_keep_their_identity_across_rebuilds() {
        with_cx(|cx| {
            let l = layout(&["a"], &[], &["b"]);
            let one = Zones::new().build_with(&l, cx, &fake);
            let two = Zones::new().build_with(&l, cx, &fake);
            assert_eq!(one.start.map(|v| v.key), two.start.map(|v| v.key));
            assert_ne!(
                Zones::new().build_with(&l, cx, &fake).start.map(|v| v.key),
                two.end.map(|v| v.key)
            );
        });
    }

    #[test]
    fn every_node_of_a_piece_is_owned_by_it_and_a_shared_key_by_the_first() {
        // `a` draws a node `dot` of its own and `x`; `b` draws `x` too.
        let shared = |id: &str| -> Option<Option<View>> {
            let node = |name: &str| view::row(Key::named(name)).size(5.0, 5.0);
            match id {
                "a" => Some(Some(
                    view::row(Key::named("a")).children([node("dot"), node("x")]),
                )),
                "b" => Some(Some(view::row(Key::named("b")).children([node("x")]))),
                _ => None,
            }
        };
        with_cx(|cx| {
            let z = Zones::new().build_with(&layout(&["a"], &[], &["b"]), cx, &shared);
            assert_eq!(z.owner(Key::named("dot")), Some("a"));
            assert_eq!(z.owner(Key::named("a")), Some("a"));
            assert_eq!(z.owner(Key::named("b")), Some("b"));
            assert_eq!(
                z.owner(Key::named("x")),
                Some("a"),
                "the first piece keeps it"
            );
            // A capsule's own node, and a node nobody drew, have no owner.
            assert_eq!(z.owner(zone_key(0)), None);
            assert_eq!(z.owner(Key::named("ghost")), None);
        });
    }

    #[test]
    fn a_capsule_centres_its_pieces_at_the_pill_height() {
        with_cx(|cx| {
            let z = Zones::new().build_with(&layout(&["a", "b"], &[], &[]), cx, &fake);
            let start = z.start.expect("start");
            assert_eq!(start.style.align_items, taffy::AlignItems::CENTER);
            assert_eq!(start.children.len(), 2);
            for piece in &start.children {
                assert_eq!(piece.style.size.height, taffy::Dimension::length(PILL_H));
            }
        });
    }

    #[test]
    fn the_cells_are_the_topmost_interactive_nodes_in_order() {
        let node = |name: &str| view::row(Key::named(name)).size(5.0, 5.0);
        // `a` is one hit node; `b` is a plain row of two, each with a hit
        // node inside it.
        let pieces = |id: &str| -> Option<Option<View>> {
            let inner = |name: &str, deep: u64| {
                node(name)
                    .interactive()
                    .child(view::row(Key::indexed("deep", deep)).interactive())
            };
            match id {
                "a" => Some(Some(node("a").interactive())),
                "b" => Some(Some(
                    view::row(Key::named("b")).children([inner("b1", 1), inner("b2", 2)]),
                )),
                _ => None,
            }
        };
        with_cx(|cx| {
            let z = Zones::new().build_with(&layout(&["a", "b"], &[], &[]), cx, &pieces);
            assert_eq!(
                z.cells(0),
                [Key::named("a"), Key::named("b1"), Key::named("b2")]
            );
            // A zone with no capsule, and one there is not, have none.
            for zone in [1, 2, 3, 4, 5, PHONE_ZONE] {
                assert!(z.cells(zone).is_empty(), "zone {zone}");
            }
        });
    }

    /// [`fake`] and a `media` piece: one interactive node of its own.
    fn with_media(id: &str) -> Option<Option<View>> {
        match id {
            "media" => Some(Some(
                view::row(Key::named("media"))
                    .size(10.0, 10.0)
                    .interactive(),
            )),
            other => fake(other),
        }
    }

    #[test]
    fn the_media_piece_takes_its_own_slot_from_any_zone() {
        with_cx(|cx| {
            let media = Key::named("media");
            for l in [
                layout(&["a", "media"], &["b"], &[]),
                layout(&[], &["media", "island", "a"], &["b"]),
                layout(&["a"], &["b", "island", "media"], &[]),
                layout(&["a"], &[], &["media", "b"]),
                // Listed twice, and in two zones: one slot, one piece.
                layout(&["media", "a", "media"], &[], &["media", "b"]),
            ] {
                let z = Zones::new().build_with(&l, cx, &with_media);
                let now = z.media.as_ref().expect("the media capsule");
                assert_eq!(now.key, zone_key(MEDIA_ZONE as u64));
                assert_eq!(child_keys(now), [media], "{l:?}");
                assert_eq!(z.owner(media), Some("media"));
                assert_eq!(z.cells(MEDIA_ZONE), [media]);
                for zone in 0..MEDIA_ZONE {
                    assert!(!z.cells(zone).contains(&media), "zone {zone}: {l:?}");
                }
                for other in [&z.start, &z.centre_left, &z.centre_right, &z.end]
                    .into_iter()
                    .flatten()
                {
                    assert!(!child_keys(other).contains(&media), "{l:?}");
                }
            }
            // Alone in its zone: that zone has no capsule of its own.
            let z = Zones::new().build_with(&layout(&["media"], &[], &[]), cx, &with_media);
            assert!(z.start.is_none() && z.media.is_some());
            // Not listed, or nothing to show: no slot.
            let z = Zones::new().build_with(&layout(&["a"], &[], &[]), cx, &with_media);
            assert!(z.media.is_none() && z.cells(MEDIA_ZONE).is_empty());
            let quiet = |id: &str| match id {
                "media" => Some(None),
                other => fake(other),
            };
            let z = Zones::new().build_with(&layout(&["media"], &[], &[]), cx, &quiet);
            assert!(z.start.is_none() && z.media.is_none());
        });
    }

    #[test]
    fn the_phone_piece_takes_its_own_capsule_with_a_compact_form() {
        with_cx(|base| {
            let state = crate::pieces::tests_support::phone_device(Some(80), false);
            let cx = BarCx {
                phone: &state,
                ..*base
            };
            let open = crate::pieces::phone::open_key();
            for l in [
                layout(&["phone"], &[], &[]),
                layout(&[], &["island"], &["clock", "phone"]),
            ] {
                let z = Zones::new().build(&l, &cx);
                let phone = z.phone.as_ref().expect("the phone capsule");
                assert_eq!(phone.key, zone_key(PHONE_ZONE as u64));
                let compact = z.phone_compact.as_ref().expect("the compact form");
                assert_eq!(compact.key, phone.key);
                let w = crate::pieces::phone::compact_width(&cx);
                assert!(w > COMPACT_W, "the charge widens it");
                assert_eq!((z.phone_w, z.phone_compact_w), (w, w));
                assert_eq!(z.owner(open), Some("phone"));
                assert!(z.cells(PHONE_ZONE).contains(&open));
                for zone in 0..PHONE_ZONE {
                    assert!(!z.cells(zone).contains(&open), "zone {zone}: {l:?}");
                }
            }
            // No phone: no capsule, no width.
            let z = Zones::new().build(&layout(&["phone"], &[], &[]), base);
            assert!(z.phone.is_none() && z.phone_compact.is_none());
            assert_eq!((z.phone_w, z.phone_compact_w), (0.0, 0.0));
        });
    }

    #[test]
    fn each_detached_activity_has_its_own_capsule() {
        use crate::pieces::{live, tests_support::live_activity};

        let running: Vec<_> = (1..=5)
            .map(|id| live_activity(id, Kind::Progress))
            .collect();
        with_cx(|base| {
            for count in 0..=running.len() {
                let cx = BarCx {
                    live: &running[..count],
                    ..*base
                };
                let z = Zones::new().build_with(&layout(&[], &[], &["a"]), &cx, &fake);
                // One zone each, up to the cap.
                assert_eq!(z.live.len(), count.min(live::MAX_CAPSULES));
                for (place, one) in z.live.iter().enumerate() {
                    let zone = LIVE_ZONE + place;
                    let key = live::key(running[place].id);
                    assert_eq!(one.key, zone_key(zone as u64));
                    assert_eq!(z.cells(zone), [key]);
                    assert_eq!(z.owner(key), Some(live::PIECE_ID));
                    assert_eq!(z.live_w[place], live::width(&running[place], cx.theme));
                }
                assert!(z.live_w[z.live.len()..].iter().all(|w| *w == 0.0));
            }
        });
    }

    #[test]
    fn a_live_capsule_is_never_in_the_end_zone() {
        use crate::pieces::{live, tests_support::live_activity};

        let running = [
            live_activity(1, Kind::Scan),
            live_activity(2, Kind::Command),
        ];
        with_cx(|base| {
            let cx = BarCx {
                live: &running,
                ..*base
            };
            // Not even when the layout names the piece there.
            for named in [&["live"][..], &["volume", "live"], &["live", "session"]] {
                let z = Zones::new().build(&layout(&[], &[], named), &cx);
                assert_eq!(z.live.len(), 2);
                for zone in 0..LIVE_ZONE {
                    for one in &running {
                        assert!(!z.cells(zone).contains(&live::key(one.id)), "{named:?}");
                    }
                }
            }
            let z = Zones::new().build(&layout(&[], &[], &["live"]), &cx);
            assert!(z.end.is_none());
        });
    }

    #[test]
    fn the_media_capsule_is_its_piece_at_the_now_bar_size_with_no_padding() {
        with_cx(|cx| {
            let z = Zones::new().build_with(&layout(&["media"], &[], &[]), cx, &with_media);
            let now = z.media.expect("the media capsule");
            assert_eq!(NOW_BAR_W, 282.0);
            let length = taffy::Dimension::length;
            assert_eq!(now.style.size.width, length(NOW_BAR_W));
            assert_eq!(now.style.size.height, length(CAPSULE_H));
            let bare = view::row(zone_key(MEDIA_ZONE as u64));
            assert_eq!(now.style.padding, bare.style.padding);
            assert!(matches!(
                now.kind,
                ViewKind::Box { haze: true, radius, .. } if radius == cx.theme.radius_lg
            ));
            assert_eq!(now.children.len(), 1);
            assert_eq!(now.children[0].style.size.width, length(NOW_BAR_W));
            assert_eq!(now.children[0].style.size.height, length(CAPSULE_H));
        });
    }

    #[test]
    fn the_real_table_builds_without_panicking() {
        with_cx(|cx| {
            let z = Zones::new().build(&BarLayout::default(), cx);
            // Whatever the pieces draw today, a capsule exists iff it has children.
            for v in [&z.start, &z.centre_left, &z.centre_right, &z.end]
                .into_iter()
                .flatten()
            {
                assert!(!v.children.is_empty());
            }
        });
    }

    #[test]
    fn the_default_end_zone_names_real_pieces_and_draws_only_what_answers() {
        use crate::connectivity::state::{sample, ConnectivityState};
        use crate::pieces::tests_support::with_state;

        let end = layout(&[], &[], &["tray", "network", "bluetooth"]);
        // Nothing answers: no capsule, and nothing is logged as unknown.
        let mut zones = Zones::new();
        let bare = ConnectivityState::default();
        let views = with_state(&bare, |cx| zones.build(&end, cx));
        assert!(views.end.is_none());
        assert!(
            zones.unknown_logged.is_empty(),
            "{:?}",
            zones.unknown_logged
        );
        // NetworkManager and BlueZ answer: both pieces share the capsule.
        let ready = sample::ready();
        let views = with_state(&ready, |cx| zones.build(&end, cx));
        let capsule = views.end.expect("end capsule");
        assert_eq!(capsule.children.len(), 2);
        assert!(zones.unknown_logged.is_empty());
    }
}
