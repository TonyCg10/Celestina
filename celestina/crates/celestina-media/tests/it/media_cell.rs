//! The cell's duration pill, checkbox, missing, selected and loading looks.

use std::time::{Duration, Instant};

use celestina_app::{
    controls::{testing, ImageHandle, ThumbState},
    ControlSurface, Key, SurfaceLook, UiEvent, View,
};
use celestina_media::media_cell::{
    cell_event, cell_pointer, check_key, duration_text, media_cell, CellEvent, GlanceLook,
    MediaCell, MediaKind,
};
use celestina_paint::{PixmapId, Role, Theme};
use celestina_tokens::generated::opacity;
use celestina_ui::{view, DrawPart, DrawShape, Interaction, Tree, ViewKind};
use celestina_wayland::{InputEvent, Modifiers};

const SIZE: (f32, f32) = (170.0, 170.0);

fn key() -> Key {
    Key::named("cell")
}

fn cell() -> MediaCell {
    MediaCell {
        thumb: ThumbState::Ready(ImageHandle {
            id: PixmapId(3),
            size: (640, 480),
        }),
        duration: None,
        missing: None,
        selected: false,
        show_check: false,
        cursor: false,
        glance: None,
    }
}

/// A window with one cell at its top left, a surface and the pointer.
struct World {
    theme: Theme,
    tree: Tree,
    ia: Interaction,
    surface: ControlSurface,
}

impl World {
    fn new() -> World {
        let theme = Theme::dark();
        World {
            tree: Tree::new(true, &theme),
            theme,
            ia: Interaction::new(),
            surface: ControlSurface::new(),
        }
    }

    fn view(&self, cell: &MediaCell) -> View {
        let look = SurfaceLook {
            theme: &self.theme,
            size: (400.0, 300.0),
            text_scale: 1.0,
            reduced_motion: true,
        };
        self.surface.build(&look, &self.tree, Instant::now(), |cx| {
            view::col(Key::named("root"))
                .size(400.0, 300.0)
                .child(media_cell(key(), cell, SIZE, cx))
        })
    }

    /// Shows `cell` and puts the pointer at `at` over it.
    fn hover(&mut self, cell: &MediaCell, at: (f32, f32)) {
        self.tree.apply(self.view(cell), Instant::now());
        self.tree.layout_measured((400.0, 300.0), testing::measure);
        let ev = InputEvent::PointerMotion { x: at.0, y: at.1 };
        self.ia.pointer(&mut self.tree, &ev, Instant::now());
    }
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|c| find(c, key))
}

fn parts<'a>(view: &'a View, out: &mut Vec<&'a DrawPart>) {
    if let ViewKind::Draw { parts, .. } = &view.kind {
        out.extend(parts.iter());
    }
    for c in &view.children {
        parts(c, out);
    }
}

fn all_parts(view: &View) -> Vec<&DrawPart> {
    let mut out = Vec::new();
    parts(view, &mut out);
    out
}

fn icons(view: &View, out: &mut Vec<String>) {
    if let ViewKind::Icon { key, .. } = &view.kind {
        out.push(format!("{key:?}"));
    }
    for c in &view.children {
        icons(c, out);
    }
}

fn texts(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    testing::texts(view, &mut out);
    out
}

#[test]
fn duration_pill_formats_m_ss_and_h_mm_ss() {
    let s = Duration::from_secs;
    assert_eq!(duration_text(s(0)), "0:00");
    assert_eq!(duration_text(s(59)), "0:59");
    assert_eq!(duration_text(s(61)), "1:01");
    assert_eq!(duration_text(s(3599)), "59:59");
    assert_eq!(duration_text(s(3600)), "1:00:00");
    assert_eq!(duration_text(s(3725)), "1:02:05");
    assert_eq!(duration_text(Duration::from_millis(61_900)), "1:01");
    let w = World::new();
    let film = MediaCell {
        duration: Some(s(125)),
        ..cell()
    };
    assert_eq!(texts(&w.view(&film)), ["2:05"]);
    assert!(texts(&w.view(&cell())).is_empty(), "no duration, no pill");
}

#[test]
fn checkbox_shows_on_hover_selected_or_selecting() {
    let mut w = World::new();
    let check = check_key(key());
    assert!(find(&w.view(&cell()), check).is_none(), "hidden at rest");
    let selecting = MediaCell {
        show_check: true,
        ..cell()
    };
    assert!(find(&w.view(&selecting), check).is_some());
    let chosen = MediaCell {
        selected: true,
        ..cell()
    };
    assert!(find(&w.view(&chosen), check).is_some());
    w.hover(&cell(), (80.0, 80.0));
    assert!(
        find(&w.view(&cell()), check).is_some(),
        "shown under the pointer"
    );
    // The pointer on the checkbox itself keeps it shown.
    w.hover(&cell(), (170.0 - 6.0 - 11.0, 6.0 + 11.0));
    assert!(find(&w.view(&cell()), check).is_some());
    w.hover(&cell(), (300.0, 250.0));
    assert!(
        find(&w.view(&cell()), check).is_none(),
        "gone when it leaves"
    );
}

