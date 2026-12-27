//! Conexiones: tests of the list, the detail, the calls and the boards, over the preview's data.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

use calisto_client::{
    Action, ActionKind, ActionResult, Area, AreaState, AreaView, CallError, ConnectionItem,
    DestinationItem, FakeSource, Link, NetDetail, NetRequest, RuleDest, Source, NEEDS_NEWER,
};
use celestina_app::{
    controls::testing::{label_in, laid_out, texts},
    ControlSurface, SurfaceLook, UiEvent, View,
};
use celestina_paint::Theme;
use celestina_ui::{Key, Tree};

use super::{
    detail,
    list::{self, UNRESOLVED},
    network,
    states::{self, Stand},
    Connections, Outcome, ShowRule,
};
use crate::{
    app::{Barita, Section},
    blocks::{dialog, Ask, Blocks},
    clock::Zone,
    copy::{self, blocks as words},
    source::{Env, Workers},
};

const WIDE: (f32, f32) = (960.0, 640.0);
const NARROW: (f32, f32) = (640.0, 420.0);
const FLOORP: &str = "flatpak:one.ablaze.floorp";
const CLAUDE: &str = "desktop:com.anthropic.Claude";

fn env_of(source: impl Source + 'static) -> Env {
    Env {
        source: Arc::new(source),
        workers: Workers::new(),
        zone: Zone::utc(),
    }
}

