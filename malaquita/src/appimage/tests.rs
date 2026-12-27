// language-contract: product-copy
//! The `--install` path, the sheet and the job that follows Calisto, over scripted fakes.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use calisto_client::appimages::{CheckResult, Grants, Inspected, JobPhase, VersionRelation};
use calisto_client::profiles::{ProfileKey, X11Rule};
use calisto_client::{
    Action, ActionKind, ActionResult, Area, AreaView, CallError, FakeSource, Link, Reason, Source,
};
use celestina_ui::UiEvent;
use malaquita_core::run::RunEvent;
use malaquita_proto::{Event, Outcome};

use crate::{
    app::{Malaquita, Message, Screen},
    appimage::{ficha, run, sheet},
    args::{Args, Open},
    copy::{appimage as words, updates as words_updates},
    fake::Scripted,
    installed::{Installed, KindFilter, OriginFilter, Sort},
    jobs::{Job, Step},
    panel::run::{run_job, Control, RunMsg},
    panel::{Panel, PanelAction},
    section::{Section, SectionView},
    tests::{assert_has, assert_lacks, env_with, surface_view, texts_of, window_texts, WIDE},
    updates::{Updates, UpdatesRead},
};

const PATH: &str = "/nowhere/Demo.AppImage";

fn inspected(relation: Option<VersionRelation>) -> Inspected {
    let mut found: Inspected = serde_json::from_str(super::SCRIPTED_INSPECTED).expect("json");
    found.name = "demo".to_owned();
    found.display = "Demo".to_owned();
    found.version = Some("2.0".to_owned());
    match relation {
        None => found.exists = None,
        Some(relation) => {
            if let Some(exists) = &mut found.exists {
                exists.version = Some("1.0".to_owned());
                exists.relation = relation;
            }
        }
    }
    found
}

fn window() -> (Malaquita, Arc<FakeSource>) {
    let calisto = Arc::new(FakeSource::preview());
    let app = Malaquita::new(env_with(Arc::new(Scripted::new()), Arc::clone(&calisto)));
    (app, calisto)
}

/// Answers the sheet on screen as its worker would.
fn answer(app: &mut Malaquita, calisto: &FakeSource, path: &str) {
    let generation = app.generation_for_test();
    let answer = calisto
        .appimage_inspect(path)
        .map_err(|e| calisto_client::copy::call_error(&e));
    app.apply(Message::Inspected {
        generation,
        answer: Box::new(answer),
    });
}

fn shown(relation: Option<VersionRelation>) -> (Malaquita, Arc<FakeSource>) {
    let (mut app, calisto) = window();
    calisto.set_inspected(PATH, Ok(inspected(relation)));
    app.open_appimage(PathBuf::from(PATH));
    answer(&mut app, &calisto, PATH);
    (app, calisto)
}

fn click(app: &mut Malaquita, key: celestina_ui::Key) {
    app.dispatch(&UiEvent::Click(key));
}

fn queued(app: &Malaquita) -> Option<Action> {
    let job = &app.panel().current()?.job;
    match job.steps.first()? {
        Step::Appimage(action) => Some(action.clone()),
        _ => None,
    }
}

#[test]
fn the_install_path_travels_canonical_through_the_hand_off() {
    let args = Args::parse(["--install", "/nowhere/a b/Demo.AppImage"]).expect("args");
    let open = args.open();
    assert_eq!(
        open.install,
        Some(PathBuf::from("/nowhere/a b/Demo.AppImage"))
    );
    assert_eq!(Open::from_words(&open.words()), open);
    let inline = Args::parse(["--install=Demo.AppImage"]).expect("args");
    assert!(inline.open().install.is_some_and(|p| p.is_absolute()));
    assert!(Args::parse(["--install"]).is_err());
}

