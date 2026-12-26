//! Permisos: tests of the list, the editor, the dialogs and the calls, over the preview's data.

use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Instant,
};

use calisto_client::{
    Action, ActionKind, ActionResult, Area, AreaView, CallError, FakeSource, Link, Permission,
    Reason, ResultStatus, Source,
};
use celestina_app::{
    controls::testing::{laid_out, texts},
    ControlSurface, SurfaceLook, UiEvent, View,
};
use celestina_paint::Theme;
use celestina_ui::{Key, Tree};

use super::{
    dialogs::{self, diff_lines},
    editor, leftover, list,
    list::Target,
    screencast, Change, Dialog, Kind, Outcome, Permissions, UNDO,
};
use crate::{
    clock::Zone,
    copy,
    message::Section,
    source::{Acted, Env, Workers},
};

pub(super) const WIDE: (f32, f32) = (960.0, 640.0);
pub(super) const NARROW: (f32, f32) = (640.0, 420.0);
const BOTTLES: &str = "com.usebottles.bottles";
const FLATSEAL: &str = "com.github.tchx84.Flatseal";
const LUTRIS: &str = "net.lutris.Lutris";

/// The Spanish name of an entry, read from the copy.
fn label(permission: &str, entry: &str) -> String {
    copy::permissions::label(permission, entry)
        .unwrap_or_default()
        .to_owned()
}

fn all_devices() -> String {
    label("devices", "all")
}

pub(super) fn env_of(source: impl Source + 'static) -> Env {
    Env {
        source: Arc::new(source),
        workers: Workers::new(),
        zone: Zone::utc(),
    }
}

pub(super) fn preview() -> Env {
    env_of(FakeSource::preview())
}