fn preview() -> Env {
    env_of(FakeSource::preview())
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

/// The page at `size`, laid out so a layout that cannot be solved fails here.
fn page(c: &Connections, env: &Env, size: (f32, f32)) -> View {
    let _ = laid_out(build(size, |cx| c.view(env, cx)), size);
    build(size, |cx| c.view(env, cx))
}

fn texts_of(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

fn has(found: &[String], text: &str) -> bool {
    found.iter().any(|t| t == text)
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn focusable(view: &View, out: &mut Vec<Key>) {
    if view.focusable {
        out.push(view.key);
    }
    for child in &view.children {
        focusable(child, out);
    }
}

fn click(key: Key) -> UiEvent {
    UiEvent::Click(key)
}

fn drive(c: &mut Connections, env: &Env, ev: &UiEvent) -> Outcome {
    let handled = c.handle(ev, env, None);
    match handled.job {
        Some(job) => c.settle(job.run()),
        None => Outcome::Quiet,
    }
}

/// Opens the application's detail and draws it once, so the source follows its destinations.
fn open(c: &mut Connections, env: &Env, key: &str, size: (f32, f32)) -> View {
    assert!(c.handle(&click(list::row_key(key)), env, None).taken);
    page(c, env, size)
}

fn item(env: &Env, key: &str) -> ConnectionItem {
    list::items(env)
        .into_iter()
        .find(|item| item.key == key)
        .unwrap_or_else(|| unreachable!("{key} is in the preview"))
}

fn dests(env: &Env, key: &str) -> Vec<DestinationItem> {
    super::destinations_of(env, key)
}

fn new_ones(env: &Env, key: &str) -> Vec<DestinationItem> {
    dests(env, key).into_iter().filter(|d| d.new).collect()
}

/// A source that records the batches of `act` and passes everything on to the fake.
struct Spy {
    inner: FakeSource,
    acts: Mutex<Vec<Vec<Action>>>,
}

impl Spy {
    fn new() -> Spy {
        Spy {
            inner: FakeSource::preview(),
            acts: Mutex::new(Vec::new()),
        }
    }
}

impl Source for Spy {
    fn link(&self) -> Link {
        self.inner.link()
    }

    fn actions(&self) -> Vec<ActionKind> {
        self.inner.actions()
    }

    fn area(&self, area: Area) -> AreaView {
        self.inner.area(area)
    }

    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        self.acts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(actions.to_vec());
        self.inner.act(actions, dry_run)
    }

    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.inner.undo(id)
    }

    fn focus_destinations(&self, app: Option<&str>) {
        self.inner.focus_destinations(app);
    }
}

fn spied() -> (Env, Arc<Spy>) {
    let spy = Arc::new(Spy::new());
    let env = Env {
        source: Arc::clone(&spy) as Arc<dyn Source>,
        workers: Workers::new(),
        zone: Zone::utc(),
    };
    (env, spy)
}

fn acts(spy: &Spy) -> Vec<Vec<Action>> {
    spy.acts
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// A source whose connections area is `view` and which says nothing else.
struct Stub {
    view: AreaView,
    link: Link,
}

impl Source for Stub {
    fn link(&self) -> Link {
        self.link
    }

    fn actions(&self) -> Vec<ActionKind> {
        Vec::new()
    }

    fn area(&self, area: Area) -> AreaView {
        if area == Area::Connections {
            self.view.clone()
        } else {
            AreaView::default()
        }
    }

    fn act(&self, _: &[Action], _: bool) -> Result<ActionResult, CallError> {
        Err(CallError::Dropped)
    }

    fn undo(&self, _: &str) -> Result<ActionResult, CallError> {
        Err(CallError::Dropped)
    }
}

fn stubbed(state: AreaState, reason: Option<&str>) -> Env {
    env_of(Stub {
        view: AreaView {
            state,
            revision: 1,
            items: Vec::new(),
            reason: reason.map(str::to_owned),
        },
        link: Link::Ready,
    })
}

/// The texts of the board that stands in for the page; empty when the page shows.
fn board_texts(env: &Env, size: (f32, f32)) -> Vec<String> {
    let view = build(size, |cx| {
        states::board(env, cx).unwrap_or_else(|| celestina_ui::view::col(Key::named("none")))
    });
    texts_of(&view)
}

fn keys_of_items(env: &Env) -> Vec<String> {
    list::items(env).into_iter().map(|i| i.key).collect()
}

#[test]
fn the_list_has_the_eight_applications_in_three_groups_with_the_unnamed_bucket_last() {
    for size in [WIDE, NARROW] {
        let env = preview();
        let c = Connections::new();
        let view = page(&c, &env, size);
        let keys = keys_of_items(&env);
        assert_eq!(keys.len(), 8);
        for key in &keys {
            assert!(find(&view, list::row_key(key)).is_some(), "{key} has a row");
        }
        assert_eq!(
            keys,
            [
                CLAUDE,
                FLOORP,
                "system:systemd-resolved.service",
                "system:NetworkManager.service",
                "user:magnetitad.service",
                "exe:/usr/bin/opencode",
                "exe:/usr/lib/claude-desktop/claude-desktop",
                UNRESOLVED,
            ]
        );
        let found = texts_of(&view);
        for group in [
            copy::connections::GROUP_APPS,
            copy::connections::GROUP_SERVICES,
            copy::connections::GROUP_NONE,
        ] {
            assert!(has(&found, &group.to_uppercase()), "no group {group}");
        }
        assert!(has(&found, "Floorp"));
        assert!(has(&found, &copy::connections::new_chip(3)));
        assert!(has(&found, &copy::connections::destinations(53, false)));
        assert!(has(&found, &copy::connections::destinations(3, true)));
        assert!(has(&found, copy::connections::UNRESOLVED_NAME));
        assert!(!has(&found, "unresolved"));
    }
}

#[test]
fn the_status_line_counts_applications_destinations_and_new_ones() {
    let env = preview();
    assert_eq!(
        Connections::status(&env).as_deref(),
        Some(copy::connections::status(8, 65, 3, true).as_str())
    );
    assert_eq!(Connections::new_count(&env), 3);
    let app = Barita::new(env);
    assert_eq!(app.badge(Section::Connections), 3);
}

#[test]
fn the_learning_line_names_the_latest_end_as_a_local_day() {
    let env = preview();
    let c = Connections::new();
    let found = texts_of(&page(&c, &env, WIDE));
    assert!(has(
        &found,
        &copy::connections::learn_bar(&copy::date(31, 12))
    ));
}

#[test]
fn floorp_shows_53_destinations_with_3_new_ones_and_how_it_is_recognised() {
    for size in [WIDE, NARROW] {
        let env = preview();
        let mut c = Connections::new();
        let view = open(&mut c, &env, FLOORP, size);
        let found = texts_of(&view);
        assert!(has(&found, "Floorp"));
        assert!(has(
            &found,
            &copy::connections::head(
                copy::connections::rule(&calisto_client::AppKind::Flatpak, FLOORP),
                "one.ablaze.floorp"
            )
        ));
        assert!(has(&found, &copy::connections::NEW.to_uppercase()));
        assert!(has(&found, "53"));
        assert!(has(&found, copy::connections::KNOW_ALL));
        assert!(has(&found, copy::connections::NOTIFY_TITLE));
        assert!(has(&found, copy::connections::IN_FLATPAK));
        // A detail 400 px wide cuts the end of the longest line with an ellipsis.
        assert!(found
            .iter()
            .any(|t| t.starts_with(&copy::connections::loopback(4)[..20])));
        assert!(has(&found, copy::connections::HINT));
        assert_eq!(new_ones(&env, FLOORP).len(), 3);
        for d in new_ones(&env, FLOORP) {
            assert!(find(&view, detail::know_key(&d)).is_some());
        }
        assert!(find(&view, detail::search_key()).is_some(), "53 > 8");
    }
}

#[test]
fn floorp_keeps_a_gap_under_the_mark_all_button_and_the_search() {
    use celestina_app::controls::testing::rect_of;
    let env = preview();
    let mut c = Connections::new();
    let size = (1280.0, 800.0);
    let view = open(&mut c, &env, FLOORP, size);
    let tree = laid_out(view, size);
    let button = rect_of(&tree, detail::know_all_key());
    let new_card = rect_of(&tree, Key::named("barita-conn-new-card"));
    let label_gap = celestina_tokens::generated::control::SECTION_LABEL_GAP_BELOW;
    let under_button = new_card.y - (button.y + button.h);
    assert!(
        under_button >= label_gap - 0.5,
        "{under_button} px under the button"
    );
    let search = rect_of(&tree, detail::search_key());
    let today_card = rect_of(&tree, Key::named("barita-conn-today-card"));
    let under_search = today_card.y - (search.y + search.h);
    let sm = Theme::dark().spacing.sm;
    assert!(
        (under_search - sm).abs() < 0.5,
        "{under_search} px under the search"
    );
}

#[test]
fn lo_conozco_sends_one_key_and_the_row_moves_to_the_rest() {
    let (env, spy) = spied();
    let mut c = Connections::new();
    open(&mut c, &env, FLOORP, WIDE);
    let first = new_ones(&env, FLOORP).remove(0);
    let outcome = drive(&mut c, &env, &click(detail::know_key(&first)));
    assert_eq!(
        outcome,
        Outcome::Said {
            text: copy::connections::marked(1),
            undoable: true
        }
    );
    assert_eq!(
        acts(&spy),
        [vec![Action::DestinationAck {
            app: FLOORP.to_owned(),
            keys: Some(vec![first.key.clone()]),
        }]]
    );
    let view = page(&c, &env, WIDE);
    assert_eq!(new_ones(&env, FLOORP).len(), 2);
    assert!(find(&view, detail::know_key(&first)).is_none());
    assert!(has(&texts_of(&view), &first.name.clone().unwrap_or_default()) || first.name.is_none());
    assert_eq!(item(&env, FLOORP).new, 2);
}

#[test]
fn los_conozco_todos_sends_null_keys_and_undo_brings_them_back() {
    let (env, spy) = spied();
    let mut c = Connections::new();
    open(&mut c, &env, FLOORP, WIDE);
    let outcome = drive(&mut c, &env, &click(detail::know_all_key()));
    assert_eq!(
        outcome,
        Outcome::Said {
            text: copy::connections::marked(3),
            undoable: true
        }
    );
    assert_eq!(
        acts(&spy),
        [vec![Action::DestinationAck {
            app: FLOORP.to_owned(),
            keys: None,
        }]]
    );
    let view = page(&c, &env, WIDE);
    assert!(new_ones(&env, FLOORP).is_empty());
    assert!(find(&view, detail::know_all_key()).is_none());
    let undone = drive(&mut c, &env, &UiEvent::NoticeAction(super::UNDO));
    assert_eq!(
        undone,
        Outcome::Said {
            text: copy::drift::UNDONE.to_owned(),
            undoable: false
        }
    );
    assert_eq!(new_ones(&env, FLOORP).len(), 3);
    assert!(find(&page(&c, &env, WIDE), detail::know_all_key()).is_some());
}

#[test]
fn the_switch_sends_a_value_and_then_null_when_it_returns_to_the_default() {
    let (env, spy) = spied();
    let mut c = Connections::new();
    // Claude is off and its default is off: on is a choice, back to off is the default again.
    open(&mut c, &env, CLAUDE, WIDE);
    assert!(!item(&env, CLAUDE).notify);
    let on = drive(&mut c, &env, &click(detail::notify_key()));
    assert!(matches!(on, Outcome::Said { undoable: true, .. }));
    assert!(item(&env, CLAUDE).notify);
    let off = drive(&mut c, &env, &click(detail::notify_key()));
    assert!(matches!(off, Outcome::Said { .. }));
    assert!(!item(&env, CLAUDE).notify);
    // Floorp is on and its default is off: the first click is already the default.
    open(&mut c, &env, FLOORP, WIDE);
    drive(&mut c, &env, &click(detail::notify_key()));
    assert_eq!(
        acts(&spy),
        [
            vec![Action::ConnectionNotify {
                app: CLAUDE.to_owned(),
                on: Some(true)
            }],
            vec![Action::ConnectionNotify {
                app: CLAUDE.to_owned(),
                on: None
            }],
            vec![Action::ConnectionNotify {
                app: FLOORP.to_owned(),
                on: None
            }],
        ]
    );
    assert!(!item(&env, FLOORP).notify);
}

#[test]
fn the_search_filters_the_rest_and_says_when_nothing_matches() {
    let env = preview();
    let mut c = Connections::new();
    open(&mut c, &env, FLOORP, WIDE);
    let field = |c: &mut Connections, text: &str| {
        let ev = UiEvent::FieldChanged(detail::SEARCH);
        assert!(c.handle(&ev, &env, Some(text)).taken);
        texts_of(&page(c, &env, WIDE))
    };
    let found = field(&mut c, "cdn14.");
    // A prefix: the row's age text grows with the clock and ellipsizes the name.
    assert!(found.iter().any(|t| t.starts_with("cdn14.")));
    assert!(!found.iter().any(|t| t.starts_with("cdn15.")));
    assert!(!has(&found, copy::connections::NO_MATCH));
    let found = field(&mut c, "zzz-nothing");
    assert!(has(&found, copy::connections::NO_MATCH));
    // The new ones stay where they are while searching.
    assert!(has(&found, copy::connections::KNOW_ALL));
    // A small application has no search at all.
    open(&mut c, &env, "system:NetworkManager.service", WIDE);
    let view = page(&c, &env, WIDE);
    assert!(find(&view, detail::search_key()).is_none());
}

#[test]
fn each_reason_has_its_board_and_no_list() {
    use AreaState::{Disabled, Ready, Starting, Unavailable};
    let cases = [
        (
            Unavailable,
            Some("calistod is not running"),
            Stand::NoService,
            copy::connections::ABSENT_TITLE,
        ),
        (
            Unavailable,
            Some("network view is disabled"),
            Stand::SwitchedOff,
            copy::connections::OFF_TITLE,
        ),
        (
            Disabled,
            None,
            Stand::SwitchedOff,
            copy::connections::OFF_TITLE,
        ),
        (
            Unavailable,
            Some("calistod refused this session"),
            Stand::Refused,
            copy::connections::DENIED_TITLE,
        ),
        (
            Unavailable,
            Some("connecting to calistod"),
            Stand::Loading,
            copy::states::LOADING,
        ),
        (Starting, None, Stand::Loading, copy::states::LOADING),
        (
            Unavailable,
            Some(NEEDS_NEWER),
            Stand::Newer,
            copy::connections::OLD_TITLE,
        ),
        (
            Unavailable,
            Some("kernel 7.4.1 has no function tcp_connect to attach to"),
            Stand::Error,
            copy::connections::UNREADABLE,
        ),
        (Ready, None, Stand::Empty, copy::connections::EMPTY_TITLE),
    ];
    for size in [WIDE, NARROW] {
        for (state, reason, stand, title) in cases.clone() {
            let env = stubbed(state, reason);
            assert_eq!(states::stand(&env.source.area(Area::Connections)), stand);
            let found = board_texts(&env, size);
            assert!(has(&found, title), "{stand:?}: no {title:?} in {found:?}");
            let window = on_window(&env, size);
            assert!(
                !window.iter().any(|t| t == "Floorp"),
                "{stand:?} drew a list"
            );
        }
    }
    let off = board_texts(&stubbed(AreaState::Disabled, None), WIDE);
    assert!(has(&off, copy::connections::OFF_COMMAND));
    let env = stubbed(
        AreaState::Unavailable,
        Some("kernel 7.4.1 has no function tcp_connect to attach to"),
    );
    let found = board_texts(&env, WIDE);
    assert!(has(
        &found,
        &copy::connections::calisto_says("kernel 7.4.1 has no function tcp_connect to attach to")
    ));
    assert!(has(&found, copy::connections::STILL_WORKS));
    let found = board_texts(
        &stubbed(AreaState::Unavailable, Some("calistod is not running")),
        WIDE,
    );
    assert!(has(&found, copy::connections::SERVICE_COMMAND));
    assert!(has(&found, copy::states::COPY_COMMAND));
}

/// Every text of the whole window on Conexiones.
fn on_window(env: &Env, size: (f32, f32)) -> Vec<String> {
    let mut app = Barita::new(env.clone());
    app.select(Section::Connections);
    let view = build(size, |cx| celestina_app::App::view(&app, cx));
    texts_of(&view)
}

#[test]
fn a_ready_area_with_items_shows_the_page_not_a_board() {
    let env = preview();
    assert_eq!(
        states::stand(&env.source.area(Area::Connections)),
        Stand::Page
    );
    assert!(board_texts(&env, WIDE).is_empty());
    let found = on_window(&env, WIDE);
    assert!(has(&found, "Floorp"));
    assert!(has(&found, copy::section::CONNECTIONS));
}

#[test]
fn a_link_that_is_down_keeps_the_window_wide_board() {
    let env = env_of(FakeSource::preview().with_link(Link::Stopped));
    let found = board_texts(&env, WIDE);
    assert!(has(&found, copy::states::STOPPED_TITLE));
}

#[test]
fn under_720_px_the_list_leads_to_the_detail_and_back() {
    let env = preview();
    let mut c = Connections::new();
    let list_view = page(&c, &env, NARROW);
    assert!(find(&list_view, list::row_key(FLOORP)).is_some());
    assert!(find(&list_view, detail::back_key()).is_none());
    assert!(find(&list_view, detail::notify_key()).is_none());
    let detail_view = open(&mut c, &env, FLOORP, NARROW);
    assert!(find(&detail_view, detail::back_key()).is_some());
    assert!(find(&detail_view, detail::notify_key()).is_some());
    assert!(find(&detail_view, list::row_key(CLAUDE)).is_none());
    assert!(c.handle(&click(detail::back_key()), &env, None).taken);
    let again = page(&c, &env, NARROW);
    assert!(find(&again, detail::back_key()).is_none());
    assert!(find(&again, list::row_key(CLAUDE)).is_some());
    // Wide, both sides are there at once and there is no back button.
    let wide = page(&c, &env, WIDE);
    assert!(find(&wide, list::row_key(CLAUDE)).is_some());
    assert!(find(&wide, detail::notify_key()).is_some());
    assert!(find(&wide, detail::back_key()).is_none());
}

#[test]
fn the_unnamed_bucket_is_named_for_the_person_and_says_why() {
    let env = preview();
    let mut c = Connections::new();
    let view = open(&mut c, &env, UNRESOLVED, WIDE);
    let found = texts_of(&view);
    assert!(has(&found, copy::connections::UNRESOLVED_NAME));
    assert!(has(&found, copy::connections::UNRESOLVED_LINE));
}

#[test]
fn tab_reaches_the_rows_the_switch_and_the_buttons() {
    let env = preview();
    let mut c = Connections::new();
    let view = open(&mut c, &env, FLOORP, WIDE);
    let mut keys = Vec::new();
    focusable(&view, &mut keys);
    for item in list::items(&env) {
        assert!(
            keys.contains(&list::row_key(&item.key)),
            "row of {}",
            item.key
        );
    }
    assert!(keys.contains(&detail::notify_key()));
    assert!(keys.contains(&detail::know_all_key()));
    assert!(keys.contains(&detail::search_key()) || find(&view, detail::search_key()).is_some());
    for d in new_ones(&env, FLOORP) {
        assert!(
            keys.contains(&detail::know_key(&d)),
            "button of {:?}",
            d.name
        );
    }
    // The first Tab stop is the list's first row, the switch comes after the rows.
    assert_eq!(keys.first(), Some(&list::row_key(CLAUDE)));
}

#[test]
fn controls_do_nothing_without_the_action_or_while_a_call_is_pending() {
    // A link that cannot change anything.
    let env = env_of(FakeSource::preview().with_link(Link::ReadOnly));
    let mut c = Connections::new();
    open(&mut c, &env, FLOORP, WIDE);
    for key in [detail::know_all_key(), detail::notify_key()] {
        let handled = c.handle(&click(key), &env, None);
        assert!(handled.job.is_none());
    }
    let found = texts_of(&page(&c, &env, WIDE));
    assert!(has(&found, copy::connections::READ_ONLY_LINE));
    // A second click waits for the first call.
    let env = preview();
    let mut c = Connections::new();
    open(&mut c, &env, FLOORP, WIDE);
    let first = c.handle(&click(detail::know_all_key()), &env, None);
    assert!(first.job.is_some());
    assert!(c.busy());
    let second = c.handle(&click(detail::notify_key()), &env, None);
    assert!(second.job.is_none());
    let _ = c.settle(
        first
            .job
            .map(super::Job::run)
            .unwrap_or_else(|| unreachable!()),
    );
    assert!(!c.busy());
}

#[test]
fn a_refused_call_is_told_and_a_stale_answer_is_ignored() {
    let env = preview();
    let mut c = Connections::new();
    open(&mut c, &env, FLOORP, WIDE);
    let job = c
        .handle(&click(detail::know_all_key()), &env, None)
        .job
        .unwrap_or_else(|| unreachable!("a call starts"));
    let mut acted = job.run();
    acted.tag += 1;
    assert_eq!(c.settle(acted), Outcome::Quiet);
    assert!(c.busy());
    let job = c
        .handle(&UiEvent::NoticeAction(super::UNDO), &env, None)
        .job;
    assert!(job.is_none(), "the undo waits for the call in flight");
}

#[test]
fn leaving_the_page_stops_following_destinations() {
    let env = preview();
    let mut c = Connections::new();
    open(&mut c, &env, FLOORP, WIDE);
    assert!(!dests(&env, FLOORP).is_empty());
    c.leave(&env);
    assert!(env.source.area(Area::Destinations).items.is_empty());
}

#[test]
fn the_detail_keeps_the_application_it_shows_when_the_list_reorders() {
    let env = preview();
    let c = Connections::new();
    let items = list::items(&env);
    assert_eq!(c.current(&items).map(|i| i.key.as_str()), Some(CLAUDE));
    let _ = page(&c, &env, WIDE);
    // Floorp becomes the most recent: the list's first changes, the detail does not.
    let mut reordered = items.clone();
    reordered.sort_by_key(|item| item.key != FLOORP);
    assert_eq!(reordered[0].key, FLOORP);
    assert_eq!(c.current(&reordered).map(|i| i.key.as_str()), Some(CLAUDE));
}

/// The preview, except that the followed destinations are in `state`, with `reason`.
struct Late {
    inner: FakeSource,
    state: AreaState,
    reason: Option<&'static str>,
}

impl Source for Late {
    fn link(&self) -> Link {
        self.inner.link()
    }

    fn actions(&self) -> Vec<ActionKind> {
        self.inner.actions()
    }

    fn area(&self, area: Area) -> AreaView {
        if area == Area::Destinations {
            AreaView {
                state: self.state.clone(),
                revision: 0,
                items: Vec::new(),
                reason: self.reason.map(str::to_owned),
            }
        } else {
            self.inner.area(area)
        }
    }

    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        self.inner.act(actions, dry_run)
    }

    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.inner.undo(id)
    }
}

