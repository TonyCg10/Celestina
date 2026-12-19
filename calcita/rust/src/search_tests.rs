//! Search, selection, the outline card and links on the bench: page text and
//! links read from the fixtures in the test fed through the worker's replies,
//! and the real worker over `outline.pdf` and `rotated.pdf`.

use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

use calcita_core::annot::Rect;
use calcita_render::{Document, Link, LinkTarget, OutlineItem};
use celestina_app::controls::{testing, CursorShape};
use celestina_paint::Role;
use celestina_ui::{
    Key, KeyMods, PointerButton, PointerEvent, PointerPhase, UiEvent, View, ViewKind,
};

use crate::{
    canvas::{self, canvas_key},
    copy,
    doc::{DocEffect, DocState, Status},
    links::{self, Opener, XdgOpen},
    outline,
    search::{self, Hit, SEARCH_FIELD},
    worker::{Answer, Job, Post, Reply},
};

const LETTER: (f32, f32) = (612.0, 792.0);
const VIEW: (f32, f32) = (800.0, 600.0);
const WINDOW: (f32, f32) = (800.0, 648.0);

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures")
        .join(name)
}

fn bytes(name: &str) -> Arc<[u8]> {
    std::fs::read(fixture(name)).unwrap_or_default().into()
}

fn bench(pages: usize) -> DocState {
    let mut doc = DocState::with_pages(PathBuf::from("informe.pdf"), &vec![LETTER; pages]);
    doc.set_viewport(VIEW);
    doc
}

/// A bench of a fixture's pages and the fixture opened here, whose text and
/// links the tests hand over as the worker would.
fn fixture_bench(name: &str) -> Option<(DocState, Document)> {
    let document = Document::open(bytes(name), "");
    assert!(document.is_ok(), "{name} opens");
    let document = document.ok()?;
    let sizes: Vec<_> = (0..document.page_count())
        .map(|page| document.page_size(page))
        .collect();
    let mut doc = DocState::with_pages(fixture(name), &sizes);
    doc.set_viewport(VIEW);
    Some((doc, document))
}

fn reply(doc: &mut DocState, answer: Answer) -> bool {
    doc.take(Reply { epoch: 0, answer })
}

fn feed_text(doc: &mut DocState, document: &Document, page: usize) {
    let text = document.page_text(page);
    reply(doc, Answer::Text { page, text });
}

fn feed_links(doc: &mut DocState, document: &Document, page: usize) {
    let links = document.links(page);
    reply(doc, Answer::Links { page, links });
}

fn hit(page: usize, y: f64) -> Hit {
    Hit {
        page,
        rects: vec![Rect::new(100.0, y, 160.0, y + 14.0)],
    }
}

/// Searches `query` and hands over `hits` as the worker's last slice.
fn found(doc: &mut DocState, query: &str, hits: Vec<Hit>) {
    search::search_for(doc, query);
    let id = doc.search.run_id();
    reply(
        doc,
        Answer::Hits {
            id,
            hits,
            done: true,
        },
    );
}

fn pointer(
    phase: PointerPhase,
    pos: (f32, f32),
    button: Option<PointerButton>,
    clicks: u8,
) -> UiEvent {
    UiEvent::Pointer(
        canvas_key(),
        PointerEvent {
            phase,
            pos,
            button,
            mods: KeyMods::default(),
            clicks,
        },
    )
}

fn click_at(doc: &mut DocState, pos: (f32, f32), clicks: u8) {
    let left = Some(PointerButton::Left);
    canvas::react(doc, &pointer(PointerPhase::Press, pos, left, clicks));
    canvas::react(doc, &pointer(PointerPhase::Release, pos, left, clicks));
}

/// View px of point (`x`, `y`) of `page`.
fn at(doc: &DocState, page: usize, x: f32, y: f32) -> (f32, f32) {
    let pos = doc.to_view(page, (x, y));
    assert!(pos.is_some(), "page {page} is laid out");
    pos.unwrap_or_default()
}

fn centre(doc: &DocState, page: usize, rect: &Rect) -> (f32, f32) {
    at(
        doc,
        page,
        ((rect.x0 + rect.x1) / 2.0) as f32,
        ((rect.y0 + rect.y1) / 2.0) as f32,
    )
}

