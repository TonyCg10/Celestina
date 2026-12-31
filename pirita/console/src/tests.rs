//! Console tests: navigation bounds, the primary action by state, Guide without a game, and the
//! background cross-fade under reduced motion. No compositor, no disk.

use std::{collections::BTreeMap, path::PathBuf, time::Instant};

use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::IconKey;
use celestina_paint::Theme;
use celestina_ui::{Tree, UiEvent, View, ViewKind};
use pirita_core::{Bottle, BottleFile, Home, ListSection, Program, ProgramId};

use super::{
    follow_paused,
    nav::{Clock, Console, Tab, TopItem, Zone, KEY_DOWN, KEY_LEFT, KEY_RETURN, KEY_RIGHT, KEY_UP},
    opens_console,
    panel::{Level, Panel, Row},
    primary_action, secondary_action, shelf,
    view::{background_key, metrics, row_window, show_hidden_key, tab_key, view as console_view},
    ConsoleAction, Follow,
};
use crate::{copy, covers::Covers};
use pirita_core::activity::{Activity, Live, PlayTotals};
use pirita_io::library::{Entry, Library};
use pirita_io::pad::{Dir, InputDevice, LastInput, PadEvent, PadKind};

fn id(text: &str) -> ProgramId {
    ProgramId(text.to_owned())
}

fn program(name: &str, home: Home) -> Program {
    Program {
        id: id(name),
        name: name.to_owned(),
        exe: PathBuf::from(format!("/games/{name}.exe")),
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home,
        settings: Default::default(),
        broken: false,
        native: false,
        hidden_in: Default::default(),
    }
}

fn library(names: &[&str]) -> Library {
    let mut file = BottleFile::new(Bottle::new("Juegos"));
    let home = Home::Bottle(file.bottle.slug.clone());
    file.programs = names.iter().map(|n| program(n, home.clone())).collect();
    Library {
        entries: vec![Entry {
            dir: PathBuf::from("/bottles/juegos"),
            file,
        }],
    }
}

fn activity(live: &[(&str, Live)], totals: &[(&str, PlayTotals)]) -> Activity {
    Activity::new(
        totals
            .iter()
            .map(|(n, t)| (id(n), *t))
            .collect::<BTreeMap<_, _>>(),
        live.iter()
            .map(|(n, l)| (id(n), *l))
            .collect::<BTreeMap<_, _>>(),
    )
}

fn build(reduced: bool, console: &Console, library: &Library, activity: &Activity) -> View {
    build_at((2560.0, 1440.0), reduced, console, library, activity)
}

fn build_input(input: &LastInput) -> View {
    build_with(
        (2560.0, 1440.0),
        true,
        &Console::new(Clock::default()),
        &library(&["a"]),
        &Activity::default(),
        input,
    )
}

fn build_at(
    size: (f32, f32),
    reduced: bool,
    console: &Console,
    library: &Library,
    activity: &Activity,
) -> View {
    build_with(
        size,
        reduced,
        console,
        library,
        activity,
        &LastInput::default(),
    )
}

fn build_with(
    size: (f32, f32),
    reduced: bool,
    console: &Console,
    library: &Library,
    activity: &Activity,
    input: &LastInput,
) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(reduced, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: reduced,
    };
    let build = |cx: &ViewCx<'_>| {
        console_view(
            cx,
            console,
            library,
            activity,
            &Covers::default(),
            input,
            1_000_000,
        )
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), build)
}

fn has_key(view: &View, key: celestina_ui::Key) -> bool {
    view.key == key || view.children.iter().any(|c| has_key(c, key))
}

fn press(console: &mut Console, key: u32, library: &Library) -> Option<ConsoleAction> {
    console.on_key(key, library, &Activity::default())
}

fn ids_of(library: &Library) -> Vec<ProgramId> {
    shelf(library, &Activity::default(), Tab::Games)
        .iter()
        .map(|p| p.program.id.clone())
        .collect()
}

const RIGHT: u32 = 0xff53;
const LEFT: u32 = 0xff51;

#[test]
fn nav_right_stops_at_end() {
    let library = library(&["a", "b", "c"]);
    let mut console = Console::new(Clock::default());
    for _ in 0..10 {
        assert_eq!(press(&mut console, RIGHT, &library), None);
    }
    let ids = ids_of(&library);
    assert_eq!(console.focused(&ids), 2);
    assert_eq!(press(&mut console, LEFT, &library), None);
    assert_eq!(console.focused(&ids), 1);
    for _ in 0..10 {
        press(&mut console, LEFT, &library);
    }
    assert_eq!(console.focused(&ids), 0);
    assert_eq!(row_window(0, 100), 0..24);
    assert_eq!(row_window(50, 100), 46..70);
}

#[test]
fn primary_action_by_state() {
    let (a, b, c) = (id("a"), id("b"), id("c"));
    let act = activity(&[("a", Live::Paused), ("b", Live::Running)], &[]);
    assert_eq!(primary_action(&act, &a), ConsoleAction::Resume(a.clone()));
    assert_eq!(primary_action(&act, &b), ConsoleAction::GoToGame(b.clone()));
    assert_eq!(primary_action(&act, &c), ConsoleAction::Play(c.clone()));
    assert_eq!(secondary_action(&act, &a), ConsoleAction::CloseGame(a));
    assert_eq!(secondary_action(&act, &c), ConsoleAction::Options(c));
    let library = library(&["a"]);
    let mut console = Console::new(Clock::default());
    assert_eq!(
        console.on_key(0xff0d, &library, &act),
        Some(ConsoleAction::Resume(id("a")))
    );
    assert_eq!(
        console.on_pad(PadEvent::Accept, &library, &Activity::default()),
        Some(ConsoleAction::Play(id("a")))
    );
}

