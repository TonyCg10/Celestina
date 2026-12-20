//! The Material section on the in-memory backing: the page's handlers and the
//! worker's engine run in the test's thread (`Bench::pump` is the worker's turn).

use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{channel, Receiver},
        Arc,
    },
    time::Instant,
};

use celestina_app::{
    controls::{
        segment_key,
        testing::{measure, rect_of},
    },
    ControlSurface, Notice, SurfaceLook,
};
use celestina_paint::Theme;
use celestina_settings::{
    material::{range, Material},
    SettingsError,
};
use celestina_ui::{Key, Tree, UiEvent};

use super::{
    blur_key, danger_key, keep_concentric, knee_key, link_key, nearest_blur_step,
    percent_of_default, reset_all_key, reset_key, scaled, set_rim, swatch_key, swatches,
    target_key, weight_key,
    worker::{serve, Backing, Command, Engine, Memory},
    Failure, Group, Knob, Link, Msg, Page, Target, BLUR_STEPS,
};
use crate::{copy, section::SectionMessage, section::SectionView, worker::Workers};

/// Every write the engine asked of a backing, and whether it refuses them.
struct Counting {
    inner: Memory,
    writes: Arc<AtomicUsize>,
    refuse: Option<Failure>,
}

impl Backing for Counting {
    fn read(&mut self) -> Material {
        self.inner.read()
    }

    fn write(&mut self, material: &Material) -> Result<(), Failure> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        match self.refuse {
            Some(failure) => Err(failure),
            None => self.inner.write(material),
        }
    }
}

/// Counts the compositor syncs the engine asks of a backing.
struct Syncing(Arc<AtomicUsize>);

impl Backing for Syncing {
    fn read(&mut self) -> Material {
        Material::default()
    }

    fn write(&mut self, _: &Material) -> Result<(), Failure> {
        Ok(())
    }

    fn sync_compositor(&mut self, _: &Material) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn the_compositor_file_is_synced_once_on_the_first_read() {
    let syncs = Arc::new(AtomicUsize::new(0));
    let mut engine = Engine::new(Box::new(Syncing(Arc::clone(&syncs))), 1);
    engine.run(vec![Command::Refresh]);
    engine.run(vec![Command::Refresh]);
    assert_eq!(syncs.load(Ordering::SeqCst), 1);
}

struct Bench {
    page: Page,
    engine: Engine,
    commands: Receiver<Command>,
    notices: Vec<Notice>,
    writes: Arc<AtomicUsize>,
}

impl Bench {
    fn with(refuse: Option<Failure>) -> Bench {
        let writes = Arc::new(AtomicUsize::new(0));
        let backing = Counting {
            inner: Memory::default(),
            writes: Arc::clone(&writes),
            refuse,
        };
        let (sender, commands) = channel();
        let mut bench = Bench {
            page: Page::linked_to(Link::new(sender), 1, Workers::new()),
            engine: Engine::new(Box::new(backing), 1),
            commands,
            notices: Vec::new(),
            writes,
        };
        bench.page.send(Command::Refresh);
        bench.pump();
        bench
    }

    fn new() -> Bench {
        Bench::with(None)
    }

    fn pump(&mut self) {
        let batch: Vec<Command> = self.commands.try_iter().collect();
        if batch.is_empty() {
            return;
        }
        for msg in self.engine.run(batch) {
            if let Some(notice) = self.page.message(SectionMessage::Material(msg)) {
                self.notices.push(notice);
            }
        }
    }

    fn click(&mut self, key: Key) {
        self.page.handle(&UiEvent::Click(key));
        self.pump();
    }

    /// Moves a slider to `level` and lets the worker answer.
    fn slide(&mut self, knob: Knob, level: u8) {
        self.page.handle(&UiEvent::SliderChanged(knob.key(), level));
        self.pump();
    }

