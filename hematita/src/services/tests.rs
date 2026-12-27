//! Servicios against the scripted listing and the fake actions: the three
//! scope toggles, the search, the confirmation before every action, the bus
//! error line and the rule that only a listed unit is acted on. No bus is
//! opened and no unit is touched.

use crate::tests::texts;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use celestina_app::{ControlSurface, SurfaceLook};
use celestina_paint::Theme;
use celestina_ui::Tree;
use celestina_ui::{FieldId, KeyMods, ListKey, UiEvent, View};
use hematita_core::services::Unit;
use hematita_engine::{
    sampler::{Reason, ReasonKind, Section, ServiceSnapshot, Snapshot},
    units::{Action, Scope},
};

use super::{Handled, Services};
use crate::{
    actions::{Actions, Recorder, Request},
    copy,
    fake::{listing, Mode, Script},
    processes::table::DEBOUNCE,
    worker::Workers,
};

fn no_text(_: FieldId) -> Option<String> {
    None
}

fn snapshot(listing: ServiceSnapshot, generation: u64) -> Arc<Snapshot> {
    let mut snapshot = Script::new().next_snapshot();
    snapshot.generation = generation;
    snapshot.services = Some(listing);
    Arc::new(snapshot)
}

fn page() -> (Services, Recorder) {
    let actions = Actions::of(Mode::Fake);
    let recorder = match &actions {
        Actions::Fake(recorder) => recorder.clone(),
        Actions::Real => Recorder::default(),
    };
    let mut page = Services::new(actions, Workers::new());
    assert!(page.weave(&snapshot(listing(), 1)));
    (page, recorder)
}

fn click(page: &mut Services, key: celestina_ui::Key) -> Handled {
    page.handle_event(&UiEvent::Click(key), &no_text)
}

fn select(page: &mut Services, scope: Scope, name: &str) {
    assert_eq!(
        click(page, Services::row_key(scope, name)),
        Handled::Focus,
        "{name} is listed"
    );
}

fn shown_text(page: &Services) -> Vec<String> {
    words_of(|cx| page.view(cx))
}

/// The words of the dialog the page holds open (the page's own words when
/// none is open, which fails the asserts that read the question).
fn dialog_text(page: &Services) -> Vec<String> {
    words_of(|cx| page.dialog_view(cx).unwrap_or_else(|| page.view(cx)))
}

