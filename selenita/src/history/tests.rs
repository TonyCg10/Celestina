//! The history against the app's own reactions and its built view: the rows
//! newest first, Enter and Delete on the focused row, the four actions, the
//! thumbnails' states and the empty note, with no window and no worker.

use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

use celestina_app::{
    controls::{icon_labels, ImageHandle, Label, ThumbState},
    pictures::Loader,
};
use celestina_app_pieces::{cancel_key, confirm_key};
use celestina_paint::PixmapId;
use celestina_ui::{Key, KeyMods, ListKey, PointerButton, PointerEvent, PointerPhase, UiEvent};
use selenita_core::{Entry, EntryKind};
use selenita_engine::capture::{Action, Report};

use super::{
    copy_key, list_key, menu_key, open_key, show_key, trash_key, Pictures, DIALOG, KEY_MENU,
    KEY_TRASH,
};
use crate::{
    app::{Effect, Message, Selenita},
    capture::KEY_CAPTURE,
    copy,
    testing::{app, click, find, label_of, node, texts_of, window},
};

/// How long a stand-in decode may take before the test gives up.
const DECODE_DEADLINE: Duration = Duration::from_secs(10);

fn entry(name: &str, kind: EntryKind, taken: u64, size: u64) -> Entry {
    Entry {
        path: PathBuf::from("/pictures/captures").join(name),
        kind,
        taken_at: SystemTime::UNIX_EPOCH + Duration::from_secs(taken),
        size,
    }
}

fn picture(name: &str, taken: u64) -> Entry {
    entry(name, EntryKind::Screenshot, taken, 2_500_000)
}

fn film(name: &str, taken: u64) -> Entry {
    entry(name, EntryKind::Recording, taken, 38_000_000)
}

fn show(app: &mut Selenita, entries: Vec<Entry>) -> Vec<Effect> {
    app.react(Message::Capture(Report::History(entries)))
}

/// The one action an effect list asks of the history's entries.
fn acted(effects: &[Effect]) -> Vec<(Action, String)> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Act(action, id) => Some((*action, id.clone())),
            _ => None,
        })
        .collect()
}

fn key(app: &mut Selenita, list_key_pressed: ListKey) -> Vec<Effect> {
    app.react_event(&UiEvent::Key(
        list_key(),
        list_key_pressed,
        KeyMods::default(),
    ))
}

/// A stand-in for the window's painter: it hands out numbered pictures.
#[derive(Default)]
struct Painter {
    uploaded: u32,
    released: Vec<ImageHandle>,
}

impl Pictures for Painter {
    fn upload(&mut self, _rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle> {
        self.uploaded += 1;
        Some(ImageHandle {
            id: PixmapId(self.uploaded),
            size,
        })
    }

    fn release(&mut self, picture: ImageHandle) {
        self.released.push(picture);
    }
}

/// Polls the loader until every thumbnail asked for has an answer.
fn settle(app: &mut Selenita, painter: &mut Painter) {
    let deadline = Instant::now() + DECODE_DEADLINE;
    while app.history().decoding() {
        app.history_mut().images(painter);
        assert!(Instant::now() < deadline, "the decodes did not end");
        std::thread::sleep(Duration::from_millis(2));
    }
    app.history_mut().images(painter);
}

fn position_of(texts: &[String], name: &str) -> usize {
    texts
        .iter()
        .position(|text| text == name)
        .unwrap_or(usize::MAX)
}

#[test]
fn the_history_lists_newest_first() {
    let mut app = app();
    // The engine's order is the latest first; the window does not rely on it.
    show(
        &mut app,
        vec![
            picture("old.png", 100),
            film("newest.mp4", 300),
            picture("middle.png", 200),
        ],
    );
    let texts = texts_of(&window(&app));
    let (newest, middle, old) = (
        position_of(&texts, "newest.mp4"),
        position_of(&texts, "middle.png"),
        position_of(&texts, "old.png"),
    );
    assert!(newest < middle && middle < old, "{texts:?}");
    // Each row says its size and when it was taken, in the Spanish the
    // preview shows.
    assert!(texts.iter().any(|text| text.starts_with("2,4 MB · ")));
    assert!(texts.iter().any(|text| text.starts_with("36,2 MB · ")));
}

#[test]
fn enter_opens_the_focused_row_in_fluorita() {
    let mut app = app();
    let (a, b) = (picture("a.png", 200), picture("b.png", 100));
    show(&mut app, vec![a.clone(), b.clone()]);

    // The list has the focus and no cursor yet: Enter has nothing to open,
    // and it is not the camera's either.
    let effects = app.react_key(KEY_CAPTURE, Some(list_key()));
    assert!(acted(&effects).is_empty(), "{effects:?}");
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::Capture(_))));

    // Down lands on the first row, the newest; Enter opens it only.
    key(&mut app, ListKey::Down);
    let effects = app.react_key(KEY_CAPTURE, Some(list_key()));
    assert_eq!(acted(&effects), [(Action::OpenInFluorita, a.id())]);
    key(&mut app, ListKey::Down);
    let effects = app.react_key(KEY_CAPTURE, Some(list_key()));
    assert_eq!(acted(&effects), [(Action::OpenInFluorita, b.id())]);

    // On a row's own button Enter presses that button.
    let effects = app.react_key(KEY_CAPTURE, Some(open_key(&a.id())));
    assert_eq!(acted(&effects), [(Action::OpenInFluorita, a.id())]);
}

