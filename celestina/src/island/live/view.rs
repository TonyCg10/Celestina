//! The live activities' view on the resting Island: a segment on each side of
//! the clock, the `+N`, the card below, the trace of what is collapsed, and
//! the action buttons the Island's pages share.

use celestina_app::{
    controls::{button, icon_button, tool_button, ButtonKind, Label},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_settings::island::{IslandSettings, Trace};
use celestina_shell::live::{Action, Activity, Kind, Layout, Place};
use celestina_tokens::generated::{border, control, icon, opacity};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, Plate, View, WaveShape};
use taffy::{JustifyContent, LengthPercentageAuto};

use super::{geometry::outline, sources::Privacy};
use crate::{
    copy,
    island::{
        state::{CAPSULE_H, PILL_H},
        view::{capsule_root, centred, text_style},
    },
};

/// The share of a ring drawn when the source gives no percentage.
const UNKNOWN_SHARE: f32 = 0.25;

/// What an activity's button asks for, of the ones it can have.
const ACTIONS: [Action; 13] = [
    Action::PlayPause,
    Action::Next,
    Action::Pause,
    Action::Resume,
    Action::Stop,
    Action::Discard,
    Action::Cancel,
    Action::Mute,
    Action::Answer,
    Action::HangUp,
    Action::Hide,
    Action::ToBar,
    Action::ToIsland,
];

/// The segment of activity `id` beside the clock: a click opens its card.
#[must_use]
pub fn segment_key(id: u64) -> Key {
    Key::indexed("live-segment", id)
}

/// The card under the line.
#[must_use]
pub fn card_key() -> Key {
    Key::named("live-card")
}

/// The `+N` of the activities without a side.
#[must_use]
pub fn more_key() -> Key {
    Key::named("live-more")
}

/// The button of `action` on activity `id`, on the Island at rest and on its
/// pages.
#[must_use]
pub fn action_key(id: u64, action: Action) -> Key {
    Key::indexed(
        match action {
            Action::PlayPause => "live-play-pause",
            Action::Next => "live-next",
            Action::Pause => "live-pause",
            Action::Resume => "live-resume",
            Action::Stop => "live-stop",
            Action::Discard => "live-discard",
            Action::Cancel => "live-cancel",
            Action::Mute => "live-mute",
            Action::Answer => "live-answer",
            Action::HangUp => "live-hang-up",
            Action::Hide => "live-hide",
            Action::ToBar => "live-to-bar",
            Action::ToIsland => "live-to-island",
        },
        id,
    )
}

/// The microphone's dot on the time's line.
#[must_use]
pub fn mic_key() -> Key {
    Key::named("live-mic")
}

/// The screen share's dot.
#[must_use]
pub fn screen_key() -> Key {
    Key::named("live-screen")
}

/// The button that mutes or unmutes the microphone.
#[must_use]
pub fn mute_key() -> Key {
    Key::named("live-mic-mute")
}

/// The button that stops the screen share.
#[must_use]
pub fn stop_share_key() -> Key {
    Key::named("live-screen-stop")
}

/// The action whose button on activity `id` is keyed `key`.
#[must_use]
pub fn action_of(id: u64, key: Key) -> Option<Action> {
    ACTIONS
        .into_iter()
        .find(|action| action_key(id, *action) == key)
}

/// What `action` is called on `activity`: its button's accessible name.
#[must_use]
pub fn action_name(activity: &Activity, action: Action) -> &'static str {
    match action {
        Action::PlayPause if activity.paused => copy::MEDIA_PLAY,
        Action::PlayPause => copy::MEDIA_PAUSE,
        Action::Next => copy::MEDIA_NEXT,
        Action::Pause => copy::RECORDING_PAUSE,
        Action::Resume => copy::RECORDING_RESUME,
        Action::Stop => copy::RECORDING_STOP,
        Action::Discard if activity.armed => copy::RECORDING_DISCARD_ARMED,
        Action::Discard => copy::RECORDING_DISCARD,
        Action::Cancel => copy::LIVE_CANCEL,
        Action::Mute => copy::LIVE_MUTE,
        Action::Answer => copy::LIVE_ANSWER,
        Action::HangUp => copy::LIVE_HANG_UP,
        Action::Hide => copy::LIVE_HIDE,
        Action::ToBar => copy::LIVE_TO_BAR,
        Action::ToIsland => copy::LIVE_TO_ISLAND,
    }
}

