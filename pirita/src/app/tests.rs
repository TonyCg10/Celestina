//! The window's logic and views: bottle names, play states, inheritance rows,
//! resets, making a program loose, shortcuts of an installer and the bounded
//! `.lnk` reader. Folders are scratch directories; nothing runs Wine.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::Instant,
};

use celestina_app::{
    controls::testing::{fit::starts_at_title, label_in, measure, rect_of, texts},
    ControlSurface, SurfaceLook, ViewCx,
};
use celestina_core::CancellationToken;
use celestina_paint::Theme;
use celestina_ui::{Tree, View};
use pirita_core::{
    store, Bottle, BottleFile, BottleSlug, ControllerMode, Dependency, DependencySource, Field,
    Home, ListSection, Program, ProgramId, RunnerId, ScriptFault, ScriptMoment, Setting, Version,
    WineVersion,
};

use super::{
    add::{self, Candidate, Choice, Dest},
    bottle::{self, BottleData},
    cover_dialog,
    covers::Covers,
    deps::{self, DepsModal},
    entries_dialog, environments,
    library::{self, Filter, GridData, Scope},
    nav::{self, Page, SideItem},
    program::{
        self, ComponentChoice, Control, Downgrade, More, PageData, RowId, RunnerChoice, Section,
    },
    state::{card_state, Activity, ActivitySource, Badge, Live, PlayTotals, MANIFEST, PREFIX},
    AddStage,
};
use crate::copy;
use pirita_core::{apply_edit, Edit, Table};
use pirita_io::library::{Entry, Library, ProgramRef, RunnerInfo};
use pirita_io::paths::Dirs;
use pirita_io::runners::{component_usage, Installed};
use pirita_io::winetricks::Verb;

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        // Not under /tmp: the folder rules refuse system folders.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-scratch")
            .join(format!("pirita-app-{label}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn surface_view(size: (f32, f32), build: impl FnOnce(&ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), build)
}

fn all_texts(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

fn program(id: &str, name: &str, home: Home) -> Program {
    Program {
        id: ProgramId(id.to_owned()),
        name: name.to_owned(),
        exe: PathBuf::from(format!("/games/{name}/{name}.exe")),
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

fn bottle_file(name: &str, programs: Vec<Program>) -> BottleFile {
    let mut bottle = Bottle::new(name);
    bottle.base.runner = RunnerId("proton-cachyos".to_owned());
    bottle.base.mangohud = true;
    let mut file = BottleFile::new(bottle);
    file.programs = programs;
    file
}

fn entry(dir: &Path, file: BottleFile) -> Entry {
    Entry {
        dir: dir.to_owned(),
        file,
    }
}

fn dep(name: &str) -> Dependency {
    Dependency {
        name: name.to_owned(),
        source: DependencySource::Bottles,
    }
}

fn id(text: &str) -> ProgramId {
    ProgramId(text.to_owned())
}

#[test]
fn bottles_names_count_as_installed() -> Result<(), Box<dyn std::error::Error>> {
    let mut bottle = Bottle::new("Juegos");
    bottle.dependencies = vec![
        dep("d3dx9"),
        dep("vcredist2010"),
        dep("d3dx11"),
        dep("arial32"),
    ];
    for verb in ["d3dx9", "vcrun2010", "d3dx11_43", "corefonts"] {
        assert!(deps::is_installed(&bottle, verb), "{verb}");
    }
    assert!(!deps::is_installed(&bottle, "vcrun2022"));
    let verbs = vec![
        Verb {
            name: "vcrun2022".into(),
            title: "Visual C++ 2015-2022 libraries".into(),
            category: "dlls".into(),
        },
        Verb {
            name: "d3dx9".into(),
            title: "MS d3dx9 DLLs".into(),
            category: "dlls".into(),
        },
        Verb {
            name: "gdiplus".into(),
            title: "MS GDI+".into(),
            category: "dlls".into(),
        },
    ];
    let shown = deps::entries(&verbs, &bottle, "");
    let by = |verb: &str| shown.iter().find(|e| e.verb == verb).cloned();
    let by = |verb: &str| by(verb).ok_or("verb missing");
    assert_eq!(by("vcrun2022")?.title, "Visual C++ 2015–2022");
    assert!(!by("vcrun2022")?.installed);
    assert!(by("d3dx9")?.installed);
    assert_eq!(by("d3dx9")?.detail, "Ya instalada en Juegos");
    // The featured verbs come first, then winetricks' own list with its own title.
    assert_eq!(shown[0].verb, "vcrun2022");
    assert_eq!(by("gdiplus")?.title, "MS GDI+");
    assert_eq!(deps::entries(&verbs, &bottle, "net").len(), 0);
    assert_eq!(
        deps::entries(&verbs, &bottle, "visual")[0].verb,
        "vcrun2022"
    );
    Ok(())
}

#[test]
fn library_states_from_sessions_and_scan() {
    let totals = BTreeMap::from([
        (
            id("victoria"),
            PlayTotals {
                total_secs: 41 * 3600,
                today_secs: 600,
                last_unix: Some(1_000_000),
            },
        ),
        (
            id("factorio"),
            PlayTotals {
                total_secs: 64 * 3600,
                today_secs: 0,
                last_unix: Some(1_000_000),
            },
        ),
        (
            id("ck3"),
            PlayTotals {
                total_secs: 120 * 3600,
                today_secs: 0,
                last_unix: Some(1_000_000 - 3 * 86_400),
            },
        ),
    ]);
    let live = BTreeMap::from([
        (id("victoria"), Live::Paused),
        (id("factorio"), Live::Running),
    ]);
    let activity = Activity::new(totals, live);
    let now = 1_000_000;
    let paused = card_state(&activity, &id("victoria"), now);
    assert_eq!(paused.badge, Some(Badge::Paused));
    assert_eq!(paused.subtitle, "41 h · hoy");
    let running = card_state(&activity, &id("factorio"), now);
    assert_eq!(running.badge, Some(Badge::Running));
    assert_eq!(running.subtitle, "64 h · ahora");
    let idle = card_state(&activity, &id("ck3"), now);
    assert_eq!(idle.badge, None);
    assert_eq!(idle.subtitle, format!("120 h · {}", copy::days_ago(3)));
    assert_eq!(card_state(&activity, &id("new"), now).subtitle, "sin jugar");

    let library = Library {
        entries: vec![entry(
            Path::new("/b/juegos"),
            bottle_file(
                "Juegos",
                vec![
                    program("victoria", "Victoria 3", Home::Loose),
                    program("factorio", "Factorio", Home::Loose),
                    program("ck3", "Crusader Kings III", Home::Loose),
                    program("new", "Nuevo", Home::Loose),
                ],
            ),
        )],
    };
    let names = |filter, query: &str| -> Vec<String> {
        library::visible(&library, &Scope::Everything, &activity, filter, query)
            .iter()
            .map(|p| p.program.name.clone())
            .collect()
    };
    assert_eq!(names(Filter::All, "")[0], "Crusader Kings III");
    assert_eq!(names(Filter::MostPlayed, "")[0], "Crusader Kings III");
    assert_eq!(names(Filter::Recent, "").len(), 3);
    assert_eq!(names(Filter::All, "FACT"), ["Factorio"]);
    // The grid wears both badges.
    let programs = library.programs();
    let grid = surface_view((900.0, 700.0), |cx| {
        library::grid(
            cx,
            &GridData {
                shown: &programs,
                activity: &activity,
                now,
                scroll: &Default::default(),
                viewport_height: 600.0,
                covers: &Covers::default(),
                section: ListSection::Library,
                empty: library::Empty::NoMatch,
                can_add: true,
            },
        )
    });
    let found = all_texts(&grid);
    assert!(found.contains(&"En pausa".to_owned()), "{found:?}");
    assert!(found.contains(&"Jugando".to_owned()), "{found:?}");
    assert!(found.contains(&"41 h · hoy".to_owned()), "{found:?}");
}

#[test]
fn program_rows_show_inheritance() -> Result<(), Box<dyn std::error::Error>> {
    let mut own = program(
        "el2",
        "Endless Legend 2",
        Home::Bottle(BottleSlug::from_name("Juegos")),
    );
    own.settings.runner = Setting::Own(RunnerId("ge-proton".to_owned()));
    own.settings.mangohud = Setting::Own(false);
    own.settings.env.insert("DXVK_HUD".into(), "fps".into());
    let file = bottle_file("Juegos", vec![own.clone()]);
    let base = &file.bottle.base;
    let launch = program::rows(Section::Launch, base, &own, true);
    let runner = launch
        .iter()
        .find(|r| r.id == RowId::Runner)
        .ok_or("runner row missing")?;
    assert!(runner.own);
    assert_eq!(runner.detail, "El entorno usa proton-cachyos");
    assert_eq!(
        runner.control,
        program::Control::Menu("ge-proton".to_owned())
    );
    let wayland = launch
        .iter()
        .find(|r| r.id == RowId::Wayland)
        .ok_or("wayland row missing")?;
    assert!(!wayland.own);
    assert_eq!(wayland.detail, "Como el entorno");
    let perf = program::rows(Section::Performance, base, &own, true);
    let hud = perf
        .iter()
        .find(|r| r.id == RowId::Mangohud)
        .ok_or("mangohud row missing")?;
    assert!(hud.own);
    assert_eq!(hud.detail, "Propio · el entorno lo tiene encendido");
    assert_eq!(hud.control, program::Control::Switch(false));
    let advanced = program::rows(Section::Advanced, base, &own, true);
    let env = advanced
        .iter()
        .find(|r| r.id == RowId::Env)
        .ok_or("env row missing")?;
    assert!(env.own);
    assert_eq!(env.detail, "0 del entorno · 1 propia: DXVK_HUD=fps");
    // A loose program has no bottle to say "como" about.
    let loose = program::rows(Section::Launch, base, &own, false);
    assert!(loose
        .iter()
        .all(|r| !r.own && r.detail != "Como el entorno"));

    // The page carries the pill, the reset button's name and both buttons.
    let library = Library {
        entries: vec![entry(Path::new("/b/juegos"), file.clone())],
    };
    let found = library.program(&own.id).ok_or("program missing")?;
    let page = surface_view((1000.0, 1400.0), |cx| {
        program::page(
            cx,
            &PageData {
                program: found,
                activity: &Activity::default(),
                now: 0,
                advanced_open: true,
                warning: None,
                others: 0,
                renaming: false,
                covers: &Covers::default(),
                content_width: 900.0,
                pad_ready: None,
            },
        )
    });
    let found_texts = all_texts(&page);
    for words in [
        "Propio",
        "Como el entorno",
        "Jugar",
        "Abrir carpeta",
        "Endless Legend 2",
    ] {
        assert!(
            found_texts.contains(&words.to_owned()),
            "{words}: {found_texts:?}"
        );
    }
    assert_eq!(
        label_in(&page, RowId::Runner.reset_key()).as_deref(),
        Some("Volver a como el entorno")
    );
    assert_eq!(label_in(&page, RowId::Wayland.reset_key()), None);
    assert_eq!(
        RowId::of_key(RowId::Gamemode.reset_key()),
        Some((RowId::Gamemode, true))
    );
    Ok(())
}

#[test]
fn reset_to_inherit_clears_own() -> Result<(), Box<dyn std::error::Error>> {
    let mut p = program("a", "A", Home::Loose);
    p.settings.runner = Setting::Own(RunnerId("x".into()));
    p.settings.wayland = Setting::Own(true);
    p.settings.env.insert("A".into(), "1".into());
    let mut file = bottle_file("B", vec![p]);
    let pid = id("a");
    assert!(file.programs[0].settings.is_own(Field::Runner));
    let edit = RowId::Runner
        .reset_edit()
        .ok_or("runner has no reset edit")?;
    assert_eq!(edit, Edit::Reset(Field::Runner));
    assert!(apply_edit(&mut file, &pid, edit));
    assert!(!file.programs[0].settings.is_own(Field::Runner));
    assert!(file.programs[0].settings.is_own(Field::Wayland));
    assert!(apply_edit(
        &mut file,
        &pid,
        RowId::Env.reset_edit().ok_or("env has no reset edit")?
    ));
    assert!(file.programs[0].settings.env.is_empty());
    assert!(apply_edit(&mut file, &pid, Edit::Toggle(Field::Fsr, true)));
    assert!(file.programs[0].settings.is_own(Field::Fsr));
    assert!(apply_edit(&mut file, &pid, Edit::Gamescope(true)));
    assert!(matches!(&file.programs[0].settings.gamescope, Setting::Own(g) if g.on));
    assert!(!apply_edit(&mut file, &id("missing"), Edit::ClearEnv));
    assert_eq!(
        program::toggle_edit(RowId::Gamemode, true),
        Some(Edit::Toggle(Field::Gamemode, false))
    );
    assert_eq!(program::toggle_edit(RowId::Exe, true), None);
    Ok(())
}

#[test]
fn an_older_runner_warns_before_it_applies() -> Result<(), Box<dyn std::error::Error>> {
    let last = Some(WineVersion::parse("wine-11.0")?);
    // The warning the older runner raises.
    let older = WineVersion::parse("wine-10.0")?;
    let RunnerChoice::Warn(Downgrade {
        chosen, last_wine, ..
    }) = program::runner_choice(last.as_ref(), &RunnerId("system".into()), &older, true)
    else {
        return Err("expected a warning".into());
    };
    assert_eq!(chosen, RunnerId("system".into()));
    assert_eq!(last_wine.text(), "wine-11.0");
    let newer = WineVersion::parse("wine-11.1")?;
    assert_eq!(
        program::runner_choice(last.as_ref(), &chosen, &newer, true),
        RunnerChoice::Apply
    );
    assert_eq!(
        program::runner_choice(last.as_ref(), &chosen, &older, false),
        RunnerChoice::Apply
    );

    Ok(())
}

#[test]
fn the_side_list_and_the_pages_say_their_words() {
    let a = entry(
        Path::new("/b/juegos"),
        bottle_file(
            "Juegos",
            vec![
                program("p1", "Uno", Home::Loose),
                program("p2", "Dos", Home::Loose),
            ],
        ),
    );
    let mut loose_file = bottle_file("Suelto", vec![program("p3", "Tres", Home::Loose)]);
    loose_file.loose = true;
    let library = Library {
        entries: vec![a, entry(Path::new("/l/suelto"), loose_file)],
    };
    let items = nav::side_items(&library, &Activity::default());
    let titles: Vec<String> = items
        .iter()
        .map(|i| match i {
            SideItem::Group(h) => (*h).to_owned(),
            SideItem::NewBottle => "+".to_owned(),
            SideItem::Page { title, count, .. } => format!(
                "{title}{}",
                count.map_or(String::new(), |c| format!(" {c}"))
            ),
        })
        .collect();
    assert_eq!(
        titles,
        [
            "Biblioteca",
            "ENTORNOS",
            "Juegos 2",
            "Sueltos 1",
            "+",
            "HERRAMIENTAS",
            "Runners",
            "Componentes"
        ]
    );
    assert_eq!(
        nav::lit_page(&Page::Program(id("p3")), &library),
        Page::Loose
    );
    assert!(matches!(
        nav::lit_page(&Page::Program(id("p1")), &library),
        Page::Bottle(_)
    ));
    let key = nav::item_key(1);
    assert!(matches!(nav::page_of(&items, key), Some(Page::Bottle(_))));
    assert_eq!(
        nav::page_of(&items, celestina_ui::Key::named("pirita-nav-group-1")),
        None
    );
    assert_eq!(
        nav::step(&items, &Page::Components, true),
        Some(Page::Library)
    );

    let side = surface_view((1200.0, 740.0), |cx| {
        nav::side_list(cx, &items, &Page::Library, 1200.0, true)
    });
    let found = all_texts(&side);
    assert!(
        found.contains(&"Juegos".to_owned()) && found.contains(&"Componentes".to_owned()),
        "{found:?}"
    );

    // The bottle page lists programs, dependencies and the install in progress.
    let juegos = library.bottles()[0].clone();
    let programs = library.programs_of(&juegos.file.bottle.slug);
    let page = surface_view((1000.0, 1000.0), |cx| {
        bottle::page(
            cx,
            &BottleData {
                empty: library::Empty::NoMatch,
                can_add: true,
                entry: &juegos,
                programs: &programs,
                install: Some(&bottle::InstallProgress {
                    dir: juegos.dir.clone(),
                    queue: vec!["dotnet48".into(), "d3dx9".into()],
                    done: 0,
                }),
                tools_ready: true,
                installing: false,
                covers: &Covers::default(),
                content_width: 900.0,
                pad_ready: None,
                warning: None,
                open_tool: None,
            },
        )
    });
    let found = all_texts(&page);
    for words in [
        "Uno",
        "Hereda todo",
        "Instalando .NET Framework 4.8",
        "1 de 2",
        "Sin dependencias instaladas",
    ] {
        assert!(found.contains(&words.to_owned()), "{words}: {found:?}");
    }
}

#[test]
fn the_modals_say_their_words() -> Result<(), Box<dyn std::error::Error>> {
    let mut juegos = Bottle::new("Juegos");
    juegos.dependencies = vec![dep("d3dx9")];
    let mut modal = DepsModal::new(PathBuf::from("/b/juegos"));
    modal.toggle("vcrun2022");
    modal.toggle("d3dx9");
    assert_eq!(modal.queue(&juegos), ["vcrun2022"]);
    modal.toggle("vcrun2022");
    assert!(modal.queue(&juegos).is_empty());
    modal.toggle("dotnet48");
    let view = surface_view((1000.0, 800.0), |cx| {
        deps::modal(cx, &modal, &juegos, "proton", "20260125")
    });
    let found = all_texts(&view);
    for words in [
        "Instalar dependencias",
        ".NET Framework 4.8",
        "Ya instalada en Juegos",
        "Instalar 1",
        "Con winetricks 20260125 y proton",
    ] {
        assert!(found.contains(&words.to_owned()), "{words}: {found:?}");
    }

    let scratch = Scratch::new("choice")?;
    let library = Library {
        entries: vec![entry(&scratch.0, bottle_file("Juegos", Vec::new()))],
    };
    let choice = Choice::new(PathBuf::from("/x/Setup.exe"), &library);
    assert!(choice.installer);
    assert_eq!(choice.dest, Dest::Bottle(BottleSlug::from_name("Juegos")));
    assert_eq!(
        Choice::new(PathBuf::from("/x/Game.exe"), &Library::default()).dest,
        Dest::Loose
    );
    let program = choice.program(id("n"), Home::Loose);
    assert_eq!(program.name, "Instalador: Setup");
    let view = surface_view((1000.0, 800.0), |cx| {
        add::choose_modal(cx, &choice, &library)
    });
    let found = all_texts(&view);
    for words in [
        copy::ADD_PROGRAM,
        copy::ADD_INSTALLER,
        copy::ADD_INSTALLED,
        "Juegos",
        copy::ADD_NEW_LOOSE,
    ] {
        assert!(found.contains(&words.to_owned()), "{words}: {found:?}");
    }
    Ok(())
}

#[test]
fn a_play_starts_pirita_in_its_own_session() {
    let argv = super::self_argv(
        Path::new("/usr/bin/setsid"),
        Path::new("/usr/bin/pirita"),
        "--run",
        &id("abc"),
    );
    let words: Vec<String> = argv
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        words,
        [
            "/usr/bin/setsid",
            "--fork",
            "/usr/bin/pirita",
            "--run",
            "abc"
        ]
    );
}

#[test]
fn the_newest_winetricks_script_is_found() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("tools")?;
    assert_eq!(super::winetricks_script(&scratch.0), None);
    for name in [
        "winetricks-20250101",
        "winetricks-20260125",
        "other",
        "winetricks-",
    ] {
        fs::write(scratch.0.join(name), b"#!")?;
    }
    let (path, version) = super::winetricks_script(&scratch.0).ok_or("no winetricks script")?;
    assert_eq!(version, "20260125");
    assert!(path.ends_with("winetricks-20260125"));
    Ok(())
}

#[test]
fn the_texts_of_time_read_as_the_preview() {
    assert_eq!(copy::duration_long(8 * 3600 + 20 * 60), "8 h 20 min");
    assert_eq!(copy::duration_short(41 * 3600), "41 h");
    assert_eq!(copy::days_ago(14), "hace 2 sem.");
    assert_eq!(copy::days_ago(40), "hace 1 mes");
    assert_eq!(copy::days_ago(65), "hace 2 meses");
    let line = copy::program_line("Entorno Juegos", Some((8 * 3600 + 20 * 60, "ayer")));
    assert!(line.starts_with("Entorno Juegos · 8 h 20 min "), "{line}");
    assert!(line.ends_with(" ayer"), "{line}");
}

// Chunk 12: import, runners, first start. Every folder is a scratch directory.

fn fake_home(scratch: &Scratch) -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error>> {
    let home = scratch.0.join("home");
    let root = home.join(".local/share/bottles");
    let bottle = root.join("bottles/Juegos");
    fs::create_dir_all(bottle.join("drive_c"))?;
    fs::create_dir_all(bottle.join("grids"))?;
    fs::write(bottle.join("drive_c/x.txt"), "prefix data")?;
    fs::write(bottle.join("grids/cover.png"), "png")?;
    fs::write(
        bottle.join("bottle.yml"),
        "Name: Juegos\nRunner: soda-9\nDXVK: dxvk-2.4\nWindows: win10\n",
    )?;
    fs::create_dir_all(root.join("runners/soda-9/bin"))?;
    fs::write(root.join("runners/soda-9/bin/wine"), "x")?;
    fs::create_dir_all(root.join("dxvk/dxvk-2.4"))?;
    fs::write(root.join("dxvk/dxvk-2.4/d3d9.dll"), "x")?;
    Ok((home, root))
}

fn pirita_dirs(scratch: &Scratch) -> Dirs {
    Dirs::under(&scratch.0.join("data"), &scratch.0.join("state"))
}

#[test]
fn import_skips_existing_slug() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("import-skip")?;
    let (home, _) = fake_home(&scratch)?;
    let dirs = pirita_dirs(&scratch);
    let root = super::first_start::find_bottles(&home).ok_or("no bottles root")?;
    let first = super::import::scan(&root, &dirs.bottles).candidates;
    assert_eq!(first.len(), 1);
    assert!(!first[0].exists);
    let existing = dirs.bottles.join(first[0].slug());
    fs::create_dir_all(&existing)?;
    fs::write(existing.join("keep"), "mine")?;
    let again = super::import::scan(&root, &dirs.bottles).candidates;
    assert!(again[0].exists);
    let mut state = super::import::ImportState::default();
    state.load(again.clone());
    assert!(state.selection().is_empty());
    let cancel = CancellationToken::new();
    super::import::import_one(
        &dirs,
        &again[0],
        true,
        super::import::Mode::Real,
        super::import::Override {
            text: None,
            home: Some(Path::new("/home/nobody")),
        },
        &mut |_| {},
        &cancel,
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(fs::read_to_string(existing.join("keep"))?, "mine");
    assert!(!existing.join(PREFIX).exists());
    Ok(())
}

#[test]
fn two_bottles_with_one_slug_both_import() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("import-dup")?;
    let (home, root) = fake_home(&scratch)?;
    let second = root.join("bottles/juegos!");
    fs::create_dir_all(second.join("drive_c"))?;
    fs::write(
        second.join("bottle.yml"),
        "Name: juegos!\nRunner: soda-9\nExternal_Programs:\n  g1:\n    name: G\n    executable: g.exe\n    path: C:\\\\g.exe\n",
    )?;
    let broken = root.join("bottles/rota");
    fs::create_dir_all(&broken)?;
    fs::write(broken.join("bottle.yml"), "Name: x\nList: [a, *y]\n")?;
    let dirs = pirita_dirs(&scratch);
    let root = super::first_start::find_bottles(&home).ok_or("no bottles root")?;
    let found = super::import::scan(&root, &dirs.bottles);
    let slugs: Vec<&str> = found.candidates.iter().map(|c| c.slug()).collect();
    assert_eq!(slugs.len(), 2, "{slugs:?}");
    assert_ne!(slugs[0], slugs[1]);
    assert_eq!(found.unreadable.len(), 1);
    assert_eq!(found.unreadable[0].name, "rota");
    let programs: usize = found
        .candidates
        .iter()
        .map(|c| c.imported.programs.len())
        .sum();
    assert_eq!(programs, 1);
    for cand in &found.candidates {
        let slug = &cand.imported.bottle.slug;
        assert!(cand
            .imported
            .programs
            .iter()
            .all(|p| p.home == pirita_core::Home::Bottle(slug.clone())));
    }
    Ok(())
}

#[test]
fn import_non_btrfs_asks_before_copy() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("import-ask")?;
    let (home, _) = fake_home(&scratch)?;
    let dirs = pirita_dirs(&scratch);
    let root = super::first_start::find_bottles(&home).ok_or("no bottles root")?;
    let found = super::import::scan(&root, &dirs.bottles).candidates;
    let cand = &found[0];
    let cancel = CancellationToken::new();
    let dest = dirs.bottles.join(cand.slug());
    match super::import::import_one(
        &dirs,
        cand,
        true,
        super::import::Mode::Reflink,
        super::import::Override {
            text: None,
            home: Some(Path::new("/home/nobody")),
        },
        &mut |_| {},
        &cancel,
    ) {
        Err(super::import::Failure::NeedsRealCopy(ask)) => {
            assert!(ask.size >= "prefix data".len() as u64);
            assert!(!dest.exists(), "a refused copy leaves no bottle");
            assert!(!dirs
                .bottles
                .join(format!("{}.importing", cand.slug()))
                .exists());
        }
        Ok(()) => assert!(dest.join(PREFIX).join("drive_c/x.txt").is_file()),
        Err(other) => return Err(format!("unexpected {other:?}").into()),
    }
    if !dest.exists() {
        super::import::import_one(
            &dirs,
            cand,
            true,
            super::import::Mode::Real,
            super::import::Override {
                text: None,
                home: Some(Path::new("/home/nobody")),
            },
            &mut |_| {},
            &cancel,
        )
        .map_err(|e| format!("{e:?}"))?;
    }
    assert!(dest.join(PREFIX).join("drive_c/x.txt").is_file());
    assert!(!dest.join(PREFIX).join("grids").exists());
    assert!(!dest.join(PREFIX).join("bottle.yml").exists());
    assert!(dest.join(MANIFEST).is_file());
    let source = fs::read_to_string(dirs.runners.join("soda-9/source"))?;
    assert_eq!(source.trim(), "Bottles");
    assert!(dirs.components.join("dxvk/dxvk-2.4/d3d9.dll").is_file());
    assert!(dirs.components.join("dxvk/dxvk-2.4/source").is_file());
    Ok(())
}

