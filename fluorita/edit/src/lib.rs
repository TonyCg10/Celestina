//! The image editor: one picture opened for editing, in the library window's
//! stage or in a window of its own. This file is the model and its views; the
//! marks, the tools, the crop, the save and the raster are in `edit/`.
//!
//! Marks and crops are in image px; the pointer area is the room the picture
//! is fitted in, and one [`ImageToView`] maps between the two.

use std::{cell::Cell, path::PathBuf};

use celestina_app::{
    controls::{
        button, button_with_icon, icon_button, spinner, text_field, ButtonKind, ImageHandle, Label,
    },
    ViewCx,
};
use celestina_core::CancellationToken;
use celestina_image::Decoded;
use celestina_paint::{Rect, Role, TextStyle, Weight};
use celestina_tokens::generated::{border, radius, size, spacing};
use celestina_ui::{
    view, ButtonMask, CursorShape, DrawPart, DrawShape, FieldId, Ink as Wash, Key, KeyMods,
    ListKey, PointerEvent, PointerPhase, PointerSpec, View,
};
use fluorita_core::{
    Annotation, Area, EditClass, EditRejected, ObjectId, Point, SaveChoice, Transform,
};
use taffy::{AlignItems, JustifyContent};

use crate::editor_copy as words;
use celestina_app_kit::media::ZoomState;

pub mod crop;
pub mod desk;
pub mod editor_copy;
pub mod image;
pub mod marks;
pub mod raster;
pub mod recipes;
pub mod save;
pub mod toolbox;
pub mod tools;
pub mod work;

#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod test_support;

use marks::{Overlay, Surface};
use save::{Prepared, SaveJob, SaveReport};
use tools::{Control, Look, Tool};

/// The window's size when it opens, and its least height. Token candidates.
pub const OPEN_SIZE: (u32, u32) = (1280, 800);
pub const MIN_HEIGHT: u32 = 360;
/// The room: 16 at the sides, the bar above it and 84 for the capsule and the
/// caption under it.
const SIDE: f32 = spacing::LG;
const BOTTOM: f32 = 84.0;
const CAPTION_HEIGHT: f32 = 24.0;
/// The bar's edge and the gap between its pieces.
const BAR_GAP: f32 = 8.0;
/// The preview's decode is fitted into this: the saved picture is drawn at
/// full size from the file, so only the screen's copy is bounded.
pub const PREVIEW_PX: (u32, u32) = (2560, 1600);
/// The saved result is shown this share of the window's width. Token
/// candidate.
const PAGE_SHARE: f32 = 0.6;
/// A pointer sample of a stroke is kept when it moved this far, view px.
const STROKE_STEP: f32 = 2.0;
/// An arrow key moves a mark by one image px, Shift by ten.
const NUDGE: f32 = 1.0;
const NUDGE_SHIFT: f32 = 10.0;
/// The text field's id in the window's tree.
pub const TEXT_FIELD: FieldId = FieldId(0xF1_0100);

pub fn room_key() -> Key {
    Key::named("fluorita-edit-room")
}

fn result_key() -> Key {
    Key::named("fluorita-edit-result")
}

fn text_field_key() -> Key {
    Key::named("fluorita-edit-text")
}

/// What the editor asks of the window around it.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Write the edit, on a worker.
    Save(SaveChoice),
    /// Close this editor (and its window).
    Close,
    Notice(String),
    /// Decode `path` for the preview (`ticket` answers it).
    Decode {
        ticket: u64,
        path: PathBuf,
    },
    /// Open `path` again from the start (the saved copy).
    Reopen(PathBuf),
    /// The text field takes the focus.
    FocusText,
    /// The picture's room takes the focus.
    FocusRoom,
}

/// What a drag on the room is doing.
#[derive(Clone, Debug, PartialEq)]
enum Drag {
    Draw {
        start: Point,
        end: Point,
        trail: Vec<Point>,
    },
    Move {
        id: ObjectId,
        from: Point,
        original: Annotation,
        by: (f32, f32),
    },
    Pan,
}

/// The decoded picture for the screen and what has gone up of it.
#[derive(Default)]
struct Picture {
    base: Option<Decoded>,
    /// The transforms the uploaded copy has applied.
    shown_for: Option<Vec<Transform>>,
    shown: Option<ImageHandle>,
    /// How many times the preview was put up: a new one is a new node, so
    /// a turn or a flip swaps the picture with a fade.
    version: u64,
    stale: Vec<ImageHandle>,
    /// The picture asked for, to tell an answer that is late.
    ticket: u64,
}

/// The page that follows a save.
struct Page {
    written: PathBuf,
}

/// One picture being edited.
pub struct Editor {
    id: u64,
    path: PathBuf,
    name: String,
    prepared: Option<Prepared>,
    failure: Option<String>,
    tool: Tool,
    ink: usize,
    selected: Option<ObjectId>,
    zoom: ZoomState,
    drag: Option<Drag>,
    ask_text: Option<Area>,
    leaving: bool,
    saving: bool,
    page: Option<Page>,
    pic: Picture,
    cancel: CancellationToken,
    /// The room's size at the last view, which the pointer maths use.
    room: Cell<(f32, f32)>,
}