#[test]
fn missing_cell_is_dimmed_with_glyph() {
    let w = World::new();
    let film = MediaCell {
        missing: Some(MediaKind::Film),
        thumb: ThumbState::Failed,
        ..cell()
    };
    let shown = w.view(&film);
    let node = find(&shown, key()).expect("the cell");
    assert_eq!(node.opacity, opacity::DISABLED_CONTENT);
    let mut names = Vec::new();
    icons(node, &mut names);
    assert!(
        names.iter().any(|n| n.contains("file-video-camera")),
        "{names:?}"
    );
    let image = MediaCell {
        missing: Some(MediaKind::Image),
        ..film
    };
    let mut names = Vec::new();
    icons(&w.view(&image), &mut names);
    assert!(names.iter().any(|n| n.contains("file-image")), "{names:?}");
    let fine = w.view(&cell());
    assert_eq!(find(&fine, key()).expect("the cell").opacity, 1.0);
}

#[test]
fn selected_cell_has_ring_and_wash() {
    let w = World::new();
    let has = |v: &View, role: Role| all_parts(v).iter().any(|p| p.ink.role == role);
    let rest = w.view(&cell());
    assert!(!has(&rest, Role::SelectedWash));
    let chosen = w.view(&MediaCell {
        selected: true,
        ..cell()
    });
    assert!(has(&chosen, Role::SelectedWash), "the wash");
    let ring = all_parts(&chosen).into_iter().find(|p| {
        matches!(p.shape, DrawShape::Rim { width, .. } if width == 2.0)
            && p.ink.role == Role::SelectedBar
    });
    assert!(ring.is_some(), "a 2 px accent outline");
    // The checkbox of a chosen cell is an accent disc.
    let check = find(&chosen, check_key(key())).expect("the checkbox");
    assert!(all_parts(check).iter().any(|p| p.ink.role == Role::Accent));
}

#[test]
fn glance_shows_progress_and_the_muted_mark() {
    let w = World::new();
    let film = MediaCell {
        glance: Some(GlanceLook {
            picture: None,
            progress: 0.5,
        }),
        ..cell()
    };
    let shown = w.view(&film);
    let all = all_parts(&shown);
    assert!(all.iter().any(|p| p.ink.role == Role::MediaProgress));
    assert!(all.iter().any(|p| p.ink.role == Role::MediaProgressTrack));
    let mut names = Vec::new();
    icons(&shown, &mut names);
    assert!(names.iter().any(|n| n.contains("media-volume-muted")));
    assert!(!all_parts(&w.view(&cell()))
        .iter()
        .any(|p| p.ink.role == Role::MediaProgress));
}

#[test]
fn clicks_map_to_cell_events() {
    assert_eq!(
        cell_event(key(), &UiEvent::Click(key())),
        Some(CellEvent::Open)
    );
    assert_eq!(
        cell_event(key(), &UiEvent::Activate(key())),
        Some(CellEvent::Open)
    );
    assert_eq!(
        cell_event(key(), &UiEvent::Click(check_key(key()))),
        Some(CellEvent::ToggleSelect)
    );
    assert_eq!(
        cell_event(key(), &UiEvent::Click(Key::named("other"))),
        None
    );
}

#[test]
fn only_a_ready_or_failed_cell_is_a_picture() {
    let w = World::new();
    let loading = MediaCell {
        thumb: ThumbState::Loading,
        ..cell()
    };
    let shown = w.view(&loading);
    assert!(find(&shown, key()).is_some());
    let mut picture = false;
    fn look(v: &View, found: &mut bool) {
        *found |= matches!(v.kind, ViewKind::Picture { .. });
        v.children.iter().for_each(|c| look(c, found));
    }
    look(&shown, &mut picture);
    assert!(!picture, "no picture while loading");
    look(&w.view(&cell()), &mut picture);
    assert!(picture);
}