#[test]
fn guide_in_console_without_game_does_nothing() {
    let library = library(&["a", "b"]);
    let mut console = Console::new(Clock::default());
    let before = console.clone();
    assert_eq!(
        console.on_pad(PadEvent::Guide, &library, &Activity::default()),
        None
    );
    assert_eq!(console, before);
}

#[test]
fn reduced_motion_no_crossfade() {
    let library = library(&["a", "b", "c"]);
    let act = Activity::default();
    let mut console = Console::new(Clock::default());
    console.on_pad(PadEvent::Nav(Dir::Right), &library, &act);
    assert_eq!(console.previous(&ids_of(&library)), Some(0));
    let reduced = build(true, &console, &library, &act);
    assert!(has_key(&reduced, background_key(1)));
    assert!(
        !has_key(&reduced, background_key(0)),
        "no layer fades out under reduced motion"
    );
    let moving = build(false, &console, &library, &act);
    assert!(has_key(&moving, background_key(1)));
}

#[test]
fn top_bar_and_back() {
    let library = library(&["a"]);
    let mut console = Console::new(Clock::default());
    press(&mut console, 0xff52, &library);
    assert!(matches!(console.zone(), Zone::Top(_)));
    press(&mut console, RIGHT, &library);
    assert_eq!(console.tab(), Tab::Recent);
    press(&mut console, RIGHT, &library);
    press(&mut console, RIGHT, &library);
    assert_eq!(
        press(&mut console, 0xff0d, &library),
        Some(ConsoleAction::Manage)
    );
    assert_eq!(
        press(&mut console, 0xff1b, &library),
        Some(ConsoleAction::Manage)
    );
}