impl Editor {
    pub fn new(id: u64, path: PathBuf) -> Editor {
        let name = fluorita_core::displayed_name(&path);
        Editor {
            id,
            path,
            name,
            prepared: None,
            failure: None,
            tool: Tool::None,
            ink: 0,
            selected: None,
            zoom: ZoomState::default(),
            drag: None,
            ask_text: None,
            leaving: false,
            saving: false,
            page: None,
            pic: Picture::default(),
            cancel: CancellationToken::new(),
            room: Cell::new((0.0, 0.0)),
        }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn selected(&self) -> Option<ObjectId> {
        self.selected
    }

    pub fn is_saving(&self) -> bool {
        self.saving
    }

    pub fn is_open(&self) -> bool {
        self.prepared.is_some()
    }

    pub fn is_saved(&self) -> bool {
        self.page.is_some()
    }

    pub fn text_asked(&self) -> Option<Area> {
        self.ask_text
    }

    pub fn is_leaving(&self) -> bool {
        self.leaving
    }

    pub fn cancellation(&self) -> &CancellationToken {
        &self.cancel
    }

    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    pub fn document(&self) -> Option<&fluorita_core::EditDocument> {
        self.prepared.as_ref().map(|p| &p.document)
    }

    /// The measurement landed.
    pub fn opened(&mut self, result: Result<Prepared, String>) -> Vec<Ask> {
        match result {
            Ok(prepared) => {
                let source = prepared.source.clone();
                self.prepared = Some(prepared);
                self.failure = None;
                self.pic.ticket += 1;
                vec![
                    Ask::Decode {
                        ticket: self.pic.ticket,
                        path: source,
                    },
                    Ask::FocusRoom,
                ]
            }
            Err(message) => {
                self.failure = Some(message);
                Vec::new()
            }
        }
    }

    /// A decode landed: the preview's base, or the saved page's picture.
    pub fn decoded(&mut self, ticket: u64, result: Result<Decoded, String>) -> Vec<Ask> {
        if ticket != self.pic.ticket {
            return Vec::new();
        }
        match result {
            Ok(picture) => {
                self.pic.base = Some(picture);
                self.pic.shown_for = None;
                Vec::new()
            }
            Err(message) => vec![Ask::Notice(message)],
        }
    }

    /// The transforms the picture on screen shows: the document's, none on
    /// the saved page.
    fn shown_transforms(&self) -> Vec<Transform> {
        self.document()
            .map(|document| document.composition().transforms)
            .unwrap_or_default()
    }

    /// Puts the preview up when it is stale, answering the handles to free.
    pub fn upload(
        &mut self,
        mut up: impl FnMut(&[u8], (u32, u32)) -> Option<ImageHandle>,
    ) -> Vec<ImageHandle> {
        let transforms = self.shown_transforms();
        let stale = self.pic.shown_for.as_ref() != Some(&transforms);
        if stale {
            if let Some(base) = &self.pic.base {
                if let Some(shown) = self.pic.shown.take() {
                    self.pic.stale.push(shown);
                }
                let scale = self
                    .document()
                    .map_or(1.0, |d| base.width as f32 / d.base().width() as f32);
                let image =
                    ::image::RgbaImage::from_raw(base.width, base.height, base.rgba.clone());
                self.pic.shown = image.and_then(|image| {
                    let turned = raster::apply(image, &transforms, scale);
                    let size = turned.dimensions();
                    up(turned.as_raw(), size)
                });
                self.pic.shown_for = Some(transforms);
                self.pic.version += 1;
            }
        }
        std::mem::take(&mut self.pic.stale)
    }

    /// Every handle the editor holds, for the end of it.
    pub fn into_handles(mut self) -> Vec<ImageHandle> {
        let mut handles = std::mem::take(&mut self.pic.stale);
        handles.extend(self.pic.shown.take());
        handles
    }

    // The document's state.

    pub fn is_edited(&self) -> bool {
        self.document().is_some_and(|d| d.is_edited())
    }

    /// Whether the save verbs are on: a change, and no save under way.
    pub fn saves_enabled(&self) -> bool {
        self.is_edited() && !self.saving
    }

    pub fn class(&self) -> EditClass {
        match (self.document(), self.prepared.as_ref()) {
            (Some(document), Some(prepared)) => document.class(&prepared.capabilities),
            _ => EditClass::Raster,
        }
    }

    /// The canvas the edit produces, px.
    pub fn canvas(&self) -> Option<(u32, u32)> {
        self.document()
            .map(|d| (d.canvas().width(), d.canvas().height()))
    }

    /// The words under the picture: a crop's size, or what saving changes.
    pub fn caption(&self) -> Option<String> {
        if let Some(frame) = self.crop_area() {
            return Some(words::crop_caption(
                frame.width.round() as u32,
                frame.height.round() as u32,
            ));
        }
        self.prepared
            .as_ref()
            .filter(|p| save::changes_container(&p.capabilities))
            .and_then(|p| save::output_of(&p.capabilities))
            .map(|format| words::container_change(format.extension()))
    }

    /// The crop being dragged.
    pub fn crop_area(&self) -> Option<Area> {
        match (&self.drag, self.tool) {
            (Some(Drag::Draw { start, end, .. }), Tool::Crop) => {
                Some(tools::area_between(*start, *end))
            }
            _ => None,
        }
    }

    /// The marks as drawn now: the one being moved is where the pointer holds it.
    fn marks_shown(&self) -> Vec<(ObjectId, Annotation)> {
        let Some(document) = self.document() else {
            return Vec::new();
        };
        let mut marks: Vec<_> = document.objects().to_vec();
        if let Some(Drag::Move {
            id, original, by, ..
        }) = &self.drag
        {
            if let Some(at) = marks.iter().position(|(mark, _)| mark == id) {
                marks[at].1 = marks::shifted(original, by.0, by.1);
            }
        }
        marks
    }

    // Geometry.

    /// Where the picture is in the room (room px), and the image→room map.
    pub fn fit(&self) -> Option<(Rect, marks::ImageToView)> {
        let (w, h) = self.canvas()?;
        let room = self.room.get();
        let rect = self.zoom.transform(room, (w as f32, h as f32));
        let scale = rect.w / w as f32;
        Some((
            rect,
            marks::ImageToView {
                origin: (rect.x, rect.y),
                scale,
            },
        ))
    }

    fn to_canvas(&self, at: (f32, f32)) -> Option<Point> {
        let (_, map) = self.fit()?;
        let (w, h) = self.canvas()?;
        let p = map.back(at);
        Some(Point::new(
            p.x.clamp(0.0, w as f32),
            p.y.clamp(0.0, h as f32),
        ))
    }

    // Events.

    /// A press of a control of the bar, the capsule or a page.
    pub fn press(&mut self, control: Control) -> Vec<Ask> {
        if self.saving {
            return Vec::new();
        }
        match control {
            Control::TurnLeft => {
                self.transform(Transform::Rotate(fluorita_core::Quarter::CounterClockwise))
            }
            Control::TurnRight => {
                self.transform(Transform::Rotate(fluorita_core::Quarter::Clockwise))
            }
            Control::FlipHorizontal => {
                self.transform(Transform::Flip(fluorita_core::Axis::Horizontal))
            }
            Control::FlipVertical => self.transform(Transform::Flip(fluorita_core::Axis::Vertical)),
            Control::Tool(tool) => {
                self.tool = if self.tool == tool { Tool::None } else { tool };
                self.selected = None;
                self.drag = None;
                Vec::new()
            }
            Control::Zoom => {
                if let Some((w, h)) = self.canvas() {
                    let room = self.room.get();
                    let centre = (room.0 / 2.0, room.1 / 2.0);
                    self.zoom.toggle(centre, room, (w as f32, h as f32));
                }
                Vec::new()
            }
            Control::Ink(at) => {
                self.ink = at.min(tools::SWATCHES.len() - 1);
                Vec::new()
            }
            Control::Undo => self.history(true),
            Control::Redo => self.history(false),
            Control::SaveEdited => self.save(SaveChoice::Replace),
            Control::SaveBoth => self.save(SaveChoice::Copy),
            Control::Close => self.request_close(),
            Control::Place | Control::CancelText => Vec::new(),
            Control::Discard => vec![Ask::Close],
            Control::KeepEditing => match &self.page {
                Some(page) => vec![Ask::Reopen(page.written.clone())],
                None => Vec::new(),
            },
            Control::CloseSaved => vec![Ask::Close],
        }
    }

    fn transform(&mut self, transform: Transform) -> Vec<Ask> {
        let Some(prepared) = self.prepared.as_mut() else {
            return Vec::new();
        };
        match prepared
            .document
            .transform(transform, &prepared.capabilities)
        {
            Ok(()) => {
                self.selected = None;
                Vec::new()
            }
            Err(rejected) => vec![Ask::Notice(words::rejected(rejected).to_owned())],
        }
    }

    fn history(&mut self, undo: bool) -> Vec<Ask> {
        let Some(prepared) = self.prepared.as_mut() else {
            return Vec::new();
        };
        let moved = if undo {
            prepared.document.undo()
        } else {
            prepared.document.redo()
        };
        if moved {
            self.selected = None;
        }
        Vec::new()
    }

    fn place(&mut self, mark: Annotation) -> Vec<Ask> {
        let Some(prepared) = self.prepared.as_mut() else {
            return Vec::new();
        };
        match prepared.document.annotate(mark, &prepared.capabilities) {
            Ok(id) => {
                self.selected = Some(id);
                Vec::new()
            }
            Err(rejected) => vec![Ask::Notice(words::rejected(rejected).to_owned())],
        }
    }

    fn rewrite(&mut self, id: ObjectId, mark: Annotation) -> Vec<Ask> {
        let Some(prepared) = self.prepared.as_mut() else {
            return Vec::new();
        };
        match prepared.document.update(id, mark) {
            Ok(()) => Vec::new(),
            Err(rejected) => vec![Ask::Notice(words::rejected(rejected).to_owned())],
        }
    }

    fn save(&mut self, choice: SaveChoice) -> Vec<Ask> {
        if self.saving || self.prepared.is_none() {
            return Vec::new();
        }
        if !self.is_edited() {
            return vec![Ask::Notice(words::NOTHING_TO_SAVE.to_owned())];
        }
        self.leaving = false;
        self.saving = true;
        vec![Ask::Save(choice)]
    }

    /// The job a save asked for, from the document as it is now.
    pub fn save_job(&self, choice: SaveChoice) -> Option<SaveJob> {
        let prepared = self.prepared.as_ref()?;
        SaveJob::new(prepared, prepared.document.clone(), choice)
    }

    /// The save could not start: nothing was written.
    pub fn save_failed(&mut self) {
        self.saving = false;
    }

    /// A save landed or failed.
    pub fn saved(&mut self, report: SaveReport) -> Vec<Ask> {
        self.saving = false;
        let mut asks = vec![Ask::Notice(report.message)];
        if let Ok(saved) = report.outcome {
            // The document that produced the file is not the document for
            // what is on disk now.
            self.prepared = None;
            self.selected = None;
            self.drag = None;
            self.pic.ticket += 1;
            self.pic.shown_for = None;
            asks.push(Ask::Decode {
                ticket: self.pic.ticket,
                path: saved.written.clone(),
            });
            self.page = Some(Page {
                written: saved.written,
            });
        }
        asks
    }

    fn request_close(&mut self) -> Vec<Ask> {
        if self.saving {
            return Vec::new();
        }
        if self.is_edited() {
            self.leaving = true;
            Vec::new()
        } else {
            vec![Ask::Close]
        }
    }

    /// The window's close button, Ctrl+W, or the close request.
    pub fn close_requested(&mut self) -> Vec<Ask> {
        self.request_close()
    }

    /// Escape: a crop being dragged, then a question, then the tool, then the
    /// selection, then the editor.
    pub fn escape(&mut self) -> Vec<Ask> {
        if self.saving {
            return Vec::new();
        }
        if self.drag.take().is_some() {
            return Vec::new();
        }
        if self.ask_text.take().is_some() {
            return vec![Ask::FocusRoom];
        }
        if self.leaving {
            self.leaving = false;
            return vec![Ask::FocusRoom];
        }
        if self.tool != Tool::None {
            self.tool = Tool::None;
            return Vec::new();
        }
        if self.selected.take().is_some() {
            return Vec::new();
        }
        self.request_close()
    }

    /// The scrim or Escape dismissed the modal over the editor.
    pub fn dismissed(&mut self) -> Vec<Ask> {
        self.ask_text = None;
        self.leaving = false;
        vec![Ask::FocusRoom]
    }

    /// The text dialog's "Colocar".
    pub fn place_text(&mut self, text: &str) -> Vec<Ask> {
        let Some(area) = self.ask_text.take() else {
            return Vec::new();
        };
        let mut asks = vec![Ask::FocusRoom];
        let text = text.trim();
        let Some(width) = self.canvas().map(|c| c.0) else {
            return asks;
        };
        if !text.is_empty() {
            let ink = tools::SWATCHES[self.ink].ink;
            asks.extend(self.place(tools::text_mark(area, text, ink, width)));
        }
        asks
    }

    pub fn cancel_text(&mut self) -> Vec<Ask> {
        self.ask_text = None;
        vec![Ask::FocusRoom]
    }

    /// A list key on the room: arrows move the selected mark, Delete removes it.
    pub fn key(&mut self, key: ListKey, mods: KeyMods) -> Vec<Ask> {
        if self.saving {
            return Vec::new();
        }
        let Some(id) = self.selected else {
            return Vec::new();
        };
        let step = if mods.shift { NUDGE_SHIFT } else { NUDGE };
        let by = match key {
            ListKey::Left => (-step, 0.0),
            ListKey::Right => (step, 0.0),
            ListKey::Up => (0.0, -step),
            ListKey::Down => (0.0, step),
            ListKey::Delete | ListKey::Backspace => return self.remove(id),
            _ => return Vec::new(),
        };
        let Some(mark) = self
            .document()
            .and_then(|d| d.objects().iter().find(|(m, _)| *m == id))
            .map(|(_, mark)| marks::shifted(mark, by.0, by.1))
        else {
            return Vec::new();
        };
        self.rewrite(id, mark)
    }

    fn remove(&mut self, id: ObjectId) -> Vec<Ask> {
        let Some(prepared) = self.prepared.as_mut() else {
            return Vec::new();
        };
        match prepared.document.remove(id) {
            Ok(()) => {
                self.selected = None;
                Vec::new()
            }
            Err(rejected) => vec![Ask::Notice(words::rejected(rejected).to_owned())],
        }
    }

    /// `[` and `]` walk the marks.
    pub fn letter(&mut self, letter: char) -> Vec<Ask> {
        let forward = match letter {
            ']' => true,
            '[' => false,
            _ => return Vec::new(),
        };
        if let Some(document) = self.document() {
            self.selected = marks::step_selection(document.objects(), self.selected, forward);
        }
        Vec::new()
    }

    /// The pointer on the room.
    pub fn pointer(&mut self, ev: &PointerEvent) -> Vec<Ask> {
        use celestina_ui::PointerButton as Button;
        if self.saving || self.prepared.is_none() {
            return Vec::new();
        }
        let Some((_, map)) = self.fit() else {
            return Vec::new();
        };
        let canvas = self
            .canvas()
            .map_or((1.0, 1.0), |(w, h)| (w as f32, h as f32));
        match ev.phase {
            PointerPhase::Wheel { notches, .. } if ev.mods.ctrl && notches != 0.0 => {
                self.zoom.wheel(-notches, ev.pos, self.room.get(), canvas);
            }
            PointerPhase::Letter(letter) => return self.letter(letter),
            PointerPhase::Press if ev.button == Some(Button::Middle) => {
                self.zoom.begin_drag(ev.pos);
                self.drag = Some(Drag::Pan);
            }
            PointerPhase::Press if ev.button == Some(Button::Left) => {
                let Some(at) = self.to_canvas(ev.pos) else {
                    return Vec::new();
                };
                self.begin(at, map.scale);
            }
            PointerPhase::Drag if matches!(self.drag, Some(Drag::Pan)) => {
                self.zoom.drag_to(ev.pos, self.room.get(), canvas);
            }
            PointerPhase::Drag => {
                if let Some(at) = self.to_canvas(ev.pos) {
                    self.extend(at, map.scale);
                }
            }
            PointerPhase::Release => {
                if matches!(self.drag, Some(Drag::Pan)) {
                    self.zoom.end_drag();
                    self.drag = None;
                } else if let Some(at) = self.to_canvas(ev.pos) {
                    return self.finish(at);
                }
            }
            PointerPhase::Cancel => {
                self.zoom.end_drag();
                self.drag = None;
            }
            _ => {}
        }
        Vec::new()
    }

    fn begin(&mut self, at: Point, scale: f32) {
        if self.tool == Tool::None {
            let marks = self
                .document()
                .map(|d| d.objects().to_vec())
                .unwrap_or_default();
            self.selected = marks::pick(&marks, at, scale);
            self.drag = self.selected.and_then(|id| {
                marks
                    .iter()
                    .find(|(mark, _)| *mark == id)
                    .map(|(_, original)| Drag::Move {
                        id,
                        from: at,
                        original: original.clone(),
                        by: (0.0, 0.0),
                    })
            });
        } else {
            self.drag = Some(Drag::Draw {
                start: at,
                end: at,
                trail: vec![at],
            });
        }
    }

    fn extend(&mut self, at: Point, scale: f32) {
        match &mut self.drag {
            Some(Drag::Draw { end, trail, .. }) => {
                *end = at;
                let step = STROKE_STEP / scale.max(f32::EPSILON);
                if let Some(last) = trail.last() {
                    if (last.x - at.x).abs() + (last.y - at.y).abs() > step {
                        trail.push(at);
                    }
                }
            }
            Some(Drag::Move { from, by, .. }) => *by = (at.x - from.x, at.y - from.y),
            _ => {}
        }
    }

    /// The release: the drag becomes a crop, a mark, a move or a question.
    fn finish(&mut self, at: Point) -> Vec<Ask> {
        self.extend(at, 1.0);
        let Some(drag) = self.drag.take() else {
            return Vec::new();
        };
        let Some(width) = self.canvas().map(|c| c.0) else {
            return Vec::new();
        };
        match drag {
            Drag::Pan => Vec::new(),
            Drag::Move {
                id, original, by, ..
            } => {
                if by == (0.0, 0.0) {
                    return Vec::new();
                }
                self.rewrite(id, marks::shifted(&original, by.0, by.1))
            }
            Drag::Draw { start, end, trail } => {
                let ink = tools::SWATCHES[self.ink].ink;
                match self.tool {
                    Tool::Crop => {
                        let area = tools::area_between(start, end);
                        if area.width < 1.0 || area.height < 1.0 {
                            return Vec::new();
                        }
                        self.tool = Tool::None;
                        self.transform(Transform::Crop(area))
                    }
                    Tool::Text => {
                        let area = tools::area_between(start, end);
                        if area.width >= 1.0 && area.height >= 1.0 {
                            self.ask_text = Some(area);
                            return vec![Ask::FocusText];
                        }
                        Vec::new()
                    }
                    tool => match tools::mark_of(tool, start, end, &trail, ink, width) {
                        Some(mark) => self.place(mark),
                        None => Vec::new(),
                    },
                }
            }
        }
    }

    // Views.

    fn cursor(&self) -> CursorShape {
        match (&self.drag, self.tool) {
            (Some(Drag::Pan), _) => CursorShape::Grabbing,
            (_, Tool::None) => CursorShape::Default,
            _ => CursorShape::Crosshair,
        }
    }

    /// The window as the editor lays it out.
    pub fn room_of(window: (f32, f32)) -> (f32, f32) {
        (
            (window.0 - 2.0 * SIDE).max(0.0),
            (window.1 - spacing::TOP_BAR_HEIGHT - BOTTOM).max(0.0),
        )
    }

    /// What the draw of the marks, selection and rubber band adds up to.
    pub fn overlay(&self) -> Overlay {
        let mut overlay = Overlay::default();
        let Some((rect, map)) = self.fit() else {
            return overlay;
        };
        let shown = self.marks_shown();
        marks::draw_marks(&mut overlay, shown.iter().map(|(_, mark)| mark), map);
        if let Some((_, mark)) = shown.iter().find(|(id, _)| Some(*id) == self.selected) {
            let b = map.rect(marks::bounds(mark));
            overlay.parts.push(DrawPart {
                shape: DrawShape::Edge {
                    rect: Rect {
                        x: b.x - 2.0,
                        y: b.y - 2.0,
                        w: b.w + 4.0,
                        h: b.h + 4.0,
                    },
                    radius: 3.0,
                    width: border::FOCUS,
                },
                ink: Wash::of(Role::FocusRing),
            });
        }
        if let Some(Drag::Draw { start, end, trail }) = &self.drag {
            match self.tool {
                Tool::Crop => {
                    let frame = map.rect(tools::area_between(*start, *end));
                    overlay.parts.extend(crop::overlay(frame, rect));
                }
                tool if tool.boxed() => {
                    overlay.parts.push(DrawPart {
                        shape: DrawShape::Edge {
                            rect: map.rect(tools::area_between(*start, *end)),
                            radius: 0.0,
                            width: 1.0,
                        },
                        ink: marks::wash_of(tools::SWATCHES[self.ink].ink),
                    });
                }
                Tool::Line | Tool::Arrow | Tool::Stroke => {
                    let ink = tools::SWATCHES[self.ink].ink;
                    let width = self.canvas().map_or(2.0, |c| tools::stroke_width(c.0));
                    let mut live = Vec::new();
                    if let Some(mark) = tools::mark_of(
                        self.tool,
                        *start,
                        *end,
                        trail,
                        ink,
                        self.canvas().map_or(0, |c| c.0),
                    ) {
                        live.push(mark);
                    }
                    let _ = width;
                    marks::draw_marks(&mut overlay, live.iter(), map);
                }
                _ => {}
            }
        }
        overlay
    }

    /// The editor over a window of `cx.size`.
    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let (w, h) = cx.size;
        let room = Editor::room_of((w, h));
        self.room.set(room);
        let mut root = view::col(Key::named("fluorita-edit-root"))
            .size(w, h)
            .fill(Role::Canvas)
            .child(self.bar(cx));
        if let Some(page) = &self.page {
            return root.child(self.page_view(page, (w, h), cx));
        }
        if let Some(message) = &self.failure {
            let note = view::text(
                Key::named("fluorita-edit-failure"),
                message,
                TextStyle {
                    size: cx.theme.type_scale.body,
                    weight: Weight::Regular,
                    tabular: false,
                    role: Role::TextLo,
                },
            );
            return root
                .child(centred(Key::named("fluorita-edit-failure-box"), (w, h)).child(note));
        }
        root = root.child(self.room_view(room));
        if let Some(caption) = self.caption() {
            root = root.child(self.caption_view(&caption, (w, h), cx));
        }
        if self.is_open() {
            root = root.child(tools::capsule(
                Look {
                    tool: self.tool,
                    ink: self.ink,
                    zoomed: !self.zoom.is_fit(),
                    enabled: !self.saving,
                },
                (w, h),
                cx,
            ));
        }
        root
    }

