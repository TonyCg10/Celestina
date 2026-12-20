//! The running jobs as round glass pills at the card's lower right, one per
//! job (a count pill past three); a pressed pill grows into the job card
//! (approved preview `docs/planes/2026-12-19-siderita-pastillas-tareas/`).

use std::time::Duration;

use celestina_app::{Glide, Key, Rect, View};
use celestina_paint::Role;
use celestina_tokens::generated::radius;
use celestina_ui::{view, ButtonMask, Plate, PointerSpec};
use taffy::{AlignItems, JustifyContent};

use super::{
    info::{self, JobRow, RingCentre},
    layout::INSET,
    Frame,
};

/// A pill's diameter and the ring inside it (r 16 with its 3 px stroke).
pub const PILL: f32 = 40.0;
const RING: f32 = 35.0;
const PILL_GAP: f32 = 8.0;
/// Past this many jobs one pill holds their count.
const MOST_PILLS: usize = 3;
/// The pill's growth into the card, the apps' swap clock.
const MORPH: Duration = Duration::from_millis(240);

/// A pill: one job's, or the count of all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pill {
    Job(u64),
    Count,
}

fn ring_key(pill: Pill) -> Key {
    match pill {
        Pill::Job(id) => Key::indexed("siderita-job-ring", id),
        Pill::Count => Key::named("siderita-job-ring-count"),
    }
}

pub fn key(pill: Pill) -> Key {
    match pill {
        Pill::Job(id) => Key::indexed("siderita-job-pill", id),
        Pill::Count => Key::named("siderita-job-pill-count"),
    }
}

/// The pills `jobs` show, the first at the right.
pub fn pills(jobs: &[JobRow]) -> Vec<Pill> {
    if jobs.len() > MOST_PILLS {
        vec![Pill::Count]
    } else {
        jobs.iter().map(|j| Pill::Job(j.id)).collect()
    }
}

/// The pill keyed `key`, if one of `jobs` shows it.
pub fn find(key: Key, jobs: &[JobRow]) -> Option<Pill> {
    pills(jobs).into_iter().find(|p| self::key(*p) == key)
}

/// The jobs the card of `pill` lists.
pub fn jobs_of(pill: Pill, jobs: &[JobRow]) -> &[JobRow] {
    match pill {
        Pill::Count => jobs,
        Pill::Job(id) => jobs
            .iter()
            .position(|j| j.id == id)
            .map_or(&[], |i| &jobs[i..=i]),
    }
}

/// The pills over `card`, their bottom on the capsule's; the `open` one is
/// drawn last, at the size it is growing to or shrinking from. The pills left
/// of a growing one slide aside by what it has grown, so none is covered.
pub fn view(frame: &Frame<'_, '_>, jobs: &[JobRow], open: Option<Pill>, card: Rect) -> Vec<View> {
    let (left, right) = (card.x + INSET, card.x + card.w - INSET);
    let bottom = card.y + card.h - INSET;
    let glide = Glide::standard(MORPH);
    let mut shift = 0.0;
    let mut views: Vec<(bool, View)> = pills(jobs)
        .into_iter()
        .enumerate()
        .filter_map(|(i, pill)| {
            let shown = jobs_of(pill, jobs);
            let edge = right - i as f32 * (PILL + PILL_GAP) - shift;
            let opened = open == Some(pill);
            let key = key(pill);
            let (to_w, to_h) = if opened {
                info::callout_size(shown)
            } else {
                (PILL, PILL)
            };
            let (w, h) = (
                frame.cx.glide(key, 0, to_w, glide),
                frame.cx.glide(key, 1, to_h, glide),
            );
            shift += w - PILL;
            (!shown.is_empty()).then(|| {
                (
                    opened,
                    one(frame, pill, shown, opened, (w, h), edge, (left, bottom)),
                )
            })
        })
        .collect();
    views.sort_by_key(|(opened, _)| *opened);
    views.into_iter().map(|(_, v)| v).collect()
}

/// One pill of size `(w, h)` whose right edge is `right`, open or closed,
/// never left of `left`.
fn one(
    frame: &Frame<'_, '_>,
    pill: Pill,
    jobs: &[JobRow],
    open: bool,
    (w, h): (f32, f32),
    right: f32,
    (left, bottom): (f32, f32),
) -> View {
    let key = key(pill);
    // The content keeps its full size and stays at the lower right, so the
    // growing glass uncovers it rather than squeezing it.
    let mut node = view::col(key)
        .size(w, h)
        .radius(radius::LG)
        .fill(Role::GlassTint)
        .stroke(Role::HairlineFloating)
        .frosted()
        .clip()
        .fades_in()
        // A card wider than the room left of its pill keeps inside the card.
        .absolute((right - w).max(left), bottom - h);
    node.style.align_items = AlignItems::FLEX_END;
    node.style.justify_content = JustifyContent::FLEX_END;
    if open {
        // A menu: its header takes no press and its rows are the controls;
        // Escape and a press outside close it. The glass under them swallows
        // presses, with no plate, so none reaches the listing below.
        let sink = PointerSpec {
            buttons: ButtonMask::LEFT | ButtonMask::MIDDLE | ButtonMask::RIGHT,
            ..PointerSpec::default()
        };
        return node
            .child(
                view::pointer_area(Key::named("siderita-job-glass"), sink)
                    .size(w, h)
                    .absolute(0.0, 0.0),
            )
            .child(info::callout(frame, jobs));
    }
    let centre = match pill {
        Pill::Job(_) => RingCentre::Icon(jobs[0].icon),
        Pill::Count => RingCentre::Count(jobs.len()),
    };
    node.plate(Plate::Row)
        .label(info::summary(jobs))
        .interactive()
        .focusable()
        .child(
            frame
                .centre(view::row(Key::named("ring-slot")))
                .size(PILL, PILL)
                .child(info::ring(
                    frame,
                    ring_key(pill),
                    RING,
                    info::mean_share(jobs),
                    jobs.iter().all(|j| j.paused),
                    centre,
                )),
        )
}