    fn shown(&self) -> Material {
        self.page.state().material().unwrap_or_default()
    }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.0006
}

#[test]
fn every_slider_spans_the_one_owners_range() {
    let m = Material::default();
    for knob in Knob::ALL {
        let scale = knob.scale();
        assert!(knob.levels() > 0, "{knob:?}");
        assert!(close(knob.value_at(0), scale.min), "{knob:?}");
        // The top of a slider never passes the range's maximum.
        assert!(
            knob.value_at(knob.levels()) <= scale.max + 0.0006,
            "{knob:?}"
        );
        // The defaults sit on a level and read back.
        let level = knob.level_of(knob.get(&m, Target::Windows));
        assert!(
            (knob.value_at(level) - knob.get(&m, Target::Windows)).abs() <= scale.step,
            "{knob:?}"
        );
    }
    assert!(close(
        Knob::PlateBrightness.value_at(Knob::PlateBrightness.levels()),
        range::PLATE_BRIGHTNESS.max
    ));
    assert!(close(
        Knob::KneeCeiling.value_at(Knob::KneeCeiling.levels()),
        range::KNEE_CEILING.max
    ));
    const {
        assert!(range::KNEE_CEILING.max <= 0.42 + 0.0001);
        assert!(range::PLATE_BRIGHTNESS.max <= 0.57 + 0.0001);
    }
}

#[test]
fn a_value_past_its_range_is_clamped() {
    let mut m = Material::default();
    Knob::KneeCeiling.set(&mut m, 0.9, Target::Windows);
    assert!(close(m.contrast.knee_ceiling, range::KNEE_CEILING.max));
    Knob::PlateBrightness.set(&mut m, 0.9, Target::Windows);
    assert!(close(m.plates.brightness, range::PLATE_BRIGHTNESS.max));
    Knob::WindowRadius.set(&mut m, 1000.0, Target::Windows);
    assert!(close(m.shapes.window_radius, range::RADIUS.max));
    Knob::Selected.set(&mut m, -5.0, Target::Windows);
    assert!(close(m.colors.selected_strength, 0.0));
    // The page's own state clamps what a slider can send too.
    let mut bench = Bench::new();
    bench.slide(Knob::KneeCeiling, u8::MAX);
    assert!(close(
        bench.shown().contrast.knee_ceiling,
        range::KNEE_CEILING.max
    ));
}

#[test]
fn the_note_names_the_ceiling_the_range_allows() {
    let note = copy::group_note(Group::Contrast).unwrap_or_default();
    let ceiling = format!("{:.2}", range::KNEE_CEILING.max).replace('.', ",");
    assert!(note.contains(&ceiling), "{note}");
}

#[test]
fn rim_strength_scales_the_four_alphas_from_the_defaults() {
    let defaults = Material::default().glass;
    let mut glass = defaults.clone();
    set_rim(&mut glass, 100.0);
    assert_eq!(glass, defaults);
    set_rim(&mut glass, 50.0);
    assert!(close(glass.rim_lit_alpha, defaults.rim_lit_alpha / 2.0));
    assert!(close(glass.rim_shade_alpha, defaults.rim_shade_alpha / 2.0));
    set_rim(&mut glass, 0.0);
    assert!(close(glass.rim_inset_alpha + glass.rim_glow_alpha, 0.0));
    // Widths stay.
    assert!(close(glass.rim_lit_width, defaults.rim_lit_width));
    let mut m = Material::default();
    Knob::Rim.set(&mut m, 150.0, Target::Windows);
    assert!(Knob::Rim.get(&m, Target::Windows) > 100.0);
    assert!(m.glass.rim_lit_alpha <= range::ALPHA.max);
}

#[test]
fn ink_strength_scales_both_alphas() {
    let mut m = Material::default();
    let soft = m.text.ink_soft_alpha;
    Knob::Ink.set(&mut m, 50.0, Target::Windows);
    assert!(close(m.text.ink_soft_alpha, soft / 2.0));
    assert!(close(Knob::Ink.get(&m, Target::Windows), 50.0));
    Knob::Ink.set(&mut m, 100.0, Target::Windows);
    assert_eq!(m.text, Material::default().text);
}

#[test]
fn plate_blur_is_a_percent_of_the_default_offset() {
    let mut m = Material::default();
    assert!(close(Knob::PlateBlur.get(&m, Target::Windows), 100.0));
    Knob::PlateBlur.set(&mut m, 0.0, Target::Windows);
    assert!(close(m.plates.offset, 0.0));
    assert_eq!(percent_of_default(&[0.0], &[3.0]), 100.0);
    assert_eq!(scaled(&[2.0, 4.0], 50.0), vec![1.0, 2.0]);
}

#[test]
fn the_defaults_are_concentric() {
    let m = Material::default();
    assert!(close(
        m.plates.radius,
        m.shapes.window_radius - m.shapes.inset
    ));
    assert!(close(
        m.shapes.row_radius,
        m.plates.radius - m.shapes.plate_padding
    ));
    let mut same = m.clone();
    keep_concentric(&mut same, Knob::WindowRadius);
    assert_eq!(same, m);
}

#[test]
fn the_window_radius_moves_the_plate_and_the_row_while_linked() {
    let mut bench = Bench::new();
    assert!(bench.page.is_linked());
    bench.slide(Knob::WindowRadius, 40);
    let m = bench.shown();
    assert!(close(m.shapes.window_radius, 40.0));
    assert!(close(m.plates.radius, 40.0 - m.shapes.inset));
    assert!(close(
        m.shapes.row_radius,
        m.plates.radius - m.shapes.plate_padding
    ));
    // The plate radius moves the row's.
    bench.slide(Knob::PlateRadius, 16);
    let m = bench.shown();
    assert!(close(m.shapes.row_radius, 16.0 - m.shapes.plate_padding));
    // The row's own slider moves nothing else.
    let plate = m.plates.radius;
    bench.slide(Knob::RowRadius, 3);
    assert!(close(bench.shown().plates.radius, plate));
    assert!(close(bench.shown().shapes.row_radius, 3.0));
}

#[test]
fn unlinked_radii_move_alone() {
    let mut bench = Bench::new();
    bench.click(link_key());
    assert!(!bench.page.is_linked());
    let before = bench.shown();
    bench.slide(Knob::WindowRadius, 20);
    let after = bench.shown();
    assert!(close(after.shapes.window_radius, 20.0));
    assert_eq!(after.plates.radius, before.plates.radius);
    assert_eq!(after.shapes.row_radius, before.shapes.row_radius);
    bench.click(link_key());
    assert!(bench.page.is_linked());
}

#[test]
fn a_radius_never_goes_below_zero() {
    let mut m = Material::default();
    m.shapes.window_radius = 4.0;
    m.shapes.inset = 20.0;
    keep_concentric(&mut m, Knob::Inset);
    assert!(close(m.plates.radius, range::RADIUS.min));
    assert!(close(m.shapes.row_radius, range::RADIUS.min));
}

/// One value of each group moved off its default.
fn disturbed(bench: &mut Bench) {
    bench.slide(Knob::Saturation, 3);
    bench.slide(Knob::Reach, 10);
    bench.click(knee_key());
    bench.slide(Knob::PlateSaturation, 3);
    bench.click(segment_key(&weight_key(), 2));
    bench.click(link_key());
    bench.slide(Knob::Inset, 20);
    bench.click(swatch_key(3));
}

#[test]
fn each_cards_reset_restores_only_its_group() {
    for group in Group::ALL {
        let mut bench = Bench::new();
        disturbed(&mut bench);
        let before = bench.shown();
        let defaults = Material::default();
        bench.click(reset_key(group));
        let after = bench.shown();
        let pick = |m: &Material| match group {
            Group::Glass => format!("{:?}", m.glass),
            Group::Refraction => format!("{:?}", m.refraction),
            Group::Contrast => format!("{:?}", m.contrast),
            Group::Plates => format!("{:?}", m.plates),
            Group::Text => format!("{:?}", m.text),
            Group::Shapes => format!("{:?}", m.shapes),
            Group::Colors => format!("{:?}", m.colors),
        };
        assert_eq!(pick(&after), pick(&defaults), "{group:?}");
        // Everything else is as it was.
        let mut expected = before.clone();
        group.reset(&mut expected, Target::Windows);
        assert_eq!(after, expected, "{group:?}");
    }
}

#[test]
fn reset_all_restores_the_defaults() {
    let mut bench = Bench::new();
    disturbed(&mut bench);
    assert_ne!(bench.shown(), Material::default());
    bench.click(reset_all_key());
    assert_eq!(bench.shown(), Material::default());
}

#[test]
fn the_six_swatches_set_the_accent() {
    let colors = swatches();
    assert_eq!(
        colors,
        [
            [0x3e, 0x91, 0xff],
            [0x8b, 0x7b, 0xff],
            [0x2f, 0xbf, 0x8f],
            [0xff, 0x9f, 0x43],
            [0xff, 0x6f, 0xae],
            [0xf7, 0xf8, 0xfc],
        ]
    );
    let mut bench = Bench::new();
    for (index, rgb) in colors.into_iter().enumerate().rev() {
        bench.click(swatch_key(index));
        assert_eq!(bench.shown().colors.accent, rgb);
    }
}

#[test]
fn the_switches_and_the_weight_write_through() {
    let mut bench = Bench::new();
    assert!(bench.shown().contrast.knee_enabled);
    bench.click(knee_key());
    assert!(!bench.shown().contrast.knee_enabled);
    assert!(bench.shown().colors.danger_glyph_only);
    bench.click(danger_key());
    assert!(!bench.shown().colors.danger_glyph_only);
    for (index, weight) in range::WEIGHTS.into_iter().enumerate() {
        bench.click(segment_key(&weight_key(), index));
        assert_eq!(bench.shown().text.weight, weight);
    }
}

#[test]
fn a_burst_of_slider_events_is_one_write() {
    let mut bench = Bench::new();
    for level in 1..=20 {
        bench
            .page
            .handle(&UiEvent::SliderChanged(Knob::Reach.key(), level));
    }
    // The page already shows the last one, before the worker answers.
    assert!(close(
        bench.shown().refraction.reach,
        Knob::Reach.value_at(20)
    ));
    bench.pump();
    assert_eq!(bench.writes.load(Ordering::SeqCst), 1);
    assert!(close(
        bench.shown().refraction.reach,
        Knob::Reach.value_at(20)
    ));
}

#[test]
fn a_refused_write_is_said_once_and_the_page_shows_what_holds() {
    let mut bench = Bench::with(Some(Failure::Compositor));
    bench.slide(Knob::Reach, 5);
    assert_eq!(bench.notices.len(), 1);
    assert_eq!(
        bench.notices[0].text,
        copy::material_failure(&Failure::Compositor)
    );
    assert_eq!(bench.shown(), Material::default());
    bench.slide(Knob::Reach, 6);
    assert_eq!(bench.notices.len(), 1);
}

#[test]
fn the_failures_map_from_the_settings_errors() {
    let missing = SettingsError::NoConfigHome;
    assert_eq!(super::worker::save_failure(&missing), Failure::Write);
    let text = SettingsError::NotText {
        path: std::path::PathBuf::from("x"),
    };
    assert_eq!(super::worker::save_failure(&text), Failure::Unreadable);
}

#[test]
fn a_page_without_a_worker_shows_the_error() {
    let (sender, commands) = channel();
    drop(commands);
    let mut page = Page::linked_to(Link::new(sender), 1, Workers::new());
    page.send(Command::Refresh);
    assert_eq!(page.state().error(), Some(&Failure::Worker));
    assert_eq!(
        page.status().as_deref(),
        Some(copy::MATERIAL_UNAVAILABLE_STATUS)
    );
}

#[test]
fn the_engine_serves_until_stop() {
    let (tx, rx) = channel();
    tx.send(Command::Refresh).ok();
    tx.send(Command::Stop).ok();
    let mut engine = Engine::new(Box::new(Memory::default()), 7);
    let posted = std::cell::RefCell::new(Vec::new());
    serve(&mut engine, &rx, |msg: Msg| posted.borrow_mut().push(msg));
    assert!(posted.borrow().is_empty());
}

fn laid_out(page: &Page) -> Tree {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let mut tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (720.0, 2400.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), |cx| page.view(cx));
    tree.apply(view, Instant::now());
    tree.layout_measured((720.0, 2400.0), measure);
    tree
}

