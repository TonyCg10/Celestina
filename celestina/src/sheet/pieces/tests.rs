//! Tests of the loose pieces: no overlap, the aim, the glass and reduced motion.

use std::time::{Duration, Instant};

use celestina_paint::{Rect, Role, TextStyle, Theme};
use celestina_ui::{view, Key, NodeId, PieceOut, Tile, Tree, View, BTN_LEFT};
use celestina_wayland::InputEvent;

use super::{aim, cut_to_view, glass_shapes, menu_pieces, tiles, Aim, Piece};
use crate::{
    pieces::{Face, SheetKind},
    sheet::{
        geometry::Edge,
        subtitle::subtitle,
        tile::{self, LevelSpec},
        Anchor, BodyOutcome, Request, SheetBody, Sheets, WorkspacesBody,
    },
};

/// Longer than any open or close.
const SETTLED: u64 = 600;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * s.chars().count() as f32, 16.0)
}

fn anchor() -> Anchor {
    Anchor {
        capsule: Rect {
            x: 1000.0,
            y: 8.0,
            w: 200.0,
            h: 40.0,
        },
        edge: Edge::Start,
        pill: Rect {
            x: 1040.0,
            y: 14.0,
            w: 60.0,
            h: 28.0,
        },
        surface: (1920.0, 560.0),
        room: 496.0,
    }
}

fn slider_key() -> Key {
    Key::named("probe-slider")
}

fn mute_key() -> Key {
    Key::named("probe-mute")
}

/// A subtitle, a line of three tiles, two bubbles beside a standing level.
fn mixed(theme: &Theme) -> View {
    let face = Face {
        icon: "sun",
        text: None,
    };
    let tall = |n: u64| tile::tall(theme, Key::indexed("tall", n), "sun", Role::TextHi, "One");
    let bubble = |n: u64| {
        let inks = (Role::TextHi, Role::TextHi);
        tile::bubble(theme, Key::indexed("bubble", n), "sun", inks, "A long name")
    };
    let level = tile::level(
        theme,
        LevelSpec {
            key: Key::named("level"),
            name: "Level",
            percent: Some(40),
            muted: false,
            glyph: "sun",
            slider: (
                slider_key(),
                view::row(slider_key())
                    .size(tile::LEVEL.1, 34.0)
                    .interactive()
                    .child(view::row(mute_key()).size(26.0, 26.0).interactive()),
            ),
            mute: mute_key(),
            place: 0,
        },
    );
    view::col(Key::named("body"))
        .size(340.0, 420.0)
        .gap(tile::GAP)
        .child(subtitle(theme, &face, "Menu", None))
        .child(tile::line(Key::named("talls"), false).children((0..3).map(tall)))
        .child(
            tile::line(Key::named("rest"), true)
                .children((0..2).map(bubble))
                .child(level),
        )
}

/// Rows with no mark, as a tray menu has them, touching each other.
fn plain() -> View {
    let row = |n: u64| {
        view::row(Key::indexed("row", n))
            .size(240.0, 40.0)
            .interactive()
            .child(
                view::row(Key::indexed("ink", n))
                    .size(90.0, 16.0)
                    .fill(Role::TextHi),
            )
    };
    view::col(Key::named("body"))
        .size(240.0, 200.0)
        .children((0..5).map(row))
}

struct Menu {
    sheets: Sheets,
    anchor: Anchor,
    t0: Instant,
}

impl Menu {
    fn open(body: View, reduced: bool) -> Menu {
        let (theme, anchor, t0) = (Theme::dark(), anchor(), Instant::now());
        // A list of ten rows is as tall as the view needs; the view then takes
        // the whole tree.
        let ids = (1..=10).collect();
        let list = WorkspacesBody::new(&theme, reduced, body.clone(), ids, t0);
        let mut list = SheetBody::Workspaces(Box::new(list));
        if let Some(tree) = list.tree_mut() {
            tree.apply(body, t0);
        }
        let mut sheets = Sheets::default();
        let request = Request {
            zone: 3,
            piece: Key::named("volume"),
            kind: SheetKind::Workspaces,
            body: list,
        };
        sheets.open(request, &anchor, &theme, t0, reduced);
        sheets.layout(&mut |tree, size| tree.layout_measured(size, measure));
        Menu { sheets, anchor, t0 }
    }

    fn at(&self, n: u64) -> Instant {
        self.t0 + ms(n)
    }

    fn close(&mut self, n: u64) {
        self.sheets.close(&self.anchor, self.t0 + ms(n));
    }

