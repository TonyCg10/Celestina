//! The pages canvas on the bench: layout, zoom, fit, tiles and their caches,
//! the reading filter and fade, and the worker over the fixtures.

use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

use calcita_core::{reading::Reading, zoom::ZoomMode};
use calcita_render::{Document, Limits, PxRect, Raster};
use celestina_app::{controls::ImageHandle, ControlSurface, SurfaceLook};
use celestina_paint::{PixmapId, Theme};
use celestina_ui::{
    KeyMods, PointerButton, PointerEvent, PointerPhase, Tree, UiEvent, View, ViewKind,
};

use crate::{
    bar::{self, Control},
    canvas::{self, canvas_key, tile_key},
    doc::{DocState, Status, PAGE_GAP, RING},
    reading::{self, ROWS},
    tiles::{Gpu, TileKey, CPU_BUDGET, GPU_BUDGET, TILE},
    worker::{Answer, Post, Reply},
};

const LETTER: (f32, f32) = (612.0, 792.0);

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn bench(pages: usize) -> DocState {
    DocState::with_pages(PathBuf::from("informe.pdf"), &vec![LETTER; pages])
}

/// Uploads recorded with made-up ids; what is live is what was not released.
#[derive(Default)]
struct FakeGpu {
    next: u32,
    live: Vec<ImageHandle>,
    uploads: usize,
}

impl Gpu for FakeGpu {
    fn upload(&mut self, _: &[u8], size: (u32, u32)) -> Option<ImageHandle> {
        self.next += 1;
        self.uploads += 1;
        let handle = ImageHandle {
            id: PixmapId(self.next),
            size,
        };
        self.live.push(handle);
        Some(handle)
    }

    fn release(&mut self, image: ImageHandle) {
        self.live.retain(|h| *h != image);
    }
}

impl FakeGpu {
    fn live_bytes(&self) -> usize {
        self.live
            .iter()
            .map(|h| h.size.0 as usize * h.size.1 as usize * 4)
            .sum()
    }
}

fn solid(px: (u32, u32), v: u8) -> Raster {
    Raster {
        px,
        rgba: vec![v; px.0 as usize * px.1 as usize * 4],
    }
}

/// Answers every asked tile with a grey raster.
fn feed(doc: &mut DocState) {
    for request in doc.asked().to_vec() {
        let raster = solid((request.region.w, request.region.h), 200);
        doc.take(Reply {
            epoch: 0,
            answer: Answer::Tile {
                request,
                raster: Ok(raster),
            },
        });
    }
}

fn channel() -> (Post, mpsc::Receiver<Reply>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let post: Post = Arc::new(move |reply| {
        let _ = tx.lock().map(|tx| tx.send(reply));
    });
    (post, rx)
}

fn open(name: &str) -> (DocState, mpsc::Receiver<Reply>) {
    let bytes: Arc<[u8]> = std::fs::read(fixture(name)).unwrap_or_default().into();
    let (post, rx) = channel();
    (
        DocState::open(fixture(name), bytes, String::new(), post),
        rx,
    )
}

/// Takes replies until `done` holds, failing after a while.
fn pump(doc: &mut DocState, rx: &mpsc::Receiver<Reply>, done: impl Fn(&DocState) -> bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while !done(doc) {
        assert!(Instant::now() < until, "no reply in time: {doc:?}");
        if let Ok(reply) = rx.recv_timeout(Duration::from_millis(50)) {
            doc.take(reply);
        }
    }
}