fn document_view(doc: &DocState) -> View {
    crate::tests::surface_view(WINDOW, |cx| canvas::document_view(doc, cx))
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn texts(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    testing::texts(view, &mut out);
    out
}

fn copied(doc: &mut DocState) -> Vec<String> {
    canvas::shortcut(doc, canvas::SHORTCUT_COPY, None);
    doc.take_effects()
        .into_iter()
        .filter_map(|effect| match effect {
            DocEffect::Copy(text) => Some(text),
            _ => None,
        })
        .collect()
}

fn channel() -> (Post, mpsc::Receiver<Reply>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let post: Post = Arc::new(move |reply| {
        let _ = tx.lock().map(|tx| tx.send(reply));
    });
    (post, rx)
}

/// A document on its real worker, taking replies until `done` holds.
fn on_worker(name: &str) -> (DocState, mpsc::Receiver<Reply>) {
    let (post, rx) = channel();
    let mut doc = DocState::open(fixture(name), bytes(name), String::new(), post);
    pump(&mut doc, &rx, |doc| doc.status == Status::Ready);
    doc.set_viewport(VIEW);
    (doc, rx)
}

fn pump(doc: &mut DocState, rx: &mpsc::Receiver<Reply>, done: impl Fn(&DocState) -> bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while !done(doc) {
        assert!(Instant::now() < until, "no reply in time: {doc:?}");
        if let Ok(reply) = rx.recv_timeout(Duration::from_millis(50)) {
            doc.take(reply);
        }
    }
}

#[test]
fn ctrl_f_opens_the_card_without_moving_the_pages() {
    let mut doc = bench(12);
    doc.go_to(4);
    let before = (doc.offset(), doc.page);
    assert!(find(&document_view(&doc), search::card_key()).is_none());

    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_FIND, None));
    assert!(doc.search.open);
    assert_eq!((doc.offset(), doc.page), before);
    assert_eq!(doc.take_effects(), [DocEffect::Focus(search::field_key())]);
    assert!(doc.bar_state().search_open);

    let view = document_view(&doc);
    let card = find(&view, search::card_key());
    assert!(card.is_some(), "the card shows");
    let field = find(&view, search::field_key()).map(|v| &v.kind);
    assert!(
        matches!(field, Some(ViewKind::Field { id, placeholder, .. })
            if *id == SEARCH_FIELD && placeholder == copy::SEARCH_PLACEHOLDER),
        "{field:?}"
    );
    // Laid out, the card is 360 wide over the canvas's top right.
    let tree = testing::laid_out(view, WINDOW);
    let rect = testing::rect_of(&tree, search::card_key());
    assert_eq!(rect.w, search::SEARCH_CARD);
    assert!(
        rect.x + rect.w <= WINDOW.0 && rect.x > WINDOW.0 / 2.0,
        "{rect:?}"
    );
}

#[test]
fn hits_are_marked_and_the_current_is_in_view() {
    let mut doc = bench(12);
    doc.go_to(8);
    search::open(&mut doc);
    found(
        &mut doc,
        "report",
        vec![hit(2, 300.0), hit(2, 500.0), hit(9, 100.0)],
    );
    assert_eq!(doc.search.current, Some(0));
    assert_eq!(doc.search.tally().as_deref(), Some("1 de 3"));

    let in_view = |doc: &DocState, index: usize| {
        let hit = &doc.search.hits[index];
        let (x, y, w, h) = doc
            .to_view_rect(hit.page, &hit.rects[0])
            .unwrap_or_default();
        x >= 0.0 && y >= 0.0 && x + w <= VIEW.0 && y + h <= VIEW.1
    };
    assert!(in_view(&doc, 0), "the first hit was scrolled to");

    let view = document_view(&doc);
    let mark = |index: u64| find(&view, Key::indexed("calcita-hit", index << 8));
    let current = mark(0).map(|v| v.kind.clone());
    assert!(
        matches!(
            current,
            Some(ViewKind::Box {
                fill: Some(Role::AccentSoft),
                stroke: Some(Role::Accent),
                ..
            })
        ),
        "{current:?}"
    );
    let other = mark(1).map(|v| v.kind.clone());
    assert!(
        matches!(
            other,
            Some(ViewKind::Box {
                fill: Some(Role::AccentSoft),
                stroke: None,
                ..
            })
        ),
        "{other:?}"
    );
    assert!(texts(&view).contains(&"1 de 3".to_owned()));

    // The next hit on another page comes into view.
    canvas::shortcut(&mut doc, canvas::SHORTCUT_NEXT, None);
    canvas::shortcut(&mut doc, canvas::SHORTCUT_NEXT, None);
    assert_eq!(doc.search.current, Some(2));
    assert!(in_view(&doc, 2));
}