    fn bar(&self, cx: &ViewCx<'_>) -> View {
        let ink = |role, size| TextStyle {
            size,
            weight: Weight::Semibold,
            tabular: false,
            role,
        };
        let mut title = view::row(Key::named("fluorita-edit-heading"))
            .gap(10.0)
            .child(
                view::text(
                    Key::named("fluorita-edit-title"),
                    &self.name,
                    ink(Role::TextHi, cx.theme.type_scale.title),
                )
                .max_width((cx.size.0 / 2.0).max(0.0)),
            );
        if let Some((w, h)) = self.canvas() {
            title = title.child(view::text(
                Key::named("fluorita-edit-measures"),
                &words::measures(w, h, self.class()),
                TextStyle {
                    weight: Weight::Regular,
                    ..ink(Role::TextLo, cx.theme.type_scale.caption)
                },
            ));
        }
        title.style.align_items = AlignItems::CENTER;
        let mut spacer = view::row(Key::named("fluorita-edit-spacer")).grow();
        spacer.style.align_items = AlignItems::CENTER;
        let live = self.is_open() && !self.saving;
        let hint = |text: &'static str, key: &'static str| Label::new(text).key(key);
        let (can_undo, can_redo) = self
            .document()
            .map_or((false, false), |d| (d.can_undo(), d.can_redo()));
        let mut bar = view::row(Key::named("fluorita-edit-bar"))
            .height(spacing::TOP_BAR_HEIGHT)
            .gap(BAR_GAP)
            .padding_xy(SIDE, 0.0)
            .child(title)
            .child(spacer);
        if self.page.is_none() {
            bar = bar
                .child(icon_button(
                    Control::Undo.key(),
                    "undo",
                    hint(words::UNDO, "Ctrl+Z"),
                    live && can_undo,
                    cx,
                ))
                .child(icon_button(
                    Control::Redo.key(),
                    "redo",
                    hint(words::REDO, "Ctrl+Shift+Z"),
                    live && can_redo,
                    cx,
                ))
                .child(divider("fluorita-edit-bar-divider-a"));
            if self.saving {
                bar = bar
                    .child(spinner(Key::named("fluorita-edit-saving-spinner"), cx))
                    .child(view::text(
                        Key::named("fluorita-edit-saving"),
                        words::SAVING,
                        TextStyle {
                            size: cx.theme.type_scale.body,
                            weight: Weight::Semibold,
                            tabular: false,
                            role: Role::TextHi,
                        },
                    ));
            } else {
                let on = self.saves_enabled();
                bar = bar
                    .child(button(
                        Control::SaveEdited.key(),
                        words::SAVE_EDITED,
                        ButtonKind::Normal,
                        on,
                        cx,
                    ))
                    .child(button(
                        Control::SaveBoth.key(),
                        words::SAVE_BOTH,
                        ButtonKind::Main,
                        on,
                        cx,
                    ));
            }
            bar = bar.child(divider("fluorita-edit-bar-divider-b"));
        }
        bar.child(icon_button(
            if self.page.is_some() {
                Control::CloseSaved.key()
            } else {
                Control::Close.key()
            },
            "x",
            hint(words::CLOSE, "Ctrl+W"),
            !self.saving,
            cx,
        ))
        .with_align_center()
    }

