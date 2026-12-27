// language-contract: product-copy
//! The removal page over the scripted machine: what it lists, what each button runs and how a
//! removal ends.

use std::{path::Path, sync::Arc, time::Duration};

use calisto_client::{
    footprint::{Footprint, FootprintItem, Writer, WriterKind},
    Action, FakeSource,
};
use celestina_app::UiEvent;
use celestina_ui::Key;
use malaquita_core::{leftovers::Identity, search::Origin};
use malaquita_proto::Outcome;

use super::{quit, section};
use crate::{
    app::{resolve, Malaquita, Message, Screen},
    fake::{Scripted, FAKE_HOME},
    jobs::Step,
    panel::run::{Control, Removed, RunMsg},
    section::SectionView,
    source::{Operate, OperateKind, Source},
    tests::{assert_has, assert_lacks, env_with, play, surface_view, texts_of, window_texts, WIDE},
};

fn created(rel: &str, package: &str) -> FootprintItem {
    FootprintItem {
        path: format!("{FAKE_HOME}/{rel}"),
        writer: Writer {
            kind: WriterKind::Exe,
            id: format!("/usr/bin/{package}"),
        },
        package: Some(package.to_owned()),
        created: true,
        documents: false,
        first_seen: "2026-12-07T10:00:00Z".to_owned(),
        last_seen: "2026-12-07T10:00:00Z".to_owned(),
    }
}

pub(crate) fn window() -> (Malaquita, Arc<Scripted>, Arc<FakeSource>) {
    let source = Arc::new(Scripted::new());
    let calisto = Arc::new(FakeSource::preview());
    calisto.set_footprint(Some(Footprint {
        observing: true,
        since: Some("2026-12-26T00:00:00Z".to_owned()),
        items: vec![
            created(".config/zen", "zen-browser"),
            created(".cache/zen", "zen-browser"),
        ],
    }));
    let app = Malaquita::new(env_with(Arc::clone(&source), Arc::clone(&calisto)));
    (app, source, calisto)
}

/// Delivers what the listing worker would.
fn listed(app: &mut Malaquita) {
    let env = app.env();
    let (source, calisto) = (Arc::clone(&env.source), Arc::clone(&env.calisto));
    let page = app.quit().expect("the removal page");
    let generation = page.generation;
    let listing = quit::read(&*source, &*calisto, &page.what.clone());
    app.apply(Message::Leftovers {
        generation,
        listing: Box::new(listing),
    });
}

/// The window on the removal page of the scripted package `name`.
pub(crate) fn removing(app: &mut Malaquita, source: &Scripted, name: &str) {
    let request = Operate {
        kind: OperateKind::Remove,
        id: name.to_owned(),
        name: name.to_owned(),
        origin: Origin::Repo {
            repo: "extra".to_owned(),
        },
        package: true,
    };
    let resolved = resolve(source, None, &request);
    app.apply(Message::Resolved(resolved));
    listed(app);
}

fn plain(app: &mut Malaquita, source: &Scripted, name: &str, id: &str) {
    let job = crate::jobs::Job::remove(name, "extra", &[name.to_owned()]).expect("a plain name");
    let _ = source;
    app.apply(Message::Resolved(Ok(crate::app::Resolved::Plan(
        crate::dialogs::RemoveConfirm {
            id: id.to_owned(),
            name: name.to_owned(),
            flatpak: false,
            dependents: Vec::new(),
            deps: Vec::new(),
            freed: 0,
            job,
        },
    ))));
    listed(app);
}

fn click(app: &mut Malaquita, key: Key) {
    app.dispatch(&UiEvent::Click(key));
}

fn trash_paths(job: &crate::jobs::Job) -> Vec<String> {
    job.steps
        .iter()
        .filter_map(|step| match step {
            Step::Trash { paths, .. } => Some(paths),
            _ => None,
        })
        .flatten()
        .map(|path| malaquita_core::leftovers::shown(Path::new(FAKE_HOME), path))
        .collect()
}

