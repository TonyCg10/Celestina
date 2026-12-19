//! The info panel under the side panel: a heading by location and
//! selection, the primary text and detail lines (`siderita-qt-batch3.md` §E),
//! and while operations run the P2 row (a ring and `Copiando… 42 %`) whose
//! click opens the callout of the jobs (spec "Side panel and info panel").

use celestina_app::{Key, Rect};
use celestina_paint::{Role, ShapePath, TextStyle, Weight};
use celestina_tokens::generated::{radius, spacing};
use celestina_ui::{fit_end, fit_middle, view, DrawPart, DrawShape, Ink, Plate, View};
use taffy::{AlignItems, JustifyContent, Position};

use super::{
    views::{format_date_compact, format_size, Entry},
    Frame, Location, Tone,
};
use crate::copy;
pub use siderita_parts::ops::jobs::JobRow;

/// Column inside the panel: x 18, width 186 (token candidates).
const COLUMN_X: f32 = 18.0;
const COLUMN_WIDTH: f32 = 186.0;
const TOP: f32 = 14.0;
const GAP: f32 = spacing::XS;
const PANEL_RADIUS: f32 = radius::LG;
/// A rough glyph width for the cuts (a view has no measure).
const GLYPH_WIDTH: f32 = 7.0;

/// What the panel says.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub heading: &'static str,
    pub primary: String,
    pub lines: Vec<String>,
}

/// The panel for `location` with `listed` entries on screen and `selected`
/// among them. `direct` is the size of the folder's own files when a
/// background count has finished.
pub fn model(
    location: &Location,
    listed: usize,
    selected: &[&Entry],
    direct: Option<u64>,
    utc_offset: i64,
) -> Info {
    let heading = match (selected.len(), location) {
        (n, _) if n > 1 => copy::INFO_SELECTION,
        (1, _) => copy::INFO_ITEM,
        (_, Location::Trash) => copy::INFO_TRASH,
        (_, Location::Recent) => copy::INFO_RECENT,
        (_, Location::Search { .. }) => copy::INFO_SEARCH,
        _ => copy::INFO_FOLDER,
    };
    match selected {
        [] => Info {
            heading,
            primary: copy::items_count(listed),
            lines: match (location, direct) {
                (Location::Home | Location::Folder(_), Some(size)) => {
                    vec![copy::direct_size(&format_size(size))]
                }
                _ => Vec::new(),
            },
        },
        [one] => {
            let mut lines = vec![one.kind_label().to_owned()];
            if !one.is_folder() {
                lines.push(format_size(one.size));
            }
            let when = if *location == Location::Trash {
                one.deleted
            } else {
                one.modified
            };
            lines.extend(when.map(|secs| format_date_compact(secs, utc_offset)));
            Info {
                heading,
                primary: one.name(),
                lines,
            }
        }
        many => Info {
            heading,
            primary: copy::selected_count(many.len()),
            lines: Vec::new(),
        },
    }
}

/// The panel's height for `lines` detail lines: the column plus 28.
pub fn height(lines: usize) -> f32 {
    12.0 + GAP + 20.0 + lines as f32 * (16.0 + GAP) + 2.0 * TOP
}

pub fn key() -> Key {
    Key::named("siderita-info")
}

fn cut(text: &str, middle: bool) -> String {
    let width = |t: &str| t.chars().count() as f32 * GLYPH_WIDTH;
    if middle {
        fit_middle(text, COLUMN_WIDTH, width)
    } else {
        fit_end(text, COLUMN_WIDTH, width)
    }
}

