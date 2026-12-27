// language-contract: product-copy
//! The window's layout and navigation, laid out for real with the toolkit's tree and a
//! fixed-width measure over the scripted machine; the arguments, the hand-off, the search's
//! ticket rule and the card's reads. No window, no screenshots.

use std::{
    sync::{mpsc, Arc},
    time::Instant,
};

use celestina_app::{
    controls::{
        segment_key,
        testing::{laid_out, texts},
    },
    nav::{self, NavMode, Section as NavSection},
    App, ControlSurface, SurfaceLook,
};
use celestina_paint::Theme;
use celestina_ui::{Tree, UiEvent, View};
use malaquita_core::search::Origin;

use crate::{
    activation,
    app::{back_key, shortcuts, window_options, Loaded, Malaquita, Message, Screen},
    args::{Args, ArgsError, Open},
    card::{self, CardLoaded},
    copy,
    dialogs::{self, Dialog},
    explore,
    fake::{Scripted, AUR_PACKAGE},
    jobs::{Job, Step},
    panel::{self, run::run_job},
    rows::row_key,
    search::{self, AurFound, AurState, Found, Mode, ROW},
    section::{Section, SectionView},
    source::{Env, Library, Operate, OperateKind, Source},
    worker::Workers,
};

pub(crate) const WIDE: (f32, f32) = (1000.0, 680.0);
const MINIMUM: (f32, f32) = (640.0, 420.0);

const FIREFOX: &str = "org.mozilla.firefox.desktop";

use calisto_client::Source as _;

fn env_of(source: Arc<Scripted>) -> Env {
    env_with(source, Arc::new(calisto_client::FakeSource::preview()))
}

pub(crate) fn env_with(source: Arc<Scripted>, calisto: Arc<calisto_client::FakeSource>) -> Env {
    Env {
        source,
        workers: Workers::new(),
        calisto,
    }
}

/// A window over the scripted machine with the catalog already read (what the load worker does).
fn ready_with(source: Arc<Scripted>) -> Malaquita {
    let mut app = Malaquita::new(env_of(Arc::clone(&source)));
    let library = source.load();
    let db = source.db().expect("scripted db");
    let explore = explore::build(&library, &*db);
    app.apply(Message::Loaded(Box::new(Loaded {
        library: Arc::new(library),
        explore,
    })));
    app
}

fn ready() -> Malaquita {
    ready_with(Arc::new(Scripted::new()))
}

/// Runs the workers of the search now on screen, as the loop would deliver their answers.
fn answer_search(app: &mut Malaquita, source: &Scripted) {
    let begin = app.search().current();
    let library: Library = source.load();
    app.apply(Message::Found(search::run_local(
        source,
        Some(&library),
        &begin,
    )));
    if begin.aur {
        app.apply(Message::AurFound(search::run_aur(source, &begin)));
    }
}

fn search_for(app: &mut Malaquita, source: &Scripted, query: &str) {
    app.start_search(query.to_owned());
    answer_search(app, source);
}

fn show_card(app: &mut Malaquita, source: &Scripted, id: &str) {
    app.open_card(id);
    let library = source.load();
    let card = card::load(source, Some(&library), id).map(Box::new);
    app.apply(Message::Card(CardLoaded {
        ticket: app.card().ticket(),
        card,
    }));
}

