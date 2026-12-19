//! Opening a picture for editing and saving the edit: measured and landed on
//! workers, in the order the engine keeps (the original reaches the Trash
//! only once the result is on disk).

use std::path::{Path, PathBuf};

use celestina_core::CancellationToken;
use fluorita_core::{Canvas, EditCapabilities, EditDocument, EditLimits, OutputFormat, SaveChoice};
use fluorita_engine::{Bin, EngineError, Rasteriser, SaveRequest, Saved};

use crate::{editor_copy as words, editor_copy::COPY_MARKER, image, recipes};

/// What opening a picture found, measured off the loop.
#[derive(Clone, Debug)]
pub struct Prepared {
    /// What the document renders from.
    pub source: PathBuf,
    /// The copy the person opened, when its recipe was used.
    pub target: Option<PathBuf>,
    pub document: EditDocument,
    pub capabilities: EditCapabilities,
}

/// Measures a picture to open and looks for the recipe behind it.
///
/// A copy whose recipe is still usable opens as the document that produced
/// it; everything else opens as the picture it is, measured as the viewer
/// measures it, so the canvas is the picture as shown (orientation applied)
/// and the budget is judged on what would be allocated. `store` is where
/// recipes are kept; `None` when this desktop names no data home.
pub fn prepare(
    path: &Path,
    capabilities: EditCapabilities,
    store: Option<&Path>,
) -> Result<Prepared, String> {
    let limits = EditLimits::new(image::MAX_PIXELS);
    if let Some(reopened) = store.and_then(|store| recipes::reopen_in(store, path, limits)) {
        return Ok(Prepared {
            source: reopened.base,
            target: Some(path.to_path_buf()),
            document: reopened.document,
            capabilities: reopened.capabilities,
        });
    }
    let decision = image::ImageDecision::measure(path, crate::toolbox::measure_still);
    let canvas = match decision {
        image::ImageDecision::Show { width, height } => Canvas::new(width, height),
        image::ImageDecision::Unreadable | image::ImageDecision::TooLarge { .. } => None,
    };
    let Some(canvas) = canvas else {
        return Err(decision.message());
    };
    Ok(Prepared {
        source: path.to_path_buf(),
        target: None,
        document: EditDocument::new(canvas, limits),
        capabilities,
    })
}

/// One save, as the worker runs it.
pub struct SaveJob {
    pub source: PathBuf,
    pub target: Option<PathBuf>,
    pub document: EditDocument,
    pub format: OutputFormat,
    pub choice: SaveChoice,
}

/// The format a save writes. The `image` WebP writer is lossless only and
/// the suite's reader refuses lossless WebP, so a WebP leaves as a PNG.
pub fn output_of(capabilities: &EditCapabilities) -> Option<OutputFormat> {
    match capabilities.output_format()? {
        OutputFormat::Webp => Some(OutputFormat::Png),
        format => Some(format),
    }
}

/// Whether the saved file has another container than the original.
pub fn changes_container(capabilities: &EditCapabilities) -> bool {
    capabilities.changes_container() || capabilities.output_format() == Some(OutputFormat::Webp)
}

impl SaveJob {
    /// `None` when the picture has no format its result can be written in.
    pub fn new(prepared: &Prepared, document: EditDocument, choice: SaveChoice) -> Option<SaveJob> {
        Some(SaveJob {
            source: prepared.source.clone(),
            target: prepared.target.clone(),
            document,
            format: output_of(&prepared.capabilities)?,
            choice,
        })
    }
}

/// What a save touches besides the picture: where a replaced original goes,
/// where recipes are kept, who hears of a copy that landed.
pub struct SaveSeams<'a> {
    pub bin: &'a dyn Bin,
    pub store: Option<&'a Path>,
    pub adopt: &'a dyn Fn(&Path),
}

/// What a save did, and the sentence that says so.
#[derive(Debug)]
pub struct SaveReport {
    pub outcome: Result<Saved, EngineError>,
    pub message: String,
}

/// Runs one save on the calling thread: renders, lands through the engine,
/// keeps or forgets the recipe, and hands a copy that landed to adoption.
pub fn land(
    job: &SaveJob,
    seams: &SaveSeams<'_>,
    rasteriser: &dyn Rasteriser,
    cancellation: &CancellationToken,
) -> SaveReport {
    let composition = job.document.composition();
    let request = SaveRequest {
        source: &job.source,
        composition: &composition,
        orientation: job.document.orientation_only(),
        format: job.format,
        choice: job.choice,
        copy_marker: COPY_MARKER,
        target: job.target.as_deref(),
    };
    // Measured before the save, while the name still holds the file a
    // replacement is about to send to the Trash.
    let replaced = recipes::identity_at(job.target.as_deref().unwrap_or(&job.source));
    let outcome = fluorita_engine::save_edit(&request, rasteriser, seams.bin, cancellation);
    let remembered = match (&outcome, job.choice) {
        (Ok(saved), SaveChoice::Copy) => seams.store.is_some_and(|store| {
            recipes::remember_in(
                store,
                &job.source,
                &saved.written,
                job.document.base(),
                &composition,
            )
        }),
        // A replacement flattened the result, and the file it replaced is in
        // the Trash: whatever recipe it had describes nothing now.
        (Ok(_), SaveChoice::Replace) => {
            if let (Some(store), Some(replaced)) = (seams.store, replaced.as_ref()) {
                recipes::forget_in(store, replaced);
            }
            false
        }
        _ => false,
    };
    if let (Ok(saved), SaveChoice::Copy) = (&outcome, job.choice) {
        (seams.adopt)(&saved.written);
    }
    let message = match &outcome {
        Ok(saved) => words::saved(saved, remembered),
        Err(error) => words::failure(error),
    };
    SaveReport { outcome, message }
}