#[test]
fn the_page_lays_out_every_card_and_control() {
    let bench = Bench::new();
    let tree = laid_out(&bench.page);
    for knob in Knob::ALL {
        assert!(rect_of(&tree, knob.key()).w > 0.0, "{knob:?}");
    }
    for group in Group::ALL {
        assert!(rect_of(&tree, reset_key(group)).w > 0.0, "{group:?}");
    }
    for key in [
        knee_key(),
        danger_key(),
        link_key(),
        reset_all_key(),
        weight_key(),
        blur_key(),
    ] {
        assert!(rect_of(&tree, key).w > 0.0);
    }
    for index in 0..swatches().len() {
        assert!(rect_of(&tree, swatch_key(index)).w > 0.0);
    }
}

#[test]
fn the_page_has_no_unlabelled_icon_control() {
    let bench = Bench::new();
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (720.0, 2400.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), |cx| bench.page.view(cx));
    let labels = celestina_app::controls::icon_labels(&view);
    assert!(labels.unlabelled.is_empty(), "{:?}", labels.unlabelled);
    // Seven resets and the radii link.
    assert_eq!(labels.labelled, 8);
}

#[test]
fn shown_texts_are_the_previews_titles() {
    let bench = Bench::new();
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (720.0, 2400.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), |cx| bench.page.view(cx));
    let mut texts = Vec::new();
    celestina_app::controls::testing::texts(&view, &mut texts);
    for group in Group::ALL {
        assert!(
            texts.iter().any(|t| t == copy::group_title(group)),
            "{group:?}: {texts:?}"
        );
    }
    assert!(texts.iter().any(|t| t == copy::RESET_ALL));
}