#[test]
fn shelves_order_and_group() {
    let library = library(&["beta", "Alfa", "gamma"]);
    let act = activity(
        &[],
        &[
            (
                "beta",
                PlayTotals {
                    total_secs: 10,
                    today_secs: 0,
                    last_unix: Some(5),
                },
            ),
            (
                "gamma",
                PlayTotals {
                    total_secs: 10,
                    today_secs: 0,
                    last_unix: Some(9),
                },
            ),
        ],
    );
    let names = |tab| {
        shelf(&library, &act, tab)
            .iter()
            .map(|p| p.program.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(Tab::Games), ["Alfa", "beta", "gamma"]);
    assert_eq!(names(Tab::Recent), ["gamma", "beta"]);
    assert_eq!(names(Tab::Bottles), ["Alfa", "beta", "gamma"]);
}

#[test]
fn view_says_the_state_words() {
    let library = library(&["a"]);
    let act = activity(&[("a", Live::Paused)], &[]);
    let view = build(
        true,
        &Console::new(Clock {
            hour: 18,
            minute: 42,
        }),
        &library,
        &act,
    );
    let mut out = Vec::new();
    celestina_app::controls::testing::texts(&view, &mut out);
    for words in [
        copy::CONSOLE_GO_TO_GAME,
        copy::CENTRE_CLOSE_GAME,
        copy::CONSOLE_MANAGE,
        "18:42",
    ] {
        assert!(out.iter().any(|t| t == words), "{words}");
    }
    // A screen reader hears the focused tile's place on the shelf.
    assert_eq!(
        celestina_app::controls::testing::label_in(&view, super::root_key()).as_deref(),
        Some(copy::tile_position("a", 1, 1).as_str())
    );
}

#[test]
fn reordering_the_shelf_keeps_the_focused_program() {
    let mut file = BottleFile::new(Bottle::new("Juegos"));
    let home = Home::Bottle(file.bottle.slug.clone());
    file.programs = ["a", "b", "c"]
        .iter()
        .map(|n| program(n, home.clone()))
        .collect();
    let library = Library {
        entries: vec![Entry {
            dir: PathBuf::from("/bottles/juegos"),
            file,
        }],
    };
    let totals = |secs: u64| PlayTotals {
        total_secs: 1,
        today_secs: 0,
        last_unix: Some(secs),
    };
    let before = activity(
        &[],
        &[("a", totals(30)), ("b", totals(20)), ("c", totals(10))],
    );
    let mut console = Console::new(Clock::default());
    let recent = |act: &Activity| -> Vec<ProgramId> {
        shelf(&library, act, Tab::Recent)
            .iter()
            .map(|p| p.program.id.clone())
            .collect()
    };
    // Up to the tabs, Right to Recientes, Down to the shelf, Right to its second tile.
    for key in [0xff52, 0xff53, 0xff54, 0xff53] {
        console.on_key(key, &library, &before);
    }
    assert_eq!(console.tab(), Tab::Recent);
    let ids = recent(&before);
    let focused = ids[console.focused(&ids)].clone();
    let after = activity(
        &[],
        &[("a", totals(5)), ("b", totals(99)), ("c", totals(10))],
    );
    let reordered = recent(&after);
    assert_ne!(ids, reordered);
    assert_eq!(reordered[console.focused(&reordered)], focused);
}

const SIZES: [(f32, f32); 3] = [(1280.0, 800.0), (1899.0, 1068.0), (2560.0, 1440.0)];

fn laid_out_at(size: (f32, f32)) -> (Tree, View) {
    let library = library(&["a", "b", "c"]);
    let view = build_at(
        size,
        true,
        &Console::new(Clock::default()),
        &library,
        &Activity::default(),
    );
    let mut tree = Tree::new(true, &Theme::dark());
    tree.apply(view.clone(), Instant::now());
    tree.layout_measured(size, celestina_app::controls::testing::measure);
    (tree, view)
}

#[test]
fn metrics_at_2560_are_today() {
    let m = metrics((2560.0, 1440.0));
    assert_eq!((m.k, m.margin, m.top, m.cards), (1.0, 96.0, 48.0, true));
    assert_eq!(m.art, Some((480.0, 720.0)));
}

#[test]
fn metrics_floor_at_0_72() {
    let m = metrics((1280.0, 800.0));
    assert_eq!((m.k, m.margin), (0.72, 48.0));
    assert!(m.top >= 24.0 && m.top <= 48.0);
}

#[test]
fn console_pieces_never_overlap() {
    use celestina_app::controls::testing::rect_of;
    use celestina_ui::Key;
    let named = Key::named;
    for size in SIZES {
        let (tree, view) = laid_out_at(size);
        let mut pieces = vec![
            ("top", named("console-top")),
            ("row", named("console-row")),
            ("body", named("console-body")),
            ("hints", named("console-hints")),
        ];
        let m = metrics(size);
        if m.cards {
            pieces.push(("cards", named("console-cards")));
        }
        if m.art.is_some() {
            pieces.push(("art", named("console-art")));
        }
        let rects: Vec<_> = pieces
            .iter()
            .map(|(n, k)| (*n, rect_of(&tree, *k)))
            .collect();
        for (n, r) in &rects {
            assert!(
                r.x >= -0.5
                    && r.y >= -0.5
                    && r.x + r.w <= size.0 + 0.5
                    && r.y + r.h <= size.1 + 0.5,
                "{n} inside {size:?}: {r:?}"
            );
        }
        for (i, (na, a)) in rects.iter().enumerate() {
            for (nb, b) in &rects[i + 1..] {
                let apart = a.x + a.w <= b.x + 0.5
                    || b.x + b.w <= a.x + 0.5
                    || a.y + a.h <= b.y + 0.5
                    || b.y + b.h <= a.y + 0.5;
                assert!(apart, "{na} {a:?} overlaps {nb} {b:?} at {size:?}");
            }
        }
        assert_eq!(has_key(&view, named("console-cards")), m.cards, "{size:?}");
        assert_eq!(
            has_key(&view, named("console-art")),
            m.art.is_some(),
            "{size:?}"
        );
        // Inside the body the title, the meta line and the actions stack.
        let body = rect_of(&tree, named("console-body"));
        let inner: Vec<_> = ["console-title", "console-meta", "console-actions"]
            .iter()
            .map(|k| rect_of(&tree, named(k)))
            .collect();
        for (i, a) in inner.iter().enumerate() {
            assert!(
                a.y >= body.y - 0.5 && a.y + a.h <= body.y + body.h + 0.5,
                "{a:?} in {body:?}"
            );
            for b in &inner[i + 1..] {
                assert!(a.y + a.h <= b.y + 0.5, "{a:?} above {b:?} at {size:?}");
            }
        }
    }
}

#[test]
fn cards_drop_and_meta_takes_played_time() {
    let library = library(&["a"]);
    let act = Activity::default();
    let console = Console::new(Clock::default());
    let small = build_at((1280.0, 800.0), true, &console, &library, &act);
    assert!(!has_key(&small, celestina_ui::Key::named("console-cards")));
    let mut out = Vec::new();
    celestina_app::controls::testing::texts(&small, &mut out);
    assert!(
        out.iter().any(|t| t.contains(copy::NEVER_PLAYED)),
        "{out:?}"
    );
    let big = build_at((2560.0, 1440.0), true, &console, &library, &act);
    assert!(has_key(&big, celestina_ui::Key::named("console-cards")));
}

fn rust_files(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The literal icon names after `view::icon(` and `button_with_icon(`, past the key argument.
fn icon_names(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for call in ["view::icon(", "button_with_icon("] {
        for (at, _) in text.match_indices(call) {
            let rest = &text[at + call.len()..];
            let args = &rest[..rest.len().min(240)];
            // Drop the `Key::name(..)` argument so its literal is not read as an icon.
            let args = match args.find("Key::") {
                Some(k) => match args[k..].find(')') {
                    Some(close) => &args[k + close + 1..],
                    None => continue,
                },
                None => args,
            };
            let mut parts = args.split('"');
            parts.next();
            if let (Some(name), Some(_)) = (parts.next(), parts.next()) {
                let lead = args.split('"').next().unwrap_or("");
                if lead.chars().all(|c| c == ',' || c.is_whitespace()) {
                    names.push(name.to_owned());
                }
            }
        }
    }
    names
}

#[test]
fn every_icon_pirita_asks_for_exists() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let pirita = root.join("..");
    let icons = pirita.join("../celestina-style/icons");
    let mut files = Vec::new();
    for package in ["src", "run/src", "console/src"] {
        rust_files(&pirita.join(package), &mut files);
    }
    let mut seen = 0;
    let mut missing = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for name in icon_names(&text) {
            seen += 1;
            if !icons.join(format!("{name}.svg")).is_file() {
                missing.push(format!("{}: {name}", file.display()));
            }
        }
    }
    assert!(seen >= 10, "the scan found {seen} icon names");
    assert_eq!(missing, Vec::<String>::new());
}

