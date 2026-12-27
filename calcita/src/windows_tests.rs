//! Document windows on a recorder desk: opening, raising, the password and
//! failure faces, closing with changes, freeing the worker and the recents.

use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

use calcita_core::{recent::RecentStore, zoom::ZoomMode};
use celestina_app::{
    controls::testing::texts, App, MenuItem, SecondWindowSpec, WindowId, WindowInput,
};
use celestina_ui::{EditorId, FieldId, Key, UiEvent, View};

use crate::{
    app::{Calcita, Message},
    bar::{self, Control},
    canvas, copy,
    doc::Status,
    edit,
    edit_tests::{stroke, Scratch},
    errors::{self, Failure},
    password,
    tests::surface_view,
    windows::{Desk, WINDOW_MIN, WINDOW_SIZE},
};

/// What the windows asked of the loop.
#[derive(Default)]
struct Recorder {
    /// The window whose handler runs.
    window: Option<WindowId>,
    opened: Vec<(WindowId, SecondWindowSpec)>,
    raised: Vec<WindowId>,
    closed: Vec<WindowId>,
    titles: Vec<(WindowId, String)>,
    notices: Vec<String>,
    chooser: usize,
    /// What the fields and the editors' selections hold.
    fields: Vec<(FieldId, String)>,
    copied: Vec<String>,
}

impl Desk for Recorder {
    fn window(&self) -> Option<WindowId> {
        self.window
    }
    fn open(&mut self, spec: SecondWindowSpec) -> WindowId {
        let id = WindowId(self.opened.len() as u64 + 1);
        self.opened.push((id, spec));
        id
    }
    fn raise(&mut self, id: WindowId) {
        self.raised.push(id);
    }
    fn close(&mut self, id: WindowId) {
        self.closed.push(id);
    }
    fn title(&mut self, id: WindowId, title: &str) {
        self.titles.push((id, title.to_owned()));
    }
    fn focus(&mut self, _key: Key) {}
    fn notice(&mut self, text: String, _error: bool) {
        self.notices.push(text);
    }
    fn copy(&mut self, text: String) {
        self.copied.push(text);
    }
    fn field_text(&self, id: FieldId) -> Option<String> {
        self.fields
            .iter()
            .find(|(field, _)| *field == id)
            .map(|(_, text)| text.clone())
    }
    fn set_field(&mut self, _id: FieldId, _text: &str) -> bool {
        false
    }
    fn editor_text(&mut self, _id: EditorId) -> Option<String> {
        None
    }
    fn set_editor(&mut self, _id: EditorId, _text: &str) -> bool {
        false
    }
    fn open_menu(&mut self, _anchor: Key, _items: Vec<MenuItem>) {}
    fn choose_open(&mut self) {
        self.chooser += 1;
    }
    fn redraw(&mut self) {}
}

/// An app whose recents live in `dir`, its loop a channel; `token` is held
/// by every way of posting it hands out.
struct Bench {
    app: Calcita,
    rx: mpsc::Receiver<Message>,
    desk: Recorder,
    token: Arc<()>,
}

impl Bench {
    fn new(dir: &Path) -> Bench {
        let app = Calcita::with_recents(Vec::new(), RecentStore::at(dir.join("recent")));
        let (tx, rx) = mpsc::channel();
        let token = Arc::new(());
        let held = token.clone();
        app.posts().connect_with(move || {
            let (tx, held) = (tx.clone(), held.clone());
            Box::new(move |message| {
                let _ = &held;
                tx.send(message).is_ok()
            })
        });
        Bench {
            app,
            rx,
            desk: Recorder::default(),
            token,
        }
    }

    /// Opens `path` and answers with its window.
    fn open(&mut self, path: &Path) -> WindowId {
        self.app.open(vec![path.to_path_buf()]);
        self.app.open_pending(&mut self.desk);
        self.desk
            .opened
            .last()
            .map(|(id, _)| *id)
            .unwrap_or(WindowId(0))
    }

    /// Delivers the loop's messages until `done` holds.
    fn pump(&mut self, done: impl Fn(&Calcita) -> bool) {
        let until = Instant::now() + Duration::from_secs(60);
        while !done(&self.app) {
            assert!(
                Instant::now() < until,
                "no answer in time: {:?}",
                self.app.windows()
            );
            if let Ok(message) = self.rx.recv_timeout(Duration::from_millis(50)) {
                self.app.react_message(message, &mut self.desk);
            }
        }
    }

