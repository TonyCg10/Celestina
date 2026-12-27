// language-contract: allow-non-english
//! The chooser window and its launch-token wait, driven without a compositor:
//! views built through the control surface, events fed to [`Choosers`].

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use super::{
    window::{self, ChooserWindow, Outcome, LAUNCH_TOKEN_WAIT},
    Ask, Badge, Choice, ChooseAnswer, ChooseRequest, Choosers, Intro, Loaded, Row,
};
use celestina_app::{
    controls::testing::texts, ControlSurface, Key, SurfaceLook, UiEvent, View, ViewCx, WindowId,
};
use celestina_paint::{IconKey, Theme};
use celestina_ui::{KeyMods, ListKey, TextFit, Tree, ViewKind};
use siderita_model::copy;

const ID: WindowId = WindowId(1);

fn row(id: &str, name: &str, badge: Option<Badge>) -> Row {
    Row {
        id: id.to_owned(),
        name: name.to_owned(),
        badge,
    }
}

fn numbered(n: usize) -> Vec<Row> {
    (0..n)
        .map(|i| row(&format!("app{i}"), &format!("App {i}"), None))
        .collect()
}

fn request(filename: Option<&str>, uri: Option<&str>, n: usize) -> ChooseRequest {
    ChooseRequest {
        token: "c1".to_owned(),
        app_id: "one.ablaze.floorp".to_owned(),
        parent_window: String::new(),
        choices: (0..n).map(|i| format!("app{i}")).collect(),
        last_choice: None,
        content_type: "text/plain".to_owned(),
        filename: filename.map(str::to_owned),
        uri: uri.map(str::to_owned),
        activation_token: Some("incoming".to_owned()),
        answer: ChooseAnswer::default(),
    }
}

fn loaded(rows: Vec<Row>, intro: Option<Intro>) -> Loaded {
    Loaded {
        token: "c1".to_owned(),
        generation: 0,
        rows,
        icons: Vec::new(),
        intro,
    }
}

fn intro(requester: Option<&str>, store: bool) -> Intro {
    Intro {
        description: Some("Documento de texto".to_owned()),
        requester: requester.map(str::to_owned),
        store,
    }
}

fn window(rows: Vec<Row>, intro: Intro) -> ChooserWindow {
    ChooserWindow::open(
        request(Some("notas.txt"), None, rows.len()),
        loaded(rows, Some(intro)),
    )
}

fn build(window: &ChooserWindow) -> View {
    build_at(window, &Theme::dark(), (440.0, 560.0))
}

fn build_at(window: &ChooserWindow, theme: &Theme, size: (f32, f32)) -> View {
    let tree = Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        window.view(cx, Instant::now())
    })
}