fn words_of(build: impl FnOnce(&celestina_app::ViewCx<'_>) -> View) -> Vec<String> {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (1000.0, 680.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), build);
    let mut out = Vec::new();
    texts(&view, &mut out);
    out
}

#[test]
fn the_three_scope_toggles_filter() {
    let (mut page, _) = page();
    // The page opens on the services of both managers, the session's first.
    assert_eq!(page.toggles(), (true, true, true));
    assert_eq!(
        page.shown(),
        [
            "pipewire.service",
            "wireplumber.service",
            "syncthing.service",
            "systemd-resolved.service",
            "bluetooth.service",
            "NetworkManager.service",
            "fstrim.service",
        ]
    );
    assert_eq!(page.counts(), (7, 8));
    // The session's manager off: only the system's.
    click(&mut page, Services::user_key());
    assert_eq!(page.shown().len(), 4);
    assert!(page
        .shown()
        .iter()
        .all(|name| !name.starts_with("pipewire")));
    // Back on, the system's off: only the session's.
    click(&mut page, Services::user_key());
    click(&mut page, Services::system_key());
    assert_eq!(
        page.shown(),
        [
            "pipewire.service",
            "wireplumber.service",
            "syncthing.service"
        ]
    );
    // Services only off: the socket joins the system's units.
    click(&mut page, Services::system_key());
    assert!(!page.shown().contains(&"cups.socket"));
    click(&mut page, Services::services_only_key());
    assert!(page.shown().contains(&"cups.socket"));
    assert_eq!(page.counts(), (8, 8));
}

#[test]
fn search_filters_by_name_and_description() {
    let (mut page, _) = page();
    let t0 = Instant::now();
    page.typed("blue", t0);
    assert_eq!(page.counts().0, 7, "nothing filters before the wait ends");
    assert!(!page.settle(t0 + DEBOUNCE - Duration::from_millis(1)));
    assert!(page.settle(t0 + DEBOUNCE));
    assert_eq!(page.shown(), ["bluetooth.service"]);
    // A word of the description, in any case.
    page.typed("NAME RESOLUTION", Instant::now());
    let handled = page.handle_event(&UiEvent::Activate(page.search_key()), &no_text);
    assert_eq!(handled, Handled::Yes);
    assert_eq!(page.shown(), ["systemd-resolved.service"]);
    assert_eq!(copy::services::unit_count(1, 8), "1 de 8 unidades");
    assert!(shown_text(&page).contains(&"1 de 8 unidades".to_owned()));
}

#[test]
fn start_stop_restart_ask_confirmation_then_act() {
    let (mut page, recorder) = page();
    // Nothing selected: the buttons do nothing.
    assert!(!page.can_act());
    assert_eq!(click(&mut page, Services::stop_key()), Handled::No);
    select(&mut page, Scope::System, "bluetooth.service");
    assert!(page.can_act());
    for (key, action, verb) in [
        (Services::start_key(), Action::Start, "Iniciar"),
        (Services::stop_key(), Action::Stop, "Detener"),
        (Services::restart_key(), Action::Restart, "Reiniciar"),
    ] {
        // The button only asks.
        assert_eq!(click(&mut page, key), Handled::Yes);
        assert_eq!(page.dialog().map(|d| d.action), Some(action));
        assert!(
            recorder.requests().is_empty(),
            "{verb} acted before the answer"
        );
        let words = dialog_text(&page);
        assert!(
            words.contains(&copy::services::question(verb, "bluetooth.service")),
            "{words:?}"
        );
        // Cancel closes it and sends nothing.
        assert_eq!(click(&mut page, Services::cancel_key()), Handled::Yes,);
        assert!(page.dialog().is_none());
        assert!(recorder.requests().is_empty());
    }
    // Confirm: the job is the worker's; run it as the worker would.
    click(&mut page, Services::stop_key());
    let job = page.confirm();
    assert!(job.is_some(), "a job after the confirm");
    let Some(job) = job else {
        return;
    };
    assert_eq!(
        page.note(),
        Some((copy::services::pending(copy::services::STOP, true), false)),
        "a system unit waits for polkit"
    );
    let acted = job.run();
    page.acted(acted);
    assert_eq!(
        recorder.requests(),
        [Request::Unit {
            name: "bluetooth.service".to_owned(),
            scope: Scope::System,
            action: Action::Stop,
        }]
    );
    assert_eq!(page.note(), Some(("Detener: hecho".to_owned(), false)));
    // A unit of the session's manager is "en curso", not waiting for polkit.
    select(&mut page, Scope::User, "pipewire.service");
    assert_eq!(page.note(), None, "a new selection is a new question");
    click(&mut page, Services::restart_key());
    let job = page.confirm();
    assert!(job.is_some(), "a job after the confirm");
    let Some(job) = job else {
        return;
    };
    assert_eq!(page.note(), Some(("Reiniciar: en curso".to_owned(), false)));
    page.acted(job.run());
    assert_eq!(page.note(), Some(("Reiniciar: hecho".to_owned(), false)));
    assert_eq!(recorder.requests().len(), 2);
}

#[test]
fn a_late_answer_for_an_older_ask_is_dropped() {
    let (mut page, _) = page();
    select(&mut page, Scope::System, "bluetooth.service");
    click(&mut page, Services::stop_key());
    let first = page.confirm().map(|job| job.run());
    click(&mut page, Services::restart_key());
    let second = page.confirm().map(|job| job.run());
    assert!(
        first.is_some() && second.is_some(),
        "both confirms gave a job"
    );
    let (Some(first), Some(second)) = (first, second) else {
        return;
    };
    page.acted(second);
    page.acted(first);
    assert_eq!(page.note(), Some(("Reiniciar: hecho".to_owned(), false)));
}

#[test]
fn confirming_through_a_page_with_no_loop_reads_as_failed() {
    let (mut page, recorder) = page();
    select(&mut page, Scope::System, "bluetooth.service");
    click(&mut page, Services::start_key());
    // The window's workers are not connected here: the click's own confirm
    // cannot start a thread, and says so instead of hanging on "waiting".
    click(&mut page, Services::confirm_key());
    assert_eq!(
        page.note(),
        Some((copy::services::failed(copy::services::START), true))
    );
    assert!(recorder.requests().is_empty());
}

#[test]
fn a_bus_that_drops_shows_the_error_line() {
    let (mut page, _) = page();
    assert_eq!(page.note(), None);
    let down = |path: &str| {
        Section::Unavailable(Reason {
            kind: ReasonKind::Unreadable,
            path: path.to_owned(),
        })
    };
    let mut half = listing();
    half.system = down("/run/dbus/system_bus_socket");
    page.weave(&snapshot(half, 2));
    assert_eq!(
        page.note(),
        Some((copy::services::SYSTEM_BUS_DOWN.to_owned(), true))
    );
    // The session's bus keeps its rows.
    assert_eq!(page.shown().len(), 3);
    assert!(shown_text(&page).contains(&copy::services::SYSTEM_BUS_DOWN.to_owned()));
    // The other way round.
    let mut half = listing();
    half.user = down("/run/user/1000/bus");
    page.weave(&snapshot(half, 3));
    assert_eq!(
        page.note(),
        Some((copy::services::USER_BUS_DOWN.to_owned(), true))
    );
    assert_eq!(page.shown().len(), 4);
    // The bus answers again: the line goes.
    page.weave(&snapshot(listing(), 4));
    assert_eq!(page.note(), None);
}

#[test]
fn only_listed_units_are_acted_on() {
    let (mut page, recorder) = page();
    // A mount or a device is never offered the actions.
    let mut with_mount = listing();
    if let Section::Available(units) = &mut with_mount.system {
        units.push(Unit {
            name: "boot.mount".to_owned(),
            description: "/boot".to_owned(),
            scope: Scope::System,
            active: "active".to_owned(),
            sub: "mounted".to_owned(),
        });
    }
    page.weave(&snapshot(with_mount, 2));
    click(&mut page, Services::services_only_key());
    select(&mut page, Scope::System, "boot.mount");
    assert!(!page.can_act());
    assert_eq!(click(&mut page, Services::stop_key()), Handled::No);
    assert!(page.dialog().is_none());

    // A unit that leaves the listing while its dialog is open is refused at
    // the answer, and nothing reaches the manager.
    select(&mut page, Scope::System, "bluetooth.service");
    click(&mut page, Services::restart_key());
    let mut gone = listing();
    if let Section::Available(units) = &mut gone.system {
        units.retain(|unit| unit.name != "bluetooth.service");
    }
    page.weave(&snapshot(gone, 3));
    assert!(page.selected().is_none(), "the selection is let go");
    let job = page.confirm();
    assert!(job.is_some(), "the dialog still held the unit");
    let Some(job) = job else {
        return;
    };
    page.acted(job.run());
    assert!(recorder.requests().is_empty());
    assert_eq!(
        page.note(),
        Some(("Reiniciar: esta unidad no admite acciones".to_owned(), true))
    );
    // The same name on the other manager is another unit.
    let scoped = Services::row_key(Scope::User, "pipewire.service");
    assert_ne!(scoped, Services::row_key(Scope::System, "pipewire.service"));
}

#[test]
fn the_arrows_move_and_select_the_unit() {
    let (mut page, _) = page();
    let key = |page: &mut Services, listkey| {
        page.handle_event(
            &UiEvent::Key(page.list_key(), listkey, KeyMods::default()),
            &no_text,
        )
    };
    key(&mut page, ListKey::Down);
    assert_eq!(page.selected(), Some((Scope::User, "pipewire.service")));
    key(&mut page, ListKey::Down);
    assert_eq!(page.selected(), Some((Scope::User, "wireplumber.service")));
    key(&mut page, ListKey::End);
    assert_eq!(page.selected(), Some((Scope::System, "fstrim.service")));
    // A refresh that re-sorts keeps the unit under the cursor.
    page.weave(&snapshot(listing(), 2));
    assert_eq!(page.selected(), Some((Scope::System, "fstrim.service")));
}

#[test]
fn a_row_is_as_wide_as_the_card_so_the_scope_chip_shows() {
    let (page, _) = page();
    let theme = Theme::dark();
    let tree = celestina_ui::Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (1000.0, 680.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = ControlSurface::new().build(&look, &tree, Instant::now(), |cx| page.view(cx));
    let laid = crate::tests::laid_out(view, (1000.0, 680.0));
    let (page_width, _) =
        crate::processes::table::page_area(&celestina_paint::Theme::dark(), (1000.0, 680.0));
    let row = crate::tests::rect_of(&laid, Services::row_key(Scope::System, "bluetooth.service"));
    assert!(
        row.x + row.w <= page_width,
        "the row ends at {} past the page's {page_width}",
        row.x + row.w
    );
}

/// A page with the stop dialog of a listed unit open (for the window's fit
/// test).
pub(crate) fn page_asking() -> Services {
    let (mut page, _) = page();
    select(&mut page, Scope::System, "bluetooth.service");
    assert_eq!(click(&mut page, Services::stop_key()), Handled::Yes);
    page
}

/// A page with the listing read and nothing selected.
pub(crate) fn page_loaded() -> Services {
    page().0
}

#[test]
fn a_hidden_search_stops_filtering() {
    use crate::section::SectionView;
    let (mut page, _) = page();
    let all = page.shown().len();
    page.typed("blue", Instant::now());
    assert!(page.settle(Instant::now() + DEBOUNCE));
    assert_eq!(page.shown(), ["bluetooth.service"]);
    assert!(page.clear_search().is_some());
    assert_eq!(page.shown().len(), all);
}
