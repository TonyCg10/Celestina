// language-contract: allow-non-english (tests cite the editor's copy)
//! The editor's tests: the stage and the window it opens in, its tools and
//! marks over a real small picture in a temp dir, the one walk the overlay and
//! the raster share, and a save through fake engine seams.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Instant,
};

use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_app_kit::window::{SecondWindowSpec, WindowId};
use celestina_core::CancellationToken;
use celestina_paint::{Rect, ShapePath, Theme};
use celestina_ui::{
    DrawShape, Key, KeyMods, ListKey, PointerButton, PointerEvent, PointerPhase, Tree, UiEvent,
    View,
};
use fluorita_core::{
    Annotation, EditCapabilities, EditDocument, EditLimits, Ink, MediaKind, OutputFormat,
    SaveChoice, Transform,
};
use fluorita_engine::{Bin, RasterFailure, Rasteriser};
use siderita_ops::OpError;

use crate::{
    desk::{Desk, Editors, Request},
    editor_copy as words,
    marks::{self, ImageToView, Overlay, Surface},
    raster,
    save::{self, Prepared, SaveJob, SaveSeams},
    test_support::{ok, Scratch},
    tools::{Control, Tool, SWATCHES},
    Ask, Editor,
};

/// Records what the editors ask of their windows.
#[derive(Default)]
struct Windows {
    opened: Vec<SecondWindowSpec>,
    raised: Vec<WindowId>,
    closed: Vec<WindowId>,
    focused: Vec<Key>,
    notices: Vec<String>,
}

impl Desk for Windows {
    fn open(&mut self, spec: SecondWindowSpec) -> WindowId {
        self.opened.push(spec);
        WindowId(self.opened.len() as u64)
    }
    fn raise(&mut self, id: WindowId) {
        self.raised.push(id);
    }
    fn close(&mut self, id: WindowId) {
        self.closed.push(id);
    }
    fn focus(&mut self, key: Key) {
        self.focused.push(key);
    }
    fn notice(&mut self, text: String, _error: bool) {
        self.notices.push(text);
    }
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

const WINDOW: (f32, f32) = (1280.0, 800.0);

fn surface_view(build: impl FnOnce(&ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: WINDOW,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), build)
}

/// An editor open on a 64×48 picture, its room measured by one view.
fn editor_on(dir: &Scratch) -> Editor {
    let path = picture(dir, "a.png", (64, 48));
    let mut editor = Editor::new(1, path.clone());
    editor.opened(Ok(prepared(&path)));
    surface_view(|cx| editor.view(cx));
    editor
}

fn pointer(phase: PointerPhase, pos: (f32, f32)) -> PointerEvent {
    PointerEvent {
        phase,
        pos,
        button: Some(PointerButton::Left),
        mods: KeyMods::default(),
        clicks: 1,
    }
}

fn at(editor: &Editor, x: f32, y: f32) -> (f32, f32) {
    let fitted = editor.fit();
    assert!(fitted.is_some(), "an open picture is fitted");
    fitted.map_or((x, y), |(_, map)| {
        map.point(fluorita_core::Point::new(x, y))
    })
}

fn drag(editor: &mut Editor, from: (f32, f32), to: (f32, f32)) {
    editor.pointer(&pointer(PointerPhase::Press, at(editor, from.0, from.1)));
    editor.pointer(&pointer(PointerPhase::Drag, at(editor, to.0, to.1)));
    editor.pointer(&pointer(PointerPhase::Release, at(editor, to.0, to.1)));
}

fn marks_of(editor: &Editor) -> Vec<Annotation> {
    editor
        .document()
        .map(|d| d.objects().iter().map(|(_, m)| m.clone()).collect())
        .unwrap_or_default()
}

#[test]
fn second_edit_request_raises() {
    let dir = Scratch::new("second");
    let path = picture(&dir, "a.png", (64, 48));
    let mut editors = Editors::default();
    let mut windows = Windows::default();
    assert!(matches!(
        editors.in_window(&path, &mut windows),
        Request::Opened { .. }
    ));
    assert_eq!(
        editors.in_window(&path, &mut windows),
        Request::Raised(WindowId(1))
    );
    assert_eq!(windows.opened.len(), 1);
    assert_eq!(windows.raised, vec![WindowId(1)]);
    assert_eq!(editors.len(), 1);
}