pub(crate) fn surface_view(
    size: (f32, f32),
    build: impl FnOnce(&celestina_app::ViewCx<'_>) -> View,
) -> View {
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

/// Every text of the window `app` draws at `size`, laid out too, so a layout that cannot be
/// solved fails here.
pub(crate) fn window_texts(app: &Malaquita, size: (f32, f32)) -> Vec<String> {
    let view = surface_view(size, |cx| app.view(cx));
    let mut out = Vec::new();
    texts(&view, &mut out);
    let _ = laid_out(view, size);
    out
}

pub(crate) fn texts_of(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

pub(crate) fn has(found: &[String], text: &str) -> bool {
    found.iter().any(|shown| shown == text)
}

#[track_caller]
pub(crate) fn assert_has(found: &[String], text: &str) {
    assert!(has(found, text), "no {text:?} in {found:#?}");
}

#[track_caller]
pub(crate) fn assert_lacks(found: &[String], text: &str) {
    assert!(!has(found, text), "unexpected {text:?} in {found:#?}");
}

fn names(app: &Malaquita) -> Vec<String> {
    app.search()
        .shown()
        .iter()
        .map(|h| h.name.clone())
        .collect()
}

fn nav_item(section: Section) -> celestina_ui::Key {
    nav::item_key("malaquita", &Section::ALL, section)
}

#[test]
fn navigation_between_pages() {
    let titles: Vec<&str> = Section::ALL.iter().map(|s| NavSection::title(*s)).collect();
    assert_eq!(
        titles,
        [
            "Explorar",
            "Instalados",
            "Actualizaciones",
            "Mantenimiento",
            "Historial"
        ]
    );
    let icons: Vec<&str> = Section::ALL.iter().map(|s| NavSection::icon(*s)).collect();
    assert_eq!(
        icons,
        [
            "view-grid",
            "package",
            "view-refresh",
            "eraser",
            "clock-arrow-up"
        ]
    );
    let mut app = ready();
    assert_eq!(app.section(), Section::Explore);
    for section in [Section::Installed, Section::Updates, Section::Maintenance] {
        assert!(app.dispatch(&UiEvent::Click(nav_item(section))));
        assert_eq!(app.section(), section);
        assert_has(&window_texts(&app, WIDE), section.title());
    }
    // The same item again changes nothing; Enter on a focused item selects it.
    assert!(!app.dispatch(&UiEvent::Click(nav_item(Section::Maintenance))));
    assert!(app.dispatch(&UiEvent::Activate(nav_item(Section::History))));
    assert_eq!(app.section(), Section::History);
    // Ctrl+1 to Ctrl+5.
    assert_eq!(window_options(None, false).shortcuts.len(), 6);
    assert_eq!(shortcuts().len(), 6);
    assert!(app.shortcut_selects(1));
    assert_eq!(app.section(), Section::Explore);
    assert!(!app.shortcut_selects(1));
    assert!(!app.shortcut_selects(9));
}

#[test]
fn the_side_list_is_a_rail_under_720_px_and_the_search_stays_in_the_bar() {
    assert_eq!(nav::mode(719.0), NavMode::Rail);
    assert_eq!(nav::mode(720.0), NavMode::List);
    let app = ready();
    let wide = window_texts(&app, WIDE);
    let rail = window_texts(&app, MINIMUM);
    let count = |found: &[String], word: &str| found.iter().filter(|t| *t == word).count();
    // The list and the bar both say it; the rail leaves the bar's name.
    assert_eq!(count(&wide, "Explorar"), 2);
    assert_eq!(count(&rail, "Explorar"), 1);
    assert_has(&wide, "Malaquita");
    assert_lacks(&rail, "Malaquita");
    // The search field is in the bar on every page and size.
    for section in Section::ALL {
        let mut app = ready();
        app.select(section);
        for size in [WIDE, MINIMUM] {
            let view = surface_view(size, |cx| app.view(cx));
            let tree = laid_out(view, size);
            let rect = celestina_app::controls::testing::rect_of(&tree, crate::app::search_key());
            assert!(rect.w > 100.0, "{section:?} at {size:?}: field {rect:?}");
            assert!(rect.y < celestina_tokens::generated::spacing::TOP_BAR_HEIGHT);
            assert!(rect.x + rect.w <= size.0, "the field leaves the window");
        }
    }
}

#[test]
fn window_opens_at_1000_by_680_and_never_under_640_by_420() {
    let options = window_options(None, false);
    assert_eq!(options.size, (1000, 680));
    assert_eq!(options.min_size, Some((640, 420)));
    assert_eq!(options.app_id, activation::NAME.0);
}

#[test]
fn explorar_lists_featured_categories_and_news() {
    let app = ready();
    let found = window_texts(&app, WIDE);
    for word in [
        "DESTACADOS",
        "CATEGORÍAS",
        "NOVEDADES EN FLATHUB",
        "Blender",
        "Godot",
        "Obsidian",
        "Juegos",
        "Gráficos",
    ] {
        assert_has(&found, word);
    }
    let data = app.explore().data().expect("loaded");
    assert_eq!(data.featured.len(), 3);
    let count = |key: &str| {
        let at = explore::featured::CATEGORIES
            .iter()
            .position(|c| c.key == key)
            .expect("category");
        data.categories
            .iter()
            .find(|(i, _)| *i == at)
            .map(|(_, n)| *n)
    };
    assert_eq!(count("Graphics"), Some(2));
    assert_eq!(count("Development"), Some(1));
    assert_eq!(count("Education"), Some(0));
    assert_has(&found, "2 apps");
    assert_has(&found, "1 app");
    assert_eq!(
        app.status().as_deref(),
        Some("3 apps en repositorios · 3 en Flathub")
    );
}

#[test]
fn explorar_waits_for_the_catalog() {
    let app = Malaquita::new(env_of(Arc::new(Scripted::new())));
    assert_has(&window_texts(&app, WIDE), copy::explore::LOADING_TITLE);
}

#[test]
fn search_shows_apps_before_packages() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    search_for(&mut app, &source, "fire");
    assert_eq!(app.screen(), Screen::Search);
    assert_eq!(app.search().mode, Mode::All);
    assert_eq!(names(&app), ["Firefox", "fireplace", AUR_PACKAGE]);
    let shown = app.search().shown();
    assert!(shown[0].has_card && !shown[1].has_card && !shown[2].has_card);
    assert_eq!(app.search().app_count(), 1);
    // The app with a card is one row with both origins, repositories first.
    assert_eq!(shown[0].origins.len(), 2);
    assert!(matches!(shown[0].recommended, Origin::Repo { .. }));
    assert_eq!(shown[2].recommended, Origin::Aur);
    let found = window_texts(&app, WIDE);
    assert_has(&found, "Resultados de «fire»");
    assert_has(&found, "Firefox");
    assert_has(&found, "Extra");
    assert_has(&found, "Flathub");
    assert_has(&found, "AUR");
    assert_has(&found, "1 app · 2 paquetes");
}

#[test]
fn search_switch_all_packages() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    search_for(&mut app, &source, "fire");
    assert_eq!(names(&app).len(), 3);
    // «Apps» keeps only the applications with a card.
    assert!(app.dispatch(&UiEvent::Click(segment_key(&search::Search::mode_key(), 0))));
    assert_eq!(app.search().mode, Mode::Apps);
    assert_eq!(names(&app), ["Firefox"]);
    let found = window_texts(&app, WIDE);
    assert_has(&found, "1 app");
    assert_lacks(&found, "fireplace");
    // «Todos los paquetes» brings the rest back without asking the AUR again.
    assert!(app.dispatch(&UiEvent::Click(segment_key(&search::Search::mode_key(), 1))));
    assert_eq!(app.search().mode, Mode::All);
    assert_eq!(names(&app).len(), 3);
    assert_has(&window_texts(&app, WIDE), "fireplace");
}

#[test]
fn the_aur_is_asked_when_the_switch_goes_to_all() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    app.search_mode_for_test(Mode::Apps);
    search_for(&mut app, &source, "fire");
    assert_eq!(app.search().aur, AurState::Idle);
    assert_eq!(names(&app), ["Firefox"]);
    assert!(!app.search().current().aur || app.search().mode == Mode::All);
    app.dispatch(&UiEvent::Click(segment_key(&search::Search::mode_key(), 1)));
    assert_eq!(app.search().aur, AurState::Loading);
    assert!(app.search().current().aur);
    answer_search(&mut app, &source);
    assert_eq!(names(&app), ["Firefox", "fireplace", AUR_PACKAGE]);
    assert_eq!(app.search().aur, AurState::Done);
}

#[test]
fn only_the_newest_search_is_kept() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    app.start_search("fire".to_owned());
    let old = app.search().current();
    app.start_search("gimp".to_owned());
    let library = source.load();
    // The worker of the first search finds it stale and answers nothing; even a late full
    // answer is dropped by its ticket.
    let stale = search::run_local(&*source, Some(&library), &old);
    assert!(stale.hits.is_empty());
    let late = Found {
        ticket: old.ticket,
        hits: vec![malaquita_core::aur::row_hit(&malaquita_core::aur::AurRow {
            name: "late".into(),
            version: "1".into(),
            description: String::new(),
            votes: None,
            installed: false,
            out_of_date: false,
        })],
    };
    app.apply(Message::Found(late));
    assert!(
        app.search().loading(),
        "the old answer did not end the wait"
    );
    app.apply(Message::AurFound(AurFound {
        ticket: old.ticket,
        result: Ok(Vec::new()),
    }));
    answer_search(&mut app, &source);
    assert_eq!(names(&app)[0], "GIMP");
    assert!(!app.search().loading());
}

#[test]
fn typing_waits_for_a_pause_and_an_empty_field_goes_back() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    let start = Instant::now();
    app.typed("fi", start, false);
    app.typed("fir", start, false);
    assert!(app.search().waiting());
    assert_eq!(app.screen(), Screen::Section);
    assert_eq!(app.search_settle_for_test(start), None);
    let after = start + search::DEBOUNCE;
    assert_eq!(app.search_settle_for_test(after).as_deref(), Some("fir"));
    // Enter searches at once.
    app.typed("gimp", start, true);
    assert_eq!(app.screen(), Screen::Search);
    assert_eq!(app.search().query(), "gimp");
    // Emptying the field leaves the results.
    app.typed("", start, false);
    assert_eq!(app.screen(), Screen::Section);
    assert_eq!(app.search().query(), "");
}

#[test]
fn missing_paru_hides_the_aur_rows_and_says_so() {
    let source = Arc::new(Scripted::new().without_paru());
    let mut app = ready_with(Arc::clone(&source));
    search_for(&mut app, &source, "fire");
    assert_eq!(app.search().aur, AurState::Hidden);
    assert_eq!(names(&app), ["Firefox", "fireplace"]);
    let found = window_texts(&app, WIDE);
    assert_has(&found, copy::search::NO_PARU);
    assert_lacks(&found, AUR_PACKAGE);
}

#[test]
fn nothing_found_says_so_and_offers_the_other_switch() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    app.search_mode_for_test(Mode::Apps);
    search_for(&mut app, &source, "zzzz");
    let found = window_texts(&app, WIDE);
    assert_has(&found, "Nada para «zzzz»");
    assert_has(&found, copy::search::TRY_ALL);
}