    /// The picture, the marks over it and the pointer area on top.
    fn room_view(&self, room: (f32, f32)) -> View {
        let mut stage = view::col(Key::named("fluorita-edit-stage"))
            .size(room.0, room.1)
            .clip()
            .absolute(SIDE, spacing::TOP_BAR_HEIGHT);
        if let Some((rect, _)) = self.fit() {
            if let Some(shown) = self.pic.shown {
                stage = stage.child(
                    view::picture(
                        Key::indexed("fluorita-edit-picture", self.pic.version),
                        shown.id,
                        shown.size,
                        0.0,
                    )
                    .size(rect.w, rect.h)
                    .absolute(rect.x, rect.y),
                );
                stage = stage.child(
                    view::draw(
                        Key::named("fluorita-edit-hairline"),
                        vec![DrawPart {
                            shape: DrawShape::Edge {
                                rect: Rect {
                                    x: 0.0,
                                    y: 0.0,
                                    w: rect.w,
                                    h: rect.h,
                                },
                                radius: 0.0,
                                width: border::HAIRLINE,
                            },
                            ink: Wash::of(Role::DividerStrong),
                        }],
                    )
                    .size(rect.w, rect.h)
                    .absolute(rect.x, rect.y),
                );
            }
            let overlay = self.overlay();
            if !overlay.parts.is_empty() {
                stage = stage.child(
                    view::draw(Key::named("fluorita-edit-marks"), overlay.parts)
                        .size(room.0, room.1)
                        .absolute(0.0, 0.0),
                );
            }
            for (index, mark) in overlay.words.iter().enumerate() {
                stage = stage.child(
                    view::text(
                        Key::indexed("fluorita-edit-words", index as u64),
                        &mark.text,
                        TextStyle {
                            size: mark.size,
                            weight: Weight::Regular,
                            tabular: false,
                            role: mark.role,
                        },
                    )
                    .max_width(mark.rect.w)
                    .rotate(90.0 * f32::from(mark.quarters))
                    .opacity(mark.alpha)
                    .absolute(mark.rect.x, mark.rect.y),
                );
            }
        }
        let area = view::pointer_area(
            room_key(),
            PointerSpec {
                cursor: self.cursor(),
                buttons: ButtonMask::LEFT | ButtonMask::MIDDLE,
                wheel: true,
                focusable: true,
                ..PointerSpec::default()
            },
        )
        .size(room.0, room.1)
        .absolute(0.0, 0.0);
        stage.child(area)
    }