#[test]
fn a_hand_off_opens_the_sheet_under_instalados() {
    let (mut app, _) = window();
    app.open(&Open {
        install: Some(PathBuf::from(PATH)),
        ..Open::default()
    });
    assert_eq!(app.screen(), Screen::Appimage);
    assert_eq!(app.section(), Section::Installed);
    assert_has(&window_texts(&app, WIDE), words::READING_TITLE);
    assert!(app.go_back());
    assert!(app.sheet().is_none());
}

#[test]
fn an_unsigned_sheet_has_nothing_checked_and_sends_nothing_extra() {
    let (mut app, _) = shown(None);
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, words::UNSIGNED);
    assert_has(&texts, "Instalar Demo");
    assert_eq!(app.sheet().map(|s| s.choices()), Some(Default::default()));
    click(&mut app, sheet::install_key());
    let Some(Action::AppimageInstall {
        grants, replace, ..
    }) = queued(&app)
    else {
        panic!("no install queued");
    };
    assert!(!grants.network && !grants.dri && !grants.pulseaudio && !replace);
    assert!(app.sheet().is_none());
}

#[test]
fn a_checked_permission_travels_and_a_new_sheet_starts_off() {
    let (mut app, calisto) = shown(None);
    click(&mut app, sheet::permission_key(0));
    assert!(app.sheet().is_some_and(|s| s.choices().network));
    app.open_appimage(PathBuf::from(PATH));
    answer(&mut app, &calisto, PATH);
    assert_eq!(app.sheet().map(|s| s.choices()), Some(Default::default()));
    click(&mut app, sheet::permission_key(0));
    click(&mut app, sheet::install_key());
    assert!(matches!(
        queued(&app),
        Some(Action::AppimageInstall { grants, .. }) if grants.network && !grants.dri
    ));
}

#[test]
fn an_installed_version_has_no_install_button() {
    let (mut app, _) = shown(Some(VersionRelation::Same));
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, "Ya la tienes (1.0).");
    assert_lacks(&texts, "Instalar");
    click(&mut app, sheet::install_key());
    assert!(app.panel().current().is_none());
}

#[test]
fn an_older_file_says_so_and_offers_it_by_number() {
    let (app, _) = shown(Some(VersionRelation::Older));
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, "Instalar la 2.0");
    assert_lacks(&texts, words::PERMISSIONS);
}

#[test]
fn a_refusal_is_said() {
    let (mut app, calisto) = window();
    calisto.set_inspected(PATH, Err(Reason::Type1));
    app.open_appimage(PathBuf::from(PATH));
    answer(&mut app, &calisto, PATH);
    assert_has(&window_texts(&app, WIDE), &words::refusal(&Reason::Type1));
}

#[test]
fn a_late_answer_for_an_older_file_is_dropped() {
    let (mut app, calisto) = window();
    calisto.set_inspected(PATH, Ok(inspected(None)));
    app.open_appimage(PathBuf::from(PATH));
    let stale = app.generation_for_test();
    app.open_appimage(PathBuf::from("/nowhere/Other.AppImage"));
    app.apply(Message::Inspected {
        generation: stale,
        answer: Box::new(Ok(Ok(inspected(None)))),
    });
    assert_has(&window_texts(&app, WIDE), words::READING_TITLE);
}

#[test]
fn a_second_file_replaces_the_sheet_and_leaves_the_job_running() {
    let (mut app, calisto) = shown(None);
    click(&mut app, sheet::install_key());
    app.open_appimage(PathBuf::from("/nowhere/Other.AppImage"));
    answer(&mut app, &calisto, "/nowhere/Other.AppImage");
    assert!(app.panel().running());
    assert!(app.ask_close());
    assert!(matches!(
        app.dialog(),
        Some(crate::dialogs::Dialog::CloseAppimage)
    ));
}

fn install_action() -> Action {
    Action::AppimageInstall {
        path: PATH.to_owned(),
        sha256: inspected(None).sha256,
        replace: false,
        grants: Grants {
            network: false,
            dri: false,
            pulseaudio: false,
        },
    }
}