fn action_icon(activity: &Activity, action: Action) -> &'static str {
    match action {
        Action::PlayPause if activity.paused => "media-play",
        Action::PlayPause | Action::Pause => "media-pause",
        Action::Resume => "media-play",
        Action::Next => "media-skip-forward",
        Action::Stop => "circle-stop",
        Action::Discard => "user-trash",
        Action::Cancel => "x",
        Action::Mute => "media-volume-muted",
        Action::Answer => "phone-call",
        Action::HangUp => "phone-missed",
        Action::Hide => "minus",
        Action::ToBar => "external-link",
        Action::ToIsland => "undo",
    }
}

/// Whether `action` ends the activity or loses something of it.
fn ends(action: Action) -> bool {
    matches!(
        action,
        Action::Stop | Action::Discard | Action::Cancel | Action::HangUp
    )
}

/// `button`, its glyph in the danger ink when `action` ends the activity.
fn inked(mut button: View, action: Action) -> View {
    if ends(action) {
        button.children = button
            .children
            .into_iter()
            .map(|glyph| glyph.tint(Role::Danger))
            .collect();
    }
    button
}

/// The button of `action` on `activity`, for a card or a row.
#[must_use]
pub fn action_button(activity: &Activity, action: Action, cx: &ViewCx<'_>) -> View {
    let name = action_name(activity, action);
    let key = action_key(activity.id, action);
    inked(
        tool_button(
            key,
            action_icon(activity, action),
            Label::new(name),
            true,
            true,
            cx,
        ),
        action,
    )
}

/// The glyph that stands for a kind in a card or a row.
#[must_use]
pub fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Call => "phone",
        Kind::Recording => "video",
        Kind::Transfer => "bluetooth",
        Kind::Eject => "eject",
        Kind::Progress => "hourglass",
        Kind::Music => "music",
        Kind::Windows => "app-window",
    }
}

/// The accessible name of a segment: everything its card says, uncut.
fn name_of(activity: &Activity) -> String {
    let percent = activity.progress.map(copy::osd_percent);
    [
        Some(activity.title.as_str()),
        Some(activity.detail.as_str()),
        percent.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(", ")
}

/// What the resting Island shows of the activities.
#[derive(Clone, Copy, Debug)]
pub struct Shown<'a> {
    pub settings: &'a IslandSettings,
    pub activities: &'a [Activity],
    pub layout: Layout,
    /// The dots; none while the session is locked.
    pub privacy: Option<&'a Privacy>,
    /// The card under the line is the dots'.
    pub privacy_open: bool,
    /// The bright half of the pulse of what is recording or has no percentage.
    pub bright: bool,
    /// The clock's width and the card's, as the last layout measured them.
    pub clock_w: f32,
    pub card_w: f32,
}

impl Shown<'_> {
    fn of(&self, id: Option<u64>) -> Option<&Activity> {
        let id = id?;
        self.activities.iter().find(|activity| activity.id == id)
    }

    /// What pulses is dimmed in the pulse's low half.
    fn pulse(&self) -> f32 {
        if self.bright {
            1.0
        } else {
            opacity::DISABLED
        }
    }
}

/// A line of the glass's own: `w` by `h`.
fn hairline(name: &str, w: f32, h: f32) -> View {
    view::row(Key::named(name)).size(w, h).fill(Role::Divider)
}

