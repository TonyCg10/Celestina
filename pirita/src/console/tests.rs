//! Console tests: navigation bounds, the primary action by state, Guide without a game, and the
//! background cross-fade under reduced motion. No compositor, no disk.

use std::{collections::BTreeMap, path::PathBuf, time::Instant};

use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::IconKey;
use celestina_paint::Theme;
use celestina_ui::{Tree, View, ViewKind};
use pirita_core::{Bottle, BottleFile, Home, Program, ProgramId};

use super::{
    follow_paused,
    nav::{Clock, Console, Tab, Zone},
    opens_console, primary_action, secondary_action, shelf,
    view::{background_key, metrics, row_window, view as console_view},
    ConsoleAction, Follow,
};
use crate::{
    app::{
        covers::Covers,
        state::{Activity, Live, PlayTotals},
    },
    copy,
};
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
    let icons = root.join("../celestina-style/icons");
    let mut files = Vec::new();
    rust_files(&root.join("src"), &mut files);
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
    use crate::pad::glyph::fade_in;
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
    for glyph in crate::pad::glyph::ALL {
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
