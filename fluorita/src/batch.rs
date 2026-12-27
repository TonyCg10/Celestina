//! The batch bar and its runs over a selection, on a worker, through the
//! engine's single-item paths; the bar's count, verbs and stop.

use std::{
    path::{Path, PathBuf},
    thread,
};

use celestina_app::{
    controls::{button_with_icon, icon_button, ButtonKind, Label},
    worker::Posts,
    ViewCx,
};
use celestina_core::CancellationToken;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, radius};
use celestina_ui::{view, Key, View};
use fluorita_core::{
    Axis, BatchOperation, BatchProgress, Canvas, EditCapabilities, EditDocument, EditLimits,
    ItemOutcome, MediaKind, OutputFormat, Quarter, SaveChoice, Transform,
};
use fluorita_engine::{edit::SaveRequest, run_batch, BatchRequest};
use taffy::{AlignItems, JustifyContent};

pub use fluorita_edit::toolbox::{measure_still, Tools};

use crate::{copy, image};

/// What the capsule is taller than the button it holds (the stop).
const CAPSULE_PAD: f32 = 10.0;
/// The progress bar's size while a run goes on. Token candidates.
const BAR: (f32, f32) = (120.0, 4.0);
/// The divider between the bar's parts. Token candidate.
const DIVIDER: (f32, f32) = (1.0, 16.0);

/// What the bar can do to the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    TurnLeft,
    TurnRight,
    Flip,
    Forget,
    Trash,
}

impl Op {
    pub const ALL: [Op; 5] = [Op::TurnLeft, Op::TurnRight, Op::Flip, Op::Forget, Op::Trash];

    /// The engine's operation; none for the Trash, which is a move.
    fn operation(self) -> Option<BatchOperation> {
        match self {
            Op::TurnLeft => Some(BatchOperation::Turn { clockwise: false }),
            Op::TurnRight => Some(BatchOperation::Turn { clockwise: true }),
            Op::Flip => Some(BatchOperation::Mirror { horizontal: true }),
            Op::Forget => Some(BatchOperation::Forget),
            Op::Trash => None,
        }
    }

    pub fn key(self) -> Key {
        Key::indexed("fluorita-batch-op", self as u64)
    }

    fn icon(self) -> &'static str {
        match self {
            Op::TurnLeft => "rotate-ccw",
            Op::TurnRight => "rotate-cw",
            Op::Flip => "symlink",
            Op::Forget => "eye-off",
            Op::Trash => "user-trash",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Op::TurnLeft => copy::TURN_LEFT,
            Op::TurnRight => copy::TURN_RIGHT,
            Op::Flip => copy::FLIP,
            Op::Forget => copy::FORGET,
            Op::Trash => copy::MOVE_TO_TRASH,
        }
    }

    /// Whether any of `paths` is something this can act on: the bar does not
    /// offer a verb a selection would skip entirely.
    pub fn admits(self, paths: &[PathBuf]) -> bool {
        match self.operation() {
            Some(operation) => paths.iter().any(|path| {
                MediaKind::classify_path(path).is_some_and(|kind| operation.admits(kind, path))
            }),
            None => !paths.is_empty(),
        }
    }
}

/// A control of the bar, from the key of a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Run(Op),
    Clear,
    Stop,
}

pub fn clear_key() -> Key {
    Key::named("fluorita-batch-clear")
}

pub fn stop_key() -> Key {
    Key::named("fluorita-batch-stop")
}

pub fn bar_key() -> Key {
    Key::named("fluorita-batch-bar")
}

pub fn hit(key: Key) -> Option<Control> {
    if key == clear_key() {
        return Some(Control::Clear);
    }
    if key == stop_key() {
        return Some(Control::Stop);
    }
    Op::ALL
        .into_iter()
        .find(|op| op.key() == key)
        .map(Control::Run)
}

/// What a run tells the loop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchPost {
    Progress(BatchProgress),
    /// This file went to the Trash; the library forgets it.
    Trashed(PathBuf),
    Finished(BatchProgress),
}

/// One item through the engine's batch path; a WebP, which the engine would
/// write as WebP, goes through [`webp_turn`] and leaves as a PNG.
fn one_item(
    item: &PathBuf,
    operation: BatchOperation,
    tools: &Tools,
    measure: &dyn Fn(&Path) -> Option<(u32, u32)>,
    token: &CancellationToken,
) -> ItemOutcome {
    let capabilities = EditCapabilities::of(MediaKind::Image, item);
    let turning = matches!(
        operation,
        BatchOperation::Turn { .. } | BatchOperation::Mirror { .. }
    );
    if turning && capabilities.output_format() == Some(OutputFormat::Webp) {
        return webp_turn(item, operation, &capabilities, tools, measure, token);
    }
    let request = BatchRequest {
        items: std::slice::from_ref(item),
        operation,
        choice: SaveChoice::Copy,
        copy_marker: copy::COPY_MARKER,
        max_canvas_pixels: image::MAX_PIXELS,
    };
    let done = run_batch(
        &request,
        &*tools.raster,
        &*tools.bin,
        measure,
        &mut |_| {},
        token,
    );
    if done.done > 0 {
        ItemOutcome::Done
    } else if done.failed > 0 {
        ItemOutcome::Failed
    } else {
        ItemOutcome::Skipped
    }
}