pub(super) fn build(
    size: (f32, f32),
    make: impl FnOnce(&celestina_app::ViewCx<'_>) -> View,
) -> View {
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

/// The page at `size`, laid out so a layout that cannot be solved fails here.
pub(super) fn page(p: &Permissions, env: &Env, size: (f32, f32)) -> View {
    let view = build(size, |cx| p.view(env, cx));
    let _ = laid_out(build(size, |cx| p.view(env, cx)), size);
    view
}

pub(super) fn texts_of(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

pub(super) fn page_texts(p: &Permissions, env: &Env) -> Vec<String> {
    texts_of(&page(p, env, WIDE))
}

pub(super) fn dialog_texts(p: &Permissions, env: &Env) -> Vec<String> {
    let view = build(WIDE, |cx| {
        p.modal(env, cx)
            .unwrap_or_else(|| unreachable!("no dialog"))
    });
    texts_of(&view)
}

pub(super) fn count(found: &[String], text: &str) -> usize {
    found.iter().filter(|t| *t == text).count()
}

pub(super) fn has(found: &[String], text: &str) -> bool {
    count(found, text) > 0
}

pub(super) fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

/// The keys of the focusable nodes in the order Tab walks them.
pub(super) fn focusable(view: &View, out: &mut Vec<Key>) {
    if view.focusable {
        out.push(view.key);
    }
    for child in &view.children {
        focusable(child, out);
    }
}

pub(super) fn click(key: Key) -> UiEvent {
    UiEvent::Click(key)
}

/// An event, its call if it starts one, the worker's answer and what the page makes of it.
pub(super) fn drive(p: &mut Permissions, env: &Env, ev: &UiEvent) -> Outcome {
    let handled = p.handle(ev, env, None);
    match handled.job {
        Some(job) => p.settle(job.run()),
        None => Outcome::Quiet,
    }
}

pub(super) fn select(p: &mut Permissions, env: &Env, target: Target) {
    let handled = p.handle(&click(list::row_key(&target)), env, None);
    assert!(handled.taken, "the row of {target:?} is in the list");
}

fn flatpak(env: &Env, id: &str) -> calisto_client::FlatpakItem {
    list::items(env)
        .into_iter()
        .find(|item| item.key == id)
        .unwrap_or_else(|| unreachable!("{id} is in the preview"))
}

fn is_on(env: &Env, id: &str, permission: &Permission, entry: &str) -> bool {
    flatpak(env, id)
        .context
        .iter()
        .any(|c| c.permission == *permission && c.entry == entry && c.on)
}

/// A source that counts the acts it is asked for and answers `act` with `answer`.
struct Spy {
    inner: FakeSource,
    acts: AtomicUsize,
    link: Link,
    flatpak_area: bool,
    drops: bool,
}

impl Spy {
    fn new(link: Link) -> Spy {
        Spy {
            inner: FakeSource::preview(),
            acts: AtomicUsize::new(0),
            link,
            flatpak_area: true,
            drops: false,
        }
    }
}

impl Source for Spy {
    fn link(&self) -> Link {
        self.link
    }

    fn actions(&self) -> Vec<ActionKind> {
        self.inner.actions()
    }

    fn area(&self, area: Area) -> AreaView {
        if area == Area::Flatpak && !self.flatpak_area {
            return AreaView::default();
        }
        self.inner.area(area)
    }

    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        self.acts.fetch_add(1, Ordering::SeqCst);
        if self.drops {
            return Err(CallError::Dropped);
        }
        self.inner.act(actions, dry_run)
    }

    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.acts.fetch_add(1, Ordering::SeqCst);
        self.inner.undo(id)
    }
}

/// How many applications hold something broad, installed or not.
fn broad_apps(env: &Env) -> u32 {
    list::items(env)
        .iter()
        .filter(|item| item.key != "global" && list::broad_count(item) > 0)
        .count() as u32
}

fn change(env: &Env) -> Change {
    let name = flatpak(env, BOTTLES).app.name;
    Change {
        actions: vec![Action::FlatpakEntry {
            app: BOTTLES.to_owned(),
            permission: Permission::Features,
            entry: "devel".to_owned(),
            mode: None,
            state: calisto_client::EntryState::Deny,
        }],
        done: copy::permissions::revoked(&name, "devel"),
        name,
        what: "devel".to_owned(),
        kind: Kind::Other,
    }
}

#[test]
fn granting_a_broad_permission_asks_first_then_says_it_and_undoes() {
    let env = preview();
    let mut p = Permissions::new();
    select(&mut p, &env, Target::App(FLATSEAL.to_owned()));
    let all = Permission::Devices;
    assert!(!is_on(&env, FLATSEAL, &all, "all"));
    assert!(
        !has(&page_texts(&p, &env), copy::permissions::BROAD_CHIP),
        "Flatseal holds nothing broad"
    );

    // The dry run says broad: a dialog, and nothing is written yet.
    assert_eq!(
        drive(&mut p, &env, &click(editor::toggle_key(&all, "all"))),
        Outcome::Quiet
    );
    let Some(Dialog::Broad(ask)) = p.dialog() else {
        unreachable!("a broad grant opens its dialog: {:?}", p.dialog());
    };
    assert_eq!(
        ask.title,
        copy::permissions::dialog_broad_title("Flatseal", &all_devices())
    );
    assert_eq!(ask.text, copy::permissions::DIALOG_BROAD_DEVICES);
    assert!(
        ask.added.iter().any(|line| line.contains("devices=all")),
        "{:?}",
        ask.added
    );
    assert!(ask
        .path
        .as_deref()
        .is_some_and(|path| path.ends_with(FLATSEAL)));
    assert!(!is_on(&env, FLATSEAL, &all, "all"));
    assert!(!p.busy());
    let shown = dialog_texts(&p, &env);
    assert!(has(
        &shown,
        &copy::permissions::dialog_broad_title("Flatseal", &all_devices())
    ));
    assert!(shown
        .iter()
        .any(|line| line.starts_with("+ ") && line.contains("devices=all")));

    // Agreeing sends one real act and a notice with the undo action.
    let said = drive(&mut p, &env, &click(dialogs::ok_key()));
    assert_eq!(
        said,
        Outcome::Said {
            text: copy::permissions::granted("Flatseal", &all_devices()),
            undoable: true
        }
    );
    assert!(p.dialog().is_none());
    assert!(is_on(&env, FLATSEAL, &all, "all"));
    let found = page_texts(&p, &env);
    assert!(has(&found, copy::permissions::YOU_SET));
    assert!(has(&found, copy::permissions::BROAD_CHIP));

    // Deshacer.
    let said = drive(&mut p, &env, &UiEvent::NoticeAction(UNDO));
    assert_eq!(
        said,
        Outcome::Said {
            text: copy::drift::UNDONE.to_owned(),
            undoable: false
        }
    );
    assert!(!is_on(&env, FLATSEAL, &all, "all"));
    assert_eq!(
        drive(&mut p, &env, &UiEvent::NoticeAction(UNDO)),
        Outcome::Quiet
    );
}

#[test]
fn cancelling_the_dialog_changes_nothing() {
    let env = preview();
    let mut p = Permissions::new();
    select(&mut p, &env, Target::App(FLATSEAL.to_owned()));
    let all = Permission::Devices;
    drive(&mut p, &env, &click(editor::toggle_key(&all, "all")));
    assert!(p.dialog().is_some());
    assert_eq!(
        drive(&mut p, &env, &click(dialogs::cancel_key())),
        Outcome::Quiet
    );
    assert!(p.dialog().is_none());
    assert!(!is_on(&env, FLATSEAL, &all, "all"));
}

#[test]
fn a_permission_taken_away_reads_removed_by_you_and_the_arrow_gives_it_back() {
    let env = preview();
    let mut p = Permissions::new();
    select(&mut p, &env, Target::App(BOTTLES.to_owned()));
    let all = Permission::Devices;
    assert!(is_on(&env, BOTTLES, &all, "all"));
    let before = page_texts(&p, &env);
    assert!(has(&before, copy::permissions::BROAD_CHIP));
    let removed_before = count(&before, copy::permissions::YOU_REMOVED);

    // Turning a broad permission off needs no question.
    let said = drive(&mut p, &env, &click(editor::toggle_key(&all, "all")));
    assert!(matches!(said, Outcome::Said { .. }), "{said:?}");
    assert!(p.dialog().is_none());
    assert!(!is_on(&env, BOTTLES, &all, "all"));
    let after = page_texts(&p, &env);
    assert_eq!(
        count(&after, copy::permissions::YOU_REMOVED),
        removed_before + 1
    );
    assert!(has(&after, &all_devices()));
    assert!(has(&after, "devices=all"));

    // The arrow gives the row back to the application's own value.
    let said = drive(&mut p, &env, &click(editor::revert_key(&all, "all")));
    assert!(matches!(said, Outcome::Said { .. }), "{said:?}");
    assert!(is_on(&env, BOTTLES, &all, "all"));
    assert_eq!(
        count(&page_texts(&p, &env), copy::permissions::YOU_REMOVED),
        removed_before
    );
}

#[test]
fn removing_a_leftover_asks_always_and_its_undo_brings_it_back() {
    let env = preview();
    let mut p = Permissions::new();
    let status = |env: &Env| Permissions::new().status(env).unwrap_or_default();
    let broad = broad_apps(&env);
    assert!(
        broad >= 13,
        "the preview's applications hold broad permissions"
    );
    assert_eq!(status(&env), copy::permissions::broad_apps_status(broad, 7));
    select(&mut p, &env, Target::App(LUTRIS.to_owned()));
    let found = page_texts(&p, &env);
    assert!(has(&found, copy::permissions::LEFT_REMOVE));
    assert!(has(&found, &copy::permissions::gone(LUTRIS)));

    assert_eq!(
        drive(&mut p, &env, &click(leftover::remove_key())),
        Outcome::Quiet
    );
    let Some(Dialog::Confirm(ask)) = p.dialog() else {
        unreachable!("a removal always asks");
    };
    assert_eq!(
        ask.change.actions.len(),
        1,
        "one act for what the application left"
    );
    assert!(ask.removed.iter().any(|line| line.ends_with(LUTRIS)));
    assert_eq!(
        flatpak(&env, LUTRIS).key,
        LUTRIS,
        "nothing removed before the answer"
    );

    let said = drive(&mut p, &env, &click(dialogs::ok_key()));
    assert!(
        matches!(said, Outcome::Said { undoable: true, .. }),
        "{said:?}"
    );
    assert_eq!(status(&env), copy::permissions::broad_apps_status(broad, 6));
    assert!(list::entries(&env, "")
        .iter()
        .all(|e| e.target != Target::App(LUTRIS.to_owned())));

    drive(&mut p, &env, &UiEvent::NoticeAction(UNDO));
    assert_eq!(
        status(&env),
        copy::permissions::broad_apps_status(broad_apps(&env), 7)
    );
}

#[test]
fn every_reason_maps_to_its_copy_in_a_failure_dialog() {
    let env = preview();
    let reasons = [
        Reason::Disabled,
        Reason::InvalidTarget,
        Reason::TooLarge,
        Reason::ChangedSince,
        Reason::Io,
        Reason::Bus,
        Reason::Other("something-new".to_owned()),
    ];
    let mut seen = Vec::new();
    for reason in reasons {
        for status in [ResultStatus::Refused, ResultStatus::Failed] {
            let mut p = Permissions::new();
            let job = p.start(&env, change(&env), true);
            let result = ActionResult {
                status: status.clone(),
                dry_run: false,
                undo_id: None,
                reason: Some(reason.clone()),
                warnings: Vec::new(),
                effects: Vec::new(),
                job: None,
                protected_by: Vec::new(),
            };
            let acted = Acted {
                section: Section::Permissions,
                tag: job.tag,
                result: Ok(result),
            };
            assert_eq!(p.settle(acted), Outcome::Quiet);
            let want = calisto_client::copy::reason(&status, Some(&reason));
            let Some(Dialog::Failed { text, .. }) = p.dialog() else {
                unreachable!("{reason:?} opens the failure dialog");
            };
            assert_eq!(text, want);
            assert_eq!(
                p.dialog().map(Dialog::title),
                Some(copy::permissions::FAILED_TITLE)
            );
            assert!(!p.busy());
            if status == ResultStatus::Refused {
                seen.push(want);
            }
        }
    }
    let mut known = seen[..6].to_vec();
    known.sort_unstable();
    known.dedup();
    assert_eq!(
        known.len(),
        6,
        "each of the six reasons has words of its own: {seen:?}"
    );
    for status in [ResultStatus::Denied, ResultStatus::NoAgent] {
        let mut p = Permissions::new();
        let job = p.start(&env, change(&env), true);
        let result = ActionResult {
            status: status.clone(),
            dry_run: false,
            undo_id: None,
            reason: None,
            warnings: Vec::new(),
            effects: Vec::new(),
            job: None,
            protected_by: Vec::new(),
        };
        let acted = Acted {
            section: Section::Permissions,
            tag: job.tag,
            result: Ok(result),
        };
        p.settle(acted);
        let want = calisto_client::copy::reason(&status, None);
        assert!(matches!(p.dialog(), Some(Dialog::Failed { text, .. }) if text == want));
    }
}

#[test]
fn with_calisto_read_only_nothing_is_sent_and_the_line_says_why() {
    let spy = Arc::new(Spy::new(Link::ReadOnly));
    let env = Env {
        source: spy.clone(),
        workers: Workers::new(),
        zone: Zone::utc(),
    };
    let mut p = Permissions::new();
    select(&mut p, &env, Target::App(BOTTLES.to_owned()));
    let view = page(&p, &env, WIDE);
    assert!(has(&texts_of(&view), copy::permissions::READ_ONLY_LINE));
    let toggle = find(&view, editor::toggle_key(&Permission::Devices, "all"));
    assert!(toggle.is_some_and(|node| !node.focusable && !node.interactive));
    let reset = find(&view, editor::reset_key());
    assert!(reset.is_some_and(|node| !node.focusable));
    for key in [
        editor::toggle_key(&Permission::Devices, "all"),
        editor::revert_key(&Permission::Devices, "all"),
        editor::reset_key(),
    ] {
        let handled = p.handle(&click(key), &env, None);
        assert!(handled.job.is_none() && !handled.taken);
    }
    assert!(drive(&mut p, &env, &UiEvent::NoticeAction(UNDO)) == Outcome::Quiet);
    assert_eq!(spy.acts.load(Ordering::SeqCst), 0);
}

#[test]
fn a_calisto_with_protocol_one_still_lists_what_the_permissions_area_says() {
    let mut spy = Spy::new(Link::ReadOnly);
    spy.flatpak_area = false;
    let env = env_of(spy);
    let entries = list::entries(&env, "");
    assert!(entries
        .iter()
        .any(|e| e.target == Target::App(BOTTLES.to_owned())));
    let mut p = Permissions::new();
    select(&mut p, &env, Target::App(BOTTLES.to_owned()));
    let found = page_texts(&p, &env);
    assert!(has(&found, &all_devices()));
    assert!(has(&found, copy::permissions::READ_ONLY_LINE));
}

#[test]
fn a_connection_that_drops_mid_call_shows_the_failure_once() {
    let mut spy = Spy::new(Link::Ready);
    spy.drops = true;
    let env = env_of(spy);
    let mut p = Permissions::new();
    select(&mut p, &env, Target::App(BOTTLES.to_owned()));
    let handled = p.handle(
        &click(editor::toggle_key(&Permission::Features, "devel")),
        &env,
        None,
    );
    assert!(p.busy(), "the page waits for the answer");
    let job = handled
        .job
        .unwrap_or_else(|| unreachable!("the click starts a call"));
    let tag = job.tag;
    let acted = job.run();
    assert!(matches!(acted.result, Err(CallError::Dropped)));
    assert_eq!(p.settle(acted), Outcome::Quiet);
    assert!(!p.busy());
    let want = calisto_client::copy::call_error(&CallError::Dropped);
    assert!(matches!(p.dialog(), Some(Dialog::Failed { text, .. }) if *text == want));
    let first = dialog_texts(&p, &env);
    assert_eq!(count(&first, copy::permissions::FAILED_TITLE), 1);
    assert_eq!(count(&first, &want), 1);
    // A late duplicate of the same answer changes nothing and opens nothing.
    let late = Acted {
        section: Section::Permissions,
        tag,
        result: Err(CallError::Dropped),
    };
    assert_eq!(p.settle(late), Outcome::Quiet);
    assert_eq!(
        count(&dialog_texts(&p, &env), copy::permissions::FAILED_TITLE),
        1
    );
    // «Entendido» closes it and the page is free again.
    drive(&mut p, &env, &click(dialogs::ok_key()));
    assert!(p.dialog().is_none() && !p.busy());
}

#[test]
fn controls_are_disabled_while_a_call_is_pending() {
    let env = preview();
    let mut p = Permissions::new();
    select(&mut p, &env, Target::App(BOTTLES.to_owned()));
    let key = editor::toggle_key(&Permission::Features, "devel");
    assert!(find(&page(&p, &env, WIDE), key).is_some_and(|node| node.focusable));
    let job = p.handle(&click(key), &env, None).job;
    assert!(job.is_some() && p.busy());
    let view = page(&p, &env, WIDE);
    assert!(find(&view, key).is_some_and(|node| !node.focusable));
    assert!(find(&view, editor::reset_key()).is_some_and(|node| !node.focusable));
    let again = p.handle(&click(key), &env, None);
    assert!(again.job.is_none() && !again.taken);
    if let Some(job) = job {
        p.settle(job.run());
    }
    assert!(find(&page(&p, &env, WIDE), key).is_some_and(|node| node.focusable));
}

#[test]
fn forgetting_the_screen_sharing_sessions_is_one_act_and_one_undo() {
    let env = preview();
    let mut p = Permissions::new();
    let entry = list::entries(&env, "")
        .into_iter()
        .find(|e| e.target == Target::Screencast)
        .unwrap_or_else(|| unreachable!("the preview remembers screen-sharing sessions"));
    assert_eq!(entry.sub, copy::permissions::remembered(29));
    select(&mut p, &env, Target::Screencast);
    let found = page_texts(&p, &env);
    assert!(has(&found, copy::permissions::FORGET_ALL));
    assert_eq!(count(&found, copy::permissions::SESSION), 8);
    assert!(has(&found, &copy::permissions::more(21)));
    assert!(has(&found, copy::permissions::SCREENCAST_HINT));

    drive(&mut p, &env, &click(screencast::forget_all_key()));
    let Some(Dialog::Confirm(ask)) = p.dialog() else {
        unreachable!("forgetting everything always asks");
    };
    assert_eq!(ask.title, copy::permissions::dialog_forget_title(29));
    assert_eq!(ask.change.actions.len(), 29);
    let said = drive(&mut p, &env, &click(dialogs::ok_key()));
    assert_eq!(
        said,
        Outcome::Said {
            text: copy::permissions::forgot_all(29),
            undoable: true
        }
    );
    let sessions = |env: &Env| list::sessions(&list::portal(env)).len();
    assert_eq!(sessions(&env), 0);
    drive(&mut p, &env, &UiEvent::NoticeAction(UNDO));
    assert_eq!(sessions(&env), 29);
}

#[test]
fn the_list_puts_the_broad_first_then_the_leftovers_and_the_sessions() {
    let env = preview();
    let entries = list::entries(&env, "");
    assert_eq!(entries[0].target, Target::Global);
    assert_eq!(entries[0].name, copy::permissions::GLOBAL_NAME);
    let installed: Vec<&list::Entry> = entries
        .iter()
        .filter(|e| e.group == list::Group::Installed && e.target != Target::Global)
        .collect();
    let broad = installed.iter().take_while(|e| e.warn).count();
    assert!(broad > 0 && installed[broad..].iter().all(|e| !e.warn));
    for part in [&installed[..broad], &installed[broad..]] {
        let names: Vec<String> = part.iter().map(|e| e.name.to_lowercase()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
    }
    assert!(
        installed[0].sub.starts_with(char::is_numeric),
        "{:?}",
        installed[0].sub
    );
    assert_eq!(installed[broad].sub, copy::permissions::NO_BROAD);
    let last = entries.last();
    assert_eq!(last.map(|e| e.group), Some(list::Group::NoApp));
    // Seven overrides stay behind; four more applications only left portal permissions.
    assert_eq!(
        entries
            .iter()
            .filter(|e| e.group == list::Group::Leftover)
            .count(),
        11
    );
    let found = page_texts(&Permissions::new(), &env);
    assert!(has(&found, &copy::permissions::LEFTOVERS.to_uppercase()));
    assert!(has(&found, &copy::permissions::NO_APP.to_uppercase()));
    assert!(has(&found, copy::permissions::GLOBAL_SUB));
    // A search keeps what matches and drops the global entry and the sessions.
    let hit = list::entries(&env, "flatseal");
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0].target, Target::App(FLATSEAL.to_owned()));
}

