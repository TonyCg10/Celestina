//! The trim's views: the bar, the film, the clocks, the track, the notice,
//! the play or saving row and the close question.

use celestina_app::{
    controls::{button, button_with_icon, icon_button, ButtonKind, ImageHandle, Label},
    ViewCx,
};
use celestina_paint::{Rect, Role, TextStyle, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{
    view, ButtonMask, CursorShape, DrawPart, DrawShape, Ink as Wash, Key, PointerSpec, View,
};
use taffy::{AlignItems, JustifyContent};

use super::{
    cancel_key, play_key,
    track::{self, Geometry, DIM, FRAME_BORDER, GRIP, HANDLE, STILLS, TRACK_HEIGHT},
    track_key, Handle, Trim, BOTTOM, CLOCKS_HEIGHT, PLAY, PROGRESS,
};
use crate::edit::tools::Control;
use crate::trim_copy as words;

/// Between the name and the measures in the bar.
const HEADING_GAP: f32 = 10.0;
/// The hairline between the bar's groups.
const BAR_DIVIDER: (f32, f32) = (1.0, 16.0);

impl Trim {
    /// The trim over a window of `cx.size`; `film` is the player's picture.
    pub fn view(&self, cx: &ViewCx<'_>, film: Option<ImageHandle>) -> View {
        let (w, h) = cx.size;
        let mut root = view::col(Key::named("fluorita-trim-root"))
            .size(w, h)
            .fill(Role::Canvas)
            .child(self.bar(cx));
        let top = cx.theme.metrics.title_band;
        let side = cx.theme.spacing.lg;
        root = root.child(self.film_view(film, (w, h), cx));
        let block = h - BOTTOM;
        let inner = (w - 2.0 * side).max(0.0);
        self.width.set(inner);
        root = root.child(self.clocks(cx, inner).absolute(side, block.max(top)));
        root = root.child(
            self.track_view(inner, cx.theme.metrics.radius.sm)
                .absolute(side, block + CLOCKS_HEIGHT + 8.0),
        );
        let notice_y = block + CLOCKS_HEIGHT + 8.0 + TRACK_HEIGHT + 8.0;
        root = root.child(self.notice_view(cx, inner).absolute(side, notice_y));
        let bottom = h - side - PLAY;
        root.child(self.controls_view(cx, (w, bottom)))
    }

    fn bar(&self, cx: &ViewCx<'_>) -> View {
        let style = |role, size, weight| TextStyle {
            size,
            weight,
            tabular: false,
            role,
        };
        let mut title = view::row(Key::named("fluorita-trim-heading"))
            .gap(HEADING_GAP)
            .child(
                view::text(
                    Key::named("fluorita-trim-title"),
                    &self.name,
                    style(Role::TextHi, cx.theme.type_scale.title, Weight::Semibold),
                )
                .max_width((cx.size.0 / 2.0).max(0.0))
                .elide_middle()
                .min_width(0.0),
            )
            .min_width(0.0);
        if !self.length.is_zero() {
            title = title.child(view::text(
                Key::named("fluorita-trim-measures"),
                &words::measures(self.length, self.fps),
                style(Role::TextLo, cx.theme.type_scale.caption, Weight::Regular),
            ));
        }
        title.style.align_items = AlignItems::CENTER;
        let mut spacer = view::row(Key::named("fluorita-trim-spacer")).grow();
        spacer.style.align_items = AlignItems::CENTER;
        let on = self.is_edited() && !self.saving;
        let mut bar = view::row(Key::named("fluorita-trim-bar"))
            .height(cx.theme.metrics.title_band)
            .gap(cx.theme.spacing.sm)
            .padding_xy(cx.theme.spacing.lg, 0.0)
            .child(title)
            .child(spacer)
            .child(button(
                Control::SaveEdited.key(),
                crate::editor_copy::SAVE_EDITED,
                ButtonKind::Normal,
                on,
                cx,
            ))
            .child(button(
                Control::SaveBoth.key(),
                crate::editor_copy::SAVE_BOTH,
                ButtonKind::Main,
                on,
                cx,
            ))
            .child(
                view::col(Key::named("fluorita-trim-bar-divider"))
                    .size(BAR_DIVIDER.0, BAR_DIVIDER.1)
                    .fill(Role::Divider),
            )
            .child(icon_button(
                Control::Close.key(),
                "x",
                Label::new(crate::editor_copy::CLOSE).key("Ctrl+W"),
                !self.saving,
                cx,
            ));
        bar.style.align_items = AlignItems::CENTER;
        bar
    }

    fn film_view(&self, film: Option<ImageHandle>, window: (f32, f32), cx: &ViewCx<'_>) -> View {
        let (side, top) = (cx.theme.spacing.lg, cx.theme.metrics.title_band);
        let room = (
            (window.0 - 2.0 * side).max(0.0),
            (window.1 - top - BOTTOM).max(0.0),
        );
        let mut stage = view::col(Key::named("fluorita-trim-room"))
            .size(room.0, room.1)
            .clip()
            .absolute(side, top);
        if let Some(film) = film {
            let (fw, fh) = (film.size.0.max(1) as f32, film.size.1.max(1) as f32);
            let fit = (room.0 / fw).min(room.1 / fh);
            let (pw, ph) = (fw * fit, fh * fit);
            stage = stage.child(
                view::picture(Key::named("fluorita-trim-film"), film.id, film.size, 0.0)
                    .size(pw, ph)
                    .at_once()
                    .absolute((room.0 - pw) / 2.0, (room.1 - ph) / 2.0),
            );
        }
        stage
    }

    fn clocks(&self, cx: &ViewCx<'_>, width: f32) -> View {
        let label = |name: &'static str, text: &str| {
            view::text(
                Key::named(name),
                text,
                TextStyle {
                    size: cx.theme.type_scale.caption,
                    weight: Weight::Regular,
                    tabular: false,
                    role: Role::TextLo,
                },
            )
        };
        let value = |name: &'static str, text: &str| {
            view::text(
                Key::named(name),
                text,
                TextStyle {
                    size: cx.theme.type_scale.body,
                    weight: Weight::Semibold,
                    tabular: true,
                    role: Role::TextHi,
                },
            )
        };
        let group = |name: &'static str, tag: &'static str, caption: &str, text: &str| {
            let mut group = view::row(Key::named(name))
                .gap(cx.theme.spacing.sm)
                .child(label(tag, caption))
                .child(value(tag, text));
            group.style.align_items = AlignItems::CENTER;
            group
        };
        let kept = words::kept(self.end.saturating_sub(self.start));
        let mut row = view::row(Key::named("fluorita-trim-clocks"))
            .size(width, CLOCKS_HEIGHT)
            .child(group(
                "fluorita-trim-clock-start",
                "fluorita-trim-start",
                words::START,
                &words::clock(self.start),
            ))
            .child(value("fluorita-trim-kept", &kept))
            .child(group(
                "fluorita-trim-clock-end",
                "fluorita-trim-end",
                words::END,
                &words::clock(self.end),
            ));
        row.style.justify_content = JustifyContent::SPACE_BETWEEN;
        row.style.align_items = AlignItems::CENTER;
        row
    }

    fn track_view(&self, width: f32, round: f32) -> View {
        let geometry = Geometry::new(width, self.length);
        let mut track = view::col(Key::named("fluorita-trim-track-box")).size(width, TRACK_HEIGHT);
        let backing = view::col(Key::named("fluorita-trim-backing"))
            .size(geometry.inner(), TRACK_HEIGHT)
            .fill(Role::ControlFill)
            .absolute(HANDLE, 0.0);
        track = track.child(backing);
        for (index, still) in self.stills.shown.iter().enumerate().take(STILLS) {
            let rect = geometry.still(index);
            track = track.child(
                view::picture(
                    Key::indexed("fluorita-trim-still", index as u64),
                    still.id,
                    still.size,
                    0.0,
                )
                .size(rect.w, rect.h)
                .absolute(rect.x, rect.y),
            );
        }
        let (before, after) = geometry.dims(self.start, self.end);
        for (name, rect) in [
            ("fluorita-trim-dim-before", before),
            ("fluorita-trim-dim-after", after),
        ] {
            if let Some(rect) = rect {
                track = track.child(
                    view::col(Key::named(name))
                        .size(rect.w, rect.h)
                        .fill(Role::Canvas)
                        .opacity(DIM)
                        .absolute(rect.x, rect.y),
                );
            }
        }
        let start = geometry.start_handle(self.start);
        let end = geometry.end_handle(self.end);
        let frame = Rect {
            x: start.x,
            y: 0.0,
            w: end.x + HANDLE - start.x,
            h: TRACK_HEIGHT,
        };
        let mut parts = vec![DrawPart {
            shape: DrawShape::Edge {
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    w: frame.w,
                    h: frame.h,
                },
                radius: round,
                width: FRAME_BORDER,
            },
            ink: Wash::of(Role::Accent),
        }];
        for (rect, edge) in [(start, 0.0), (end, frame.w - HANDLE)] {
            let _ = rect;
            parts.push(DrawPart {
                shape: DrawShape::Fill {
                    rect: Rect {
                        x: edge,
                        y: 0.0,
                        w: HANDLE,
                        h: TRACK_HEIGHT,
                    },
                    radius: round,
                },
                ink: Wash::of(Role::Accent),
            });
            parts.push(DrawPart {
                shape: DrawShape::Fill {
                    rect: Rect {
                        x: edge + (HANDLE - GRIP.0) / 2.0,
                        y: (TRACK_HEIGHT - GRIP.1) / 2.0,
                        w: GRIP.0,
                        h: GRIP.1,
                    },
                    radius: GRIP.0 / 2.0,
                },
                ink: Wash::of(Role::AccentInk),
            });
        }
        track = track.child(
            view::draw(Key::named("fluorita-trim-frame"), parts)
                .size(frame.w, frame.h)
                .absolute(frame.x, frame.y),
        );
        if let Some(at) = self.position {
            let head = geometry.playhead(at);
            track = track.child(
                view::col(Key::named("fluorita-trim-playhead"))
                    .size(head.w, head.h)
                    .radius(head.w / 2.0)
                    .fill(Role::TextHi)
                    .absolute(head.x, head.y),
            );
        }
        let area = |key: Key, rect: Rect, cursor: CursorShape, focusable: bool| {
            view::pointer_area(
                key,
                PointerSpec {
                    cursor,
                    buttons: ButtonMask::LEFT,
                    focusable,
                    ..PointerSpec::default()
                },
            )
            .size(rect.w, rect.h)
            .absolute(rect.x, rect.y)
        };
        track = track.child(
            area(
                track_key(),
                Rect {
                    x: 0.0,
                    y: -track::PLAYHEAD_OVERSHOOT,
                    w: width,
                    h: TRACK_HEIGHT + 2.0 * track::PLAYHEAD_OVERSHOOT,
                },
                self.cursor(),
                true,
            )
            .label(words::TRACK),
        );
        track
            .child(
                area(Handle::Start.key(), start, CursorShape::EwResize, true)
                    .label(words::START_HANDLE),
            )
            .child(
                area(Handle::End.key(), end, CursorShape::EwResize, true).label(words::END_HANDLE),
            )
    }

    fn notice_view(&self, cx: &ViewCx<'_>, width: f32) -> View {
        let mut row = view::row(Key::named("fluorita-trim-notice-row")).size(width, CLOCKS_HEIGHT);
        row.style.justify_content = JustifyContent::CENTER;
        row.style.align_items = AlignItems::CENTER;
        if self.notice.is_empty() {
            return row;
        }
        row.child(view::text(
            Key::named("fluorita-trim-container-notice"),
            &self.notice,
            TextStyle {
                size: cx.theme.type_scale.caption,
                weight: Weight::Regular,
                tabular: false,
                role: Role::Warning,
            },
        ))
    }

    /// The play button, or while saving the progress and its cancel.
    fn controls_view(&self, cx: &ViewCx<'_>, at: (f32, f32)) -> View {
        let mut row = view::row(Key::named("fluorita-trim-controls"))
            .size(at.0, PLAY)
            .gap(cx.theme.spacing.sm)
            .absolute(0.0, at.1);
        row.style.justify_content = JustifyContent::CENTER;
        row.style.align_items = AlignItems::CENTER;
        if self.saving {
            return row
                .child(view::text(
                    Key::named("fluorita-trim-saving"),
                    words::SAVING,
                    TextStyle {
                        size: cx.theme.type_scale.body,
                        weight: Weight::Semibold,
                        tabular: false,
                        role: Role::TextHi,
                    },
                ))
                .child(
                    view::row(Key::named("fluorita-trim-progress"))
                        .size(PROGRESS.0, PROGRESS.1)
                        .radius(PROGRESS.1 / 2.0)
                        .fill(Role::ControlFill)
                        .child(
                            view::col(Key::named("fluorita-trim-progress-fill"))
                                .size(PROGRESS.0 * self.share, PROGRESS.1)
                                .radius(PROGRESS.1 / 2.0)
                                .fill(Role::Accent),
                        ),
                )
                .child(button_with_icon(
                    cancel_key(),
                    "circle-stop",
                    words::CANCEL,
                    ButtonKind::Normal,
                    true,
                    cx,
                ));
        }
        let (icon, label) = if self.playing {
            ("pause", words::PAUSE)
        } else {
            ("play", words::PLAY)
        };
        let enabled = !self.length.is_zero();
        row.child(
            view::col(play_key())
                .size(PLAY, PLAY)
                .radius(PLAY / 2.0)
                .fill(Role::TextHi)
                .opacity(if enabled { 1.0 } else { 0.4 })
                .label(Label::new(label).key("Espacio").text(enabled))
                .child(
                    view::icon(Key::named("fluorita-trim-play-icon"), icon, icon::MD)
                        .tint(Role::Canvas),
                )
                .with_centred()
                .interactive_if(enabled),
        )
    }

    /// The base modal's content: the close question.
    pub fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.leaving.then(|| {
            crate::edit::unsaved_question(
                "fluorita-trim-modal",
                &self.name,
                [
                    Control::Discard.key(),
                    Control::SaveEdited.key(),
                    Control::SaveBoth.key(),
                ],
                cx,
            )
        })
    }
}

trait Centred {
    fn with_centred(self) -> Self;
    fn interactive_if(self, on: bool) -> Self;
}

impl Centred for View {
    fn with_centred(mut self) -> Self {
        self.style.align_items = AlignItems::CENTER;
        self.style.justify_content = JustifyContent::CENTER;
        self
    }

    fn interactive_if(self, on: bool) -> Self {
        if on {
            self.interactive().focusable()
        } else {
            self
        }
    }
}