fn wheel(pos: (f32, f32), dy: f32, notches: f32, ctrl: bool) -> UiEvent {
    UiEvent::Pointer(
        canvas_key(),
        PointerEvent {
            phase: PointerPhase::Wheel {
                dx: 0.0,
                dy,
                notches,
            },
            pos,
            button: None,
            mods: KeyMods { shift: false, ctrl },
            clicks: 0,
        },
    )
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn only_visible_tiles_are_requested() {
    let mut doc = bench(300);
    doc.set_mode(ZoomMode::Free(4.0));
    doc.set_viewport((800.0, 600.0));
    doc.go_to(100);
    let asked = doc.asked().to_vec();
    assert!(!asked.is_empty());
    let visible = doc.tiles_at(doc.offset(), 0.0);
    let ring = doc.tiles_at(doc.offset(), RING);
    let key = |r: &crate::worker::Request| {
        TileKey::new(r.page, r.scale, r.region.x / TILE, r.region.y / TILE)
    };
    // The view's tiles first, then the ring's; nothing beyond.
    for (at, request) in asked.iter().enumerate() {
        assert!(
            ring.contains(&key(request)),
            "{request:?} is outside the ring"
        );
        if at < visible.len() {
            assert!(visible.contains(&key(request)));
        }
    }
    assert!(asked.iter().all(|r| (99..=100).contains(&r.page)));
    // A 4× letter page is 3 × 4 tiles; the 800 px view sees one column.
    assert!(asked.iter().all(|r| r.region.x == 0));
}

#[test]
fn a_stale_tile_is_dropped() {
    let mut doc = bench(3);
    doc.set_viewport((800.0, 600.0));
    let stale = doc.asked()[0];
    doc.zoom_step(true);
    assert_ne!(doc.generation(), stale.gen);
    let kept = doc.take(Reply {
        epoch: 0,
        answer: Answer::Tile {
            request: stale,
            raster: Ok(solid((stale.region.w, stale.region.h), 9)),
        },
    });
    assert!(!kept);
    assert_eq!(doc.held_bytes().0, 0);
    let fresh = doc.asked()[0];
    assert_eq!(fresh.gen, doc.generation());
    feed(&mut doc);
    assert!(doc.held_bytes().0 > 0);
}

#[test]
fn tiles_are_bounded() {
    // A page past the 14 400 pt clamp, at the top of the ladder.
    let mut wide = DocState::with_pages(PathBuf::from("plano.pdf"), &[(40_000.0, 900.0)]);
    wide.set_mode(ZoomMode::Free(4.0));
    wide.set_viewport((2560.0, 1440.0));
    assert!(close(wide.pages[0].size.0, 14_400.0));
    for request in wide.asked() {
        assert!(request.region.w <= TILE && request.region.h <= TILE);
    }

    let mut doc = bench(300);
    doc.set_mode(ZoomMode::Free(2.0));
    doc.set_viewport((1600.0, 1000.0));
    let mut gpu = FakeGpu::default();
    for page in (0..300).step_by(3) {
        doc.go_to(page);
        feed(&mut doc);
        doc.images(&mut gpu);
        let (cpu, uploads) = doc.held_bytes();
        assert!(cpu <= CPU_BUDGET, "rasters {cpu}");
        assert!(uploads <= GPU_BUDGET, "uploads {uploads}");
        assert_eq!(gpu.live_bytes(), uploads + 2 * 4 * 4 * 4);
    }
    assert!(gpu.uploads * 1024 * 1024 * 4 > GPU_BUDGET);
}

#[test]
fn fit_width_and_fit_page_follow_the_window() {
    let mut doc = bench(3);
    doc.set_viewport((800.0, 600.0));
    assert!(close(doc.scale(), 780.0 / 612.0));
    doc.set_viewport((1000.0, 600.0));
    assert!(close(doc.scale(), 980.0 / 612.0));
    doc.set_mode(ZoomMode::FitPage);
    assert!(close(doc.scale(), (980.0_f32 / 612.0).min(580.0 / 792.0)));
    doc.set_viewport((1000.0, 900.0));
    assert!(close(doc.scale(), (980.0_f32 / 612.0).min(880.0 / 792.0)));
    // A free factor stays put.
    doc.set_mode(ZoomMode::Free(1.5));
    doc.set_viewport((700.0, 500.0));
    assert!(close(doc.scale(), 1.5));
    // The bar's fit segment fits again.
    let fit = celestina_app::controls::segment_key(&bar::key(Control::Fit), 0);
    assert!(canvas::react(&mut doc, &UiEvent::Click(fit)));
    assert_eq!(doc.zoom, ZoomMode::FitWidth);
    assert!(close(doc.scale(), 680.0 / 612.0));
}

#[test]
fn zoom_steps_walk_the_ladder() {
    let mut doc = bench(3);
    // Fitted at 1.13: the step starts from it.
    doc.set_viewport((612.0 * 1.13 + 20.0, 600.0));
    assert!(close(doc.scale(), 1.13));
    let zoom_in = UiEvent::Click(bar::key(Control::ZoomIn));
    let zoom_out = UiEvent::Click(bar::key(Control::ZoomOut));
    canvas::react(&mut doc, &zoom_in);
    assert_eq!(doc.zoom, ZoomMode::Free(1.25));
    let mut seen = vec![doc.scale()];
    for _ in 0..8 {
        canvas::react(&mut doc, &zoom_in);
        seen.push(doc.scale());
    }
    assert_eq!(seen, vec![1.25, 1.5, 1.75, 2.0, 3.0, 4.0, 4.0, 4.0, 4.0]);
    canvas::react(&mut doc, &zoom_out);
    assert_eq!(doc.scale(), 3.0);
    for _ in 0..12 {
        canvas::react(&mut doc, &zoom_out);
    }
    assert_eq!(doc.zoom, ZoomMode::Free(0.5));
}

#[test]
fn ctrl_wheel_keeps_the_point_under_the_pointer() {
    let mut doc = bench(5);
    doc.set_mode(ZoomMode::Free(1.5));
    doc.set_viewport((800.0, 600.0));
    doc.go_to(1);
    doc.scroll_by(30.0, 140.0, false);
    let pointer = (420.0, 260.0);
    let (ox, oy) = doc.offset();
    let (px, py, _, _) = doc.page_rect(1).unwrap_or_default();
    let point = ((ox + pointer.0 - px) / 1.5, (oy + pointer.1 - py) / 1.5);
    assert!(canvas::react(&mut doc, &wheel(pointer, -10.0, -1.0, true)));
    assert_eq!(doc.zoom, ZoomMode::Free(1.75));
    let after = doc.to_view(1, point).unwrap_or_default();
    assert!(
        (after.0 - pointer.0).abs() < 0.5 && (after.1 - pointer.1).abs() < 0.5,
        "{after:?}"
    );
    // A wheel without Ctrl scrolls; a touchpad zooms by steps of its travel.
    let before = doc.offset();
    assert!(canvas::react(&mut doc, &wheel(pointer, 40.0, 1.0, false)));
    assert!(doc.offset().1 > before.1);
    assert!(!canvas::react(&mut doc, &wheel(pointer, 20.0, 0.0, true)));
    assert!(canvas::react(&mut doc, &wheel(pointer, 40.0, 0.0, true)));
    assert_eq!(doc.zoom, ZoomMode::Free(1.5));
}

#[test]
fn the_current_page_is_the_one_at_a_third() {
    let mut doc = bench(4);
    doc.set_mode(ZoomMode::Free(1.0));
    doc.set_viewport((800.0, 600.0));
    assert_eq!(doc.page, 0);
    // Tops at 12, 816, 1620; the line a third down is at offset + 200.
    doc.scroll_by(0.0, 600.0, false);
    assert_eq!(doc.page, 0);
    doc.scroll_by(0.0, 20.0, false);
    assert_eq!(doc.page, 1);
    assert_eq!(doc.bar_state().page, 2);
    doc.scroll_by(0.0, 1.0e6, false);
    assert_eq!(doc.page, 3);
    // A middle drag pans the other way (a left one selects text).
    let press = |phase, pos| {
        UiEvent::Pointer(
            canvas_key(),
            PointerEvent {
                phase,
                pos,
                button: Some(PointerButton::Middle),
                mods: KeyMods::default(),
                clicks: 1,
            },
        )
    };
    let before = doc.offset();
    canvas::react(&mut doc, &press(PointerPhase::Press, (100.0, 100.0)));
    canvas::react(&mut doc, &press(PointerPhase::Drag, (100.0, 400.0)));
    canvas::react(&mut doc, &press(PointerPhase::Release, (100.0, 400.0)));
    assert!(close(doc.offset().1, before.1 - 300.0));
}

#[test]
fn the_page_field_grammar_moves_the_view() {
    let mut doc = bench(10);
    doc.set_viewport((800.0, 600.0));
    let tops = doc.page_tops();
    assert_eq!(doc.submit_page("5"), Ok(()));
    assert_eq!(doc.page, 4);
    assert!(close(doc.offset().1, tops[4] - PAGE_GAP));
    assert_eq!(doc.submit_page("+2"), Ok(()));
    assert_eq!(doc.page, 6);
    assert!(doc.submit_page("43").is_err());
    assert_eq!(doc.page, 6);
    assert!(doc.page_error.is_some());
    doc.typed = Some("3".to_owned());
    assert!(canvas::react(
        &mut doc,
        &UiEvent::Activate(bar::page_input_key())
    ));
    assert_eq!(doc.page, 2);
    assert_eq!(doc.typed, None);
    assert_eq!(doc.page_error, None);
}

#[test]
fn the_reading_position_is_restored() {
    let (mut doc, rx) = open("three-pages.pdf");
    let left = Reading {
        page: 3,
        zoom: ZoomMode::Free(1.5),
        dark: true,
    };
    doc.restore(left);
    pump(&mut doc, &rx, |d| d.status == Status::Ready);
    doc.set_viewport((800.0, 600.0));
    assert_eq!(doc.page, 2);
    assert_eq!(doc.zoom, ZoomMode::Free(1.5));
    assert!(doc.dark);
    assert_eq!(doc.reading(), left);
    // On a measured document it applies at once.
    let mut bench = bench(10);
    bench.set_viewport((800.0, 600.0));
    bench.restore(Reading {
        page: 7,
        zoom: ZoomMode::FitPage,
        dark: false,
    });
    assert_eq!(bench.page, 6);
    assert_eq!(bench.zoom, ZoomMode::FitPage);
    assert_eq!(bench.reading().page, 7);
}

/// The filter's definition on one straight pixel: the matrix on the inverted channels.
fn shade(rows: &[[f32; 3]; 3], px: [u8; 4]) -> [u8; 4] {
    let inv: Vec<f32> = px[..3]
        .iter()
        .map(|c| 1.0 - f32::from(*c) / 255.0)
        .collect();
    let dot = |r: [f32; 3]| {
        let v = r[0] * inv[0] + r[1] * inv[1] + r[2] * inv[2];
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [dot(rows[0]), dot(rows[1]), dot(rows[2]), px[3]]
}

#[test]
fn reading_filter_is_the_matrix_on_inverted_channels() {
    let rows = ROWS;
    assert_eq!(reading::turn([0, 0, 0, 255]), [255, 255, 255, 255]);
    assert_eq!(reading::turn([255, 255, 255, 255]), [0, 0, 0, 255]);
    for colour in [
        [200, 30, 90, 255],
        [12, 140, 230, 255],
        [251, 247, 238, 255],
    ] {
        assert_eq!(reading::turn(colour), shade(&rows, colour));
    }
    // A page with images, pixel for pixel.
    let bytes: Arc<[u8]> = std::fs::read(fixture("scan-like.pdf"))
        .unwrap_or_default()
        .into();
    let document = Document::open(bytes, "");
    assert!(document.is_ok());
    let Ok(document) = document else { return };
    let raster = document.render(0, 0.5, PxRect::new(0, 0, 256, 256), &Limits::default());
    assert!(raster.is_ok());
    let Ok(raster) = raster else { return };
    let filtered = reading::filtered(&raster.rgba);
    for (out, px) in filtered
        .as_chunks::<4>()
        .0
        .iter()
        .zip(raster.rgba.as_chunks::<4>().0)
    {
        assert_eq!(out, &shade(&rows, *px));
    }
}

#[test]
fn toggle_keeps_the_raster() {
    let mut doc = bench(3);
    doc.set_viewport((800.0, 600.0));
    feed(&mut doc);
    let mut gpu = FakeGpu::default();
    doc.images(&mut gpu);
    let held = doc.held_bytes().0;
    let shown = doc.tiles_at(doc.shown(), 0.0);
    assert!(!shown.is_empty());
    let asked = doc.asked().to_vec();
    assert!(canvas::react(
        &mut doc,
        &UiEvent::Click(bar::key(Control::Dark))
    ));
    assert!(doc.dark);
    assert_eq!(doc.asked(), asked.as_slice());
    doc.images(&mut gpu);
    assert_eq!(doc.held_bytes().0, held);
    for tile in &shown {
        assert!(doc.has_raster(tile));
        assert!(doc.upload_of(*tile, true).is_some());
    }
    doc.toggle_dark();
    let uploads = gpu.uploads;
    doc.images(&mut gpu);
    assert_eq!(gpu.uploads, uploads, "the plain tiles were still uploaded");
    assert_eq!(doc.asked(), asked.as_slice());
}

/// Builds the canvas through one control surface at the frames' times.
struct Frames {
    surface: ControlSurface,
    theme: Theme,
    tree: Tree,
}

impl Frames {
    fn new() -> Frames {
        let theme = Theme::dark();
        let tree = Tree::new(true, &theme);
        Frames {
            surface: ControlSurface::new(),
            theme,
            tree,
        }
    }

    fn canvas(&self, doc: &DocState, now: Instant, reduced: bool) -> View {
        let look = SurfaceLook {
            theme: &self.theme,
            size: (800.0, 648.0),
            text_scale: 1.0,
            reduced_motion: reduced,
        };
        self.surface
            .build(&look, &self.tree, now, |cx| canvas::canvas(doc, cx))
    }
}

fn alpha_of(view: &View, key: celestina_ui::Key) -> Option<f32> {
    if view.key == key {
        if let ViewKind::Image { alpha, .. } = view.kind {
            return Some(alpha);
        }
    }
    view.children.iter().find_map(|child| alpha_of(child, key))
}

fn find(view: &View, key: celestina_ui::Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn images(view: &View) -> usize {
    let own = usize::from(matches!(view.kind, ViewKind::Image { .. }));
    own + view.children.iter().map(images).sum::<usize>()
}

fn uploaded_bench() -> (DocState, FakeGpu, TileKey) {
    let mut doc = bench(3);
    doc.set_viewport((800.0, 600.0));
    feed(&mut doc);
    let mut gpu = FakeGpu::default();
    doc.images(&mut gpu);
    // Let the first tiles' fade-in run out: these tests are about the others.
    let now = Instant::now();
    doc.step(now, false);
    doc.step(now + Duration::from_secs(1), false);
    let tile = doc.tiles_at(doc.shown(), 0.0)[0];
    (doc, gpu, tile)
}

#[test]
fn reduced_motion_toggles_at_once() {
    let (mut doc, mut gpu, tile) = uploaded_bench();
    let frames = Frames::new();
    let t0 = Instant::now();
    frames.canvas(&doc, t0, true);
    doc.toggle_dark();
    doc.step(t0, true);
    assert!(!doc.fading());
    doc.images(&mut gpu);
    let view = frames.canvas(&doc, t0, true);
    assert_eq!(alpha_of(&view, tile_key(tile, true)), Some(1.0));
    assert_eq!(alpha_of(&view, tile_key(tile, false)), None);

    // With motion the two images cross over 200 ms, one frame's extra cost.
    let (mut doc, mut gpu, tile) = uploaded_bench();
    let frames = Frames::new();
    let rest = frames.canvas(&doc, t0, false);
    doc.toggle_dark();
    doc.step(t0, false);
    assert!(doc.fading());
    doc.images(&mut gpu);
    frames.canvas(&doc, t0, false);
    let mid = frames.canvas(&doc, t0 + Duration::from_millis(100), false);
    let dark = alpha_of(&mid, tile_key(tile, true)).unwrap_or_default();
    assert!(dark > 0.0 && dark < 1.0, "{dark}");
    assert_eq!(alpha_of(&mid, tile_key(tile, false)), Some(1.0));
    assert!(images(&mid) <= 2 * images(&rest));
    let done = frames.canvas(&doc, t0 + Duration::from_millis(250), false);
    assert_eq!(alpha_of(&done, tile_key(tile, true)), Some(1.0));
    assert_eq!(alpha_of(&done, tile_key(tile, false)), None);
    assert!(!doc.step(t0 + Duration::from_millis(250), false));
}

#[test]
fn tiles_render_at_the_device_scale_and_draw_at_logical_size() {
    let mut doc = bench(3);
    doc.set_viewport((800.0, 600.0));
    let plain = doc.tiles_at(doc.shown(), 0.0)[0];
    assert!(doc.set_dpr(2.0));
    assert!(!doc.set_dpr(2.0));
    let sharp = doc.tiles_at(doc.shown(), 0.0)[0];
    assert_eq!(sharp.scale(), plain.scale() * 2.0);
    assert!(!doc.asked().is_empty(), "the change asks for tiles at once");
    assert!(!doc.asked().is_empty(), "the change asks for tiles at once");
    assert!(doc.asked().iter().all(|r| r.scale == sharp.scale()));
    feed(&mut doc);
    let mut gpu = FakeGpu::default();
    doc.images(&mut gpu);
    let view = Frames::new().canvas(&doc, Instant::now(), true);
    let node = find(&view, tile_key(sharp, false));
    let px = crate::tiles::page_px(doc.pages[0].size, sharp.scale());
    let r = sharp.region(px);
    let want = |v: u32| taffy::Dimension::length((v as f32 / 2.0).round());
    let style = node.map(|n| (n.style.size.width, n.style.size.height));
    assert_eq!(style, Some((want(r.w), want(r.h))));
    // The page keeps its logical size.
    assert!(r.w as f32 / 2.0 <= doc.page_rects()[0].2 + 1.0);
}

#[test]
fn a_dead_worker_restarts_once() {
    let (mut doc, rx) = open("three-pages.pdf");
    pump(&mut doc, &rx, |d| d.status == Status::Ready);
    doc.set_viewport((800.0, 600.0));
    doc.kill_worker();
    let until = Instant::now() + Duration::from_secs(10);
    while !doc.check_worker(Instant::now()) {
        assert!(Instant::now() < until, "the dead worker was not seen");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(doc.restarts(), 1);
    assert_eq!(doc.status, Status::Ready);
    // The new worker opens again and draws the view.
    let first = doc.tiles_at(doc.offset(), 0.0)[0];
    pump(&mut doc, &rx, |d| d.has_raster(&first));
    doc.kill_worker();
    let until = Instant::now() + Duration::from_secs(10);
    while !doc.check_worker(Instant::now()) {
        assert!(Instant::now() < until, "the second death was not seen");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(doc.status, Status::Dead);
}

#[test]
fn a_300_page_open_is_cheap() {
    let (mut doc, rx) = open("many-pages.pdf");
    pump(&mut doc, &rx, |d| d.status == Status::Ready);
    assert_eq!(doc.pages.len(), 300);
    assert_eq!(doc.held_bytes(), (0, 0));
    doc.set_viewport((800.0, 600.0));
    let asked = doc.asked().len();
    // The tile being drawn already is not in the batch.
    assert!(asked <= 4, "{asked} tiles asked");
    assert!(doc.asked().iter().all(|r| r.page <= 1));
    let wanted: Vec<TileKey> = doc.tiles_at(doc.offset(), RING);
    pump(&mut doc, &rx, |d| wanted.iter().all(|t| d.has_raster(t)));
    // Nothing more was drawn than was asked.
    std::thread::sleep(Duration::from_millis(100));
    while let Ok(reply) = rx.try_recv() {
        doc.take(reply);
    }
    let expected: usize = wanted
        .iter()
        .map(|t| {
            let r = t.region(crate::tiles::page_px(doc.pages[t.page].size, t.scale()));
            r.w as usize * r.h as usize * 4
        })
        .sum();
    assert_eq!(doc.held_bytes().0, expected);
}

#[test]
fn the_document_view_is_the_bar_over_the_canvas() {
    let mut doc = bench(12);
    doc.set_viewport((800.0, 600.0));
    doc.go_to(4);
    let view = crate::tests::surface_view((800.0, 648.0), |cx| canvas::document_view(&doc, cx));
    assert_eq!(view.key, canvas::document_key());
    let keys: Vec<_> = view.children.iter().map(|child| child.key).collect();
    assert_eq!(
        keys,
        vec![celestina_ui::Key::named("calcita-bar"), canvas::stage_key()]
    );
    let stage: Vec<_> = view.children[1].children.iter().map(|c| c.key).collect();
    assert_eq!(stage, vec![canvas_key()], "no card is open");
    let mut words = Vec::new();
    celestina_app::controls::testing::texts(&view, &mut words);
    assert!(words.contains(&"5 / 12".to_owned()), "{words:?}");
    // Papers sit at whole px.
    let tree = celestina_app::controls::testing::laid_out(view, (800.0, 648.0));
    let paper = celestina_app::controls::testing::rect_of(&tree, canvas::paper_key(4, false));
    assert_eq!((paper.x.fract(), paper.y.fract()), (0.0, 0.0));
}

#[test]
fn a_new_tile_fades_in_over_150_ms_and_the_stand_ins_wait_for_it() {
    let mut doc = bench(3);
    doc.set_viewport((800.0, 600.0));
    feed(&mut doc);
    let mut gpu = FakeGpu::default();
    doc.images(&mut gpu);
    let tile = doc.tiles_at(doc.shown(), 0.0)[0];
    let t0 = Instant::now();
    assert_eq!(doc.tile_alpha(tile, false), 0.0, "uploaded, not yet drawn");
    assert!(doc.step(t0, false), "the fade asks for frames");
    assert_eq!(doc.tile_alpha(tile, false), 0.0);
    doc.step(t0 + Duration::from_millis(75), false);
    let half = doc.tile_alpha(tile, false);
    assert!(half > 0.4 && half < 0.6, "{half}");
    assert!(!doc.step(t0 + Duration::from_millis(200), false));
    assert_eq!(doc.tile_alpha(tile, false), 1.0);
}

#[test]
fn a_zoom_step_draws_the_new_layout_shrunk_about_its_anchor_and_grows_to_rest() {
    let (mut doc, _gpu, _tile) = uploaded_bench();
    let t0 = Instant::now();
    assert!(doc.zoom_pose().is_none());
    assert!(doc.zoom_at(1, (400.0, 300.0)));
    let (start, anchor) = doc.zoom_pose().unwrap_or((1.0, (0.0, 0.0)));
    assert!(start < 1.0, "a step in starts smaller: {start}");
    assert_eq!(anchor, (400.0, 300.0));
    assert!(doc.step(t0, false));
    doc.step(t0 + Duration::from_millis(90), false);
    let mid = doc.zoom_pose().map_or(0.0, |(s, _)| s);
    assert!(mid > start && mid < 1.0, "{start} {mid}");
    assert!(!doc.step(t0 + Duration::from_millis(300), false));
    assert!(doc.zoom_pose().is_none());
    // Reduced motion lands at once; a fit after a resize never glides.
    assert!(doc.zoom_at(1, (400.0, 300.0)));
    assert!(!doc.step(t0, true));
    assert!(doc.zoom_pose().is_none());
    doc.set_viewport((700.0, 500.0));
    assert!(doc.zoom_pose().is_none());
}

#[test]
fn the_cards_over_the_pages_fade_in() {
    let mut doc = bench(3);
    doc.set_viewport((800.0, 600.0));
    doc.search.open = true;
    doc.outline.open = true;
    let view = crate::tests::surface_view((800.0, 648.0), |cx| canvas::document_view(&doc, cx));
    for key in [crate::search::card_key(), crate::outline::card_key()] {
        assert!(
            find(&view, key).is_some_and(|card| card.fades_in),
            "{key:?}"
        );
    }
}