#[test]
fn components_in_use_by_a_bottle_or_a_program_are_protected(
) -> Result<(), Box<dyn std::error::Error>> {
    use pirita_core::{catalogue::Kind, Version};
    let installed = |kind, tag: &str| Installed {
        kind,
        tag: tag.to_owned(),
        origin: String::new(),
    };
    let mut file = bottle_file("Juegos", vec![program("p", "Uno", Home::Loose)]);
    file.bottle.base.dxvk = Some(Version("dxvk-2.4".into()));
    file.programs[0].settings.vkd3d = Setting::Own(Some(Version("vkd3d-3".into())));
    file.programs[0].settings.nvapi = Setting::Own(true);
    let library = Library {
        entries: vec![entry(Path::new("/b"), file)],
    };
    let uses = |kind, tag| component_usage(&library, &installed(kind, tag));
    assert!(uses(Kind::Dxvk, "dxvk-2.4") > 0);
    assert_eq!(uses(Kind::Dxvk, "dxvk-9"), 0);
    assert!(uses(Kind::Vkd3d, "vkd3d-3") > 0);
    assert!(uses(Kind::Nvapi, "any") > 0);
    assert_eq!(uses(Kind::LatencyFlex, "any"), 0);
    let scratch = Scratch::new("component-delete")?;
    let dirs = pirita_dirs(&scratch);
    let item = installed(Kind::Dxvk, "dxvk-2.4");
    let folder = dirs.components.join("dxvk/dxvk-2.4");
    fs::create_dir_all(&folder)?;
    assert!(super::components::delete(&dirs, &item, 1).is_err());
    assert!(folder.is_dir());
    super::components::delete(&dirs, &item, 0)?;
    assert!(!folder.exists());
    Ok(())
}

#[test]
fn first_start_opens_import_when_bottles_found() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("first-start")?;
    let (home, root) = fake_home(&scratch)?;
    let probe = super::first_start::probe(&home, std::ffi::OsStr::new(""));
    assert_eq!(probe.bottles_root.as_deref(), Some(root.as_path()));
    assert!(super::first_start::opens_import(
        &probe,
        &Library::default()
    ));
    let mut library = Library::default();
    library.entries.push(entry(
        Path::new("/x/juegos"),
        bottle_file("Juegos", Vec::new()),
    ));
    assert!(!super::first_start::opens_import(&probe, &library));
    let empty_home = scratch.0.join("empty");
    fs::create_dir_all(&empty_home)?;
    let none = super::first_start::probe(&empty_home, std::ffi::OsStr::new(""));
    assert!(none.bottles_root.is_none());
    assert!(!super::first_start::opens_import(
        &none,
        &Library::default()
    ));
    Ok(())
}

#[test]
fn a_second_console_launch_switches_the_window_to_console_mode() {
    let handoff = celestina_app::activation::Handoff::new();
    let (tx, rx) = std::sync::mpsc::channel();
    handoff.connect(move |message| {
        let _ = tx.send(message);
    });
    let served = crate::activation::served(&handoff);
    served.activate();
    served.open(vec![PathBuf::from("/pirita/consola")]);
    served.open(vec![PathBuf::from("/tmp/other")]);
    assert!(matches!(rx.try_recv(), Ok(super::Message::Activate)));
    assert!(matches!(rx.try_recv(), Ok(super::Message::EnterConsole)));
    assert!(matches!(rx.try_recv(), Ok(super::Message::Activate)));
    assert_eq!(crate::activation::NAME.0, super::APP_ID);
}

#[test]
fn console_clock_and_keys() {
    use celestina_app::UiEvent;
    use celestina_ui::{Key, KeyMods, ListKey};
    use pirita_console::{clock_at, keysym_of};
    let day = 1_700_000_000 - 1_700_000_000 % 86_400;
    assert_eq!(
        clock_at(day + 21 * 3600 + 5 * 60 + 59, day),
        crate::console::Clock {
            hour: 21,
            minute: 5
        }
    );
    let any = Key::named("x");
    assert_eq!(
        keysym_of(&UiEvent::Key(any, ListKey::Right, KeyMods::default())),
        Some(0xff53)
    );
    assert_eq!(keysym_of(&UiEvent::Escape), Some(0xff1b));
    assert_eq!(
        keysym_of(&UiEvent::Activate(crate::console::root_key())),
        Some(0xff0d)
    );
    // A tile or a button is a click, not a key.
    assert_eq!(keysym_of(&UiEvent::Activate(any)), None);
}

#[test]
fn the_select_and_action_of_a_row_press_its_row() {
    assert_eq!(
        RowId::of_key(RowId::Runner.select_key()),
        Some((RowId::Runner, false))
    );
    assert_eq!(
        RowId::of_key(RowId::Exe.action_key()),
        Some((RowId::Exe, false))
    );
    assert_eq!(
        RowId::of_key(celestina_ui::Key::indexed("pirita-row-select", 1)),
        Some((RowId::ALL[1], false))
    );
}

fn edited(file: &mut BottleFile, edit: Edit) -> Program {
    assert!(apply_edit(file, &id("a"), edit));
    file.programs[0].clone()
}

#[test]
fn args_dxvk_vkd3d_and_virtual_desktop_edit_and_reset() -> Result<(), Box<dyn std::error::Error>> {
    let mut file = bottle_file("B", vec![program("a", "A", Home::Loose)]);
    let args = program::clamp_args("  -windowed -fps 60  ");
    assert_eq!(
        edited(&mut file, Edit::Args(args)).args,
        "-windowed -fps 60"
    );
    assert_eq!(
        edited(&mut file, Edit::Args(program::clamp_args(" "))).args,
        ""
    );

    let v = || Some(Version("dxvk-2.4".to_owned()));
    assert_eq!(
        edited(&mut file, Edit::Dxvk(v())).settings.dxvk,
        Setting::Own(v())
    );
    assert_eq!(
        edited(&mut file, Edit::Dxvk(None)).settings.dxvk,
        Setting::Own(None)
    );
    assert_eq!(
        edited(&mut file, Edit::Vkd3d(v())).settings.vkd3d,
        Setting::Own(v())
    );
    for (row, field) in [(RowId::Dxvk, Field::Dxvk), (RowId::Vkd3d, Field::Vkd3d)] {
        let reset = ComponentChoice::LikeBottle.edit(row);
        assert_eq!(reset, Some(Edit::Reset(field)));
        assert_eq!(row.reset_edit(), reset);
        let back = edited(&mut file, reset.ok_or("no reset")?);
        assert!(!back.settings.is_own(field));
    }
    assert_eq!(
        ComponentChoice::Off.edit(RowId::Dxvk),
        Some(Edit::Dxvk(None))
    );
    assert_eq!(
        ComponentChoice::Version(Version("vkd3d-3".into())).edit(RowId::Vkd3d),
        Some(Edit::Vkd3d(Some(Version("vkd3d-3".into()))))
    );
    assert_eq!(ComponentChoice::Off.edit(RowId::Sync), None);

    // On takes the bottle's size, else the default; off is an own "none".
    assert_eq!(
        program::toggle_edit(RowId::VirtualDesktop, false),
        Some(Edit::VirtualDesktop(true))
    );
    assert_eq!(
        edited(&mut file, Edit::VirtualDesktop(true))
            .settings
            .virtual_desktop,
        Setting::Own(Some(pirita_core::DEFAULT_VIRTUAL_DESKTOP))
    );
    file.bottle.base.virtual_desktop = Some((1920, 1080));
    assert_eq!(
        edited(&mut file, Edit::VirtualDesktop(true))
            .settings
            .virtual_desktop,
        Setting::Own(Some((1920, 1080)))
    );
    assert_eq!(
        edited(&mut file, Edit::VirtualDesktop(false))
            .settings
            .virtual_desktop,
        Setting::Own(None)
    );
    let back = edited(&mut file, Edit::Reset(Field::VirtualDesktop));
    assert!(!back.settings.is_own(Field::VirtualDesktop));
    Ok(())
}

#[test]
fn args_are_cut_at_4096_bytes_on_a_character_boundary() {
    let long = "\u{e9}".repeat(3000);
    let cut = program::clamp_args(&long);
    assert_eq!(cut.len(), 4096);
    assert!(cut.chars().all(|c| c == '\u{e9}'));
    assert_eq!(program::clamp_args("a b"), "a b");
}

#[test]
fn rows_show_the_editable_controls() {
    let mut p = program("a", "A", Home::Loose);
    p.args = "-x".into();
    p.settings.dxvk = Setting::Own(None);
    let base = bottle_file("B", vec![]).bottle.base;
    let launch = program::rows(Section::Launch, &base, &p, true);
    let args = launch.iter().find(|r| r.id == RowId::Args);
    assert_eq!(
        args.map(|r| &r.control),
        Some(&program::Control::Action("pencil", copy::EDIT_ARGS))
    );
    let advanced = program::rows(Section::Advanced, &base, &p, true);
    let control_of = |id| {
        advanced
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.control.clone())
    };
    assert_eq!(
        control_of(RowId::Dxvk),
        Some(program::Control::Menu(copy::COMPONENT_OFF.to_owned()))
    );
    assert!(matches!(
        control_of(RowId::Vkd3d),
        Some(program::Control::Menu(_))
    ));
    assert_eq!(
        control_of(RowId::VirtualDesktop),
        Some(program::Control::Switch(false))
    );
    assert!(advanced.iter().any(|r| r.id == RowId::Dxvk && r.own));
}

#[test]
fn component_menu_lists_inherit_off_and_each_installed_version() {
    let tags = vec!["dxvk-2.4".to_owned(), "dxvk-2.5".to_owned()];
    let labels = |shared| -> Vec<String> {
        program::component_entries(shared, &tags)
            .into_iter()
            .map(|(label, _)| label)
            .collect()
    };
    assert_eq!(
        labels(true),
        [
            copy::LIKE_BOTTLE,
            copy::COMPONENT_OFF,
            "dxvk-2.4",
            "dxvk-2.5"
        ]
    );
    assert_eq!(labels(false), ["Apagado", "dxvk-2.4", "dxvk-2.5"]);
}

#[test]
fn more_menus_list_their_actions() {
    let labels = |list: Vec<More>| list.into_iter().map(More::label).collect::<Vec<_>>();
    assert_eq!(
        labels(program::more_of_program(true, false, false)),
        [
            copy::CHANGE_COVER,
            copy::OPEN_PREFIX,
            copy::MAKE_LOOSE,
            copy::HIDE,
            copy::REMOVE_PROGRAM
        ]
    );
    assert_eq!(
        labels(program::more_of_program(false, false, false)),
        [
            copy::CHANGE_COVER,
            copy::OPEN_PREFIX,
            copy::HIDE,
            copy::REMOVE_PROGRAM
        ]
    );
    assert_eq!(
        labels(program::more_of_program(false, true, true)),
        [copy::CHANGE_COVER, copy::SHOW, copy::REMOVE_PROGRAM]
    );
    assert_eq!(
        labels(program::more_of_bottle()),
        [
            copy::OPEN_PREFIX,
            copy::INSTALL_DEPS,
            copy::BRING_FROM_BOTTLES,
            copy::RENAME,
            copy::DUPLICATE,
            copy::DELETE
        ]
    );
}

#[test]
fn the_program_and_bottle_headers_offer_more_actions() {
    let found_program = program("a", "A", Home::Loose);
    let e = entry(
        Path::new("/b/juegos"),
        bottle_file("Juegos", vec![found_program.clone()]),
    );
    let activity = Activity::default();
    let page = surface_view((1000.0, 1000.0), |cx| {
        program::page(
            cx,
            &PageData {
                program: ProgramRef {
                    entry: &e,
                    program: &found_program,
                },
                activity: &activity,
                now: 0,
                advanced_open: false,
                warning: None,
                others: 0,
                renaming: false,
                covers: &Covers::default(),
                content_width: 900.0,
                pad_ready: None,
            },
        )
    });
    assert_eq!(
        label_in(&page, program::more_key()).as_deref(),
        Some(copy::MORE_ACTIONS)
    );
    assert_eq!(
        label_in(&page, RowId::Args.action_key()).as_deref(),
        Some("Editar argumentos")
    );
}

#[test]
fn width_under_720_shows_the_rail() {
    let mut loose_file = bottle_file("Suelto", vec![program("p3", "Tres", Home::Loose)]);
    loose_file.loose = true;
    let library = Library {
        entries: vec![
            entry(
                Path::new("/b/juegos"),
                bottle_file("Juegos", vec![program("p1", "Uno", Home::Loose)]),
            ),
            entry(Path::new("/l/suelto"), loose_file),
        ],
    };
    let items = nav::side_items(&library, &Activity::default());
    assert_eq!(
        celestina_app::nav::mode(719.0),
        celestina_app::nav::NavMode::Rail
    );
    assert_eq!(
        celestina_app::nav::mode(720.0),
        celestina_app::nav::NavMode::List
    );

    let wide = surface_view((1000.0, 700.0), |cx| {
        nav::side_list(cx, &items, &Page::Library, 720.0, true)
    });
    let found = all_texts(&wide);
    assert!(found.contains(&"Juegos".to_owned()) && found.contains(&"ENTORNOS".to_owned()));

    let narrow = surface_view((700.0, 700.0), |cx| {
        nav::side_list(cx, &items, &Page::Library, 719.0, true)
    });
    assert!(all_texts(&narrow).is_empty(), "{:?}", all_texts(&narrow));
    // The rail names each item with its title and count; groups are not items.
    for (index, name) in [
        (0, copy::LIBRARY),
        (1, "Juegos, 1"),
        (2, &format!("{}, 1", copy::LOOSE)),
        (3, copy::NEW_BOTTLE),
        (4, copy::RUNNERS),
        (5, copy::COMPONENTS),
    ] {
        assert_eq!(
            label_in(&narrow, nav::item_key(index)).as_deref(),
            Some(name)
        );
    }
}

#[test]
fn a_missing_user_catalogue_leaves_the_shipped_sources() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("origin-missing")?;
    let (sources, unreadable) = super::origin::read_sources(&scratch.0.join("catalogue.toml"));
    assert_eq!(sources, pirita_core::catalogue::defaults());
    assert!(!unreadable);
    Ok(())
}

#[test]
fn an_unreadable_user_catalogue_falls_back_and_says_so() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("origin-bad")?;
    let path = scratch.0.join("catalogue.toml");
    fs::write(&path, "[[source")?;
    let (sources, unreadable) = super::origin::read_sources(&path);
    assert_eq!(sources, pirita_core::catalogue::defaults());
    assert!(unreadable);
    Ok(())
}

#[test]
fn adding_a_source_creates_the_folder_and_reads_back() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("origin-add")?;
    let path = scratch
        .0
        .join("config")
        .join("pirita")
        .join("catalogue.toml");
    let source =
        super::origin::build_source(0, " Mine ", "me/fork", "fork-*.tar.xz", "fork-*.sha256sum")
            .ok_or("no source")?;
    assert_eq!(
        source.checksum_kind,
        pirita_core::catalogue::ChecksumKind::Sha256
    );
    let sources = super::origin::add_source(&path, &source).map_err(|e| e.to_owned())?;
    assert!(sources.contains(&source));
    let (again, unreadable) = super::origin::read_sources(&path);
    assert!(!unreadable && again.contains(&source));
    let leftovers = fs::read_dir(path.parent().ok_or("no parent")?)?.count();
    assert_eq!(leftovers, 1);
    assert_eq!(
        super::origin::add_source(&path, &source),
        Err(copy::ORIGIN_ERR_TAKEN)
    );
    Ok(())
}

#[test]
fn adding_a_bad_source_changes_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("origin-refuse")?;
    let path = scratch.0.join("catalogue.toml");
    let source =
        super::origin::build_source(2, "X", "not-a-repo", "x-*.tar.gz", "").ok_or("no source")?;
    assert_eq!(
        super::origin::add_source(&path, &source),
        Err(copy::ORIGIN_ERR_REPO)
    );
    assert!(!path.exists());
    Ok(())
}

#[test]
fn a_source_line_names_forge_repo_and_checksum() {
    let with = super::origin::build_source(0, "A", "o/r", "a-*", "a-*.sha512sum");
    let without = super::origin::build_source(2, "B", "o/r", "b-*", "");
    assert_eq!(
        with.as_ref().map(super::origin::source_detail).as_deref(),
        Some("github.com/o/r \u{b7} sha512")
    );
    assert_eq!(
        without.as_ref().map(super::origin::source_detail),
        Some(format!("github.com/o/r \u{b7} {}", copy::NO_CHECKSUM))
    );
}