fn shown(window: &ChooserWindow) -> Vec<String> {
    let mut out = Vec::new();
    texts(&build(window), &mut out);
    out
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn icons(view: &View, out: &mut Vec<IconKey>) {
    if let ViewKind::Icon { key, .. } = &view.kind {
        out.push(key.clone());
    }
    for child in &view.children {
        icons(child, out);
    }
}

fn down(window: &mut ChooserWindow, now: Instant) {
    let ev = UiEvent::Key(window::search_key(), ListKey::Down, KeyMods::default());
    assert_eq!(window.event(&ev, now), Outcome::Stay);
}

#[test]
fn the_window_shows_the_approved_parts() {
    let rows = vec![
        row("zed", "Zed", Some(Badge::Last)),
        row("vim", "Vim", Some(Badge::Default)),
    ];
    let mut load = loaded(rows, Some(intro(Some("Floorp"), true)));
    load.icons = vec![("zed".to_owned(), PathBuf::from("/icons/zed.png"))];
    let window = ChooserWindow::open(request(Some("notas.txt"), None, 2), load);
    let lines = shown(&window);
    for expected in [
        "Abrir «notas.txt» con",
        "Documento de texto · text/plain",
        "Lo pide Floorp",
        "Zed",
        "Vim",
        copy::OPEN_WITH_LAST_BADGE,
        copy::OPEN_WITH_DEFAULT_BADGE,
    ] {
        assert!(
            lines.contains(&expected.to_owned()),
            "{expected:?} in {lines:?}"
        );
    }
    let view = build(&window);
    assert!(lines.contains(&copy::DIALOG_CANCEL.to_owned()));
    assert!(lines.contains(&copy::OPEN_WITH_OPEN.to_owned()));
    assert!(find(&view, window::store_key()).is_some(), "the store row");
    let mut found = Vec::new();
    icons(&view, &mut found);
    assert!(found.contains(&IconKey::File(PathBuf::from("/icons/zed.png"))));
    assert!(
        found.contains(&IconKey::Semantic("app-window")),
        "Vim has the generic glyph"
    );
}

#[test]
fn a_link_titles_by_host() {
    let request = request(None, Some("https://user@example.org:8443/a/b?q=1"), 1);
    let window = ChooserWindow::open(request, loaded(numbered(1), Some(intro(None, false))));
    assert_eq!(window.title(), "Abrir example.org con");
}

#[test]
fn zero_choices_offer_the_store() {
    let with = window(Vec::new(), intro(None, true));
    assert!(shown(&with).contains(&copy::CHOOSER_EMPTY.to_owned()));
    assert!(shown(&with).contains(&copy::CHOOSER_STORE.to_owned()));
    assert!(find(&build(&with), window::open_key()).is_some());
    let without = window(Vec::new(), intro(None, false));
    let view = build(&without);
    assert!(find(&view, window::open_key()).is_none(), "only Cancelar");
    assert!(find(&view, window::cancel_key()).is_some());
}

#[test]
fn keys() {
    let now = Instant::now();
    let mut w = window(numbered(14), intro(None, false));
    assert!(w.has_search_for_test());
    down(&mut w, now);
    down(&mut w, now);
    assert_eq!(
        w.event(&UiEvent::Activate(window::search_key()), now),
        Outcome::Chose("app2".to_owned())
    );
    assert_eq!(w.event(&UiEvent::Escape, now), Outcome::Cancel);
    w.set_query("App 1");
    assert_eq!(
        w.selected(),
        Some("app1"),
        "a typed query jumps to the first match"
    );
    // A double click on a row opens it.
    let mut w = window(numbered(3), intro(None, false));
    let key = window::row_key("app1");
    assert_eq!(w.event(&UiEvent::Click(key), now), Outcome::Stay);
    assert_eq!(w.selected(), Some("app1"));
    let later = now + Duration::from_millis(100);
    assert_eq!(
        w.event(&UiEvent::Click(key), later),
        Outcome::Chose("app1".to_owned())
    );
}

#[test]
fn hover_does_not_select() {
    let mut w = window(numbered(3), intro(None, false));
    let ev = UiEvent::HoverChanged(window::row_key("app2"), true);
    assert_eq!(w.event(&ev, Instant::now()), Outcome::Stay);
    assert_eq!(w.selected(), Some("app0"));
}

#[test]
fn abrir_is_disabled_without_a_visible_row() {
    let now = Instant::now();
    let mut w = window(numbered(14), intro(None, false));
    w.set_query("zzz");
    assert_eq!(w.selected(), None);
    let view = build(&w);
    assert!(shown(&w).contains(&copy::chooser_no_match("zzz")));
    assert!(find(&view, window::open_key()).is_some_and(|open| !open.interactive));
    assert_eq!(
        w.event(&UiEvent::Click(window::open_key()), now),
        Outcome::Stay
    );
}

#[test]
fn requester_line_only_for_a_named_sandboxed_app() {
    let named = window(numbered(1), intro(Some("Floorp"), false));
    assert!(shown(&named).contains(&copy::chooser_requester("Floorp")));
    let unnamed = window(numbered(1), intro(None, false));
    assert!(!shown(&unnamed)
        .iter()
        .any(|line| line.starts_with("Lo pide")));
}

#[test]
fn update_animates_entering_and_leaving_rows() {
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let mut w = window(numbered(2), intro(None, false));
    let mut next = numbered(2);
    next.remove(0);
    next.push(row("new", "New", None));
    w.update(loaded(next, None), t0);
    assert_eq!(w.row_height("new", t0), 0.0);
    let mid = w.row_height("new", ms(100));
    assert!(mid > 0.0 && mid < 40.0, "{mid}");
    assert_eq!(w.row_height("new", ms(200)), 40.0);
    assert_eq!(w.row_height("app0", t0), 40.0, "leaving starts full");
    assert_eq!(w.row_height("app0", ms(160)), 0.0);
    assert!(w.tick(ms(100)), "frames stay due while rows move");
    assert!(!w.tick(ms(300)), "and stop when they land");

    let mut still = window(numbered(2), intro(None, false));
    still.set_reduced_motion(true);
    still.update(loaded(vec![row("new", "New", None)], None), t0);
    assert_eq!(still.row_height("new", t0), 40.0, "reduced motion skips it");
    assert!(!still.tick(t0));
}

// ----- the answer and the launch token

struct Rig {
    choosers: Choosers,
    answer: ChooseAnswer,
    spawned: Arc<Mutex<Vec<String>>>,
    now: Instant,
}

impl Rig {
    fn new(store: bool) -> Rig {
        let spawned = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&spawned);
        let mut choosers = Choosers::with_spawner(Box::new(move |content_type| {
            if let Ok(mut list) = record.lock() {
                list.push(content_type.to_owned());
            }
        }));
        let request = request(Some("notas.txt"), None, 3);
        let answer = request.answer.clone();
        let now = Instant::now();
        let job = choosers.request(request);
        assert!(job.first);
        assert!(choosers
            .loaded(loaded(numbered(3), Some(intro(None, store))), now)
            .is_none());
        assert!(matches!(
            choosers.take_asks().as_slice(),
            [Ask::Open { .. }]
        ));
        choosers.bound("c1", ID);
        Rig {
            choosers,
            answer,
            spawned,
            now,
        }
    }

    fn click_open(&mut self) -> Option<super::Fx> {
        self.choosers
            .event(ID, &UiEvent::Click(window::open_key()), self.now)
    }

    fn closed(&mut self) -> bool {
        self.choosers
            .take_asks()
            .iter()
            .any(|ask| *ask == Ask::Close("c1".to_owned()))
    }

    fn spawns(&self) -> Vec<String> {
        self.spawned
            .lock()
            .map(|list| list.clone())
            .unwrap_or_default()
    }
}