#[test]
fn trash_moves_only_the_focused_row() {
    let mut app = app();
    let rows = [
        picture("a.png", 300),
        picture("b.png", 200),
        picture("c.png", 100),
    ];
    show(&mut app, rows.to_vec());

    // Nothing focused, or the focus elsewhere: nothing goes.
    assert!(app.react_key(KEY_TRASH, None).is_empty());
    assert!(app
        .react_key(KEY_TRASH, Some(crate::capture::camera_key()))
        .is_empty());
    // The list has the focus but no cursor row yet.
    assert!(acted(&app.react_key(KEY_TRASH, Some(list_key()))).is_empty());

    // The cursor on the second row: it alone goes.
    key(&mut app, ListKey::Down);
    key(&mut app, ListKey::Down);
    assert!(acted(&app.react_key(KEY_TRASH, Some(list_key()))).is_empty());
    assert_eq!(app.history().asking(), Some("b.png"));
    assert_eq!(confirm(&mut app), [(Action::Delete, rows[1].id())]);

    // A row's own button focused: that row goes, whatever the cursor says.
    app.react_key(KEY_TRASH, Some(copy_key(&rows[2].id())));
    assert_eq!(confirm(&mut app), [(Action::Delete, rows[2].id())]);

    // The trash button of a row asks for that row alone.
    assert!(acted(&click(&mut app, trash_key(&rows[0].id()))).is_empty());
    assert_eq!(confirm(&mut app), [(Action::Delete, rows[0].id())]);
}

/// Presses the dialog's dangerous button and answers what it asked for.
fn confirm(app: &mut Selenita) -> Vec<(Action, String)> {
    acted(&click(app, confirm_key(DIALOG)))
}

#[test]
fn deleting_a_capture_asks_first() {
    let mut app = app();
    let shot = picture("a.png", 100);
    show(&mut app, vec![shot.clone()]);
    let modal = |app: &Selenita| app.history().asking().map(str::to_owned);
    assert_eq!(modal(&app), None);

    // Cancel and Escape keep the file.
    click(&mut app, trash_key(&shot.id()));
    assert!(acted(&click(&mut app, cancel_key(DIALOG))).is_empty());
    assert_eq!(modal(&app), None);
    click(&mut app, trash_key(&shot.id()));
    assert!(!app.react_dismissed().is_empty());
    assert!(confirm(&mut app).is_empty());

    // An entry that went meanwhile takes its question with it.
    click(&mut app, trash_key(&shot.id()));
    show(&mut app, Vec::new());
    assert_eq!(modal(&app), None);
}