#[test]
fn the_catalogue_lives_in_the_config_folder() {
    let dirs = Dirs::under(Path::new("/d"), Path::new("/s")).with_config_home(Path::new("/c"));
    assert_eq!(dirs.catalogue, Path::new("/c/pirita/catalogue.toml"));
}

fn has_node(view: &View, key: celestina_ui::Key) -> bool {
    view.key == key || view.children.iter().any(|child| has_node(child, key))
}

#[test]
fn a_ready_cover_draws_its_picture_and_any_other_state_the_placeholder() {
    use super::covers::Art;
    let handle = celestina_app::controls::ImageHandle {
        id: celestina_paint::PixmapId(3),
        size: (149, 224),
    };
    let ready = Some(Art::Cover(handle));
    let draw = |picture| {
        surface_view((400.0, 400.0), |_| {
            super::ui::cover(
                celestina_ui::Key::named("c"),
                (149.0, 224.0),
                Theme::dark().metrics.radius.md,
                1.0,
                picture,
            )
        })
    };
    let with = draw(ready);
    assert!(has_node(&with, celestina_ui::Key::named("cover-picture")));
    assert!(!has_node(&with, celestina_ui::Key::named("cover-icon")));
    // A program with no cover draws its executable's icon instead of the glyph.
    let icon = draw(Some(Art::Icon(handle)));
    assert!(has_node(&icon, celestina_ui::Key::named("cover-exe-icon")));
    assert!(!has_node(&icon, celestina_ui::Key::named("cover-icon")));
    assert!(!has_node(&icon, celestina_ui::Key::named("cover-picture")));
    let without = draw(None);
    assert!(has_node(&without, celestina_ui::Key::named("cover-icon")));
    assert!(!has_node(
        &without,
        celestina_ui::Key::named("cover-picture")
    ));
}

#[test]
fn every_text_field_has_its_own_id() {
    // The window reads a field's text by id whatever dialog is open.
    let ids = [
        super::library::SEARCH_FIELD,
        super::deps::QUERY_FIELD,
        program::ARGS_FIELD,
        program::RENAME_FIELD,
        super::environments::NAME_FIELD,
        super::cover_dialog::COVER_FIELD,
        super::origin::NAME_FIELD,
        super::origin::REPO_FIELD,
        super::origin::ASSET_FIELD,
        super::origin::CHECKSUM_FIELD,
    ];
    for (at, id) in ids.iter().enumerate() {
        assert!(!ids[at + 1..].contains(id), "{id:?}");
    }
}

// ---- PIR-2.4: import and first-load migration ----

fn import_with_override(
    label: &str,
    override_text: impl FnOnce(&Path) -> Option<String>,
) -> Result<(BottleFile, Option<String>), Box<dyn std::error::Error>> {
    let scratch = Scratch::new(label)?;
    let (home, _) = fake_home(&scratch)?;
    let override_bytes = override_text(&scratch.0).map(String::into_bytes);
    let dirs = pirita_dirs(&scratch);
    if let Some(bytes) = override_bytes {
        let dir = home.join(".local/share/flatpak/overrides");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("com.usebottles.bottles"), bytes)?;
    }
    let text = pirita_io::bottles_override::read(&home);
    let root = super::first_start::find_bottles(&home).ok_or("no bottles root")?;
    let mut cand = super::import::scan(&root, &dirs.bottles)
        .candidates
        .remove(0);
    let mut game = program(
        "game",
        "Game",
        Home::Bottle(cand.imported.bottle.slug.clone()),
    );
    game.exe = PathBuf::from("/games/foo/game.exe");
    cand.imported.programs = vec![game];
    super::import::import_one(
        &dirs,
        &cand,
        false,
        super::import::Mode::Real,
        super::import::Override {
            text: text.as_deref(),
            home: Some(&home),
        },
        &mut |_| {},
        &CancellationToken::new(),
    )
    .map_err(|e| format!("{e:?}"))?;
    let file = store::load(&dirs.bottles.join(cand.slug()).join(MANIFEST))?;
    Ok((file, text))
}

#[test]
fn import_takes_folders_from_the_override() -> Result<(), Box<dyn std::error::Error>> {
    let (file, _) = import_with_override("pir24-override", |root| {
        let (games, roms) = (root.join("shared/games"), root.join("shared/roms"));
        fs::create_dir_all(&games).ok()?;
        fs::create_dir_all(&roms).ok()?;
        Some(format!(
            "[Context]\nfilesystems={};{}:ro;xdg-download\n",
            games.display(),
            roms.display()
        ))
    })?;
    let folders = &file.bottle.base.folders;
    assert_eq!(folders.len(), 2, "{folders:?}");
    assert!(folders[0].path.ends_with("shared/games"));
    assert!(folders[0].writable);
    assert!(folders[1].path.ends_with("shared/roms"));
    assert!(!folders[1].writable);
    assert!(file.bottle.folders_from_bottles);
    assert!(file.bottle.base.isolate);
    Ok(())
}

#[test]
fn import_drops_override_folders_the_window_refuses() -> Result<(), Box<dyn std::error::Error>> {
    let (file, _) = import_with_override("pir24-refused", |root| {
        let ssh = root.join("home/.ssh");
        fs::create_dir_all(&ssh).ok()?;
        Some(format!(
            "filesystems=/usr/share:ro;{};{}\n",
            ssh.display(),
            root.join("unplugged").display()
        ))
    })?;
    let folders = &file.bottle.base.folders;
    assert_eq!(folders.len(), 1, "{folders:?}");
    assert!(folders[0].path.ends_with("unplugged"));
    Ok(())
}

#[test]
fn import_falls_back_to_exe_folders_when_the_override_is_all_refused(
) -> Result<(), Box<dyn std::error::Error>> {
    let (file, _) = import_with_override("pir24-allrefused", |_| {
        Some("filesystems=/usr/share\n".into())
    })?;
    let folders = &file.bottle.base.folders;
    assert_eq!(folders.len(), 1, "{folders:?}");
    assert_eq!(folders[0].path, PathBuf::from("/games/foo"));
    assert!(!file.bottle.folders_from_bottles);
    Ok(())
}

#[test]
fn import_without_override_uses_exe_folders() -> Result<(), Box<dyn std::error::Error>> {
    let (file, text) = import_with_override("pir24-noover", |_| None)?;
    assert!(text.is_none());
    let folders = &file.bottle.base.folders;
    assert_eq!(folders.len(), 1, "{folders:?}");
    assert_eq!(folders[0].path, PathBuf::from("/games/foo"));
    assert!(folders[0].writable);
    assert!(!file.bottle.folders_from_bottles);
    assert!(file.bottle.base.isolate);
    Ok(())
}

#[test]
fn override_over_cap_ignored() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("pir24-cap")?;
    let dir = scratch.0.join("home/.local/share/flatpak/overrides");
    fs::create_dir_all(&dir)?;
    let file = dir.join("com.usebottles.bottles");
    let mut big = b"filesystems=/mnt/games\n".to_vec();
    big.resize(64 * 1024 + 1, b'#');
    fs::write(&file, &big)?;
    assert_eq!(
        pirita_io::bottles_override::read(&scratch.0.join("home")),
        None
    );
    big.truncate(64 * 1024);
    fs::write(&file, &big)?;
    assert!(pirita_io::bottles_override::read(&scratch.0.join("home")).is_some());
    fs::write(&file, [0xff, 0xfe, b'x'])?;
    assert_eq!(
        pirita_io::bottles_override::read(&scratch.0.join("home")),
        None
    );
    fs::remove_file(&file)?;
    assert_eq!(
        pirita_io::bottles_override::read(&scratch.0.join("home")),
        None
    );
    Ok(())
}

#[test]
fn old_manifest_migrates_once() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("pir24-old")?;
    let dirs = pirita_dirs(&scratch);
    let home = scratch.0.join("home");
    let overrides = home.join(".local/share/flatpak/overrides");
    fs::create_dir_all(&overrides)?;
    let games = scratch.0.join("shared/games");
    fs::create_dir_all(&games)?;
    fs::write(
        overrides.join("com.usebottles.bottles"),
        format!("filesystems={};xdg-download\n", games.display()),
    )?;
    let slug = BottleSlug::from_name("Old");
    let dir = dirs.bottles.join("old");
    fs::create_dir_all(&dir)?;
    let mut file = BottleFile::new(Bottle::new("Old"));
    file.programs = vec![program("p", "P", Home::Bottle(slug))];
    store::save(&dir.join(MANIFEST), &file)?;
    // An old manifest: no isolation keys at all.
    let text = fs::read_to_string(dir.join(MANIFEST))?;
    let old: String = text
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !(t.starts_with("isolate") || t.starts_with("network") || t.starts_with("folders"))
        })
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(!old.contains("isolate"), "{old}");
    fs::write(dir.join(MANIFEST), &old)?;
    assert!(store::load(&dir.join(MANIFEST))?.isolation_unset);

    let (first, problems) = Library::load_with_home(&dirs, Some(&home));
    assert!(problems.is_empty(), "{problems:?}");
    let base = &first.entries[0].file.bottle.base;
    assert!(base.isolate && base.network);
    assert_eq!(base.folders.len(), 1);
    assert_eq!(base.folders[0].path, games);
    assert!(first.entries[0].file.bottle.folders_from_bottles);
    let saved = fs::read(dir.join(MANIFEST))?;
    let stamp = fs::metadata(dir.join(MANIFEST))?.modified()?;
    assert!(!store::load(&dir.join(MANIFEST))?.isolation_unset);

    // A different override now must not matter: the file is migrated.
    fs::remove_file(overrides.join("com.usebottles.bottles"))?;
    let (second, _) = Library::load_with_home(&dirs, Some(&home));
    assert_eq!(fs::read(dir.join(MANIFEST))?, saved);
    assert_eq!(fs::metadata(dir.join(MANIFEST))?.modified()?, stamp);
    assert_eq!(second.entries[0].file.bottle.base.folders, base.folders);
    Ok(())
}

// Isolation block, warning plate and folders dialog.

fn folder(path: &str, writable: bool) -> pirita_core::Folder {
    pirita_core::Folder {
        path: PathBuf::from(path),
        writable,
    }
}

fn program_page_texts(file: &BottleFile, program_id: &ProgramId) -> (View, Vec<String>) {
    program_page_with(file, program_id, &Activity::default())
}

fn program_page_with(
    file: &BottleFile,
    program_id: &ProgramId,
    activity: &Activity,
) -> (View, Vec<String>) {
    let library = Library {
        entries: vec![entry(Path::new("/b/juegos"), file.clone())],
    };
    // A missing program gives an empty page, which every assertion then fails.
    let Some(found) = library.program(program_id) else {
        return (
            celestina_ui::view::col(celestina_ui::Key::named("missing")),
            Vec::new(),
        );
    };
    let page = surface_view((1000.0, 1600.0), |cx| {
        program::page(
            cx,
            &PageData {
                program: found,
                activity,
                now: 0,
                advanced_open: false,
                warning: None,
                others: 0,
                renaming: false,
                covers: &Covers::default(),
                content_width: 900.0,
                pad_ready: None,
            },
        )
    });
    let found_texts = all_texts(&page);
    (page, found_texts)
}

#[test]
fn isolation_rows_show_inheritance() {
    let mut p = program(
        "el2",
        "Endless Legend 2",
        Home::Bottle(BottleSlug::from_name("juegos")),
    );
    let mut file = bottle_file("Juegos", vec![p.clone()]);
    file.bottle.base.folders = vec![folder("/mnt/juegos", true)];
    let base = file.bottle.base.clone();

    let rows = program::rows(Section::Isolation, &base, &p, true);
    let ids: Vec<RowId> = rows.iter().map(|r| r.id).collect();
    assert_eq!(ids, [RowId::Isolate, RowId::Network, RowId::Folders]);
    assert!(rows.iter().all(|r| !r.own));
    assert!(
        rows[0].detail.starts_with(copy::LIKE_BOTTLE),
        "{}",
        rows[0].detail
    );
    assert_eq!(rows[1].detail, copy::LIKE_BOTTLE);
    assert_eq!(rows[2].detail, "Como el entorno · /mnt/juegos");

    // Own network off and own folders: both say "Propio" and reset.
    p.settings.network = Setting::Own(false);
    p.settings.folders = vec![folder("/mnt/extra", false)];
    file.programs = vec![p.clone()];
    let rows = program::rows(Section::Isolation, &base, &p, true);
    assert!(rows[1].own && rows[2].own && !rows[0].own);
    assert_eq!(rows[1].detail, "Propio · el entorno la tiene encendida");
    assert_eq!(rows[2].detail, "Propio · /mnt/juegos · /mnt/extra");
    assert_eq!(RowId::Folders.reset_edit(), Some(Edit::Folders(Vec::new())));
    assert_eq!(
        RowId::Network.reset_edit(),
        Some(Edit::Reset(Field::Network))
    );
    assert_eq!(
        program::toggle_edit(RowId::Isolate, true),
        Some(Edit::Toggle(Field::Isolate, false))
    );

    let (page, found) = program_page_texts(&file, &p.id);
    for words in [
        "AISLAMIENTO",
        "Aislar el programa",
        "Red",
        "Carpetas que ve",
        "Cambiar",
    ] {
        assert!(found.contains(&words.to_owned()), "{words}: {found:?}");
    }
    assert_eq!(
        label_in(&page, RowId::Network.reset_key()).as_deref(),
        Some("Volver a como el entorno")
    );
    assert_eq!(label_in(&page, RowId::Isolate.reset_key()), None);

    // A loose program has no bottle to say "como" about.
    let rows = program::rows(Section::Isolation, &base, &p, false);
    assert_eq!(rows[1].detail, "");
}

#[test]
fn isolation_off_shows_warning() {
    let p = program(
        "el2",
        "Endless Legend 2",
        Home::Bottle(BottleSlug::from_name("juegos")),
    );
    let mut file = bottle_file("Juegos", vec![p.clone()]);
    let (_, on) = program_page_texts(&file, &p.id);
    assert!(
        !on.iter().any(|t| t.contains("se lanza sin aislamiento")),
        "{on:?}"
    );
    assert!(!on.contains(&copy::ISOLATE_AGAIN.to_owned()));

    file.programs[0].settings.isolate = Setting::Own(false);
    let (_, off) = program_page_texts(&file, &p.id);
    for words in [
        "Endless Legend 2 se lanza sin aislamiento",
        copy::ISOLATE_OFF_DETAIL,
        copy::ISOLATE_WARNING_BODY,
        "Volver a aislarlo",
    ] {
        assert!(off.contains(&words.to_owned()), "{words}: {off:?}");
    }

    // Off in the bottle: the plate shows too, though the program has nothing own.
    file.programs[0].settings.isolate = Setting::Inherit;
    file.bottle.base.isolate = false;
    let (_, inherited_off) = program_page_texts(&file, &p.id);
    assert!(inherited_off.contains(&copy::ISOLATE_AGAIN.to_owned()));
}

#[test]
fn back_to_isolated_clears_own() {
    let p = program("el2", "El2", Home::Bottle(BottleSlug::from_name("juegos")));
    let mut file = bottle_file("Juegos", vec![p.clone()]);
    file.programs[0].settings.isolate = Setting::Own(false);
    assert!(apply_edit(&mut file, &p.id, Edit::BackToIsolated));
    assert_eq!(file.programs[0].settings.isolate, Setting::Inherit);

    // The bottle itself is off: the program must say yes on its own.
    file.bottle.base.isolate = false;
    assert!(apply_edit(&mut file, &p.id, Edit::BackToIsolated));
    assert_eq!(file.programs[0].settings.isolate, Setting::Own(true));

    // Toggling writes an own value; reset gives it back.
    assert!(apply_edit(
        &mut file,
        &p.id,
        Edit::Toggle(Field::Network, false)
    ));
    assert_eq!(file.programs[0].settings.network, Setting::Own(false));
    assert!(apply_edit(&mut file, &p.id, Edit::Reset(Field::Network)));
    assert_eq!(file.programs[0].settings.network, Setting::Inherit);
    assert!(apply_edit(
        &mut file,
        &p.id,
        Edit::Folders(vec![folder("/mnt/a", true)])
    ));
    assert_eq!(
        file.programs[0].settings.folders,
        vec![folder("/mnt/a", true)]
    );
}

#[test]
fn folders_dialog_lists_bottle_then_own() {
    use super::folders::{self, Dialog, Target};
    let dialog = Dialog::new(
        Target::Program(id("el2")),
        "Endless Legend 2",
        "Juegos",
        vec![folder("/mnt/uno", true), folder("/mnt/dos", false)],
        vec![folder("/home/x/Partidas", false)],
    );
    let view = surface_view((1000.0, 1000.0), |cx| folders::modal(cx, &dialog));
    let found = all_texts(&view);
    let at = |words: &str| {
        let place = found.iter().position(|t| t == words);
        assert!(place.is_some(), "{words}: {found:?}");
        place.unwrap_or(usize::MAX)
    };
    assert!(at("Carpetas que ve Endless Legend 2") < at("DEL ENTORNO JUEGOS"));
    assert!(at("DEL ENTORNO JUEGOS") < at("/mnt/uno"));
    assert!(at("/mnt/uno") < at("/mnt/dos"));
    assert!(at("/mnt/dos") < at("SOLO DE ESTE PROGRAMA"));
    assert!(at("SOLO DE ESTE PROGRAMA") < at("/home/x/Partidas"));
    assert!(at("/home/x/Partidas") < at(copy::FOLDERS_ADD));
    assert!(at(copy::FOLDERS_ADD) < at(copy::FOLDERS_FOOTER));
    assert!(at(copy::FOLDERS_FOOTER) < at("Cancelar"));
    assert!(at("Cancelar") < at("Guardar"));
    assert!(found.contains(&"Solo lectura".to_owned()));
    // Only the program's own folder can go or change mode.
    assert_eq!(
        label_in(&view, folders::remove_key(0)),
        Some(copy::folders_remove(Path::new("/home/x/Partidas")))
    );
    assert_eq!(label_in(&view, folders::remove_key(1)), None);
    assert!(!dialog.changed());

    let mut edited = dialog.clone();
    edited.set_mode(0, true);
    assert!(edited.changed());
    assert_eq!(
        folders::mode_label(edited.own[0].writable),
        "Lectura y escritura"
    );
    edited.remove(0);
    assert!(edited.own.is_empty());

    // A bottle's dialog edits the bottle's folders under the bottle's name.
    let bottle = Dialog::new(
        Target::Bottle(PathBuf::from("/b/juegos")),
        "Juegos",
        "Juegos",
        Vec::new(),
        vec![folder("/mnt/uno", true)],
    );
    let view = surface_view((1000.0, 1000.0), |cx| folders::modal(cx, &bottle));
    let found = all_texts(&view);
    assert!(
        found.contains(&"Carpetas que ven Juegos".to_owned()),
        "{found:?}"
    );
    assert!(found.contains(&"DEL ENTORNO JUEGOS".to_owned()));
    assert!(!found.contains(&"SOLO DE ESTE PROGRAMA".to_owned()));

    // A loose program's dialog edits its own bottle, with nothing inherited.
    let loose = Dialog::new(
        Target::Loose(PathBuf::from("/l/juego")),
        "Juego",
        "Juego",
        Vec::new(),
        vec![folder("/mnt/uno", true)],
    );
    let view = surface_view((1000.0, 1000.0), |cx| folders::modal(cx, &loose));
    let found = all_texts(&view);
    assert!(
        found.contains(&copy::folders_title_program("Juego")),
        "{found:?}"
    );
    assert!(found.contains(&copy::FOLDERS_FOOTER.to_owned()));
    assert!(!found.iter().any(|t| t.starts_with("DEL ENTORNO")));
    assert!(!found.contains(&copy::FOLDERS_ONLY_PROGRAM.to_owned()));
}

#[test]
fn refused_folder_is_named() -> Result<(), Box<dyn std::error::Error>> {
    use super::folders::{self, Dialog, Target};
    use pirita_core::check_folder;
    let scratch = Scratch::new("refused")?;
    let home = scratch.0.join("home");
    let data = scratch.0.join("data");
    let bottles = data.join("bottles");
    let games = scratch.0.join("games");
    for dir in [&home, &bottles, &games, &home.join(".ssh")] {
        fs::create_dir_all(dir)?;
    }
    let mut dialog = Dialog::new(Target::Program(id("a")), "A", "B", Vec::new(), Vec::new());

    dialog.add(&home, check_folder(&home, &home, &data));
    assert_eq!(
        dialog.refused.as_ref().map(|r| r.1.clone()),
        Some(pirita_core::FolderRefusal::Home)
    );
    let view = surface_view((1000.0, 1000.0), |cx| folders::modal(cx, &dialog));
    let found = all_texts(&view);
    assert!(
        found
            .iter()
            .any(|t| t.ends_with("No se puede compartir tu carpeta personal entera.")),
        "{found:?}"
    );

    dialog.add(&bottles, check_folder(&bottles, &home, &data));
    assert_eq!(
        dialog.refused.as_ref().map(|r| r.1.clone()),
        Some(pirita_core::FolderRefusal::PiritaData)
    );
    dialog.add(
        &home.join(".ssh"),
        check_folder(&home.join(".ssh"), &home, &data),
    );
    assert_eq!(
        dialog.refused.as_ref().map(|r| r.1.clone()),
        Some(pirita_core::FolderRefusal::Secret(".ssh"))
    );
    dialog.add(
        &scratch.0.join("nada"),
        check_folder(&scratch.0.join("nada"), &home, &data),
    );
    assert_eq!(
        dialog.refused.as_ref().map(|r| r.1.clone()),
        Some(pirita_core::FolderRefusal::Missing)
    );
    assert!(dialog.own.is_empty());

    // A good folder is added read-write, once, and clears the refusal.
    dialog.add(&games, check_folder(&games, &home, &data));
    dialog.add(&games, check_folder(&games, &home, &data));
    assert!(dialog.refused.is_none());
    assert_eq!(dialog.own.len(), 1);
    assert!(dialog.own[0].writable);
    assert!(dialog.changed());
    Ok(())
}