fn chose(id: &str, token: Option<&str>) -> Option<Option<Choice>> {
    Some(Some(Choice {
        id: id.to_owned(),
        activation_token: token.map(str::to_owned),
    }))
}

#[test]
fn the_answer_waits_for_the_token() {
    let mut rig = Rig::new(false);
    let fx = rig.click_open();
    assert_eq!(fx.and_then(|fx| fx.ask_token).as_deref(), Some("app0"));
    assert_eq!(rig.answer.peek(), None, "nothing answered before the token");
    assert!(!rig.closed());
    rig.choosers.token_requested(ID, Some(7));
    rig.choosers.launch_token(ID, 8, Some("other".to_owned()));
    assert_eq!(
        rig.answer.peek(),
        None,
        "a token for another request is ignored"
    );
    rig.choosers.launch_token(ID, 7, Some("fresh".to_owned()));
    assert_eq!(rig.answer.peek(), chose("app0", Some("fresh")));
    assert!(rig.closed());
}

#[test]
fn a_late_token_falls_back_to_the_incoming_one() {
    let mut rig = Rig::new(false);
    rig.click_open();
    rig.choosers.token_requested(ID, Some(7));
    assert!(
        !rig.choosers.tick(ID, rig.now + LAUNCH_TOKEN_WAIT / 2, true)
            || rig.answer.peek().is_none()
    );
    assert_eq!(rig.answer.peek(), None, "still waiting at half the time");
    rig.choosers.tick(ID, rig.now + LAUNCH_TOKEN_WAIT, true);
    assert_eq!(
        rig.answer.peek(),
        chose("app0", None),
        "the service adds the incoming token"
    );
    assert!(rig.closed());
    rig.choosers.launch_token(ID, 7, Some("late".to_owned()));
    assert_eq!(
        rig.answer.peek(),
        chose("app0", None),
        "a late token changes nothing"
    );
}