#[test]
fn the_editor_lists_flatseals_groups_with_real_keys_and_raw_names() {
    let env = preview();
    let mut p = Permissions::new();
    select(
        &mut p,
        &env,
        Target::App("com.vysp3r.ProtonPlus".to_owned()),
    );
    let found = page_texts(&p, &env);
    for group in ["shared", "sockets", "devices", "features", "filesystems"] {
        let title = copy::permissions::group(group).unwrap_or_default();
        assert!(has(&found, &title.to_uppercase()), "no group {group}");
    }
    // Known entries show even when off, with the key under their name.
    assert!(has(&found, &label("filesystems", "host")));
    assert!(has(&found, "filesystems=host"));
    assert!(has(&found, &label("shared", "network")));
    assert!(has(&found, "shared=network"));
    // A word Calisto reports and the window does not know keeps its raw name.
    assert!(has(&found, "if:all:!has-input-device"));
    assert!(has(&found, copy::permissions::OTHER_PATHS));
    let bus = {
        let mut p = Permissions::new();
        select(&mut p, &env, Target::App("com.slack.Slack".to_owned()));
        page_texts(&p, &env)
    };
    assert!(has(&bus, &copy::permissions::SESSION_BUS.to_uppercase()));
    let global = {
        let mut p = Permissions::new();
        select(&mut p, &env, Target::Global);
        page_texts(&p, &env)
    };
    assert!(
        count(&global, copy::permissions::GLOBAL_NAME) >= 2,
        "the list row and the header"
    );
    assert!(has(&global, &copy::permissions::ENVIRONMENT.to_uppercase()));
    assert!(has(&global, "ADW_DISABLE_PORTAL"));
}