/// The engine's turn or mirror of one WebP, written as a PNG: the `image`
/// WebP writer is lossless only and the suite's reader refuses lossless WebP.
fn webp_turn(
    item: &Path,
    operation: BatchOperation,
    capabilities: &EditCapabilities,
    tools: &Tools,
    measure: &dyn Fn(&Path) -> Option<(u32, u32)>,
    token: &CancellationToken,
) -> ItemOutcome {
    let Some(canvas) = measure(item).and_then(|(w, h)| Canvas::new(w, h)) else {
        return ItemOutcome::Failed;
    };
    if canvas.pixels() > image::MAX_PIXELS {
        return ItemOutcome::Failed;
    }
    let transform = match operation {
        BatchOperation::Turn { clockwise } => Transform::Rotate(if clockwise {
            Quarter::Clockwise
        } else {
            Quarter::CounterClockwise
        }),
        BatchOperation::Mirror { horizontal } => Transform::Flip(if horizontal {
            Axis::Horizontal
        } else {
            Axis::Vertical
        }),
        BatchOperation::Forget => return ItemOutcome::Skipped,
    };
    let mut document = EditDocument::new(canvas, EditLimits::new(image::MAX_PIXELS));
    if document.transform(transform, capabilities).is_err() {
        return ItemOutcome::Failed;
    }
    let composition = document.composition();
    let request = SaveRequest {
        source: item,
        composition: &composition,
        orientation: document.orientation_only(),
        format: OutputFormat::Png,
        choice: SaveChoice::Copy,
        copy_marker: copy::COPY_MARKER,
        target: None,
    };
    match fluorita_engine::edit::save(&request, &*tools.raster, &*tools.bin, token) {
        Ok(_) => ItemOutcome::Done,
        Err(_) => ItemOutcome::Failed,
    }
}

/// Runs `op` over `items`, reporting after each one. Never fails as a whole:
/// what happened to each file is the answer.
pub fn run_job(
    items: &[PathBuf],
    op: Op,
    tools: &Tools,
    measure: &dyn Fn(&Path) -> Option<(u32, u32)>,
    post: &dyn Fn(BatchPost),
    token: &CancellationToken,
) -> BatchProgress {
    if let Some(operation) = op.operation() {
        let mut progress = BatchProgress::of(items.len());
        post(BatchPost::Progress(progress));
        for item in items {
            if token.is_cancelled() {
                progress.cancelled = true;
                break;
            }
            progress.record(one_item(item, operation, tools, measure, token));
            post(BatchPost::Progress(progress));
        }
        return progress;
    }
    let mut progress = BatchProgress::of(items.len());
    post(BatchPost::Progress(progress));
    for item in items {
        if token.is_cancelled() {
            progress.cancelled = true;
            break;
        }
        // A move across disks copies first; a file still in place afterwards
        // changed meanwhile and was not moved.
        let moved = tools.bin.send(item, token).is_ok() && std::fs::symlink_metadata(item).is_err();
        if moved {
            post(BatchPost::Trashed(item.clone()));
        }
        progress.record(if moved {
            ItemOutcome::Done
        } else {
            ItemOutcome::Failed
        });
        post(BatchPost::Progress(progress));
    }
    progress
}

/// The bar's run: whether one goes on, and how far.
#[derive(Default)]
pub struct Batch {
    progress: Option<BatchProgress>,
    token: CancellationToken,
}

impl Batch {
    pub fn running(&self) -> bool {
        self.progress.is_some()
    }

    /// `(handled, total)` of the run under way.
    pub fn handled(&self) -> Option<(usize, usize)> {
        self.progress
            .map(|progress| (progress.settled(), progress.total))
    }

