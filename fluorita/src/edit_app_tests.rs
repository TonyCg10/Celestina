// language-contract: allow-non-english (tests cite the editor's copy)
//! The editor's tests that need the application: its stage and window, and
//! the edit request of a second launch.

use std::path::{Path, PathBuf};

use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_app_kit::window::{SecondWindowSpec, WindowId, WindowInput};
use celestina_paint::Theme;
use celestina_ui::{Key, Tree, View};
use fluorita_core::{EditCapabilities, EditDocument, EditLimits, MediaKind};

use crate::{
    app::Fluorita,
    edit::{
        desk::{Desk, Work},
        save::{self, Prepared},
        tools, Editor,
    },
    stage::Verb,
    test_support::{ok, Scratch},
};

/// Records what the editors ask of their windows.
#[derive(Default)]
struct Windows {
    opened: Vec<SecondWindowSpec>,
}

impl Desk for Windows {
    fn open(&mut self, spec: SecondWindowSpec) -> WindowId {
        self.opened.push(spec);
        WindowId(self.opened.len() as u64)
    }
    fn raise(&mut self, _id: WindowId) {}
    fn close(&mut self, _id: WindowId) {}
    fn focus(&mut self, _key: Key) {}
    fn notice(&mut self, _text: String, _error: bool) {}
    fn start_drag(&mut self, _key: Key, _bytes: Vec<u8>) -> bool {
        true
    }
}

fn picture(dir: &Scratch, name: &str, size: (u32, u32)) -> PathBuf {
    let path = dir.path().join(name);
    ok(image::RgbaImage::new(size.0, size.1).save(&path));
    path
}

fn prepared(path: &Path) -> Prepared {
    let caps = EditCapabilities::of(MediaKind::Image, path);
    ok(save::prepare(path, caps, None)).unwrap_or_else(unreachable_prepared)
}

fn unreachable_prepared() -> Prepared {
    Prepared {
        source: PathBuf::new(),
        target: None,
        document: EditDocument::new(
            fluorita_core::Canvas::new(1, 1).unwrap_or_else(unreachable_canvas),
            EditLimits::new(1 << 20),
        ),
        capabilities: EditCapabilities::of(MediaKind::Image, Path::new("x.png")),
    }
}

fn unreachable_canvas() -> fluorita_core::Canvas {
    // `Canvas::new(1, 1)` is always some; this only satisfies the type.
    fluorita_core::Canvas::new(2, 2).unwrap_or_else(unreachable_canvas)
}

fn surface_view(build: impl FnOnce(&ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (1280.0, 800.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, std::time::Instant::now(), build)
}

#[test]
fn edit_from_library_fills_the_stage() {
    let dir = Scratch::new("stage");
    let path = picture(&dir, "a.png", (64, 48));
    let mut app = Fluorita::default();
    app.ask_verb(Verb::Edit(path.clone()));
    let editor = app.editors().main();
    assert_eq!(editor.map(Editor::path), Some(path.as_path()));
    let id = editor.map_or(0, Editor::id);
    app.editors_mut()
        .opened(id, Ok(prepared(&path)), &mut Windows::default());
    // The view is the editor's: its room is on screen, and it is no window.
    let view = surface_view(|cx| celestina_app::App::view(&app, cx));
    assert!(
        format!("{view:?}").contains("PointerArea"),
        "the room is on the stage"
    );
    assert!(app
        .editors_mut()
        .take_work()
        .iter()
        .any(|w| matches!(w, Work::Prepare { .. })));
    // A video's trim is not this page's: it has its own (see `trim_tests`).
    let film = dir.write("b.mp4", b"x");
    app.ask_verb(Verb::Edit(film));
    assert_eq!(app.take_stage_verb(), None);
}

#[test]
fn edit_flag_opens_a_floating_window() {
    let dir = Scratch::new("flag");
    let path = picture(&dir, "a.png", (64, 48));
    let mut app = Fluorita::new(Vec::new(), Some(path.clone()));
    assert!(app.starts_hidden(), "the library stays hidden with --edit");
    let mut windows = Windows::default();
    app.edit_files(&[path], &mut windows);
    let [spec] = windows.opened.as_slice() else {
        unreachable!("one window opens");
    };
    assert_eq!(spec.title, "Editar — a.png");
    assert_eq!(spec.input, WindowInput::Controls);
    assert_eq!(spec.size.1, 800);
    let least = (tools::capsule_width() + 32.0).ceil() as u32;
    assert_eq!(spec.min_size, Some((least, 360)));
    assert!(spec.size.0 >= least);
}

/// A film's trim opened with `--edit` once left the process running with no
/// window after it closed.
#[test]
fn closing_the_last_trim_or_editor_of_a_hidden_app_ends_it() {
    let dir = Scratch::new("ends");
    let film = dir.write("b.mp4", b"x");
    let mut app = Fluorita::new(Vec::new(), Some(film.clone()));
    let mut windows = Windows::default();
    app.edit_files(std::slice::from_ref(&film), &mut windows);
    assert!(!app.ends_after(false), "the trim is open");
    app.trims_mut().window_closed(WindowId(1));
    let closed = app.trims_mut().take_closed();
    assert!(app.ends_after(closed));

    let photo = picture(&dir, "a.png", (4, 4));
    app.edit_files(&[film, photo], &mut windows);
    app.trims_mut().window_closed(WindowId(2));
    let closed = app.trims_mut().take_closed();
    assert!(!app.ends_after(closed), "the photo is still open");
    app.editors_mut().window_closed(WindowId(3));
    assert!(app.ends_after(false));
}

#[test]
fn the_edit_request_names_a_regular_file() {
    let dir = Scratch::new("target");
    let file = picture(&dir, "a.png", (4, 4));
    let key = celestina_core::pathkey::encode(&file);
    assert_eq!(crate::activation::edit_target(&key).ok(), Some(file));
    assert!(crate::activation::edit_target(&celestina_core::pathkey::encode(dir.path())).is_err());
    assert!(crate::activation::edit_target("not a key").is_err());
    // An owner that serves nothing yet is asked again, then the last answer stands.
    let calls = std::cell::Cell::new(0);
    let result =
        crate::activation::retry_edit(Path::new("/a.png"), 3, std::time::Duration::ZERO, |_| {
            calls.set(calls.get() + 1);
            Ok(calls.get() == 3)
        });
    assert!(result.is_ok());
    assert_eq!(calls.get(), 3);
}

#[test]
fn an_early_edit_request_is_kept() {
    use celestina_core::activation::Activatable;
    let inbox = crate::activation::EditInbox::new();
    let early = PathBuf::from("/tmp/early.png");
    // Asked after the name is claimed, before the loop runs.
    Activatable::open(&inbox, vec![early.clone()]);
    let (tx, rx) = std::sync::mpsc::channel();
    let send = tx.clone();
    inbox.connect(move |message| {
        let _ = send.send(message);
    });
    assert!(matches!(rx.try_recv(), Ok(crate::app::Message::Edit(p)) if p == vec![early.clone()]));
    // Later ones go straight out.
    Activatable::open(&inbox, vec![PathBuf::from("/tmp/late.png")]);
    assert!(matches!(rx.try_recv(), Ok(crate::app::Message::Edit(_))));
    assert!(rx.try_recv().is_err());
}
