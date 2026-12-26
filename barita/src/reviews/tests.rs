//! AUR: the group of pending reviews, the review sheet and its calls, over the preview's data and
//! simulated sources. No test opens Calisto's socket.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

use calisto_client::{
    Action, ActionKind, ActionResult, Area, AreaState, AreaView, CallError, FakeSource, Item, Link,
    Reason, ResultStatus, Source, NEEDS_NEWER,
};
use celestina_app::{
    controls::testing::{laid_out, texts},
    ControlSurface, SurfaceLook, UiEvent, View,
};
use celestina_paint::Theme;
use celestina_ui::{Key, Tree};

use super::{sheet, sheet::approvable, Outcome, Reviews, PENDING_ROW};
use crate::{
    app::{Barita, Section},
    clock::Zone,
    copy,
    source::{Env, Workers},
    widgets::{id_of, row_key},
};

const WIDE: (f32, f32) = (960.0, 640.0);
const NARROW: (f32, f32) = (640.0, 420.0);
const SERIOUS: &str = "it87-dkms-git";
const MILD: &str = "google-chrome";

/// How the simulated source bends what the fake says.
#[derive(Clone, Copy)]
enum Bend {
    Plain,
    /// The service speaks protocol 3: the area needs a newer Calisto.
    Old,
    /// Calisto cannot read its pending directory.
    Stopped,
    /// Every review lists more hosts than fit.
    HostsMore(u32),
}

/// The fake behind a spy that records the batches of `act`.
struct Spy {
    inner: Arc<FakeSource>,
    bend: Bend,
    acts: Mutex<Vec<Vec<Action>>>,
}

impl Spy {
    fn new(bend: Bend) -> Arc<Spy> {
        Arc::new(Spy {
            inner: Arc::new(FakeSource::preview()),
            bend,
            acts: Mutex::new(Vec::new()),
        })
    }

    fn acts(&self) -> usize {
        self.acts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

/// The spy as a source the pages can hold, while the test keeps its own handle.
struct Handle(Arc<Spy>);

impl Source for Handle {
    fn link(&self) -> Link {
        self.0.inner.link()
    }
    fn actions(&self) -> Vec<ActionKind> {
        self.0.inner.actions()
    }
    fn area(&self, area: Area) -> AreaView {
        let mut view = self.0.inner.area(area);
        if area != Area::AurPending {
            return view;
        }
        match self.0.bend {
            Bend::Plain => {}
            Bend::Old => {
                view = AreaView {
                    state: AreaState::Unavailable,
                    reason: Some(NEEDS_NEWER.to_owned()),
                    ..AreaView::default()
                };
            }
            Bend::Stopped => {
                view = AreaView {
                    state: AreaState::Unavailable,
                    reason: Some("cannot read the pending directory".to_owned()),
                    ..AreaView::default()
                };
            }
            Bend::HostsMore(more) => {
                for item in &mut view.items {
                    if let Item::AurPending(review) = item {
                        review.hosts_more = more;
                    }
                }
            }
        }
        view
    }
    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        self.0
            .acts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(actions.to_vec());
        self.0.inner.act(actions, dry_run)
    }
    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.0.inner.undo(id)
    }
}

fn env_of(spy: &Arc<Spy>) -> Env {
    Env {
        source: Arc::new(Handle(Arc::clone(spy))),
        workers: Workers::new(),
        zone: Zone::utc(),
    }
}

fn build(size: (f32, f32), make: impl FnOnce(&celestina_app::ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), make)
}

/// Every text of the page at `size`, laid out too so a layout that cannot be solved fails here.
fn page_texts(r: &Reviews, env: &Env, size: (f32, f32)) -> Vec<String> {
    let view = build(size, |cx| r.view(env, cx));
    let mut out = Vec::new();
    texts(&view, &mut out);
    let _ = laid_out(build(size, |cx| r.view(env, cx)), size);
    out
}

fn has(found: &[String], text: &str) -> bool {
    found.iter().any(|t| t == text)
}

#[track_caller]
fn assert_has(found: &[String], text: &str) {
    assert!(has(found, text), "no {text:?} in {found:#?}");
}

fn click(key: Key) -> UiEvent {
    UiEvent::Click(key)
}

/// Opens the sheet of `base` from its row and draws it once, so the review is pinned.
fn open(r: &mut Reviews, env: &Env, base: &str) {
    let handled = r.handle(&click(row_key(PENDING_ROW, id_of(base))), env, None);
    assert!(handled.taken, "no row for {base}");
    let _ = page_texts(r, env, WIDE);
}