fn staged() -> FakeSource {
    let fake = FakeSource::preview();
    fake.set_inspected(PATH, Ok(inspected(None)));
    fake
}

fn follow(
    fake: &FakeSource,
    control: &Control,
    mut between: impl FnMut(&FakeSource),
) -> (Outcome, Vec<JobPhase>) {
    let mut phases = Vec::new();
    let outcome = run::run(
        fake,
        &install_action(),
        control,
        &mut |event| {
            if let RunEvent::Appimage { phase, .. } = event {
                phases.push(phase);
            }
        },
        &mut |_: Duration| between(fake),
    );
    (outcome, phases)
}

#[test]
fn a_job_is_followed_to_its_end_or_to_its_failure() {
    let fake = staged();
    let (outcome, phases) = follow(&fake, &Control::default(), FakeSource::advance_job);
    assert_eq!(outcome, Outcome::Done);
    assert_eq!(phases.first(), Some(&JobPhase::Download));
    assert_eq!(phases.last(), Some(&JobPhase::Switch));

    let fake = staged();
    let (outcome, _) = follow(&fake, &Control::default(), |f| f.fail_job(Reason::Detected));
    assert_eq!(
        outcome,
        Outcome::Failed {
            message: words::refusal(&Reason::Detected)
        }
    );

    let fake = staged();
    let (outcome, _) = follow(&fake, &Control::default(), FakeSource::review_job);
    assert_eq!(
        outcome,
        Outcome::Failed {
            message: words::REVIEW_NEEDED.to_owned()
        }
    );
}

#[test]
fn a_cancel_reaches_calisto_and_ends_cancelled() {
    let fake = staged();
    let control = Control::default();
    control.cancel();
    let (outcome, _) = follow(&fake, &control, |_| {});
    assert_eq!(outcome, Outcome::Cancelled);
    assert!(fake.appimages().iter().all(|a| a.key != "demo"));
}

#[test]
fn a_refused_request_says_why() {
    let fake = FakeSource::preview();
    let (outcome, _) = follow(&fake, &Control::default(), |_| {});
    assert_eq!(
        outcome,
        Outcome::Failed {
            message: words::refusal(&Reason::NotAppimage)
        }
    );
}

/// The fake, whose link drops when told to.
struct Flaky {
    fake: FakeSource,
    down: AtomicBool,
}

impl Source for Flaky {
    fn link(&self) -> Link {
        if self.down.load(Ordering::Relaxed) {
            Link::Stopped
        } else {
            self.fake.link()
        }
    }
    fn actions(&self) -> Vec<ActionKind> {
        self.fake.actions()
    }
    fn area(&self, area: Area) -> AreaView {
        self.fake.area(area)
    }
    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        self.fake.act(actions, dry_run)
    }
    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.fake.undo(id)
    }
}

#[test]
fn a_calisto_that_dies_mid_job_ends_the_step_in_error() {
    let flaky = Flaky {
        fake: staged(),
        down: AtomicBool::new(false),
    };
    let mut looks = 0;
    let outcome = run::run(
        &flaky,
        &install_action(),
        &Control::default(),
        &mut |_| {},
        &mut |_| {
            flaky.down.store(true, Ordering::Relaxed);
            looks += 1;
            assert!(looks < 100, "the step never ended");
        },
    );
    assert_eq!(
        outcome,
        Outcome::Failed {
            message: words::LOST.to_owned()
        }
    );
}

/// The sheet offers only the keys a profile can take.
#[test]
fn the_scripted_sample_offers_network_and_graphics() {
    let keys: Vec<ProfileKey> = inspected(None)
        .proposals
        .into_iter()
        .map(|p| p.key)
        .collect();
    assert_eq!(keys, [ProfileKey::Network, ProfileKey::Dri]);
}