#[test]
fn saves_are_off_until_a_change() {
    let dir = Scratch::new("saves");
    let mut editor = editor_on(&dir);
    assert!(!editor.saves_enabled());
    assert_eq!(
        editor.press(Control::SaveBoth),
        vec![Ask::Notice(words::NOTHING_TO_SAVE.to_owned())]
    );
    editor.press(Control::TurnRight);
    assert!(editor.saves_enabled());
    editor.press(Control::Undo);
    assert!(!editor.saves_enabled());
    editor.press(Control::Redo);
    // A save under way turns them off again.
    assert_eq!(
        editor.press(Control::SaveBoth),
        vec![Ask::Save(SaveChoice::Copy)]
    );
    assert!(!editor.saves_enabled());
}

#[test]
fn crop_drag_shows_size_and_dims_outside() {
    let dir = Scratch::new("crop");
    let mut editor = editor_on(&dir);
    editor.press(Control::Tool(Tool::Crop));
    editor.pointer(&pointer(PointerPhase::Press, at(&editor, 8.0, 6.0)));
    editor.pointer(&pointer(PointerPhase::Drag, at(&editor, 40.0, 30.0)));
    let caption = editor.caption().unwrap_or_default();
    assert_eq!(caption, words::crop_caption(32, 24));
    // Four dim bands outside the frame, at the crop's dim.
    let overlay = editor.overlay();
    let dim = overlay
        .parts
        .iter()
        .filter(|part| matches!(part.shape, DrawShape::Fill { .. }))
        .count();
    assert!(dim >= 4, "{dim} bands");
    editor.pointer(&pointer(PointerPhase::Release, at(&editor, 40.0, 30.0)));
    assert_eq!(editor.canvas(), Some((32, 24)));
    assert!(matches!(
        editor.document().map(|d| d.composition().transforms),
        Some(ref t) if matches!(t.as_slice(), [Transform::Crop(_)])
    ));
}

#[test]
fn escape_cancels_the_crop() {
    let dir = Scratch::new("esc");
    let mut editor = editor_on(&dir);
    editor.press(Control::Tool(Tool::Crop));
    editor.pointer(&pointer(PointerPhase::Press, at(&editor, 8.0, 6.0)));
    editor.pointer(&pointer(PointerPhase::Drag, at(&editor, 40.0, 30.0)));
    assert!(editor.crop_area().is_some());
    editor.escape();
    assert!(editor.crop_area().is_none());
    assert_eq!(editor.canvas(), Some((64, 48)));
    assert!(!editor.is_edited());
    // The tool is still on until the next Escape.
    assert_eq!(editor.tool(), Tool::Crop);
    editor.escape();
    assert_eq!(editor.tool(), Tool::None);
}

#[test]
fn a_selected_mark_moves_by_drag_and_arrows() {
    let dir = Scratch::new("move");
    let mut editor = editor_on(&dir);
    editor.press(Control::Tool(Tool::Rectangle));
    drag(&mut editor, (10.0, 10.0), (30.0, 25.0));
    assert!(editor.selected().is_some());
    let first = marks_of(&editor);
    assert_eq!(first.len(), 1);
    // Off the tool, a press on the mark picks it and a drag moves it.
    editor.press(Control::Tool(Tool::Rectangle));
    assert_eq!(editor.tool(), Tool::None);
    drag(&mut editor, (20.0, 17.0), (25.0, 20.0));
    let moved = marks_of(&editor);
    assert_ne!(moved, first);
    assert_eq!(moved.len(), 1);
    // One undo step puts it back.
    editor.press(Control::Undo);
    assert_eq!(marks_of(&editor), first);
    editor.press(Control::Redo);
    // History leaves nothing selected: a press on the mark picks it again.
    assert_eq!(editor.selected(), None);
    drag(&mut editor, (22.0, 19.0), (22.0, 19.0));
    assert!(editor.selected().is_some());
    editor.key(ListKey::Right, KeyMods::default());
    let by_one = marks_of(&editor);
    editor.key(
        ListKey::Right,
        KeyMods {
            shift: true,
            ctrl: false,
        },
    );
    let by_ten = marks_of(&editor);
    let x = |marks: &[Annotation]| marks::bounds(&marks[0]).origin.x;
    assert!((x(&by_ten) - x(&by_one) - 10.0).abs() < 1e-3);
    assert!((x(&by_one) - x(&moved) - 1.0).abs() < 1e-3);
    editor.key(ListKey::Delete, KeyMods::default());
    assert!(marks_of(&editor).is_empty());
}

#[test]
fn black_swatch_is_the_sixth_ink() {
    assert_eq!(SWATCHES.len(), 6);
    assert_eq!(SWATCHES[5].ink, Ink::new(0x10, 0x11, 0x15, 255));
    let dir = Scratch::new("ink");
    let mut editor = editor_on(&dir);
    editor.press(Control::Ink(5));
    editor.press(Control::Tool(Tool::Line));
    drag(&mut editor, (5.0, 5.0), (40.0, 30.0));
    let ink = marks_of(&editor).iter().find_map(|mark| match mark {
        Annotation::Line { ink, .. } => Some(*ink),
        _ => None,
    });
    assert_eq!(ink, Some(SWATCHES[5].ink));
}

