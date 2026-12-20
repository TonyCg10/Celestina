// language-contract: allow-non-english (tests cite the window copy)
//! The item menu, the batch bar, the dialogs, the states and the drop: their
//! rules and their views through the real control surface.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Instant,
};

use celestina_app::{
    controls::icon_labels, controls::testing, App, ControlSurface, Key, SurfaceLook, ViewCx,
};
use celestina_core::CancellationToken;
use celestina_paint::Theme;
use celestina_ui::{Tree, UiEvent, View, ViewKind};
use fluorita_core::{BatchProgress, Composition, MediaKind, OutputFormat, TagField};
use fluorita_engine::{Bin, RasterFailure, Rasteriser};
use siderita_ops::OpError;

use crate::{
    batch::{self, run_job, BatchPost, Op, Tools},
    copy,
    dialogs::{self, Action, Data, Dialog, DialogPost, Read, FIELDS},
    drop,
    library::{
        project::{project, project_matching, Phase},
        Effect, Event, SEARCH_DEBOUNCE,
    },
    library_tests::{app_with, both, has_key, loaded, texts_of, view_of},
    menu::{self, Entry},
    states,
    test_support::Scratch,
};

const WIDE: (f32, f32) = (960.0, 640.0);

fn labels(kind: MediaKind, path: &str, available: bool) -> Vec<Entry> {
    menu::entries(kind, Path::new(path), available)
}

fn modal_of(app: &crate::app::Fluorita) -> Option<View> {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: WIDE,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let mut shown = None;
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        shown = App::modal(app, cx);
        view_of_nothing(cx)
    });
    shown
}

fn view_of_nothing(cx: &ViewCx<'_>) -> View {
    celestina_ui::view::col(Key::named("nothing")).size(cx.size.0, cx.size.1)
}

fn data_view(data: &Data) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: WIDE,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        dialogs::view(&Dialog::Data(data.clone()), cx)
    })
}

fn field_states(view: &View, out: &mut Vec<bool>) {
    if matches!(view.kind, ViewKind::Field { .. }) {
        out.push(view.interactive);
    }
    for child in &view.children {
        field_states(child, out);
    }
}

// Menu

#[test]
fn item_menu_matches_kind() {
    use Entry::{Edit, FileData, Properties, Trash, Trim};
    assert_eq!(
        labels(MediaKind::Image, "/p/a.jpg", true),
        [Edit, FileData, Properties, Trash]
    );
    assert_eq!(
        labels(MediaKind::Image, "/p/a.png", true),
        [Edit, Properties, Trash]
    );
    assert_eq!(
        labels(MediaKind::Video, "/p/a.mkv", true),
        [Trim, Properties, Trash]
    );
    assert_eq!(
        labels(MediaKind::Audio, "/p/a.flac", true),
        [FileData, Properties, Trash]
    );
    // A file the library saw gone cannot be read, so only what needs no read.
    assert_eq!(
        labels(MediaKind::Image, "/p/a.jpg", false),
        [Properties, Trash]
    );
    let items = menu::items(&labels(MediaKind::Video, "/p/a.mkv", true));
    let words: Vec<_> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(words, [copy::TRIM, copy::PROPERTIES, copy::MOVE_TO_TRASH]);
    assert_eq!(
        items.last().map(|item| item.kind),
        Some(celestina_app::MenuItemKind::Destructive)
    );
}

// Batch

#[test]
fn batch_bar_counts_one_and_many() {
    let mut app = app_with(both());
    assert!(!has_key(&view_of(&app, WIDE), batch::bar_key()));
    app.library_mut().toggle(0);
    let view = view_of(&app, WIDE);
    assert!(has_key(&view, batch::bar_key()));
    assert!(texts_of(&view).contains(&"1 elegido".to_owned()));
    app.library_mut().toggle(1);
    app.library_mut().toggle(2);
    let view = view_of(&app, WIDE);
    assert!(texts_of(&view).contains(&"3 elegidos".to_owned()));
    for (op, words) in [
        (Op::TurnLeft, copy::TURN_LEFT),
        (Op::TurnRight, copy::TURN_RIGHT),
        (Op::Flip, copy::FLIP),
        (Op::Forget, copy::FORGET),
        (Op::Trash, copy::MOVE_TO_TRASH),
    ] {
        assert_eq!(testing::label_in(&view, op.key()).as_deref(), Some(words));
    }
    assert_eq!(
        testing::label_in(&view, batch::clear_key()).as_deref(),
        Some("Dejar de elegir · Esc")
    );
    assert!(icon_labels(&view).unlabelled.is_empty());
    // A verb the selection would skip entirely is not offered.
    assert!(!Op::TurnLeft.admits(&[PathBuf::from("/p/a.mkv")]));
    assert!(Op::TurnLeft.admits(&[PathBuf::from("/p/a.png")]));
}