#[test]
fn hits_stream_from_the_worker_in_page_order() {
    let (mut doc, rx) = on_worker("rotated.pdf");
    search::search_for(&mut doc, "rotate 90");
    pump(&mut doc, &rx, |doc| doc.search.done);
    let pages: Vec<usize> = doc.search.hits.iter().map(|h| h.page).collect();
    assert_eq!(pages, [1]);
    assert_eq!(doc.search.current, Some(0));

    search::search_for(&mut doc, "rotate");
    pump(&mut doc, &rx, |doc| doc.search.done);
    let pages: Vec<usize> = doc.search.hits.iter().map(|h| h.page).collect();
    assert_eq!(pages, [0, 1, 2, 3]);
    assert!(doc.search.hits.iter().all(|h| !h.rects.is_empty()));
}

#[test]
fn enter_walks_round_the_ends() {
    let mut doc = bench(4);
    search::open(&mut doc);
    found(
        &mut doc,
        "x",
        vec![hit(0, 100.0), hit(1, 100.0), hit(2, 100.0)],
    );
    let enter = UiEvent::Activate(search::field_key());
    let mut seen = vec![doc.search.current];
    for _ in 0..3 {
        canvas::react(&mut doc, &enter);
        seen.push(doc.search.current);
    }
    assert_eq!(seen, [Some(0), Some(1), Some(2), Some(0)]);

    // Shift+Enter in the field, F3 and Shift+F3, and the chevrons.
    let field = Some(search::field_key());
    canvas::shortcut(&mut doc, canvas::SHORTCUT_PREVIOUS_ENTER, field);
    assert_eq!(doc.search.current, Some(2));
    canvas::shortcut(&mut doc, canvas::SHORTCUT_NEXT, None);
    assert_eq!(doc.search.current, Some(0));
    canvas::shortcut(&mut doc, canvas::SHORTCUT_PREVIOUS, None);
    assert_eq!(doc.search.current, Some(2));
    canvas::react(&mut doc, &UiEvent::Click(search::next_key()));
    assert_eq!(doc.search.current, Some(0));
    canvas::react(&mut doc, &UiEvent::Click(search::previous_key()));
    assert_eq!(doc.search.current, Some(2));
    // Shift+Enter elsewhere is not the search's.
    assert!(!canvas::shortcut(
        &mut doc,
        canvas::SHORTCUT_PREVIOUS_ENTER,
        None
    ));
    assert_eq!(doc.search.current, Some(2));
}

#[test]
fn no_hit_marks_the_field() {
    let mut doc = bench(2);
    search::open(&mut doc);
    search::search_for(&mut doc, "zzz");
    assert!(!doc.search.missed(), "not before every page is searched");
    assert!(!texts(&document_view(&doc)).contains(&copy::NO_RESULTS.to_owned()));

    let id = doc.search.run_id();
    reply(
        &mut doc,
        Answer::Hits {
            id,
            hits: Vec::new(),
            done: true,
        },
    );
    assert!(doc.search.missed());
    let view = document_view(&doc);
    let words = texts(&view);
    assert_eq!(
        words.iter().filter(|w| *w == copy::NO_RESULTS).count(),
        1,
        "{words:?}"
    );

    // An old run's late hits are not taken.
    search::search_for(&mut doc, "other");
    assert!(!reply(
        &mut doc,
        Answer::Hits {
            id,
            hits: vec![hit(0, 10.0)],
            done: true,
        },
    ));
    assert!(doc.search.hits.is_empty());
}

#[test]
fn escape_closes_the_card() {
    let mut doc = bench(4);
    search::open(&mut doc);
    found(&mut doc, "x", vec![hit(0, 100.0)]);
    doc.take_effects();

    assert!(canvas::react(&mut doc, &UiEvent::Escape));
    assert!(!doc.search.open);
    assert!(doc.search.hits.is_empty() && doc.search.query.is_empty());
    assert_eq!(
        doc.take_effects(),
        [
            DocEffect::SetField(SEARCH_FIELD, String::new()),
            DocEffect::Focus(canvas_key()),
        ]
    );
    let view = document_view(&doc);
    assert!(find(&view, search::card_key()).is_none());
    assert!(find(&view, Key::indexed("calcita-hit", 0)).is_none());

    // The close button does the same.
    search::open(&mut doc);
    assert!(canvas::react(
        &mut doc,
        &UiEvent::Click(search::close_key())
    ));
    assert!(!doc.search.open);
}

