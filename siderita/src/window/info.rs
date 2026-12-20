//! The info panel under the side panel: a heading by location and
//! selection, the primary text and detail lines (`siderita-qt-batch3.md` §E),
//! and the parts of the running jobs: their rings and the card a job pill
//! opens into (`pills.rs`).

use std::time::Duration;

use celestina_app::{Glide, Key, Rect};
use celestina_paint::{Role, ShapePath, TextStyle, Weight};
use celestina_tokens::generated::{control, radius, size, spacing};
use celestina_ui::{fit_end, fit_middle, view, DrawPart, DrawShape, Ink, View};
use taffy::{AlignItems, Position};

use super::{
    views::{format_date_compact, format_size, Entry},
    Frame, Location,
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

/// The panel in `rect`.
pub fn panel(frame: &Frame<'_, '_>, info: &Info, rect: Rect) -> View {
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
    frame
        .relative(view::col(key()))
        .size(rect.w, rect.h)
        .fill(Role::Card)
        .stroke(Role::HairlineCard)
        .radius(PANEL_RADIUS)
        .padding_xy(COLUMN_X, TOP)
        .absolute(rect.x, rect.y)
        .child(column)
}

const RING_WIDTH: f32 = 3.0;
/// Segments of a full ring's arc.
const ARC_STEPS: usize = 48;
/// The arc of a job whose end cannot be known.
const UNKNOWN_SHARE: f32 = 0.25;
/// The callout: 264 for one job, 300 for several (token candidates).
const CALLOUT_ONE: f32 = 264.0;
const CALLOUT_MANY: f32 = 300.0;
/// The callout is a menu: its padding, the header's padding and the row.
const CALLOUT_PAD: f32 = control::MENU_PADDING;
const HEADER_PAD: (f32, f32, f32) = (8.0, 12.0, 10.0);
const CALLOUT_GAP: f32 = 3.0;
/// The bar's margins above and below it.
const BAR_MARGIN: (f32, f32) = (4.0, 2.0);
/// The menus' separator row.
const SEPARATOR: f32 = 9.0;
const ROW_ICON: f32 = 18.0;
/// The pointer plate's mix, as the suite's menus have it.
const PLATE_GLIDE: Duration = Duration::from_millis(100);
/// How a ring's arc and a job's bar follow a new share.
const SHARE_GLIDE: Duration = Duration::from_millis(200);
const BAR_HEIGHT: f32 = 4.0;
/// Line heights of the callout's texts (fixed-advance layout).
const LINE: f32 = 16.0;
const SMALL_LINE: f32 = 14.0;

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
    let share = share.map(|share| frame.cx.glide(key, 0, share, Glide::standard(SHARE_GLIDE)));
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

/// A job's header: its texts and, when its end is known, the bar.
fn header_height(job: &JobRow) -> f32 {
    let bar = if job.share.is_some() {
        BAR_MARGIN.0 + BAR_HEIGHT + BAR_MARGIN.1 + CALLOUT_GAP
    } else {
        0.0
    };
    HEADER_PAD.0 + LINE + CALLOUT_GAP + LINE + CALLOUT_GAP + bar + SMALL_LINE + HEADER_PAD.2
}

/// A job's block: the header, a separator and the two rows.
fn job_height(job: &JobRow) -> f32 {
    header_height(job) + SEPARATOR + 2.0 * size::CONTROL_HEIGHT
}

/// The callout's height for `jobs`: the menu's padding, each job's block and
/// a separator between them.
pub fn callout_height(jobs: &[JobRow]) -> f32 {
    let blocks: f32 = jobs.iter().map(job_height).sum();
    let between = jobs.len().saturating_sub(1) as f32 * SEPARATOR;
    blocks + between + 2.0 * CALLOUT_PAD
}

/// The callout's size for `jobs`: 264 wide for one job, 300 for several.
pub fn callout_size(jobs: &[JobRow]) -> (f32, f32) {
    let width = if jobs.len() == 1 {
        CALLOUT_ONE
    } else {
        CALLOUT_MANY
    };
    (width, callout_height(jobs))
}

/// The rows of the callout in the order the arrows walk them.
pub fn row_keys(jobs: &[JobRow]) -> Vec<Key> {
    jobs.iter()
        .flat_map(|job| [pause_key(job.id), cancel_key(job.id)])
        .collect()
}

fn separator(key: Key, width: f32) -> View {
    let mut row = view::row(key).size(width, SEPARATOR).padding_xy(12.0, 0.0);
    row.style.align_items = AlignItems::CENTER;
    row.style.flex_shrink = 0.0;
    row.child(
        view::col(Key::named("siderita-job-rule"))
            .height(1.0)
            .grow()
            .fill(Role::Divider),
    )
}

/// A menu row: control height, menu-row radius, its plate the pointer's
/// state glided over 100 ms (the toolkit's menu row is private).
fn menu_row(frame: &Frame<'_, '_>, key: Key, icon: &'static str, label: &str) -> View {
    let cx = frame.cx;
    let lit = cx.lit(key);
    let glide = Glide::linear(PLATE_GLIDE);
    let amount = |on: bool| if on { 1.0 } else { 0.0 };
    let hover = cx.glide(key, 0, amount(lit.hovered || lit.focused), glide);
    let press = cx.glide(key, 1, amount(lit.pressed), glide);
    let ink = Ink::mixed(Role::SurfaceHover, Role::ControlPressed, press).alpha(hover.max(press));
    let mut row = view::draw(
        key,
        vec![DrawPart {
            shape: DrawShape::Plate {
                radius: control::MENU_ROW_RADIUS,
            },
            ink,
        }],
    )
    .radius(control::MENU_ROW_RADIUS)
    .height(size::CONTROL_HEIGHT)
    .padding_xy(cx.theme.spacing.md, 0.0)
    .gap(cx.theme.spacing.sm)
    .child(view::icon(Key::named("siderita-job-row-icon"), icon, ROW_ICON).tint(Role::TextHi))
    .child(view::text(
        Key::named("siderita-job-row-label"),
        label,
        frame.text(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
    ))
    .interactive()
    .focusable();
    row.style.align_items = AlignItems::CENTER;
    row.style.flex_shrink = 0.0;
    row
}

/// What the card a job pill opens into holds for `jobs`, at its full size;
/// the pill draws the glass around it. Each job has a header nobody presses
/// and two menu rows.
pub fn callout(frame: &Frame<'_, '_>, jobs: &[JobRow]) -> View {
    let (width, height) = callout_size(jobs);
    let inner = width - 2.0 * CALLOUT_PAD;
    let text_room = inner - 2.0 * HEADER_PAD.1;
    let scale = &frame.cx.theme.type_scale;
    let fit = |text: &str| {
        fit_end(text, text_room, |t: &str| {
            t.chars().count() as f32 * GLYPH_WIDTH
        })
    };
    let mut node = view::col(callout_key())
        .size(width, height)
        .fades_in()
        .padding(CALLOUT_PAD);
    node.style.flex_shrink = 0.0;
    for (i, job) in jobs.iter().enumerate() {
        if i > 0 {
            node = node.child(separator(Key::indexed("siderita-job-split", job.id), inner));
        }
        let id = job.id;
        let mut header = view::col(Key::indexed("siderita-job-header", id))
            .height(header_height(job))
            .padding_sides(HEADER_PAD.0, HEADER_PAD.1, HEADER_PAD.2)
            .gap(CALLOUT_GAP)
            .child(view::text(
                Key::indexed("siderita-job-verb", id),
                &job.verb,
                frame.text(scale.row_secondary, Weight::Semibold, Role::TextHi),
            ))
            .child(view::text(
                Key::indexed("siderita-job-name", id),
                &fit(&job.name),
                frame.text(scale.row_secondary, Weight::Regular, Role::TextHi),
            ));
        if let Some(share) = job.share {
            let shown = frame.cx.glide(
                Key::indexed("siderita-job-bar", id),
                0,
                share.clamp(0.0, 1.0),
                Glide::standard(SHARE_GLIDE),
            );
            header = header.child(
                view::col(Key::indexed("siderita-job-bar-margin", id))
                    .padding_sides(BAR_MARGIN.0, 0.0, BAR_MARGIN.1)
                    .child(
                        view::row(Key::indexed("siderita-job-bar", id))
                            .size(text_room, BAR_HEIGHT)
                            .radius(BAR_HEIGHT / 2.0)
                            .fill(Role::ControlFill)
                            .child(
                                view::col(Key::indexed("siderita-job-bar-fill", id))
                                    .size(text_room * shown, BAR_HEIGHT)
                                    .radius(BAR_HEIGHT / 2.0)
                                    .fill(if job.paused {
                                        Role::TextLo
                                    } else {
                                        Role::Accent
                                    }),
                            ),
                    ),
            );
        }
        header = header.child(view::text(
            Key::indexed("siderita-job-detail", id),
            &job.detail,
            frame.text(scale.caption, Weight::Regular, Role::TextLo),
        ));
        let (icon, label) = if job.paused {
            ("media-play", copy::JOB_RESUME)
        } else {
            ("media-pause", copy::JOB_PAUSE)
        };
        header.style.flex_shrink = 0.0;
        node = node
            .child(header)
            .child(separator(Key::indexed("siderita-job-rule-row", id), inner))
            .child(menu_row(frame, pause_key(id), icon, label))
            .child(menu_row(frame, cancel_key(id), "x", copy::JOB_CANCEL));
    }
    node
}