/// The progress of `activity` around its glyph; a short arc that pulses while
/// the source gives none.
fn ring(shown: &Shown<'_>, activity: &Activity) -> View {
    let share = activity
        .progress
        .map_or(UNKNOWN_SHARE, |p| f32::from(p.min(100)) / 100.0);
    let mut ring = centred(view::draw(
        Key::named("live-ring"),
        progress_parts(icon::MD, icon::MD, 0.0, share),
    ))
    .size(icon::MD, icon::MD)
    .child(
        view::icon(
            Key::named("live-ring-icon"),
            kind_icon(activity.kind),
            icon::MD / 2.0,
        )
        .tint(Role::TextHi),
    );
    ring.style.justify_content = JustifyContent::CENTER;
    if activity.progress.is_none() {
        ring = ring.opacity(shown.pulse());
    }
    ring
}

/// A track and the first `share` of it, inside a pill `w` by `h`.
fn progress_parts(w: f32, h: f32, inset: f32, share: f32) -> Vec<DrawPart> {
    let line = |share: f32, role: Role| DrawPart {
        shape: DrawShape::Line {
            path: outline(w, h, inset + border::FOCUS / 2.0, share),
            width: border::FOCUS,
        },
        ink: Ink::of(role),
    };
    let mut parts = vec![line(1.0, Role::ControlFill)];
    if share > 0.0 {
        parts.push(line(share, Role::TextHi));
    }
    parts
}

/// What stands before a segment's text.
fn mark(shown: &Shown<'_>, activity: &Activity) -> View {
    match activity.kind {
        Kind::Recording => {
            let (role, opacity) = if activity.paused {
                (Role::TextLo, 1.0)
            } else {
                (Role::Danger, shown.pulse())
            };
            view::row(Key::named("live-dot"))
                .size(
                    control::STATUS_INDICATOR_SIZE,
                    control::STATUS_INDICATOR_SIZE,
                )
                .radius(control::STATUS_INDICATOR_SIZE / 2.0)
                .fill(role)
                .opacity(opacity)
        }
        Kind::Music => view::waves(
            Key::named("live-waves"),
            !activity.paused,
            WaveShape::Band {
                amplitude: icon::SM / 2.0,
            },
        )
        .size(icon::MD, icon::SM),
        Kind::Call => view::icon(Key::named("live-mark"), kind_icon(activity.kind), icon::SM)
            .tint(Role::TextHi),
        Kind::Windows => stack(shown.settings, activity),
        Kind::Transfer | Kind::Eject | Kind::Progress => ring(shown, activity),
    }
}

/// The cards of the kept windows' stack, the last one in front.
const STACK_CARDS: u8 = 3;

/// The kept windows: one card behind another, as many as there are windows up
/// to [`STACK_CARDS`], in the proportion of their thumbnails.
fn stack(settings: &IslandSettings, activity: &Activity) -> View {
    let cards = activity.detail.parse::<usize>().unwrap_or(1);
    let cards = cards.clamp(1, usize::from(STACK_CARDS)) as u8;
    let step = icon::SM / 9.0;
    let h = icon::SM / 2.0;
    let ratio = settings.windows_thumb_w as f32 / settings.windows_thumb_h.max(1) as f32;
    let w = (h * ratio).clamp(h / 2.0, h * 2.0);
    let back = f32::from(STACK_CARDS - 1) * step;
    view::row(Key::named("live-stack"))
        .size(w + back, h + back)
        .children((0..cards).map(|n| {
            // From the one at the back, up and to the right, to the front one.
            let away = f32::from(cards - 1 - n) * step;
            view::row(Key::indexed("live-stack-card", u64::from(n)))
                .size(w, h)
                .absolute(away, back - away)
                .radius(step)
                .fill(Role::Canvas)
                .stroke(Role::TextHi)
        }))
}

/// The one thing a segment says: the percentage, the recording's time, how
/// many windows are kept, or the title.
fn segment_text(activity: &Activity) -> String {
    match (activity.kind, activity.progress) {
        (Kind::Recording | Kind::Windows, _) => activity.detail.clone(),
        (Kind::Transfer | Kind::Eject | Kind::Progress, Some(percent)) => {
            copy::osd_percent(percent.min(100))
        }
        _ => activity.title.clone(),
    }
}