fn pick_target(bench: &mut Bench, target: Target) {
    let at = Target::ALL.iter().position(|t| *t == target).unwrap_or(0);
    bench.click(segment_key(&target_key(), at));
}

#[test]
fn the_target_starts_on_windows_and_shows_the_other_values() {
    let mut bench = Bench::new();
    assert_eq!(bench.page.target(), Target::Windows);
    bench.slide(Knob::Saturation, 3);
    bench.slide(Knob::Reach, 10);
    let windows = bench.shown();
    let level = Knob::Saturation.level_of(Knob::Saturation.get(&windows, Target::Windows));
    pick_target(&mut bench, Target::Shell);
    assert_eq!(bench.page.target(), Target::Shell);
    // Choosing the target writes nothing.
    assert_eq!(bench.shown(), windows);
    bench.slide(Knob::Saturation, level + 4);
    bench.slide(Knob::Reach, 3);
    let shown = bench.shown();
    assert_eq!(shown.glass, windows.glass);
    assert_eq!(shown.refraction, windows.refraction);
    assert!(close(
        shown.shell.saturation,
        Knob::Saturation.value_at(level + 4)
    ));
    assert!(close(shown.shell.refraction.reach, Knob::Reach.value_at(3)));
    // The page reads the chosen target's values.
    assert!(close(
        Knob::Reach.get(&shown, bench.page.target()),
        Knob::Reach.value_at(3)
    ));
    pick_target(&mut bench, Target::Windows);
    assert!(close(
        Knob::Reach.get(&bench.shown(), bench.page.target()),
        Knob::Reach.value_at(10)
    ));
    // The knee switch follows the target too.
    pick_target(&mut bench, Target::Shell);
    bench.click(knee_key());
    assert!(!bench.shown().shell.contrast.knee_enabled);
    assert!(bench.shown().contrast.knee_enabled);
}