#[test]
fn destinations_not_ready_say_they_load_or_cannot_be_read_and_never_no_match() {
    let cases = [
        (
            AreaState::Starting,
            None,
            copy::connections::LOADING_DESTINATIONS,
        ),
        (
            AreaState::Unavailable,
            None,
            copy::connections::LOADING_DESTINATIONS,
        ),
        (
            AreaState::Unavailable,
            Some("calistod is not running"),
            copy::connections::DESTINATIONS_UNAVAILABLE,
        ),
        (
            AreaState::Disabled,
            None,
            copy::connections::DESTINATIONS_UNAVAILABLE,
        ),
    ];
    for (state, reason, line) in cases {
        let env = env_of(Late {
            inner: FakeSource::preview(),
            state,
            reason,
        });
        let found = texts_of(&page(&Connections::new(), &env, WIDE));
        assert!(has(&found, line), "{line} in {found:?}");
        assert!(!has(&found, copy::connections::NO_MATCH));
    }
}

// Network blocks on the page.

const MAGNETITA: &str = "user:magnetitad.service";
const OPENCODE: &str = "exe:/usr/bin/opencode";
const NETWORK_MANAGER: &str = "system:NetworkManager.service";

fn blocks_env() -> (Env, Arc<FakeSource>) {
    let fake = Arc::new(FakeSource::preview());
    fake.set_now(crate::source::TEST_NOW);
    let env = Env {
        source: Arc::clone(&fake) as Arc<dyn Source>,
        workers: Workers::new(),
        zone: Zone::utc(),
    };
    (env, fake)
}