#[test]
fn the_page_lists_the_folders_and_each_button_says_what_it_runs() {
    let (mut app, source, _) = window();
    plain(&mut app, &source, "zen-browser", "zen-browser");
    assert_eq!(app.screen(), Screen::Quit);
    let texts = window_texts(&app, WIDE);
    for text in [
        "Quitar zen-browser",
        "Elige qué se va con la app",
        "~/.config/zen",
        "~/.cache/zen",
        "Creada por la app el 7 dic",
        "Observado",
        "Solo quitar la app",
        "Quitar y mover a la papelera",
        "Cancelar",
    ] {
        assert_has(&texts, text);
    }
    let page = app.quit().expect("page");
    let marked = trash_paths(&page.job(true));
    assert!(marked.contains(&"~/.config/zen".to_owned()), "{marked:?}");
    assert!(trash_paths(&page.job(false)).is_empty());
    // Unmarking everything leaves one button, «Quitar».
    let rows = page.listing().expect("read").rows.len();
    for at in 0..rows {
        if app.quit().expect("page").listing().expect("read").rows[at].marked {
            click(&mut app, quit::check_key(at));
        }
    }
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, "Nada marcado");
    assert_has(&texts, "Quitar");
    assert_lacks(&texts, "Solo quitar la app");
    click(&mut app, quit::cancel_key());
    assert_eq!(app.screen(), Screen::Section);
    assert!(app.panel().current().is_none());
    assert!(source.trashed().is_empty());
}

#[test]
fn the_marked_folders_go_to_the_trash_and_come_back() {
    let (mut app, source, _) = window();
    plain(&mut app, &source, "zen-browser", "zen-browser");
    click(&mut app, quit::remove_key());
    play(&mut app, &source);
    let moved = source.trashed().len();
    assert!(moved >= 2, "{:?}", source.trashed());
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, "quitada");
    assert_has(&texts, "Restaurar de la papelera");
    for path in source.trashed() {
        source.restore(&path).expect("restored");
    }
    let page = app.quit().expect("page");
    let generation = page.generation;
    app.apply(Message::Restored {
        generation,
        infos: vec![
            Path::new(FAKE_HOME).join(".config/zen"),
            Path::new(FAKE_HOME).join(".cache/zen"),
            Path::new(FAKE_HOME).join(".local/share/zen"),
        ],
        failed: None,
    });
    assert_has(&window_texts(&app, WIDE), "Volver");
    click(&mut app, quit::back_key());
    assert_eq!(app.screen(), Screen::Section);
}

#[test]
fn a_removal_that_fails_keeps_the_folders() {
    let (mut app, source, _) = window();
    plain(&mut app, &source, "zen-browser", "zen-browser");
    source.script_step(
        Vec::new(),
        Outcome::Failed {
            message: "no".to_owned(),
        },
    );
    click(&mut app, quit::remove_key());
    play(&mut app, &source);
    assert!(source.trashed().is_empty());
    assert_has(&window_texts(&app, WIDE), "Elige qué se va con la app");
}

#[test]
fn a_folder_the_trash_refuses_is_reported() {
    let (mut app, source, _) = window();
    plain(&mut app, &source, "zen-browser", "zen-browser");
    source.refuse_trash(".cache/zen");
    click(&mut app, quit::remove_key());
    play(&mut app, &source);
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, "Quitada, con un fallo");
    assert_has(&texts, "No se pudo mover ~/.cache/zen a la papelera");
}

#[test]
fn without_calisto_the_page_says_so_and_marks_nothing_by_name() {
    let (mut app, source, calisto) = window();
    calisto.set_footprint(None);
    plain(&mut app, &source, "zen-browser", "zen-browser");
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, "Calisto no responde");
    assert_has(&texts, "Reintentar");
    assert_has(&texts, "Nada marcado");
}

#[test]
fn an_appimage_is_withdrawn_removed_and_then_trashed() {
    let (mut app, _, _) = window();
    app.open_ficha("obsidian".to_owned());
    click(&mut app, crate::appimage::ficha::remove_key());
    assert_eq!(app.screen(), Screen::Quit);
    listed(&mut app);
    let page = app.quit().expect("page");
    assert!(matches!(
        &page.what.targets[..],
        [Identity::AppImage { name }] if name == "obsidian"
    ));
    let job = page.job(true);
    assert!(
        matches!(
            &job.steps[..],
            [
                Step::Withdraw(_),
                Step::Appimage(Action::AppimageRemove { name }),
                Step::Trash { gone: Some(gone), .. },
            ] if name == "obsidian" && gone == "obsidian"
        ),
        "{:?}",
        job.steps
    );
    assert!(matches!(
        &page.job(false).steps[..],
        [Step::Withdraw(_), Step::Appimage(_)]
    ));
    assert!(app.panel().current().is_none());
}