#[test]
fn a_category_lists_its_apps_by_name() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    app.open_category("Graphics");
    answer_search(&mut app, &source);
    assert_eq!(app.screen(), Screen::Search);
    assert_eq!(names(&app), ["Blender", "GIMP"]);
    assert_eq!(app.title(), "Gráficos");
    assert!(app.dispatch(&UiEvent::Click(back_key())));
    assert_eq!(app.screen(), Screen::Section);
    assert!(app.search().category.is_none());
}

#[test]
fn a_row_opens_the_card_and_back_returns_to_the_results() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    search_for(&mut app, &source, "fire");
    assert!(app.dispatch(&UiEvent::Click(row_key(ROW, 0))));
    assert_eq!(app.screen(), Screen::Card);
    app.apply(Message::Card(CardLoaded {
        ticket: app.card().ticket(),
        card: card::load(&*source, Some(&source.load()), FIREFOX).map(Box::new),
    }));
    assert_eq!(app.title(), "Firefox");
    assert!(app.dispatch(&UiEvent::Click(back_key())));
    assert_eq!(app.screen(), Screen::Search);
    assert_eq!(names(&app).len(), 3, "the results are still there");
    assert!(app.dispatch(&UiEvent::Click(back_key())));
    assert_eq!(app.screen(), Screen::Section);
    assert_eq!(app.search().query(), "");
}

#[test]
fn card_origin_selector_recommends_repos() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    show_card(&mut app, &source, FIREFOX);
    let card = app.card().card().expect("card");
    assert!(card.has_card);
    assert_eq!(card.origins.len(), 2);
    assert!(matches!(card.origins[0].origin, Origin::Repo { .. }));
    assert!(matches!(card.origins[1].origin, Origin::Flathub { .. }));
    assert_eq!(card.origins[0].version, "134.0-1");
    assert_eq!(card.origins[0].download.as_deref(), Some("70,0 MiB"));
    assert_eq!(card.origins[0].new_deps, ["dbus-glib", "ffmpeg"]);
    assert_eq!(card.origins[1].download.as_deref(), Some("85,4 MB"));
    let found = window_texts(&app, WIDE);
    for word in [
        "DÓNDE INSTALARLA",
        copy::chip::RECOMMENDED,
        "134.0-1 · 70,0 MiB · se actualiza con el sistema",
        copy::card::WHY_REPO,
        "Extra",
        "Flathub",
        "2 paquetes más",
        "Entrarían estos paquetes",
        copy::card::INSTALL,
    ] {
        assert_has(&found, word);
    }
    // The recommended origin is a repository: no Flatpak permissions yet.
    assert_lacks(&found, "PERMISOS DE FLATPAK");
    // Choosing Flathub swaps the facts, the reason and shows the permissions.
    assert!(app.dispatch(&UiEvent::Click(card::origin_key(1))));
    let found = window_texts(&app, WIDE);
    assert_has(&found, copy::card::WHY_FLATPAK);
    assert_has(&found, copy::card::PERMISSIONS);
    assert_has(&found, copy::card::OPEN_BARITA);
    assert_has(&found, "Ventanas Wayland");
    assert_has(&found, "Red");
    assert_lacks(&found, copy::card::WHY_REPO);
    // The dependency list opens and closes.
    assert!(app.dispatch(&UiEvent::Click(card::origin_key(0))));
    assert!(app.dispatch(&UiEvent::Click(card::deps_key())));
    assert!(app.card().deps_open);
    assert_has(&window_texts(&app, WIDE), "dbus-glib, ffmpeg");
}

#[test]
fn card_buttons_name_the_selected_origin() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    show_card(&mut app, &source, FIREFOX);
    let mut page = card::CardPage::new();
    page.begin(FIREFOX);
    page.loaded(CardLoaded {
        ticket: page.ticket(),
        card: card::load(&*source, Some(&source.load()), FIREFOX).map(Box::new),
    });
    page.event(&UiEvent::Click(card::origin_key(1)));
    let action = page.event(&UiEvent::Click(card::install_key()));
    let Some(card::Action::Operate(request)) = action else {
        panic!("install asks for an operation: {action:?}");
    };
    assert_eq!(request.kind, OperateKind::Install);
    assert_eq!(request.id, FIREFOX);
    assert!(matches!(request.origin, Origin::Flathub { .. }));
    // The window turns it into a job of one helper step.
    let job = crate::jobs::Job::from_operate(&request, None).expect("a Flatpak install is a job");
    assert!(!job.needs_helper());
    // The way to Barita carries the application id.
    assert_eq!(
        page.event(&UiEvent::Click(card::barita_key())),
        Some(card::Action::OpenBarita(FIREFOX.to_owned()))
    );
    assert_eq!(source.open_in_barita("org.mozilla.firefox"), Ok(()));
    assert_eq!(source.barita_opens(), ["org.mozilla.firefox"]);
}

#[test]
fn technical_card_for_package_without_appstream() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    show_card(&mut app, &source, "ripgrep");
    let card = app.card().card().expect("card");
    assert!(!card.has_card);
    let technical = card.technical.as_ref().expect("technical card");
    assert_eq!(technical.name, "ripgrep");
    assert_eq!(technical.required_by, ["fzf"]);
    assert_eq!(technical.files, ["usr/bin/rg"]);
    let found = window_texts(&app, WIDE);
    for word in [
        "FICHA TÉCNICA",
        copy::card::REQUIRED_BY,
        "fzf",
        copy::card::FILES,
        "usr/bin/rg",
        copy::card::LICENSES,
        copy::card::NO_APP_CARD,
        copy::card::REMOVE,
        copy::card::ALREADY_INSTALLED,
    ] {
        assert_has(&found, word);
    }
    assert_lacks(&found, "CAPTURAS");
    assert_lacks(&found, copy::card::INSTALL);
}

#[test]
fn an_aur_card_keeps_a_typed_place_for_calisto() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    show_card(&mut app, &source, AUR_PACKAGE);
    let card = app.card().card().expect("card");
    assert_eq!(card.origins[0].origin, Origin::Aur);
    assert_eq!(card.calisto, Some(card::Calisto::Unreviewed));
    let found = window_texts(&app, WIDE);
    assert_has(&found, "Calisto: sin revisar");
    assert_lacks(&found, "Se calculan a…");
    assert_has(&found, copy::card::DEPS_AT_BUILD);
}

#[test]
fn a_card_that_is_gone_says_so() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    show_card(&mut app, &source, "no-such-package");
    assert_has(&window_texts(&app, WIDE), copy::card::MISSING_TITLE);
}

#[test]
fn every_screen_lays_out_at_both_sizes() {
    let source = Arc::new(Scripted::new());
    for size in [WIDE, MINIMUM, (900.0, 500.0)] {
        let mut app = ready_with(Arc::clone(&source));
        window_texts(&app, size);
        search_for(&mut app, &source, "fire");
        window_texts(&app, size);
        show_card(&mut app, &source, FIREFOX);
        window_texts(&app, size);
        app.dispatch(&UiEvent::Click(card::origin_key(1)));
        window_texts(&app, size);
        show_card(&mut app, &source, "ripgrep");
        window_texts(&app, size);
        show_card(&mut app, &source, AUR_PACKAGE);
        window_texts(&app, size);
    }
}