#[test]
fn reset_always_asks_and_shows_the_file_it_would_wipe() {
    let env = preview();
    let mut p = Permissions::new();
    select(&mut p, &env, Target::App(BOTTLES.to_owned()));
    drive(&mut p, &env, &click(editor::reset_key()));
    let Some(Dialog::Confirm(ask)) = p.dialog() else {
        unreachable!("a reset always asks");
    };
    assert_eq!(
        ask.title,
        copy::permissions::dialog_reset_title(&flatpak(&env, BOTTLES).app.name)
    );
    assert_eq!(ask.text, copy::permissions::DIALOG_RESET_APP);
    assert!(ask
        .removed
        .iter()
        .any(|line| line.starts_with("filesystems=")));
    assert!(flatpak(&env, BOTTLES).has_override, "nothing wiped yet");
    drive(&mut p, &env, &click(dialogs::ok_key()));
    assert!(!flatpak(&env, BOTTLES).has_override);
    drive(&mut p, &env, &UiEvent::NoticeAction(UNDO));
    assert!(flatpak(&env, BOTTLES).has_override);
}

#[test]
fn the_dialog_shows_the_lines_a_change_adds_and_removes() {
    let (removed, added) = diff_lines(
        Some("[Context]\nsockets=wayland;\nshared=ipc;"),
        Some("[Context]\nsockets=wayland;x11;\nshared=ipc;"),
    );
    assert_eq!(removed, ["sockets=wayland;"]);
    assert_eq!(added, ["sockets=wayland;x11;"]);
    let (removed, added) = diff_lines(None, Some("[Context]\nsockets=x11;"));
    assert!(removed.is_empty());
    assert_eq!(added, ["[Context]", "sockets=x11;"]);
}