#[test]
fn a_withdrawal_that_fails_is_kept_to_try_again() {
    let (app, source, calisto) = window();
    let _ = app;
    assert!(!super::withdraw(
        source.as_ref(),
        calisto.as_ref(),
        "no-such-profile"
    ));
    assert_eq!(source.kept().withdrawals, ["no-such-profile"]);
}

/// Mantenimiento's page over the scripted machine with its section read.
pub(crate) fn maintenance(
    source: &Arc<Scripted>,
    calisto: &Arc<FakeSource>,
) -> crate::maintenance::Maintenance {
    let mut page =
        crate::maintenance::Maintenance::new(env_with(Arc::clone(source), Arc::clone(calisto)));
    page.read(source.maintenance());
    page.read_leftovers(section::read_remains(source.as_ref(), calisto.as_ref()));
    page
}

fn section_texts(page: &dyn SectionView) -> Vec<String> {
    let area = (760.0, 2000.0);
    texts_of(&surface_view(area, |cx| page.view(area, cx)))
}

#[test]
fn maintenance_lists_what_removed_applications_left() {
    let (_, source, calisto) = window();
    calisto.set_footprint(Some(crate::fake::scripted_footprint()));
    let page = maintenance(&source, &calisto);
    let texts = section_texts(&page);
    for text in [
        "RESTOS DE APPS QUITADAS",
        "~/.cache/zed",
        "Mover a la papelera",
    ] {
        assert_has(&texts, text);
    }
    // An installed application's folders are not leftovers.
    assert_lacks(&texts, "~/.cache/zen");
}

#[test]
fn moving_the_leftovers_checks_each_one_again() {
    let (_, source, calisto) = window();
    calisto.set_footprint(Some(crate::fake::scripted_footprint()));
    let mut remains = section::read_remains(source.as_ref(), calisto.as_ref());
    let Some(section::RemainsEvent::Run(job)) =
        section::remains_event(&mut remains, &UiEvent::Click(section::move_key()))
    else {
        panic!("a marked row gives a job");
    };
    crate::panel::run::run_job(
        source.as_ref(),
        calisto.as_ref(),
        &job,
        &crate::panel::run::Control::new(),
        &mut |_| {},
    );
    assert!(source
        .trashed()
        .contains(&Path::new(FAKE_HOME).join(".cache/zed")));
    assert!(!source
        .trashed()
        .contains(&Path::new(FAKE_HOME).join(".cache/zen")));
}

#[test]
fn an_installed_card_lists_what_the_application_created() {
    let (mut app, source, calisto) = window();
    calisto.set_footprint(Some(crate::fake::scripted_footprint()));
    app.open_package("gimp");
    let card = crate::card::load(source.as_ref(), None, "gimp").map(Box::new);
    app.apply(Message::Card(crate::card::CardLoaded {
        ticket: app.card().ticket(),
        card,
    }));
    let targets = app.card().card().expect("read").installed_as.clone();
    let created = section::read_created(source.as_ref(), calisto.as_ref(), &targets);
    app.apply(Message::Created {
        ticket: app.card().ticket(),
        created: Box::new(created),
    });
    let texts = window_texts(&app, (WIDE.0, 2000.0));
    for text in [
        "LO QUE HA CREADO EN TU CASA",
        "~/.config/GIMP",
        "Calisto anota esto desde el 26 dic. Lo anterior sale por nombre.",
    ] {
        assert_has(&texts, text);
    }
}

#[test]
fn an_appimage_card_lists_its_box() {
    let (mut app, source, calisto) = window();
    app.open_ficha("obsidian".to_owned());
    let targets = [Identity::AppImage {
        name: "obsidian".to_owned(),
    }];
    let created = section::read_created(source.as_ref(), calisto.as_ref(), &targets);
    app.apply(Message::FichaCreated {
        name: "obsidian".to_owned(),
        created: Box::new(created),
    });
    let texts = window_texts(&app, (WIDE.0, 2000.0));
    assert_has(
        &texts,
        "~/.local/share/calisto/homes/org.calisto.run.obsidian",
    );
}

