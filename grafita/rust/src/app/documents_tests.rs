//! Tabs and their documents together: real sessions and workers on scratch
//! files, editors in a map, the worker's answers pumped by hand.

use std::{
    collections::HashMap,
    error::Error,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use celestina_ui::{EditorId, Key, TextEditor, UiEvent};

use super::{Effect, Grafita, Message};
use crate::{banner, keys, preferences::Settings, start, status::Text, window_tests};

pub(super) type Check = Result<(), Box<dyn Error>>;

pub(super) struct Rig {
    pub(super) app: Grafita,
    pub(super) editors: HashMap<EditorId, TextEditor>,
    inbox: Arc<Mutex<Vec<Message>>>,
}

impl Rig {
    pub(super) fn new(paths: Vec<PathBuf>) -> Rig {
        let inbox: Arc<Mutex<Vec<Message>>> = Arc::default();
        let sink = Arc::clone(&inbox);
        let post = Arc::new(move |message| {
            if let Ok(mut held) = sink.lock() {
                held.push(message);
            }
        });
        let mut rig = Rig {
            app: Grafita::with(paths, post, Settings::at(None), None),
            editors: HashMap::new(),
            inbox,
        };
        rig.settle(Vec::new());
        rig
    }

    pub(super) fn settle(&mut self, effects: Vec<Effect>) -> Vec<Effect> {
        self.app.settle(effects, &mut self.editors)
    }

    pub(super) fn event(&mut self, ev: UiEvent) -> Vec<Effect> {
        let effects = self.app.react_event(&ev);
        self.settle(effects)
    }

    pub(super) fn shortcut(&mut self, id: u16) -> Vec<Effect> {
        let effects = self.app.react_shortcut(id);
        self.settle(effects)
    }

    /// Feeds the workers' answers until every document is idle.
    pub(super) fn pump(&mut self) -> Vec<Effect> {
        let started = Instant::now();
        let mut effects = Vec::new();
        loop {
            let next = self
                .inbox
                .lock()
                .ok()
                .and_then(|mut held| (!held.is_empty()).then(|| held.remove(0)));
            match next {
                Some(message) => {
                    let more = self.app.react_message(message, &mut self.editors);
                    effects.extend(self.settle(more));
                }
                None if self.app.docs.values().all(|doc| !doc.state().busy) => return effects,
                None => {
                    assert!(
                        started.elapsed() < Duration::from_secs(10),
                        "a worker never answered"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }

    pub(super) fn current(&self) -> u32 {
        self.app.tabs.current().map_or(0, |tab| tab.id)
    }

    pub(super) fn editor(&mut self) -> &mut TextEditor {
        let id = EditorId(u64::from(self.current()));
        self.editors.entry(id).or_default()
    }

    /// Types `text` into the active tab's editor and reports it.
    pub(super) fn type_text(&mut self, text: &str) -> Vec<Effect> {
        let id = EditorId(u64::from(self.current()));
        self.editor().insert(text);
        let effects = self.app.editor_changed(id, &mut self.editors);
        self.settle(effects)
    }

    pub(super) fn text(&mut self) -> String {
        self.editor().text_lines().collect::<Vec<_>>().join("\n")
    }
}

pub(super) fn scratch(name: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("grafita-rust-app-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(name);
    let _ = std::fs::write(&path, bytes);
    path
}

#[test]
fn a_file_tab_opens_its_text() {
    let path = scratch("opened.txt", b"one\ntwo\n");
    let mut rig = Rig::new(vec![path.clone()]);
    rig.pump();
    assert_eq!(rig.text(), "one\ntwo\n");
    assert_eq!(
        rig.app.tabs().first().and_then(|tab| tab.path.clone()),
        Some(path)
    );
}

#[test]
fn save_as_goes_through_the_chooser() -> Check {
    let mut rig = Rig::new(Vec::new());
    rig.event(UiEvent::Click(start::new_key()));
    rig.type_text("hello");
    let id = rig.current();
    assert!(rig.app.tabs.get(id).is_some_and(|tab| tab.dirty));
    let effects = rig.shortcut(keys::SAVE);
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::ChooseSave { tab, .. } if *tab == id)),
        "{effects:?}"
    );
    let path = scratch("chosen.txt", b"");
    std::fs::remove_file(&path)?;
    let effects = rig.app.react_chosen(id, vec![path.clone()]);
    rig.settle(effects);
    rig.pump();
    assert_eq!(std::fs::read_to_string(&path)?, "hello");
    let tab = rig.app.tabs.get(id).ok_or("tab gone")?;
    assert_eq!(tab.path.as_ref(), Some(&path));
    assert!(!tab.dirty && !tab.saving);
    Ok(())
}

#[test]
fn the_conflict_shows_a_banner() -> Check {
    let path = scratch("conflict.txt", b"mine\n");
    let mut rig = Rig::new(vec![path.clone()]);
    rig.pump();
    rig.type_text("x");
    std::fs::write(&path, b"someone else's longer text\n")?;
    rig.shortcut(keys::SAVE);
    rig.pump();
    let doc = rig.app.docs.get(&rig.current()).ok_or("no document")?;
    assert!(doc.conflict_text().is_some());
    let view = window_tests::window(&rig.app, window_tests::WIDE);
    assert!(window_tests::find(&view, banner::key()).is_some());
    assert!(matches!(rig.app.status().text, Text::Error(_)));
    Ok(())
}

#[test]
fn an_imported_document_shows_its_container() {
    let path = scratch("letter.rtf", b"{\\rtf1\\ansi Hola}\n");
    let mut rig = Rig::new(vec![path]);
    rig.pump();
    assert!(
        rig.app.status().container.is_some(),
        "{:?}",
        rig.app.status()
    );
}

#[test]
fn a_dropped_open_file_focuses_its_tab() {
    let a = scratch("drop-a.txt", b"a\n");
    let b = scratch("drop-b.txt", b"b\n");
    let mut rig = Rig::new(vec![a.clone(), b]);
    rig.pump();
    assert_eq!(rig.app.active(), 1);
    let uri = format!("file://{}\r\n", a.display());
    rig.event(UiEvent::Dropped {
        key: Key::named("grafita-page"),
        bytes: uri.into_bytes(),
    });
    assert_eq!((rig.app.tabs().len(), rig.app.active()), (2, 0));
}

#[test]
fn non_local_drops_raise_the_notice() {
    let mut rig = Rig::new(Vec::new());
    let effects = rig.event(UiEvent::Dropped {
        key: Key::named("grafita-page"),
        bytes: b"https://example.org/a\r\n".to_vec(),
    });
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::Notice(_))),
        "{effects:?}"
    );
    assert_eq!(rig.app.tabs().len(), 1);
}