#[test]
fn tab_walks_search_list_reset_then_each_row_in_vocabulary_order() {
    let env = preview();
    let mut p = Permissions::new();
    select(&mut p, &env, Target::App(BOTTLES.to_owned()));
    let view = page(&p, &env, WIDE);
    let mut order = Vec::new();
    focusable(&view, &mut order);
    let at = |key: Key| {
        order
            .iter()
            .position(|k| *k == key)
            .unwrap_or_else(|| unreachable!("{key:?} is not focusable"))
    };
    assert_eq!(order.first(), Some(&list::search_key()));
    let rows: Vec<usize> = list::entries(&env, "")
        .iter()
        .map(|e| at(list::row_key(&e.target)))
        .collect();
    assert!(rows.windows(2).all(|w| w[0] < w[1]), "the list in order");
    let reset = at(editor::reset_key());
    assert!(
        rows.iter().all(|row| *row < reset),
        "the list before the editor"
    );
    let toggles = [
        (Permission::Shared, "network"),
        (Permission::Sockets, "wayland"),
        (Permission::Sockets, "x11"),
        (Permission::Devices, "all"),
        (Permission::Features, "devel"),
        (Permission::Filesystems, "host"),
    ]
    .map(|(permission, entry)| at(editor::toggle_key(&permission, entry)));
    assert!(reset < toggles[0], "Restablecer before the rows");
    assert!(toggles.windows(2).all(|w| w[0] < w[1]), "{toggles:?}");
}