    /// Starts `op` over `items` on a worker; the answer is the notice when it
    /// could not start. Nothing starts while a run goes on.
    pub fn start(
        &mut self,
        items: Vec<PathBuf>,
        op: Op,
        tools: &Tools,
        posts: &Posts<BatchPost>,
    ) -> Result<(), String> {
        if self.running() {
            return Ok(());
        }
        if items.is_empty() {
            return Err(copy::NOTHING_CHOSEN.to_owned());
        }
        let not_started = || copy::WORKER_NOT_STARTED.to_owned();
        let deliver = posts.delivery().ok_or_else(not_started)?;
        // A fresh token per run: a cancelled one would stop the next at once.
        self.token = CancellationToken::new();
        let token = self.token.clone();
        let tools = tools.clone();
        let total = items.len();
        thread::Builder::new()
            .name("fluorita-batch".to_owned())
            .spawn(move || {
                let post = |post| {
                    deliver(post);
                };
                let progress = run_job(&items, op, &tools, &measure_still, &post, &token);
                post(BatchPost::Finished(progress));
            })
            .map_err(|_| not_started())?;
        self.progress = Some(BatchProgress::of(total));
        Ok(())
    }

    /// Asks the run to stop at the next item; what it wrote stays written.
    pub fn cancel(&self) {
        self.token.cancel();
    }

    /// What a run said; the notice when it ended.
    pub fn on_post(&mut self, post: &BatchPost) -> Option<String> {
        match post {
            BatchPost::Progress(progress) if self.running() => self.progress = Some(*progress),
            BatchPost::Finished(progress) => {
                self.progress = None;
                return Some(copy::batch_outcome(*progress));
            }
            _ => {}
        }
        None
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        self.token.cancel();
    }
}

/// What the bar shows.
pub struct Look {
    pub count: usize,
    /// `(handled, total)` while a run goes on.
    pub running: Option<(usize, usize)>,
    /// Which verbs the selection admits.
    pub admitted: [bool; 5],
}

impl Look {
    pub fn of(count: usize, selected: &[PathBuf], running: Option<(usize, usize)>) -> Look {
        Look {
            count,
            running,
            admitted: Op::ALL.map(|op| op.admits(selected)),
        }
    }
}

fn divider(name: &'static str) -> View {
    view::col(Key::named(name))
        .size(DIVIDER.0, DIVIDER.1)
        .fill(Role::Divider)
}

/// The floating capsule, bottom centre of a window `cx.size`.
pub fn view(look: &Look, cx: &ViewCx<'_>) -> View {
    let text = |name: &'static str, words: &str| {
        view::text(
            Key::named(name),
            words,
            TextStyle {
                size: cx.theme.type_scale.body,
                weight: Weight::Semibold,
                tabular: true,
                role: Role::TextHi,
            },
        )
    };
    let mut capsule = view::row(bar_key())
        .fill(Role::GlassTint)
        .stroke(Role::HairlineFloating)
        .stroke_width(border::HAIRLINE)
        .radius(radius::PILL)
        .height(cx.theme.metrics.button + CAPSULE_PAD)
        .padding_xy(cx.theme.spacing.lg, 0.0)
        .gap(cx.theme.spacing.sm);
    capsule.style.align_items = AlignItems::CENTER;
    capsule = match look.running {
        Some((handled, total)) => {
            let share = if total == 0 {
                0.0
            } else {
                (handled as f32 / total as f32).clamp(0.0, 1.0)
            };
            capsule
                .child(text(
                    "fluorita-batch-count",
                    &copy::batch_progress(handled, total),
                ))
                .child(
                    view::row(Key::named("fluorita-batch-track"))
                        .size(BAR.0, BAR.1)
                        .radius(BAR.1 / 2.0)
                        .fill(Role::ControlFill)
                        .child(
                            view::col(Key::named("fluorita-batch-fill"))
                                .size(BAR.0 * share, BAR.1)
                                .radius(BAR.1 / 2.0)
                                .fill(Role::Accent),
                        ),
                )
                .child(button_with_icon(
                    stop_key(),
                    "circle-stop",
                    copy::STOP,
                    ButtonKind::Normal,
                    true,
                    cx,
                ))
        }
        None => {
            capsule = capsule
                .child(text("fluorita-batch-count", &copy::chosen(look.count)))
                .child(divider("fluorita-batch-divider-a"));
            for (op, admitted) in Op::ALL.into_iter().zip(look.admitted) {
                capsule = capsule.child(icon_button(
                    op.key(),
                    op.icon(),
                    Label::new(op.label()),
                    admitted,
                    cx,
                ));
            }
            capsule
                .child(divider("fluorita-batch-divider-b"))
                .child(icon_button(
                    clear_key(),
                    "x",
                    Label::new(copy::CLEAR_SELECTION).key("Esc"),
                    true,
                    cx,
                ))
        }
    };
    let mut layer = view::col(Key::named("fluorita-batch-layer"))
        .size(cx.size.0, cx.size.1)
        .absolute(0.0, 0.0)
        .fades_in()
        .child(capsule);
    layer.style.align_items = AlignItems::CENTER;
    layer.style.justify_content = JustifyContent::END;
    layer.style.padding.bottom = taffy::LengthPercentage::length(cx.theme.metrics.window_margin);
    layer
}