#[test]
fn appimage_rows_mix_into_instalados_and_the_filter_keeps_them() {
    let calisto = Arc::new(FakeSource::preview());
    let mut page = Installed::new(env_with(Arc::new(Scripted::new()), calisto));
    page.loaded(Ok(Default::default()));
    let names = |page: &Installed| -> Vec<String> {
        page.visible().iter().map(|r| r.name.clone()).collect()
    };
    let all = names(&page);
    assert_eq!(all.len(), 5);
    assert!(all.iter().any(|n| n == "Obsidian"));
    page.set_filters(OriginFilter::Appimage, KindFilter::Explicit, Sort::Name);
    assert_eq!(names(&page).len(), 5);
    page.set_filters(OriginFilter::Repo, KindFilter::Explicit, Sort::Name);
    assert!(names(&page).is_empty());
}

#[test]
fn a_card_without_previous_offers_no_rollback() {
    let (mut app, _) = window();
    app.open_ficha("krita".to_owned());
    assert_lacks(&window_texts(&app, WIDE), words::ROLLBACK);
    click(&mut app, ficha::rollback_key());
    assert!(app.panel().current().is_none());
}

#[test]
fn a_running_app_keeps_the_rollback_and_warns() {
    let (mut app, calisto) = window();
    let mut items = calisto.appimages();
    let obsidian = items
        .iter_mut()
        .find(|a| a.key == "obsidian")
        .expect("item");
    assert!(obsidian.previous.is_some());
    app.open_ficha("obsidian".to_owned());
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, words::ROLLBACK);
    assert_has(
        &texts,
        &words::previous(Some("1.9.4"), &crate::copy::size::binary(118_000_000)),
    );
    click(&mut app, ficha::rollback_key());
    assert!(matches!(
        queued(&app),
        Some(Action::AppimageRollback { name }) if name == "obsidian"
    ));
}

#[test]
fn removal_asks_first_and_cancel_removes_nothing() {
    let (mut app, _) = window();
    app.open_ficha("krita".to_owned());
    click(&mut app, ficha::remove_key());
    assert_eq!(app.screen(), Screen::Quit);
    let job = app.quit().expect("the removal page").job(false);
    assert!(matches!(
        &job.steps[..],
        [Step::Withdraw(_), Step::Appimage(Action::AppimageRemove { name })] if name == "krita"
    ));
    click(&mut app, crate::leftovers::quit::cancel_key());
    assert_eq!(app.screen(), Screen::Ficha);
    assert!(app.panel().current().is_none());
}

#[test]
fn the_card_names_permissions_and_opens_barita_on_the_profile() {
    let (mut app, _) = window();
    app.open_ficha("muestra".to_owned());
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, words::PERMISSIONS_HELD);
    assert_has(&texts, &words::detected(Some("Eicar-Test-Signature")));
    assert_has(&texts, &words::refusal(&Reason::Detected));
    assert_eq!(
        crate::source::profile_argv("muestra"),
        ["--page", "permisos", "--app", "calisto:muestra"]
    );
}

#[test]
fn closing_a_failure_sends_the_dismiss_and_a_gone_item_closes_the_card() {
    let (mut app, calisto) = window();
    app.open_ficha("muestra".to_owned());
    calisto
        .act(
            &[Action::AppimageDismiss {
                name: "muestra".to_owned(),
            }],
            false,
        )
        .expect("dismissed");
    app.apply(Message::CalistoChanged);
    assert_lacks(
        &window_texts(&app, WIDE),
        &words::refusal(&Reason::Detected),
    );
    calisto
        .act(
            &[Action::AppimageRemove {
                name: "muestra".to_owned(),
            }],
            false,
        )
        .expect("removed");
    app.apply(Message::CalistoChanged);
    assert_eq!(app.screen(), Screen::Section);
}

fn updates_page(calisto: &Arc<FakeSource>) -> Updates {
    let mut page = Updates::new(env_with(Arc::new(Scripted::new()), Arc::clone(calisto)));
    page.read(Default::default());
    page
}