struct Fake;

impl Rasteriser for Fake {
    fn render(
        &self,
        _source: &Path,
        _composition: &Composition,
        _format: OutputFormat,
        _quality: Option<u8>,
    ) -> Result<Vec<u8>, RasterFailure> {
        Ok(b"turned".to_vec())
    }
}

#[derive(Default)]
struct Bag {
    sent: Mutex<Vec<PathBuf>>,
}

impl Bin for Bag {
    fn send(&self, path: &Path, _token: &CancellationToken) -> Result<PathBuf, OpError> {
        if path.file_name().is_some_and(|name| name == "stuck.png") {
            return Err(OpError::io(path, &std::io::Error::other("refused")));
        }
        std::fs::remove_file(path).map_err(|error| OpError::io(path, &error))?;
        if let Ok(mut sent) = self.sent.lock() {
            sent.push(path.to_path_buf());
        }
        Ok(PathBuf::from("/trash").join(path.file_name().unwrap_or_default()))
    }
}

fn tools(bin: &Arc<Bag>) -> Tools {
    Tools {
        raster: Arc::new(Fake),
        bin: bin.clone(),
    }
}

#[test]
fn batch_runs_with_progress_and_stop() {
    let dir = Scratch::new("batch-run");
    let items: Vec<PathBuf> = ["a.png", "b.png", "c.png"]
        .iter()
        .map(|name| dir.write(name, b"png"))
        .collect();
    let bin = Arc::new(Bag::default());
    let token = CancellationToken::new();
    let posts = RefCell::new(Vec::new());
    let post = |post: BatchPost| {
        if let BatchPost::Progress(progress) = &post {
            // Stop after the first item is dealt with.
            if progress.settled() == 1 {
                token.cancel();
            }
        }
        posts.borrow_mut().push(post);
    };
    let progress = run_job(
        &items,
        Op::TurnLeft,
        &tools(&bin),
        &|_| Some((4, 4)),
        &post,
        &token,
    );
    assert!(progress.cancelled);
    assert_eq!((progress.done, progress.total), (1, 3));
    let seen: Vec<usize> = posts
        .borrow()
        .iter()
        .filter_map(|post| match post {
            BatchPost::Progress(progress) => Some(progress.settled()),
            _ => None,
        })
        .collect();
    assert_eq!(seen, [0, 1]);
    // The run says what it did, and that it stopped.
    assert_eq!(copy::batch_outcome(progress), "Detenido: 1 cambiados");
    assert_eq!(
        copy::batch_outcome(BatchProgress {
            total: 3,
            done: 1,
            skipped: 1,
            failed: 1,
            cancelled: false
        }),
        "Hecho: 1 cambiados, 1 sin cambios posibles, 1 con error"
    );
}