#[test]
fn a_blur_step_writes_its_pair() {
    let mut bench = Bench::new();
    for (step, (passes, offset)) in BLUR_STEPS.into_iter().enumerate() {
        bench.click(segment_key(&blur_key(), step));
        let glass = bench.shown().glass;
        assert!(close(glass.passes, passes), "{step}");
        assert!(close(glass.offset, offset), "{step}");
    }
    pick_target(&mut bench, Target::Shell);
    bench.click(segment_key(&blur_key(), 7));
    let shown = bench.shown();
    assert!(close(shown.shell.passes, 6.0) && close(shown.shell.offset, 2.4));
    assert!(close(shown.glass.passes, BLUR_STEPS[7].0));
    assert!(close(Material::default().glass.passes, BLUR_STEPS[0].0));
}

#[test]
fn the_blur_table_stays_in_range() {
    for (passes, offset) in BLUR_STEPS {
        assert!((range::PASSES.min..=range::PASSES.max).contains(&passes));
        assert!((range::OFFSET.min..=range::OFFSET.max).contains(&offset));
    }
}

#[test]
fn an_odd_pair_shows_the_nearest_step() {
    for (step, (passes, offset)) in BLUR_STEPS.into_iter().enumerate() {
        assert_eq!(nearest_blur_step(passes, offset), step);
    }
    // 2 × 2^3 = 16 sits nearest step 3 (3.2 × 4 = 12.8).
    assert_eq!(nearest_blur_step(3.0, 2.0), 2);
    assert_eq!(nearest_blur_step(1.0, 0.0), 0);
    assert_eq!(nearest_blur_step(6.0, 8.0), 7);
}