    fn caption_view(&self, caption: &str, window: (f32, f32), cx: &ViewCx<'_>) -> View {
        let mut line = view::row(Key::named("fluorita-edit-caption"))
            .size(window.0, CAPTION_HEIGHT)
            .absolute(0.0, window.1 - BOTTOM + 2.0)
            .child(view::text(
                Key::named("fluorita-edit-caption-text"),
                caption,
                TextStyle {
                    size: cx.theme.type_scale.caption,
                    weight: Weight::Regular,
                    tabular: true,
                    role: Role::TextLo,
                },
            ));
        line.style.justify_content = JustifyContent::CENTER;
        line.style.align_items = AlignItems::CENTER;
        line
    }

    /// The result fitted, to drag out, and the two ways on.
    fn page_view(&self, page: &Page, window: (f32, f32), cx: &ViewCx<'_>) -> View {
        let mut col = view::col(Key::named("fluorita-edit-page"))
            .size(window.0, window.1 - spacing::TOP_BAR_HEIGHT)
            .gap(spacing::LG);
        col.style.align_items = AlignItems::CENTER;
        col.style.justify_content = JustifyContent::CENTER;
        if let (Some(shown), Some(base)) = (self.pic.shown, self.pic.base.as_ref()) {
            let width = (window.0 * PAGE_SHARE).max(1.0);
            let height = (window.1 - spacing::TOP_BAR_HEIGHT - size::WINDOW_MARGIN * 4.0).max(1.0);
            let fit = (width / base.width as f32).min(height / base.height as f32);
            col = col.child(
                view::picture(result_key(), shown.id, shown.size, radius::MD)
                    .size(base.width as f32 * fit, base.height as f32 * fit)
                    .label(words::saved_result(&fluorita_core::displayed_name(
                        &page.written,
                    )))
                    .interactive(),
            );
        }
        let mut buttons = view::row(Key::named("fluorita-edit-page-buttons")).gap(spacing::SM);
        buttons = buttons
            .child(button_with_icon(
                Control::KeepEditing.key(),
                "pencil",
                words::KEEP_EDITING,
                ButtonKind::Normal,
                true,
                cx,
            ))
            .child(button(
                Control::CloseSaved.key(),
                words::CLOSE,
                ButtonKind::Main,
                true,
                cx,
            ));
        col.child(buttons)
    }

