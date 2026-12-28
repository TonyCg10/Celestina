//! Selenita's domain, without Qt: capture targets and their geometry, the
//! output file names, the history, the niri IPC client, the argv of `grim`,
//! `slurp` and `wl-copy`, the deadline process runner those tools run under,
//! the recording pipeline with its state machine and stop file, the argv
//! that takes a recording's first frame for the preview, and the one-shot
//! output request a focused recording leaves for the portal's chooser, and
//! a paused recording's segments with their join.
//!
//! Every function that touches the filesystem, a socket or a process blocks
//! and belongs on a worker thread.

pub mod geometry;
pub mod history;
pub mod names;
pub mod niri;
pub mod pick;
pub mod poster;
pub mod record;
pub mod region;
pub mod runner;
pub mod segments;
pub mod target;
pub mod tools;

pub use geometry::Geometry;
pub use history::{Entry, EntryKind, History};
pub use names::{capture_file_name, captures_dir, pictures_dir, recordings_dir, videos_dir};
pub use target::{Capture, Target, TargetKind};