#[test]
fn the_group_counts_what_can_update_without_the_ones_in_review() {
    let calisto = Arc::new(FakeSource::preview());
    let page = updates_page(&calisto);
    assert_eq!(page.badge(), 1);
    let job = page.update_all_job();
    assert!(matches!(
        &job.steps[..],
        [Step::Appimage(Action::AppimageUpdate { name })] if name == "krita"
    ));
    let view = surface_view(WIDE, |cx| page.view(WIDE, cx));
    let texts = texts_of(&view);
    assert_has(&texts, words_updates::APPIMAGE);
    assert_has(&texts, words::REVIEW);
    assert_has(&texts, "5.2.9 → 5.2.10 · desde download.kde.org");
}

#[test]
fn appimage_updates_come_after_the_other_groups() {
    use celestina_updates::{Origin, Package, Snapshot};
    let calisto = Arc::new(FakeSource::preview());
    let mut page = updates_page(&calisto);
    page.read(UpdatesRead {
        snapshot: Snapshot {
            packages: vec![Package {
                name: "org.example.App".to_owned(),
                from: "1".to_owned(),
                to: "2".to_owned(),
                origin: Origin::Flatpak,
            }],
            ..Snapshot::default()
        },
        ..UpdatesRead::default()
    });
    let job = page.update_all_job();
    assert!(matches!(job.steps.first(), Some(Step::Helper(_))));
    assert!(matches!(job.steps.last(), Some(Step::Appimage(_))));
}

#[test]
fn a_step_in_review_does_not_stop_the_ones_after_it() {
    let calisto = FakeSource::preview();
    let update = |name: &str| Action::AppimageUpdate {
        name: name.to_owned(),
    };
    // `kdenlive` needs review and is refused; `krita` still runs.
    let job = Job::appimage_updates(vec![update("kdenlive"), update("krita")]);
    let mut steps = Vec::new();
    let source = Scripted::new();
    std::thread::scope(|scope| {
        let done = scope.spawn(|| {
            run_job(&source, &calisto, &job, &Control::default(), &mut |msg| {
                if let RunMsg::Step(n) = msg {
                    steps.push(n);
                }
            })
        });
        while !done.is_finished() {
            calisto.advance_job();
            std::thread::sleep(Duration::from_millis(50));
        }
        let outcome = done.join().expect("worker");
        assert!(
            matches!(&outcome, Outcome::Failed { message } if message.starts_with("kdenlive: "))
        );
    });
    assert_eq!(steps, [0, 1]);
}

#[test]
fn a_failed_check_is_said_on_its_row_and_one_retry_keeps_the_others() {
    let calisto = Arc::new(FakeSource::preview());
    let mut page = updates_page(&calisto);
    let result = |name: &str, error: Option<&str>| CheckResult {
        name: name.to_owned(),
        available: None,
        error: error.map(str::to_owned),
    };
    page.checked(
        None,
        Ok(Ok(vec![
            result("krita", Some("timeout")),
            result("obsidian", Some("timeout")),
        ])),
    );
    page.checked(
        Some("krita".to_owned()),
        Ok(Ok(vec![result("krita", None)])),
    );
    let view = surface_view(WIDE, |cx| page.view(WIDE, cx));
    let texts = texts_of(&view);
    assert_has(&texts, &words_updates::check_failed(Some("github.com")));
    assert_lacks(
        &texts,
        &words_updates::check_failed(Some("download.kde.org")),
    );
    page.checked(None, Err("down".to_owned()));
    let view = surface_view(WIDE, |cx| page.view(WIDE, cx));
    assert_has(&texts_of(&view), words_updates::NOT_CHECKED);
}

#[test]
fn without_calisto_the_other_groups_stay_and_it_is_said() {
    let calisto = Arc::new(FakeSource::preview().with_link(Link::Absent));
    let page = updates_page(&calisto);
    let view = surface_view(WIDE, |cx| page.view(WIDE, cx));
    assert_has(&texts_of(&view), words_updates::CALISTO_DOWN);
}