#[test]
fn text_dialog_places_text() {
    let dir = Scratch::new("text");
    let mut editor = editor_on(&dir);
    editor.press(Control::Tool(Tool::Text));
    editor.pointer(&pointer(PointerPhase::Press, at(&editor, 4.0, 4.0)));
    editor.pointer(&pointer(PointerPhase::Drag, at(&editor, 50.0, 20.0)));
    let asks = editor.pointer(&pointer(PointerPhase::Release, at(&editor, 50.0, 20.0)));
    assert_eq!(asks, vec![Ask::FocusText]);
    assert!(editor.text_asked().is_some());
    let modal = RefCell::new(None);
    surface_view(|cx| {
        *modal.borrow_mut() = editor.modal(cx);
        editor.view(cx)
    });
    assert!(modal.borrow().is_some(), "the text dialog shows");
    editor.place_text("Hola");
    assert!(editor.text_asked().is_none());
    let texts: Vec<_> = marks_of(&editor)
        .into_iter()
        .filter_map(|m| match m {
            Annotation::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(texts, vec!["Hola".to_owned()]);
    assert!(editor.selected().is_some());
}

/// Logs what a walk draws, one entry per call.
#[derive(Default)]
struct Recorder(RefCell<Vec<String>>);

impl Surface for Recorder {
    fn fill_rect(&mut self, rect: Rect, _ink: Ink) {
        self.0
            .borrow_mut()
            .push(format!("fill {:?}", (rect.x, rect.y, rect.w, rect.h)));
    }
    fn fill_path(&mut self, _path: &ShapePath, _ink: Ink) {
        self.0.borrow_mut().push("area".to_owned());
    }
    fn stroke_path(&mut self, _path: &ShapePath, width: f32, _ink: Ink) {
        self.0.borrow_mut().push(format!("line {width}"));
    }
    fn redact(&mut self, rect: Rect) {
        self.0
            .borrow_mut()
            .push(format!("redact {:?}", (rect.x, rect.y, rect.w, rect.h)));
    }
    fn text(&mut self, words: &str, rect: Rect, size: f32, _ink: Ink, quarters: u8) {
        self.0.borrow_mut().push(format!(
            "text {words} {size} {:?} q{quarters}",
            (rect.x, rect.y, rect.w, rect.h)
        ));
    }
}

#[test]
fn overlay_and_raster_share_the_walk() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Scratch::new("walk");
    let mut editor = editor_on(&dir);
    for (tool, from, to) in [
        (Tool::Rectangle, (5.0, 5.0), (25.0, 20.0)),
        (Tool::Arrow, (30.0, 30.0), (55.0, 40.0)),
        (Tool::Redact, (2.0, 30.0), (20.0, 44.0)),
    ] {
        editor.press(Control::Tool(tool));
        drag(&mut editor, from, to);
    }
    let composition = editor.document().map(|d| d.composition());
    let composition = composition.ok_or("the editor holds a document")?;
    assert_eq!(composition.objects.len(), 3);
    let mut raster_log = Recorder::default();
    raster::paint(&mut raster_log, &composition);
    let mut overlay = Overlay::default();
    marks::draw_composition(&mut overlay, &composition, ImageToView::IDENTITY);
    let raster_calls = raster_log.0.borrow().len();
    assert!(raster_calls > 0);
    // Every call of the raster's walk is a part or a word of the overlay's.
    assert_eq!(overlay.parts.len() + overlay.words.len(), raster_calls);
    // And a view scale only moves where the same calls land.
    let mut scaled = Recorder::default();
    marks::draw_composition(
        &mut scaled,
        &composition,
        ImageToView {
            origin: (10.0, 20.0),
            scale: 2.0,
        },
    );
    assert_eq!(scaled.0.borrow().len(), raster_calls);
    assert_ne!(*scaled.0.borrow(), *raster_log.0.borrow());
    Ok(())
}

#[test]
fn escape_keeps_the_edit_window() {
    let dir = Scratch::new("keep");
    let path = picture(&dir, "a.png", (64, 48));
    let mut editors = Editors::default();
    let mut windows = Windows::default();
    let Request::Opened { id, .. } = editors.in_window(&path, &mut windows) else {
        unreachable!("the window opens");
    };
    editors.opened(id, Ok(prepared(&path)), &mut windows);
    let window = WindowId(1);
    // Nothing changed: the window may close.
    assert!(editors.close_requested(window, &mut windows));
    editors.event(
        Some(window),
        UiEvent::Click(Control::TurnLeft.key()),
        None,
        &mut windows,
    );
    // A change: the question shows and the window stays.
    assert!(!editors.close_requested(window, &mut windows));
    assert!(editors.get(Some(window)).is_some_and(Editor::is_leaving));
    // Escape (the modal's dismissal) cancels the question only.
    editors.dismissed(Some(window), &mut windows);
    assert!(editors.get(Some(window)).is_some_and(|e| !e.is_leaving()));
    assert!(windows.closed.is_empty());
    assert_eq!(editors.len(), 1);
}

struct Sink(Mutex<Vec<PathBuf>>);

impl Bin for Sink {
    fn send(&self, path: &Path, _: &CancellationToken) -> Result<PathBuf, OpError> {
        if let Ok(mut sent) = self.0.lock() {
            sent.push(path.to_path_buf());
        }
        Ok(path.to_path_buf())
    }
}

struct Flat;

impl Rasteriser for Flat {
    fn render(
        &self,
        _: &Path,
        _: &fluorita_core::Composition,
        _: OutputFormat,
        _: Option<u8>,
    ) -> Result<Vec<u8>, RasterFailure> {
        Ok(b"edited".to_vec())
    }
}

#[test]
fn save_both_adopts_into_history() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Scratch::new("adopt");
    let path = picture(&dir, "a.png", (64, 48));
    let store = dir.path().join("recipes.json");
    let mut prepared = prepared(&path);
    let caps = prepared.capabilities;
    ok(prepared
        .document
        .transform(Transform::Rotate(fluorita_core::Quarter::Clockwise), &caps));
    let document = prepared.document.clone();
    let Some(job) = SaveJob::new(&prepared, document, SaveChoice::Copy) else {
        unreachable!("a PNG has an output format");
    };
    let adopted = RefCell::new(Vec::new());
    let sink = Sink(Mutex::default());
    let adopt = |written: &Path| adopted.borrow_mut().push(written.to_path_buf());
    let seams = SaveSeams {
        bin: &sink,
        store: Some(&store),
        adopt: &adopt,
    };
    let report = save::land(&job, &seams, &Flat, &CancellationToken::new());
    let written = report
        .outcome
        .as_ref()
        .ok()
        .map(|saved| saved.written.clone());
    let written = written.ok_or("the copy is written")?;
    assert_ne!(written, path);
    assert_eq!(*adopted.borrow(), vec![written]);
    // A copy leaves the original where it is.
    assert!(sink.0.lock().map(|sent| sent.is_empty()).unwrap_or(false));
    assert!(path.exists());
    Ok(())
}