#[test]
fn a_cards_reset_touches_one_target() {
    for group in [Group::Glass, Group::Refraction, Group::Contrast] {
        let mut bench = Bench::new();
        // Disturb both targets.
        for target in Target::ALL {
            pick_target(&mut bench, target);
            bench.slide(Knob::Saturation, 3);
            bench.slide(Knob::Reach, 10);
            bench.slide(Knob::KneeCeiling, 5);
            bench.click(segment_key(&blur_key(), 4));
        }
        let before = bench.shown();
        // The page is on the shell: reset it.
        bench.click(reset_key(group));
        let after = bench.shown();
        assert_eq!(after.glass.passes, before.glass.passes, "{group:?}");
        assert_eq!(after.refraction, before.refraction, "{group:?}");
        assert_eq!(after.contrast, before.contrast, "{group:?}");
        let d = Material::default().shell;
        match group {
            Group::Glass => {
                assert!(close(after.shell.saturation, d.saturation));
                assert!(close(after.shell.offset, d.offset));
                assert_eq!(after.shell.refraction, before.shell.refraction);
            }
            Group::Refraction => {
                assert_eq!(after.shell.refraction, d.refraction);
                assert!(close(after.shell.saturation, before.shell.saturation));
            }
            _ => {
                assert_eq!(after.shell.contrast, d.contrast);
                assert_eq!(after.shell.refraction, before.shell.refraction);
            }
        }
    }
}

#[test]
fn reset_all_touches_both_targets() {
    let mut bench = Bench::new();
    for target in Target::ALL {
        pick_target(&mut bench, target);
        bench.slide(Knob::Saturation, 3);
        bench.click(segment_key(&blur_key(), 6));
    }
    assert_ne!(bench.shown().shell, Material::default().shell);
    assert_ne!(bench.shown().glass, Material::default().glass);
    bench.click(reset_all_key());
    assert_eq!(bench.shown(), Material::default());
}