#[test]
fn drag_selects_and_ctrl_c_copies() {
    let Some((mut doc, document)) = fixture_bench("outline.pdf") else {
        return;
    };
    feed_text(&mut doc, &document, 0);
    let before = doc.offset();
    // From inside the P of "Page one" to the end of "Visit" (see the render
    // crate's `select_between_two_points_covers_the_lines`).
    let from = at(&doc, 0, 73.0, 75.0);
    let to = at(&doc, 0, 99.0, 178.0);
    let left = Some(PointerButton::Left);
    canvas::react(&mut doc, &pointer(PointerPhase::Press, from, left, 1));
    canvas::react(&mut doc, &pointer(PointerPhase::Drag, to, left, 1));
    canvas::react(&mut doc, &pointer(PointerPhase::Release, to, left, 1));
    assert_eq!(doc.offset(), before, "a left drag does not pan");
    assert_eq!(copied(&mut doc), ["Page one\nGo to the end\nVisit"]);

    // One wash per line, above the images.
    let view = document_view(&doc);
    for part in 0..3 {
        let wash = find(&view, Key::indexed("calcita-selection", part));
        assert!(
            wash.is_some_and(|w| w.opacity == 0.35
                && matches!(
                    w.kind,
                    ViewKind::Box {
                        fill: Some(Role::Accent),
                        ..
                    }
                )),
            "line {part}"
        );
    }

    // The text lines give the text cursor.
    let regions = canvas::cursor_regions(&doc);
    let over = regions.iter().find(|(r, _)| r.contains(from.0, from.1));
    assert_eq!(over.map(|(_, shape)| *shape), Some(CursorShape::Text));

    // A plain click clears it; nothing is copied then.
    let margin = at(&doc, 0, 500.0, 500.0);
    click_at(&mut doc, margin, 1);
    assert!(copied(&mut doc).is_empty());

    // The middle button still pans.
    let middle = Some(PointerButton::Middle);
    canvas::react(
        &mut doc,
        &pointer(PointerPhase::Press, (400.0, 300.0), middle, 1),
    );
    canvas::react(
        &mut doc,
        &pointer(PointerPhase::Drag, (400.0, 200.0), middle, 1),
    );
    canvas::react(
        &mut doc,
        &pointer(PointerPhase::Release, (400.0, 200.0), middle, 1),
    );
    assert_ne!(doc.offset(), before);
}

#[test]
fn double_and_triple_click_pick_word_and_line() {
    let Some((mut doc, document)) = fixture_bench("outline.pdf") else {
        return;
    };
    feed_text(&mut doc, &document, 0);
    // Inside "the" of "Go to the end".
    let pos = at(&doc, 0, 118.0, 138.0);
    click_at(&mut doc, pos, 2);
    assert_eq!(copied(&mut doc), ["the"]);
    click_at(&mut doc, pos, 3);
    assert_eq!(copied(&mut doc), ["Go to the end"]);
    // Escape drops it.
    assert!(canvas::react(&mut doc, &UiEvent::Escape));
    assert!(copied(&mut doc).is_empty());
}

fn item(title: &str, depth: u8, page: Option<usize>) -> OutlineItem {
    OutlineItem {
        title: title.to_owned(),
        depth,
        page,
    }
}

fn outline_bench() -> DocState {
    let mut doc = bench(8);
    assert!(outline::toggle(&mut doc));
    assert!(
        doc.asking(Job::Outline),
        "the items are asked of the worker"
    );
    reply(
        &mut doc,
        Answer::Outline(vec![
            item("Introduction", 0, Some(0)),
            item("Chapter two", 1, Some(1)),
            item("No target", 1, None),
            item("Chapter three", 0, Some(5)),
        ]),
    );
    doc
}