#[test]
fn space_and_enter_flip_the_switch_like_a_click() {
    let env = preview();
    let mut p = Permissions::new();
    select(&mut p, &env, Target::App(BOTTLES.to_owned()));
    let key = editor::toggle_key(&Permission::Features, "devel");
    let said = drive(&mut p, &env, &UiEvent::Activate(key));
    assert!(matches!(said, Outcome::Said { .. }), "{said:?}");
    assert!(!is_on(&env, BOTTLES, &Permission::Features, "devel"));
}

#[test]
fn escape_closes_the_dialog_and_the_cancel_button_takes_the_focus_first() {
    let env = preview();
    let mut p = Permissions::new();
    select(&mut p, &env, Target::App(FLATSEAL.to_owned()));
    drive(
        &mut p,
        &env,
        &click(editor::toggle_key(&Permission::Devices, "all")),
    );
    let dialog = build(WIDE, |cx| {
        p.modal(&env, cx)
            .unwrap_or_else(|| unreachable!("a dialog"))
    });
    let mut order = Vec::new();
    focusable(&dialog, &mut order);
    assert_eq!(order, [dialogs::cancel_key(), dialogs::ok_key()]);
    assert!(p.dismiss(), "Escape closed it");
    assert!(p.modal_view_is_none(&env));
    assert!(!p.dismiss());
    assert!(!is_on(&env, FLATSEAL, &Permission::Devices, "all"));
    // The page under it is the same: the switch that opened the dialog is still there to take
    // the focus back (the toolkit's modal layer does it).
    assert!(find(
        &page(&p, &env, WIDE),
        editor::toggle_key(&Permission::Devices, "all")
    )
    .is_some_and(|node| node.focusable));
}