/// The buttons a segment has without opening its card.
fn segment_actions(activity: &Activity) -> Vec<Action> {
    if activity.kind != Kind::Recording {
        return Vec::new();
    }
    let mut list = activity.actions(Place::Island);
    list.retain(|a| matches!(a, Action::Pause | Action::Resume | Action::Stop));
    list
}

/// `activity` beside the clock, its text cut at `segment_max_w`.
fn segment(shown: &Shown<'_>, activity: &Activity, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let text = view::text(
        Key::named("live-text"),
        &segment_text(activity),
        text_style(theme.type_scale.body, Weight::Semibold, true, Role::TextHi),
    )
    .elide()
    .min_width(0.0);
    let buttons = segment_actions(activity).into_iter().map(|action| {
        inked(
            icon_button(
                action_key(activity.id, action),
                action_icon(activity, action),
                Label::new(action_name(activity, action)),
                true,
                cx,
            ),
            action,
        )
        .shrink(0.0)
    });
    let mut node = centred(view::row(segment_key(activity.id)))
        .height(CAPSULE_H)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.sm)
        .radius(theme.radius_lg)
        .shrink(0.0)
        .interactive()
        .focusable()
        .plate(Plate::Piece)
        .label(name_of(activity))
        .child(mark(shown, activity).shrink(0.0))
        .child(text)
        .children(buttons);
    node.style.max_size.width = LengthPercentageAuto::length(shown.settings.segment_max_w as f32);
    node
}

/// One half of the line. Both halves take the same room whatever they hold,
/// so the clock between them stays in the middle.
fn side(name: &str, justify: JustifyContent, gap: f32) -> View {
    let mut half = centred(view::row(Key::named(name)))
        .size(0.0, CAPSULE_H)
        .min_width(0.0)
        .gap(gap)
        .grow();
    half.style.justify_content = justify;
    half
}

/// The trace on the clock of what has no other place: a ring of its progress
/// around it, or a dot after the weather.
fn traced(clock: View, shown: &Shown<'_>) -> View {
    let Some(percent) = shown.layout.trace else {
        return clock;
    };
    match shown.settings.trace {
        Trace::Off => clock,
        Trace::Ring if shown.clock_w > 0.0 => clock.child(
            view::draw(
                Key::named("live-trace-ring"),
                progress_parts(
                    shown.clock_w,
                    CAPSULE_H,
                    border::HAIRLINE,
                    f32::from(percent) / 100.0,
                ),
            )
            .absolute(0.0, 0.0)
            .size(shown.clock_w, CAPSULE_H),
        ),
        Trace::Ring => clock,
        Trace::Dot => clock.child(
            view::row(Key::named("live-trace-dot"))
                .size(
                    control::STATUS_INDICATOR_SIZE,
                    control::STATUS_INDICATOR_SIZE,
                )
                .radius(control::STATUS_INDICATOR_SIZE / 2.0)
                .fill(Role::TextHi),
        ),
    }
}

/// The card's icon buttons: what the activity does, where it goes, and last
/// what ends it.
fn card_actions(activity: &Activity) -> Vec<Action> {
    let mut list = activity.actions(Place::Island);
    list.sort_by_key(|a| ends(*a));
    list
}

/// A ringing call answers with words, not glyphs.
fn call_buttons(activity: &Activity, cx: &ViewCx<'_>) -> View {
    let mut row = centred(view::row(Key::named("live-card-call"))).gap(cx.theme.spacing.sm);
    row.style.justify_content = JustifyContent::FLEX_END;
    row.children(card_actions(activity).into_iter().map(|action| {
        let kind = match action {
            Action::Answer => ButtonKind::Main,
            Action::HangUp => ButtonKind::Destructive,
            _ => ButtonKind::Normal,
        };
        button(
            action_key(activity.id, action),
            action_name(activity, action),
            kind,
            true,
            cx,
        )
    }))
}

/// A linear progress `w` px wide.
pub fn progress_bar(percent: u8, w: f32) -> View {
    let h = control::LINEAR_TRACK_HEIGHT;
    view::row(Key::named("live-card-progress"))
        .size(w, h)
        .radius(h / 2.0)
        .fill(Role::ControlFill)
        .child(
            view::row(Key::named("live-card-done"))
                .size(w * f32::from(percent.min(100)) / 100.0, h)
                .radius(h / 2.0)
                .fill(Role::TextHi),
        )
}