#[test]
fn a_refused_file_returns_to_the_new_tab_page() {
    let path = scratch("binary.bin", &[0, 159, 146, 150, 0, 0, 1, 2]);
    let mut rig = Rig::new(vec![path]);
    rig.pump();
    let tab = rig.app.tabs().first().cloned();
    assert!(tab.is_some_and(|tab| !tab.document && tab.path.is_none()));
    assert!(rig.app.refusal.is_some());
}

#[test]
fn undo_reaches_the_tab_through_its_shortcut() {
    let mut rig = Rig::new(Vec::new());
    rig.event(UiEvent::Click(start::new_key()));
    rig.type_text("abc");
    rig.shortcut(keys::UNDO);
    assert_eq!(rig.text(), "");
    rig.shortcut(keys::REDO);
    assert_eq!(rig.text(), "abc");
}

#[test]
fn undo_takes_only_its_span_and_keeps_the_focus_where_it_is() {
    let mut rig = Rig::new(Vec::new());
    rig.event(UiEvent::Click(start::new_key()));
    rig.type_text("abc");
    let effects = rig.shortcut(keys::UNDO);
    assert_eq!(rig.text(), "");
    // A whole-text push would hand the focus back to the text.
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::Focus(_))));
}

#[test]
fn control_characters_stay_in_step_with_the_document() {
    let path = scratch("escapes.log", b"a\x1b[1mb\n");
    let mut rig = Rig::new(vec![path]);
    rig.pump();
    assert_eq!(rig.text(), "a\u{1b}[1mb\n");
    rig.editor().set_cursor((0, 6));
    rig.type_text("x");
    let id = rig.current();
    let held = rig
        .app
        .docs
        .get(&id)
        .and_then(|doc| doc.session().document())
        .map(|document| document.display_text().to_owned());
    assert_eq!(held.as_deref(), Some("a\u{1b}[1mbx\n"));
    assert_eq!(rig.text(), "a\u{1b}[1mbx\n");
}

#[test]
fn undo_and_redo_work_only_when_there_is_something_to_take_back() {
    let mut rig = Rig::new(vec![scratch("undo-redo.txt", b"one\n")]);
    rig.pump();
    let enabled = |rig: &Rig| {
        let view = window_tests::window(&rig.app, window_tests::WIDE);
        let on = |name: &str| {
            window_tests::find(&view, Key::named(name)).is_some_and(|node| node.interactive)
        };
        (on("grafita-undo"), on("grafita-redo"))
    };
    assert_eq!(enabled(&rig), (false, false), "a file just opened");
    rig.type_text("x");
    assert_eq!(enabled(&rig), (true, false), "after typing");
    rig.shortcut(keys::UNDO);
    assert_eq!(enabled(&rig), (false, true), "after undoing it");
    rig.shortcut(keys::REDO);
    assert_eq!(enabled(&rig), (true, false), "after redoing it");
}

#[test]
fn the_wheel_on_the_new_tab_page_scrolls_the_recents() {
    let mut app = Grafita::new(Vec::new());
    app.recents_scroll.set_extent(20.0 * 40.0, 8.0 * 40.0);
    let wheel = UiEvent::Scroll(start::recent_key(3), 0.0, 40.0);
    assert_eq!(app.react_event(&wheel), vec![Effect::Redraw]);
    assert_eq!(
        app.react_event(&UiEvent::Scroll(start::recent_key(3), 0.0, -40.0 * 30.0)),
        vec![Effect::Redraw],
        "back to the top"
    );
    assert!(app
        .react_event(&UiEvent::Scroll(start::recent_key(3), 0.0, -40.0))
        .is_empty());
}