#[test]
fn format_change_says_png() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Scratch::new("format");
    let path = dir.path().join("loop.gif");
    let mut gif = Vec::new();
    ok(image::RgbaImage::new(8, 8)
        .write_to(&mut std::io::Cursor::new(&mut gif), image::ImageFormat::Png));
    // The container is named by the file's extension, whatever its bytes.
    let _ = std::fs::write(&path, &gif);
    let caps = EditCapabilities::of(MediaKind::Image, &path);
    assert!(caps.changes_container());
    let document = EditDocument::new(
        fluorita_core::Canvas::new(8, 8).ok_or("a canvas")?,
        EditLimits::new(1 << 20),
    );
    let mut editor = Editor::new(1, path.clone());
    editor.opened(Ok(Prepared {
        source: path,
        target: None,
        document,
        capabilities: caps,
    }));
    assert_eq!(editor.caption().as_deref(), Some("Se guardará como PNG"));
    // A PNG says nothing.
    let png = picture(&dir, "a.png", (8, 8));
    let mut plain = Editor::new(2, png.clone());
    plain.opened(Ok(prepared(&png)));
    assert_eq!(plain.caption(), None);
    Ok(())
}

#[test]
fn rotated_text_follows_quarters() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Scratch::new("rotext");
    let mut editor = editor_on(&dir);
    editor.press(Control::Tool(Tool::Text));
    drag(&mut editor, (4.0, 4.0), (44.0, 24.0));
    editor.place_text("Hola");
    editor.press(Control::TurnRight);
    let composition = editor
        .document()
        .map(|d| d.composition())
        .ok_or("a document")?;
    let Some(Annotation::Text { area, quarters, .. }) = composition.objects.first().cloned() else {
        unreachable!("one text mark");
    };
    assert_eq!(quarters, 1);
    let mut rec = Recorder::default();
    marks::draw_composition(&mut rec, &composition, ImageToView::IDENTITY);
    // Laid out in the box turned back (sides swapped, same centre), turned once.
    let (cx, cy) = (
        area.origin.x + area.width / 2.0,
        area.origin.y + area.height / 2.0,
    );
    let local = (
        cx - area.height / 2.0,
        cy - area.width / 2.0,
        area.height,
        area.width,
    );
    let log = rec.0.borrow();
    let line = log
        .iter()
        .find(|l| l.starts_with("text Hola"))
        .ok_or("the word is drawn")?;
    assert!(line.ends_with(&format!("{local:?} q1")), "{line}");
    Ok(())
}