/// The card of `activity`, under the whole Island.
fn card(shown: &Shown<'_>, activity: &Activity, surface_w: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let padding = shown.settings.card_padding as f32;
    let words = |name: &str, text: &str, size: f32, weight: Weight, role: Role| {
        view::text(Key::named(name), text, text_style(size, weight, true, role))
            .elide()
            .min_width(0.0)
    };
    let texts = view::col(Key::named("live-card-texts"))
        .width(0.0)
        .min_width(0.0)
        .grow()
        .child(words(
            "live-card-title",
            &activity.title,
            theme.type_scale.body,
            Weight::Semibold,
            Role::TextHi,
        ))
        .children((!activity.detail.is_empty()).then(|| {
            words(
                "live-card-detail",
                &activity.detail,
                theme.type_scale.caption,
                Weight::Regular,
                Role::TextLo,
            )
        }));
    let buttons = if activity.ringing {
        Default::default()
    } else {
        card_actions(activity)
    };
    let head = centred(view::row(Key::named("live-card-head")))
        .gap(theme.spacing.sm)
        .child(
            view::icon(
                Key::named("live-card-icon"),
                kind_icon(activity.kind),
                icon::LG,
            )
            .tint(Role::TextHi),
        )
        .child(texts)
        .children(
            buttons
                .into_iter()
                .map(|action| action_button(activity, action, cx).shrink(0.0)),
        );
    let inner_w = (shown.card_w - 2.0 * padding).max(0.0);
    under_line(
        shown,
        surface_w,
        view::col(Key::indexed("live-card-body", activity.id))
            .padding(padding)
            .gap(shown.settings.row_gap as f32)
            .child(head)
            .children(
                activity
                    .progress
                    .map(|percent| progress_bar(percent, inner_w)),
            )
            .children(activity.ringing.then(|| call_buttons(activity, cx))),
    )
}

/// A dot after the weather: its glyph on a disc of `role`.
fn dot(key: Key, glyph: &'static str, role: Role, name: String) -> View {
    let mut dot = centred(view::row(key))
        .size(icon::LG, icon::LG)
        .radius(icon::LG / 2.0)
        .fill(role)
        .shrink(0.0)
        .interactive()
        .focusable()
        .label(name)
        .child(view::icon(Key::named("live-privacy-glyph"), glyph, icon::SM).tint(Role::Canvas));
    dot.style.justify_content = JustifyContent::CENTER;
    dot
}

/// `clock` with the dots of what records and what is cast after it.
fn dotted(clock: View, privacy: Option<&Privacy>) -> View {
    let Some(privacy) = privacy else {
        return clock;
    };
    let mic = privacy.mic.as_ref().map(|mic| {
        let glyph = if mic.muted { "mic-off" } else { "mic" };
        dot(mic_key(), glyph, Role::Warning, copy::live_mic(&mic.who))
    });
    let screen = privacy.screen.as_ref().map(|_| {
        dot(
            screen_key(),
            "monitor",
            Role::Success,
            copy::LIVE_SCREEN.to_owned(),
        )
    });
    mic.into_iter().chain(screen).fold(clock, View::child)
}

