//! Console tests: navigation bounds, the primary action by state, Guide without a game, and the
//! background cross-fade under reduced motion. No compositor, no disk.

use std::{collections::BTreeMap, path::PathBuf, time::Instant};

use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::Theme;
use celestina_ui::{Tree, View};
use pirita_core::{Bottle, BottleFile, Home, Program, ProgramId};

use super::{
    nav::{Clock, Console, Tab, Zone},
    primary_action, secondary_action, shelf,
    view::{background_key, row_window, view as console_view},
    ConsoleAction,
};
use crate::{
    app::{
        covers::Covers,
        state::{Activity, Entry, Library, Live, PlayTotals},
    },
    copy,
    pad::{Dir, PadEvent},
};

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
        icon: None,
        secondary: Vec::new(),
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
    let theme = Theme::dark();
    let tree = Tree::new(reduced, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (2560.0, 1440.0),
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
        copy::CENTRE_RESUME,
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