#[test]
fn page_arg_opens_that_page() {
    for (word, section) in [
        ("explorar", Section::Explore),
        ("instalados", Section::Installed),
        ("actualizaciones", Section::Updates),
        ("mantenimiento", Section::Maintenance),
        ("historial", Section::History),
    ] {
        let args = Args::parse(["--page", word]).expect("page");
        assert_eq!(args.page, Some(section));
        let mut app = ready();
        // Start elsewhere, so the page is a real move.
        app.select(if section == Section::Explore {
            Section::History
        } else {
            Section::Explore
        });
        app.open(&args.open());
        assert_eq!(app.section(), section);
        assert_eq!(app.screen(), Screen::Section);
    }
    assert_eq!(
        Args::parse(["--page=historial"]).expect("inline").page,
        Some(Section::History)
    );
}

#[test]
fn the_search_arg_opens_the_results() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    let args = Args::parse([
        "--page",
        "instalados",
        "--search",
        "fire",
        "--exit-after",
        "3",
    ])
    .expect("args");
    assert_eq!(
        args.common.exit_after,
        Some(std::time::Duration::from_secs(3))
    );
    app.open(&args.open());
    answer_search(&mut app, &source);
    assert_eq!(app.screen(), Screen::Search);
    assert_eq!(app.section(), Section::Installed);
    assert_eq!(app.search().query(), "fire");
    assert_eq!(names(&app).len(), 3);
}

#[test]
fn bad_arguments_are_refused() {
    assert_eq!(
        Args::parse(["--page", "nada"]),
        Err(ArgsError::UnknownPage("nada".to_owned()))
    );
    assert_eq!(
        Args::parse(["--page"]),
        Err(ArgsError::NeedsValue("--page"))
    );
    assert_eq!(
        Args::parse(["--search"]),
        Err(ArgsError::NeedsValue("--search"))
    );
    assert!(Args::parse(["--nope"]).is_err());
    assert!(Args::parse(["--exit-after"]).is_err());
    assert_eq!(Args::parse(Vec::<&str>::new()), Ok(Args::default()));
}

#[test]
fn a_second_launch_hands_over_its_page_and_search() {
    let raise = celestina_app::activation::Handoff::<Message>::new();
    let (tx, rx) = mpsc::channel();
    raise.connect(move |message| {
        let _ = tx.send(message);
    });
    let served = activation::served(&raise);
    let open = Open {
        page: Some(Section::Updates),
        search: Some("fire fox".to_owned()),
        install: None,
    };
    served.open(open.words());
    match rx.try_recv() {
        Ok(Message::Open(got)) => assert_eq!(got, open),
        other => panic!("expected the open request, got {other:?}"),
    }
    // A launch with nothing to ask just raises the window.
    served.open(Vec::new());
    assert!(matches!(rx.try_recv(), Ok(Message::Activate)));
    served.activate();
    assert!(matches!(rx.try_recv(), Ok(Message::Activate)));
}

#[test]
fn sizes_are_written_in_spanish() {
    assert_eq!(copy::size::binary(1536 * 1024 * 1024), "1,50 GiB");
    assert_eq!(copy::size::binary(70 * 1024 * 1024), "70,0 MiB");
    assert_eq!(copy::size::binary(300 * 1024 * 1024), "300 MiB");
    assert_eq!(copy::size::binary(2048), "2 KiB");
    assert_eq!(copy::size::decimal(85_400_000), "85,4 MB");
    assert_eq!(copy::size::decimal(12), "12 B");
    assert_eq!(copy::explore::thousands(1388), "1\u{202f}388");
    assert_eq!(copy::origin::repo("cachyos-v3"), "CachyOS");
    assert_eq!(copy::origin::repo("extra-testing"), "Extra (testing)");
    let _ = Operate {
        kind: OperateKind::Update,
        id: String::new(),
        name: String::new(),
        origin: Origin::Aur,
        package: false,
    };
}

// ---- M9: pages, panel and dialogs over the scripted source -------------------------------

use malaquita_core::{install::HelperState, run::RunEvent};
use malaquita_proto::{Event, Outcome, QuestionKind, Request, Stage};

fn pending_job(title: &str) -> Job {
    let mut job = Job::update_flatpak();
    job.title = title.to_owned();
    job
}

/// Runs the job on the panel the way its worker would, and delivers what it posted.
pub(crate) fn play(app: &mut Malaquita, source: &Arc<Scripted>) -> Option<crate::app::Say> {
    let (id, job, control) = {
        let current = app.panel().current().expect("a job is on the panel");
        (
            current.id,
            current.job.clone(),
            Arc::clone(&current.control),
        )
    };
    let mut msgs = Vec::new();
    let source: &dyn Source = source.as_ref();
    run_job(
        source,
        &*app.env().calisto.clone(),
        &job,
        &control,
        &mut |msg| msgs.push(msg),
    );
    app.apply(Message::Run { id, msgs })
}

fn modal_texts(app: &Malaquita) -> Vec<String> {
    let view = surface_view(WIDE, |cx| app.modal(cx).expect("a dialog is open"));
    let mut out = Vec::new();
    texts(&view, &mut out);
    let _ = laid_out(view, WIDE);
    out
}

fn page_texts(page: &dyn crate::section::SectionView) -> Vec<String> {
    let area = (760.0, 520.0);
    let view = surface_view(area, |cx| page.view(area, cx));
    let mut out = Vec::new();
    texts(&view, &mut out);
    let _ = laid_out(view, area);
    out
}

fn question_event(id: u32, kind: QuestionKind, subjects: &[&str], choices: &[&str]) -> RunEvent {
    RunEvent::Event(Event::Question {
        id,
        kind,
        subjects: subjects.iter().map(|s| (*s).to_owned()).collect(),
        choices: choices.iter().map(|s| (*s).to_owned()).collect(),
    })
}

#[test]
fn every_outcome_has_its_words_on_the_panel() {
    let outcomes = [
        Outcome::NoAgent,
        Outcome::Denied,
        Outcome::Cancelled,
        Outcome::Locked,
        Outcome::NeedsUpgrade,
        Outcome::Conflict {
            files: vec!["/usr/bin/a".to_owned()],
        },
        Outcome::Protected {
            names: vec!["linux".to_owned()],
        },
        Outcome::Failed {
            message: "disk full".to_owned(),
        },
        Outcome::Refused,
    ];
    for outcome in outcomes {
        let source = Arc::new(Scripted::new());
        let mut app = ready_with(Arc::clone(&source));
        source.script_step(Vec::new(), outcome.clone());
        assert!(app.enqueue(pending_job("Actualizando Flatpak")).is_none());
        play(&mut app, &source);
        let shown = window_texts(&app, WIDE);
        let (title, line) = copy::panel::outcome(&outcome, "Actualizando Flatpak", false);
        assert_has(&shown, &title);
        // The painter cuts it to the panel's room: the view holds it whole.
        assert_has(&shown, &line);
    }
}

#[test]
fn locked_says_another_pacman_is_running_and_no_agent_names_the_shell_agent() {
    let (_, locked) = copy::panel::outcome(&Outcome::Locked, "x", false);
    assert!(locked.contains("otra operación de pacman está en marcha"));
    let (_, no_agent) = copy::panel::outcome(&Outcome::NoAgent, "x", false);
    assert!(no_agent.contains("agente de polkit") && no_agent.contains("Celestina"));
}

#[test]
fn done_notifies_and_asks_for_a_reboot_when_the_job_says_so() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    assert!(app.enqueue(Job::upgrade_system(true)).is_none());
    let said = play(&mut app, &source).expect("done is announced");
    assert_eq!(said.text, copy::notice::done(copy::job::UPDATING_SYSTEM));
}