/// The sheet of an image that needs X11, with the bridge in `ready`.
fn x11_sheet(ready: Option<bool>) -> Malaquita {
    let (mut app, calisto) = window();
    calisto.set_x11_ready(ready);
    let mut found = inspected(None);
    found.x11 = Some(X11Rule::LoadsX11Only);
    calisto.set_inspected(PATH, Ok(found));
    app.open_appimage(PathBuf::from(PATH));
    answer(&mut app, &calisto, PATH);
    app
}

#[test]
fn an_image_that_needs_x11_is_offered_only_with_a_server_of_its_own() {
    let mut app = x11_sheet(Some(true));
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, words::WINDOWS);
    assert_has(&texts, words::OWN_X11);
    assert_has(&texts, "Instalar");
    click(&mut app, sheet::install_key());
    assert!(matches!(queued(&app), Some(Action::AppimageInstall { .. })));

    for (ready, note) in [
        (
            Some(false),
            "Necesita X11, y falta «xwayland-satellite» para darle uno propio. No se puede instalar.",
        ),
        (None, "Necesita X11. Hace falta Calisto 0.12 o posterior."),
    ] {
        let mut app = x11_sheet(ready);
        let texts = window_texts(&app, WIDE);
        assert_has(&texts, note);
        assert_has(&texts, words::CLOSE);
        assert_lacks(&texts, "Instalar");
        assert_lacks(&texts, words::PERMISSIONS);
        assert_lacks(&texts, words::WINDOWS);
        click(&mut app, sheet::install_key());
        assert!(app.panel().current().is_none(), "{ready:?}");
    }
}

#[test]
fn a_job_cancelled_elsewhere_is_not_reported_as_done() {
    let fake = staged();
    let mut looks = 0;
    let (outcome, _) = follow(&fake, &Control::default(), |f| {
        looks += 1;
        if looks == 1 {
            let cancel = Action::AppimageCancel {
                name: "demo".to_owned(),
            };
            f.act(&[cancel], false).expect("cancelled");
        }
    });
    assert_eq!(outcome, Outcome::Cancelled);
}

#[test]
fn a_failed_first_install_is_not_listed_and_can_be_closed() {
    let calisto = Arc::new(staged());
    let outcome = follow(&calisto, &Control::default(), |f| {
        f.fail_job(Reason::Detected)
    })
    .0;
    assert!(matches!(outcome, Outcome::Failed { .. }));
    let mut page = Installed::new(env_with(Arc::new(Scripted::new()), Arc::clone(&calisto)));
    page.loaded(Ok(Default::default()));
    assert_eq!(page.visible().len(), 5);
    let view = surface_view(WIDE, |cx| page.view(WIDE, cx));
    assert_has(
        &texts_of(&view),
        &words::not_installed("Demo", &words::refusal(&Reason::Detected)),
    );
}

#[test]
fn a_check_turned_off_in_calisto_says_so() {
    let calisto = Arc::new(FakeSource::preview());
    calisto.set_check_refusal(Some(Reason::Disabled));
    let mut page = updates_page(&calisto);
    page.checked(
        None,
        calisto
            .appimage_check(None)
            .map_err(|e| calisto_client::copy::call_error(&e)),
    );
    let view = surface_view(WIDE, |cx| page.view(WIDE, cx));
    let texts = texts_of(&view);
    assert_has(&texts, words_updates::CHECK_OFF);
    assert_lacks(&texts, &words_updates::check_failed(Some("github.com")));
}

#[test]
fn a_missing_file_is_said() {
    let calisto = FakeSource::preview();
    let answer = crate::app::inspect(&calisto, std::path::Path::new(PATH));
    assert_eq!(answer, Err(words::MISSING.to_owned()));
}