/// The panel in `rect`; `jobs` adds the P2 row, lit while its callout is
/// open.
pub fn panel(
    frame: &Frame<'_, '_>,
    info: &Info,
    rect: Rect,
    jobs: &[JobRow],
    callout_open: bool,
) -> View {
    let scale = &frame.cx.theme.type_scale;
    let style = |size: f32, weight: Weight, role: Role| TextStyle {
        size,
        weight,
        tabular: false,
        role,
    };
    let mut column = view::col(Key::named("siderita-info-column"))
        .gap(GAP)
        .width(COLUMN_WIDTH)
        .child(view::text(
            Key::named("siderita-info-heading"),
            &info.heading.to_uppercase(),
            style(scale.row_secondary, Weight::Semibold, Role::TextFaint),
        ))
        .child(view::text(
            Key::named("siderita-info-primary"),
            &cut(&info.primary, true),
            style(scale.row_title, Weight::Regular, Role::TextHi),
        ));
    for (i, line) in info.lines.iter().enumerate() {
        column = column.child(view::text(
            Key::indexed("siderita-info-line", i as u64),
            &cut(line, false),
            style(scale.row_secondary, Weight::Regular, Role::TextLo),
        ));
    }
    let mut panel = frame
        .relative(view::col(key()))
        .size(rect.w, rect.h)
        .fill(Role::Card)
        .stroke(Role::HairlineCard)
        .radius(PANEL_RADIUS)
        .padding_xy(COLUMN_X, TOP)
        .absolute(rect.x, rect.y)
        .child(column);
    if !jobs.is_empty() {
        panel = panel
            .child(view::col(Key::named("siderita-info-job-gap")).height(JOB_ROW_TOP))
            .child(
                view::col(Key::named("siderita-info-job-divider"))
                    .size(COLUMN_WIDTH, 1.0)
                    .fill(Role::Divider),
            )
            .child(job_row(frame, jobs, callout_open));
    }
    panel
}

/// The P2 row: 32 high under a divider, 6 below the details (token
/// candidates, `extra3.js` `.q-job`).
const JOB_ROW_HEIGHT: f32 = 32.0;
const JOB_ROW_TOP: f32 = 6.0;
const JOB_RING: f32 = 18.0;
const RING_WIDTH: f32 = 3.0;
/// Segments of a full ring's arc.
const ARC_STEPS: usize = 48;
/// The arc of a job whose end cannot be known.
const UNKNOWN_SHARE: f32 = 0.25;
/// The callout: 264 for one job, 300 for several (token candidates).
const CALLOUT_ONE: f32 = 264.0;
const CALLOUT_MANY: f32 = 300.0;
const CALLOUT_PAD: (f32, f32) = (14.0, 12.0);
const CALLOUT_GAP: f32 = 3.0;
const CALLOUT_LIFT: f32 = 8.0;
const CALLOUT_BUTTON: f32 = 28.0;
const CALLOUT_ROW: f32 = 40.0;
const CALLOUT_RING: f32 = 26.0;
const BAR_HEIGHT: f32 = 4.0;
/// Line heights of the callout's texts (fixed-advance layout).
const LINE: f32 = 16.0;
const SMALL_LINE: f32 = 14.0;

/// What the panel adds for the jobs.
pub fn job_height(jobs: bool) -> f32 {
    if jobs {
        JOB_ROW_TOP + 1.0 + JOB_ROW_HEIGHT
    } else {
        0.0
    }
}

pub fn job_row_key() -> Key {
    Key::named("siderita-info-job")
}

pub fn callout_key() -> Key {
    Key::named("siderita-job-callout")
}

pub fn pause_key(id: u64) -> Key {
    Key::indexed("siderita-job-pause", id)
}

pub fn cancel_key(id: u64) -> Key {
    Key::indexed("siderita-job-cancel", id)
}

/// What a press on the callout asks of job `id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobPress {
    Pause(u64),
    Cancel(u64),
}

pub fn job_press(key: Key, jobs: &[JobRow]) -> Option<JobPress> {
    jobs.iter().find_map(|job| {
        if key == pause_key(job.id) {
            Some(JobPress::Pause(job.id))
        } else if key == cancel_key(job.id) {
            Some(JobPress::Cancel(job.id))
        } else {
            None
        }
    })
}

/// `Copiando… 42 %` for one job, `3 operaciones` for several.
pub fn summary(jobs: &[JobRow]) -> String {
    match jobs {
        [one] => match one.share {
            Some(share) => copy::job_percent(&one.verb, (share * 100.0).round() as u32),
            None => one.verb.clone(),
        },
        many => copy::jobs_count(many.len()),
    }
}

/// The share a ring of every job fills: their mean, unknown ones as empty.
pub fn mean_share(jobs: &[JobRow]) -> Option<f32> {
    match jobs {
        [one] => one.share,
        [] => None,
        many => Some(many.iter().map(|j| j.share.unwrap_or(0.0)).sum::<f32>() / many.len() as f32),
    }
}

pub fn tip(jobs: &[JobRow]) -> &'static str {
    if jobs.len() == 1 {
        copy::SEE_JOB
    } else {
        copy::SEE_JOBS
    }
}