#[test]
fn review_stop_shows_revisar_and_resumes() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    source.script_step(
        vec![RunEvent::ReviewStop {
            pkgbase: "xdg-ninja".to_owned(),
        }],
        Outcome::Done,
    );
    app.enqueue(pending_job("Instalando xdg-ninja"));
    let (id, job, control) = {
        let c = app.panel().current().expect("job");
        (c.id, c.job.clone(), Arc::clone(&c.control))
    };
    // The worker would now wait; the window sees the stop first.
    let stop = vec![
        panel::run::RunMsg::Step(0),
        panel::run::RunMsg::Event(RunEvent::ReviewStop {
            pkgbase: "xdg-ninja".to_owned(),
        }),
    ];
    let _ = (job, control);
    app.apply(Message::Run { id, msgs: stop });
    let shown = window_texts(&app, WIDE);
    assert_has(&shown, copy::panel::REVIEW);
    assert_has(&shown, copy::panel::CANCEL_INSTALL);
    assert!(app.panel().running());
    let mut panel = panel::Panel::new();
    panel.enqueue(pending_job("x"));
    let Some(current) = panel.current() else {
        panic!("started")
    };
    let id = current.id;
    panel.apply(
        id,
        vec![panel::run::RunMsg::Event(RunEvent::ReviewStop {
            pkgbase: "xdg-ninja".to_owned(),
        })],
    );
    match panel.event(&UiEvent::Click(panel::review_key())) {
        Some(panel::PanelAction::OpenReview(base)) => assert_eq!(base, "xdg-ninja"),
        other => panic!("Revisar opens the review: {other:?}"),
    }
    // The continue button tells the waiting worker to run paru again with the same session.
    let control = Arc::clone(&panel.current().expect("current").control);
    assert!(panel.event(&UiEvent::Click(panel::resume_key())).is_none());
    assert_eq!(control.wait_decision(), panel::run::Decision::Resume);
    assert!(matches!(
        panel.current().expect("current").op.phase,
        malaquita_core::run::Phase::Running
    ));
    // The cancel button ends the wait as a cancel.
    panel.apply(
        id,
        vec![panel::run::RunMsg::Event(RunEvent::ReviewStop {
            pkgbase: "xdg-ninja".to_owned(),
        })],
    );
    panel.event(&UiEvent::Click(panel::cancel_review_key()));
    assert_eq!(control.wait_decision(), panel::run::Decision::Cancel);
}

#[test]
fn question_dialog_answers_reach_the_helper() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    app.enqueue(pending_job("Instalando"));
    let (id, control) = {
        let c = app.panel().current().expect("job");
        (c.id, Arc::clone(&c.control))
    };
    let answers = control.open_answers().expect("a way to answer");
    app.apply(Message::Run {
        id,
        msgs: vec![
            panel::run::RunMsg::Step(0),
            panel::run::RunMsg::Event(question_event(
                7,
                QuestionKind::ConflictRemoval,
                &["a", "b"],
                &[],
            )),
        ],
    });
    let words = copy::question::words(app.panel().question().expect("a question"));
    assert_has(&modal_texts(&app), words.yes);
    assert_has(&modal_texts(&app), words.no);
    // Yes and no carry the question's id.
    let q = app.panel().question().expect("question").clone();
    assert_eq!(
        dialogs::question_answer(&q, &UiEvent::Click(dialogs::yes_key())),
        Some(malaquita_proto::Answer { id: 7, choice: 1 })
    );
    assert!(control.answer(malaquita_proto::Answer { id: 7, choice: 1 }));
    assert_eq!(answers.recv().expect("answer").choice, 1);
    // A provider question answers with the index.
    let q = malaquita_core::run::Question {
        id: 8,
        kind: QuestionKind::Provider,
        subjects: vec!["x".to_owned()],
        choices: vec!["one".to_owned(), "two".to_owned()],
    };
    assert_eq!(
        dialogs::question_answer(&q, &UiEvent::Click(dialogs::choice_key(1))),
        Some(malaquita_proto::Answer { id: 8, choice: 1 })
    );
    // Cancelling drops the sender: the helper's stdin closes.
    control.cancel();
    assert!(answers.recv().is_err());
}

#[test]
fn close_with_running_operation_asks_first() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    assert!(!app.ask_close(), "nothing running: the window just closes");
    app.enqueue(pending_job("Actualizando Flatpak"));
    assert!(app.ask_close());
    assert_eq!(app.dialog(), Some(&Dialog::Close));
    let shown = modal_texts(&app);
    assert_has(&shown, copy::dialog::CLOSE_TITLE);
    assert_has(&shown, celestina_app_pieces::copy::CANCEL);
    assert_eq!(
        Dialog::action(&UiEvent::Click(dialogs::confirm_key())),
        Some(dialogs::DialogAction::Confirm)
    );
    assert_eq!(
        Dialog::action(&UiEvent::Click(dialogs::cancel_key())),
        Some(dialogs::DialogAction::Cancel)
    );
}

#[test]
fn helper_missing_disables_buttons_and_falls_back_to_terminal() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    app.apply(Message::Helper(HelperState::Missing));
    let said = app
        .enqueue(Job::upgrade_system(false))
        .expect("refused with a cause");
    assert!(said.text.contains("makepkg -si"));
    assert!(app.panel().current().is_none());
    // A job with no privileged step is not refused.
    assert!(app.enqueue(Job::update_flatpak()).is_none());
    // The updates page offers the terminal instead of the update-all button.
    let mut page = crate::updates::Updates::new(env_of(Arc::clone(&source)));
    page.set_helper(&HelperState::Missing);
    page.read(source.updates());
    let shown = page_texts(&page);
    assert_has(&shown, copy::updates::IN_TERMINAL);
    assert_lacks(&shown, copy::updates::ALL);
    page.set_helper(&HelperState::Ready);
    let shown = page_texts(&page);
    assert_has(&shown, copy::updates::ALL);
}

#[test]
fn updates_group_counts_and_reboot_notice() {
    let source = Arc::new(Scripted::new());
    let mut page = crate::updates::Updates::new(env_of(Arc::clone(&source)));
    page.read(source.updates());
    let shown = page_texts(&page);
    assert_has(&shown, "Sistema");
    assert_has(&shown, &copy::updates::count(2));
    assert_has(&shown, "AUR");
    assert_has(&shown, "Flatpak");
    assert_has(&shown, &copy::updates::count(1));
    assert_has(&shown, &copy::updates::reboot_title(1));
    assert_has(&shown, &copy::updates::reboot_names(&["linux"]));
    let job = page.update_all_job();
    assert!(job.reboot);
    assert!(matches!(
        job.steps.first(),
        Some(Step::Helper(Request::Upgrade { .. }))
    ));
    assert!(job.steps.iter().any(|s| matches!(s, Step::Aur { .. })));
    assert!(job.steps.iter().any(|s| matches!(s, Step::Flatpak { .. })));
}

#[test]
fn a_long_reboot_list_is_summarised() {
    let names = ["linux", "systemd", "glibc", "nvidia"];
    assert_eq!(
        copy::updates::reboot_names(&names),
        "linux, systemd y 2 más"
    );
    assert_eq!(copy::updates::reboot_names(&names[..2]), "linux y systemd");
    assert_eq!(copy::updates::reboot_title(4), "4 paquetes piden reiniciar");
}