#[test]
fn a_calisto_that_restarts_mid_job_is_not_a_cancel() {
    let flaky = Flaky {
        fake: staged(),
        down: AtomicBool::new(false),
    };
    let mut looks = 0;
    let outcome = run::run(
        &flaky,
        &install_action(),
        &Control::default(),
        &mut |_| {},
        &mut |_| {
            looks += 1;
            if looks == 2 {
                // Down, and the job is gone when it comes back.
                flaky.down.store(true, Ordering::Relaxed);
                let cancel = Action::AppimageCancel {
                    name: "demo".to_owned(),
                };
                flaky.fake.act(&[cancel], false).expect("gone");
            }
            if looks == 5 {
                flaky.down.store(false, Ordering::Relaxed);
            }
            assert!(looks < 100, "the step never ended");
        },
    );
    assert_eq!(
        outcome,
        Outcome::Failed {
            message: words::LOST.to_owned()
        }
    );
}

#[test]
fn a_retry_runs_only_what_failed() {
    let update = |name: &str| Action::AppimageUpdate {
        name: name.to_owned(),
    };
    let mut panel = Panel::new();
    let started = panel
        .enqueue(Job::appimage_updates(vec![
            update("kdenlive"),
            update("krita"),
        ]))
        .expect("started");
    panel.apply(
        started.id,
        vec![
            RunMsg::Step(0),
            RunMsg::Failed(0),
            RunMsg::Step(1),
            RunMsg::Event(RunEvent::Event(Event::Result {
                outcome: Outcome::Failed {
                    message: "kdenlive".to_owned(),
                },
            })),
        ],
    );
    let Some(PanelAction::Retry(job)) = panel.event(&UiEvent::Click(crate::panel::retry_key()))
    else {
        panic!("no retry");
    };
    assert!(matches!(
        &job.steps[..],
        [Step::Appimage(Action::AppimageUpdate { name })] if name == "kdenlive"
    ));
}

#[test]
fn closing_the_link_keeps_the_card_open() {
    let calisto = Arc::new(FakeSource::preview().with_link(Link::Stopped));
    let mut app = Malaquita::new(env_with(Arc::new(Scripted::new()), calisto));
    // The real client empties its areas when the link drops; a name the fake lacks reads so.
    app.open_ficha("gone".to_owned());
    app.apply(Message::CalistoChanged);
    assert_eq!(app.screen(), Screen::Ficha);
    let texts = window_texts(&app, WIDE);
    assert_has(&texts, words::UNREAD_TITLE);
    assert_lacks(&texts, words::GONE_TITLE);
}

#[test]
fn calisto_switched_off_is_said_as_such() {
    let calisto = Arc::new(FakeSource::preview().with_link(Link::Disabled));
    let page = updates_page(&calisto);
    let view = surface_view(WIDE, |cx| page.view(WIDE, cx));
    assert_has(&texts_of(&view), words_updates::CALISTO_OFF);
}

#[test]
fn the_switch_of_one_app_does_not_lock_cancel_for_the_next() {
    let update = |name: &str| Action::AppimageUpdate {
        name: name.to_owned(),
    };
    let mut panel = Panel::new();
    let started = panel
        .enqueue(Job::appimage_updates(vec![
            update("krita"),
            update("obsidian"),
        ]))
        .expect("started");
    let switch = RunEvent::Appimage {
        phase: JobPhase::Switch,
        done: 0,
        total: None,
    };
    panel.apply(started.id, vec![RunMsg::Step(0), RunMsg::Event(switch)]);
    assert!(panel.current().is_some_and(|c| c.committed));
    panel.apply(started.id, vec![RunMsg::Step(1)]);
    assert!(panel.current().is_some_and(|c| !c.committed));
}

#[test]
fn a_cancel_before_anything_is_sent_sends_nothing() {
    let fake = FakeSource::preview();
    let control = Control::default();
    control.cancel();
    let outcome = run::run(
        &fake,
        &Action::AppimageRemove {
            name: "krita".to_owned(),
        },
        &control,
        &mut |_| {},
        &mut |_| {},
    );
    assert_eq!(outcome, Outcome::Cancelled);
    assert!(fake.appimages().iter().any(|a| a.key == "krita"));
}