#[test]
fn bottle_folders_say_from_bottles() {
    let mut file = bottle_file("Juegos", Vec::new());
    file.bottle.base.folders = vec![folder("/mnt/uno", true), folder("/mnt/dos", false)];
    let plain = bottle::folders_detail(&file.bottle);
    assert_eq!(plain, "/mnt/uno · /mnt/dos");

    file.bottle.folders_from_bottles = true;
    let from = bottle::folders_detail(&file.bottle);
    assert_eq!(
        from,
        format!("/mnt/uno · /mnt/dos · {}", copy::FROM_BOTTLES_NOTE)
    );

    let juegos = entry(Path::new("/b/juegos"), file);
    let page = surface_view((1000.0, 1400.0), |cx| {
        bottle::page(
            cx,
            &BottleData {
                empty: library::Empty::NoMatch,
                can_add: true,
                entry: &juegos,
                programs: &[],
                install: None,
                tools_ready: true,
                installing: false,
                covers: &Covers::default(),
                content_width: 900.0,
                pad_ready: None,
                warning: None,
                open_tool: None,
            },
        )
    });
    let found = all_texts(&page);
    for words in [
        "AISLAMIENTO",
        "Aislar los programas",
        "Red",
        "Carpetas que ven",
        from.as_str(),
    ] {
        assert!(found.contains(&words.to_owned()), "{words}: {found:?}");
    }
}

#[test]
fn a_failed_sandbox_shows_its_plate_and_badge_until_the_program_runs() {
    use crate::run::state::Failure;
    let p = program(
        "el2",
        "Endless Legend 2",
        Home::Bottle(BottleSlug::from_name("juegos")),
    );
    let file = bottle_file("Juegos", vec![p.clone()]);
    for failure in [Failure::NoBwrap, Failure::Start, Failure::Bus] {
        let activity = Activity::default().with_failures(BTreeMap::from([(p.id.clone(), failure)]));
        let (_, texts) = program_page_with(&file, &p.id, &activity);
        let title = copy::failure_title("Endless Legend 2", Failure::Start);
        let at = |words: &str| texts.iter().position(|t| t == words);
        assert!(at(&title).is_some(), "{texts:?}");
        assert!(at(&copy::failure_words(failure)).is_some(), "{texts:?}");
        assert!(at(copy::RETRY).is_some(), "{texts:?}");
        // The plate sits above the settings and offers no unisolated run.
        let launch = texts
            .iter()
            .position(|t| t.eq_ignore_ascii_case(copy::LAUNCH));
        assert!(launch.is_some() && at(&title) < launch, "{texts:?}");
        assert!(at(copy::ISOLATE_AGAIN).is_none());
        let card = card_state(&activity, &p.id, 0);
        assert_eq!(card.badge, Some(Badge::Failed));
    }
    // Without a failure there is no plate.
    let (_, texts) = program_page_texts(&file, &p.id);
    assert!(!texts.contains(&copy::failure_title("Endless Legend 2", Failure::Start)));
}

#[test]
fn failures_outlive_a_reread_until_the_program_runs() {
    use crate::run::state::Failure;
    let (a, b) = (id("a"), id("b"));
    let shown = Activity::default().with_failures(BTreeMap::from([(a.clone(), Failure::Start)]));
    // The file was read once: the next read has nothing, the window keeps it.
    let mut next = Activity::default();
    next.carry_failures(&shown);
    assert_eq!(next.failure_of(&a), Some(Failure::Start));
    // A new failure joins; a program now running loses its own.
    let mut later = Activity::new(
        BTreeMap::new(),
        BTreeMap::from([(a.clone(), Live::Running)]),
    )
    .with_failures(BTreeMap::from([(b.clone(), Failure::Bus)]));
    later.carry_failures(&next);
    assert_eq!(later.failure_of(&a), None);
    assert_eq!(later.failure_of(&b), Some(Failure::Bus));
    assert_eq!(card_state(&later, &a, 0).badge, Some(Badge::Running));
    later.clear_failure(&b);
    assert_eq!(later.failure_of(&b), None);
}

#[test]
fn a_scrolled_page_is_as_wide_as_the_pane() {
    use celestina_app::App;
    // The pane centres its child, and the scroll area's own children are
    // all absolute: without a width of its own it came out 0 px wide and
    // the import, runners, components, bottle and program pages were blank.
    let mut window = super::Pirita::new(
        None,
        std::sync::Arc::new(super::state::NoActivity),
        std::ffi::OsString::new(),
    );
    window.page = Page::Import;
    let size = (1200.0, 800.0);
    let view = surface_view(size, |cx| window.view(cx));
    let mut tree = Tree::new(true, &Theme::dark());
    tree.apply(view, Instant::now());
    tree.layout_measured(size, |s, _, _| (7.0 * s.chars().count() as f32, 16.0));
    let width = |name| {
        tree.node_by_key(celestina_ui::Key::named(name))
            .map(|id| tree.rect(id).w)
    };
    let column = width("pirita-pane-column").unwrap_or(0.0);
    let area = width("pirita-page-scroll").unwrap_or(0.0);
    assert!(column > 600.0, "the page column is {column} px wide");
    assert!(
        area >= column,
        "the scroll area is {area} px wide and clips its {column} px page"
    );
}

fn node(view: &View, key: celestina_ui::Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| node(child, key))
}

fn one_tile_grid(name: &str) -> View {
    let library = Library {
        entries: vec![entry(
            Path::new("/b/juegos"),
            bottle_file("Juegos", vec![program("p1", name, Home::Loose)]),
        )],
    };
    let programs = library.programs();
    surface_view((900.0, 700.0), |cx| {
        library::grid(
            cx,
            &GridData {
                shown: &programs,
                activity: &Activity::default(),
                now: 0,
                scroll: &Default::default(),
                viewport_height: 600.0,
                covers: &Covers::default(),
                section: ListSection::Library,
                empty: library::Empty::NoMatch,
                can_add: true,
            },
        )
    })
}

#[test]
fn cover_without_art_shows_only_the_glyph() -> Result<(), String> {
    let grid = one_tile_grid("Uno");
    let cover = node(&grid, celestina_ui::Key::indexed("pirita-tile-cover", 0));
    let cover = cover.ok_or("no cover in the grid")?;
    assert!(all_texts(cover).is_empty(), "{:?}", all_texts(cover));
    assert!(has_node(cover, celestina_ui::Key::named("cover-icon")));
    Ok(())
}

#[test]
fn tile_name_is_cut_to_the_tile() {
    let long = "A game name far too long to fit under its tile";
    let tree = celestina_app::controls::testing::laid_out(one_tile_grid(long), (900.0, 700.0));
    let name = rect_of(&tree, celestina_ui::Key::indexed("pirita-tile-name", 0));
    let tile = rect_of(&tree, library::tile_key(0));
    assert!(name.w <= tile.w + 0.5, "{name:?} {tile:?}");
}

fn bottle_page_view(tools_ready: bool, installing: bool) -> View {
    let mut file = bottle_file("Juegos", Vec::new());
    file.bottle.dependencies = vec![dep("d3dx9")];
    let juegos = entry(Path::new("/b/juegos"), file);
    surface_view((1200.0, 1400.0), |cx| {
        bottle::page(
            cx,
            &BottleData {
                empty: library::Empty::NoMatch,
                can_add: true,
                entry: &juegos,
                programs: &[],
                install: None,
                tools_ready,
                installing,
                covers: &Covers::default(),
                content_width: 900.0,
                pad_ready: None,
                warning: None,
                open_tool: None,
            },
        )
    })
}

#[test]
fn folders_row_is_live() -> Result<(), String> {
    let page = bottle_page_view(true, false);
    let row = node(&page, celestina_ui::Key::named("pirita-bottle-folders-row"))
        .ok_or("no folders row")?;
    assert_eq!(row.opacity, 1.0);
    assert!(!row.interactive && !row.focusable);
    let change = node(row, bottle::folders_key()).ok_or("no change button")?;
    assert!(change.interactive);
    assert!(all_texts(row).contains(&copy::CHANGE.to_owned()));
    Ok(())
}

#[test]
fn deps_action_is_in_the_card() -> Result<(), String> {
    let page = bottle_page_view(true, false);
    assert!(!has_node(
        &page,
        celestina_ui::Key::named("pirita-bottle-deps-head")
    ));
    let card = node(&page, celestina_ui::Key::named("pirita-bottle-deps-card"))
        .ok_or("no dependencies card")?;
    let button = node(card, bottle::deps_button_key()).ok_or("no install button in the card")?;
    assert!(button.interactive);
    let summary =
        node(card, celestina_ui::Key::named("pirita-bottle-installed")).ok_or("no summary row")?;
    assert_eq!(
        all_texts(summary).last().map(String::as_str),
        Some(copy::INSTALL)
    );
    Ok(())
}

#[test]
fn deps_off_says_why() -> Result<(), String> {
    let page = bottle_page_view(false, false);
    let summary =
        node(&page, celestina_ui::Key::named("pirita-bottle-installed")).ok_or("no summary row")?;
    let words = all_texts(summary);
    assert!(
        words.contains(&copy::DEPS_NEED_TOOLS.to_owned()),
        "{words:?}"
    );
    let button = node(summary, bottle::deps_button_key()).ok_or("no install button")?;
    assert!(!button.interactive);
    let busy = bottle_page_view(true, true);
    let words = all_texts(&busy);
    assert!(words.contains(&copy::DEPS_BUSY.to_owned()), "{words:?}");
    Ok(())
}

#[test]
fn nav_uses_the_shared_list() {
    let library = Library {
        entries: vec![entry(
            Path::new("/b/juegos"),
            bottle_file("Juegos", vec![program("p1", "Uno", Home::Loose)]),
        )],
    };
    let items = nav::side_items(&library, &Activity::default());
    let side = surface_view((1200.0, 740.0), |cx| {
        nav::side_list(cx, &items, &Page::Library, 1200.0, true)
    });
    assert!(has_node(&side, celestina_app::nav::root_key("pirita")));
    let found = all_texts(&side);
    for words in ["ENTORNOS", "HERRAMIENTAS", "Juegos"] {
        assert!(found.contains(&words.to_owned()), "{words}: {found:?}");
    }
    assert_eq!(found.last().map(String::as_str), Some(copy::ADD_PROGRAM));
}

#[test]
fn import_button_counts_environments() {
    assert_eq!(copy::import_n(3), "Importar 3 entornos");
    assert_eq!(copy::import_n(1), "Importar 1 entorno");
    let found = copy::found_in_bottles(3);
    assert!(
        found.contains("3 ENTORNOS") && found.ends_with("BOTTLES"),
        "{found}"
    );
}

#[test]
fn bar_title_uses_the_shared_title() -> Result<(), String> {
    use celestina_app::App;
    let window = super::Pirita::new(
        None,
        std::sync::Arc::new(super::state::NoActivity),
        std::ffi::OsString::new(),
    );
    let view = surface_view((1200.0, 800.0), |cx| window.view(cx));
    let bar = node(&view, celestina_ui::Key::named("pirita/band")).ok_or("band")?;
    // The shared heading holds the section's name, keyed by its words.
    let heading = node(bar, celestina_ui::Key::named("pirita-heading")).ok_or("shared heading")?;
    let first = all_texts(heading).first().cloned();
    assert_eq!(first.as_deref(), Some(copy::LIBRARY));
    assert!(!has_node(bar, celestina_ui::Key::named("pirita-bar-title")));
    Ok(())
}

#[test]
fn the_gamepad_is_read_only_while_the_window_would_answer_it() {
    let mut window = super::Pirita::new(
        None,
        std::sync::Arc::new(super::state::NoActivity),
        std::ffi::OsString::new(),
    );
    let playing = Activity::new(
        BTreeMap::new(),
        BTreeMap::from([(id("ck3"), Live::Running)]),
    );
    window.focused = true;
    assert!(window.wants_pad(), "Guide opens the console");
    window.focused = false;
    assert!(!window.wants_pad(), "another window has the keyboard");
    window.console = Some(crate::console::Console::new(
        crate::console::Clock::default(),
    ));
    assert!(window.wants_pad(), "the console answers without the focus");
    window.activity = playing;
    assert!(!window.wants_pad(), "a game being played owns the pad");
}

fn fit_window(page: Page, library: Library) -> super::Pirita {
    let mut window = super::Pirita::new(
        Some(Dirs::under(
            Path::new("/nonexistent/data"),
            Path::new("/nonexistent/state"),
        )),
        std::sync::Arc::new(super::state::NoActivity),
        std::ffi::OsString::new(),
    );
    window.library = library;
    window.page = page;
    window
}

fn fit_tree(window: &super::Pirita, size: (f32, f32), radius: f32) -> Tree {
    use celestina_app::App;
    let mut theme = Theme::dark();
    theme.metrics.radius.window = radius;
    let seed = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = ControlSurface::new().build(&look, &seed, Instant::now(), |cx| window.view(cx));
    let mut tree = Tree::new(true, &theme);
    tree.apply(view, Instant::now());
    tree.layout_measured(size, measure);
    tree
}

fn one_program_library() -> Library {
    Library {
        entries: vec![entry(
            Path::new("/b/juegos"),
            bottle_file("Juegos", vec![program("p1", "Uno", Home::Loose)]),
        )],
    }
}

#[test]
fn page_is_not_wider_than_the_window() {
    let size = (1280.0, 800.0);
    let radius = 32.0;
    let end = |tree: &Tree, name: &str| {
        let rect = rect_of(tree, celestina_ui::Key::named(name));
        rect.x + rect.w
    };
    let library = fit_window(Page::Library, Library::default());
    let tree = fit_tree(&library, size, radius);
    let last = rect_of(&tree, library::console_key());
    assert!(
        last.x + last.w <= size.0 - celestina_app_kit::size::corner_inset(radius) + 0.5,
        "the bar ends at {}",
        last.x + last.w
    );
    for (page, name) in [
        (Page::Library, "pirita-library-band-content"),
        (Page::Import, "pirita-pane-column"),
    ] {
        let window = fit_window(page.clone(), one_program_library());
        let tree = fit_tree(&window, size, radius);
        // The library's tiles hang their padding and ring past the content.
        let hang = match page {
            Page::Library => 6.0 + celestina_tokens::generated::border::FOCUS,
            _ => 0.0,
        };
        let page_end = end(&tree, name) - hang;
        assert!(
            page_end <= size.0 - Theme::dark().metrics.window_margin + 0.5,
            "{page:?}: the page ends at {page_end}"
        );
    }
}

fn fit_library() -> Library {
    Library {
        entries: vec![entry(
            Path::new("/b/juegos"),
            bottle_file(
                "Juegos",
                vec![
                    program("p1", "Uno", Home::Loose),
                    program("p2", "Dos", Home::Loose),
                ],
            ),
        )],
    }
}

fn fit_page_window(page: Page) -> super::Pirita {
    use pirita_core::catalogue::{Family, Kind, RunnerSource};
    let mut window = fit_window(page, fit_library());
    window.runners = vec![RunnerInfo {
        id: RunnerId("proton-cachyos".to_owned()),
        wine: PathBuf::from("/r/proton/bin/wine"),
        family: Family::Wine,
        dir: PathBuf::from("/r/proton"),
        source: RunnerSource::Pirita,
        tag: None,
    }];
    window.catalog.installed = vec![Installed {
        kind: Kind::Dxvk,
        tag: "dxvk-2.4".to_owned(),
        origin: String::new(),
    }];
    window
}

fn fit_dialog_view(window: &super::Pirita, theme: &Theme, size: (f32, f32)) -> View {
    use celestina_app::App;
    let tree = Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: scale_of(theme),
        reduced_motion: true,
    };
    let content = ControlSurface::new().build(&look, &tree, Instant::now(), |cx| {
        window
            .modal(cx)
            .unwrap_or_else(|| celestina_ui::view::col(celestina_ui::Key::named("none")))
    });
    celestina_app::controls::testing::fit::dialog(content, size, theme)
}

#[test]
fn filter_stays_reachable_below_800() {
    use celestina_app::App;
    let window = fit_window(Page::Library, fit_library());
    let bar_has = |width: f32| {
        let view = surface_view((width, 700.0), |cx| window.view(cx));
        label_in(&view, library::filter_menu_key())
    };
    // Area = width - side list: wide keeps the segmented filter, narrow gets the button.
    assert_eq!(bar_has(1400.0), None);
    assert_eq!(bar_has(900.0).as_deref(), Some(copy::FILTER));
    assert_eq!(
        library::filter_options(&Scope::Everything, 0),
        [
            (Filter::All, copy::FILTER_ALL.to_owned()),
            (Filter::Recent, copy::FILTER_RECENT.to_owned()),
            (Filter::MostPlayed, copy::FILTER_MOST_PLAYED.to_owned()),
        ]
    );
    let mut window = window;
    window.set_filter(Filter::Recent);
    assert_eq!(window.filter, Filter::Recent);
}