/// The card of the dots: a row for each, with its button in words.
fn privacy_card(shown: &Shown<'_>, privacy: &Privacy, surface_w: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let line = |name: &str, title: &str, detail: &str, control: Option<View>| {
        let words = |name: &str, text: &str, size: f32, weight: Weight, role: Role| {
            view::text(Key::named(name), text, text_style(size, weight, true, role))
                .elide()
                .min_width(0.0)
        };
        let texts = view::col(Key::named("live-privacy-texts"))
            .width(0.0)
            .min_width(0.0)
            .grow()
            .child(words(
                "live-privacy-title",
                title,
                theme.type_scale.body,
                Weight::Semibold,
                Role::TextHi,
            ))
            .children((!detail.is_empty()).then(|| {
                words(
                    "live-privacy-detail",
                    detail,
                    theme.type_scale.caption,
                    Weight::Regular,
                    Role::TextLo,
                )
            }));
        centred(view::row(Key::named(name)))
            .gap(theme.spacing.sm)
            .child(texts)
            .children(control.map(|control| control.shrink(0.0)))
    };
    let mic = privacy.mic.as_ref().map(|mic| {
        let (word, detail) = if mic.muted {
            (copy::LIVE_MIC_UNMUTE, copy::LIVE_MIC_MUTED)
        } else {
            (copy::LIVE_MIC_MUTE, "")
        };
        line(
            "live-privacy-mic",
            &copy::live_mic(&mic.who),
            detail,
            Some(button(mute_key(), word, ButtonKind::Normal, true, cx)),
        )
    });
    let screen = privacy.screen.as_ref().map(|screen| {
        let stop = (!screen.sessions.is_empty()).then(|| {
            button(
                stop_share_key(),
                copy::LIVE_SCREEN_STOP,
                ButtonKind::Normal,
                true,
                cx,
            )
        });
        line("live-privacy-screen", copy::LIVE_SCREEN, "", stop)
    });
    under_line(
        shown,
        surface_w,
        view::col(Key::named("live-card-privacy"))
            .padding(shown.settings.card_padding as f32)
            .gap(shown.settings.row_gap as f32)
            .children(mic.into_iter().chain(screen)),
    )
}

/// `body` as the card under the line, a hairline between them.
fn under_line(shown: &Shown<'_>, surface_w: f32, body: View) -> View {
    view::col(card_key())
        .absolute((surface_w - shown.card_w) / 2.0, CAPSULE_H)
        .width(shown.card_w)
        .child(hairline("live-card-edge", shown.card_w, border::HAIRLINE))
        .child(body)
}

/// The resting Island on a surface `surface_w` wide: `clock`, the capsule's
/// own body, in the middle of its line with what is `shown` around it.
#[must_use]
pub fn rest(clock: View, shown: &Shown<'_>, surface_w: f32, cx: &ViewCx<'_>) -> View {
    let gap = shown.settings.segment_gap as f32;
    let edge = |name: &str| hairline(name, border::HAIRLINE, PILL_H).shrink(0.0);
    let left = shown
        .of(shown.layout.left)
        .map(|a| [segment(shown, a, cx), edge("live-left-edge")]);
    let right = shown
        .of(shown.layout.right)
        .map(|a| [edge("live-right-edge"), segment(shown, a, cx)]);
    let more = (shown.layout.overflow > 0).then(|| {
        [
            edge("live-more-edge"),
            centred(view::row(more_key()))
                .height(CAPSULE_H)
                .padding_xy(cx.theme.spacing.md, 0.0)
                .radius(cx.theme.radius_lg)
                .shrink(0.0)
                .interactive()
                .focusable()
                .plate(Plate::Piece)
                .label(copy::live_more_name(shown.layout.overflow))
                .child(view::text(
                    Key::named("live-more-text"),
                    &copy::live_more(shown.layout.overflow),
                    text_style(
                        cx.theme.type_scale.body,
                        Weight::Semibold,
                        true,
                        Role::TextHi,
                    ),
                )),
        ]
    });
    let below = shown
        .of(shown.layout.below)
        .map(|a| card(shown, a, surface_w, cx))
        .or_else(|| {
            let privacy = shown.privacy.filter(|_| shown.privacy_open)?;
            Some(privacy_card(shown, privacy, surface_w, cx))
        });
    capsule_root(surface_w)
        .child(
            side("live-left", JustifyContent::FLEX_END, gap).children(left.into_iter().flatten()),
        )
        .child(traced(dotted(clock, shown.privacy), shown).shrink(0.0))
        .child(
            side("live-right", JustifyContent::FLEX_START, gap)
                .children(right.into_iter().flatten())
                .children(more.into_iter().flatten()),
        )
        .children(below)
}