    /// The base modal's content: the text dialog, or the close question.
    pub fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        let style = |size, weight, role| TextStyle {
            size,
            weight,
            tabular: false,
            role,
        };
        let mut row = view::row(Key::named("fluorita-edit-modal-buttons")).gap(spacing::SM);
        row.style.justify_content = JustifyContent::FLEX_END;
        if self.ask_text.is_some() {
            return Some(
                view::col(Key::named("fluorita-edit-modal"))
                    .gap(spacing::SM)
                    .child(view::text(
                        Key::named("fluorita-edit-modal-title"),
                        words::TEXT,
                        style(
                            cx.theme.type_scale.row_title,
                            Weight::Semibold,
                            Role::TextHi,
                        ),
                    ))
                    .child(text_field(
                        text_field_key(),
                        TEXT_FIELD,
                        words::TEXT_PLACEHOLDER,
                        None,
                        true,
                        cx,
                    ))
                    .child(
                        row.child(button(
                            Control::CancelText.key(),
                            words::TEXT_CANCEL,
                            ButtonKind::Cancel,
                            true,
                            cx,
                        ))
                        .child(button(
                            Control::Place.key(),
                            words::TEXT_PLACE,
                            ButtonKind::Main,
                            true,
                            cx,
                        )),
                    ),
            );
        }
        if self.leaving {
            return Some(unsaved_question(
                "fluorita-edit-modal",
                words::UNSAVED_IMAGE,
                [
                    Control::Discard.key(),
                    Control::SaveEdited.key(),
                    Control::SaveBoth.key(),
                ],
                cx,
            ));
        }
        None
    }

    /// Whether `key` is the saved result, which drags out.
    pub fn is_result(key: Key) -> bool {
        key == result_key()
    }

    /// The saved file, for the drag and the page.
    pub fn written(&self) -> Option<&std::path::Path> {
        self.page.as_ref().map(|p| p.written.as_path())
    }

    /// Whether `key` is the text field's node.
    pub fn text_key() -> Key {
        text_field_key()
    }

    /// The marks' room key, for the focus.
    pub fn room() -> Key {
        room_key()
    }

    /// Rejections are told in the notice; this is the one the tests name.
    pub fn rejected(rejected: EditRejected) -> &'static str {
        words::rejected(rejected)
    }

    /// Hands the walk to a surface at the saved raster's scale: what the
    /// raster paints of the document as it is.
    pub fn paint_into(&self, surface: &mut dyn Surface) {
        if let Some(document) = self.document() {
            raster::paint(surface, &document.composition());
        }
    }
}

