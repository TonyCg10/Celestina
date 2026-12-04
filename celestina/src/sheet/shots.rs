//! What a sheet body that draws window pictures offers the Island
//! (CEL-D-023, CEL-D-027): its opening, whether it wants pictures now, what
//! to capture and where the pictures go. The Island's side of their life
//! (`island::mission_shots`) reads holders only, so the mini mission control
//! and the workspaces list's unfolded row share one set of rules.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use super::mission::Shot;
use crate::capture::windows::ShotWish;

/// The next opening to hand out: 0 is none.
static NEXT_OPENING: AtomicU64 = AtomicU64::new(1);

/// A process-unique opening number, from 1 (0 is none).
pub fn next_opening() -> u64 {
    NEXT_OPENING.fetch_add(1, Ordering::Relaxed)
}

/// A sheet body that draws window pictures.
pub trait ShotHolder {
    /// This opening of the menu: a number no other body of the process has,
    /// from 1.
    fn opening(&self) -> u64;
    /// Whether the body wants pictures now (mission control: always; the list: a row unfolded and landed).
    fn ready(&self, now: Instant) -> bool;
    /// What to capture, in order, picture boxes in device px at `dpr`.
    fn wishes(&self, dpr: f32) -> Vec<ShotWish>;
    /// Keeps `shot` for `window` and draws it when shown; `false`, and
    /// nothing kept, when the body has no use for that window's picture.
    fn set_shot(&mut self, window: u64, shot: Shot, now: Instant) -> bool;
    /// Forgets the pictures of windows that have gone and faded out by
    /// `now`; the windows forgotten.
    fn take_gone_shots(&mut self, now: Instant) -> Vec<u64>;
    /// Forgets the picture of `window`, if any.
    fn forget_shot(&mut self, window: u64, now: Instant);
    /// Forgets every picture.
    fn clear_shots(&mut self, now: Instant);
}