/// The events of the cell for a press and release of `button` at `at`, with
/// Ctrl held or not, through the real interaction.
fn pointer_events(button: u32, ctrl: bool, at: (f32, f32)) -> Vec<UiEvent> {
    let mut w = World::new();
    w.tree.apply(w.view(&cell()), Instant::now());
    w.tree.layout_measured((400.0, 300.0), testing::measure);
    let now = Instant::now();
    w.ia.key(
        &mut w.tree,
        &InputEvent::Modifiers(Modifiers {
            ctrl,
            ..Modifiers::default()
        }),
    );
    let (x, y) = at;
    let mut out =
        w.ia.pointer(&mut w.tree, &InputEvent::PointerMotion { x, y }, now);
    out.extend(w.ia.pointer(
        &mut w.tree,
        &InputEvent::PointerPress {
            x,
            y,
            button,
            serial: 1,
        },
        now,
    ));
    out.extend(w.ia.pointer(
        &mut w.tree,
        &InputEvent::PointerRelease {
            x,
            y,
            button,
            serial: 2,
        },
        now,
    ));
    out
}

fn meant(events: &[UiEvent]) -> Vec<CellEvent> {
    events
        .iter()
        .filter_map(|ev| cell_pointer(key(), SIZE, ev))
        .collect()
}

#[test]
fn plain_release_opens() {
    assert_eq!(
        meant(&pointer_events(0x110, false, (80.0, 80.0))),
        [CellEvent::Open]
    );
}

#[test]
fn ctrl_release_toggles() {
    assert_eq!(
        meant(&pointer_events(0x110, true, (80.0, 80.0))),
        [CellEvent::ToggleSelect]
    );
}

#[test]
fn right_release_opens_menu() {
    assert_eq!(
        meant(&pointer_events(0x111, false, (80.0, 80.0))),
        [CellEvent::Menu]
    );
}

#[test]
fn a_release_off_the_cell_means_nothing() {
    use celestina_ui::{KeyMods, PointerButton, PointerEvent, PointerPhase};
    let off = UiEvent::Pointer(
        key(),
        PointerEvent {
            phase: PointerPhase::Release,
            pos: (-4.0, 20.0),
            button: Some(PointerButton::Left),
            mods: KeyMods::default(),
            clicks: 1,
        },
    );
    assert_eq!(cell_pointer(key(), SIZE, &off), None);
}

/// `cell` built at `now` with motion over `surface`.
fn moving_view(surface: &ControlSurface, cell: &MediaCell, now: Instant) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(false, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (400.0, 300.0),
        text_scale: 1.0,
        reduced_motion: false,
    };
    surface.build(&look, &tree, now, |cx| media_cell(key(), cell, SIZE, cx))
}

fn opacity_of(view: &View, part: &str) -> Option<f32> {
    fn walk<'a>(view: &'a View, out: &mut Vec<&'a View>) {
        out.push(view);
        view.children.iter().for_each(|c| walk(c, out));
    }
    let mut all = Vec::new();
    walk(view, &mut all);
    let wanted = match part {
        "picture" => {
            |v: &&View| matches!(v.kind, ViewKind::Picture { id, .. } if id == PixmapId(3))
        }
        _ => |v: &&View| matches!(v.kind, ViewKind::Picture { id, .. } if id == PixmapId(9)),
    };
    all.into_iter().find(wanted).map(|v| v.opacity)
}

#[test]
fn a_picture_that_becomes_ready_fades_in_over_150_ms() {
    let surface = ControlSurface::new();
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let loading = MediaCell {
        thumb: ThumbState::Loading,
        ..cell()
    };
    assert_eq!(
        opacity_of(&moving_view(&surface, &loading, t0), "picture"),
        None
    );
    assert_eq!(
        opacity_of(&moving_view(&surface, &cell(), ms(10)), "picture"),
        Some(0.0)
    );
    let half = opacity_of(&moving_view(&surface, &cell(), ms(85)), "picture").unwrap();
    assert!((half - 0.5).abs() < 0.02, "{half}");
    assert_eq!(
        opacity_of(&moving_view(&surface, &cell(), ms(160)), "picture"),
        Some(1.0)
    );
    // A cell built ready shows its picture at once.
    let fresh = ControlSurface::new();
    assert_eq!(
        opacity_of(&moving_view(&fresh, &cell(), t0), "picture"),
        Some(1.0)
    );
}

#[test]
fn a_glance_frame_fades_in_over_150_ms() {
    let surface = ControlSurface::new();
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let glancing = MediaCell {
        glance: Some(GlanceLook {
            picture: Some(ImageHandle {
                id: PixmapId(9),
                size: (640, 480),
            }),
            progress: 0.0,
        }),
        ..cell()
    };
    moving_view(&surface, &cell(), t0);
    assert_eq!(
        opacity_of(&moving_view(&surface, &glancing, ms(10)), "glance"),
        Some(0.0)
    );
    let half = opacity_of(&moving_view(&surface, &glancing, ms(85)), "glance").unwrap();
    assert!((half - 0.5).abs() < 0.02, "{half}");
    assert_eq!(
        opacity_of(&moving_view(&surface, &glancing, ms(160)), "glance"),
        Some(1.0)
    );
}