#[test]
fn the_removal_page_lists_dependents() {
    let job = Job::remove("gtk3", "Repositorio extra", &["gtk3".to_owned()]).expect("a plain name");
    let mut app = ready();
    let confirm = dialogs::RemoveConfirm {
        id: "gtk3".to_owned(),
        name: "gtk3".to_owned(),
        flatpak: false,
        dependents: vec![("gimp".to_owned(), 90 << 20)],
        deps: vec![("libold".to_owned(), 5 << 20)],
        freed: 120 << 20,
        job,
    };
    app.apply(Message::Resolved(Ok(crate::app::Resolved::Plan(confirm))));
    let env = app.env();
    let (source, calisto) = (Arc::clone(&env.source), Arc::clone(&env.calisto));
    let page = app.quit().expect("the removal page");
    let generation = page.generation;
    let listing = crate::leftovers::quit::read(&*source, &*calisto, &page.what.clone());
    app.apply(Message::Leftovers {
        generation,
        listing: Box::new(listing),
    });
    let shown = window_texts(&app, WIDE);
    assert_has(&shown, "Quitar gtk3");
    assert_has(&shown, &copy::dialog::remove_dependents(1));
    assert!(shown.iter().any(|t| t == "gimp"), "{shown:#?}");
    assert_has(&shown, copy::leftovers::REMOVE_AND_TRASH);
    assert!(app.panel().current().is_none());
}

#[test]
fn cleanup_confirm_lists_items_and_total() {
    let source = Arc::new(Scripted::new());
    let mut page = crate::maintenance::Maintenance::new(env_of(Arc::clone(&source)));
    page.read(source.maintenance());
    let Some(Dialog::Clean(confirm)) = page.confirmation() else {
        panic!("the preselected rows give a confirmation");
    };
    assert_eq!(confirm.total, page.selected_total());
    assert!(confirm.permanent, "paru clones are deleted for good");
    assert!(confirm.privileged, "the pacman cache is the helper's");
    assert!(confirm
        .lines
        .iter()
        .any(|(label, _)| label == copy::maintenance::PACMAN_CACHE));
    // The journal under the threshold and the unchosen user cache are not in it.
    assert!(!confirm
        .lines
        .iter()
        .any(|(label, _)| label == copy::maintenance::JOURNAL));
    assert!(!confirm
        .lines
        .iter()
        .any(|(label, _)| label.contains("mesa")));
    let total = confirm.total;
    let view = Dialog::Clean(confirm);
    let shown = {
        let v = surface_view(WIDE, |cx| view.view(cx));
        let mut out = Vec::new();
        texts(&v, &mut out);
        let _ = laid_out(v, WIDE);
        out
    };
    assert_has(&shown, &copy::dialog::clean_title(total));
    assert_has(&shown, copy::dialog::CLEAN_PERMANENT);
}

#[test]
fn history_rows_expand() {
    let source = Arc::new(Scripted::new());
    let mut page = crate::history::History::new(env_of(Arc::clone(&source)));
    page.read(&source.history());
    assert_eq!(page.entries().len(), 3);
    let closed = page_texts(&page);
    assert_lacks(&closed, "ripgrep");
    assert!(!page.is_open(0));
    let newest = page.entries()[0].clone();
    assert_eq!(newest.summary, copy::history::summary(&[1, 0, 0, 0, 0]));
    page.toggle(0);
    assert!(page.is_open(0));
    assert_has(&page_texts(&page), "ripgrep");
    page.toggle(0);
    assert_lacks(&page_texts(&page), "ripgrep");
}

#[test]
fn queue_runs_one_at_a_time() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    assert!(app.enqueue(pending_job("uno")).is_none());
    let said = app.enqueue(pending_job("dos")).expect("queued is said");
    assert_eq!(said.text, copy::notice::QUEUED);
    app.enqueue(pending_job("tres"));
    assert_eq!(app.panel().queued(), 2);
    assert!(
        source.steps_run().is_empty(),
        "nothing ran before the first posts"
    );
    play(&mut app, &source);
    assert_eq!(source.steps_run().len(), 1);
    assert_eq!(app.panel().current().expect("next").job.title, "dos");
    assert_eq!(app.panel().queued(), 1);
    play(&mut app, &source);
    assert_eq!(app.panel().current().expect("next").job.title, "tres");
    play(&mut app, &source);
    assert_eq!(source.steps_run().len(), 3);
    // The last result stays until it is closed.
    assert!(!app.panel().running());
    assert!(app.panel().current().is_some());
}

#[test]
fn a_failure_holds_the_queue_and_progress_commits_the_job() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    source.script_step(
        vec![RunEvent::Event(Event::Progress {
            stage: Stage::Install,
            package: "ripgrep".to_owned(),
            done: 1,
            total: 2,
            bytes: 0,
        })],
        Outcome::Failed {
            message: "boom".to_owned(),
        },
    );
    app.enqueue(Job::upgrade_system(false));
    app.enqueue(pending_job("later"));
    play(&mut app, &source);
    let current = app.panel().current().expect("the failure stays");
    assert_eq!(current.job.title, copy::job::UPDATING_SYSTEM);
    assert_eq!(app.panel().queued(), 1);
    assert!(
        current.committed,
        "an Install progress on a helper step is past the commit"
    );
    assert_has(&window_texts(&app, WIDE), copy::panel::RETRY);
}

#[test]
fn retry_with_others_queued_starts_the_retried_job() {
    let mut panel = panel::Panel::new();
    panel.enqueue(pending_job("a"));
    panel.enqueue(pending_job("b"));
    let id = panel.current().expect("a").id;
    panel.apply(
        id,
        vec![panel::run::RunMsg::Event(RunEvent::Event(Event::Result {
            outcome: Outcome::Failed {
                message: "boom".to_owned(),
            },
        }))],
    );
    let Some(panel::PanelAction::Retry(job)) = panel.event(&UiEvent::Click(panel::retry_key()))
    else {
        panic!("retry")
    };
    let started = panel.enqueue(job).expect("the retried job starts");
    assert_eq!(started.job.title, "a");
    assert_eq!(panel.queued(), 1);
}

#[test]
fn download_and_verify_progress_commit_a_helper_job() {
    for stage in [Stage::Download, Stage::Verify] {
        let mut panel = panel::Panel::new();
        panel.enqueue(Job::upgrade_system(false));
        let id = panel.current().expect("job").id;
        panel.apply(
            id,
            vec![
                panel::run::RunMsg::Step(0),
                panel::run::RunMsg::Event(RunEvent::Event(Event::Progress {
                    stage,
                    package: "ripgrep".to_owned(),
                    done: 0,
                    total: 1,
                    bytes: 0,
                })),
            ],
        );
        assert!(panel.current().expect("job").committed, "{stage:?}");
    }
}

#[test]
fn the_hand_off_words_survive_the_bus_encoding() {
    use celestina_core::pathkey;
    for search in [
        "firefox",
        "a/b",
        "..",
        ".",
        "fire fox%20",
        "ñandú",
        "c++ -x",
    ] {
        let open = Open {
            page: Some(Section::Installed),
            search: Some(search.to_owned()),
            install: None,
        };
        // What `call_owner` does to each path, and the owner's decode.
        let carried: Vec<_> = open
            .words()
            .iter()
            .map(|word| {
                let key = pathkey::encode(&std::path::absolute(word).expect("absolute"));
                pathkey::decode(&key).expect("decodes")
            })
            .collect();
        assert_eq!(Open::from_words(&carried), open, "{search:?}");
    }
}