fn node(view: &View, key: celestina_ui::Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|c| node(c, key))
}

/// The icon names and the texts under `view`, in drawing order.
fn parts(view: &View, icons: &mut Vec<String>, texts: &mut Vec<String>) {
    match &view.kind {
        ViewKind::Icon {
            key: IconKey::Semantic(name),
            ..
        } => icons.push((*name).to_owned()),
        ViewKind::Text { text, .. } => texts.push(text.clone()),
        _ => {}
    }
    for child in &view.children {
        parts(child, icons, texts);
    }
}

fn hint_row(input: &LastInput) -> (Vec<String>, Vec<String>) {
    let view = build_input(input);
    let bar = node(&view, celestina_ui::Key::named("console-hints")).unwrap_or(&view);
    let (mut icons, mut texts) = (Vec::new(), Vec::new());
    parts(bar, &mut icons, &mut texts);
    icons.retain(|name| !name.ends_with("-mark"));
    (icons, texts)
}

fn on(device: InputDevice) -> LastInput {
    let mut input = LastInput::default();
    input.note(device);
    input
}

#[test]
fn hints_show_sony_glyphs() {
    let (icons, texts) = hint_row(&on(InputDevice::Pad(PadKind::Sony)));
    assert_eq!(
        icons,
        ["pad-dpad-lr", "pad-cross", "pad-options", "pad-circle"]
    );
    assert_eq!(
        texts,
        [
            copy::CENTRE_HINT_MOVE,
            copy::PLAY,
            copy::CONSOLE_OPTIONS,
            copy::CONSOLE_EXIT
        ]
    );
}

#[test]
fn hints_show_generic_glyphs() {
    let view = build_input(&on(InputDevice::Pad(PadKind::Generic)));
    let bar = node(&view, celestina_ui::Key::named("console-hints")).unwrap_or(&view);
    let (mut icons, mut texts) = (Vec::new(), Vec::new());
    parts(bar, &mut icons, &mut texts);
    assert_eq!(
        icons,
        [
            "pad-dpad-lr",
            "pad-dpad-lr-mark",
            "pad-south",
            "pad-south-mark",
            "pad-menu",
            "pad-east",
            "pad-east-mark"
        ]
    );
    assert_eq!(texts.len(), 4);
}

#[test]
fn hints_show_keys() {
    let (icons, texts) = hint_row(&LastInput::default());
    assert!(icons.is_empty(), "no glyph for the keyboard: {icons:?}");
    assert_eq!(
        texts,
        [
            copy::CENTRE_KEY_LEFT,
            copy::CENTRE_KEY_RIGHT,
            copy::CENTRE_HINT_MOVE,
            copy::CENTRE_KEY_ENTER,
            copy::PLAY,
            copy::CONSOLE_KEY_MENU,
            copy::CONSOLE_OPTIONS,
            copy::CENTRE_KEY_ESCAPE,
            copy::CONSOLE_EXIT
        ]
    );
}

#[test]
fn hints_follow_the_last_pad() {
    use pirita_run::pad::glyph::fade_in;
    let mut input = LastInput::default();
    let mut changes = 0;
    for device in [
        InputDevice::Pad(PadKind::Sony),
        InputDevice::Pad(PadKind::Sony),
        InputDevice::Pad(PadKind::Generic),
        InputDevice::Keys,
    ] {
        if input.note(device) {
            changes += 1;
        }
        assert_eq!(input.changes(), changes);
        // Each change starts a fade from 0: the glide moves from `changes - 1` to `changes`.
        assert_eq!(fade_in(changes as f32 - 1.0, input.changes()), 0.0);
        assert_eq!(fade_in(changes as f32 - 0.5, input.changes()), 0.5);
        assert_eq!(fade_in(changes as f32, input.changes()), 1.0);
    }
    assert_eq!(changes, 3, "three changes, three fades");
    assert_eq!(hint_row(&input).0, Vec::<String>::new());
}

#[test]
fn pad_icons_exist() {
    let dirs = celestina_paint::default_icon_dirs();
    for glyph in pirita_run::pad::glyph::ALL {
        for name in [Some(glyph.plain), glyph.mark].into_iter().flatten() {
            assert!(
                dirs.iter().any(|d| d.join(format!("{name}.svg")).is_file()),
                "{name}.svg resolves"
            );
        }
    }
}