fn drive(r: &mut Reviews, env: &Env, ev: &UiEvent) -> Outcome {
    let handled = r.handle(ev, env, None);
    match handled.job {
        Some(job) => r.settle(job.run()),
        None => Outcome::Quiet,
    }
}

fn type_name(r: &mut Reviews, env: &Env, text: &str) {
    let handled = r.handle(&UiEvent::FieldChanged(sheet::TYPED), env, Some(text));
    assert!(handled.taken);
}

fn waiting(env: &Env) -> u32 {
    Reviews::waiting(env)
}

#[test]
fn the_page_lists_the_pending_reviews_above_the_approvals() {
    let spy = Spy::new(Bend::Plain);
    let env = env_of(&spy);
    let r = Reviews::new();
    for size in [WIDE, NARROW] {
        let found = page_texts(&r, &env, size);
        assert_has(&found, &copy::reviews::PENDING.to_uppercase());
        assert_has(&found, SERIOUS);
        assert_has(&found, MILD);
        assert_has(&found, copy::reviews::CHIP_SERIOUS);
        assert_has(&found, copy::reviews::CHIP_MILD);
    }
    assert_eq!(waiting(&env), 2);
    let app = Barita::new(env);
    assert_eq!(app.badge(Section::Reviews), 2);
}

#[test]
fn a_service_without_protocol_4_shows_no_group() {
    let spy = Spy::new(Bend::Old);
    let env = env_of(&spy);
    let found = page_texts(&Reviews::new(), &env, WIDE);
    assert!(!has(&found, &copy::reviews::PENDING.to_uppercase()));
    assert!(!has(&found, copy::reviews::STOPPED_TITLE));
    assert_has(&found, copy::reviews::HINT_TERMINAL);
    assert_eq!(waiting(&env), 0);
}

#[test]
fn an_unreadable_area_says_calisto_stopped_the_review() {
    let spy = Spy::new(Bend::Stopped);
    let env = env_of(&spy);
    let found = page_texts(&Reviews::new(), &env, WIDE);
    assert_has(&found, copy::reviews::STOPPED_TITLE);
}

#[test]
fn approve_is_off_until_the_typed_name_matches_when_a_finding_is_serious() {
    let spy = Spy::new(Bend::Plain);
    let env = env_of(&spy);
    let area = env.source.area(Area::AurPending);
    let serious = crate::source::pending_reviews(&area)
        .into_iter()
        .find(|r| r.pkgbase == SERIOUS)
        .cloned()
        .expect("serious review");
    let mild = crate::source::pending_reviews(&area)
        .into_iter()
        .find(|r| r.pkgbase == MILD)
        .cloned()
        .expect("mild review");
    assert!(serious.is_serious() && !mild.is_serious());
    for typed in [
        "",
        "it87",
        "IT87-DKMS-GIT",
        "it87-dkms-git ",
        " it87-dkms-git",
    ] {
        assert!(!approvable(&serious, typed), "{typed:?}");
    }
    assert!(approvable(&serious, SERIOUS));
    assert!(approvable(&mild, ""));

    // Through the sheet: a click on «Aprobar» does nothing until the name is typed.
    let mut r = Reviews::new();
    open(&mut r, &env, SERIOUS);
    assert!(r
        .handle(&click(sheet::approve_key()), &env, None)
        .job
        .is_none());
    type_name(&mut r, &env, "it87-dkms");
    assert!(r
        .handle(&click(sheet::approve_key()), &env, None)
        .job
        .is_none());
    type_name(&mut r, &env, SERIOUS);
    let outcome = drive(&mut r, &env, &click(sheet::approve_key()));
    assert_eq!(
        outcome,
        Outcome::Said {
            text: copy::reviews::approved(SERIOUS),
            undoable: true
        }
    );
    assert_eq!(spy.acts(), 1);
    assert!(r.sheet_of().is_none(), "the sheet closes when it is done");
    assert_eq!(waiting(&env), 1);

    // A mild review needs nothing typed.
    open(&mut r, &env, MILD);
    let outcome = drive(&mut r, &env, &click(sheet::approve_key()));
    assert!(matches!(outcome, Outcome::Said { .. }), "{outcome:?}");
}