#[test]
fn every_page_fits() {
    use celestina_app::controls::testing::fit::{check_fit, FitFault, FIT_SIZES};
    let slug = BottleSlug::from_name("Juegos");
    // A page of cards or a grid starts on the title's line; the key is its first column.
    let pages: [(&str, Page, Option<celestina_ui::Key>); 7] = [
        ("library", Page::Library, None),
        ("bottle", Page::Bottle(slug), None),
        ("loose", Page::Loose, None),
        (
            "program",
            Page::Program(id("p1")),
            Some(celestina_ui::Key::indexed("pirita-program-cards-column", 0)),
        ),
        (
            "runners",
            Page::Runners,
            Some(celestina_ui::Key::indexed("pirita-runners-cards-column", 0)),
        ),
        (
            "components",
            Page::Components,
            Some(celestina_ui::Key::indexed(
                "pirita-components-cards-column",
                0,
            )),
        ),
        ("import", Page::Import, None),
    ];
    for (name, page, start) in &pages {
        let window = fit_page_window(page.clone());
        let build = |theme: &Theme, size| fit_view(&window, theme, size);
        let mut faults = check_fit(&build, min_size());
        // A grid with less than one row of covers ends where they end.
        if matches!(*name, "library" | "loose") {
            faults.retain(|f| !matches!(f, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
        }
        assert_eq!(faults, vec![], "{name}");
        if let Some(key) = start {
            for size in FIT_SIZES {
                let tree = fit_tree(&window, size, 32.0);
                let off = starts_at_title(&tree, *key, size.0);
                assert_eq!(off, None, "{name} {size:?}");
            }
        }
    }
}

/// The longest line the "Mando" row can say, on every page that has the row.
#[test]
fn pages_fit_when_the_controller_cannot_apply() {
    use celestina_app::controls::testing::fit::check_fit;
    for page in [
        Page::Program(id("p1")),
        Page::Bottle(BottleSlug::from_name("Juegos")),
    ] {
        let mut window = fit_page_window(page);
        window.pad_ready = Some(false);
        for entry in &mut window.library.entries {
            entry.file.bottle.base.controller = ControllerMode::Xbox;
        }
        let build = |theme: &Theme, size| fit_view(&window, theme, size);
        assert_eq!(check_fit(&build, min_size()), vec![]);
        assert!(
            all_texts(&fit_view(&window, &Theme::dark(), (1280.0, 800.0)))
                .iter()
                .any(|t| t == copy::CONTROLLER_UNAVAILABLE)
        );
    }
}

#[test]
fn every_page_fits_console() {
    use celestina_app::controls::testing::fit::check_fit;
    let mut window = fit_page_window(Page::Library);
    window.console = Some(crate::console::Console::new(Default::default()));
    let build = |theme: &Theme, size| fit_view(&window, theme, size);
    assert_eq!(check_fit(&build, min_size()), vec![]);
}

#[test]
fn the_console_fits_with_a_paused_game_and_a_pad() {
    use celestina_app::controls::testing::fit::check_fit;
    let mut window = fit_page_window(Page::Library);
    let id = window.library.programs()[0].program.id.clone();
    window.activity = Activity::new(
        BTreeMap::new(),
        BTreeMap::from([(id.clone(), Live::Paused)]),
    )
    .with_paused_last(Some(id));
    window.console = Some(crate::console::Console::new(Default::default()));
    window.last_input.note(pirita_io::pad::InputDevice::Pad(
        pirita_io::pad::PadKind::Sony,
    ));
    let build = |theme: &Theme, size| fit_view(&window, theme, size);
    assert_eq!(check_fit(&build, min_size()), vec![]);
}

#[test]
fn the_panel_fits() {
    use celestina_app::controls::testing::fit::check_fit;
    use pirita_console::panel::Warning;
    let mut window = fit_page_window(Page::Library);
    let id = window.library.programs()[0].program.id.clone();
    let name = window.library.programs()[0].program.name.clone();
    window.activity = Activity::new(
        BTreeMap::new(),
        BTreeMap::from([(id.clone(), Live::Paused)]),
    )
    .with_paused_last(Some(id.clone()));
    let runners: Vec<pirita_core::RunnerId> = (0..30)
        .map(|n| pirita_core::RunnerId(format!("Proton-CachyOS 11.0-2026070{n}")))
        .collect();
    for pad in [false, true] {
        for level in ["main", "environment", "runners", "warning", "covers"] {
            let mut console = crate::console::Console::new(Default::default());
            console.offer_runners(runners.clone());
            console.on_key(
                pirita_console::nav::KEY_MENU,
                &window.library,
                &window.activity,
            );
            // Rows: Seguir, Cerrar, Entorno, Runner, Cambiar portada, window.
            let down = match level {
                "environment" => Some(2),
                "runners" => Some(3),
                _ => None,
            };
            if let Some(down) = down {
                for _ in 0..down {
                    console.on_key(0xff54, &window.library, &window.activity);
                }
                console.on_key(0xff0d, &window.library, &window.activity);
            }
            if level == "warning" {
                console.warn_runner(
                    &id,
                    Warning {
                        runner: runners[0].clone(),
                        chosen_wine: "Wine del sistema 10.0".to_owned(),
                        last_wine: "Proton-CachyOS 11".to_owned(),
                        place: "Games".to_owned(),
                        others: 6,
                    },
                );
            }
            if level == "covers" {
                console.start_cover_search(&id, &name);
            }
            window.console = Some(console);
            window.last_input = Default::default();
            if pad {
                window.last_input.note(pirita_io::pad::InputDevice::Pad(
                    pirita_io::pad::PadKind::Sony,
                ));
            }
            let build = |theme: &Theme, size| fit_view(&window, theme, size);
            assert_eq!(check_fit(&build, min_size()), vec![], "{level}, pad {pad}");
        }
    }
}

fn min_size() -> (f32, f32) {
    let min = super::window_options(None, false)
        .min_size
        .unwrap_or_default();
    (min.0 as f32, min.1 as f32)
}

/// The text size a fit check's theme was scaled to.
fn scale_of(theme: &Theme) -> f32 {
    theme.type_scale.body / Theme::dark().type_scale.body
}

fn fit_view(window: &super::Pirita, theme: &Theme, size: (f32, f32)) -> View {
    use celestina_app::App;
    let tree = Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: scale_of(theme),
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx| window.view(cx))
}

#[test]
fn deleting_a_runner_asks_first() {
    use super::runners::{delete_key, Doomed, DELETE_PREFIX};
    use celestina_app_pieces::{cancel_key, confirm_key};
    let mut window = fit_page_window(Page::Runners);
    assert!(window.catalogue_pressed(delete_key(0)));
    let asked = window.catalog.doomed.clone();
    assert!(matches!(asked, Some(Doomed::Runner(_))), "{asked:?}");
    let view = fit_dialog_view(&window, &Theme::dark(), (1280.0, 800.0));
    let found = all_texts(&view);
    assert!(
        found.contains(&copy::delete_question("proton-cachyos")),
        "{found:?}"
    );
    for key in [cancel_key(DELETE_PREFIX), confirm_key(DELETE_PREFIX)] {
        assert!(node_of(&view, key).is_some(), "{key:?}");
    }
}

#[test]
fn every_page_fits_dialogs() {
    use super::folders::{Dialog, Target};
    use super::runners::Doomed;
    use celestina_app::controls::testing::fit::check_fit;
    let mut deps = fit_page_window(Page::Library);
    let mut modal = DepsModal::new(PathBuf::from("/b/juegos"));
    modal.toggle("vcrun2022");
    deps.deps = Some(modal);
    let mut origin_runners = fit_page_window(Page::Runners);
    origin_runners.catalog.origin = Some(super::origin::Modal::new(true));
    let mut origin_components = fit_page_window(Page::Components);
    origin_components.catalog.origin = Some(super::origin::Modal::new(false));
    let mut doomed = fit_page_window(Page::Runners);
    doomed.catalog.doomed = doomed.runners.first().cloned().map(Doomed::Runner);
    let mut folders = fit_page_window(Page::Library);
    folders.folders = Some(Dialog::new(
        Target::Program(id("p1")),
        "Uno",
        "Juegos",
        vec![folder("/mnt/uno", true), folder("/mnt/dos", false)],
        vec![folder("/home/x/Partidas", false)],
    ));
    let mut args = fit_page_window(Page::Program(id("p1")));
    args.args = Some(id("p1"));
    let mut choose = fit_page_window(Page::Library);
    choose.add = Some(AddStage::Choose(Choice::new(
        PathBuf::from("/x/Setup.exe"),
        &fit_library(),
    )));
    let mut installing = fit_page_window(Page::Library);
    installing.add = Some(AddStage::Installing {
        dir: PathBuf::from("/b/juegos"),
        program: id("n"),
        before: Default::default(),
        was_live: false,
    });
    let mut propose = fit_page_window(Page::Library);
    propose.add = Some(AddStage::Propose {
        dir: PathBuf::from("/b/juegos"),
        program: id("n"),
        candidates: vec![Candidate {
            lnk: PathBuf::from("/l/Uno.lnk"),
            name: "Uno".to_owned(),
            windows: "C:\\Uno\\Uno.exe".to_owned(),
            exe: PathBuf::from("/p/Uno/Uno.exe"),
        }],
        scroll: Default::default(),
    });
    let cover_states = cover_dialog_states();
    let mut all: Vec<(String, &super::Pirita)> = vec![
        ("deps".to_owned(), &deps),
        ("origin-runners".to_owned(), &origin_runners),
        ("origin-components".to_owned(), &origin_components),
        ("folders".to_owned(), &folders),
        ("delete".to_owned(), &doomed),
        ("args".to_owned(), &args),
        ("choose".to_owned(), &choose),
        ("installing".to_owned(), &installing),
        ("propose".to_owned(), &propose),
    ];
    all.extend(cover_states.iter().map(|(n, w)| (format!("cover-{n}"), w)));
    for (name, window) in all {
        let build = |theme: &Theme, size| fit_dialog_view(window, theme, size);
        assert_eq!(check_fit(&build, min_size()), vec![], "{name}");
    }
}

fn assert_starts_at_title(window: &super::Pirita, key: celestina_ui::Key) {
    let size = (1280.0, 800.0);
    let tree = fit_tree(window, size, 32.0);
    assert!(tree.node_by_key(key).is_some(), "no node keyed {key:?}");
    assert_eq!(starts_at_title(&tree, key, size.0), None);
}

#[test]
fn runners_start_at_the_title_line() {
    let window = fit_window(Page::Runners, Library::default());
    assert_starts_at_title(
        &window,
        celestina_ui::Key::indexed("pirita-runners-cards-column", 0),
    );
}

#[test]
fn components_start_at_the_title_line() {
    let window = fit_window(Page::Components, Library::default());
    assert_starts_at_title(
        &window,
        celestina_ui::Key::indexed("pirita-components-cards-column", 0),
    );
}

#[test]
fn program_starts_at_the_title_line() {
    let window = fit_window(Page::Program(id("p1")), one_program_library());
    assert_starts_at_title(
        &window,
        celestina_ui::Key::named("pirita-program-header-band-content"),
    );
    assert_starts_at_title(
        &window,
        celestina_ui::Key::indexed("pirita-program-cards-column", 0),
    );
}

#[test]
fn add_origin_is_in_its_card() -> Result<(), String> {
    let window = fit_window(Page::Runners, Library::default());
    let view = surface_view((1280.0, 800.0), |cx| {
        use celestina_app::App;
        window.view(cx)
    });
    assert!(!has_node(
        &view,
        celestina_ui::Key::named("pirita-sources-header")
    ));
    let card =
        node(&view, celestina_ui::Key::named("pirita-sources-card")).ok_or("no origins card")?;
    let last = card.children.last().ok_or("empty origins card")?;
    assert!(
        has_node(last, super::origin::add_key()),
        "the last row lacks the add button"
    );
    assert!(all_texts(last).contains(&copy::ADD_ORIGIN.to_owned()));
    Ok(())
}

#[test]
fn grid_fills_the_row() {
    let programs = (0..12)
        .map(|n| program(&format!("p{n}"), &format!("Juego {n}"), Home::Loose))
        .collect();
    let library = Library {
        entries: vec![entry(
            Path::new("/b/juegos"),
            bottle_file("Juegos", programs),
        )],
    };
    let window = fit_window(Page::Library, library);
    let size = (1600.0, 900.0);
    let tree = fit_tree(&window, size, 32.0);
    let theme = Theme::dark();
    let margin = celestina_app::page::content_end(&theme);
    let content = celestina_app::page::content_width(&theme, size.0);
    let layout = celestina_app_kit::grid::GridLayout {
        min_cell: 160.0,
        max_cell: 220.0,
        gap: 12.0,
        aspect: 2.0 / 3.0,
    };
    let want = layout.cell_size(content).0;
    let first = rect_of(&tree, library::tile_key(0));
    let mut end = 0.0_f32;
    for index in 0..12 {
        // The tile is its cover's cell and the hover fill's padding.
        let mut rect = rect_of(&tree, library::tile_key(index));
        rect.x += 6.0;
        rect.w -= 12.0;
        assert!(
            (rect.w - want).abs() <= 0.5,
            "tile {index} is {} wide, want {want}",
            rect.w
        );
        if (rect.y - first.y).abs() < 0.5 {
            end = end.max(rect.x + rect.w);
        }
    }
    // The cells are whole pixels (`GridLayout::cell_size` floors): the row
    // falls short by less than one pixel per column.
    let shortfall = size.0 - margin - end;
    let columns = layout.columns(content) as f32;
    assert!(
        (0.0..columns).contains(&(shortfall + 0.5)),
        "the row ends at {end}"
    );
}

// ---- PIR-4.4: the cover dialog and the arrival of a cover ----

fn cover_grids(count: u64) -> Vec<pirita_io::steamgriddb::Grid> {
    (1..=count)
        .map(|n| pirita_io::steamgriddb::Grid {
            id: n,
            url: format!("https://cdn2.steamgriddb.com/grid/{n}.png"),
            thumb: format!("https://cdn2.steamgriddb.com/thumb/{n}.png"),
            score: 10 - n as i64,
        })
        .collect()
}

/// A window with the cover dialog of "p1" open in each of its states.
fn cover_dialog_states() -> Vec<(&'static str, super::Pirita)> {
    use super::cover_dialog::{Dialog, Stage};
    let stages = [
        ("searching", Stage::Searching),
        ("choices", Stage::Choices(cover_grids(9))),
        ("none", Stage::Choices(Vec::new())),
        ("no-key", Stage::NoKey),
        ("offline", Stage::Offline),
        ("not-found", Stage::NotFound),
        ("rejected", Stage::Rejected),
    ];
    stages
        .into_iter()
        .map(|(name, stage)| {
            let mut window = fit_page_window(Page::Program(id("p1")));
            let mut dialog = Dialog::new(id("p1"), "Uno");
            dialog.stage = stage;
            window.cover_dialog = Some(dialog);
            (name, window)
        })
        .collect()
}

fn cover_dialog_view(window: &super::Pirita) -> View {
    fit_dialog_view(window, &Theme::dark(), (1280.0, 800.0))
}

fn node_of(view: &View, key: celestina_ui::Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| node_of(child, key))
}

#[test]
fn cover_dialog_is_xwide_with_the_name_prefilled() {
    use celestina_app::App;
    use celestina_app_kit::dialog::DialogSize;
    let (_, window) = cover_dialog_states().remove(0);
    let theme = Theme::dark();
    let content = {
        let tree = Tree::new(true, &theme);
        let look = SurfaceLook {
            theme: &theme,
            size: (1280.0, 800.0),
            text_scale: 1.0,
            reduced_motion: true,
        };
        ControlSurface::new().build(&look, &tree, Instant::now(), |cx| {
            window
                .modal(cx)
                .unwrap_or_else(|| celestina_ui::view::col(celestina_ui::Key::named("none")))
        })
    };
    assert_eq!(DialogSize::unwrap(content.clone()).0, DialogSize::XWide);
    let found = all_texts(&content);
    assert!(found.contains(&copy::cover_title("Uno")), "{found:?}");
    assert_eq!(
        window.cover_dialog.as_ref().map(|d| d.term.as_str()),
        Some("Uno")
    );
}

#[test]
fn cover_dialog_states_show_their_copy() {
    use super::cover_dialog::{file_key, remove_key};
    let expected: [(&str, Vec<String>); 7] = [
        ("searching", vec![copy::COVER_SEARCHING.to_owned()]),
        ("choices", vec![copy::cover_count(9)]),
        (
            "none",
            vec![
                copy::cover_none_title("Uno"),
                copy::COVER_NOT_FOUND_BODY.to_owned(),
            ],
        ),
        (
            "no-key",
            vec![
                copy::COVER_NO_KEY_TITLE.to_owned(),
                copy::COVER_NO_KEY_BODY.to_owned(),
            ],
        ),
        (
            "offline",
            vec![
                copy::COVER_OFFLINE_TITLE.to_owned(),
                copy::COVER_OFFLINE_BODY.to_owned(),
                copy::RETRY.to_owned(),
            ],
        ),
        (
            "not-found",
            vec![
                copy::cover_none_title("Uno"),
                copy::COVER_NOT_FOUND_BODY.to_owned(),
            ],
        ),
        ("rejected", vec![copy::COVER_REJECTED.to_owned()]),
    ];
    for (name, window) in cover_dialog_states() {
        let view = cover_dialog_view(&window);
        let found = all_texts(&view);
        let wanted = expected.iter().find(|(n, _)| *n == name);
        assert!(wanted.is_some(), "{name} has no expected copy");
        for text in wanted.iter().flat_map(|(_, texts)| texts) {
            assert!(found.contains(text), "{name}: {text:?} not in {found:?}");
        }
        assert!(
            found.contains(&copy::COVER_CHOOSE_FILE.to_owned()),
            "{name}"
        );
        for key in [file_key(), remove_key()] {
            let enabled = node_of(&view, key).is_some_and(|node| node.interactive);
            assert!(enabled, "{name}: {key:?} is missing or disabled");
        }
    }
}

#[test]
fn cover_dialog_use_this_is_disabled_until_a_choice() {
    use super::cover_dialog::use_key;
    let (_, mut window) = cover_dialog_states().remove(1);
    let enabled = |window: &super::Pirita| {
        node_of(&cover_dialog_view(window), use_key()).is_some_and(|n| n.interactive)
    };
    assert!(!enabled(&window));
    if let Some(dialog) = window.cover_dialog.as_mut() {
        dialog.chosen = Some(2);
    }
    assert!(enabled(&window));
    assert_eq!(
        window
            .cover_dialog
            .as_ref()
            .and_then(|d| d.chosen_grid())
            .map(|g| g.id),
        Some(3)
    );
}

#[test]
fn cover_remove_marks_chosen_so_the_search_leaves_it_empty() {
    use pirita_core::CoverOrigin;
    let mut file = bottle_file("Juegos", vec![program("p1", "Uno", Home::Loose)]);
    if let Some(p) = file.programs.first_mut() {
        p.cover = Some(PathBuf::from("/art/p1.png"));
        p.cover_origin = Some(CoverOrigin::SteamGridDb { grid: 4 });
    }
    assert!(apply_edit(
        &mut file,
        &id("p1"),
        Edit::Cover(None, CoverOrigin::Chosen)
    ));
    assert_eq!(file.programs[0].cover, None);
    assert_eq!(file.programs[0].cover_origin, Some(CoverOrigin::Chosen));
    assert!(pirita_io::covers::wanted(&file.programs).is_empty());
}