#[test]
fn the_console_leaves_when_its_paused_game_resumes() {
    let paused = activity(&[("b", Live::Paused)], &[]).with_paused_last(Some(id("b")));
    assert_eq!(follow_paused(None, false, &paused), Follow::Show(id("b")));
    assert_eq!(follow_paused(Some(&id("b")), false, &paused), Follow::Keep);
    let running = activity(&[("b", Live::Running)], &[]);
    assert_eq!(
        follow_paused(Some(&id("b")), false, &running),
        Follow::Leave
    );
    // Another game started from the console leaves it alone.
    let other =
        activity(&[("a", Live::Running), ("b", Live::Paused)], &[]).with_paused_last(Some(id("b")));
    assert_eq!(follow_paused(Some(&id("b")), false, &other), Follow::Keep);
    // An older game asked to resume is waited on until it runs.
    let two =
        activity(&[("a", Live::Paused), ("b", Live::Paused)], &[]).with_paused_last(Some(id("b")));
    assert_eq!(follow_paused(Some(&id("a")), true, &two), Follow::Keep);
    assert_eq!(
        follow_paused(Some(&id("a")), false, &two),
        Follow::Show(id("b"))
    );
    // A game closed while paused is not waited on.
    let closed = activity(&[], &[]);
    assert_eq!(
        follow_paused(Some(&id("b")), false, &closed),
        Follow::Forget
    );
}

#[test]
fn the_game_paused_last_comes_first_and_resumes_on_accept() {
    let lib = library(&["a", "b", "c"]);
    let act =
        activity(&[("a", Live::Paused), ("c", Live::Paused)], &[]).with_paused_last(Some(id("c")));
    let names: Vec<_> = shelf(&lib, &act, Tab::Games)
        .iter()
        .map(|p| p.program.name.clone())
        .collect();
    assert_eq!(names, ["c", "a", "b"]);
    let mut console = Console::new(Clock::default());
    console.on_pad(PadEvent::Nav(Dir::Right), &lib, &act);
    console.show_first();
    assert_eq!(
        console.on_pad(PadEvent::Accept, &lib, &act),
        Some(ConsoleAction::Resume(id("c")))
    );
    let mut pad = LastInput::default();
    pad.note(InputDevice::Pad(PadKind::Sony));
    let tree = build_with((2560.0, 1440.0), true, &console, &lib, &act, &pad);
    let mut words = Vec::new();
    celestina_app::controls::testing::texts(&tree, &mut words);
    assert!(words.contains(&copy::console_resume("c")), "{words:?}");
    assert!(words.contains(&copy::CONSOLE_GO_TO_GAME.to_owned()));
    assert!(words.contains(&copy::PAUSED.to_owned()));
}

#[test]
fn ps_on_the_focused_window_opens_console_mode_when_no_game_is_live() {
    let idle = activity(&[], &[]);
    assert!(opens_console(PadEvent::Guide, true, &idle));
    assert!(
        !opens_console(PadEvent::Guide, false, &idle),
        "another window has the focus"
    );
    assert!(!opens_console(PadEvent::Accept, true, &idle), "only PS");
    for live in [Live::Running, Live::Paused] {
        let playing = activity(&[("a", live)], &[]);
        assert!(
            !opens_console(PadEvent::Guide, true, &playing),
            "the watcher owns PS"
        );
    }
}

#[test]
fn over_a_game_the_console_draws_no_background_picture() {
    let lib = library(&["a", "b"]);
    let act = activity(&[("a", Live::Paused)], &[]).with_paused_last(Some(id("a")));
    let mut console = Console::over_game(Clock::default());
    let pad = LastInput::default();
    let tree = build_with((2560.0, 1440.0), false, &console, &lib, &act, &pad);
    assert!(node(&tree, crate::view::veil_key()).is_some());
    assert!(node(&tree, background_key(0)).is_none());
    assert!(node(&tree, crate::view::manage_key()).is_none());
    let mut words = Vec::new();
    celestina_app::controls::testing::texts(&tree, &mut words);
    assert!(words.contains(&copy::CENTRE_RESUME.to_owned()), "{words:?}");
    // Back leaves the layer for the game, not for the window.
    assert_eq!(
        console.on_pad(PadEvent::Back, &lib, &act),
        Some(ConsoleAction::KeepPlaying)
    );
}

fn runner(name: &str) -> pirita_core::RunnerId {
    pirita_core::RunnerId(name.to_owned())
}

#[test]
fn close_is_listed_only_for_a_live_game() {
    let lib = library(&["a"]);
    let panel = Panel::new(id("a"));
    let idle = activity(&[], &[]);
    assert!(!panel.rows(&lib, &idle, &[], false).contains(&Row::Close));
    let live = activity(&[("a", Live::Paused)], &[]);
    assert!(panel.rows(&lib, &live, &[], true).contains(&Row::Close));
}

#[test]
fn options_by_pad_go_back_one_level() {
    let lib = library(&["a"]);
    let idle = activity(&[], &[]);
    let mut console = Console::new(Clock::default());
    console.offer_runners(vec![runner("wine-a"), runner("wine-b")]);
    assert_eq!(
        console.on_pad(PadEvent::Menu, &lib, &idle),
        Some(ConsoleAction::Options(id("a")))
    );
    // Jugar, Entorno, Runner: two presses down.
    console.on_pad(PadEvent::Nav(Dir::Down), &lib, &idle);
    console.on_pad(PadEvent::Nav(Dir::Down), &lib, &idle);
    console.on_pad(PadEvent::Accept, &lib, &idle);
    let level = |console: &Console| console.panel().map(|p| (p.level.clone(), p.focus()));
    assert!(matches!(level(&console), Some((Level::Runners, _))));
    console.on_pad(PadEvent::Back, &lib, &idle);
    assert!(matches!(level(&console), Some((Level::Main, 2))));
    // At the main list Back closes the panel and nothing else.
    assert_eq!(console.on_pad(PadEvent::Back, &lib, &idle), None);
    assert!(console.panel().is_none());
}

