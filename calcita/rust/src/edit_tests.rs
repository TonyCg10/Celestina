//! Edit mode and saving on the bench (tools, undo, edit row, question) and on
//! the real worker (redraw, saves), always on fixture copies in scratch dirs.

use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

use calcita_core::annot::{edit::Edit, read_annotations, AnnotError, Kind};
use calcita_render::Document;
use celestina_app::controls::{segment_key, testing};
use celestina_ui::{Key, KeyMods, PointerButton, PointerEvent, PointerPhase, UiEvent, View};
use taffy::LengthPercentageAuto;

use crate::{
    canvas::{self, canvas_key},
    copy,
    doc::{DocEffect, DocState, Status},
    edit,
    save::Bin,
    tiles::TileKey,
    tools::{self, Tool},
    worker::{Answer, Post, Reply},
};

const VIEW: (f32, f32) = (1400.0, 700.0);

pub(crate) fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures")
        .join(name)
}

/// A scratch directory of this test, removed when dropped.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new(label: &str) -> Scratch {
        let dir =
            std::env::temp_dir().join(format!("calcita-rust-edit-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok(), "scratch");
        Scratch(dir)
    }

    /// A copy of fixture `from` named `name`.
    pub(crate) fn copy(&self, from: &str, name: &str) -> PathBuf {
        let path = self.0.join(name);
        assert!(std::fs::copy(fixture(from), &path).is_ok(), "copied");
        path
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .map(|dir| {
                dir.filter_map(Result::ok)
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A bin that moves the file aside as `trashed.bin`, never the real Trash.
struct AsideBin;

impl Bin for AsideBin {
    fn send(&self, path: &Path) -> Result<(), String> {
        std::fs::rename(path, path.with_file_name("trashed.bin")).map_err(|e| e.to_string())
    }
}

fn sizes_of(path: &Path) -> (Vec<(f32, f32)>, Option<Document>) {
    let bytes: Arc<[u8]> = std::fs::read(path).unwrap_or_default().into();
    match Document::open(bytes, "") {
        Ok(document) => (
            (0..document.page_count())
                .map(|p| document.page_size(p))
                .collect(),
            Some(document),
        ),
        Err(_) => (vec![(612.0, 792.0)], None),
    }
}

/// A bench (no worker: edit work runs in place) over `path`.
pub(crate) fn bench(path: &Path) -> DocState {
    let (sizes, _) = sizes_of(path);
    let mut doc = DocState::with_pages(path.to_path_buf(), &sizes);
    doc.set_viewport(VIEW);
    doc
}

/// A bench over `path` in edit mode.
pub(crate) fn editing(path: &Path) -> DocState {
    let mut doc = bench(path);
    assert!(edit::toggle(&mut doc));
    assert!(edit::editing(&doc), "{:?}", doc.take_effects());
    doc.take_effects();
    doc
}

fn pointer(phase: PointerPhase, pos: (f32, f32), clicks: u8) -> UiEvent {
    UiEvent::Pointer(
        canvas_key(),
        PointerEvent {
            phase,
            pos,
            button: Some(PointerButton::Left),
            mods: KeyMods::default(),
            clicks,
        },
    )
}

pub(crate) fn press(doc: &mut DocState, pos: (f32, f32)) {
    canvas::react(doc, &pointer(PointerPhase::Press, pos, 1));
}

fn drag(doc: &mut DocState, pos: (f32, f32)) {
    canvas::react(doc, &pointer(PointerPhase::Drag, pos, 1));
}

pub(crate) fn release(doc: &mut DocState, pos: (f32, f32)) {
    canvas::react(doc, &pointer(PointerPhase::Release, pos, 1));
}

pub(crate) fn click(doc: &mut DocState, key: Key) -> bool {
    canvas::react(doc, &UiEvent::Click(key))
}

pub(crate) fn arm(doc: &mut DocState, tool: Tool) {
    let index = tools::TOOLS.iter().position(|t| *t == tool).unwrap_or(0);
    assert!(click(doc, segment_key(&tools::tools_key(), index)));
    assert_eq!(doc.edit.tool, tool);
}

/// View px of point (`x`, `y`) of `page`.
pub(crate) fn at(doc: &DocState, page: usize, x: f32, y: f32) -> (f32, f32) {
    doc.to_view(page, (x, y)).unwrap_or_default()
}

pub(crate) fn edits(doc: &DocState) -> Vec<Edit> {
    edit::session(doc).map_or_else(Vec::new, |s| s.edits.edits().to_vec())
}

pub(crate) fn notices(doc: &mut DocState) -> Vec<String> {
    doc.take_effects()
        .into_iter()
        .filter_map(|e| match e {
            DocEffect::Notice { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

/// Draws one stroke on page 0 from (100, 100) to (200, 150) pt.
pub(crate) fn stroke(doc: &mut DocState) {
    arm(doc, Tool::Ink);
    press(doc, at(doc, 0, 100.0, 100.0));
    drag(doc, at(doc, 0, 150.0, 120.0));
    drag(doc, at(doc, 0, 200.0, 150.0));
    release(doc, at(doc, 0, 200.0, 150.0));
}

pub(crate) fn document_view(doc: &DocState, size: (f32, f32)) -> View {
    crate::tests::surface_view(size, |cx| canvas::document_view(doc, cx))
}

pub(crate) fn find(view: &View, key: Key) -> Option<&View> {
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

fn channel() -> (Post, mpsc::Receiver<Reply>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let post: Post = Arc::new(move |reply| {
        let _ = tx.lock().map(|tx| tx.send(reply));
    });
    (post, rx)
}

/// `path` on its real worker, opened and laid out.
fn on_worker(path: &Path) -> (DocState, mpsc::Receiver<Reply>) {
    let bytes: Arc<[u8]> = std::fs::read(path).unwrap_or_default().into();
    let (post, rx) = channel();
    let mut doc = DocState::open(path.to_path_buf(), bytes, String::new(), post);
    pump(&mut doc, &rx, |doc| doc.status == Status::Ready);
    doc.set_viewport(VIEW);
    (doc, rx)
}

fn pump(doc: &mut DocState, rx: &mpsc::Receiver<Reply>, done: impl Fn(&DocState) -> bool) {
    let until = Instant::now() + Duration::from_secs(60);
    while !done(doc) {
        assert!(Instant::now() < until, "no reply in time: {doc:?}");
        if let Ok(reply) = rx.recv_timeout(Duration::from_millis(50)) {
            doc.take(reply);
        }
    }
}

/// Edit mode on the worker, with one stroke drawn and redrawn.
fn edited_on_worker(path: &Path) -> (DocState, mpsc::Receiver<Reply>) {
    let (mut doc, rx) = on_worker(path);
    assert!(edit::toggle(&mut doc));
    pump(&mut doc, &rx, edit::editing);
    stroke(&mut doc);
    assert_eq!(edits(&doc).len(), 1);
    pump(&mut doc, &rx, |d| d.edit.drawn() == d.edit.revision());
    (doc, rx)
}

fn ink_count(path: &Path) -> usize {
    read_annotations(path)
        .map(|all| {
            all.iter()
                .filter(|a| matches!(a.kind, Kind::Ink { .. }))
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn edit_mode_refuses_encrypted_and_unparseable() {
    let mut doc = bench(&fixture("encrypted-rc4.pdf"));
    assert!(edit::toggle(&mut doc));
    assert!(!edit::editing(&doc));
    assert_eq!(notices(&mut doc), vec![AnnotError::Encrypted.message_es()]);

    let scratch = Scratch::new("unparseable");
    let path = scratch.0.join("roto.pdf");
    assert!(std::fs::write(&path, b"%PDF-1.4\nnot a document at all\n").is_ok());
    let mut doc = DocState::with_pages(path, &[(612.0, 792.0)]);
    doc.set_viewport(VIEW);
    canvas::shortcut(&mut doc, canvas::SHORTCUT_EDIT, None);
    assert!(!edit::editing(&doc));
    assert_eq!(
        notices(&mut doc),
        vec!["Calcita no puede editar este documento.".to_owned()]
    );
    assert!(!doc.bar_state().editing);
}

#[test]
fn a_click_with_texto_adds_a_box_and_opens_the_card() {
    let scratch = Scratch::new("texto");
    let mut doc = editing(&scratch.copy("three-pages.pdf", "carta.pdf"));
    arm(&mut doc, Tool::Text);
    let pos = at(&doc, 0, 100.0, 100.0);
    press(&mut doc, pos);
    release(&mut doc, pos);
    let added = edits(&doc);
    assert!(
        matches!(added.as_slice(), [Edit::Add(a)] if matches!(a.kind, Kind::Text { .. })),
        "{added:?}"
    );
    let card = doc.edit.card.clone();
    assert!(card.is_some(), "the card opens");
    let effects = doc.take_effects();
    assert!(effects.contains(&DocEffect::SetEditor(edit::CARD_EDITOR, String::new())));
    assert!(effects.contains(&DocEffect::Focus(edit::card_editor_key())));
    let view = document_view(&doc, VIEW);
    assert!(find(&view, edit::card_key()).is_some());
    assert!(find(&view, edit::card_editor_key()).is_some());

    edit::card_typed(&mut doc, "hola");
    assert!(canvas::react(&mut doc, &UiEvent::Escape));
    assert!(doc.edit.card.is_none());
    assert!(
        matches!(edits(&doc).as_slice(), [_, Edit::SetText(_, text)] if text == "hola"),
        "{:?}",
        edits(&doc)
    );

    // A character Helvetica cannot write keeps the card with the core's words.
    let id = doc.edit.selected.clone();
    assert!(id.is_some());
    if let Some(id) = id {
        assert!(edit::open_card(&mut doc, &id, false));
    }
    doc.take_effects();
    edit::card_typed(&mut doc, "hola ☃");
    canvas::react(&mut doc, &UiEvent::Escape);
    assert!(doc.edit.card.is_some());
    assert_eq!(
        notices(&mut doc),
        vec![AnnotError::Unencodable('☃').message_es()]
    );
}

#[test]
fn highlight_takes_the_selection_boxes() {
    let scratch = Scratch::new("highlight");
    let path = scratch.copy("groff-ms-long.pdf", "carta.pdf");
    let (_, document) = sizes_of(&path);
    let mut doc = editing(&path);
    if let Some(document) = &document {
        doc.take(Reply {
            epoch: 0,
            answer: Answer::Text {
                page: 0,
                text: document.page_text(0),
            },
        });
    }
    let line = doc
        .text_of(0)
        .and_then(|text| text.lines.first().cloned().map(|l| text.rects(l)))
        .unwrap_or_default();
    assert!(!line.is_empty(), "the first page has a line");
    let first = line[0];
    arm(&mut doc, Tool::Highlight);
    let y = ((first.y0 + first.y1) / 2.0) as f32;
    let pos = at(&doc, 0, first.x0 as f32 + 0.5, y);
    press(&mut doc, pos);
    let pos = at(&doc, 0, first.x1 as f32 - 0.5, y);
    drag(&mut doc, pos);
    let boxes = crate::selection::rects(&doc);
    assert!(!boxes.is_empty());
    let pos = at(&doc, 0, first.x1 as f32 - 0.5, y);
    release(&mut doc, pos);
    let added = edits(&doc);
    match added.as_slice() {
        [Edit::Add(mark)] => match &mark.kind {
            Kind::Highlight { quads } => assert_eq!(quads.len(), boxes.len()),
            other => unreachable!("not a highlight: {other:?}"),
        },
        other => unreachable!("one highlight expected: {other:?}"),
    }
    assert!(
        crate::selection::rects(&doc).is_empty(),
        "the selection goes"
    );
}

#[test]
fn ink_commits_one_edit_on_release() {
    let scratch = Scratch::new("ink");
    let mut doc = editing(&scratch.copy("three-pages.pdf", "carta.pdf"));
    arm(&mut doc, Tool::Ink);
    let pos = at(&doc, 0, 100.0, 100.0);
    press(&mut doc, pos);
    for i in 1..10 {
        let pos = at(&doc, 0, 100.0 + i as f32 * 10.0, 100.0 + i as f32 * 5.0);
        drag(&mut doc, pos);
    }
    assert!(edits(&doc).is_empty(), "nothing is committed while drawing");
    let view = document_view(&doc, VIEW);
    assert!(
        find(&view, tools::stroke_key()).is_some(),
        "the live stroke shows"
    );
    let pos = at(&doc, 0, 190.0, 145.0);
    release(&mut doc, pos);
    match edits(&doc).as_slice() {
        [Edit::Add(ink)] => match &ink.kind {
            Kind::Ink { strokes, width } => {
                assert_eq!(strokes.len(), 1);
                assert_eq!(strokes[0].len(), 10);
                assert_eq!(*width, tools::STROKE_WIDTHS_PT[1]);
            }
            other => unreachable!("not ink: {other:?}"),
        },
        other => unreachable!("one stroke expected: {other:?}"),
    }
    let view = document_view(&doc, VIEW);
    assert!(find(&view, tools::stroke_key()).is_none());
}

#[test]
fn drag_moves_with_a_ghost_and_commits_once() {
    let scratch = Scratch::new("move");
    let mut doc = editing(&scratch.copy("three-pages.pdf", "carta.pdf"));
    stroke(&mut doc);
    arm(&mut doc, Tool::Select);
    let inked = edit::shown(&doc).into_iter().last();
    let rect = inked.as_ref().and_then(|a| edit::view_rect(&doc, a));
    assert!(rect.is_some());
    let Some(rect) = rect else { return };
    let centre = (
        ((rect.x0 + rect.x1) / 2.0) as f32,
        ((rect.y0 + rect.y1) / 2.0) as f32,
    );
    let from = at(&doc, 0, centre.0, centre.1);
    press(&mut doc, from);
    assert_eq!(doc.edit.selected, inked.map(|a| a.id));
    for step in 1..=4 {
        drag(
            &mut doc,
            (from.0 + step as f32 * 10.0, from.1 + step as f32 * 5.0),
        );
    }
    let view = document_view(&doc, VIEW);
    assert!(
        find(&view, tools::ghost_key()).is_some(),
        "the ghost frame shows"
    );
    assert_eq!(edits(&doc).len(), 1, "nothing moves before the release");
    release(&mut doc, (from.0 + 40.0, from.1 + 20.0));
    let all = edits(&doc);
    assert_eq!(all.len(), 2);
    assert!(matches!(all[1], Edit::Move(..)), "{all:?}");
    let moved = edit::shown(&doc)
        .into_iter()
        .last()
        .and_then(|a| edit::view_rect(&doc, &a));
    let scale = f64::from(doc.scale());
    assert!(moved.is_some_and(|m| (m.x0 - (rect.x0 + 40.0 / scale)).abs() < 0.5));
    let view = document_view(&doc, VIEW);
    assert!(find(&view, tools::ghost_key()).is_none());
    assert!(find(&view, tools::handle_key(3)).is_some(), "four handles");
}

#[test]
fn undo_redo_delete_follow_the_edit_set() {
    let scratch = Scratch::new("undo");
    let mut doc = editing(&scratch.copy("three-pages.pdf", "carta.pdf"));
    let base = edit::shown(&doc).len();
    stroke(&mut doc);
    assert_eq!(edit::shown(&doc).len(), base + 1);
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_UNDO, None));
    assert_eq!(edit::shown(&doc).len(), base);
    assert!(click(&mut doc, tools::redo_key()));
    assert_eq!(edit::shown(&doc).len(), base + 1);
    assert!(!canvas::shortcut(&mut doc, canvas::SHORTCUT_REDO, None));

    doc.edit.selected = edit::shown(&doc).last().map(|a| a.id.clone());
    assert!(canvas::shortcut(&mut doc, canvas::SHORTCUT_DELETE, None));
    assert_eq!(edit::shown(&doc).len(), base);
    assert!(doc.edit.selected.is_none());
    assert!(matches!(edits(&doc).last(), Some(Edit::Delete(_))));
    assert!(click(&mut doc, tools::undo_key()));
    assert_eq!(edit::shown(&doc).len(), base + 1);
    // The card's editor keeps Ctrl+Z.
    assert!(!canvas::shortcut(
        &mut doc,
        canvas::SHORTCUT_UNDO,
        Some(edit::card_editor_key())
    ));
    // A swatch recolours the selected mark.
    arm(&mut doc, Tool::Select);
    doc.edit.selected = edit::shown(&doc).last().map(|a| a.id.clone());
    assert!(click(&mut doc, tools::swatch_key(4)));
    assert!(matches!(edits(&doc).last(), Some(Edit::Recolor(_, c)) if *c == tools::swatch_rgb(4)));
}

#[test]
fn the_page_is_rerendered_after_an_edit() {
    let scratch = Scratch::new("redraw");
    let (mut doc, rx) = on_worker(&scratch.copy("three-pages.pdf", "carta.pdf"));
    let key = TileKey::new(0, doc.scale(), 0, 0);
    pump(&mut doc, &rx, |d| d.has_raster(&key));
    let before = doc.raster(&key).map(|r| r.rgba.clone());
    assert!(edit::toggle(&mut doc));
    pump(&mut doc, &rx, edit::editing);
    stroke(&mut doc);
    pump(&mut doc, &rx, |d| d.edit.drawn() == d.edit.revision());
    assert!(!doc.has_raster(&key), "the edited page's tiles are dropped");
    pump(&mut doc, &rx, |d| d.has_raster(&key));
    let after = doc.raster(&key).map(|r| r.rgba.clone());
    assert!(
        before.is_some() && after.is_some() && before != after,
        "the stroke is drawn"
    );
}

#[test]
fn save_both_lands_beside_and_moves_the_window() {
    let scratch = Scratch::new("both");
    let source = scratch.copy("three-pages.pdf", "informe.pdf");
    let original = std::fs::read(&source).unwrap_or_default();
    let (mut doc, rx) = edited_on_worker(&source);
    doc.take_effects();
    assert!(click(&mut doc, tools::save_key()));
    assert_eq!(
        doc.take_effects(),
        vec![DocEffect::SaveMenu(tools::save_key())]
    );
    let menu = edit::save_menu();
    assert_eq!(menu[0].label, copy::SAVE_BOTH);
    assert!(edit::menu_picked(&mut doc, 0));
    pump(&mut doc, &rx, |d| !d.edit.saving);
    let beside = scratch.0.join("informe (editado).pdf");
    assert_eq!(doc.path, beside);
    assert!(!edit::editing(&doc));
    let effects = doc.take_effects();
    assert!(
        effects.contains(&DocEffect::Moved(beside.clone())),
        "{effects:?}"
    );
    assert!(effects.contains(&DocEffect::Notice {
        text: "Guardado como «informe (editado).pdf».".to_owned(),
        error: false,
    }));
    assert_eq!(std::fs::read(&source).unwrap_or_default(), original);
    assert_eq!(ink_count(&beside), ink_count(&source) + 1);
    assert_eq!(
        scratch.names(),
        vec!["informe (editado).pdf", "informe.pdf"]
    );
}

#[test]
fn save_only_edited_trashes_the_original() {
    let scratch = Scratch::new("only");
    let source = scratch.copy("three-pages.pdf", "carta.pdf");
    let original = std::fs::read(&source).unwrap_or_default();
    let inks = ink_count(&source);
    let (mut doc, rx) = edited_on_worker(&source);
    doc.edit.set_bin(Arc::new(AsideBin));
    assert!(click(&mut doc, tools::done_key()));
    assert!(click(&mut doc, edit::save_only_key()));
    pump(&mut doc, &rx, |d| !d.edit.saving);
    assert_eq!(doc.path, source);
    assert!(!edit::editing(&doc));
    assert!(!doc.take_effects().contains(&DocEffect::Close));
    assert_eq!(scratch.names(), vec!["carta.pdf", "trashed.bin"]);
    assert_eq!(
        std::fs::read(scratch.0.join("trashed.bin")).unwrap_or_default(),
        original
    );
    assert_eq!(ink_count(&source), inks + 1);
}

#[test]
fn a_changed_file_refuses_the_save() {
    let scratch = Scratch::new("changed");
    let source = scratch.copy("three-pages.pdf", "carta.pdf");
    let mut doc = editing(&source);
    stroke(&mut doc);
    doc.take_effects();
    let mut bytes = std::fs::read(&source).unwrap_or_default();
    bytes.extend_from_slice(b"\n% changed elsewhere\n");
    assert!(std::fs::write(&source, &bytes).is_ok());
    assert!(edit::check_disk(&mut doc));
    assert!(edit::check_disk(&mut doc));
    assert_eq!(
        notices(&mut doc),
        vec![copy::CHANGED_ON_DISK.to_owned()],
        "told once"
    );
    for index in 0..2 {
        assert!(!edit::menu_picked(&mut doc, index));
        assert_eq!(notices(&mut doc), vec![copy::CHANGED_ON_DISK.to_owned()]);
    }
    assert!(edit::editing(&doc), "the edits stay");
    assert_eq!(scratch.names(), vec!["carta.pdf"]);
    assert_eq!(std::fs::read(&source).unwrap_or_default(), bytes);
}

#[test]
fn leaving_with_changes_asks() {
    let scratch = Scratch::new("leave");
    let source = scratch.copy("three-pages.pdf", "carta.pdf");
    let mut doc = editing(&source);
    // Without changes "Listo" leaves at once.
    assert!(click(&mut doc, tools::done_key()));
    assert!(!edit::editing(&doc));
    assert!(edit::toggle(&mut doc));
    stroke(&mut doc);
    assert!(click(&mut doc, tools::done_key()));
    assert!(edit::editing(&doc));
    assert_eq!(doc.edit.asking, Some(edit::Leave::Done));
    let view = document_view(&doc, VIEW);
    let words = texts(&view);
    for word in [
        "Cambios sin guardar",
        "Descartar",
        "Guardar solo la editada",
        "Guardar ambas",
    ] {
        assert!(words.iter().any(|w| w == word), "{word} in {words:?}");
    }
    assert!(click(&mut doc, edit::discard_key()));
    assert!(!edit::editing(&doc));
    assert!(!doc.take_effects().contains(&DocEffect::Close));

    // The window's close asks too, and the answer closes it.
    assert!(edit::toggle(&mut doc));
    stroke(&mut doc);
    assert!(!edit::close_requested(&mut doc));
    assert_eq!(doc.edit.asking, Some(edit::Leave::Close));
    assert!(click(&mut doc, edit::discard_key()));
    assert!(doc.take_effects().contains(&DocEffect::Close));
    assert!(edit::close_requested(&mut doc), "nothing to ask now");
    assert_eq!(
        std::fs::read_dir(&scratch.0).map(|d| d.count()).ok(),
        Some(1)
    );
}

fn inner_left(doc: &DocState, size: (f32, f32)) -> Option<LengthPercentageAuto> {
    let view = document_view(doc, size);
    find(&view, tools::row_inner_key()).map(|inner| inner.style.inset.left)
}

#[test]
fn the_row_scrolls_when_narrow() {
    let scratch = Scratch::new("row");
    let mut doc = editing(&scratch.copy("three-pages.pdf", "carta.pdf"));
    let wide = (tools::row_content_width() + 200.0, 700.0);
    doc.set_viewport(wide);
    assert!(!tools::row_cut(wide.0));
    let scroll = UiEvent::Scroll(tools::row_key(), 0.0, 120.0);
    assert!(!canvas::react(&mut doc, &scroll), "a row that fits stays");
    assert_eq!(
        inner_left(&doc, wide),
        Some(LengthPercentageAuto::length(100.0))
    );

    let narrow = (480.0, 700.0);
    doc.set_viewport(narrow);
    assert!(tools::row_cut(narrow.0));
    assert_eq!(
        inner_left(&doc, narrow),
        Some(LengthPercentageAuto::length(0.0))
    );
    assert!(canvas::react(&mut doc, &scroll));
    assert_eq!(
        inner_left(&doc, narrow),
        Some(LengthPercentageAuto::length(-120.0))
    );
    let over_a_swatch = UiEvent::Scroll(tools::swatch_key(2), 0.0, 1e6);
    assert!(canvas::react(&mut doc, &over_a_swatch));
    let room = tools::row_content_width() - narrow.0;
    assert_eq!(doc.edit.row_offset, room, "it stops at the end");
    let view = document_view(&doc, narrow);
    for word in [
        "Seleccionar",
        "Texto",
        "Resaltar",
        "Dibujar",
        "Guardar",
        "Listo",
    ] {
        assert!(texts(&view).iter().any(|w| w == word), "{word}");
    }
}

#[test]
fn a_restart_drops_a_pending_save_and_close_with_a_notice() {
    let scratch = Scratch::new("restart-close");
    let mut doc = editing(&scratch.copy("three-pages.pdf", "r.pdf"));
    doc.edit.saving = true;
    doc.edit.closing = true;
    edit::resume(&mut doc);
    assert!(!doc.edit.saving && !doc.edit.closing);
    assert_eq!(notices(&mut doc), vec![copy::SAVE_INTERRUPTED.to_owned()]);
    edit::resume(&mut doc);
    assert!(
        notices(&mut doc).is_empty(),
        "nothing pending, nothing told"
    );
}