#[test]
fn a_review_wait_ticks_until_the_decision() {
    let control = panel::run::Control::new();
    let mut ticks = 0;
    let decided = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(500));
            control.decide(panel::run::Decision::Resume);
        });
        control.wait_decision_ticking(|| ticks += 1)
    });
    assert_eq!(decided, panel::run::Decision::Resume);
    assert!(ticks >= 1, "the waiting worker keeps its session alive");
}

/// A catalog whose application `ripgrep` ships the package `gimp`: a homonym of a package.
fn homonym_library() -> Library {
    use malaquita_core::catalog::{index::Source as Kind, Catalog, Component};
    let component = Component {
        id: "ripgrep".to_owned(),
        name: "Ripgrep app".to_owned(),
        summary: String::new(),
        keywords: Vec::new(),
        categories: Vec::new(),
        icon: None,
        package: Some("gimp".to_owned()),
        flatpak_ref: None,
    };
    Library {
        catalog: Catalog::from_parts(vec![(Kind::Repo, vec![component])]),
    }
}

#[test]
fn a_package_row_does_not_resolve_through_a_homonymous_application() {
    use crate::app::{resolve, Resolved};
    let source = Scripted::new();
    let library = homonym_library();
    let request = |package| Operate {
        kind: OperateKind::Remove,
        id: "ripgrep".to_owned(),
        name: "ripgrep".to_owned(),
        origin: Origin::Repo {
            repo: "extra".to_owned(),
        },
        package,
    };
    let Ok(Resolved::Plan(app)) = resolve(&source, Some(&library), &request(false)) else {
        panic!("the application resolves to its package")
    };
    assert_eq!(app.name, "gimp");
    let Ok(Resolved::Plan(row)) = resolve(&source, Some(&library), &request(true)) else {
        panic!("the package resolves to itself")
    };
    assert_eq!(row.name, "ripgrep");
}

#[test]
fn a_finished_job_reloads_the_open_card_and_the_search() {
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    search_for(&mut app, &source, "firefox");
    let search_ticket = app.search().current().ticket;
    show_card(&mut app, &source, FIREFOX);
    let card_ticket = app.card().ticket();
    app.enqueue(pending_job("Instalando"));
    play(&mut app, &source);
    assert!(app.card().ticket() > card_ticket, "the card is read again");
    assert!(
        app.search().current().ticket > search_ticket,
        "the results are searched again"
    );
    assert!(
        app.card().card().is_some(),
        "the card stays while it reloads"
    );
}

#[test]
fn an_installed_flatpak_origin_shows_as_installed() {
    let source = Scripted::new();
    let library = source.load();
    let origins = |source: &Scripted| {
        card::load(source, Some(&library), FIREFOX)
            .expect("card")
            .origins
            .into_iter()
            .map(|facts| {
                (
                    matches!(facts.origin, Origin::Flathub { .. }),
                    facts.installed,
                )
            })
            .collect::<Vec<_>>()
    };
    assert!(origins(&source).iter().all(|(_, installed)| !installed));
    source.set_flatpak_installed("org.mozilla.firefox", "system");
    let after = origins(&source);
    assert!(after.contains(&(true, true)));
    assert!(after
        .iter()
        .filter(|(flatpak, _)| !flatpak)
        .all(|(_, i)| !i));
    // The same application in the other installation is a different origin.
    let other = Scripted::new();
    other.set_flatpak_installed("org.mozilla.firefox", "user");
    assert!(origins(&other).iter().all(|(_, installed)| !installed));
}

// ---- COH-1 F2: the shared pieces ------------------------------------------------------------

use celestina_app::controls::testing::{
    fit::{check_fit, dialog, FitFault},
    rect_of,
};

const MIN_SIZE: (f32, f32) = (640.0, 420.0);

const LONG: &str = "org.gnome.SomethingWithAVeryLongNameThatNoEstimateWouldKeepInOneRow";

fn long_remove() -> dialogs::RemoveConfirm {
    dialogs::RemoveConfirm {
        id: "gtk3".to_owned(),
        name: "gtk3".to_owned(),
        flatpak: false,
        dependents: (0..20)
            .map(|at| (format!("{LONG}{at}"), 90 << 20))
            .collect(),
        deps: vec![("libold".to_owned(), 5 << 20)],
        freed: 120 << 20,
        job: Job::remove("gtk3", "Repositorio extra", &["gtk3".to_owned()]).expect("a plain name"),
    }
}

#[test]
fn every_page_fits() {
    let source = Arc::new(Scripted::new());
    let mut windows: Vec<(String, Malaquita)> = Vec::new();
    for section in Section::ALL {
        let mut app = ready_with(Arc::clone(&source));
        app.select(section);
        windows.push((section.slug().to_owned(), app));
    }
    let mut search = ready_with(Arc::clone(&source));
    search_for(&mut search, &source, "fire");
    windows.push(("search".to_owned(), search));
    for (name, id) in [
        ("card", FIREFOX),
        ("technical", "ripgrep"),
        ("aur", AUR_PACKAGE),
    ] {
        let mut app = ready_with(Arc::clone(&source));
        show_card(&mut app, &source, id);
        windows.push((name.to_owned(), app));
    }
    let mut running = ready_with(Arc::clone(&source));
    running.enqueue(pending_job("Actualizando Flatpak"));
    windows.push(("panel".to_owned(), running));

    let (mut quitting, scripted, _) = crate::leftovers::tests::window();
    crate::leftovers::tests::removing(&mut quitting, &scripted, "gimp");
    windows.push(("quit".to_owned(), quitting));

    let (mut card, from, calisto) = crate::leftovers::tests::window();
    calisto.set_footprint(Some(crate::fake::scripted_footprint()));
    show_card(&mut card, &from, "gimp");
    let targets = card.card().card().expect("read").installed_as.clone();
    let created =
        crate::leftovers::section::read_created(from.as_ref(), calisto.as_ref(), &targets);
    card.apply(Message::Created {
        ticket: card.card().ticket(),
        created: Box::new(created),
    });
    windows.push(("created".to_owned(), card));

    for (name, app) in &windows {
        let build = |theme: &Theme, size| themed(theme, size, |cx| app.view(cx));
        assert_eq!(
            check_fit(&build, MIN_SIZE),
            Vec::<FitFault>::new(),
            "{name}"
        );
    }

    let calisto = Arc::new(calisto_client::FakeSource::preview());
    calisto.set_footprint(Some(crate::fake::scripted_footprint()));
    let maintenance = crate::leftovers::tests::maintenance(&source, &calisto);
    // The page inside the window's frame: its rows and the leftovers below them.
    let window = ready_with(Arc::clone(&source));
    let build = |theme: &Theme, size| {
        themed(theme, size, |cx| {
            let area = crate::widgets::page_area(cx.theme, cx.size);
            window.frame(cx, maintenance.view(area, cx), "Mantenimiento", None)
        })
    };
    assert_eq!(
        check_fit(&build, MIN_SIZE),
        Vec::<FitFault>::new(),
        "leftovers"
    );
    let clean = maintenance.confirmation().expect("preselected rows");
    for (name, shown) in [("clean", clean), ("close", Dialog::Close)] {
        let build =
            |theme: &Theme, size| dialog(themed(theme, size, |cx| shown.view(cx)), size, theme);
        assert_eq!(
            check_fit(&build, MIN_SIZE),
            Vec::<FitFault>::new(),
            "{name}"
        );
    }
}