#[test]
fn the_sheet_shows_hosts_findings_and_the_ways_out() {
    let spy = Spy::new(Bend::Plain);
    let env = env_of(&spy);
    let mut r = Reviews::new();
    open(&mut r, &env, SERIOUS);
    for size in [WIDE, NARROW] {
        let found = page_texts(&r, &env, size);
        assert_has(&found, &copy::reviews::sheet_title(SERIOUS));
        assert_has(&found, "codeberg.org");
        assert_has(&found, copy::reviews::HOST_NEW);
        assert_has(&found, copy::reviews::HOST_KNOWN);
        assert_has(&found, copy::reviews::FOOT_SERIOUS);
    }
    let wide = page_texts(&r, &env, (960.0, 1400.0));
    assert_has(&wide, copy::reviews::rule_title("install_script_changed"));
    assert_has(&wide, "it87-dkms-git.install:8");
    assert_has(&wide, copy::reviews::rule_title("unverified_source"));
    assert_has(&wide, copy::reviews::VIEW_PKGBUILD);
    // «Ver PKGBUILD» hands the package folder to the opener; nothing else happens.
    let handled = r.handle(&click(sheet::pkgbuild_key()), &env, None);
    assert_eq!(
        handled.folder.as_deref().and_then(|p| p.to_str()),
        Some("/home/user/.cache/paru/clone/it87-dkms-git")
    );
    assert!(handled.job.is_none());
    assert_eq!(spy.acts(), 0);
    // Back closes the sheet.
    assert!(r.handle(&click(sheet::back_key()), &env, None).taken);
    assert!(r.sheet_of().is_none());
}

#[test]
fn approve_refuses_on_hash_mismatch() {
    let spy = Spy::new(Bend::Plain);
    let env = env_of(&spy);
    let mut r = Reviews::new();
    open(&mut r, &env, MILD);
    // The person presses «Aprobar» on what they read...
    let handled = r.handle(&click(sheet::approve_key()), &env, None);
    let job = handled.job.expect("an approval starts");
    // ...and the package is edited before Calisto answers.
    assert!(spy.inner.edit_pending(MILD));
    let outcome = r.settle(job.run());
    assert_eq!(
        outcome,
        Outcome::Failed(
            calisto_client::copy::reason(&ResultStatus::Refused, Some(&Reason::Changed)).to_owned()
        )
    );
    let found = page_texts(&r, &env, WIDE);
    assert_has(&found, copy::reviews::CHANGED_TITLE);
    assert_has(&found, copy::reviews::RELOAD);
    assert_eq!(waiting(&env), 2, "nothing was approved");
    // Nothing runs again until the person reads the package again.
    assert!(r
        .handle(&click(sheet::approve_key()), &env, None)
        .job
        .is_none());
    assert!(r
        .handle(&click(sheet::reject_key()), &env, None)
        .job
        .is_none());
    assert_eq!(spy.acts(), 1);
    assert!(r.handle(&click(sheet::reload_key()), &env, None).taken);
    let found = page_texts(&r, &env, WIDE);
    assert!(!has(&found, copy::reviews::CHANGED_TITLE));
    let outcome = drive(&mut r, &env, &click(sheet::approve_key()));
    assert!(matches!(outcome, Outcome::Said { .. }), "{outcome:?}");
    assert_eq!(spy.acts(), 2);
}

#[test]
fn an_edit_seen_before_the_press_is_the_same_state_and_runs_nothing() {
    let spy = Spy::new(Bend::Plain);
    let env = env_of(&spy);
    let mut r = Reviews::new();
    open(&mut r, &env, MILD);
    assert!(spy.inner.edit_pending(MILD));
    assert_has(&page_texts(&r, &env, WIDE), copy::reviews::CHANGED_TITLE);
    assert!(r
        .handle(&click(sheet::approve_key()), &env, None)
        .job
        .is_none());
    assert_eq!(spy.acts(), 0);
}

#[test]
fn typed_mismatch_and_not_pending_are_told_in_calistos_words() {
    let spy = Spy::new(Bend::Plain);
    let env = env_of(&spy);
    let mut r = Reviews::new();
    open(&mut r, &env, SERIOUS);
    let fake = |reason: Reason| ActionResult {
        status: ResultStatus::Refused,
        dry_run: false,
        undo_id: None,
        reason: Some(reason),
        protected_by: Vec::new(),
        warnings: Vec::new(),
        effects: Vec::new(),
        job: None,
    };
    for reason in [Reason::TypedMismatch, Reason::NotPending] {
        type_name(&mut r, &env, SERIOUS);
        let job = r
            .handle(&click(sheet::approve_key()), &env, None)
            .job
            .expect("a call");
        // Calisto's refusal stands in for the answer; the call is not run.
        let acted = crate::source::Acted {
            section: Section::Reviews,
            tag: job.tag,
            result: Ok(fake(reason.clone())),
        };
        let outcome = r.settle(acted);
        assert_eq!(
            outcome,
            Outcome::Failed(
                calisto_client::copy::reason(&ResultStatus::Refused, Some(&reason)).to_owned()
            )
        );
        assert_eq!(r.sheet_of(), Some(SERIOUS), "the sheet stays open");
    }
    assert_eq!(spy.acts(), 0);
}