fn enabled(view: &View, key: Key) -> Option<bool> {
    find(view, key).map(|node| node.interactive)
}

fn dest_named(env: &Env, key: &str, name: &str) -> DestinationItem {
    dests(env, key)
        .into_iter()
        .find(|d| d.name.as_deref() == Some(name))
        .unwrap_or_else(|| unreachable!("{name} is in the preview"))
}

/// Sends what the page asked and lets the fake's window show.
fn apply(env: &Env, ask: Option<Ask>) {
    let Some(ask) = ask else {
        unreachable!("the page asked nothing");
    };
    let mut blocks = Blocks::new();
    let job = blocks.prepare(env, ask);
    let Ok(job) = job else {
        unreachable!("nothing else is in flight");
    };
    blocks.settle(job.run());
}

#[test]
fn the_network_card_says_each_applications_state() {
    let (env, _) = blocks_env();
    let mut c = Connections::new();
    let cases = [
        (MAGNETITA, words::CAN_USE, Some(network::cut_key())),
        (CLAUDE, words::CUT_OFF, Some(network::uncut_key())),
        (NETWORK_MANAGER, words::PROTECTED, None),
        (OPENCODE, words::UNBLOCKABLE, None),
    ];
    for (app, title, button) in cases {
        let found = open(&mut c, &env, app, WIDE);
        assert!(has(&texts_of(&found), title), "{app}");
        for key in [network::cut_key(), network::uncut_key()] {
            assert_eq!(find(&found, key).is_some(), button == Some(key), "{app}");
        }
    }
}