struct NoMarks;

impl raster::Marks for NoMarks {
    fn draw(
        &self,
        _size: (u32, u32),
        _composition: &fluorita_core::Composition,
    ) -> Result<celestina_paint::Rgba8Image, String> {
        Err("no marks".to_owned())
    }
}

/// The save reads the base at its own size: a picture over an 8K output's
/// area (33.2 MP) is read and written whole, never fitted.
#[test]
fn the_raster_reads_a_picture_over_the_output_buffer_bound() {
    let dir = Scratch::new("raster-big");
    let path = dir.path().join("big.png");
    ok(image::GrayImage::new(6_000, 5_600).save(&path));
    let canvas = fluorita_core::Canvas::new(6_000, 5_600);
    assert!(canvas.is_some());
    let Some(canvas) = canvas else { return };
    let composition = fluorita_core::Composition {
        canvas,
        transforms: Vec::new(),
        objects: Vec::new(),
    };
    let rasteriser = raster::Raster::new(std::sync::Arc::new(NoMarks));
    let bytes = ok(rasteriser.render(&path, &composition, OutputFormat::Png, None));
    let written = bytes.and_then(|bytes| ok(image::load_from_memory(&bytes)));
    assert_eq!(
        written.map(|picture| (picture.width(), picture.height())),
        Some((6_000, 5_600))
    );
}

/// A WebP leaves as a PNG, which the suite can open again, and says so.
#[test]
fn a_webp_is_saved_as_a_png() {
    let dir = Scratch::new("raster-webp");
    let path = dir.path().join("a.webp");
    ok(std::fs::write(&path, b"RIFF....WEBPVP8 "));
    let caps = EditCapabilities::of(MediaKind::Image, &path);
    assert_eq!(save::output_of(&caps), Some(OutputFormat::Png));
    assert!(save::changes_container(&caps));
    let jpg = EditCapabilities::of(MediaKind::Image, &dir.path().join("a.jpg"));
    assert_eq!(save::output_of(&jpg), Some(OutputFormat::Jpeg));
    assert!(!save::changes_container(&jpg));
}

#[test]
fn a_turn_puts_up_a_new_picture_node() {
    use celestina_app_kit::image::ImageHandle;
    use celestina_paint::PixmapId;
    let dir = Scratch::new("anim-picture");
    let path = picture(&dir, "a.png", (64, 48));
    let mut editor = Editor::new(1, path.clone());
    let asks = editor.opened(Ok(prepared(&path)));
    let ticket = asks.iter().find_map(|ask| match ask {
        Ask::Decode { ticket, .. } => Some(*ticket),
        _ => None,
    });
    let decoded = celestina_image::Decoded {
        rgba: vec![0; 64 * 48 * 4],
        width: 64,
        height: 48,
        source_px: (64, 48),
    };
    editor.decoded(ticket.unwrap_or_default(), Ok(decoded));
    let mut next = 1;
    let mut up = |_: &[u8], size: (u32, u32)| {
        next += 1;
        Some(ImageHandle {
            id: PixmapId(next),
            size,
        })
    };
    editor.upload(&mut up);
    surface_view(|cx| editor.view(cx));
    let first = surface_view(|cx| editor.view(cx));
    editor.press(Control::TurnRight);
    editor.upload(&mut up);
    let second = surface_view(|cx| editor.view(cx));
    let picture_keys = |view: &View| {
        let mut keys = Vec::new();
        collect_keys(view, &mut keys);
        keys.into_iter()
            .filter(|key| (1..4).any(|n| *key == Key::indexed("fluorita-edit-picture", n)))
            .collect::<Vec<_>>()
    };
    let (before, after) = (picture_keys(&first), picture_keys(&second));
    assert_eq!(before.len(), 1);
    assert_eq!(after.len(), 1);
    assert_ne!(
        before, after,
        "a turn is another picture, so it swaps with a fade"
    );
}

fn collect_keys(view: &View, out: &mut Vec<Key>) {
    out.push(view.key);
    for child in &view.children {
        collect_keys(child, out);
    }
}