#[test]
fn a_runner_picked_in_the_panel_is_asked_of_the_host() {
    let lib = library(&["a"]);
    let idle = activity(&[], &[]);
    let mut console = Console::new(Clock::default());
    console.offer_runners(vec![runner("wine-a")]);
    console.on_pad(PadEvent::Menu, &lib, &idle);
    console.on_pad(PadEvent::Nav(Dir::Down), &lib, &idle);
    console.on_pad(PadEvent::Nav(Dir::Down), &lib, &idle);
    console.on_pad(PadEvent::Accept, &lib, &idle);
    assert_eq!(
        console.on_pad(PadEvent::Accept, &lib, &idle),
        Some(ConsoleAction::ChooseRunner(id("a"), runner("wine-a")))
    );
}

#[test]
fn over_a_game_no_copy_is_offered() {
    let lib = library(&["a", "b"]);
    let idle = activity(&[], &[]);
    let mut panel = Panel::new(id("a"));
    panel.open(Level::Environment, 0);
    assert_eq!(panel.rows(&lib, &idle, &[], false), [Row::Here, Row::Loose]);
    assert_eq!(panel.rows(&lib, &idle, &[], true), [Row::Here]);
    // Nor while anything of the environment runs.
    let busy = activity(&[("b", Live::Running)], &[]);
    assert_eq!(panel.rows(&lib, &busy, &[], false), [Row::Here]);
}

fn texts(view: &View, found: &mut Vec<String>) {
    if let ViewKind::Text { text, .. } = &view.kind {
        found.push(text.clone());
    }
    view.children.iter().for_each(|child| texts(child, found));
}

#[test]
fn starting_offers_cancel() {
    let a = id("a");
    let act = activity(&[("a", Live::Starting)], &[]);
    assert_eq!(primary_action(&act, &a), ConsoleAction::Wait);
    assert_eq!(
        secondary_action(&act, &a),
        ConsoleAction::CloseGame(a.clone())
    );
    let library = library(&["a"]);
    for mut console in [
        Console::new(Clock::default()),
        Console::over_game(Clock::default()),
    ] {
        assert_eq!(
            console.on_pad(PadEvent::Back, &library, &act),
            Some(ConsoleAction::CloseGame(a.clone()))
        );
        let shown = build(true, &console, &library, &act);
        assert!(!has_key(&shown, super::view::options_key()));
        let mut found = Vec::new();
        texts(&shown, &mut found);
        assert!(found.iter().any(|t| t == copy::STARTING), "{found:?}");
        assert!(found.iter().any(|t| t == copy::CANCEL), "{found:?}");
    }
}

#[test]
fn reduced_motion_keeps_the_text_still() {
    let library = library(&["a"]);
    let act = activity(&[("a", Live::Starting)], &[]);
    let console = Console::new(Clock::default());
    let first = build(true, &console, &library, &act);
    std::thread::sleep(std::time::Duration::from_millis(120));
    assert_eq!(first, build(true, &console, &library, &act));
}

/// What each input sends for one intention: a key, a pad button, a click.
fn every_way(
    console: &Console,
    library: &Library,
    activity: &Activity,
    keysym: u32,
    pad: PadEvent,
    click: celestina_ui::Key,
) -> Vec<(Option<ConsoleAction>, Console)> {
    let mut ways = Vec::new();
    for way in 0..3 {
        let mut console = console.clone();
        let action = match way {
            0 => console.on_key(keysym, library, activity),
            1 => console.on_pad(pad, library, activity),
            _ => console.on_click(click, library, activity),
        };
        ways.push((action, console));
    }
    ways
}