impl Permissions {
    fn modal_view_is_none(&self, _env: &Env) -> bool {
        self.dialog.is_none()
    }
}

#[test]
fn under_720_px_the_list_and_the_editor_are_two_pages_with_a_way_back() {
    let env = preview();
    let mut p = Permissions::new();
    let on_list = page(&p, &env, NARROW);
    assert!(find(&on_list, list::search_key()).is_some());
    assert!(find(&on_list, editor::back_key()).is_none());
    assert!(find(&on_list, editor::reset_key()).is_none());
    select(&mut p, &env, Target::App(BOTTLES.to_owned()));
    let on_editor = page(&p, &env, NARROW);
    assert!(find(&on_editor, list::search_key()).is_none());
    assert!(find(&on_editor, editor::back_key()).is_some());
    assert!(find(&on_editor, editor::reset_key()).is_some());
    let handled = p.handle(&click(editor::back_key()), &env, None);
    assert!(handled.taken);
    assert!(find(&page(&p, &env, NARROW), list::search_key()).is_some());
    // The wide window shows both at once.
    let wide = page(&p, &env, WIDE);
    assert!(find(&wide, list::search_key()).is_some());
    assert!(find(&wide, editor::reset_key()).is_some());
    assert!(find(&wide, editor::back_key()).is_none());
}