#[test]
fn without_permission_nothing_can_be_blocked_and_the_card_says_why() {
    let (env, fake) = blocks_env();
    fake.set_net_detail(Some(NetDetail::Paused));
    let mut c = Connections::new();
    let found = open(&mut c, &env, MAGNETITA, WIDE);
    assert!(has(&texts_of(&found), words::PAUSED));
    assert_eq!(enabled(&found, network::cut_key()), Some(false));
    let row = &dests(&env, MAGNETITA)[0];
    assert_eq!(enabled(&found, network::block_key(row)), Some(false));
    assert!(c
        .handle(&click(network::cut_key()), &env, None)
        .ask
        .is_none());
    assert!(c.modal_dialog().is_none());
}

#[test]
fn a_blocked_destination_shows_its_mark() {
    let (env, _) = blocks_env();
    let mut c = Connections::new();
    // Wide enough for the whole second line beside the day's rejections.
    let found = open(&mut c, &env, FLOORP, (1280.0, 800.0));
    let ads = dest_named(&env, FLOORP, "ads.example.net");
    let other = dest_named(&env, FLOORP, "www.example.com");
    let shown = texts_of(&found);
    assert!(has(&shown, words::CHIP_BLOCKED));
    assert!(has(&shown, &words::rejected_today(4)));
    assert!(has(&shown, &words::blocked_destinations(1)));
    assert!(find(&found, network::block_key(&ads)).is_none());
    assert_eq!(enabled(&found, network::block_key(&other)), Some(true));

    // The preview's rule covers the subdomains too: the row leads to it.
    assert!(find(&found, network::unblock_key(&ads)).is_none());
    assert!(has(&shown, &words::covered_by("ads.example.net")));
    assert_eq!(enabled(&found, network::see_rule_key(&ads)), Some(true));
}