#[test]
fn every_action_is_reachable_by_keys_pad_and_mouse() {
    use super::view::{hint_key, Hint};
    const RETURN: u32 = 0xff0d;
    const ESCAPE: u32 = 0xff1b;
    const MENU: u32 = 0xff67;
    let library = library(&["a"]);
    let paused = activity(&[("a", Live::Paused)], &[]);
    let over = Console::over_game(Clock::default());
    let window = Console::new(Clock::default());
    let same = |ways: Vec<(Option<ConsoleAction>, Console)>, expected: Option<ConsoleAction>| {
        for (action, after) in &ways {
            assert_eq!(*action, expected);
            assert_eq!(after.panel(), ways[0].1.panel());
        }
    };
    // Play, resume, leave and go back to the game.
    let play = Some(ConsoleAction::Play(id("a")));
    let idle = Activity::default();
    let click = hint_key(Hint::Accept);
    same(
        every_way(&window, &library, &idle, RETURN, PadEvent::Accept, click),
        play,
    );
    let resume = Some(ConsoleAction::Resume(id("a")));
    let click = super::view::primary_key();
    same(
        every_way(&over, &library, &paused, RETURN, PadEvent::Accept, click),
        resume,
    );
    let click = hint_key(Hint::Back);
    let back = Some(ConsoleAction::KeepPlaying);
    same(
        every_way(&over, &library, &paused, ESCAPE, PadEvent::Back, click),
        back,
    );
    let leave = Some(ConsoleAction::Manage);
    same(
        every_way(&window, &library, &idle, ESCAPE, PadEvent::Back, click),
        leave,
    );
    // "Cancelar" on a game that is opening.
    let starting = activity(&[("a", Live::Starting)], &[]);
    let cancel = Some(ConsoleAction::CloseGame(id("a")));
    same(
        every_way(&window, &library, &starting, ESCAPE, PadEvent::Back, click),
        cancel,
    );
    // The panel: opened, then a level back.
    let options = Some(ConsoleAction::Options(id("a")));
    let click = hint_key(Hint::Options);
    same(
        every_way(&over, &library, &paused, MENU, PadEvent::Menu, click),
        options,
    );
    let mut open = over.clone();
    open.on_key(MENU, &library, &paused);
    assert!(open.panel().is_some());
    let click = super::panel_view::panel_hint_key(Hint::Back);
    let closed = every_way(&open, &library, &paused, ESCAPE, PadEvent::Back, click);
    assert!(closed.iter().all(|(_, after)| after.panel().is_none()));
}

#[test]
fn the_wheel_moves_the_focus() {
    let library = library(&["a", "b", "c"]);
    let act = Activity::default();
    let ids = ids_of(&library);
    let mut console = Console::new(Clock::default());
    let wheel = |dy| UiEvent::Scroll(super::view::tile_key(0), 0.0, dy);
    console.on_event(&wheel(15.0), &library, &act);
    assert_eq!(console.focused(&ids), 1);
    // A touchpad's small steps add up to a move.
    console.on_event(&wheel(-6.0), &library, &act);
    console.on_event(&wheel(-6.0), &library, &act);
    assert_eq!(console.focused(&ids), 1);
    console.on_event(&wheel(-6.0), &library, &act);
    assert_eq!(console.focused(&ids), 0);
}

#[test]
fn the_hints_follow_the_device_used_last() {
    use super::keys_or_pointer;
    let tile = super::view::tile_key(0);
    assert!(keys_or_pointer(&UiEvent::HoverChanged(tile, true)));
    assert!(keys_or_pointer(&UiEvent::Click(tile)));
    assert!(keys_or_pointer(&UiEvent::Escape));
    assert!(!keys_or_pointer(&UiEvent::HoverChanged(tile, false)));
    let mut input = LastInput::default();
    let mut texts_for = |device| {
        input.note(device);
        let mut found = Vec::new();
        texts(&build_input(&input), &mut found);
        found
    };
    let pad = texts_for(InputDevice::Pad(PadKind::Sony));
    assert!(!pad.iter().any(|t| t == copy::CENTRE_KEY_ENTER), "{pad:?}");
    let keys = texts_for(InputDevice::Keys);
    assert!(keys.iter().any(|t| t == copy::CENTRE_KEY_ENTER), "{keys:?}");
}

#[test]
fn a_native_program_offers_no_environment_or_runner() {
    let mut lib = library(&["a"]);
    lib.entries[0].file.programs[0].native = true;
    let idle = activity(&[], &[]);
    let mut panel = Panel::of(&lib, id("a"));
    assert_eq!(
        panel.rows(&lib, &idle, &[], false),
        [Row::Primary, Row::Cover, Row::Window, Row::Hide]
    );
    panel.main_at(&Row::Cover, &idle);
    assert_eq!(panel.focus(), 1);
    let shown = build(true, &Console::new(Clock::default()), &lib, &idle);
    let mut found = Vec::new();
    texts(&shown, &mut found);
    assert!(
        found.iter().any(|t| t.contains(copy::HOME_NATIVE)),
        "{found:?}"
    );
    assert!(!found.iter().any(|t| t.ends_with("· ")), "{found:?}");
}

#[test]
fn a_failed_before_script_offers_a_start_without_it() {
    use pirita_core::activity::{Failure, ScriptFault, ScriptMoment};
    let lib = library(&["a"]);
    let mut act = activity(&[], &[]);
    act.set_failure(
        &id("a"),
        Failure::Script(ScriptMoment::Before, ScriptFault::Exit(1)),
    );
    let skip = Some(ConsoleAction::PlayWithoutScript(id("a")));
    let mut console = Console::new(Clock::default());
    assert_eq!(console.on_pad(PadEvent::Accept, &lib, &act), skip);
    assert_eq!(console.on_key(super::nav::KEY_RETURN, &lib, &act), skip);
    // The panel still has a start with the script, below the one without it.
    console.on_key(super::nav::KEY_MENU, &lib, &act);
    assert_eq!(console.on_pad(PadEvent::Accept, &lib, &act), skip);
    console.on_key(super::nav::KEY_MENU, &lib, &act);
    console.on_pad(PadEvent::Nav(Dir::Down), &lib, &act);
    assert_eq!(
        console.on_pad(PadEvent::Accept, &lib, &act),
        Some(ConsoleAction::Play(id("a")))
    );
    // An after script's failure leaves "Jugar" as it was.
    act.set_failure(
        &id("a"),
        Failure::Script(ScriptMoment::After, ScriptFault::Writable),
    );
    assert_eq!(primary_action(&act, &id("a")), ConsoleAction::Play(id("a")));
}