    fn pieces(&self, n: u64) -> Vec<Piece> {
        let Some(o) = self.sheets.open.as_ref() else {
            return Vec::new();
        };
        let place = o.pieces_place(&self.anchor, self.sheets.scroll.offset());
        menu_pieces(&o.body, &o.motion, &place, self.at(n))
    }

    fn send(&mut self, ev: &InputEvent, n: u64) -> BodyOutcome {
        let now = self.at(n);
        self.sheets.input(ev, &self.anchor, now, &mut measure)
    }

    fn hovered(&self) -> Option<NodeId> {
        let body = &self.sheets.open.as_ref()?.body;
        body.tree()?.highlight().hovered
    }

    fn node(&self, key: Key) -> NodeId {
        let body = &self.sheets.open.as_ref().expect("open").body;
        let tree = body.tree().expect("a tree");
        tree.node_by_key(key).expect("a node")
    }

    fn piece(&self, key: Key) -> Piece {
        let id = self.node(key);
        let pieces = self.pieces(SETTLED);
        *pieces.iter().find(|p| p.id == Some(id)).expect("a piece")
    }
}

fn middle(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn motion((x, y): (f32, f32)) -> InputEvent {
    InputEvent::PointerMotion { x, y }
}

fn press((x, y): (f32, f32)) -> InputEvent {
    InputEvent::PointerPress {
        x,
        y,
        button: BTN_LEFT,
        serial: 1,
    }
}

fn release((x, y): (f32, f32)) -> InputEvent {
    InputEvent::PointerRelease {
        x,
        y,
        button: BTN_LEFT,
        serial: 2,
    }
}

fn assert_apart(pieces: &[Piece], when: &str) {
    const TOUCH: f32 = 0.01;
    for (i, a) in pieces.iter().enumerate() {
        for b in &pieces[i + 1..] {
            let (a, b) = (a.rect, b.rect);
            let apart = a.x + a.w <= b.x + TOUCH
                || b.x + b.w <= a.x + TOUCH
                || a.y + a.h <= b.y + TOUCH
                || b.y + b.h <= a.y + TOUCH;
            assert!(apart, "{when}: {a:?} over {b:?}");
        }
    }
}

#[test]
fn pieces_never_overlap_while_a_menu_opens_or_closes() {
    let theme = Theme::dark();
    for (body, count) in [(mixed(&theme), 7), (plain(), 5)] {
        let mut menu = Menu::open(body.clone(), false);
        assert_eq!(menu.pieces(SETTLED).len(), count);
        for n in (0..=SETTLED).step_by(5) {
            assert_apart(&menu.pieces(n), &format!("opening, {n} ms"));
        }
        menu.close(SETTLED);
        for n in (0..=300).step_by(5) {
            assert_apart(&menu.pieces(SETTLED + n), &format!("closing, {n} ms"));
        }
        assert!(menu.pieces(SETTLED + 300).is_empty());
        // A close that cuts the open short goes back from where it was.
        let mut cut = Menu::open(body, false);
        let before = cut.pieces(80);
        cut.close(80);
        let after = cut.pieces(80);
        assert_eq!(before.len(), after.len());
        for (a, b) in before.iter().zip(&after) {
            assert!((a.rect.x - b.rect.x).abs() < 0.01 && (a.rect.w - b.rect.w).abs() < 0.01);
        }
        for n in (80..=380).step_by(5) {
            assert_apart(&cut.pieces(n), &format!("cut short, {n} ms"));
        }
    }
}

#[test]
fn a_bubbles_open_name_pushes_its_neighbours_away() {
    let menu = Menu::open(mixed(&Theme::dark()), false);
    let tree = menu.sheets.open.as_ref().expect("open").body.tree();
    let mut rows: Vec<PieceOut> = tree.expect("a tree").pieces(menu.at(SETTLED));
    let last = menu.node(Key::indexed("bubble", 1));
    for hover in [0.0, 0.3, 0.7, 1.0] {
        for row in rows.iter_mut().filter(|row| row.id == last) {
            row.hover = hover;
        }
        let shown = tiles(&rows, (0.0, 0.0), (0.0, 0.0), &|_| 1.0);
        let line: Vec<Piece> = shown
            .into_iter()
            .filter(|p| p.tile == Some(Tile::Bubble))
            .collect();
        assert_eq!(line.len(), 2);
        assert_apart(&line, &format!("hover {hover}"));
    }
}

#[test]
fn the_reported_glass_is_the_painted_pieces_without_the_bare_text() {
    let mut menu = Menu::open(mixed(&Theme::dark()), false);
    let check = |menu: &Menu, n: u64| {
        let pieces = menu.pieces(n);
        let glass: Vec<(Rect, f32)> = pieces
            .iter()
            .filter(|p| p.tile != Some(Tile::Bare))
            .map(|p| (p.rect, p.radius))
            .collect();
        let anchor = menu.anchor;
        let shapes = menu
            .sheets
            .piece_shapes(Some(&anchor), anchor.surface, menu.at(n));
        assert_eq!(shapes, glass, "{n} ms");
        shapes.len()
    };
    for n in [20, 100, 200] {
        check(&menu, n);
    }
    assert_eq!(check(&menu, SETTLED), 6);
    let bare = menu.pieces(SETTLED).len() - 6;
    assert_eq!(bare, 1, "the subtitle is written on the background");
    menu.close(SETTLED);
    for n in [0, 60, 120, 249, 300] {
        check(&menu, SETTLED + n);
    }
}

#[test]
fn a_pointer_is_on_the_piece_painted_under_it() {
    let theme = Theme::dark();
    let mut menu = Menu::open(mixed(&theme), false);
    let keys = [
        Key::indexed("tall", 0),
        Key::indexed("tall", 2),
        Key::indexed("bubble", 0),
        Key::indexed("bubble", 1),
    ];
    // While it comes out the target is where the piece is, not where it ends.
    for n in [120, SETTLED] {
        for key in keys {
            let id = menu.node(key);
            let pieces = menu.pieces(n);
            let p = pieces.iter().find(|p| p.id == Some(id)).expect("shown");
            menu.send(&motion(middle(p.rect)), n);
            assert_eq!(menu.hovered(), Some(id), "{key:?} at {n} ms");
        }
    }
    let mut menu = Menu::open(plain(), false);
    for n in 0..5 {
        let key = Key::indexed("row", n);
        menu.send(&motion(middle(menu.piece(key).rect)), SETTLED);
        assert_eq!(menu.hovered(), Some(menu.node(key)));
    }
}

#[test]
fn between_two_pieces_nothing_is_hit_and_the_menu_stays() {
    let mut menu = Menu::open(mixed(&Theme::dark()), false);
    let left = menu.piece(Key::indexed("tall", 0)).rect;
    let gap = (left.x + left.w + tile::GAP / 2.0, middle(left).1);
    menu.send(&motion(middle(left)), SETTLED);
    assert!(menu.hovered().is_some());
    menu.send(&motion(gap), SETTLED);
    assert_eq!(menu.hovered(), None);
    for ev in [press(gap), release(gap)] {
        assert!(matches!(
            menu.send(&ev, SETTLED),
            BodyOutcome::Keep { changed: false }
        ));
    }
    // A press let go in the gap does not choose the piece it began on.
    menu.send(&press(middle(left)), SETTLED);
    let out = menu.send(&release(gap), SETTLED);
    assert!(matches!(out, BodyOutcome::Keep { .. }), "{out:?}");
}

#[test]
fn a_press_off_every_piece_closes_the_menu() {
    let mut menu = Menu::open(mixed(&Theme::dark()), false);
    let bubble = menu.piece(Key::indexed("bubble", 0)).rect;
    // Left of the bubbles there is room for nothing: inside the window's
    // rect, over the background.
    let away = (bubble.x - 40.0, bubble.y + bubble.h + 60.0);
    let window = menu.sheets.rect(&menu.anchor, menu.at(SETTLED));
    let window = window.expect("shown");
    assert!(away.0 > window.x && away.1 < window.y + window.h);
    assert!(matches!(
        menu.send(&motion(away), SETTLED),
        BodyOutcome::Keep { .. }
    ));
    let out = menu.send(&press(away), SETTLED);
    assert!(matches!(out, BodyOutcome::Close), "{out:?}");
    // Not while the pieces are still coming out: one may be on its way there.
    let out = menu.send(&press(away), 60);
    assert!(matches!(out, BodyOutcome::Keep { .. }), "{out:?}");
    // The subtitle is the menu, though it has no glass.
    let name = menu.piece(Key::named("sheet-subtitle-bare")).rect;
    let out = menu.send(&press(middle(name)), SETTLED);
    assert!(matches!(out, BodyOutcome::Keep { .. }), "{out:?}");
}

#[test]
fn a_standing_level_is_its_slider_bottom_to_top_until_the_release() {
    let mut menu = Menu::open(mixed(&Theme::dark()), false);
    let level = menu.piece(Key::named("level")).rect;
    let held = |menu: &Menu| menu.sheets.open.as_ref().expect("open").level_held;
    menu.send(&press(middle(level)), SETTLED);
    assert_eq!(held(&menu), Some(slider_key()));
    // Far off the level the drag is still its own.
    menu.send(&motion((level.x - 200.0, level.y - 50.0)), SETTLED);
    assert_eq!(held(&menu), Some(slider_key()));
    assert_eq!(menu.hovered(), Some(menu.node(slider_key())));
    let out = menu.send(&release((level.x - 200.0, level.y - 50.0)), SETTLED);
    assert!(!matches!(out, BodyOutcome::Close));
    assert_eq!(held(&menu), None);
    // A close mid-drag forgets it.
    menu.send(&press(middle(level)), SETTLED);
    menu.close(SETTLED);
    assert_eq!(held(&menu), None);
}

#[test]
fn the_whole_glyph_of_a_level_mutes_and_moves_no_level() {
    let mut menu = Menu::open(mixed(&Theme::dark()), false);
    let level = menu.piece(Key::named("level")).rect;
    let held = |menu: &Menu| menu.sheets.open.as_ref().expect("open").level_held;
    let up = |n: f32| (level.x + level.w / 2.0, level.y + level.h - n);
    // The glyph is drawn 16 to 36 px over the foot.
    for n in [4.0, 17.0, 35.0] {
        menu.send(&motion(up(n)), SETTLED);
        assert_eq!(menu.hovered(), Some(menu.node(mute_key())), "{n}");
    }
    menu.send(&press(up(30.0)), SETTLED);
    assert_eq!(held(&menu), Some(mute_key()));
    // Let go up the level it is no click and no volume.
    menu.send(&motion(up(120.0)), SETTLED);
    assert_eq!(menu.hovered(), None);
    menu.send(&release(up(120.0)), SETTLED);
    assert_eq!(held(&menu), None);
    menu.send(&motion(up(60.0)), SETTLED);
    assert_eq!(menu.hovered(), Some(menu.node(slider_key())));
}

#[test]
fn a_press_from_elsewhere_does_not_become_a_level_s() {
    let mut menu = Menu::open(mixed(&Theme::dark()), false);
    let level = menu.piece(Key::named("level")).rect;
    let tile = menu.piece(Key::indexed("tall", 0)).rect;
    menu.send(&press(middle(tile)), SETTLED);
    menu.send(&motion(middle(level)), SETTLED);
    let o = menu.sheets.open.as_ref().expect("open");
    let shown = menu.pieces(SETTLED);
    let tree = o.body.tree().expect("a tree");
    let ev = motion(middle(level));
    let at = aim(&shown, tree, middle(level), &mut None, true, &ev);
    assert_eq!(at, Aim::Between);
    assert_eq!(o.level_held, None);
}

#[test]
fn reduced_motion_fades_the_pieces_where_they_lie() {
    for body in [mixed(&Theme::dark()), plain()] {
        let mut menu = Menu::open(body, true);
        let rest = menu.pieces(SETTLED);
        assert!(!rest.is_empty() && rest.iter().all(|p| p.shown == 1.0));
        let still = |menu: &Menu, n: u64| {
            let shown = menu.pieces(n);
            assert_eq!(shown.len(), rest.len(), "{n} ms");
            for (a, b) in shown.iter().zip(&rest) {
                assert_eq!((a.rect, a.radius), (b.rect, b.radius), "{n} ms");
                assert_eq!(a.shown, shown[0].shown, "{n} ms: all together");
            }
            shown[0].shown
        };
        let (early, late) = (still(&menu, 40), still(&menu, 80));
        assert!(early < late && late <= 1.0, "{early} {late}");
        menu.close(SETTLED);
        let (early, late) = (still(&menu, SETTLED + 30), still(&menu, SETTLED + 70));
        assert!(early > late, "{early} {late}");
        assert!(menu.pieces(SETTLED + 300).is_empty());
    }
}

/// Five tiles of 40 in a body `shown` tall that clips them, as laid out.
fn clipped(shown: f32, tile: Tile) -> Vec<PieceOut> {
    let rows = (0..5).map(|n| {
        view::row(Key::indexed("cut", n))
            .size(100.0, 40.0)
            .interactive()
            .tile(tile)
    });
    let body = view::col(Key::named("clip"))
        .size(100.0, shown)
        .clip()
        .children(rows.map(|mut row| {
            row.style.flex_shrink = 0.0;
            row
        }));
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(body, Instant::now());
    tree.layout_measured((100.0, shown), measure);
    tree.pieces(Instant::now())
}

fn cut_pieces(shown: f32, tile: Tile) -> Vec<Piece> {
    let rows = clipped(shown, tile);
    let mut out = tiles(&rows, (0.0, 0.0), (0.0, 0.0), &|_| 1.0);
    cut_to_view(&mut out, (f32::NEG_INFINITY, f32::INFINITY));
    out
}

#[test]
fn a_piece_across_the_edge_of_a_clipping_body_is_cut_there() {
    let plain = Tile::Plain { radius: 18.0 };
    let pieces = cut_pieces(100.0, plain);
    let seen: Vec<(f32, f32)> = pieces.iter().map(|p| (p.seen.y, p.seen.h)).collect();
    assert_eq!(seen, [(0.0, 40.0), (40.0, 40.0), (80.0, 20.0)]);
    assert_eq!(pieces[2].rect.h, 40.0, "its content keeps its place");
    assert_eq!(pieces[2].seen_radius(), 10.0, "no rounder than half");
    assert_eq!(pieces[1].seen_radius(), 18.0);
    let glass: Vec<(Rect, f32)> = glass_shapes(&pieces).collect();
    assert_eq!(glass[2], (pieces[2].seen, 10.0));
}

#[test]
fn a_sliver_under_six_px_is_dropped() {
    let plain = Tile::Plain { radius: 18.0 };
    assert_eq!(cut_pieces(85.0, plain).len(), 2);
    assert_eq!(cut_pieces(86.0, plain).len(), 3);
}

#[test]
fn bare_text_is_cut_by_the_same_rule() {
    let pieces = cut_pieces(100.0, Tile::Bare);
    assert_eq!(pieces.len(), 3);
    assert!(pieces[2].is_cut());
    assert_eq!(pieces[2].seen.h, 20.0);
}

#[test]
fn every_kind_of_piece_keeps_its_ring() {
    let level = Tile::Level {
        percent: 50,
        slider: Key::named("slider"),
        mute: Key::named("mute"),
        muted: false,
    };
    let plain = Tile::Plain { radius: 18.0 };
    for tile in [Tile::Bare, Tile::Bubble, plain, level] {
        let mut rows = clipped(100.0, tile);
        rows[1].ringed = true;
        let out = tiles(&rows, (0.0, 0.0), (0.0, 0.0), &|_| 1.0);
        let ringed: Vec<_> = out.iter().filter(|p| p.ringed).map(|p| p.id).collect();
        assert_eq!(ringed, [Some(rows[1].id)], "{tile:?}");
    }
}

#[test]
fn the_pointer_is_on_a_cut_piece_only_where_it_shows() {
    let pieces = cut_pieces(100.0, Tile::Plain { radius: 18.0 });
    let tree = Tree::new(false, &Theme::dark());
    let at = |y| {
        let mut held = None;
        aim(
            &pieces,
            &tree,
            (50.0, y),
            &mut held,
            false,
            &motion((50.0, y)),
        )
    };
    assert_eq!(at(90.0), Aim::At(50.0, 90.0));
    assert_eq!(at(110.0), Aim::Outside, "the hidden part takes nothing");
}

#[test]
fn a_scrolled_window_cuts_at_the_edges_with_something_past_them() {
    let menu = Menu::open(plain(), false);
    let o = menu.sheets.open.as_ref().expect("open");
    let mut place = o.pieces_place(&menu.anchor, 0.0);
    place.window.h = 100.0;
    place.scroll = 10.0;
    let shown = menu_pieces(&o.body, &o.motion, &place, menu.at(SETTLED));
    let top = place.window.y;
    for p in &shown {
        assert!(p.seen.y >= top - 0.01, "{:?}", p.seen);
        assert!(p.seen.y + p.seen.h <= top + 100.0 + 0.01, "{:?}", p.seen);
    }
    assert!(shown.iter().any(Piece::is_cut), "one is cut, not dropped");
    assert_eq!(
        shown.first().map(|p| p.seen.y),
        Some(top),
        "cut at the edge"
    );
}

#[test]
fn an_unmarked_row_beside_marked_ones_is_a_plain_tile() {
    let mut rows = clipped(200.0, Tile::Bare);
    rows[1].tile = None;
    let laid = rows[1].rect;
    super::mark_rows(&mut rows);
    assert_eq!(rows[1].tile, Some(Tile::Plain { radius: 18.0 }));
    let now = rows[1].rect;
    assert_eq!((now.y, now.h), (laid.y + 2.0, laid.h - 4.0));
    // With no marked tile a row stays a row.
    for p in &mut rows {
        p.tile = None;
    }
    super::mark_rows(&mut rows);
    assert!(rows.iter().all(|p| p.tile.is_none()) && rows[1].rect == now);
}