#[test]
fn a_cut_application_marks_its_rows_and_the_list_without_row_buttons() {
    let (env, _) = blocks_env();
    let mut c = Connections::new();
    let found = open(&mut c, &env, CLAUDE, WIDE);
    let row = &dests(&env, CLAUDE)[0];
    assert!(has(&texts_of(&found), words::CHIP_CUT));
    assert!(has(&texts_of(&found), words::CHIP_BLOCKED));
    assert!(find(&found, network::block_key(row)).is_none());
    assert!(find(&found, network::see_rule_key(row)).is_none());
    let handled = c.handle(&click(network::uncut_key()), &env, None);
    assert_eq!(
        handled.ask,
        Some(Ask::Remove {
            id: "n2".to_owned()
        })
    );
}

#[test]
fn confirming_a_destination_block_asks_for_it_and_the_row_waits_to_be_kept() {
    let (env, _) = blocks_env();
    let mut c = Connections::new();
    open(&mut c, &env, FLOORP, WIDE);
    let lan = dests(&env, FLOORP)
        .into_iter()
        .find(|d| d.name.is_none() && d.addresses.first().is_some_and(|a| a == "192.168.1.20"))
        .unwrap_or_else(|| unreachable!("the preview has a printer"));

    assert!(c
        .handle(&click(network::block_key(&lan)), &env, None)
        .ask
        .is_none());
    let dialog = c
        .modal_dialog()
        .map(|d| build(WIDE, |cx| d.view(true, None, cx)));
    let shown = dialog.as_ref().map(texts_of).unwrap_or_default();
    assert!(has(&shown, words::LAN));
    assert!(has(&shown, &words::browser("Floorp")));
    let mut order = Vec::new();
    if let Some(dialog) = &dialog {
        focusable(dialog, &mut order);
    }
    assert_eq!(order.first(), Some(&dialog::cancel_key()));

    let handled = c.handle(&click(dialog::ok_key()), &env, None);

    assert!(c.modal_dialog().is_none());
    assert_eq!(
        handled.ask,
        Some(Ask::Block {
            app: FLOORP.to_owned(),
            dest: Some(RuleDest::Addr {
                addr: "192.168.1.20".to_owned()
            }),
        })
    );
    apply(&env, handled.ask);
    let found = page(&c, &env, WIDE);
    assert!(has(&texts_of(&found), words::CHIP_PENDING));
    // A window runs: no other block until it ends.
    assert_eq!(enabled(&found, network::cut_key()), Some(false));
}