#[test]
fn a_rows_menu_holds_its_own_actions() {
    let mut app = app();
    let (shot, video) = (picture("a.png", 200), film("b.mp4", 100));
    show(&mut app, vec![shot.clone(), video.clone()]);
    let labels = |app: &Selenita| {
        app.history()
            .menu_items()
            .into_iter()
            .map(|item| item.label)
            .collect::<Vec<_>>()
    };

    let effects = app.react_key(KEY_MENU, Some(open_key(&video.id())));
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::Menu(_))));
    assert_eq!(
        labels(&app),
        [copy::OPEN_IN_FLUORITA, copy::SHOW_IN_SIDERITA, copy::TRASH]
    );
    assert_eq!(
        acted(&app.react_menu(1)),
        [(Action::ShowInSiderita, video.id())]
    );

    let press = PointerEvent {
        phase: PointerPhase::Press,
        pos: (0.0, 0.0),
        button: Some(PointerButton::Right),
        mods: KeyMods::default(),
        clicks: 1,
    };
    app.react_event(&UiEvent::Pointer(menu_key(&shot.id()), press));
    assert_eq!(app.history().cursor(), Some(0));
    assert_eq!(labels(&app).len(), 4);
    assert!(acted(&app.react_menu(3)).is_empty());
    assert_eq!(app.history().asking(), Some("a.png"));
}

#[test]
fn copy_is_offered_only_for_captures() {
    let mut app = app();
    let (shot, video) = (picture("a.png", 200), film("b.mp4", 100));
    show(&mut app, vec![shot.clone(), video.clone()]);
    let view = window(&app);

    assert!(find(&view, copy_key(&shot.id())).is_some());
    assert!(find(&view, copy_key(&video.id())).is_none());
    // The other three are on every row, with their names and their keys.
    for entry in [&shot, &video] {
        let id = entry.id();
        assert_eq!(
            label_of(node(&view, open_key(&id))),
            Label::new(copy::OPEN_IN_FLUORITA)
                .key(copy::KEY_ENTER)
                .text(true)
        );
        assert_eq!(
            label_of(node(&view, show_key(&id))),
            Label::new(copy::SHOW_IN_SIDERITA).text(true)
        );
        assert_eq!(
            label_of(node(&view, trash_key(&id))),
            Label::new(copy::TRASH).key(copy::KEY_TRASH).text(true)
        );
    }
    assert_eq!(
        label_of(node(&view, copy_key(&shot.id()))),
        Label::new(copy::COPY_ENTRY).text(true)
    );
    // Every icon button of the rows carries a label.
    assert!(icon_labels(&view).unlabelled.is_empty());

    let effects = click(&mut app, copy_key(&shot.id()));
    assert_eq!(acted(&effects), [(Action::Copy, shot.id())]);
    let effects = click(&mut app, show_key(&video.id()));
    assert_eq!(acted(&effects), [(Action::ShowInSiderita, video.id())]);
    // A recording has no copy to ask for, even by a stray event.
    assert!(acted(&click(&mut app, copy_key(&video.id()))).is_empty());
}

#[test]
fn a_missing_file_shows_the_unreadable_tile() {
    // The decode finds no picture in any file.
    let loader = Loader::with_decode(1, |_, _| None);
    let mut app = Selenita::new(celestina_app::mode::Mode::Fake).with_pictures(loader);
    let (gone, film) = (picture("gone.png", 200), film("film.mp4", 100));
    show(&mut app, vec![gone.clone(), film.clone()]);

    // Asked for and not answered yet: the loading tile.
    assert_eq!(
        app.history().thumb_of(&gone.id()),
        Some(ThumbState::Loading)
    );
    assert!(find(&window(&app), Key::named("unreadable")).is_none());
    // A recording asks for no picture: the film glyph stands for it.
    assert_eq!(app.history().thumb_of(&film.id()), None);

    let mut painter = Painter::default();
    settle(&mut app, &mut painter);
    assert_eq!(app.history().thumb_of(&gone.id()), Some(ThumbState::Failed));
    assert!(find(&window(&app), Key::named("unreadable")).is_some());
    assert_eq!(painter.uploaded, 0);
}