#[test]
fn a_hidden_program_is_only_in_its_tab_unless_its_game_lives() {
    let mut library = library(&["a", "b"]);
    library.entries[0].file.programs[0].hidden_in = [ListSection::Console].into();
    let played = PlayTotals {
        last_unix: Some(10),
        ..PlayTotals::default()
    };
    let idle = activity(&[], &[("a", played), ("b", played)]);
    let names = |activity: &Activity, tab| -> Vec<String> {
        shelf(&library, activity, tab)
            .iter()
            .map(|p| p.program.name.clone())
            .collect()
    };
    for tab in [Tab::Games, Tab::Recent, Tab::Bottles] {
        assert_eq!(names(&idle, tab), ["b"], "{tab:?}");
    }
    assert_eq!(names(&idle, Tab::Hidden), ["a"]);
    let paused = activity(&[("a", Live::Paused)], &[]);
    assert_eq!(names(&paused, Tab::Games), ["a", "b"]);
}

#[test]
fn the_hidden_tab_shows_only_with_hidden_ones_and_leaves_when_none_is_left() {
    let mut library = library(&["a", "b"]);
    assert!(Tab::offered(&library).all(|tab| tab != Tab::Hidden));
    library.entries[0].file.programs[0].hidden_in = [ListSection::Console].into();
    assert_eq!(Tab::offered(&library).last(), Some(Tab::Hidden));
    let mut console = Console::new(Clock::default());
    for key in [KEY_UP, KEY_RIGHT, KEY_RIGHT, KEY_RIGHT] {
        press(&mut console, key, &library);
    }
    assert_eq!(console.tab(), Tab::Hidden);
    // Past it, the bar goes on to "Gestionar".
    press(&mut console, KEY_RIGHT, &library);
    assert_eq!(console.zone(), Zone::Top(TopItem::Manage));
    press(&mut console, KEY_LEFT, &library);
    let idle = Activity::default();
    let view = build(true, &console, &library, &idle);
    assert!(has_key(&view, tab_key(Tab::Hidden)));
    library.entries[0].file.programs[0].hidden_in.clear();
    console.settle(&library);
    assert_eq!(console.tab(), Tab::Games);
    assert_eq!(console.zone(), Zone::Top(TopItem::Tab(Tab::Games)));
    let view = build(true, &console, &library, &idle);
    assert!(!has_key(&view, tab_key(Tab::Hidden)));
}

#[test]
fn the_options_hide_and_show_a_program_by_key_and_pad() {
    let mut library = library(&["a"]);
    let idle = Activity::default();
    for hidden in [false, true] {
        library.entries[0].file.programs[0].hidden_in =
            hidden.then_some(ListSection::Console).into_iter().collect();
        let mut console = Console::new(Clock::default());
        if hidden {
            for key in [KEY_UP, KEY_RIGHT, KEY_RIGHT, KEY_RIGHT, KEY_DOWN] {
                press(&mut console, key, &library);
            }
        }
        console.on_pad(PadEvent::Menu, &library, &idle);
        let rows = console
            .panel()
            .map(|panel| panel.rows(&library, &idle, &[], false))
            .unwrap_or_default();
        assert_eq!(rows.last(), Some(&Row::Hide));
        for _ in 1..rows.len() {
            console.on_pad(PadEvent::Nav(Dir::Down), &library, &idle);
        }
        assert_eq!(
            press(&mut console, KEY_RETURN, &library),
            Some(ConsoleAction::SetHidden(id("a"), !hidden))
        );
        assert!(console.panel().is_none());
    }
}

#[test]
fn a_shelf_that_hides_everything_offers_the_hidden_tab() {
    let mut library = library(&["a"]);
    library.entries[0].file.programs[0].hidden_in = [ListSection::Console].into();
    let idle = Activity::default();
    let view = build(true, &Console::new(Clock::default()), &library, &idle);
    assert!(has_key(&view, show_hidden_key()));
    assert_eq!(super::all_hidden(&library, &idle), Some(1));
    // Accept, on the keys and on the pad; a click; and from the top bar.
    let mut console = Console::new(Clock::default());
    assert_eq!(press(&mut console, KEY_RETURN, &library), None);
    assert_eq!(console.tab(), Tab::Hidden);
    let mut console = Console::new(Clock::default());
    console.on_pad(PadEvent::Accept, &library, &idle);
    assert_eq!(console.tab(), Tab::Hidden);
    let mut console = Console::new(Clock::default());
    console.on_click(show_hidden_key(), &library, &idle);
    assert_eq!((console.tab(), console.zone()), (Tab::Hidden, Zone::Shelf));
    let mut console = Console::new(Clock::default());
    press(&mut console, KEY_UP, &library);
    press(&mut console, KEY_DOWN, &library);
    assert_eq!(console.zone(), Zone::Shelf);
    // Hidden elsewhere only, console mode lists it as ever.
    library.entries[0].file.programs[0].hidden_in = [ListSection::Library, ListSection::Own].into();
    assert_eq!(ids_of(&library), [id("a")]);
    assert!(Tab::offered(&library).all(|tab| tab != Tab::Hidden));
}