#[test]
fn a_restore_in_part_keeps_the_rest_to_ask_for() {
    let (mut app, source, _) = window();
    plain(&mut app, &source, "zen-browser", "zen-browser");
    click(&mut app, quit::remove_key());
    play(&mut app, &source);
    let generation = app.quit().expect("page").generation;
    let restore = |generation| Message::Restored {
        generation,
        infos: vec![Path::new(FAKE_HOME).join(".config/zen")],
        failed: Some("busy".to_owned()),
    };
    // An answer for another page changes nothing.
    app.apply(restore(generation + 1));
    let before = window_texts(&app, WIDE);
    app.apply(restore(generation));
    let after = window_texts(&app, WIDE);
    assert_ne!(before, after);
    assert_has(&after, "Restaurar de la papelera");
}

#[test]
fn a_running_removal_offers_only_the_way_back() {
    let (mut app, source, _) = window();
    plain(&mut app, &source, "zen-browser", "zen-browser");
    click(&mut app, quit::remove_key());
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, "Volver");
    assert_lacks(&texts, "Solo quitar la app");
    assert_lacks(&texts, "Quitar y mover a la papelera");
    click(&mut app, quit::cancel_key());
    assert_eq!(app.screen(), Screen::Section);
}

#[test]
fn a_new_reading_keeps_what_was_ticked() {
    let (mut app, source, _) = window();
    plain(&mut app, &source, "zen-browser", "zen-browser");
    let marked = trash_paths(&app.quit().expect("page").job(true));
    click(&mut app, quit::check_key(0));
    let chosen = trash_paths(&app.quit().expect("page").job(true));
    assert_ne!(marked, chosen);
    click(&mut app, quit::retry_key());
    listed(&mut app);
    assert_eq!(trash_paths(&app.quit().expect("page").job(true)), chosen);
}

#[test]
fn maintenance_keeps_what_was_ticked_across_readings() {
    let (_, source, calisto) = window();
    calisto.set_footprint(Some(crate::fake::scripted_footprint()));
    let mut first = section::read_remains(source.as_ref(), calisto.as_ref());
    let Some(section::RemainsEvent::Changed(path, ticked)) =
        section::remains_event(&mut first, &UiEvent::Click(section::check_key(0)))
    else {
        panic!("a checkbox");
    };
    let mut second = section::read_remains(source.as_ref(), calisto.as_ref());
    second.keep(&std::collections::BTreeMap::from([(path, ticked)]));
    assert_eq!(first.rows, second.rows);
}

#[test]
fn a_folder_that_moved_in_part_is_said() {
    let (mut app, source, _) = window();
    plain(&mut app, &source, "zen-browser", "zen-browser");
    source.leave_partial(".cache/zen");
    click(&mut app, quit::remove_key());
    play(&mut app, &source);
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, "Parte de ~/.cache/zen sigue en su sitio");
    assert_has(&texts, "Quitada, con un fallo");
}

#[test]
fn an_old_reading_of_the_machine_is_taken_again_between_folders() {
    let (_, source, calisto) = window();
    let paths = [".config/zed", ".cache/zed"].map(|rel| Path::new(FAKE_HOME).join(rel));
    // gimp's folder is free only while gimp is not installed.
    let paths = [paths[0].clone(), Path::new(FAKE_HOME).join(".config/GIMP")];
    let removal = crate::jobs::Job::remove("gimp", "extra", &["gimp".to_owned()]).expect("job");
    source.run_step(&removal.steps[0], &Control::new(), &mut |_| {});
    source.reinstall_on_trash("gimp");
    let report = crate::panel::run::trash(
        source.as_ref(),
        calisto.as_ref(),
        &Control::new(),
        &paths,
        &Removed::default(),
        Duration::ZERO,
    );
    assert_eq!(report.moved.len(), 1, "{report:?}");
    assert_eq!(report.failed.len(), 1, "{report:?}");
}

#[test]
fn only_the_home_of_the_appimage_just_removed_is_free_of_calisto() {
    let (_, source, calisto) = window();
    let own = [Path::new(FAKE_HOME).join(".local/share/calisto/homes/org.calisto.run.obsidian")];
    let move_with = |gone| {
        crate::panel::run::trash(
            source.as_ref(),
            calisto.as_ref(),
            &Control::new(),
            &own,
            &Removed {
                appimage: gone,
                packages: &[],
            },
            Duration::ZERO,
        )
    };
    assert_eq!(move_with(None).moved.len(), 0);
    assert_eq!(move_with(Some("krita")).moved.len(), 0);
    assert_eq!(move_with(Some("obsidian")).moved.len(), 1);
}