fn themed(
    theme: &Theme,
    size: (f32, f32),
    build: impl FnOnce(&celestina_app::ViewCx<'_>) -> View,
) -> View {
    let tree = Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), build)
}

#[test]
fn no_estimated_widths() {
    let mut app = ready();
    app.apply(Message::Resolved(Ok(crate::app::Resolved::Plan(
        long_remove(),
    ))));
    // The view holds every name whole; the painter cuts what does not fit.
    let env = app.env();
    let (from, calisto) = (Arc::clone(&env.source), Arc::clone(&env.calisto));
    let page = app.quit().expect("the removal page");
    let generation = page.generation;
    let listing = crate::leftovers::quit::read(&*from, &*calisto, &page.what.clone());
    app.apply(Message::Leftovers {
        generation,
        listing: Box::new(listing),
    });
    assert_has(&window_texts(&app, WIDE), &format!("{LONG}0"));
    let source = Arc::new(Scripted::new());
    let mut page = crate::updates::Updates::new(env_of(Arc::clone(&source)));
    let mut read = source.updates();
    read.snapshot.packages[0].name = LONG.to_owned();
    page.read(read);
    assert_has(&page_texts(&page), LONG);
}

#[test]
fn ctrl_f_opens_the_search_of_a_narrow_bar_and_leaving_closes_it() {
    assert!(shortcuts().contains(&celestina_app_pieces::search_shortcut(6)));
    let mut app = ready();
    // Large text leaves the minimum window's bar room for the button only.
    let theme = Theme::dark().scaled(2.0);
    let button = celestina_app_pieces::search_button_key("malaquita");
    let narrow = |app: &Malaquita| {
        let tree = Tree::new(true, &theme);
        let look = SurfaceLook {
            theme: &theme,
            size: MIN_SIZE,
            text_scale: 2.0,
            reduced_motion: true,
        };
        let view = ControlSurface::new().build(&look, &tree, Instant::now(), |cx| app.view(cx));
        laid_out(view, MIN_SIZE)
    };
    let tree = narrow(&app);
    assert!(tree.node_by_key(button).is_some());
    assert!(tree.node_by_key(crate::app::search_key()).is_none());
    app.open_search();
    assert!(narrow(&app).node_by_key(crate::app::search_key()).is_some());
    app.select(Section::Installed);
    assert!(!app.search_open());
}

#[test]
fn a_right_click_offers_the_actions_of_an_installed_row() {
    let source = Arc::new(Scripted::new());
    // Calisto's rows have their own removal: none here.
    let calisto = Arc::new(calisto_client::FakeSource::preview());
    for item in calisto.appimages() {
        let remove = calisto_client::Action::AppimageRemove { name: item.key };
        calisto.act(&[remove], false).expect("removed");
    }
    let mut page = crate::installed::Installed::new(env_with(Arc::clone(&source), calisto));
    page.loaded(source.installed());
    let items: Vec<String> = page.menu(0).into_iter().map(|item| item.label).collect();
    assert_eq!(items, [copy::installed::OPEN_CARD, copy::dialog::REMOVE]);
    let anchor = crate::installed::menu_key(0);
    let opened_on = page.visible()[0].id.clone();
    assert_eq!(page.open_menu(anchor).map(|items| items.len()), Some(2));
    // The list moves with the menu open: another row lands on the anchor.
    page.set_filters(
        crate::installed::OriginFilter::All,
        crate::installed::KindFilter::Explicit,
        crate::installed::Sort::Name,
    );
    assert_ne!(page.visible()[0].id, opened_on);
    assert!(page.menu_picked(anchor, 1));
    assert!(matches!(
        page.take_requests().as_slice(),
        [crate::section::PageRequest::Remove(asked)] if asked.id == opened_on
    ));
    // The row itself takes the right click.
    let view = surface_view((760.0, 520.0), |cx| page.view((760.0, 520.0), cx));
    let tree = laid_out(view, (760.0, 520.0));
    assert!(rect_of(&tree, crate::installed::menu_key(0)).h > 0.0);
}

#[test]
fn updates_check_says_comprobar() {
    let source = Arc::new(Scripted::new());
    let mut page = crate::updates::Updates::new(env_of(Arc::clone(&source)));
    page.read(source.updates());
    assert_has(&page_texts(&page), copy::updates::CHECK_NOW);
}

#[test]
fn the_title_stays_whole_at_720_beside_a_long_status() {
    use celestina_app::controls::testing::rect_of;
    let app = ready();
    let status = app.status().expect("a loaded Explorar says its counts");
    let size = (720.0, 600.0);
    let tree = laid_out(surface_view(size, |cx| app.view(cx)), size);
    let title = rect_of(
        &tree,
        celestina_ui::Key::named(&format!("malaquita-heading-title-{}", app.title())),
    );
    // The test measure gives 7 px a character.
    let wanted = 7.0 * app.title().chars().count() as f32;
    assert!(title.w + 0.5 >= wanted, "{title:?} < {wanted} ({status})");
    let heading = rect_of(&tree, celestina_ui::Key::named("malaquita-heading"));
    let field = rect_of(&tree, crate::app::search_key());
    assert!(
        heading.x + heading.w <= field.x + 0.5,
        "{heading:?} {field:?}"
    );
}

#[test]
fn a_wide_window_splits_the_card_page_and_updates_into_columns() {
    let area = (2300.0, 1400.0);
    let second = |view: celestina_ui::View, prefix: &str| {
        let key = celestina_ui::Key::indexed(&format!("{prefix}-cards-column"), 1);
        laid_out(view, area).node_by_key(key).is_some()
    };
    let source = Arc::new(Scripted::new());
    let mut app = ready_with(Arc::clone(&source));
    show_card(&mut app, &source, FIREFOX);
    let window = surface_view(area, |cx| app.view(cx));
    assert!(second(window, "malaquita-card"));
    let mut page = crate::updates::Updates::new(env_of(Arc::clone(&source)));
    page.read(source.updates());
    let updates = surface_view(area, |cx| {
        crate::section::SectionView::view(&page, area, cx)
    });
    assert!(second(updates, "malaquita-updates"));
}

#[test]
fn a_long_package_name_leaves_the_versions_their_room() {
    let area = (480.0, 900.0);
    let source = Arc::new(Scripted::new());
    let mut read = source.updates();
    let mut long = read.snapshot.packages[0].clone();
    long.name = "lib32-vulkan-mesa-implicit-layers-and-some-more-words".to_owned();
    long.origin = celestina_updates::Origin::Repo;
    read.snapshot.packages.push(long);
    let mut page = crate::updates::Updates::new(env_of(Arc::clone(&source)));
    page.read(read);
    let view = surface_view(area, |cx| {
        crate::section::SectionView::view(&page, area, cx)
    });
    let tree = laid_out(view, area);
    let key = celestina_ui::Key::indexed(
        "malaquita-updates-versions",
        crate::widgets::id_of("Repo0linux"),
    );
    let versions = celestina_app::controls::testing::rect_of(&tree, key);
    assert!(versions.w > 60.0, "versions {versions:?}");
}