#[test]
fn batch_trash_goes_through_the_engine() {
    let dir = Scratch::new("batch-trash");
    let items: Vec<PathBuf> = ["a.png", "stuck.png", "b.png"]
        .iter()
        .map(|name| dir.write(name, b"png"))
        .collect();
    let bin = Arc::new(Bag::default());
    let posts = RefCell::new(Vec::new());
    let progress = run_job(
        &items,
        Op::Trash,
        &tools(&bin),
        &|_| None,
        &|post| posts.borrow_mut().push(post),
        &CancellationToken::new(),
    );
    assert_eq!((progress.done, progress.failed), (2, 1));
    let sent = bin.sent.lock().map(|sent| sent.clone()).unwrap_or_default();
    assert_eq!(sent, [items[0].clone(), items[2].clone()]);
    let forgotten: Vec<PathBuf> = posts
        .borrow()
        .iter()
        .filter_map(|post| match post {
            BatchPost::Trashed(path) => Some(path.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(forgotten, sent);
    assert!(items[1].exists());
}

// States

#[test]
fn first_run_shows_add_folder() {
    let mut app = app_with(loaded(&[]));
    let view = view_of(&app, WIDE);
    let texts = texts_of(&view);
    for wanted in [
        copy::NO_FOLDERS_TITLE,
        copy::NO_FOLDERS_TEXT,
        copy::ADD_FOLDER,
    ] {
        assert!(texts.contains(&wanted.to_owned()), "{wanted}: {texts:?}");
    }
    assert!(has_key(&view, states::add_key()));
    let reaction = app.react(&UiEvent::Click(states::add_key()), false);
    assert_eq!(reaction.effects, vec![Effect::ChooseFolder(None)]);
    // While the chooser is open the button says so and is off.
    let texts = texts_of(&view_of(&app, WIDE));
    assert!(
        texts.contains(&copy::CHOOSING_FOLDER.to_owned()),
        "{texts:?}"
    );
}

#[test]
fn empty_search_names_folder_and_query() {
    let mut app = app_with(both());
    let start = Instant::now();
    app.library_mut().type_query("zzz", start);
    let effects = app.library_mut().tick(start + SEARCH_DEBOUNCE);
    let job = effects.iter().find_map(|effect| match effect {
        Effect::Project(job) => Some(job.clone()),
        _ => None,
    });
    assert!(job.is_some());
    if let Some(job) = job {
        let snapshot = project_matching(
            &job.catalogue,
            &job.configured,
            job.scope,
            false,
            Phase::Ready,
            &app.library().query_parsed(),
        );
        app.library_mut().on_event(Event::Projected {
            ticket: job.ticket,
            snapshot: Box::new(snapshot),
            total: 6,
        });
    }
    let texts = texts_of(&view_of(&app, WIDE));
    assert!(
        texts.contains(&"Nada en «Todo» se llama «zzz»".to_owned()),
        "{texts:?}"
    );
}

#[test]
fn scan_error_keeps_folders() {
    let mut app = app_with(both());
    let library = app.library_mut();
    // A walk that failed before it catalogued anything: the folders stay
    // configured, the content has nothing to show.
    let mut snapshot = project(
        &Arc::new(fluorita_core::Catalogue::new()),
        &library.configured().clone(),
        library.scope(),
        false,
        Phase::Error,
    );
    snapshot.summary = copy::SCAN_FAILED.to_owned();
    let generation = library.generation();
    library.on_event(Event::Applied {
        generation,
        snapshot: Box::new(snapshot),
    });
    let texts = texts_of(&view_of(&app, WIDE));
    for wanted in [
        copy::SCAN_FAILED,
        copy::SCAN_ERROR_LINE,
        "pictures",
        "music",
        copy::ADD_FOLDER,
    ] {
        assert!(texts.contains(&wanted.to_owned()), "{wanted}: {texts:?}");
    }
}

// Dialogs

#[test]
fn properties_lists_measures() {
    let mut app = app_with(both());
    let path = PathBuf::from("/mnt/pictures/a.png");
    app.open_properties(&path);
    let words = |app: &crate::app::Fluorita| {
        let mut out = Vec::new();
        if let Some(view) = modal_of(app) {
            testing::texts(&view, &mut out);
        }
        out
    };
    let before = words(&app);
    for wanted in [
        "a",
        copy::ROW_KIND,
        "imagen",
        copy::ROW_FOLDER,
        "pictures",
        copy::ROW_SIZE,
        copy::ROW_MODIFIED,
        copy::ROW_LOCATION,
        "/mnt/pictures/a.png",
        copy::CLOSE,
    ] {
        assert!(before.contains(&wanted.to_owned()), "{wanted}: {before:?}");
    }
    assert!(!before.contains(&copy::ROW_MEASURES.to_owned()));
    app.dialog_post(DialogPost::Measured {
        path: path.clone(),
        size: Some((640, 480)),
    });
    let after = words(&app);
    let at = after.iter().position(|text| text == copy::ROW_MEASURES);
    assert!(at.is_some(), "{after:?}");
    assert_eq!(
        after.get(at.unwrap_or(0) + 1).map(String::as_str),
        Some("640 × 480")
    );
    // The answer for another file is not shown.
    app.dialog_post(DialogPost::Measured {
        path: PathBuf::from("/mnt/pictures/b.jpg"),
        size: Some((1, 1)),
    });
    assert!(!words(&app).contains(&"1 × 1".to_owned()));
}

fn tags(title: &'static str) -> impl Fn(celestina_app::FieldId) -> String {
    move |id| {
        if id == FIELDS[0].0 {
            title.to_owned()
        } else if id == FIELDS[1].0 {
            "Ana".to_owned()
        } else {
            String::new()
        }
    }
}

#[test]
fn metadata_audio_fields_save_a_copy() {
    let open = |replace_key: bool| {
        let mut data = Data::open(Path::new("/mnt/music/one.flac"))
            .unwrap_or_else(|reason| unreachable!("{reason}"));
        data.loaded(Read::default());
        let key = if replace_key {
            dialogs::replace_key()
        } else {
            dialogs::copy_key()
        };
        (data, key)
    };
    let (mut data, key) = open(false);
    let action = data.press(key, &tags("Pavana"));
    let Some(Action::Write(job)) = action else {
        unreachable!("no write: {action:?}");
    };
    assert!(!job.replace);
    assert_eq!(job.change.value(TagField::Title), Some("Pavana"));
    assert_eq!(job.change.value(TagField::Artist), Some("Ana"));
    assert!(job.strip.is_empty());
    // While it writes nothing else starts, and the dialog stays.
    assert!(data.busy);
    assert!(data.press(key, &tags("Otra")).is_none());
    assert!(data.press(dialogs::close_key(), &tags("")).is_none());
    // Replace is its own verb.
    let (mut data, key) = open(true);
    assert!(matches!(
        data.press(key, &tags("Pavana")),
        Some(Action::Write(job)) if job.replace
    ));
    // A value the tag refuses is said, and nothing is written.
    let (mut data, key) = open(false);
    assert!(data.press(key, &|_| "x\ny".to_owned()).is_none());
    assert_eq!(
        data.notice,
        copy::metadata_rejected(fluorita_core::MetadataRejected::ValueNotPrintable)
    );
    assert!(!data.busy);
}

#[test]
fn read_only_metadata_disables_fields() {
    let mut data =
        Data::open(Path::new("/mnt/music/a.mp3")).unwrap_or_else(|reason| unreachable!("{reason}"));
    data.loaded(Read::default());
    assert_eq!(data.read_only_reason(), Some(copy::READ_ONLY_CONTAINER));
    let view = data_view(&data);
    assert!(texts_of(&view).contains(&copy::READ_ONLY_CONTAINER.to_owned()));
    let mut fields = Vec::new();
    field_states(&view, &mut fields);
    assert_eq!(fields, [false; 4]);
    assert!(data.press(dialogs::copy_key(), &tags("Pavana")).is_none());
    assert!(data
        .press(dialogs::replace_key(), &tags("Pavana"))
        .is_none());
    assert!(!data.busy);
    // A format that can be written has live fields once read.
    let mut flac = Data::open(Path::new("/mnt/music/a.flac"))
        .unwrap_or_else(|reason| unreachable!("{reason}"));
    flac.loaded(Read::default());
    let mut fields = Vec::new();
    field_states(&data_view(&flac), &mut fields);
    assert_eq!(fields, [true; 4]);
}

// Drop

#[test]
fn drop_shows_the_count_capsule() {
    // The host reads a drag's bytes only when it lands, so the capsule at
    // hover time cannot say how many files: it says what a drop does.
    let mut app = app_with(both());
    assert!(!has_key(&view_of(&app, WIDE), drop::hover_key()));
    app.drop_hovered(Some(Key::named("fluorita-root")));
    let view = view_of(&app, WIDE);
    assert!(has_key(&view, drop::hover_key()));
    assert!(texts_of(&view).contains(&copy::DROP_TO_OPEN.to_owned()));
    app.drop_hovered(Some(Key::named("elsewhere")));
    assert!(!has_key(&view_of(&app, WIDE), drop::hover_key()));
    app.drop_hovered(Some(Key::named("fluorita-root")));
    app.drop_hovered(None);
    assert!(!app.dropping());
}

#[test]
fn non_local_drops_raise_the_notice() {
    let held = drop::read(
        b"# files\r\nfile:///tmp/a.png\r\nhttps://example.org/x\r\nsmb://nas/share/y.mp4\r\n",
    );
    assert_eq!(held.paths, [PathBuf::from("/tmp/a.png")]);
    assert_eq!(held.refused, 2);
    let mut app = app_with(both());
    let action = app.drop_decision(b"https://example.org/x\r\nfile:///tmp/a.png\r\n");
    assert_eq!(action, drop::Action::Open(PathBuf::from("/tmp/a.png")));
    assert_eq!(
        app.notice_text(),
        Some("Solo se abren archivos locales: 1 elemento(s) ignorado(s)")
    );
    // Nothing refused, no notice.
    let mut quiet = app_with(both());
    quiet.drop_decision(b"file:///tmp/a.png\r\n");
    assert_eq!(quiet.notice_text(), None);
    // A folder the library maps is selected, any other is offered.
    let root = Path::new("/mnt/pictures");
    let id = app
        .library()
        .configured()
        .sources()
        .iter()
        .find(|source| source.root() == root)
        .map(fluorita_core::MediaSource::id);
    assert!(id.is_some());
    let paths = [root.to_path_buf()];
    let folders = |_: &Path| true;
    let source_of = |path: &Path| (path == root).then_some(id).flatten();
    assert_eq!(
        drop::decide(&paths, &folders, &source_of),
        id.map_or(drop::Action::Nothing, drop::Action::Select)
    );
    let other = [PathBuf::from("/mnt/other")];
    assert_eq!(
        drop::decide(&other, &folders, &source_of),
        drop::Action::Offer(PathBuf::from("/mnt/other"))
    );
}

/// Records the formats it is asked to write.
#[derive(Default)]
struct Formats(Mutex<Vec<OutputFormat>>);

impl Rasteriser for Formats {
    fn render(
        &self,
        _source: &Path,
        _composition: &Composition,
        format: OutputFormat,
        _quality: Option<u8>,
    ) -> Result<Vec<u8>, RasterFailure> {
        if format == OutputFormat::Webp {
            return Err(RasterFailure::new("WebP is not written"));
        }
        if let Ok(mut asked) = self.0.lock() {
            asked.push(format);
        }
        Ok(b"turned".to_vec())
    }
}

#[test]
fn batch_on_a_webp_writes_a_png() {
    let dir = Scratch::new("batch-webp");
    let webp = dir.write("a.webp", b"webp");
    let png = dir.write("b.png", b"png");
    let formats = Arc::new(Formats::default());
    let tools = Tools {
        raster: formats.clone(),
        bin: Arc::new(Bag::default()),
    };
    let progress = run_job(
        &[webp.clone(), png],
        Op::TurnLeft,
        &tools,
        &|_| Some((4, 4)),
        &|_| {},
        &CancellationToken::new(),
    );
    assert_eq!((progress.done, progress.failed), (2, 0));
    let asked = formats
        .0
        .lock()
        .map(|asked| asked.clone())
        .unwrap_or_default();
    assert_eq!(asked, [OutputFormat::Png, OutputFormat::Png]);
    let copies: Vec<String> = std::fs::read_dir(dir.path())
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(
        copies
            .iter()
            .any(|name| name.starts_with('a') && name.ends_with(".png")),
        "{copies:?}"
    );
    assert!(webp.exists(), "a copy leaves the original");
}

#[test]
fn the_batch_bar_fades_in_over_the_gallery() {
    let mut app = app_with(both());
    app.library_mut().toggle(0);
    let view = view_of(&app, WIDE);
    let layer = view_node(&view, Key::named("fluorita-batch-layer"));
    assert!(layer.is_some_and(|layer| layer.fades_in));
}

fn view_node(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| view_node(child, key))
}