#[test]
fn the_outline_row_follows_the_page() {
    let mut doc = outline_bench();
    let mut rows = Vec::new();
    for page in [0, 3, 5, 7] {
        doc.go_to(page);
        rows.push(outline::current_row(&doc));
    }
    assert_eq!(rows, [Some(0), Some(1), Some(3), Some(3)]);

    doc.go_to(3);
    let view = document_view(&doc);
    let fill = |index: usize| match find(&view, outline::row_key(index)).map(|v| &v.kind) {
        Some(ViewKind::Box { fill, .. }) => *fill,
        _ => None,
    };
    assert_eq!(fill(1), Some(Role::SurfaceSelected));
    assert_ne!(fill(0), Some(Role::SurfaceSelected));
    // The card is 260 wide on the left; a level indents 16 px.
    let tree = testing::laid_out(view, WINDOW);
    let indent = testing::rect_of(&tree, Key::indexed("calcita-outline-indent", 1));
    assert_eq!(indent.w, outline::INDENT);
    let rect = testing::rect_of(&tree, outline::card_key());
    assert_eq!(rect.w, outline::OUTLINE_CARD);
    assert!(rect.x < WINDOW.0 / 2.0);
}

#[test]
fn an_outline_click_goes_to_its_page() {
    let mut doc = outline_bench();
    assert!(canvas::react(
        &mut doc,
        &UiEvent::Click(outline::row_key(3))
    ));
    assert_eq!(doc.page, 5);
    // A row without a destination does nothing.
    assert!(!canvas::react(
        &mut doc,
        &UiEvent::Click(outline::row_key(2))
    ));
    assert_eq!(doc.page, 5);
    // Up, then Enter on the list.
    let up = UiEvent::Key(
        outline::list_key(),
        celestina_ui::ListKey::Up,
        KeyMods::default(),
    );
    canvas::react(&mut doc, &up);
    canvas::react(&mut doc, &up);
    canvas::react(&mut doc, &UiEvent::Activate(outline::list_key()));
    assert_eq!(doc.page, 1);
    // F9 closes it and gives the pages the focus.
    doc.take_effects();
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_OUTLINE, None));
    assert!(!doc.outline.open);
    assert_eq!(doc.take_effects(), [DocEffect::Focus(canvas_key())]);

    // No bookmarks: the empty text.
    let mut empty = bench(2);
    outline::toggle(&mut empty);
    reply(&mut empty, Answer::Outline(Vec::new()));
    assert!(texts(&document_view(&empty)).contains(&copy::OUTLINE_EMPTY.to_owned()));
}

#[test]
fn the_outline_comes_from_the_worker() {
    let (mut doc, rx) = on_worker("outline.pdf");
    canvas::react(
        &mut doc,
        &UiEvent::Click(crate::bar::key(crate::bar::Control::Outline)),
    );
    pump(&mut doc, &rx, |doc| doc.outline.items.is_some());
    let titles: Vec<_> = doc
        .outline
        .items
        .iter()
        .flatten()
        .map(|i| i.title.clone())
        .collect();
    assert_eq!(titles, ["Introduction", "Chapter two"]);
    canvas::react(&mut doc, &UiEvent::Click(outline::row_key(1)));
    assert_eq!(doc.page, 1);
}

#[test]
fn an_internal_link_scrolls() {
    let Some((mut doc, document)) = fixture_bench("outline.pdf") else {
        return;
    };
    feed_links(&mut doc, &document, 0);
    let link = doc.links.of(0)[0].clone();
    assert!(matches!(link.target, LinkTarget::Page { page: 2, .. }));
    let pos = centre(&doc, 0, &link.rect);

    // Hover: the pointer cursor, the wash and the tip.
    let regions = canvas::cursor_regions(&doc);
    let over = regions.iter().find(|(r, _)| r.contains(pos.0, pos.1));
    assert_eq!(over.map(|(_, shape)| *shape), Some(CursorShape::Pointer));
    assert!(canvas::react(
        &mut doc,
        &pointer(PointerPhase::Move, pos, None, 0)
    ));
    let view = document_view(&doc);
    assert!(find(&view, links::hover_key()).is_some());
    assert!(
        texts(&view).contains(&copy::link_tip(3)),
        "{:?}",
        texts(&view)
    );

    click_at(&mut doc, pos, 1);
    assert_eq!(doc.page, 2);
    assert!(doc.links.asking.is_none());
}

