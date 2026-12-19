//! The in-memory copy Calcita's renderer draws: the file, its pending edits
//! and what other programs left undrawn, never saved.

use std::path::Path;

use lopdf::{dictionary, Object};

use super::edit::EditSet;
use super::read::{load_for_edit, AnnotError, MAX_FILE_BYTES};
use super::synth::{jobs, Job};
use super::write::{Plan, Update};

/// The bytes the renderer draws for `original`: the file, `edits` applied as
/// [`super::write::apply_to_bytes`] does, one appearance for each annotation
/// of another program that has none (highlights, underlines, strike-outs,
/// drawings, squares, circles, notes, text boxes) and for each text widget
/// that has none, and the `/Group` taken off a highlight's multiply
/// appearance (the renderer hides the text under a grouped multiply). The
/// renderer draws the appearances the file has by itself, so nothing is
/// stamped into the pages.
///
/// An encrypted or damaged file is returned as it is when there are no
/// edits, since the renderer opens it as it is.
///
/// # Errors
///
/// The reader's [`AnnotError`] for a file with edits (unreadable, too large,
/// encrypted, unparseable, damaged) and what [`super::write::apply_to_bytes`]
/// refuses.
pub fn view_copy(original: &Path, edits: Option<&EditSet>) -> Result<Vec<u8>, AnnotError> {
    let loaded = match load_for_edit(original) {
        Ok(loaded) => loaded,
        Err(AnnotError::Encrypted | AnnotError::Damaged) if edits.is_none() => {
            return read_whole(original);
        }
        Err(error) => return Err(error),
    };
    let jobs = jobs(&loaded.document);
    if jobs.is_empty() && edits.is_none() {
        return Ok(loaded.bytes);
    }
    let plan = edits.map(|_| Plan::of(&loaded.document));
    let mut update = Update::new(loaded);
    for job in jobs {
        match job {
            Job::Annotation(place, drawing) => {
                let appearance = update.drawing(drawing);
                update.rewrite(place, |annotation| {
                    annotation.set("AP", dictionary! { "N" => Object::Reference(appearance) });
                })?;
            }
            Job::Widget(widget, drawing) => {
                let appearance = update.drawing(drawing);
                update.rewrite_object(widget, |annotation| {
                    annotation.set("AP", dictionary! { "N" => Object::Reference(appearance) });
                })?;
            }
            Job::Ungroup(form) => update.ungroup(form)?,
        }
    }
    if let (Some(edits), Some(plan)) = (edits, plan) {
        update.write_edits(&plan, edits)?;
    }
    update.finish()
}

fn read_whole(path: &Path) -> Result<Vec<u8>, AnnotError> {
    let bytes = std::fs::metadata(path)?.len();
    if bytes > MAX_FILE_BYTES {
        return Err(AnnotError::TooLarge { bytes });
    }
    Ok(std::fs::read(path)?)
}