#[test]
fn a_decoded_thumbnail_is_shown_and_freed_with_its_row() {
    let loader = Loader::with_decode(1, |_, target| {
        Some(celestina_app::pictures::Decoded {
            rgba: vec![0; (target.0 * target.1 * 4) as usize],
            size: target,
        })
    });
    let mut app = Selenita::new(celestina_app::mode::Mode::Fake).with_pictures(loader);
    let shot = picture("a.png", 200);
    show(&mut app, vec![shot.clone(), picture("b.png", 100)]);
    let mut painter = Painter::default();
    settle(&mut app, &mut painter);
    assert!(matches!(
        app.history().thumb_of(&shot.id()),
        Some(ThumbState::Ready(handle)) if handle.size == super::DECODE_PX
    ));
    assert!(find(&window(&app), Key::named("picture")).is_some());

    // The entry goes: its texture is freed at the next frame, once.
    show(&mut app, vec![picture("b.png", 100)]);
    app.history_mut().images(&mut painter);
    assert_eq!(painter.released.len(), 1);
    assert_eq!(app.history().thumb_of(&shot.id()), None);
}

#[test]
fn an_empty_history_says_so() {
    let mut app = app();
    let view = window(&app);
    assert!(texts_of(&view).iter().any(|text| text == copy::NO_CAPTURES));
    assert!(find(&view, list_key()).is_none());

    show(&mut app, vec![picture("a.png", 100)]);
    let view = window(&app);
    assert!(!texts_of(&view).iter().any(|text| text == copy::NO_CAPTURES));
    assert!(find(&view, list_key()).is_some());

    // The last row goes: the note is back, and the cursor with it.
    key(&mut app, ListKey::Down);
    show(&mut app, Vec::new());
    assert!(texts_of(&window(&app))
        .iter()
        .any(|text| text == copy::NO_CAPTURES));
    assert_eq!(app.history().cursor(), None);
    assert!(acted(&app.react_key(KEY_TRASH, Some(list_key()))).is_empty());
}

#[test]
fn a_click_on_a_row_puts_the_cursor_on_it_and_the_focus_on_the_list() {
    let mut app = app();
    let rows = [picture("a.png", 200), picture("b.png", 100)];
    show(&mut app, rows.to_vec());
    let effects = click(&mut app, super::row_key(&rows[1].id()));
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::Focus(focused) if *focused == list_key())));
    assert_eq!(app.history().cursor(), Some(1));
}

#[test]
fn the_cursor_stays_on_its_place_when_the_list_shrinks() {
    let mut app = app();
    show(
        &mut app,
        vec![
            picture("a.png", 300),
            picture("b.png", 200),
            picture("c.png", 100),
        ],
    );
    for _ in 0..3 {
        key(&mut app, ListKey::Down);
    }
    assert_eq!(app.history().cursor(), Some(2));
    show(&mut app, vec![picture("a.png", 300), picture("b.png", 200)]);
    assert_eq!(app.history().cursor(), Some(1));
}

#[test]
fn sizes_and_dates_read_in_spanish() {
    assert_eq!(copy::size(512), "512 B");
    assert_eq!(copy::size(812 * 1024), "812 KB");
    assert_eq!(copy::size(2_500_000), "2,4 MB");
    assert_eq!(
        copy::taken(14, 12, 18, 6),
        format!("14 {}, 18:06", copy::MONTHS[11])
    );
}

#[test]
fn a_history_failure_is_the_notice_not_a_row() {
    let mut app = app();
    let effects = app.react(Message::Capture(Report::Failed("failed".to_owned())));
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::Notice(text) if text == "failed")));
}

#[test]
fn only_a_wheel_over_the_list_scrolls_it() {
    let mut app = crate::testing::app();
    show(&mut app, vec![picture("a.png", 1), picture("b.png", 2)]);
    let elsewhere = UiEvent::Scroll(crate::capture::camera_key(), 0.0, 40.0);
    assert!(matches!(
        app.history_mut().event(&elsewhere),
        super::Reaction::None
    ));
    let over_list = UiEvent::Scroll(list_key(), 0.0, 40.0);
    assert!(matches!(
        app.history_mut().event(&over_list),
        super::Reaction::Changed
    ));
}