#[test]
fn the_search_filters_the_list_by_name_or_id() {
    let env = preview();
    let mut p = Permissions::new();
    let handled = p.handle(&UiEvent::FieldChanged(list::SEARCH), &env, Some("lutris"));
    assert!(handled.taken);
    let shown = list::entries(&env, "lutris");
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].target, Target::App(LUTRIS.to_owned()));
    let none = p.handle(&UiEvent::FieldChanged(list::SEARCH), &env, Some("zzzz"));
    assert!(none.taken);
    assert!(has(&page_texts(&p, &env), copy::permissions::NO_MATCH));
}

#[test]
fn the_status_line_counts_broad_applications_and_leftovers() {
    let env = preview();
    let text = Permissions::new().status(&env).unwrap_or_default();
    assert_eq!(
        text,
        copy::permissions::broad_apps_status(broad_apps(&env), 7)
    );
}

#[test]
fn a_persistent_path_cannot_be_denied_only_reverted() {
    let row = editor::EntryRow {
        permission: Permission::Persistent,
        entry: ".steam".to_owned(),
        mode: None,
        on: true,
        broad: false,
        mine: true,
        label: ".steam".to_owned(),
        mono: String::new(),
    };
    let blocks = [editor::Block {
        title: String::new(),
        rows: vec![editor::Row::Entry(row)],
    }];
    let key = |k| editor::change_for(k, FLATSEAL, "Flatseal", &blocks);
    assert!(key(editor::toggle_key(&Permission::Persistent, ".steam")).is_none());
    assert!(key(editor::revert_key(&Permission::Persistent, ".steam")).is_some());
}