#[test]
fn no_request_id_answers_at_once_without_a_token() {
    let mut rig = Rig::new(false);
    rig.click_open();
    rig.choosers.token_requested(ID, None);
    assert_eq!(rig.answer.peek(), chose("app0", None));
    assert!(rig.closed());
}

#[test]
fn a_close_while_waiting_answers_nothing_more() {
    let mut rig = Rig::new(false);
    rig.click_open();
    rig.choosers.token_requested(ID, Some(7));
    rig.answer.send(None); // the service answers 1 before it posts the close
    rig.choosers.withdraw("c1");
    assert!(rig.closed());
    rig.choosers.launch_token(ID, 7, Some("late".to_owned()));
    assert_eq!(rig.answer.peek(), Some(None));
}

#[test]
fn the_window_never_launches_the_choice() {
    let mut rig = Rig::new(true);
    rig.click_open();
    rig.choosers.token_requested(ID, Some(7));
    rig.choosers.launch_token(ID, 7, None);
    assert!(
        rig.spawns().is_empty(),
        "choosing spawns nothing: xdp launches"
    );
    // Only the store row spawns, and answers 1.
    let mut rig = Rig::new(true);
    rig.choosers
        .event(ID, &UiEvent::Click(window::store_key()), rig.now);
    assert_eq!(rig.spawns(), vec!["text/plain".to_owned()]);
    assert_eq!(rig.answer.peek(), Some(None));
    assert!(rig.closed());
}

#[test]
fn cancel_and_a_closed_window_answer_one() {
    let mut rig = Rig::new(false);
    rig.choosers
        .event(ID, &UiEvent::Click(window::cancel_key()), rig.now);
    assert_eq!(rig.answer.peek(), Some(None));
    assert!(rig.closed());
    let rig = Rig::new(false);
    let mut choosers = rig.choosers;
    choosers.closed(ID);
    assert_eq!(rig.answer.peek(), Some(None));
}

#[test]
fn updates_while_loading_ask_a_second_read() {
    let mut choosers = Choosers::default();
    choosers.request(request(Some("a"), None, 2));
    assert!(choosers.update("c1", vec!["app9".to_owned()]).is_none());
    let job = choosers.loaded(
        loaded(numbered(2), Some(intro(None, false))),
        Instant::now(),
    );
    assert_eq!(
        job.map(|job| (job.choices, job.generation)),
        Some((vec!["app9".to_owned()], 1))
    );
    assert!(
        choosers.update("nope", Vec::new()).is_none(),
        "unknown tokens are ignored"
    );
}

/// At the size it asks for, every part is inside the window, whatever the
/// length of the texts it was given.
#[test]
fn the_requested_size_fits_the_content() {
    use celestina_app::controls::testing::fit::check_fit_at;
    let long = "IMG_20261225_".repeat(20);
    let long_rows = |n| -> Vec<Row> {
        (0..n)
            .map(|i| row(&format!("app{i}"), &long, Some(Badge::Default)))
            .collect()
    };
    let mut heights = Vec::new();
    for (file, rows) in [
        ("notas.txt", numbered(2)),
        ("notas.txt", numbered(7)),
        ("notas.txt", Vec::new()),
        (long.as_str(), long_rows(2)),
        (long.as_str(), long_rows(40)),
    ] {
        let mut request = request(Some(file), None, rows.len());
        if file == long {
            request.content_type = format!("application/{}", "x-long.".repeat(20));
        }
        let window = ChooserWindow::open(request, loaded(rows, Some(intro(Some(&long), true))));
        let (w, h) = window.size();
        assert_eq!(
            check_fit_at(
                &|theme, size| build_at(&window, theme, size),
                (w as f32, h as f32),
                32.0
            ),
            Vec::new()
        );
        heights.push(h);
    }
    assert!(heights[0] < heights[1], "{heights:?}");
    assert_eq!(heights[4], window::MAX_HEIGHT);
}