    fn ready(&mut self, id: WindowId) {
        self.pump(|app| status(app, id) == Some(Status::Ready));
    }

    /// The event `ev` in window `id`, from its own handler.
    fn event(&mut self, id: WindowId, ev: UiEvent) {
        self.desk.window = Some(id);
        self.app.react_window_event(id, ev, &mut self.desk);
        self.desk.window = None;
    }

    fn view(&self, id: WindowId) -> View {
        surface_view((900.0, 760.0), |cx| {
            self.app
                .window_view(id, cx)
                .unwrap_or_else(|| celestina_ui::view::col(Key::named("none")))
        })
    }

    fn modal(&self, id: WindowId) -> Option<View> {
        let mut shown = None;
        surface_view((900.0, 760.0), |cx| {
            shown = self.app.windows().modal(id, cx);
            celestina_ui::view::col(Key::named("root"))
        });
        shown
    }
}

fn status(app: &Calcita, id: WindowId) -> Option<Status> {
    Some(app.windows().get(id)?.doc()?.status.clone())
}

fn words(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

fn find(view: &View, key: Key) -> bool {
    view.key == key || view.children.iter().any(|child| find(child, key))
}

fn scratch(label: &str) -> Scratch {
    Scratch::new(&format!("windows-{label}"))
}

fn dir(scratch: &Scratch, name: &str) -> PathBuf {
    let path = scratch.copy("three-pages.pdf", name);
    path.parent().map(Path::to_path_buf).unwrap_or_default()
}

#[test]
fn a_document_opens_in_a_window_of_its_own() {
    let scratch = scratch("opens");
    let path = scratch.copy("three-pages.pdf", "report.pdf");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    let [(opened, spec)] = bench.desk.opened.as_slice() else {
        unreachable!("one window: {:?}", bench.desk.opened.len());
    };
    assert_eq!(*opened, id);
    assert_eq!(spec.size, WINDOW_SIZE);
    assert_eq!(WINDOW_SIZE, (900, 760));
    assert_eq!(spec.min_size, Some(WINDOW_MIN));
    assert_eq!(WINDOW_MIN, (480, 320));
    assert_eq!(spec.input, WindowInput::Controls);
    assert_eq!(spec.title, "report.pdf");
    bench.ready(id);
    let view = bench.view(id);
    assert!(find(&view, canvas::canvas_key()));
    assert!(
        words(&view).iter().any(|w| w == "report.pdf"),
        "{:?}",
        words(&view)
    );
    // Opening touched the recents.
    assert_eq!(
        bench.app.recents().shown().first().map(|r| r.path.clone()),
        Some(path)
    );
}

#[test]
fn the_second_open_raises() {
    let scratch = scratch("raises");
    let path = scratch.copy("three-pages.pdf", "one.pdf");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    bench.ready(id);
    // A second launch and a drop on another window ask for it again.
    bench
        .app
        .react_message(Message::Open(vec![path.clone()]), &mut bench.desk);
    let other = scratch.copy("three-pages.pdf", "two.pdf");
    let second = bench.open(&other);
    assert_ne!(second, id);
    let uri = format!("file://{}\r\n", path.display());
    bench.event(
        second,
        UiEvent::Dropped {
            key: canvas::canvas_key(),
            bytes: uri.into_bytes(),
        },
    );
    assert_eq!(bench.desk.opened.len(), 2);
    assert_eq!(bench.desk.raised, [id, id]);
    assert_eq!(bench.app.windows().len(), 2);
}

#[test]
fn a_password_document_asks_then_opens() {
    let scratch = scratch("password");
    let path = scratch.copy("encrypted-userpw.pdf", "locked.pdf");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    bench.pump(|app| {
        app.windows()
            .get(id)
            .is_some_and(|w| w.password().is_some())
    });
    let Some(modal) = bench.modal(id) else {
        unreachable!("the dialog shows");
    };
    let shown = words(&modal);
    for word in [
        copy::PASSWORD_TITLE,
        copy::password_lead("locked.pdf").as_str(),
        copy::PASSWORD,
        copy::CANCEL,
        copy::PASSWORD_OPEN,
    ] {
        assert!(shown.iter().any(|w| w == word), "{word} in {shown:?}");
    }
    assert!(find(&modal, password::field_key(id)));
    // An empty try is no try.
    bench
        .app
        .windows_mut()
        .try_password(id, String::new(), &recents_store());
    assert!(bench.app.windows().get(id).and_then(|w| w.doc()).is_none());
    bench
        .app
        .windows_mut()
        .try_password(id, "calcita".to_owned(), &recents_store());
    bench.ready(id);
    assert!(bench
        .app
        .windows()
        .get(id)
        .is_some_and(|w| w.password().is_none()));
    assert!(bench.modal(id).is_none());
    assert!(find(&bench.view(id), canvas::canvas_key()));
}

/// An empty recents list, for a password try (the restored reading is
/// the default).
fn recents_store() -> crate::recents::Recents {
    crate::recents::Recents::default()
}

#[test]
fn a_wrong_password_keeps_the_dialog() {
    let scratch = scratch("wrong");
    let path = scratch.copy("encrypted-userpw.pdf", "locked.pdf");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    bench.pump(|app| {
        app.windows()
            .get(id)
            .is_some_and(|w| w.password().is_some())
    });
    bench
        .app
        .windows_mut()
        .try_password(id, "not-the-one".to_owned(), &recents_store());
    bench.pump(|app| {
        app.windows()
            .get(id)
            .and_then(|w| w.password())
            .is_some_and(|ask| ask.wrong)
    });
    let Some(modal) = bench.modal(id) else {
        unreachable!("the dialog stays");
    };
    assert!(words(&modal).iter().any(|w| w == copy::WRONG_PASSWORD));
    assert!(find(&modal, password::field_key(id)));
    assert!(bench.desk.closed.is_empty());
    // Nothing of the password is kept where it could be printed.
    let printed = format!("{:?}", bench.app);
    assert!(!printed.contains("not-the-one"), "{printed}");
    // Then the right one opens it.
    bench
        .app
        .windows_mut()
        .try_password(id, "calcita".to_owned(), &recents_store());
    bench.ready(id);
    // Cancel on a new dialog closes its window.
    let again = bench.open(&scratch.copy("encrypted-userpw.pdf", "other.pdf"));
    bench.pump(|app| {
        app.windows()
            .get(again)
            .is_some_and(|w| w.password().is_some())
    });
    bench.event(again, UiEvent::Click(password::cancel_key()));
    assert_eq!(bench.desk.closed, [again]);
    assert!(bench.app.windows().get(again).is_none());
}

#[test]
fn an_unreadable_file_shows_the_card() {
    let scratch = scratch("unreadable");
    let base = dir(&scratch, "spare.pdf");
    let broken = base.join("broken.pdf");
    assert!(std::fs::write(&broken, b"not a pdf at all").is_ok());
    let mut bench = Bench::new(&base);
    let id = bench.open(&broken);
    bench.pump(|app| app.windows().get(id).and_then(|w| w.failure()).is_some());
    assert_eq!(
        bench.app.windows().get(id).and_then(|w| w.failure()),
        Some(Failure::Damaged)
    );
    let shown = words(&bench.view(id));
    for word in [
        copy::UNREADABLE_TITLE,
        copy::CAUSE_DAMAGED,
        copy::CLOSE,
        copy::OPEN_OTHER,
    ] {
        assert!(shown.iter().any(|w| w == word), "{word} in {shown:?}");
    }
    bench.event(id, UiEvent::Click(errors::other_key()));
    assert_eq!(bench.desk.chooser, 1);
    bench.event(id, UiEvent::Click(errors::close_key()));
    assert_eq!(bench.desk.closed, [id]);
    assert!(bench.app.windows().is_empty());
    // A file gone before it was read says so.
    let missing = bench.open(&base.join("gone.pdf"));
    bench.pump(|app| {
        app.windows()
            .get(missing)
            .and_then(|w| w.failure())
            .is_some()
    });
    assert!(words(&bench.view(missing))
        .iter()
        .any(|w| w == copy::CAUSE_MISSING));
}

#[test]
fn a_window_told_the_file_changed_on_activation() {
    let scratch = scratch("activated");
    let path = scratch.copy("three-pages.pdf", "notes.pdf");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    bench.ready(id);
    let Some(doc) = bench
        .app
        .windows_mut()
        .get_mut(id)
        .and_then(|w| w.doc_mut())
    else {
        unreachable!("the document");
    };
    doc.set_viewport((1400.0, 700.0));
    assert!(edit::toggle(doc));
    bench.pump(|app| {
        app.windows()
            .get(id)
            .and_then(|w| w.doc())
            .is_some_and(edit::editing)
    });
    bench.desk.window = Some(id);
    // Unchanged on disk: nothing is told.
    bench.app.react_window_activated(id, &mut bench.desk);
    assert!(bench.desk.notices.is_empty());
    let mut bytes = std::fs::read(&path).unwrap_or_default();
    bytes.extend_from_slice(b"\n% changed elsewhere\n");
    assert!(std::fs::write(&path, &bytes).is_ok());
    bench.app.react_window_activated(id, &mut bench.desk);
    bench.app.react_window_activated(id, &mut bench.desk);
    assert_eq!(bench.desk.notices, [copy::CHANGED_ON_DISK.to_owned()]);
}

#[test]
fn closing_with_changes_asks() {
    let scratch = scratch("changes");
    let path = scratch.copy("three-pages.pdf", "notes.pdf");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    bench.ready(id);
    let Some(doc) = bench
        .app
        .windows_mut()
        .get_mut(id)
        .and_then(|w| w.doc_mut())
    else {
        unreachable!("the document");
    };
    doc.set_viewport((1400.0, 700.0));
    assert!(edit::toggle(doc));
    bench.pump(|app| {
        app.windows()
            .get(id)
            .and_then(|w| w.doc())
            .is_some_and(edit::editing)
    });
    if let Some(doc) = bench
        .app
        .windows_mut()
        .get_mut(id)
        .and_then(|w| w.doc_mut())
    {
        stroke(doc);
    }
    bench.desk.window = Some(id);
    assert!(!bench.app.react_close_requested(id, &mut bench.desk));
    assert!(bench.modal(id).is_some());
    assert!(bench.desk.closed.is_empty());
    // Discarding closes the window.
    bench.event(id, UiEvent::Click(edit::discard_key()));
    assert_eq!(bench.desk.closed, [id]);
    assert!(bench.app.windows().is_empty());
    // With nothing changed, the window closes at once.
    let calm = bench.open(&path);
    bench.ready(calm);
    assert!(bench.app.react_close_requested(calm, &mut bench.desk));
}

#[test]
fn the_unsaved_dialog_is_modal() {
    let scratch = scratch("modal");
    let path = scratch.copy("three-pages.pdf", "informe.pdf");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    bench.ready(id);
    let Some(doc) = bench
        .app
        .windows_mut()
        .get_mut(id)
        .and_then(|w| w.doc_mut())
    else {
        unreachable!("the document");
    };
    doc.edit.asking = Some(edit::Leave::Close);
    let Some(dialog) = bench.modal(id) else {
        unreachable!("the dialog is up");
    };
    assert!(find(&dialog, edit::question_key()));
    assert!(find(&dialog, edit::keep_key()));
    assert_eq!(bench.app.modal_focus(), Some(edit::keep_key()));
    let body = celestina_app_pieces::copy::unsaved_body("informe.pdf");
    assert!(words(&dialog).contains(&body), "{:?}", words(&dialog));
    // The page under the dialog holds no second copy of it.
    assert!(!find(&bench.view(id), edit::question_key()));
    // Escape takes the question back and keeps the edits.
    bench.desk.window = Some(id);
    bench
        .app
        .windows_mut()
        .dismissed(id, &mut recents_store(), &mut bench.desk);
    assert!(bench.modal(id).is_none());
    assert!(bench.desk.closed.is_empty());
    assert_eq!(bench.app.modal_focus(), None);
}

#[test]
fn closing_a_window_frees_its_worker() {
    let scratch = scratch("frees");
    let path = scratch.copy("three-pages.pdf", "freed.pdf");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    bench.ready(id);
    // The test's own and the factory's, plus the worker's way of posting.
    assert!(Arc::strong_count(&bench.token) > 2);
    assert!(bench.app.react_close_requested(id, &mut bench.desk));
    bench.app.react_closed(id);
    assert!(bench.app.windows().is_empty());
    let until = Instant::now() + Duration::from_secs(10);
    while Arc::strong_count(&bench.token) > 2 {
        assert!(Instant::now() < until, "the worker still runs");
        std::thread::sleep(Duration::from_millis(20));
    }
    surface_view((900.0, 760.0), |cx| {
        assert!(bench.app.window_view(id, cx).is_none());
        celestina_ui::view::col(Key::named("root"))
    });
}

#[test]
fn the_main_window_is_not_a_document() {
    let scratch = scratch("main");
    let path = scratch.copy("three-pages.pdf", "apart.pdf");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    bench.ready(id);
    let main = surface_view((480.0, 640.0), |cx| bench.app.view(cx));
    assert!(!find(&main, canvas::canvas_key()));
    let shown = words(&main);
    assert!(shown.iter().any(|w| w == copy::EMPTY_TITLE), "{shown:?}");
    assert!(shown.iter().any(|w| w == "apart.pdf"), "the recent row");
    // The main window shows no dialog, and an unknown window no view.
    let mut modal = None;
    surface_view((480.0, 640.0), |cx| {
        modal = bench.app.modal(cx);
        celestina_ui::view::col(Key::named("root"))
    });
    assert!(modal.is_none());
    surface_view((480.0, 640.0), |cx| {
        assert!(bench.app.window_view(WindowId(999), cx).is_none());
        celestina_ui::view::col(Key::named("root"))
    });
}

#[test]
fn recents_record_page_zoom_and_mode_on_close() {
    let scratch = scratch("recents");
    let path = scratch.copy("three-pages.pdf", "read.pdf");
    let store = dir(&scratch, "spare.pdf").join("recent");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    bench.ready(id);
    if let Some(doc) = bench
        .app
        .windows_mut()
        .get_mut(id)
        .and_then(|w| w.doc_mut())
    {
        doc.set_viewport((900.0, 700.0));
        doc.set_mode(ZoomMode::FitPage);
        doc.go_to(2);
        doc.toggle_dark();
    }
    assert!(bench.app.react_close_requested(id, &mut bench.desk));
    bench.app.react_closed(id);
    let saved = RecentStore::load_from(store).map(|s| s.reading_for(&path));
    let Ok(Some(reading)) = saved else {
        unreachable!("recorded: {saved:?}");
    };
    assert_eq!(reading.page, 3);
    assert_eq!(reading.zoom, ZoomMode::FitPage);
    assert!(reading.dark);
    // The next open restores it.
    let again = bench.open(&path);
    bench.ready(again);
    assert_eq!(bench.app.windows().reading(again), Some(reading));
}

#[test]
fn the_page_field_reads_what_is_typed() {
    let scratch = scratch("page-field");
    let path = scratch.copy("three-pages.pdf", "field.pdf");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    bench.ready(id);
    bench.event(id, UiEvent::Click(bar::key(Control::Page)));
    bench.desk.fields.push((bar::PAGE_FIELD, "3".to_owned()));
    bench.event(id, UiEvent::FieldChanged(bar::PAGE_FIELD));
    bench.event(id, UiEvent::Activate(bar::page_input_key()));
    let page = bench
        .app
        .windows()
        .get(id)
        .and_then(|w| w.doc())
        .map(|d| d.page);
    assert_eq!(page, Some(2));

    // Ctrl+O in a document window asks for the chooser.
    bench
        .app
        .react_window_shortcut(id, crate::app::SHORTCUT_OPEN, None, &mut bench.desk);
    assert_eq!(bench.desk.chooser, 1);
}

#[test]
fn an_early_return_keeps_the_deferred_effects() {
    let scratch = scratch("deferred");
    let path = scratch.copy("encrypted-userpw.pdf", "locked.pdf");
    let mut bench = Bench::new(&dir(&scratch, "spare.pdf"));
    let id = bench.open(&path);
    bench.pump(|app| {
        app.windows()
            .get(id)
            .is_some_and(|w| w.password().is_some())
    });
    let notice = crate::doc::DocEffect::Notice {
        text: "kept".to_owned(),
        error: false,
    };
    if let Some(window) = bench.app.windows_mut().get_mut(id) {
        window.deferred.push(notice);
    }
    bench.event(id, UiEvent::Click(Key::named("nothing")));
    let kept = bench.app.windows().get(id).map(|w| w.deferred.len());
    assert_eq!(kept, Some(1));
}