#[test]
fn a_removal_that_fails_after_the_withdrawal_says_so() {
    let mut page = quit::Quit::new(
        quit::What {
            name: "Obsidian".to_owned(),
            targets: Vec::new(),
            job: crate::jobs::Job::trash(Vec::new()),
            also: Vec::new(),
            dependents: 0,
            freed: 0,
            appimage: Some(("obsidian".to_owned(), "obsidian".to_owned())),
        },
        1,
    );
    page.loaded(1, quit::Listing::default());
    page.started(7);
    page.report(7, &RunMsg::Withdrawn);
    page.finished(7, false);
    let area = (760.0, 520.0);
    let texts = texts_of(&surface_view(area, |cx| page.view(area, cx)));
    assert_has(&texts, "La app no se quitó");
}

#[test]
fn what_was_handed_and_cannot_be_read_is_said() {
    let (_, source, calisto) = window();
    calisto.set_portal_silent(true);
    let mut page = quit::What {
        name: "x".to_owned(),
        targets: Vec::new(),
        job: crate::jobs::Job::trash(Vec::new()),
        also: Vec::new(),
        dependents: 0,
        freed: 0,
        appimage: Some(("x".to_owned(), "no-such-profile".to_owned())),
    };
    page.name = "x".to_owned();
    let listing = quit::read(source.as_ref(), calisto.as_ref(), &page);
    assert!(listing.handed_unread);
}

#[test]
fn a_reinstalled_appimage_keeps_its_permissions() {
    let (_, source, calisto) = window();
    let profile = crate::appimage::installed(calisto.as_ref())
        .into_iter()
        .find(|item| item.key == "obsidian")
        .expect("installed")
        .profile;
    super::keep_withdrawal(source.as_ref(), &profile, true);
    let remains = section::read_remains(source.as_ref(), calisto.as_ref());
    assert!(remains.withdrawals.is_empty());
    // Only hidden: it is still pending, and the job forgets it.
    assert_eq!(source.kept().withdrawals, std::slice::from_ref(&profile));
    let job = crate::jobs::Job::withdraw("Obsidian", &profile);
    crate::panel::run::run_job(
        source.as_ref(),
        calisto.as_ref(),
        &job,
        &Control::new(),
        &mut |_| {},
    );
    assert!(source.kept().withdrawals.is_empty());
}

#[test]
fn a_silent_calisto_says_it_shows_the_last_inventory() {
    let (mut app, source, calisto) = window();
    let _ = section::read_remains(source.as_ref(), calisto.as_ref());
    calisto.set_footprint(None);
    plain(&mut app, &source, "zen-browser", "zen-browser");
    assert_has(
        &window_texts(&app, WIDE),
        "No se anota lo que crean las apps. Ves el último inventario guardado y coincidencias por nombre.",
    );
}

#[test]
fn a_choice_about_a_folder_that_is_gone_is_forgotten() {
    let path = Path::new(FAKE_HOME).join(".cache/zed");
    let (_, source, calisto) = window();
    calisto.set_footprint(Some(crate::fake::scripted_footprint()));
    let remains = section::read_remains(source.as_ref(), calisto.as_ref());
    let mut choices = std::collections::BTreeMap::from([(path.clone(), false)]);
    super::forget_unlisted(&mut choices, &remains.rows);
    assert_eq!(choices.len(), 1);
    source
        .trash(&path, &celestina_core::CancellationToken::new())
        .expect("moved");
    let remains = section::read_remains(source.as_ref(), calisto.as_ref());
    super::forget_unlisted(&mut choices, &remains.rows);
    assert!(choices.is_empty());
}

#[test]
fn cancelling_the_job_reaches_the_copy_to_the_trash() {
    let (_, source, calisto) = window();
    let paths = [Path::new(FAKE_HOME).join(".config/zed")];
    let control = Control::new();
    crate::panel::run::trash(
        source.as_ref(),
        calisto.as_ref(),
        &control,
        &paths,
        &Removed::default(),
        Duration::ZERO,
    );
    let token = source.trash_token().expect("a folder moved");
    assert!(!token.is_cancelled());
    control.cancel();
    assert!(token.is_cancelled());
}