/// What a ring holds in its middle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingCentre {
    Empty,
    Icon(&'static str),
    Count(usize),
}

/// An arc `size` px across, `share` of the way clockwise from the top.
fn arc(size: f32, share: f32) -> ShapePath {
    let centre = size / 2.0;
    let r = centre - RING_WIDTH / 2.0;
    let mut path = ShapePath::new();
    let steps = ((share * ARC_STEPS as f32).ceil() as usize).max(1);
    for step in 0..=steps {
        let angle = share * step as f32 / steps as f32 * std::f32::consts::TAU
            - std::f32::consts::FRAC_PI_2;
        let (x, y) = (centre + r * angle.cos(), centre + r * angle.sin());
        if step == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path
}

/// A job's ring: the track, the arc (grey while paused) and its middle.
pub fn ring(
    frame: &Frame<'_, '_>,
    key: Key,
    size: f32,
    share: Option<f32>,
    paused: bool,
    centre: RingCentre,
) -> View {
    let tone = if paused { Role::TextLo } else { Role::Accent };
    let parts = vec![
        DrawPart {
            shape: DrawShape::Line {
                path: arc(size, 0.9999),
                width: RING_WIDTH,
            },
            ink: Ink::of(Role::ControlFill),
        },
        DrawPart {
            shape: DrawShape::Line {
                path: arc(size, share.unwrap_or(UNKNOWN_SHARE).clamp(0.01, 0.9999)),
                width: RING_WIDTH,
            },
            ink: Ink::of(tone),
        },
    ];
    let mut draw = view::draw(Key::named("ring-arc"), parts)
        .size(size, size)
        .absolute(0.0, 0.0);
    draw.style.position = Position::Absolute;
    let mut node = frame.centre(view::col(key)).size(size, size).child(draw);
    node.style.position = Position::Relative;
    let inner = size * 0.45;
    match (centre, paused) {
        (RingCentre::Count(n), _) => node.child(view::text(
            Key::named("ring-count"),
            &n.to_string(),
            frame.text(11.0, Weight::Semibold, Role::TextHi),
        )),
        (RingCentre::Empty, _) => node,
        (RingCentre::Icon(_), true) => {
            node.child(view::icon(Key::named("ring-icon"), "media-pause", inner).tint(Role::TextLo))
        }
        (RingCentre::Icon(icon), false) => {
            node.child(view::icon(Key::named("ring-icon"), icon, inner).tint(Role::TextHi))
        }
    }
}

fn job_row(frame: &Frame<'_, '_>, jobs: &[JobRow], lit: bool) -> View {
    let paused = jobs.iter().all(|j| j.paused);
    let mut row = frame
        .middle(view::row(job_row_key()))
        .size(COLUMN_WIDTH, JOB_ROW_HEIGHT)
        .gap(spacing::SM)
        .radius(10.0)
        .plate(Plate::Row)
        .label(tip(jobs))
        .interactive()
        .focusable()
        .child(ring(
            frame,
            Key::named("siderita-info-job-ring"),
            JOB_RING,
            mean_share(jobs),
            paused,
            RingCentre::Empty,
        ))
        .child(view::text(
            Key::named("siderita-info-job-label"),
            &cut(&summary(jobs), false),
            frame.text(
                frame.cx.theme.type_scale.row_secondary,
                Weight::Regular,
                Role::TextHi,
            ),
        ));
    if lit {
        row = row.fill(Role::ControlHover);
    }
    row
}

/// The callout's height for `jobs`.
pub fn callout_height(jobs: &[JobRow]) -> f32 {
    let inner = match jobs {
        [one] => {
            let bar = if one.share.is_some() {
                BAR_HEIGHT + 4.0 + CALLOUT_GAP
            } else {
                0.0
            };
            LINE + LINE + SMALL_LINE + bar + 6.0 + CALLOUT_BUTTON + 3.0 * CALLOUT_GAP
        }
        many => many.len() as f32 * CALLOUT_ROW + (many.len().saturating_sub(1)) as f32,
    };
    inner + 2.0 * CALLOUT_PAD.1
}

fn callout_buttons(frame: &Frame<'_, '_>, job: &JobRow) -> [View; 2] {
    let (icon, label) = if job.paused {
        ("media-play", copy::JOB_RESUME)
    } else {
        ("media-pause", copy::JOB_PAUSE)
    };
    [
        frame.button(
            pause_key(job.id),
            icon,
            label.to_owned(),
            CALLOUT_BUTTON,
            Tone::Ghost,
            true,
        ),
        frame.button(
            cancel_key(job.id),
            "x",
            copy::JOB_CANCEL.to_owned(),
            CALLOUT_BUTTON,
            Tone::Ghost,
            true,
        ),
    ]
}

/// The callout of the jobs, its bottom edge `CALLOUT_LIFT` over `anchor`
/// (the info panel, or the capsule under 820).
pub fn callout(frame: &Frame<'_, '_>, jobs: &[JobRow], anchor: Rect) -> View {
    let width = if jobs.len() == 1 {
        CALLOUT_ONE
    } else {
        CALLOUT_MANY
    };
    let height = callout_height(jobs);
    let inner = width - 2.0 * CALLOUT_PAD.0;
    let scale = &frame.cx.theme.type_scale;
    let fit = |text: &str| {
        fit_end(text, inner, |t: &str| {
            t.chars().count() as f32 * GLYPH_WIDTH
        })
    };
    let mut node = frame
        .relative(view::col(callout_key()))
        .size(width, height)
        .fill(Role::GlassTint)
        .stroke(Role::HairlineFloating)
        .radius(radius::LG)
        .padding_xy(CALLOUT_PAD.0, CALLOUT_PAD.1)
        .gap(CALLOUT_GAP)
        .absolute(anchor.x, anchor.y - CALLOUT_LIFT - height);
    if let [job] = jobs {
        node = node
            .child(view::text(
                Key::named("siderita-job-verb"),
                &job.verb,
                frame.text(scale.row_secondary, Weight::Semibold, Role::TextHi),
            ))
            .child(view::text(
                Key::named("siderita-job-name"),
                &fit(&job.name),
                frame.text(scale.row_secondary, Weight::Regular, Role::TextHi),
            ))
            .child(view::text(
                Key::named("siderita-job-detail"),
                &job.detail,
                frame.text(scale.caption, Weight::Regular, Role::TextLo),
            ));
        if let Some(share) = job.share {
            node = node.child(
                view::row(Key::named("siderita-job-bar"))
                    .size(inner, BAR_HEIGHT)
                    .radius(BAR_HEIGHT / 2.0)
                    .fill(Role::ControlFill)
                    .child(
                        view::col(Key::named("siderita-job-bar-fill"))
                            .size(inner * share.clamp(0.0, 1.0), BAR_HEIGHT)
                            .radius(BAR_HEIGHT / 2.0)
                            .fill(if job.paused {
                                Role::TextLo
                            } else {
                                Role::Accent
                            }),
                    ),
            );
        }
        let [pause, cancel] = callout_buttons(frame, job);
        let mut buttons = view::row(Key::named("siderita-job-buttons"))
            .width(inner)
            .gap(4.0)
            .child(pause)
            .child(cancel);
        buttons.style.justify_content = JustifyContent::FLEX_END;
        return node.child(buttons);
    }
    for (i, job) in jobs.iter().enumerate() {
        if i > 0 {
            node = node.child(
                view::col(Key::indexed("siderita-job-divider", i as u64))
                    .size(inner, 1.0)
                    .fill(Role::Divider),
            );
        }
        let [pause, cancel] = callout_buttons(frame, job);
        let mut row = view::row(Key::indexed("siderita-job-row", job.id))
            .size(inner, CALLOUT_ROW)
            .gap(spacing::SM)
            .child(ring(
                frame,
                Key::named("ring"),
                CALLOUT_RING,
                job.share,
                job.paused,
                RingCentre::Icon(job.icon),
            ))
            .child(
                view::col(Key::named("text"))
                    .grow()
                    .child(view::text(
                        Key::named("verb"),
                        &job.verb,
                        frame.text(scale.row_secondary, Weight::Regular, Role::TextHi),
                    ))
                    .child(view::text(
                        Key::named("detail"),
                        &job.detail,
                        frame.text(scale.caption, Weight::Regular, Role::TextLo),
                    )),
            )
            .child(pause)
            .child(cancel);
        row.style.align_items = AlignItems::CENTER;
        node = node.child(row);
    }
    node
}