/// The lines over the list wrap instead of running past the window's edge.
#[test]
fn the_head_lines_wrap_to_the_window() {
    let view = build(&window(numbered(2), intro(Some("Floorp"), false)));
    for key in ["sidc-title", "sidc-subtitle", "sidc-requester"] {
        let line = find(&view, Key::named(key)).map(|line| &line.kind);
        assert!(
            matches!(line, Some(ViewKind::Text { max_width: Some(w), .. }) if *w < 440.0),
            "{key}: {line:?}"
        );
    }
}

/// The row's name elides to what the layout leaves it.
#[track_caller]
fn assert_cut(window: &ChooserWindow, id: &str) {
    let view = build(window);
    let title = Key::named(&format!("{:?}/title", window::row_key(id)));
    let fit = find(&view, title).map(|node| match &node.kind {
        ViewKind::Text { fit, .. } => *fit,
        _ => TextFit::Natural,
    });
    assert_eq!(fit, Some(TextFit::End));
}

/// The name of a long launcher is cut, its badge is not pushed out.
#[test]
fn a_long_app_name_leaves_room_for_its_badge() {
    let window = window(
        vec![row("long", &"Nombre".repeat(20), Some(Badge::Default))],
        intro(None, false),
    );
    let lines = shown(&window);
    assert!(lines.contains(&copy::OPEN_WITH_DEFAULT_BADGE.to_owned()));
    assert_cut(&window, "long");
}

/// Wide glyphs count whole: the window grows with a CJK title, and a CJK name
/// is cut before its badge.
#[test]
fn wide_glyphs_take_their_room() {
    let height = |title: &str| {
        let request = request(Some(title), None, 1);
        ChooserWindow::open(request, loaded(numbered(1), Some(intro(None, false))))
            .size()
            .1
    };
    assert!(height(&"\u{6587}".repeat(60)) > height(&"a".repeat(60)));
    let window = window(
        vec![row("cjk", &"\u{6587}".repeat(40), Some(Badge::Default))],
        intro(None, false),
    );
    assert_cut(&window, "cjk");
}

/// A row that comes back while it leaves is drawn once.
#[test]
fn a_row_back_before_it_left_is_drawn_once() {
    let now = Instant::now();
    let mut window = window(numbered(3), intro(None, false));
    window.set_reduced_motion(false);
    window.update(loaded(numbered(2), None), now);
    window.update(loaded(numbered(3), None), now);
    let lines = shown(&window);
    assert_eq!(lines.iter().filter(|line| *line == "App 2").count(), 1);
}

/// An answered window is drawn as it was until the host closes it.
#[test]
fn an_answered_window_keeps_its_view_until_it_closes() {
    let mut rig = Rig::new(false);
    rig.choosers
        .event(ID, &UiEvent::Click(window::cancel_key()), rig.now);
    assert!(rig.choosers.get(ID).is_none());
    assert!(rig.choosers.drawn(ID).is_some());
    rig.choosers.closed(ID);
    assert!(rig.choosers.drawn(ID).is_none());
}

/// A call whose rows could not be read is answered, not left waiting.
#[test]
fn a_call_that_cannot_be_read_is_cancelled() {
    let mut choosers = Choosers::default();
    let request = request(Some("a"), None, 2);
    let answer = request.answer.clone();
    choosers.request(request);
    choosers.withdraw("c1");
    assert_eq!(answer.peek(), Some(None));
}

#[test]
fn open_with_sets_its_parent() {
    for (word, parent) in [
        ("wayland:abc", Some("wayland:abc")),
        ("x11:1", None),
        ("", None),
    ] {
        let mut choosers = Choosers::with_spawner(Box::new(|_| {}));
        let mut asked = request(None, None, 1);
        asked.parent_window = word.to_owned();
        choosers.request(asked);
        choosers.loaded(loaded(numbered(1), None), Instant::now());
        let asks = choosers.take_asks();
        assert!(
            matches!(&asks[..], [Ask::Open { parent: got, .. }] if got.as_deref() == parent),
            "{word:?}: {asks:?}"
        );
    }
}