#[test]
fn cancelling_closes_the_dialog_and_gives_the_focus_back() {
    let (env, _) = blocks_env();
    let mut c = Connections::new();
    open(&mut c, &env, MAGNETITA, WIDE);
    c.handle(&click(network::cut_key()), &env, None);
    assert!(c.modal_dialog().is_some());

    let handled = c.handle(&click(dialog::cancel_key()), &env, None);

    assert_eq!(handled.focus, Some(network::cut_key()));
    assert!(handled.ask.is_none());
    assert!(c.modal_dialog().is_none());
}

/// Blocks `name` for `app` and, unless `pending`, keeps it; the rule's id.
fn block_name(fake: &FakeSource, app: &str, name: &str, subdomains: bool, pending: bool) -> String {
    let added = fake.net(&NetRequest::Add {
        app: app.to_owned(),
        dest: Some(RuleDest::Name {
            name: name.to_owned(),
            subdomains,
        }),
    });
    let Ok(added) = added else {
        unreachable!("the fake takes the rule: {added:?}");
    };
    if !pending {
        let change = added.change.unwrap_or_default();
        assert!(fake.net(&NetRequest::Keep { change }).is_ok());
    }
    added.rule.unwrap_or_default()
}

#[test]
fn a_row_under_a_rule_with_subdomains_says_the_rule_and_leads_to_it() {
    for (domain, pending) in [
        ("example.com", false),
        ("www.example.com", false),
        ("example.com", true),
    ] {
        let (env, fake) = blocks_env();
        let id = block_name(&fake, FLOORP, domain, true, pending);
        let mut c = Connections::new();
        let found = open(&mut c, &env, FLOORP, NARROW);
        let row = dest_named(&env, FLOORP, "www.example.com");
        let shown = texts_of(&found);
        assert!(has(&shown, &words::covered_by(domain)), "{shown:#?}");
        assert_eq!(has(&shown, words::CHIP_PENDING), pending, "{domain}");
        assert!(find(&found, network::unblock_key(&row)).is_none());
        assert_eq!(enabled(&found, network::see_rule_key(&row)), Some(true));
        assert_eq!(
            label_in(&found, network::see_rule_key(&row)),
            Some(words::see_rule(domain))
        );
        let before = fake.area(Area::NetRules).items.len();

        let handled = c.handle(&click(network::see_rule_key(&row)), &env, None);

        assert!(handled.ask.is_none() && handled.job.is_none());
        assert_eq!(handled.show_rule, Some(ShowRule(Some(id))));
        assert_eq!(fake.area(Area::NetRules).items.len(), before);
    }
}