#[test]
fn cover_arrives_without_moving_the_name() {
    use super::covers::Art;
    use celestina_app::pictures::{Decoded, Loader};
    let mut with_cover = program("p1", "Uno", Home::Loose);
    with_cover.cover = Some(PathBuf::from("/art/p1.png"));
    let library = Library {
        entries: vec![entry(
            Path::new("/b/juegos"),
            bottle_file("Juegos", vec![with_cover]),
        )],
    };
    let programs = library.programs();
    let covers = Covers::with_loader(Loader::with_decode(1, |_, size| {
        Some(Decoded {
            rgba: vec![255; (size.0 * size.1 * 4) as usize],
            size,
        })
    }));
    let grid = || {
        surface_view((900.0, 700.0), |cx| {
            library::grid(
                cx,
                &GridData {
                    shown: &programs,
                    activity: &Activity::default(),
                    now: 0,
                    scroll: &Default::default(),
                    viewport_height: 600.0,
                    covers: &covers,
                    section: ListSection::Library,
                    empty: library::Empty::NoMatch,
                    can_add: true,
                },
            )
        })
    };
    let handle = |size| {
        Some(celestina_app::controls::ImageHandle {
            id: celestina_paint::PixmapId(3),
            size,
        })
    };
    let name_key = celestina_ui::Key::indexed("pirita-tile-name", 0);
    let picture_key = celestina_ui::Key::named("cover-picture");
    // The placeholder first, then the decoded picture, which fades in once.
    let placeholder = grid();
    assert!(node_of(&placeholder, picture_key).is_none());
    let until = Instant::now() + std::time::Duration::from_secs(5);
    // A view that keeps asking keeps its slot alive while the decode runs.
    let settle = || {
        while Instant::now() < until {
            let _ = grid();
            covers.images_with(|_, size| handle(size), |_| {});
            if !covers.decoding() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    settle();
    covers.replaced(&id("p1"));
    let _ = grid();
    settle();
    let arrived = grid();
    let picture = node_of(&arrived, picture_key);
    assert!(
        picture.is_some_and(|p| p.fades_in && !p.at_once),
        "fades in over the plate"
    );
    assert_eq!(
        laid_out_of(placeholder, name_key),
        laid_out_of(arrived, name_key)
    );
    // Drawn once the fade is over, the same picture enters at once.
    let steady = surface_view((400.0, 400.0), |_| {
        super::ui::cover(
            celestina_ui::Key::named("c"),
            (149.0, 224.0),
            Theme::dark().metrics.radius.md,
            1.0,
            handle((149, 224)).map(Art::Cover),
        )
    });
    assert!(node_of(&steady, picture_key).is_some_and(|n| n.at_once));
}

fn laid_out_of(view: View, key: celestina_ui::Key) -> celestina_paint::Rect {
    let tree = celestina_app::controls::testing::laid_out(view, (900.0, 700.0));
    rect_of(&tree, key)
}

// ---- PIR-4 review fixes: what a cover result may do ----

fn cover_window_with_jobs() -> (
    super::Pirita,
    std::sync::mpsc::Receiver<pirita_io::covers::CoverJob>,
) {
    let (sender, receiver) = std::sync::mpsc::channel();
    let mut window = fit_page_window(Page::Program(id("p1")));
    window.cover_jobs = Some(sender);
    (window, receiver)
}

fn open_dialog(window: &mut super::Pirita) {
    window.cover_dialog = Some(super::cover_dialog::Dialog::new(id("p1"), "Uno"));
    window.cover_search_start("Uno".to_owned());
}

fn p1_cover(window: &super::Pirita) -> (Option<PathBuf>, Option<pirita_core::CoverOrigin>) {
    window.library.program(&id("p1")).map_or((None, None), |p| {
        (p.program.cover.clone(), p.program.cover_origin)
    })
}

fn found(auto: bool) -> pirita_io::covers::CoverResult {
    pirita_io::covers::CoverResult::Found {
        program: id("p1"),
        path: PathBuf::from("/art/p1.png"),
        grid: 3,
        auto,
    }
}

#[test]
fn removing_a_cover_tells_the_worker_to_forget_the_program() {
    use pirita_io::covers::CoverJob;
    let (mut window, jobs) = cover_window_with_jobs();
    open_dialog(&mut window);
    window.cover_remove(&id("p1"));
    let sent: Vec<CoverJob> = jobs.try_iter().collect();
    assert!(
        sent.contains(&CoverJob::Forget { program: id("p1") }),
        "{sent:?}"
    );
}

#[test]
fn an_automatic_cover_never_replaces_an_emptied_one() {
    let (mut window, _jobs) = cover_window_with_jobs();
    window.cover_remove(&id("p1"));
    assert!(!window.cover_arrived(found(true)));
    assert_eq!(
        p1_cover(&window),
        (None, Some(pirita_core::CoverOrigin::Chosen))
    );
}

#[test]
fn an_automatic_cover_never_replaces_an_existing_one() {
    let (mut window, _jobs) = cover_window_with_jobs();
    window.cover_arrived(found(false));
    let mut other = found(true);
    if let pirita_io::covers::CoverResult::Found { path, .. } = &mut other {
        *path = PathBuf::from("/art/auto.png");
    }
    window.cover_arrived(other);
    assert_eq!(p1_cover(&window).0, Some(PathBuf::from("/art/p1.png")));
}

#[test]
fn an_automatic_result_neither_closes_the_dialog_nor_shows_an_error() {
    use pirita_io::covers::CoverResult;
    use pirita_io::steamgriddb::SgdbError;
    let (mut window, _jobs) = cover_window_with_jobs();
    open_dialog(&mut window);
    let refused = window.cover_arrived(CoverResult::Failed {
        program: id("p1"),
        error: SgdbError::TooLarge,
        auto: true,
    });
    assert!(!refused, "no error notice for an automatic failure");
    assert!(window.cover_dialog.is_some());
    assert_eq!(
        window.cover_dialog.as_ref().map(|d| d.stage.clone()),
        Some(super::cover_dialog::Stage::Searching)
    );
    window.cover_arrived(found(true));
    assert!(window.cover_dialog.is_some(), "the dialog stays open");
}

#[test]
fn a_late_answer_of_an_older_search_is_dropped() -> Result<(), String> {
    use super::cover_dialog::Stage;
    use pirita_io::covers::CoverResult;
    let (mut window, _jobs) = cover_window_with_jobs();
    open_dialog(&mut window);
    let first = window.cover_dialog.as_ref().map_or(0, |d| d.seq);
    window.cover_arrived(CoverResult::Choices {
        program: id("p1"),
        grids: cover_grids(5),
        seq: first,
    });
    if let Some(dialog) = window.cover_dialog.as_mut() {
        dialog.chosen = Some(2);
    }
    window.cover_search_start("Dos".to_owned());
    let second = window.cover_dialog.as_ref().map_or(0, |d| d.seq);
    assert_ne!(first, second);
    // The first search's last answers arrive after the second began.
    window.cover_arrived(CoverResult::Choices {
        program: id("p1"),
        grids: cover_grids(5),
        seq: first,
    });
    window.cover_arrived(CoverResult::Thumb {
        program: id("p1"),
        grid: 1,
        path: PathBuf::from("/t/1.png"),
        seq: first,
    });
    let dialog = window.cover_dialog.as_ref().ok_or("no dialog")?;
    assert_eq!(dialog.stage, Stage::Searching);
    assert!(dialog.thumbs.is_empty());
    // The second's answer lands, and nothing is picked in it.
    window.cover_arrived(CoverResult::Choices {
        program: id("p1"),
        grids: cover_grids(7),
        seq: second,
    });
    let dialog = window.cover_dialog.as_ref().ok_or("no dialog")?;
    assert_eq!(dialog.stage, Stage::Choices(cover_grids(7)));
    assert_eq!(dialog.chosen, None);
    Ok(())
}

#[test]
fn a_choices_answer_clears_the_pick() {
    use pirita_io::covers::CoverResult;
    let (mut window, _jobs) = cover_window_with_jobs();
    open_dialog(&mut window);
    let seq = window.cover_dialog.as_ref().map_or(0, |d| d.seq);
    if let Some(dialog) = window.cover_dialog.as_mut() {
        dialog.chosen = Some(2);
    }
    window.cover_arrived(CoverResult::Choices {
        program: id("p1"),
        grids: cover_grids(5),
        seq,
    });
    assert_eq!(window.cover_dialog.as_ref().and_then(|d| d.chosen), None);
}

#[test]
fn each_thumbnail_has_a_name_and_says_when_it_is_picked() {
    use super::cover_dialog::thumb_key;
    let (_, mut window) = cover_dialog_states().remove(1);
    let label = |window: &super::Pirita, index: usize| {
        node_of(&cover_dialog_view(window), thumb_key(index))
            .and_then(|n| n.label.as_ref().map(|l| l.as_str().to_owned()))
    };
    assert_eq!(
        label(&window, 2),
        Some(copy::cover_thumb_label(3, 9, false))
    );
    if let Some(dialog) = window.cover_dialog.as_mut() {
        dialog.chosen = Some(2);
    }
    assert_eq!(label(&window, 2), Some(copy::cover_thumb_label(3, 9, true)));
    assert_eq!(
        label(&window, 1),
        Some(copy::cover_thumb_label(2, 9, false))
    );
}

#[test]
fn the_console_follows_the_text_size() {
    let mut window = fit_page_window(Page::Library);
    window.console = Some(crate::console::Console::new(Default::default()));
    let title = |scale: f64| {
        let theme = Theme::dark().scaled(scale);
        let view = fit_view(&window, &theme, (1920.0, 1080.0));
        let node = node_of(&view, celestina_ui::Key::named("console-title"));
        match node.map(|node| &node.kind) {
            Some(celestina_ui::ViewKind::Text { style, .. }) => style.size,
            _ => 0.0,
        }
    };
    let plain = title(1.0);
    assert!(plain > 0.0);
    assert!(
        (title(1.3) - plain * 1.3).abs() < 1.0,
        "{} {plain}",
        title(1.3)
    );
}

#[test]
fn a_hidden_search_stops_filtering() {
    let mut window = super::Pirita::new(
        None,
        std::sync::Arc::new(super::state::NoActivity),
        std::ffi::OsString::new(),
    );
    window.search_open = true;
    window.query = "halo".to_owned();
    assert!(window.hide_search());
    assert!(window.query.is_empty());
    assert!(!window.search_open);
    // A word typed in the field the wide bar always shows goes too.
    window.query = "halo".to_owned();
    assert!(window.hide_search());
    assert!(window.query.is_empty());
    assert!(!window.hide_search());
}

#[test]
fn program_rows_show_a_48_px_icon() {
    let file = bottle_file("Juegos", vec![program("p1", "Uno", Home::Loose)]);
    let juegos = entry(Path::new("/b/juegos"), file);
    let programs = [ProgramRef {
        entry: &juegos,
        program: &juegos.file.programs[0],
    }];
    let view = surface_view((1200.0, 1400.0), |cx| {
        bottle::page(
            cx,
            &BottleData {
                empty: library::Empty::NoMatch,
                can_add: true,
                entry: &juegos,
                programs: &programs,
                install: None,
                tools_ready: true,
                installing: false,
                covers: &Covers::default(),
                content_width: 900.0,
                pad_ready: None,
                warning: None,
                open_tool: None,
            },
        )
    });
    let tree = celestina_app::controls::testing::laid_out(view, (1200.0, 1400.0));
    let cover = rect_of(&tree, celestina_ui::Key::indexed("pirita-bottle-thumb", 0));
    assert_eq!((cover.w, cover.h), (48.0, 48.0));
    let row = rect_of(&tree, bottle::program_row_key(0));
    assert_eq!(row.h, 64.0);
    let play = rect_of(&tree, bottle::program_play_key(0));
    // The tool button is the bar's height: 36 in a window.
    let side = Theme::dark().control.capsule_height;
    assert_eq!((play.w, play.h), (side, side));
}

#[test]
fn an_exe_icon_grows_with_its_cover() {
    use super::covers::{icon_draw_side, icon_side, Art};
    assert_eq!(icon_side((48.0, 72.0)), 48.0 * 0.66);
    assert!(icon_side((160.0, 240.0)) > 100.0);
    assert!(icon_side((220.0, 330.0)) > icon_side((160.0, 240.0)));
    // A small source is drawn at twice its size at most.
    assert_eq!(icon_draw_side((220.0, 330.0), (32, 32), 1.0), 64.0);
    assert_eq!(
        icon_draw_side((48.0, 72.0), (256, 256), 1.0),
        icon_side((48.0, 72.0))
    );
    let handle = celestina_app::controls::ImageHandle {
        id: celestina_paint::PixmapId(4),
        size: (256, 256),
    };
    let size = (160.0, 240.0);
    let draw = |picture| {
        let view = surface_view((400.0, 400.0), |_| {
            super::ui::cover(
                celestina_ui::Key::named("c"),
                size,
                Theme::dark().metrics.radius.md,
                1.0,
                picture,
            )
        });
        celestina_app::controls::testing::laid_out(view, (400.0, 400.0))
    };
    let side = icon_side(size);
    let icon = rect_of(
        &draw(Some(Art::Icon(handle))),
        celestina_ui::Key::named("cover-exe-icon"),
    );
    assert!((icon.w - side).abs() < 1.0 && (icon.h - side).abs() < 1.0);
    let glyph = rect_of(&draw(None), celestina_ui::Key::named("cover-icon"));
    assert!((glyph.w - side).abs() < 1.0);
}

#[test]
fn import_actions_sit_under_the_cards() {
    let view = surface_view((1200.0, 1400.0), |cx| {
        super::import::page(cx, &super::import::ImportState::default(), None, 900.0)
    });
    let tree = celestina_app::controls::testing::laid_out(view, (1200.0, 1400.0));
    let cards = rect_of(&tree, celestina_ui::Key::named("pirita-import-cards"));
    let actions = rect_of(&tree, celestina_ui::Key::named("pirita-import-actions"));
    assert!(
        actions.y >= cards.y + cards.h,
        "{actions:?} under {cards:?}"
    );
    assert_eq!(actions.x, cards.x);
    assert_eq!(actions.w, 900.0);
}

#[test]
fn the_title_stays_whole_at_720_by_folding_the_search() -> Result<(), String> {
    use celestina_app::App;
    let window = super::Pirita::new(
        None,
        std::sync::Arc::new(super::state::NoActivity),
        std::ffi::OsString::new(),
    );
    let size = (720.0, 600.0);
    let view = surface_view(size, |cx| window.view(cx));
    assert!(has_node(
        &view,
        celestina_app_pieces::search_button_key(nav::PREFIX)
    ));
    let tree = celestina_app::controls::testing::laid_out(view, size);
    let title = celestina_ui::Key::named(&format!("pirita-heading-title-{}", copy::LIBRARY));
    let rect = rect_of(&tree, title);
    // The test measure gives 7 px a character.
    let wanted = 7.0 * copy::LIBRARY.chars().count() as f32;
    assert!(rect.w + 0.5 >= wanted, "{} < {wanted}", rect.w);
    Ok(())
}

fn bottle_page_window(name: &str, programs: Vec<Program>) -> super::Pirita {
    fit_window(
        Page::Bottle(BottleSlug::from_name(name)),
        Library {
            entries: vec![entry(Path::new("/b/largo"), bottle_file(name, programs))],
        },
    )
}

#[test]
fn a_long_bottle_name_leaves_the_bar_controls_whole() {
    let name = "Juegos de estrategia y simulacion antiguos";
    let window = bottle_page_window(name, vec![program("p1", "Uno", Home::Loose)]);
    let wide = fit_tree(&window, (1600.0, 800.0), 32.0);
    let side = Theme::dark().control.capsule_height;
    let keys = [
        bottle::add_key(),
        bottle::install_program_key(),
        bottle::more_key(),
    ];
    for width in [720.0, 800.0] {
        let size = (width, 600.0);
        let tree = fit_tree(&window, size, 32.0);
        for key in keys {
            let rect = rect_of(&tree, key);
            assert_eq!(rect.w, rect_of(&wide, key).w, "{width}: {key:?}");
            assert_eq!(rect.h, side, "{width}: {key:?}");
            assert!(rect.x + rect.w <= width, "{width}: {rect:?}");
        }
        let gear = rect_of(&tree, bottle::more_key());
        assert_eq!(gear.w, side, "{width}: the gear is a circle");
    }
}

#[test]
fn a_long_program_title_leaves_the_cover_and_the_play_button_whole() {
    let title = "Un titulo larguisimo ".repeat(5);
    let window = bottle_page_window("Juegos", vec![program("p1", &title, Home::Loose)]);
    let side = Theme::dark().control.capsule_height;
    let size = (720.0, 600.0);
    let tree = fit_tree(&window, size, 32.0);
    let cover = rect_of(&tree, celestina_ui::Key::indexed("pirita-bottle-thumb", 0));
    assert_eq!((cover.w, cover.h), (bottle::ICON_SIDE, bottle::ICON_SIDE));
    let play = rect_of(&tree, bottle::program_play_key(0));
    assert_eq!((play.w, play.h), (side, side));
}

#[test]
fn the_bars_icon_buttons_are_as_tall_as_their_neighbours() {
    let side = Theme::dark().control.capsule_height;
    let window = fit_window(Page::Library, fit_library());
    let tree = fit_tree(&window, (1600.0, 800.0), 32.0);
    for key in [library::add_key(), library::console_key()] {
        let rect = rect_of(&tree, key);
        assert_eq!((rect.w, rect.h), (side, side), "{key:?}");
    }
    let tree = fit_tree(&window, (900.0, 800.0), 32.0);
    let rect = rect_of(&tree, library::filter_menu_key());
    assert_eq!((rect.w, rect.h), (side, side));
    let program = fit_window(Page::Program(id("p1")), fit_library());
    let tree = fit_tree(&program, (1200.0, 800.0), 32.0);
    let back = rect_of(&tree, super::back_key());
    assert_eq!((back.w, back.h), (side, side));
}

#[test]
fn the_bar_keeps_the_width_its_controls_measure() {
    let size = (4000.0, 800.0);
    for with_filter in [true, false] {
        let controls = surface_view(size, |cx| {
            celestina_ui::view::row(celestina_ui::Key::named("probe")).children(
                library::bar_controls(
                    cx,
                    &library::filter_options(&Scope::Everything, 2),
                    Filter::All,
                    with_filter,
                ),
            )
        });
        let keys: Vec<_> = controls.children.iter().map(|c| c.key).collect();
        let bounds: Vec<f32> = controls
            .children
            .iter()
            .map(super::ui::width_bound)
            .collect();
        let tree = celestina_app::controls::testing::laid_out(controls, size);
        for (key, bound) in keys.into_iter().zip(bounds) {
            let measured = rect_of(&tree, key).w;
            assert!(bound + 0.5 >= measured, "{key:?}: {bound} < {measured}");
        }
    }
}

#[test]
fn many_proposals_scroll_inside_the_smallest_window() {
    use celestina_app::controls::testing::fit::check_fit;
    let mut window = fit_page_window(Page::Library);
    window.add = Some(AddStage::Propose {
        dir: PathBuf::from("/b/juegos"),
        program: id("n"),
        candidates: (0..14)
            .map(|n| Candidate {
                lnk: PathBuf::from(format!("/l/{n}.lnk")),
                name: format!("Programa {n}"),
                windows: format!("C:\\P{n}\\P{n}.exe"),
                exe: PathBuf::from(format!("/p/{n}/P.exe")),
            })
            .collect(),
        scroll: Default::default(),
    });
    let build = |theme: &Theme, size| fit_dialog_view(&window, theme, size);
    assert_eq!(check_fit(&build, min_size()), vec![]);
}

#[test]
fn the_dependency_list_keeps_to_the_height_of_its_rows() {
    let size = (1280.0, 4000.0);
    let mut window = fit_page_window(Page::Library);
    let mut modal = DepsModal::new(PathBuf::from("/b/juegos"));
    modal.verbs = Some(
        (0..12)
            .map(|n| Verb {
                name: format!("verbo{n}"),
                title: format!("Verbo {n}"),
                category: "dlls".into(),
            })
            .collect(),
    );
    window.deps = Some(modal);
    let view = fit_dialog_view(&window, &Theme::dark(), size);
    let tree = celestina_app::controls::testing::laid_out(view, size);
    let list = rect_of(&tree, deps::list_key());
    let first = rect_of(&tree, deps::verb_key(0));
    assert!(
        list.h + 0.5 >= 7.0 * first.h,
        "7 rows of {} fit in {}",
        first.h,
        list.h
    );
}

#[test]
fn the_bottle_page_lists_every_program() {
    let home = Home::Bottle(BottleSlug::from_name("Juegos"));
    let programs: Vec<Program> = (0..9)
        .map(|n| program(&format!("p{n}"), &format!("Game {n}"), home.clone()))
        .collect();
    let juegos = entry(Path::new("/b/juegos"), bottle_file("Juegos", programs));
    let refs: Vec<ProgramRef<'_>> = juegos
        .file
        .programs
        .iter()
        .map(|program| ProgramRef {
            entry: &juegos,
            program,
        })
        .collect();
    let page = surface_view((1200.0, 1400.0), |cx| {
        bottle::page(
            cx,
            &BottleData {
                empty: library::Empty::NoMatch,
                can_add: true,
                entry: &juegos,
                programs: &refs,
                install: None,
                tools_ready: true,
                installing: false,
                covers: &Covers::default(),
                content_width: 900.0,
                pad_ready: None,
                warning: None,
                open_tool: None,
            },
        )
    });
    let texts = all_texts(&page);
    for n in 0..9 {
        assert!(texts.contains(&format!("Game {n}")), "Game {n}: {texts:?}");
    }
}

#[test]
fn a_typed_name_is_trimmed_and_bounded() {
    use super::environments::clean_name;
    assert_eq!(clean_name("  Juegos  "), "Juegos");
    assert_eq!(clean_name(&"a".repeat(200)).chars().count(), 64);
    assert!(clean_name("   ").is_empty());
}

#[test]
fn bottles_that_share_no_program_are_all_offered() {
    use pirita_io::bottles_sync::Source;
    let id = |text: &str| ProgramId(text.to_owned());
    let source = |name: &str, program: &str| Source {
        name: name.to_owned(),
        dir: Path::new("/bottles").join(name),
        programs: vec![id(program)],
    };
    let sources = || vec![source("Gaming", "a"), source("Office", "b")];
    let names = |found: Vec<super::bring::Candidate>| -> Vec<String> {
        found.into_iter().map(|c| c.source.name).collect()
    };
    assert_eq!(
        names(super::bring::candidates(&[id("a")], sources())),
        ["Gaming"]
    );
    assert_eq!(
        names(super::bring::candidates(&[id("z")], sources())),
        ["Gaming", "Office"]
    );
}

/// Every dialog of the environment and runner management, in each state.
#[test]
fn every_management_dialog_fits() {
    use super::{bring, entries_dialog, environments, runners::Doomed};
    use celestina_app::controls::testing::fit::check_fit;
    use pirita_io::bottles_sync::{Source, SyncReport};

    let dir = PathBuf::from("/b/juegos");
    let long = "An environment name far too long to fit on one line of it".to_owned();
    let candidate = |name: &str, shared| bring::Candidate {
        source: Source {
            name: name.to_owned(),
            dir: PathBuf::from("/bottles").join(name),
            programs: Vec::new(),
        },
        shared,
    };
    let mut all: Vec<(String, super::Pirita)> = Vec::new();
    let mut add = |name: &str, edit: &dyn Fn(&mut super::Pirita)| {
        let mut window = fit_page_window(Page::Library);
        edit(&mut window);
        all.push((name.to_owned(), window));
    };
    add("runner-in-use", &|w| {
        let used = w.runners.iter().find(|r| r.id.0 == "proton-cachyos");
        w.catalog.doomed = used.or(w.runners.first()).cloned().map(Doomed::Runner);
        w.catalog.replacement = w.runners.last().map(|r| r.id.clone());
    });
    for (name, table) in [("env", Table::Env), ("dll", Table::Dll)] {
        let owner = dir.clone();
        add(name, &move |w| {
            for entry in &mut w.library.entries {
                let base = &mut entry.file.bottle.base;
                for n in 0..12 {
                    let value = "a long value ".repeat(8);
                    base.env.insert(format!("VARIABLE_{n}"), value.clone());
                    base.dll_overrides.insert(format!("d3d{n}"), value);
                }
            }
            w.entries = Some(entries_dialog::State {
                owner: entries_dialog::Owner::Bottle(owner.clone()),
                table,
                error: Some(pirita_core::EntryError::NoName),
                scroll: Default::default(),
            });
        });
    }
    add("new", &|w| {
        w.environment = Some(environments::Dialog::New {
            runner: w.runners.first().map(|r| r.id.clone()),
            creating: true,
        });
    });
    add("rename", &|w| {
        w.environment = Some(environments::Dialog::Rename {
            dir: dir.clone(),
            name: long.clone(),
        });
    });
    for (name, running) in [("delete", None), ("delete-running", Some(long.clone()))] {
        add(name, &|w| {
            w.environment = Some(environments::Dialog::Delete {
                dir: dir.clone(),
                name: long.clone(),
                programs: (0..14).map(|n| format!("{long} {n}")).collect(),
                size: Some(40_000_000_000),
                running: running.clone(),
                scroll: Default::default(),
            });
        });
    }
    let steps = [
        ("looking", bring::Step::Looking),
        ("working", bring::Step::Working),
        ("failed", bring::Step::Failed(None)),
        (
            "done",
            bring::Step::Done {
                from: long.clone(),
                report: SyncReport {
                    copied: 42,
                    kept_newer: 3,
                },
                backup: PathBuf::from("/home/x/.local/share/pirita/copias/juegos-bottles-1"),
            },
        ),
        (
            "choose",
            bring::Step::Choose {
                candidates: (0..9)
                    .map(|n| candidate(&format!("{long} {n}"), n))
                    .collect(),
                selected: Some(1),
                warning: Some(long.clone()),
            },
        ),
        (
            "none",
            bring::Step::Choose {
                candidates: Vec::new(),
                selected: None,
                warning: None,
            },
        ),
    ];
    for (name, step) in steps {
        add(&format!("bring-{name}"), &|w| {
            w.bring = Some(bring::State {
                dir: dir.clone(),
                name: long.clone(),
                step: step.clone(),
                scroll: Default::default(),
            });
        });
    }
    for (name, window) in &all {
        let build = |theme: &Theme, size| fit_dialog_view(window, theme, size);
        assert_eq!(check_fit(&build, min_size()), vec![], "{name}");
    }
}

#[test]
fn the_bottle_page_fits_with_its_warning() -> Result<(), Box<dyn std::error::Error>> {
    use celestina_app::controls::testing::fit::check_fit;
    let mut window = fit_page_window(Page::Bottle(BottleSlug::from_name("Juegos")));
    window.bottle_warning = Some((
        PathBuf::from("/b/juegos"),
        Downgrade {
            chosen: RunnerId("wine-ge".to_owned()),
            chosen_wine: WineVersion::parse("wine-8.0")?,
            last_wine: WineVersion::parse("wine-10.0")?,
        },
    ));
    let build = |theme: &Theme, size| fit_view(&window, theme, size);
    assert_eq!(check_fit(&build, min_size()), vec![]);
    Ok(())
}

#[test]
fn a_held_folder_is_not_claimed_twice() {
    let jobs = super::jobs::Jobs::default();
    let folders = [PathBuf::from("/b/juegos")];
    let first = jobs.claim(&folders);
    assert!(first.is_some() && jobs.holds(&folders[0]));
    assert!(jobs.claim(&folders).is_none());
    drop(first);
    assert!(!jobs.holds(&folders[0]));
}

#[test]
fn a_steam_suffix_still_finds_steams_runner() {
    use pirita_core::catalogue::{find_runner, RunnerSource};
    let list = [(RunnerId("GE-1".to_owned()), RunnerSource::Steam)];
    let found =
        |wanted: &str| find_runner(&list, &RunnerId(wanted.to_owned()), |r| (&r.0, r.1)).is_some();
    assert!(found("GE-1") && found("GE-1 (Steam)"));
    assert!(!found("GE-2 (Steam)"));
}

#[test]
fn a_tile_pads_its_cover_and_words_inside_the_hover_fill() {
    let file = bottle_file("Juegos", vec![program("p1", "Factorio", Home::Loose)]);
    let library = Library {
        entries: vec![entry(Path::new("/b/juegos"), file)],
    };
    let programs = library.programs();
    let grid = || {
        surface_view((900.0, 700.0), |cx| {
            library::grid(
                cx,
                &GridData {
                    shown: &programs,
                    activity: &Activity::default(),
                    now: 0,
                    scroll: &Default::default(),
                    viewport_height: 600.0,
                    covers: &Covers::default(),
                    section: ListSection::Library,
                    empty: library::Empty::NoMatch,
                    can_add: true,
                },
            )
        })
    };
    let tile = laid_out_of(grid(), library::tile_key(0));
    let cover = laid_out_of(grid(), celestina_ui::Key::indexed("pirita-tile-cover", 0));
    let name = laid_out_of(grid(), celestina_ui::Key::indexed("pirita-tile-name", 0));
    assert_eq!(cover.x - tile.x, 6.0);
    assert_eq!(cover.y - tile.y, 6.0);
    assert!(name.x - tile.x >= 6.0, "{name:?} {tile:?}");
}

#[test]
fn the_tray_menu_names_the_live_games_and_the_button_needs_a_tray() {
    let mut window = fit_window(Page::Library, fit_library());
    assert_eq!(window.tray_menu(), None);
    let _ = window.tray.visibility.games(Default::default(), true);
    window.activity = Activity::new(
        BTreeMap::new(),
        BTreeMap::from([(id("p1"), Live::Paused), (id("p2"), Live::Running)]),
    );
    let _ = window
        .tray
        .visibility
        .games([id("p1"), id("p2")].into(), true);
    let games = window.tray_menu().map(|menu| menu.games);
    assert_eq!(
        games,
        Some(vec![
            crate::copy::tray_game("Uno", true),
            crate::copy::tray_game("Dos", false),
        ])
    );
    let tree = fit_tree(&window, (1600.0, 800.0), 32.0);
    let button = rect_of(&tree, super::hide_key());
    assert_eq!((button.w, button.h), (button.h, button.w));
}

#[test]
fn a_game_still_opening_does_not_hide_the_window() {
    use super::tray::shown_games;
    use pirita_core::activity::Live;
    let live = |states: &[(&str, Live)]| {
        states
            .iter()
            .map(|(name, state)| (ProgramId((*name).to_owned()), *state))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    // Only opening: nothing moves, whatever ran before.
    assert_eq!(shown_games(&live(&[("a", Live::Starting)])), None);
    let shown = shown_games(&live(&[("a", Live::Running), ("b", Live::Starting)]));
    assert_eq!(shown.map(|ids| ids.len()), Some(1));
    // All ended: the window hears it.
    assert_eq!(shown_games(&live(&[])), Some(Default::default()));
}

// Native Linux programs

fn native_window(page: Page, exe: &str, isolate: bool) -> super::Pirita {
    let mut run = program("n1", "Minecraft Launcher", Home::Loose);
    run.native = true;
    run.exe = PathBuf::from(exe);
    let mut file = bottle_file("Minecraft Launcher", vec![run]);
    file.loose = true;
    file.bottle.base.isolate = isolate;
    let library = Library {
        entries: vec![entry(Path::new("/l/minecraft"), file)],
    };
    let mut window = fit_page_window(page);
    window.library = library;
    window
}

fn words_of(view: &View, found: &mut Vec<String>) {
    if let celestina_ui::ViewKind::Text { text, .. } = &view.kind {
        found.push(text.clone());
    }
    view.children
        .iter()
        .for_each(|child| words_of(child, found));
}

fn page_words(window: &super::Pirita) -> Vec<String> {
    let mut found = Vec::new();
    words_of(
        &fit_view(window, &Theme::dark(), (1280.0, 900.0)),
        &mut found,
    );
    found
}

fn has(words: &[String], wanted: &str) -> bool {
    words.iter().any(|word| word == wanted)
}

#[test]
fn a_native_page_offers_only_what_a_linux_process_uses() {
    let window = native_window(Page::Program(id("n1")), "/j/run.sh", false);
    let words = page_words(&window);
    assert!(words.iter().any(|w| w.starts_with(copy::NATIVE_PROGRAM)));
    for shown in [
        copy::ROW_EXE,
        copy::ROW_ARGS,
        copy::ROW_GAMESCOPE,
        copy::ROW_GPU,
        copy::ROW_ISOLATE_PROGRAM,
        copy::ISOLATE_OFF_DETAIL,
    ] {
        assert!(has(&words, shown), "{shown}");
    }
    for hidden in [
        copy::ROW_RUNNER,
        copy::ROW_WAYLAND,
        copy::ROW_FRAME_LIMIT,
        copy::ROW_NETWORK,
        copy::ROW_FOLDERS_PROGRAM,
        copy::ADVANCED,
        copy::ISOLATE_AGAIN,
    ] {
        assert!(!has(&words, hidden), "{hidden}");
    }
    let isolated = page_words(&native_window(Page::Program(id("n1")), "/j/run.sh", true));
    for shown in [
        copy::ROW_NETWORK,
        copy::ROW_FOLDERS_PROGRAM,
        copy::ISOLATE_ON_NATIVE_DETAIL,
        copy::NO_FOLDERS_NATIVE,
    ] {
        assert!(has(&isolated, shown), "{shown}");
    }
    assert_eq!(
        program::more_of_program(false, true, false),
        [More::ChangeCover, More::Hide, More::Remove]
    );
}

#[test]
fn a_native_file_is_added_without_a_runner_or_a_place() {
    let mut window = native_window(Page::Library, "/j/run.sh", false);
    window.add = Some(AddStage::Choose(Choice::native(
        PathBuf::from("/j/Juego.AppImage"),
        pirita_io::native::FileKind::Elf,
    )));
    let mut found = Vec::new();
    words_of(
        &fit_dialog_view(&window, &Theme::dark(), (1280.0, 900.0)),
        &mut found,
    );
    assert!(has(&found, copy::NATIVE_APPIMAGE) && has(&found, copy::NATIVE_HOW));
    assert!(!has(&found, copy::ADD_INSTALLER) && !has(&found, copy::ADD_WHERE));
}

#[test]
fn native_screens_fit() {
    use celestina_app::controls::testing::fit::{check_fit, FitFault};
    let mut windows = Vec::new();
    for isolate in [false, true] {
        windows.push(native_window(Page::Program(id("n1")), "/j/run.sh", isolate));
    }
    let mut denied = native_window(Page::Program(id("n1")), "/j/run.sh", false);
    denied
        .activity
        .set_failure(&id("n1"), crate::run::state::Failure::NotExecutable);
    let words = page_words(&denied);
    assert!(has(&words, copy::NOT_EXECUTABLE));
    assert!(has(&words, &copy::not_executable_words("run.sh")));
    windows.push(denied);
    // The library with its "Linux" badge on a tile.
    let mut grid = fit_page_window(Page::Library);
    grid.library.entries[0].file.programs[0].native = true;
    assert!(has(&page_words(&grid), copy::LINUX_BADGE));
    windows.push(grid);
    for window in &windows {
        let build = |theme: &Theme, size| fit_view(window, theme, size);
        let mut faults = check_fit(&build, min_size());
        // A grid with less than one row of covers ends where they end.
        if window.page == Page::Library {
            faults.retain(|f| !matches!(f, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
        }
        assert_eq!(faults, vec![]);
    }
    let mut adding = native_window(Page::Library, "/j/run.sh", false);
    adding.add = Some(AddStage::Choose(Choice::native(
        PathBuf::from("/home/toni/Juegos/minecraft/Minecraft Launcher.sh"),
        pirita_io::native::FileKind::Script,
    )));
    let build = |theme: &Theme, size| fit_dialog_view(&adding, theme, size);
    assert_eq!(check_fit(&build, min_size()), vec![]);
}

#[test]
fn a_native_program_is_kept_out_of_wines_counts() {
    let window = native_window(Page::Library, "/j/run.sh", false);
    assert!(pirita_io::runners::usage_of(&window.library).is_empty());
}

#[test]
fn the_controller_menu_inherits_names_the_environment_and_marks_the_current() {
    let entries = program::controller_entries(true, ControllerMode::Turmalina, None);
    let shown: Vec<_> = entries
        .iter()
        .map(|e| (e.label, e.detail.as_str(), e.current))
        .collect();
    assert_eq!(
        shown,
        vec![
            (
                copy::LIKE_BOTTLE,
                copy::controller_inherited(copy::CONTROLLER_TURMALINA).as_str(),
                true
            ),
            (
                copy::CONTROLLER_TURMALINA,
                copy::CONTROLLER_TURMALINA_DETAIL,
                false
            ),
            (copy::CONTROLLER_XBOX, copy::CONTROLLER_XBOX_DETAIL, false),
            (
                copy::CONTROLLER_DUALSENSE,
                copy::CONTROLLER_DUALSENSE_DETAIL,
                false
            ),
        ]
    );
    let own =
        program::controller_entries(true, ControllerMode::Turmalina, Some(ControllerMode::Xbox));
    assert_eq!(
        own.iter()
            .filter(|e| e.current)
            .map(|e| e.choice)
            .collect::<Vec<_>>(),
        vec![Some(ControllerMode::Xbox)]
    );
    // An environment or a loose program has nothing to inherit.
    let alone = program::controller_entries(false, ControllerMode::DualSense, None);
    assert_eq!(alone.len(), 3);
    assert_eq!(
        alone
            .iter()
            .filter(|e| e.current)
            .map(|e| e.choice)
            .collect::<Vec<_>>(),
        vec![Some(ControllerMode::DualSense)]
    );
}

#[test]
fn the_controller_row_says_what_is_own_and_when_it_cannot_apply() {
    let base = pirita_core::BaseSettings::default();
    let mut owned = program("a", "a", Home::Bottle(BottleSlug::from_name("Juegos")));
    owned.settings.controller = Setting::Own(ControllerMode::Xbox);
    let detail = |rows: &[program::SettingRow]| {
        rows.iter()
            .filter(|r| r.id == RowId::Controller)
            .map(|r| r.detail.clone())
            .collect::<String>()
    };
    let mut rows = program::rows(Section::Launch, &base, &owned, true);
    let shown: Vec<_> = rows
        .iter()
        .filter(|r| r.id == RowId::Controller)
        .map(|r| (r.title, r.control.clone()))
        .collect();
    assert_eq!(
        shown,
        vec![(
            copy::ROW_CONTROLLER,
            program::Control::Menu(copy::CONTROLLER_XBOX.to_owned())
        )]
    );
    assert_eq!(detail(&rows), copy::CONTROLLER_OWN_DETAIL);
    program::mark_unavailable(&mut rows, None);
    program::mark_unavailable(&mut rows, Some(true));
    assert_eq!(detail(&rows), copy::CONTROLLER_OWN_DETAIL);
    program::mark_unavailable(&mut rows, Some(false));
    assert_eq!(detail(&rows), copy::CONTROLLER_UNAVAILABLE);
    // Nothing to say about a mode that changes nothing.
    let mut plain = program::rows(
        Section::Launch,
        &base,
        &program("b", "b", Home::Bottle(BottleSlug::from_name("Juegos"))),
        true,
    );
    program::mark_unavailable(&mut plain, Some(false));
    assert_eq!(detail(&plain), copy::LIKE_BOTTLE);
    assert_eq!(
        RowId::Controller.reset_edit(),
        Some(Edit::Reset(Field::Controller))
    );
}

fn script_bottle() -> (BottleFile, Program) {
    let p = program(
        "el2",
        "Endless Legend 2",
        Home::Bottle(BottleSlug::from_name("juegos")),
    );
    let mut file = bottle_file("Juegos", vec![p.clone()]);
    file.bottle.base.pre_script = Some(PathBuf::from("/home/toni/Scripts/montar-disco.sh"));
    (file, p)
}

#[test]
fn script_rows_show_the_path_or_none_and_reset_to_the_bottle() {
    let (mut file, mut p) = script_bottle();
    let base = file.bottle.base.clone();
    let rows = program::rows(Section::Scripts, &base, &p, true);
    assert_eq!(
        rows[0].detail,
        format!("{} · /home/toni/Scripts/montar-disco.sh", copy::LIKE_BOTTLE)
    );
    assert_eq!(rows[0].control, Control::File(true));
    assert_eq!(
        rows[1].detail,
        format!("{} · {}", copy::LIKE_BOTTLE, copy::NONE)
    );
    assert_eq!(rows[1].control, Control::File(false));
    let bottle_rows = bottle::setting_rows(Section::Scripts, &base);
    assert_eq!(bottle_rows[1].detail, copy::NONE);

    // "Quitar" on the program: its own, none, though the bottle has one.
    p.settings.pre_script = Setting::Own(None);
    let rows = program::rows(Section::Scripts, &base, &p, true);
    assert!(rows[0].own);
    assert_eq!(rows[0].control, Control::File(false));
    assert_eq!(rows[0].detail, format!("{} · {}", copy::OWN, copy::NONE));
    file.programs = vec![p.clone()];
    let reset = RowId::PreScript.reset_edit();
    assert_eq!(reset, Some(Edit::Reset(Field::PreScript)));
    assert!(apply_edit(&mut file, &p.id, Edit::Reset(Field::PreScript)));
    let back = file.programs[0].clone();
    assert_eq!(
        program::rows(Section::Scripts, &base, &back, true)[0].control,
        Control::File(true)
    );

    let (page, words) = program_page_texts(&file, &p.id);
    for shown in [
        copy::SCRIPTS_CARD,
        copy::ROW_PRE_SCRIPT,
        copy::ROW_POST_SCRIPT,
        copy::CHOOSE_FILE,
        copy::REMOVE_SCRIPT,
    ] {
        assert!(
            words.iter().any(|w| w.eq_ignore_ascii_case(shown)),
            "{shown}: {words:?}"
        );
    }
    assert!(has_node(&page, RowId::PreScript.remove_key()));
    assert!(!has_node(&page, RowId::PostScript.remove_key()));
    assert_eq!(
        RowId::removed_by(RowId::PreScript.remove_key()),
        Some(RowId::PreScript)
    );
}

#[test]
fn the_failure_card_offers_what_its_moment_allows() {
    use crate::run::state::Failure;
    let (file, p) = script_bottle();
    let shown = |failure| {
        let activity = Activity::default().with_failures(BTreeMap::from([(p.id.clone(), failure)]));
        let (page, words) = program_page_with(&file, &p.id, &activity);
        let badge = card_state(&activity, &p.id, 0).badge;
        (page, words, badge)
    };
    for fault in [ScriptFault::Exit(1), ScriptFault::Writable] {
        let failure = Failure::Script(ScriptMoment::Before, fault);
        let (page, words, badge) = shown(failure);
        assert!(words.contains(&copy::failure_title("Endless Legend 2", failure)));
        assert!(words.contains(&copy::script_failure_words("montar-disco.sh", failure)));
        assert!(has_node(&page, program::skip_script_key()));
        assert!(!has_node(&page, program::retry_key()));
        assert_eq!(badge, Some(Badge::Failed));
    }
    for fault in [ScriptFault::Exit(1), ScriptFault::Writable] {
        let failure = Failure::Script(ScriptMoment::After, fault);
        let (page, words, badge) = shown(failure);
        assert!(words.contains(&copy::failure_title("Endless Legend 2", failure)));
        assert!(!has_node(&page, program::skip_script_key()));
        assert!(!has_node(&page, program::retry_key()));
        assert_eq!(badge, None);
        let said = pirita_console::copy::not_opened(failure);
        assert!(!said.starts_with("No se"), "{said}");
    }
}

#[test]
fn the_watch_hears_an_after_script_that_fails_once_the_game_is_over() {
    use crate::run::state::Failure;
    struct Left(Activity);
    impl ActivitySource for Left {
        fn read(&self) -> Activity {
            self.0.clone()
        }
    }
    let seen = BTreeMap::new();
    let mut failed = BTreeMap::new();
    let quiet = Left(Activity::default());
    assert!(!super::tray::unseen(&quiet, &seen, &mut failed));
    let failure = Failure::Script(ScriptMoment::After, ScriptFault::Exit(1));
    let left = Left(Activity::default().with_failures(BTreeMap::from([(id("el2"), failure)])));
    assert!(super::tray::unseen(&left, &seen, &mut failed));
    assert!(!super::tray::unseen(&left, &seen, &mut failed));
}

#[test]
fn script_cards_and_their_failures_fit() {
    use celestina_app::controls::testing::fit::check_fit;
    let long = PathBuf::from(
        "/home/toni/Scripts/juegos de siempre/con una carpeta larga/montar-el-disco-externo.sh",
    );
    let failures = [
        None,
        Some((ScriptMoment::Before, ScriptFault::Exit(1))),
        Some((ScriptMoment::Before, ScriptFault::Writable)),
        Some((ScriptMoment::After, ScriptFault::TimedOut)),
    ];
    for page in [
        Page::Program(id("p1")),
        Page::Bottle(BottleSlug::from_name("Juegos")),
    ] {
        for failure in failures {
            let mut window = fit_page_window(page.clone());
            for entry in &mut window.library.entries {
                entry.file.bottle.base.pre_script = Some(long.clone());
                entry.file.bottle.base.post_script = Some(long.clone());
                for program in &mut entry.file.programs {
                    program.settings.post_script = Setting::Own(Some(long.clone()));
                }
            }
            if let Some((moment, fault)) = failure {
                let failure = crate::run::state::Failure::Script(moment, fault);
                window.activity.set_failure(&id("p1"), failure);
            }
            let build = |theme: &Theme, size| fit_view(&window, theme, size);
            assert_eq!(
                check_fit(&build, min_size()),
                vec![],
                "{page:?} {failure:?}"
            );
        }
    }
}

#[test]
fn a_running_game_does_not_take_the_add_dialog_away() {
    let mut window = fit_page_window(Page::Library);
    window.add = Some(AddStage::Choose(Choice::new(
        PathBuf::from("/x/Juego.exe"),
        &fit_library(),
    )));
    window.installer_progress();
    assert!(matches!(window.add, Some(AddStage::Choose(_))));
}

#[test]
fn a_file_picked_on_a_bottle_page_goes_there_without_asking() {
    use pirita_io::native::FileKind;
    let bottle = fit_library().bottles()[0].file.bottle.slug.clone();
    for installer in [false, true] {
        let file = PathBuf::from("/x/Setup.exe");
        let choice = Choice::here(file, FileKind::Windows, bottle.clone(), installer);
        assert_eq!(choice.dest, Dest::Bottle(bottle.clone()));
        assert_eq!(
            choice.installer, installer,
            "the button decides, not the name"
        );
    }
    let native = Choice::here(PathBuf::from("/x/a.sh"), FileKind::Script, bottle, false);
    assert_eq!(native.dest, Dest::Loose);
    assert!(native.native.is_some());
}

// ---- Program rows and renaming ----

fn decoding_covers() -> Covers {
    Covers::with_loader(celestina_app::pictures::Loader::with_decode(
        1,
        |_, size| {
            Some(celestina_app::pictures::Decoded {
                rgba: vec![255; (size.0 * size.1 * 4) as usize],
                size,
            })
        },
    ))
}

/// Takes pictures until the loader has nothing left to decode.
fn settle_covers(covers: &Covers) -> Result<(), Box<dyn std::error::Error>> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        covers.images_with(
            |_, size| {
                Some(celestina_app::controls::ImageHandle {
                    id: celestina_paint::PixmapId(7),
                    size,
                })
            },
            |_| {},
        );
        if !covers.decoding() {
            return Ok(());
        }
        if std::time::Instant::now() > until {
            return Err("the covers never decoded".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A bottle page with one program that has a cover, one that has none, after
/// the loader decoded what the first frame asked for.
fn art_row_window(covers: &Covers) -> Result<View, Box<dyn std::error::Error>> {
    let mut with_cover = program("p1", "Uno", Home::Loose);
    with_cover.cover = Some(PathBuf::from("/c/uno.png"));
    let file = bottle_file(
        "Juegos",
        vec![with_cover, program("p2", "Dos", Home::Loose)],
    );
    let juegos = entry(Path::new("/b/juegos"), file);
    let programs: Vec<ProgramRef<'_>> = juegos
        .file
        .programs
        .iter()
        .map(|program| ProgramRef {
            entry: &juegos,
            program,
        })
        .collect();
    let draw = || {
        surface_view((1200.0, 1400.0), |cx| {
            bottle::page(
                cx,
                &BottleData {
                    empty: library::Empty::NoMatch,
                    can_add: true,
                    entry: &juegos,
                    programs: &programs,
                    install: None,
                    tools_ready: true,
                    installing: false,
                    covers,
                    content_width: 900.0,
                    pad_ready: None,
                    warning: None,
                    open_tool: None,
                },
            )
        })
    };
    let _ = draw();
    settle_covers(covers)?;
    Ok(draw())
}

#[test]
fn a_row_shows_the_icon_and_the_cover_behind_it() -> Result<(), Box<dyn std::error::Error>> {
    let covers = decoding_covers();
    let tree =
        celestina_app::controls::testing::laid_out(art_row_window(&covers)?, (1200.0, 1400.0));
    let row = rect_of(&tree, bottle::program_row_key(0));
    assert_eq!(row.h, bottle::ROW_HEIGHT);
    // The thumbnail is the icon's square, not a cover.
    let icon = rect_of(&tree, celestina_ui::Key::indexed("pirita-bottle-thumb", 0));
    assert_eq!((icon.w, icon.h), (bottle::ICON_SIDE, bottle::ICON_SIDE));
    // The cover reaches past the whole row, which clips it.
    let art = rect_of(&tree, bottle::program_art_key(0));
    assert!(art.x < row.x && art.y < row.y, "{art:?} {row:?}");
    assert!(art.x + art.w > row.x + row.w && art.y + art.h > row.y + row.h);
    assert!(tree
        .node_by_key(bottle::program_row_key(0))
        .is_some_and(|n| tree.clips(n)));
    assert!(tree.node_by_key(bottle::program_art_key(1)).is_none());
    // The row's backdrop is the row and its bleed, no more; the veil is the row.
    let bleed = bottle::ART_BLEED;
    let whole = (
        row.x - bleed,
        row.y - bleed,
        row.w + 2.0 * bleed,
        row.h + 2.0 * bleed,
    );
    assert_eq!((art.x, art.y, art.w, art.h), whole);
    let veil = rect_of(&tree, celestina_ui::Key::indexed("pirita-bottle-veil", 0));
    assert_eq!(
        (veil.x, veil.y, veil.w, veil.h),
        (row.x, row.y, row.w, row.h)
    );
    // The cover's middle is the row's.
    let picture = rect_of(&tree, bottle::program_art_picture_key(0));
    assert_eq!(picture.w, art.w);
    assert!(picture.h > art.h, "{picture:?}");
    let off = (picture.y + picture.h / 2.0) - (row.y + row.h / 2.0);
    assert!(off.abs() <= 1.0, "{picture:?} {row:?}");
    Ok(())
}

fn renaming_window() -> super::Pirita {
    let mut window = fit_window(Page::Program(id("p1")), fit_library());
    window.dirs = None;
    window
}

fn name_of(window: &super::Pirita) -> String {
    window
        .library
        .program(&id("p1"))
        .map(|p| p.program.name.clone())
        .unwrap_or_default()
}

#[test]
fn renaming_saves_a_name_and_ignores_an_empty_one() {
    let mut window = renaming_window();
    assert_eq!(window.rename_begin().as_deref(), Some("Uno"));
    for empty in ["", "   "] {
        assert!(!window.rename_submit(empty));
        assert!(window.renaming.is_some());
        assert_eq!(name_of(&window), "Uno");
    }
    assert!(window.rename_submit("  Nekopara Works  "));
    assert!(window.renaming.is_none());
    assert_eq!(name_of(&window), "Nekopara Works");
    // Cancelling drops what was typed: nothing is saved without a submit.
    assert!(window.rename_begin().is_some());
    window.renaming = None;
    assert!(!window.rename_submit("Otro"));
    assert_eq!(name_of(&window), "Nekopara Works");
}

#[test]
fn a_click_in_a_field_that_saves_on_enter_saves_nothing() {
    use celestina_app::UiEvent;
    for field in [
        program::rename_field_key(),
        program::args_field_key(),
        entries_dialog::field_key(),
        cover_dialog::field_key(),
        environments::name_key(),
    ] {
        assert!(!super::presses(&UiEvent::Click(field)), "{field:?}");
        assert!(super::presses(&UiEvent::Activate(field)), "{field:?}");
    }
    assert!(super::presses(&UiEvent::Click(program::rename_save_key())));
}

#[test]
fn renaming_again_keeps_what_was_typed() {
    let mut window = renaming_window();
    assert!(window.rename_begin().is_some());
    assert_eq!(window.rename_begin(), None);
    assert!(window.renaming.is_some());
}

#[test]
fn f2_renames() {
    assert!(super::shortcuts()
        .iter()
        .any(|s| s.id == super::SHORTCUT_RENAME && s.keysym == 0xffbf && !s.ctrl && !s.alt));
}

#[test]
fn the_name_is_a_field_only_while_renaming() {
    let mut window = renaming_window();
    let size = (1200.0, 800.0);
    let tree = fit_tree(&window, size, 32.0);
    assert!(tree.node_by_key(program::rename_key()).is_some());
    assert!(tree.node_by_key(program::rename_field_key()).is_none());
    window.rename_begin();
    let tree = fit_tree(&window, size, 32.0);
    for key in [
        program::rename_field_key(),
        program::rename_save_key(),
        program::rename_cancel_key(),
    ] {
        assert!(tree.node_by_key(key).is_some(), "{key:?}");
    }
    let cover = rect_of(&tree, celestina_ui::Key::named("pirita-program-cover"));
    assert_eq!((cover.w, cover.h), program::COVER_SIZE);
}

#[test]
fn the_program_page_fits_with_a_long_name() {
    use celestina_app::controls::testing::fit::check_fit;
    let long = "Un titulo larguisimo ".repeat(5);
    for renaming in [false, true] {
        let mut window = fit_page_window(Page::Program(id("p1")));
        for entry in &mut window.library.entries {
            for program in &mut entry.file.programs {
                program.name = long.clone();
            }
        }
        if renaming {
            window.rename_begin();
        }
        let build = |theme: &Theme, size| fit_view(&window, theme, size);
        assert_eq!(check_fit(&build, min_size()), vec![], "renaming {renaming}");
    }
}

#[test]
fn a_bottle_with_covers_behind_its_rows_fits() -> Result<(), Box<dyn std::error::Error>> {
    use celestina_app::controls::testing::fit::check_fit;
    let mut window = fit_page_window(Page::Bottle(BottleSlug::from_name("Juegos")));
    for entry in &mut window.library.entries {
        for program in &mut entry.file.programs {
            program.cover = Some(PathBuf::from("/c/cover.png"));
        }
    }
    window.covers = decoding_covers();
    let size = (1200.0, 800.0);
    let _ = fit_view(&window, &Theme::dark(), size);
    settle_covers(&window.covers)?;
    let tree = fit_tree(&window, size, 32.0);
    assert!(tree.node_by_key(bottle::program_art_key(0)).is_some());
    let build = |theme: &Theme, size| fit_view(&window, theme, size);
    assert_eq!(check_fit(&build, min_size()), vec![]);
    Ok(())
}

/// An environment and a loose program, each with one visible and one hidden.
fn hidden_library() -> Library {
    let mut out = program("h1", "Oculto", Home::Loose);
    out.hidden_in = ListSection::ALL.into();
    let mut loose_out = program("h2", "Guardado", Home::Loose);
    loose_out.hidden_in = ListSection::ALL.into();
    let mut loose_shown = bottle_file("Suelto", vec![program("p9", "Nueve", Home::Loose)]);
    loose_shown.loose = true;
    let mut loose_hidden = bottle_file("Aparte", vec![loose_out]);
    loose_hidden.loose = true;
    Library {
        entries: vec![
            entry(
                Path::new("/b/juegos"),
                bottle_file("Juegos", vec![program("p1", "Uno", Home::Loose), out]),
            ),
            entry(Path::new("/l/nueve"), loose_shown),
            entry(Path::new("/l/guardado"), loose_hidden),
        ],
    }
}

fn names(window: &super::Pirita) -> Vec<String> {
    window
        .listed()
        .iter()
        .map(|p| p.program.name.clone())
        .collect()
}

fn juegos() -> Page {
    Page::Bottle(BottleSlug::from_name("Juegos"))
}

#[test]
fn a_hidden_program_leaves_every_list_and_its_count() {
    for (page, shown, hidden) in [
        (
            Page::Library,
            vec!["Nueve", "Uno"],
            vec!["Guardado", "Oculto"],
        ),
        (Page::Loose, vec!["Nueve"], vec!["Guardado"]),
        (juegos(), vec!["Uno"], vec!["Oculto"]),
    ] {
        let mut window = fit_window(page.clone(), hidden_library());
        assert_eq!(names(&window), shown, "{page:?}");
        // The search does not find it either.
        window.query = "ocul".to_owned();
        if page == Page::Library {
            assert!(names(&window).is_empty());
        }
        window.query.clear();
        window.set_filter(Filter::Hidden);
        assert_eq!(names(&window), hidden, "{page:?}");
    }
    let counts: Vec<Option<usize>> = nav::side_items(&hidden_library(), &Activity::default())
        .iter()
        .filter_map(|item| match item {
            SideItem::Page { count, .. } => Some(*count),
            _ => None,
        })
        .collect();
    assert_eq!(counts, [None, Some(1), Some(1), None, None]);
}

#[test]
fn a_hidden_game_that_lives_stays_in_its_lists() {
    for state in [Live::Starting, Live::Running, Live::Paused] {
        let mut window = fit_window(juegos(), hidden_library());
        window.activity = Activity::new(BTreeMap::new(), BTreeMap::from([(id("h1"), state)]));
        assert_eq!(names(&window), ["Uno", "Oculto"], "{state:?}");
        window.page = Page::Library;
        assert!(names(&window).contains(&"Oculto".to_owned()));
    }
}

#[test]
fn the_hidden_filter_is_offered_only_with_hidden_ones_and_falls_back() {
    let labels = |window: &super::Pirita| -> Vec<String> {
        window
            .filters()
            .into_iter()
            .map(|(_, label)| label)
            .collect()
    };
    let mut window = fit_window(juegos(), fit_library());
    assert!(labels(&window).is_empty(), "no control on a plain page");
    window.library = hidden_library();
    assert_eq!(labels(&window), ["Todos", "Ocultos (1)"]);
    window.page = Page::Library;
    assert_eq!(
        labels(&window).last().map(String::as_str),
        Some("Ocultos (2)")
    );
    window.page = juegos();
    window.set_filter(Filter::Hidden);
    window.loaded = true;
    window.settle_hidden();
    assert_eq!(window.filter_on(&juegos()), Filter::Hidden);
    // Another list keeps its own filter.
    assert_eq!(window.filter_on(&Page::Library), Filter::All);
    apply_edit(
        &mut window.library.entries[0].file,
        &id("h1"),
        Edit::Hidden(ListSection::Own, false),
    );
    window.settle_hidden();
    assert_eq!(window.filter_on(&juegos()), Filter::All);
    // Hiding another does not jump back to the hidden view.
    apply_edit(
        &mut window.library.entries[0].file,
        &id("h1"),
        Edit::Hidden(ListSection::Own, true),
    );
    assert_eq!(window.filter_on(&juegos()), Filter::All);
}

#[test]
fn an_environment_page_leaves_the_grid_filter_alone() {
    let mut window = fit_window(Page::Library, hidden_library());
    window.loaded = true;
    window.set_filter(Filter::Recent);
    window.page = juegos();
    for filter in [Filter::Hidden, Filter::All] {
        window.set_filter(filter);
        assert_eq!(window.filter, Filter::Recent, "{filter:?}");
    }
    window.set_filter(Filter::Hidden);
    apply_edit(
        &mut window.library.entries[0].file,
        &id("h1"),
        Edit::Hidden(ListSection::Own, false),
    );
    window.settle_hidden();
    assert_eq!((window.filter, window.hidden_view), (Filter::Recent, None));
}

#[test]
fn a_game_that_changes_rereads_the_folders_in_console_mode_too(
) -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("reread")?;
    let mut window = fit_window(Page::Library, fit_library());
    window.dirs = Some(pirita_dirs(&scratch));
    let (sender, receiver) = std::sync::mpsc::channel::<super::Message>();
    window.posts().connect_with(move || {
        let sender = sender.clone();
        Box::new(move |message| sender.send(message).is_ok())
    });
    window.console = Some(crate::console::Console::new(Default::default()));
    window.take_activity(Activity::new(
        BTreeMap::new(),
        BTreeMap::from([(id("p1"), Live::Running)]),
    ));
    let reread = receiver.recv_timeout(std::time::Duration::from_secs(10))?;
    assert!(matches!(reread, super::Message::Loaded(..)));
    Ok(())
}

#[test]
fn a_program_menu_hides_or_shows_it() {
    use celestina_ui::Key;
    let labels = |window: &super::Pirita, key: Key| -> Vec<String> {
        let entries = window.context_entries(key);
        entries.into_iter().map(|(label, _)| label).collect()
    };
    for (page, kind, focused) in [
        (Page::Library, "tile", library::tile_key(0)),
        (Page::Library, "tile", library::tile_play_key(0)),
        (Page::Loose, "tile", library::tile_key(0)),
        (juegos(), "program", bottle::program_row_key(0)),
        (juegos(), "program", bottle::program_play_key(0)),
    ] {
        let mut window = fit_window(page.clone(), hidden_library());
        let area = super::ui::menu_key(kind, 0);
        assert_eq!(window.menu_area_of(focused), Some(area), "{page:?}");
        assert_eq!(
            labels(&window, area),
            [copy::PLAY, copy::OPEN_PAGE, copy::HIDE]
        );
        window.set_filter(Filter::Hidden);
        assert_eq!(
            labels(&window, area),
            [copy::SHOW, copy::PLAY, copy::OPEN_PAGE]
        );
    }
    let window = fit_window(Page::Library, hidden_library());
    assert_eq!(window.menu_area_of(library::add_key()), None);
    let shift_f10 = super::shortcuts()
        .into_iter()
        .find(|s| s.id == super::SHORTCUT_CONTEXT)
        .map(|s| (s.keysym, s.shift));
    assert_eq!(shift_f10, Some((0xffc7, true)));
}

#[test]
fn lists_with_hidden_programs_fit() {
    use celestina_app::controls::testing::fit::{check_fit, FitFault};
    for page in [Page::Library, Page::Loose, juegos()] {
        for hidden_view in [false, true] {
            let mut window = fit_page_window(page.clone());
            window.library = hidden_library();
            if hidden_view {
                window.set_filter(Filter::Hidden);
            }
            let build = |theme: &Theme, size| fit_view(&window, theme, size);
            let mut faults = check_fit(&build, min_size());
            // A grid with less than one row of covers ends where they end.
            if library::is_grid(&page) {
                faults.retain(|f| !matches!(f, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
            }
            assert_eq!(faults, vec![], "{page:?}, hidden view {hidden_view}");
        }
    }
    let mut window = fit_page_window(Page::Library);
    window.library = hidden_library();
    let mut console = crate::console::Console::new(Default::default());
    // Up to the tabs, then to "Ocultos".
    for keysym in [0xff52, 0xff53, 0xff53, 0xff53] {
        console.on_key(keysym, &window.library, &window.activity);
    }
    assert_eq!(console.tab(), crate::console::Tab::Hidden);
    window.console = Some(console);
    let build = |theme: &Theme, size| fit_view(&window, theme, size);
    assert_eq!(check_fit(&build, min_size()), vec![]);
}

/// One environment whose only program is hidden in `sections`, and `more`.
fn one_hidden_in(sections: &[ListSection], more: &[&str]) -> Library {
    let mut programs: Vec<Program> = more
        .iter()
        .map(|name| program(name, name, Home::Loose))
        .collect();
    let mut out = program("h", "Oculto", Home::Loose);
    out.hidden_in = sections.iter().copied().collect();
    programs.push(out);
    Library {
        entries: vec![entry(
            Path::new("/b/juegos"),
            bottle_file("Juegos", programs),
        )],
    }
}

#[test]
fn hiding_in_one_section_leaves_the_other_lists_alone() {
    for section in ListSection::ALL {
        let library = one_hidden_in(&[section], &["Uno"]);
        let listed = |page: Page| {
            let window = fit_window(page, library.clone());
            (names(&window).len(), window.filters())
        };
        let (grid, grid_filters) = listed(Page::Library);
        let (own, own_filters) = listed(juegos());
        assert_eq!(
            grid,
            if section == ListSection::Library {
                1
            } else {
                2
            }
        );
        assert_eq!(own, if section == ListSection::Own { 1 } else { 2 });
        let offers = |filters: &[(Filter, String)]| filters.iter().any(|f| f.0 == Filter::Hidden);
        assert_eq!(offers(&grid_filters), section == ListSection::Library);
        assert_eq!(offers(&own_filters), section == ListSection::Own);
        let count = nav::side_items(&library, &Activity::default())
            .iter()
            .find_map(|item| match item {
                SideItem::Page { page, count, .. } if *page == juegos() => *count,
                _ => None,
            });
        assert_eq!(count, Some(own), "{section:?}");
        let shelf =
            pirita_console::shelf(&library, &Activity::default(), crate::console::Tab::Games);
        let in_console = if section == ListSection::Console {
            1
        } else {
            2
        };
        assert_eq!(shelf.len(), in_console);
    }
}

#[test]
fn a_program_page_hides_in_the_list_it_was_reached_from() {
    let mut window = fit_window(Page::Library, one_hidden_in(&[], &[]));
    let program = || Page::Program(id("h"));
    for (from, expected) in [
        (Page::Library, ListSection::Library),
        (juegos(), ListSection::Own),
        (Page::Loose, ListSection::Own),
        (Page::Runners, ListSection::Library),
    ] {
        window.travel(from.clone());
        window.travel(program());
        assert_eq!(window.origin, expected, "{from:?}");
        // Another program from this one keeps it.
        window.travel(Page::Program(id("x")));
        assert_eq!(window.origin, expected, "{from:?}");
    }

    // Past the history's bound, the newest pages are the ones kept.
    for n in 0..40 {
        window.travel(Page::Program(id(&format!("p{n}"))));
        window.travel(Page::Runners);
    }
    window.travel(juegos());
    window.travel(program());
    assert_eq!(window.origin, ListSection::Own);
    // Leaving and coming back keeps the section.
    window.travel(Page::Runners);
    assert!(window.retreat());
    assert_eq!(
        (&window.page, window.origin),
        (&program(), ListSection::Own)
    );
    assert!(window.retreat());
    assert_eq!(window.page, juegos());
}

#[test]
fn an_empty_list_says_why_and_offers_what_helps() {
    let slug = BottleSlug::from_name("Juegos");
    let none = Library {
        entries: vec![entry(
            Path::new("/b/juegos"),
            bottle_file("Juegos", Vec::new()),
        )],
    };
    let all_hidden = one_hidden_in(&ListSection::ALL, &[]);
    let words = |page: Page, library: &Library| {
        let mut window = fit_window(page, library.clone());
        window.loaded = true;
        all_texts(&fit_view(&window, &Theme::dark(), (1280.0, 900.0))).join("|")
    };
    for page in [Page::Library, juegos()] {
        let shown = words(page, &all_hidden);
        for said in [
            copy::ALL_HIDDEN_TITLE,
            copy::ALL_HIDDEN_LEAD,
            "Ver ocultos (1)",
        ] {
            assert!(shown.contains(said), "{said}: {shown}");
        }
    }
    let shown = words(juegos(), &none);
    for said in [
        copy::NO_PROGRAMS_TITLE,
        copy::NO_PROGRAMS_LEAD,
        copy::INSTALL,
    ] {
        assert!(shown.contains(said), "{said}: {shown}");
    }

    // The empty page's buttons add into its environment.
    let window = fit_window(juegos(), none);
    for (key, install) in [
        (library::empty_add_key(), false),
        (library::empty_install_key(), true),
        (bottle::add_key(), false),
        (bottle::install_program_key(), true),
    ] {
        assert_eq!(window.bottle_add(key), Some((slug.clone(), install)));
    }
}

#[test]
fn every_empty_list_fits() {
    use celestina_app::controls::testing::fit::{check_fit, FitFault};
    let none = Library {
        entries: vec![entry(
            Path::new("/b/juegos"),
            bottle_file("Juegos", Vec::new()),
        )],
    };
    let all_hidden = one_hidden_in(&ListSection::ALL, &[]);
    let mut loose_file = bottle_file("Suelto", vec![program("p", "P", Home::Loose)]);
    loose_file.loose = true;
    loose_file.programs[0].hidden_in = ListSection::ALL.into();
    let loose_hidden = Library {
        entries: vec![entry(Path::new("/l/p"), loose_file)],
    };
    for (name, page, library) in [
        ("library, hidden", Page::Library, &all_hidden),
        ("loose, hidden", Page::Loose, &loose_hidden),
        ("loose, none", Page::Loose, &all_hidden),
        ("environment, hidden", juegos(), &all_hidden),
        ("environment, none", juegos(), &none),
    ] {
        let mut window = fit_page_window(page.clone());
        window.library = library.clone();
        window.loaded = true;
        let build = |theme: &Theme, size| fit_view(&window, theme, size);
        let mut faults = check_fit(&build, min_size());
        // An empty state is centred in the page.
        if library::is_grid(&page) {
            faults.retain(|f| !matches!(f, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
        }
        assert_eq!(faults, vec![], "{name}");
    }
    let mut window = fit_page_window(Page::Library);
    window.library = all_hidden;
    for pad in [false, true] {
        window.console = Some(crate::console::Console::new(Default::default()));
        if pad {
            window.last_input.note(pirita_io::pad::InputDevice::Pad(
                pirita_io::pad::PadKind::Sony,
            ));
        }
        let build = |theme: &Theme, size| fit_view(&window, theme, size);
        assert_eq!(check_fit(&build, min_size()), vec![], "console, pad {pad}");
    }
}
