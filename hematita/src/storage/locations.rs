//! The starting points: every mounted filesystem a person keeps files on,
//! with its name, its mount point and how full it is (the Qt build's
//! `LocationList.qml`; the approved preview's locations board).

use celestina_app::{
    list::{list, Rows},
    Glide, Key, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, opacity, radius};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Plate};
use hematita_engine::locations::{Location, LocationKind};
use std::time::Duration;
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto};

use super::{locations_key, Storage};
use crate::{
    copy::storage as words,
    marks,
    processes::table::{size_text, text_style},
};

/// The width of the fill column, px at text scale 1. Token candidate.
const USAGE_WIDTH: f32 = 160.0;

/// How long the fill takes to reach a new reading.
const METER_GLIDE: Duration = Duration::from_millis(200);

pub fn row_key(at: usize) -> Key {
    Key::indexed("hematita-storage-location", at as u64)
}

/// The icon of a kind of location.
fn glyph(kind: LocationKind) -> &'static str {
    match kind {
        LocationKind::System => "monitor",
        LocationKind::Home => "go-home",
        LocationKind::Disk => "hard-drive",
    }
}

/// The name a location shows: the system and home are named by the page, a
/// disk by its model or mount point.
pub fn shown_name(location: &Location) -> &str {
    match location.kind {
        LocationKind::System => words::SYSTEM,
        LocationKind::Home => words::HOME,
        LocationKind::Disk => &location.name,
    }
}

/// How full a location is, 0..1.
pub fn share(location: &Location) -> f32 {
    if location.total == 0 {
        0.0
    } else {
        (location.used as f64 / location.total as f64).clamp(0.0, 1.0) as f32
    }
}

impl Storage {
    pub(super) fn location_row_of(&self, key: Key) -> Option<usize> {
        (0..self.locations.len()).find(|&at| row_key(at) == key)
    }

    /// The locations in one card, `size` (width, height).
    pub(super) fn locations_view(&self, size: (f32, f32), cx: &ViewCx<'_>) -> View {
        let inner = (
            (size.0 - 2.0 * cx.theme.metrics.plate_padding).max(0.0),
            (size.1 - 2.0 * cx.theme.metrics.plate_padding).max(0.0),
        );
        self.viewport.set(inner.1);
        let focused = cx.lit(locations_key()).focused;
        let cursor = self.location_list.cursor();
        let body = list(
            locations_key(),
            &self.location_list,
            Rows::Uniform {
                count: self.locations.len(),
                height: cx.theme.metrics.large_row,
            },
            inner.1,
            |at| match self.locations.get(at) {
                Some(location) => {
                    location_row(at, location, inner.0, focused && cursor == Some(at), cx)
                }
                None => view::row(row_key(at)).height(cx.theme.metrics.large_row),
            },
        );
        view::col(Key::named("hematita-storage-locations-card"))
            .size(size.0, size.1)
            .fill(Role::Card)
            .glass_plate()
            .radius(cx.theme.radius_lg)
            .padding(cx.theme.metrics.plate_padding)
            .child(body)
    }
}

fn location_row(at: usize, location: &Location, width: f32, cursor: bool, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let part = |n: u64| Key::indexed("hematita-storage-location-cell", (at as u64) * 8 + n);
    let usage_width = USAGE_WIDTH * cx.text_scale;
    let md = theme.spacing.md;
    let xs = theme.spacing.xs;
    let room = (width - 2.0 * md - icon::SM - usage_width - 2.0 * md).max(0.0);
    let title = text_style(
        theme.type_scale.row_title,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let caption = text_style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let fill = cx.glide(part(0), 0, share(location), Glide::standard(METER_GLIDE));
    let meter = view::draw(
        part(0),
        vec![
            DrawPart {
                shape: DrawShape::Fill {
                    rect: celestina_app::Rect {
                        x: 0.0,
                        y: 0.0,
                        w: room,
                        h: xs,
                    },
                    radius: radius::PILL,
                },
                ink: Ink::of(Role::ControlFill),
            },
            DrawPart {
                shape: DrawShape::Fill {
                    rect: celestina_app::Rect {
                        x: 0.0,
                        y: 0.0,
                        w: room * fill,
                        h: xs,
                    },
                    radius: radius::PILL,
                },
                ink: Ink::of(Role::GlyphAccentAmber),
            },
        ],
    )
    .size(room, xs);
    let mut labels = view::col(part(1)).width(room).gap(xs).children([
        view::text(part(2), shown_name(location), title)
            .elide()
            .max_width(room)
            .min_width(0.0),
        view::text(part(3), &location.path.to_string_lossy(), caption)
            .elide_middle()
            .max_width(room)
            .min_width(0.0),
        meter,
    ]);
    labels.style.justify_content = JustifyContent::CENTER;
    let usage = if location.total > 0 {
        words::usage(
            &size_text(location.used as f64),
            &size_text(location.total as f64),
        )
    } else {
        String::new()
    };
    let mut spacer = view::row(part(4)).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut node = view::row(row_key(at))
        .width(width)
        .height(cx.theme.metrics.large_row)
        .radius(cx.theme.radius_md)
        .plate(Plate::Row)
        .gap(md)
        .padding_xy(md, 0.0)
        .interactive()
        .clip()
        .children([
            view::icon(part(5), glyph(location.kind), icon::SM).tint(Role::TextLo),
            labels,
            spacer,
            view::text(
                part(6),
                &usage,
                text_style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    true,
                    Role::TextLo,
                ),
            )
            .elide()
            .max_width(usage_width)
            .min_width(0.0),
        ]);
    node.style.align_items = AlignItems::CENTER;
    if !location.readable {
        // A location this user cannot read is shown but not entered.
        node = node.opacity(opacity::UNAVAILABLE_CONTENT);
    }
    if cursor {
        node = marks::selected(node, theme);
    }
    node
}