#[test]
fn an_external_link_asks_first() {
    let Some((mut doc, document)) = fixture_bench("outline.pdf") else {
        return;
    };
    feed_links(&mut doc, &document, 0);
    let link = doc.links.of(0)[1].clone();
    let url = "https://example.org/guide";
    assert_eq!(link.target, LinkTarget::External(url.into()));
    let before = doc.offset();

    let pos = centre(&doc, 0, &link.rect);
    click_at(&mut doc, pos, 1);
    assert_eq!(doc.links.asking.as_deref(), Some(url));
    assert_eq!(doc.offset(), before);
    let effects = doc.take_effects();
    assert!(!effects
        .iter()
        .any(|e| matches!(e, DocEffect::OpenExternal(_))));
    let view = document_view(&doc);
    let words = texts(&view);
    for word in [
        copy::OPEN_LINK_TITLE,
        "example.org",
        copy::CANCEL,
        copy::OPEN_LINK,
    ] {
        assert!(words.contains(&word.to_owned()), "{word}: {words:?}");
    }
    // At the bottom centre of the area under the bar.
    let tree = testing::laid_out(view, WINDOW);
    let rect = testing::rect_of(&tree, links::capsule_key());
    assert!(
        (rect.x + rect.w / 2.0 - WINDOW.0 / 2.0).abs() < 1.0,
        "{rect:?}"
    );
    assert!(rect.y > WINDOW.1 / 2.0, "{rect:?}");

    // Cancel and Escape leave it closed; Abrir hands the URL over.
    canvas::react(&mut doc, &UiEvent::Click(links::cancel_key()));
    assert!(doc.links.asking.is_none());
    click_at(&mut doc, pos, 1);
    canvas::react(&mut doc, &UiEvent::Escape);
    assert!(doc.links.asking.is_none());
    click_at(&mut doc, pos, 1);
    doc.take_effects();
    canvas::react(&mut doc, &UiEvent::Click(links::open_key()));
    assert_eq!(
        doc.take_effects(),
        [
            DocEffect::OpenExternal(url.into()),
            DocEffect::Focus(canvas_key()),
        ]
    );
    assert_eq!(
        links::host("mailto:ana@example.org?subject=x"),
        "ana@example.org"
    );
    assert_eq!(
        links::host("https://user@example.org:8080/a"),
        "example.org:8080"
    );
    // The browser reads a backslash as a slash: the userinfo ends there.
    assert_eq!(
        links::host("https://evil.example\\@bank.example/"),
        "evil.example"
    );
}

#[test]
fn a_non_web_scheme_is_never_offered() {
    let mut doc = bench(2);
    let rect = Rect::new(100.0, 100.0, 300.0, 130.0);
    let schemes = [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "ftp://example.org",
    ];
    let links: Vec<Link> = schemes
        .iter()
        .enumerate()
        .map(|(i, url)| Link {
            rect: Rect::new(
                rect.x0,
                rect.y0 + 40.0 * i as f64,
                rect.x1,
                rect.y1 + 40.0 * i as f64,
            ),
            target: LinkTarget::External((*url).into()),
        })
        .collect();
    reply(
        &mut doc,
        Answer::Links {
            page: 0,
            links: links.clone(),
        },
    );
    for link in &links {
        let pos = centre(&doc, 0, &link.rect);
        assert_eq!(links::link_at(&doc, pos), None);
        click_at(&mut doc, pos, 1);
        assert!(doc.links.asking.is_none());
        assert!(!canvas::react(
            &mut doc,
            &pointer(PointerPhase::Move, pos, None, 0)
        ));
    }
    assert!(doc
        .take_effects()
        .iter()
        .all(|e| !matches!(e, DocEffect::OpenExternal(_))));
    assert!(!canvas::cursor_regions(&doc)
        .iter()
        .any(|(_, shape)| *shape == CursorShape::Pointer));
    // Neither does the capsule's Abrir, nor the opener itself.
    doc.links.asking = Some(schemes[0].into());
    canvas::react(&mut doc, &UiEvent::Click(links::open_key()));
    assert!(doc
        .take_effects()
        .iter()
        .all(|e| !matches!(e, DocEffect::OpenExternal(_))));
    for url in schemes {
        assert!(!links::is_web(url));
        assert!(
            XdgOpen.open(url).is_err(),
            "refused before any process starts"
        );
    }
    assert!(links::is_web("HTTPS://example.org") && links::is_web("mailto:a@b.c"));
}