#[test]
fn reject_drops_the_review_and_undo_brings_it_back() {
    let spy = Spy::new(Bend::Plain);
    let env = env_of(&spy);
    let mut r = Reviews::new();
    open(&mut r, &env, SERIOUS);
    let outcome = drive(&mut r, &env, &click(sheet::reject_key()));
    assert_eq!(
        outcome,
        Outcome::Said {
            text: copy::reviews::rejected(SERIOUS),
            undoable: true
        }
    );
    assert!(r.sheet_of().is_none());
    assert_eq!(waiting(&env), 1);
    let outcome = drive(&mut r, &env, &UiEvent::NoticeAction(super::UNDO));
    assert!(
        matches!(
            outcome,
            Outcome::Said {
                undoable: false,
                ..
            }
        ),
        "{outcome:?}"
    );
    assert_eq!(waiting(&env), 2);
}

#[test]
fn a_payload_review_lists_the_new_permissions_and_needs_no_typed_name() {
    let spy = Arc::new(Spy {
        inner: Arc::new(FakeSource::from_fixtures()),
        bend: Bend::Plain,
        acts: Mutex::new(Vec::new()),
    });
    let env = env_of(&spy);
    let mut r = Reviews::new();
    open(&mut r, &env, "toy-helper");
    let found = page_texts(&r, &env, (960.0, 1400.0));
    assert_has(&found, &copy::reviews::PAYLOAD_HEAD.to_uppercase());
    assert_has(&found, copy::reviews::payload("setuid"));
    assert_has(&found, copy::reviews::FOOT_PAYLOAD);
    let outcome = drive(&mut r, &env, &click(sheet::approve_key()));
    assert!(matches!(outcome, Outcome::Said { .. }), "{outcome:?}");
}

#[test]
fn a_review_with_more_hosts_than_fit_can_only_be_rejected_or_looked_at() {
    let spy = Spy::new(Bend::HostsMore(4));
    let env = env_of(&spy);
    let mut r = Reviews::new();
    open(&mut r, &env, MILD);
    let found = page_texts(&r, &env, WIDE);
    assert_has(&found, &copy::reviews::terminal_only(MILD));
    assert_has(&found, &copy::reviews::hosts_more(4));
    assert!(r
        .handle(&click(sheet::approve_key()), &env, None)
        .job
        .is_none());
    assert_eq!(spy.acts(), 0);
    let handled = r.handle(&click(sheet::pkgbuild_key()), &env, None);
    assert!(handled.folder.is_some());
    let outcome = drive(&mut r, &env, &click(sheet::reject_key()));
    assert!(matches!(outcome, Outcome::Said { .. }), "{outcome:?}");
}

#[test]
fn pkg_opens_the_sheet_and_a_package_not_pending_says_so() {
    let spy = Spy::new(Bend::Plain);
    let mut app = Barita::new(env_of(&spy));
    app.open_pkg(SERIOUS.to_owned());
    assert_eq!(app.section(), Section::Reviews);
    let view = build(WIDE, |cx| celestina_app::App::view(&app, cx));
    let mut found = Vec::new();
    texts(&view, &mut found);
    assert_has(&found, &copy::reviews::sheet_title(SERIOUS));
    let mut other = Barita::new(env_of(&spy));
    other.open_pkg("not-there".to_owned());
    let view = build(WIDE, |cx| celestina_app::App::view(&other, cx));
    let mut found = Vec::new();
    texts(&view, &mut found);
    assert_has(&found, copy::reviews::GONE_TITLE);
}

#[test]
fn a_review_resolved_elsewhere_leaves_the_sheet_gone() {
    let spy = Spy::new(Bend::Plain);
    let env = env_of(&spy);
    let mut r = Reviews::new();
    open(&mut r, &env, MILD);
    let area = env.source.area(Area::AurPending);
    let review = crate::source::pending_reviews(&area)
        .into_iter()
        .find(|r| r.pkgbase == MILD)
        .cloned()
        .expect("review");
    spy.inner
        .act(&[review.reject_action()], false)
        .expect("rejected");
    assert_has(&page_texts(&r, &env, WIDE), copy::reviews::GONE_TITLE);
    assert!(r
        .handle(&click(sheet::approve_key()), &env, None)
        .job
        .is_none());
}