#[test]
fn a_row_under_its_exact_rule_keeps_the_undo() {
    let (env, fake) = blocks_env();
    let id = block_name(&fake, FLOORP, "www.example.com", false, false);
    let mut c = Connections::new();
    let found = open(&mut c, &env, FLOORP, WIDE);
    let row = dest_named(&env, FLOORP, "www.example.com");
    assert!(find(&found, network::see_rule_key(&row)).is_none());
    assert_eq!(enabled(&found, network::unblock_key(&row)), Some(true));
    assert!(!has(
        &texts_of(&found),
        &words::covered_by("www.example.com")
    ));
    let handled = c.handle(&click(network::unblock_key(&row)), &env, None);
    assert_eq!(handled.ask, Some(Ask::Remove { id }));
}

#[test]
fn a_rule_removed_before_the_press_leads_to_bloqueos_without_highlight() {
    let (env, fake) = blocks_env();
    let id = block_name(&fake, FLOORP, "example.com", true, false);
    let mut c = Connections::new();
    let _ = open(&mut c, &env, FLOORP, WIDE);
    let row = dest_named(&env, FLOORP, "www.example.com");
    assert!(fake.net(&NetRequest::Remove { id }).is_ok());

    let handled = c.handle(&click(network::see_rule_key(&row)), &env, None);

    let Some(show) = handled.show_rule else {
        unreachable!("the press leads to Bloqueos");
    };
    let mut app = Barita::new(env.clone());
    app.select(Section::Connections);
    assert_eq!(app.go_to_rule(&show), None);
    assert_eq!(app.section(), Section::Blocks);
}