fn divider(name: &'static str) -> View {
    view::col(Key::named(name))
        .size(1.0, 16.0)
        .fill(Role::Divider)
}

fn centred(key: Key, window: (f32, f32)) -> View {
    let mut node = view::col(key).size(window.0, window.1 - spacing::TOP_BAR_HEIGHT);
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    node
}

trait Centre {
    fn with_align_center(self) -> Self;
}

impl Centre for View {
    fn with_align_center(mut self) -> Self {
        self.style.align_items = AlignItems::CENTER;
        self
    }
}

/// The close question of an editor with changes (image or video): `text`
/// under the title, then discard, save the edited one, save both, whose
/// keys `keys` gives in that order.
pub fn unsaved_question(prefix: &'static str, text: &str, keys: [Key; 3], cx: &ViewCx<'_>) -> View {
    let style = |size, weight, role| TextStyle {
        size,
        weight,
        tabular: false,
        role,
    };
    let mut row = view::row(Key::indexed(prefix, 0)).gap(spacing::SM);
    row.style.justify_content = JustifyContent::FLEX_END;
    let [discard, edited, both] = keys;
    view::col(Key::named(prefix))
        .gap(spacing::SM)
        .child(view::text(
            Key::indexed(prefix, 1),
            words::UNSAVED_TITLE,
            style(
                cx.theme.type_scale.row_title,
                Weight::Semibold,
                Role::TextHi,
            ),
        ))
        .child(view::text(
            Key::indexed(prefix, 2),
            text,
            style(cx.theme.type_scale.body, Weight::Regular, Role::TextLo),
        ))
        .child(
            row.child(button(
                discard,
                words::DISCARD,
                ButtonKind::Destructive,
                true,
                cx,
            ))
            .child(button(
                edited,
                words::SAVE_EDITED,
                ButtonKind::Normal,
                true,
                cx,
            ))
            .child(button(both, words::SAVE_BOTH, ButtonKind::Main, true, cx)),
        )
}
