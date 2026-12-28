//! The live activities' view on the resting Island: a segment on each side of
//! the clock, the `+N`, the card below, the trace of what is collapsed, and
//! the action buttons the Island's pages share.

use celestina_app::{
    controls::{button, button_within, icon_button, tool_button, ButtonKind, Label},
    ViewCx,
};
use celestina_paint::{IconKey, Role, Theme, Weight};
use celestina_settings::island::{IslandSettings, Trace};
use celestina_shell::live::{Action, Activity, ActivityIcon, Kind, Layout, NoticeVerb, Place};
use celestina_tokens::generated::{border, control, icon, opacity};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, Plate, View, ViewKind, WaveShape};
use taffy::{JustifyContent, LengthPercentageAuto};

use super::{
    files::TrayFile,
    geometry::outline,
    slot::{self, Slot},
    sources::Privacy,
};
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
const ACTIONS: [Action; 21] = [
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
    Action::Go,
    Action::Dismiss,
    Action::Restart,
    Action::ToPhone,
    Action::Analyze,
    Action::Empty,
    Action::Notice(0),
    Action::Notice(1),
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

/// Its first line, by which the tray's files are dragged all at once.
#[must_use]
pub fn head_key() -> Key {
    Key::named("live-card-head")
}

/// File `id` of the tray, on its card.
#[must_use]
pub fn file_key(id: u64) -> Key {
    Key::indexed("live-file", id)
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
            Action::Go => "live-go",
            Action::Dismiss => "live-dismiss",
            Action::Restart => "live-restart",
            Action::ToPhone => "live-to-phone",
            Action::Analyze => "live-analyze",
            Action::Empty => "live-empty",
            Action::Notice(0) => "live-notice-first",
            Action::Notice(_) => "live-notice-second",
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

/// The camera's dot.
#[must_use]
pub fn camera_key() -> Key {
    Key::named("live-camera")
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
pub fn action_name(activity: &Activity, action: Action) -> &str {
    match action {
        Action::PlayPause if activity.paused => copy::MEDIA_PLAY,
        Action::PlayPause => copy::MEDIA_PAUSE,
        Action::Next => copy::MEDIA_NEXT,
        Action::Pause => copy::RECORDING_PAUSE,
        Action::Resume => copy::RECORDING_RESUME,
        Action::Stop if activity.kind == Kind::Scan => copy::LIVE_STOP,
        Action::Stop => copy::RECORDING_STOP,
        Action::Discard if activity.armed => copy::RECORDING_DISCARD_ARMED,
        Action::Discard => copy::RECORDING_DISCARD,
        Action::Cancel => copy::LIVE_CANCEL,
        Action::Mute => copy::LIVE_MUTE,
        Action::Answer => copy::LIVE_ANSWER,
        Action::HangUp => copy::LIVE_HANG_UP,
        Action::Go => copy::LIVE_GO,
        Action::Dismiss => copy::LIVE_DISMISS,
        Action::Restart => copy::LIVE_RESTART,
        Action::ToPhone => copy::LIVE_TO_PHONE,
        Action::Analyze => copy::LIVE_ANALYZE,
        Action::Empty => copy::LIVE_EMPTY_FILES,
        Action::Notice(index) => activity
            .buttons
            .get(usize::from(index))
            .map_or("", |button| button.label.as_str()),
        Action::Hide => copy::LIVE_HIDE,
        Action::ToBar => copy::LIVE_TO_BAR,
        Action::ToIsland => copy::LIVE_TO_ISLAND,
    }
}

/// The contract verb of a notification's own button.
fn verb_of(activity: &Activity, action: Action) -> Option<NoticeVerb> {
    let Action::Notice(index) = action else {
        return None;
    };
    activity.buttons.get(usize::from(index))?.verb
}

/// The glyph of `action`; `None` for one its button says in words.
fn action_icon(activity: &Activity, action: Action) -> Option<&'static str> {
    Some(match action {
        Action::PlayPause if activity.paused => "media-play",
        Action::PlayPause | Action::Pause => "media-pause",
        Action::Resume => "media-play",
        Action::Next => "media-skip-forward",
        Action::Stop => "circle-stop",
        Action::Discard => "user-trash",
        Action::Cancel | Action::Dismiss => "x",
        Action::Mute => "media-volume-muted",
        Action::Answer => "phone-call",
        Action::HangUp => "phone-missed",
        Action::Hide => "minus",
        Action::ToBar => "external-link",
        Action::ToIsland => "undo",
        Action::Notice(_) => match verb_of(activity, action)? {
            NoticeVerb::Cancel => "x",
            NoticeVerb::Pause => "media-pause",
            NoticeVerb::Resume => "media-play",
        },
        Action::Go | Action::Restart | Action::ToPhone | Action::Analyze | Action::Empty => {
            return None
        }
    })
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
    let Some(glyph) = action_icon(activity, action) else {
        // As wide as three round ones at most, so a peer's label leaves room
        // for the title.
        return worded(activity, action, 3.0 * cx.theme.control.capsule_height, cx);
    };
    let name = action_name(activity, action).to_owned();
    let key = action_key(activity.id, action);
    inked(
        tool_button(key, glyph, Label::owned(name), true, true, cx),
        action,
    )
}

/// The button of `action` in words, no wider than `max_w`.
fn worded(activity: &Activity, action: Action, max_w: f32, cx: &ViewCx<'_>) -> View {
    button_within(
        action_key(activity.id, action),
        None,
        action_name(activity, action),
        ButtonKind::Normal,
        true,
        max_w,
        cx,
    )
}

/// The glyph that stands for a kind in a card or a row.
#[must_use]
pub fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Call => "phone",
        // Its icon is the application's; this one stands in for none.
        Kind::Attention => "app-window",
        Kind::Recording => "video",
        Kind::Transfer => "bluetooth",
        Kind::Scan => "shield",
        Kind::Eject => "eject",
        Kind::Progress => "hourglass",
        Kind::Command => "terminal",
        Kind::Restart => "rotate-cw",
        Kind::Files => "files",
        Kind::Music => "music",
        Kind::Windows => "app-window",
    }
}

/// The icon of `activity`, `size` square: its application's, else its kind's.
#[must_use]
pub fn activity_icon(key: Key, activity: &Activity, size: f32) -> View {
    let app = match &activity.icon {
        ActivityIcon::App(icon) => IconKey::desktop_icon(icon),
        ActivityIcon::Apps(icons, _) => icons.last().and_then(|icon| IconKey::desktop_icon(icon)),
        ActivityIcon::Kind => None,
    };
    match app {
        Some(icon) => View::new(
            key,
            ViewKind::Icon {
                key: icon,
                tint: None,
                size,
            },
        )
        .size(size, size),
        None => view::icon(key, kind_icon(activity.kind), size).tint(Role::TextHi),
    }
}

/// The accessible name of a segment: everything its card says, uncut.
#[must_use]
pub fn name_of(activity: &Activity) -> String {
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
    /// The files of the tray.
    pub files: &'a [TrayFile],
    pub layout: Layout,
    /// The dots; none while the session is locked.
    pub privacy: Option<&'a Privacy>,
    /// The card under the line is the dots'.
    pub privacy_open: bool,
    /// The drop slot, which takes the card's place while it shows.
    pub slot: Slot,
    /// The bright half of the pulse of what is recording or has no percentage.
    pub bright: bool,
    /// The clock's width and the card's, as the last layout measured them.
    pub clock_w: f32,
    pub card_w: f32,
    /// The activity the pointer has taken off its side, which keeps its room.
    pub carried: Option<u64>,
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
#[must_use]
pub fn ring(activity: &Activity, pulse: f32) -> View {
    let share = activity
        .progress
        .map_or(UNKNOWN_SHARE, |p| f32::from(p.min(100)) / 100.0);
    let mut ring = centred(view::draw(
        Key::named("live-ring"),
        progress_parts(icon::MD, icon::MD, 0.0, share),
    ))
    .size(icon::MD, icon::MD)
    .child(activity_icon(
        Key::named("live-ring-icon"),
        activity,
        icon::MD / 2.0,
    ));
    ring.style.justify_content = JustifyContent::CENTER;
    if activity.progress.is_none() && !activity.paused {
        ring = ring.opacity(pulse);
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
    match &activity.icon {
        ActivityIcon::Apps(icons, _) if activity.kind == Kind::Windows => {
            pile(shown.settings, icons)
        }
        _ => glyph(activity, shown.pulse()),
    }
}

/// What stands for `activity` before its short text, dimmed to `pulse` when it
/// is one that pulses.
#[must_use]
pub fn glyph(activity: &Activity, pulse: f32) -> View {
    match activity.kind {
        Kind::Recording => {
            let (role, opacity) = if activity.paused {
                (Role::TextLo, 1.0)
            } else {
                (Role::Danger, pulse)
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
        Kind::Call
        | Kind::Attention
        | Kind::Command
        | Kind::Restart
        | Kind::Files
        | Kind::Windows => activity_icon(Key::named("live-mark"), activity, icon::SM),
        Kind::Transfer | Kind::Scan | Kind::Eject | Kind::Progress => ring(activity, pulse),
    }
}

/// The corner of a kept window's icon, as the approved preview draws it.
const PILE_RADIUS: f32 = 6.0;

/// The kept windows' icons on their segment.
#[must_use]
pub fn pile_key() -> Key {
    Key::named("live-stack")
}

/// The icon at `place` of the pile, counted from the oldest shown.
#[must_use]
pub fn pile_icon_key(place: usize) -> Key {
    Key::indexed("live-stack-icon", place as u64)
}

/// The icons of the kept windows, each one over the next: the last kept is
/// first and in front. One without an icon gets the window glyph.
fn pile(settings: &IslandSettings, icons: &[String]) -> View {
    let size = settings.kept_icon as f32;
    let step = size - (settings.kept_overlap as f32).min(size);
    let ring = border::HAIRLINE;
    let width = size + step * icons.len().saturating_sub(1) as f32;
    // Painted from the oldest, so the newest covers its neighbour.
    let tiles = icons.iter().enumerate().map(|(place, name)| {
        let x = step * (icons.len() - 1 - place) as f32;
        let key = Key::named("live-stack-art");
        let art = match IconKey::desktop_icon(name) {
            Some(icon) => View::new(
                key,
                ViewKind::Icon {
                    key: icon,
                    tint: None,
                    size,
                },
            ),
            None => view::icon(key, kind_icon(Kind::Windows), size).tint(Role::TextHi),
        };
        let face = view::row(Key::named("live-stack-face"))
            .size(size, size)
            .absolute(ring, ring)
            .radius(PILE_RADIUS)
            .clip()
            .child(art.size(size, size));
        view::row(pile_icon_key(place))
            .size(size + 2.0 * ring, size + 2.0 * ring)
            .absolute(x - ring, -ring)
            .radius(PILE_RADIUS + ring)
            .fill(Role::Canvas)
            .child(face)
    });
    view::row(pile_key()).size(width, size).children(tiles)
}

/// The one thing a segment says: the percentage, the recording's time, how
/// many kept windows its icons leave out, or the title.
#[must_use]
pub fn segment_text(activity: &Activity) -> String {
    match (activity.kind, activity.progress) {
        (Kind::Windows, _) => match activity.icon {
            ActivityIcon::Apps(_, more) if more > 0 => copy::live_more(more),
            _ => String::new(),
        },
        (Kind::Recording, _) => activity.detail.clone(),
        (Kind::Restart, _) => copy::LIVE_RESTART_SEGMENT.to_owned(),
        // Its card says who asks in a sentence; the segment only who.
        (Kind::Attention, _) => copy::live_attention_app(&activity.title).to_owned(),
        (Kind::Transfer | Kind::Scan | Kind::Eject | Kind::Progress, Some(percent)) => {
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
    let said = segment_text(activity);
    // The count of what the pile leaves out reads as an aside.
    let ink = if activity.kind == Kind::Windows {
        Role::TextLo
    } else {
        Role::TextHi
    };
    let text = (!said.is_empty()).then(|| {
        view::text(
            Key::named("live-text"),
            &said,
            text_style(theme.type_scale.body, Weight::Semibold, true, ink),
        )
        .elide()
        .min_width(0.0)
    });
    let buttons = segment_actions(activity).into_iter().filter_map(|action| {
        let glyph = action_icon(activity, action)?;
        let name = action_name(activity, action).to_owned();
        let key = action_key(activity.id, action);
        let button = icon_button(key, glyph, Label::owned(name), true, cx);
        Some(inked(button, action).shrink(0.0))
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
        .children(text)
        .children(buttons);
    if shown.carried == Some(activity.id) {
        node = node.opacity(0.0);
    }
    node.style.max_size.width = LengthPercentageAuto::length(shown.settings.segment_max_w as f32);
    node
}

/// The node of [`lifted`].
#[must_use]
pub fn lifted_key() -> Key {
    Key::named("live-lifted")
}

/// `activity` as the pointer carries it: a segment without its buttons, no
/// wider than `max_w`. Its glass is the caller's.
#[must_use]
pub fn lifted(activity: &Activity, max_w: f32, theme: &Theme) -> View {
    let text = view::text(
        Key::named("live-text"),
        &segment_text(activity),
        text_style(theme.type_scale.body, Weight::Semibold, true, Role::TextHi),
    )
    .elide()
    .min_width(0.0);
    let capsule = centred(view::row(lifted_key()))
        .height(CAPSULE_H)
        .max_width(max_w)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.sm)
        .absolute(0.0, 0.0)
        .child(glyph(activity, 1.0).shrink(0.0))
        .child(text);
    view::row(Key::named("live-lifted-root"))
        .size(max_w, CAPSULE_H)
        .child(capsule)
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
    list.sort_by_key(|a| ends(*a) || verb_of(activity, *a) == Some(NoticeVerb::Cancel));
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

/// Whether `words`, on buttons in a card's head, leave the title half of a
/// card `inner_w` wide. By an estimate of their width: the view is built
/// before anything is measured.
fn fit_the_head(activity: &Activity, words: &[Action], inner_w: f32, cx: &ViewCx<'_>) -> bool {
    /// The mean width of a letter, over its size.
    const LETTER: f32 = 0.6;
    let control = &cx.theme.control;
    let wide = words.iter().fold(0.0, |wide, action| {
        let letters = action_name(activity, *action).chars().count() as f32;
        wide + letters * control.button_text * LETTER + 2.0 * control.button_padding
    });
    wide <= inner_w / 2.0
}

/// The buttons in words that do not fit a card's head, in a row under it that
/// shares out its width.
fn words_row(activity: &Activity, words: &[Action], inner_w: f32, cx: &ViewCx<'_>) -> View {
    let gap = cx.theme.spacing.sm;
    let count = words.len().max(1) as f32;
    let each = ((inner_w - (count - 1.0) * gap) / count).max(0.0);
    let mut row = centred(view::row(Key::named("live-card-words"))).gap(gap);
    row.style.justify_content = JustifyContent::FLEX_END;
    row.children(
        words
            .iter()
            .map(|action| worded(activity, *action, each, cx)),
    )
}

/// The tray's tiles, as the approved preview draws them: the glyph's side,
/// the widest a name gets, and what separates them.
const FILE_ICON: f32 = 22.0;
const FILE_W: f32 = 72.0;
const FILE_GAP: f32 = 16.0;
/// The most tiles drawn: beyond them the card would outgrow a small output.
const MAX_TILES: usize = 20;

/// The files of the tray: each one's thumbnail or glyph over its name.
fn tray(files: &[TrayFile], cx: &ViewCx<'_>) -> View {
    let caption = |key: &str, text: &str| {
        view::text(
            Key::named(key),
            text,
            text_style(
                cx.theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::TextLo,
            ),
        )
        .elide()
        .min_width(0.0)
        .max_width(FILE_W)
    };
    let tiles = files.iter().take(MAX_TILES).map(|file| {
        let art = match file.thumb {
            Some((id, (w, h))) => {
                let scale = FILE_ICON / w.max(h).max(1) as f32;
                view::image(Key::named("live-file-art"), id, 1.0)
                    .size(w as f32 * scale, h as f32 * scale)
            }
            None => view::icon(Key::named("live-file-art"), file.glyph(), FILE_ICON)
                .tint(Role::TextHi)
                .size(FILE_ICON, FILE_ICON),
        };
        let mut frame = centred(view::row(Key::named("live-file-frame")))
            .size(FILE_ICON, FILE_ICON)
            .child(art);
        frame.style.justify_content = JustifyContent::CENTER;
        centred(view::col(file_key(file.id)))
            .max_width(FILE_W)
            .shrink(0.0)
            .gap(cx.theme.spacing.xs)
            .opacity(if file.gone { opacity::DISABLED } else { 1.0 })
            .label(copy::live_file(&file.name, file.gone))
            .child(frame)
            .child(caption("live-file-name", &file.name))
    });
    let more = files.len().saturating_sub(MAX_TILES);
    let mut row = centred(view::row(Key::named("live-files")))
        .gap(FILE_GAP)
        .wrap_items()
        .children(tiles)
        .children((more > 0).then(|| {
            let more = copy::live_more(more);
            caption("live-files-more", &more)
        }));
    row.style.justify_content = JustifyContent::CENTER;
    row
}

/// A linear progress `w` px wide.
pub fn progress_bar(percent: u8, w: f32) -> View {
    progress_line(percent, w, control::LINEAR_TRACK_HEIGHT)
}

/// [`progress_bar`], `h` px tall.
#[must_use]
pub fn progress_line(percent: u8, w: f32, h: f32) -> View {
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
    let (words, glyphs): (Vec<Action>, Vec<Action>) = buttons
        .into_iter()
        .partition(|action| action_icon(activity, *action).is_none());
    // The narrowest the card gets: its own width is not measured yet when it
    // opens, and the buttons must not move once it is.
    let narrow_w = (shown.settings.card_w as f32 - 2.0 * padding).max(0.0);
    // The tray's go under its files, however few they are.
    let (in_head, under) =
        if activity.kind != Kind::Files && fit_the_head(activity, &words, narrow_w, cx) {
            (words, Vec::new())
        } else {
            (Vec::new(), words)
        };
    let head = centred(view::row(head_key()))
        .gap(theme.spacing.sm)
        .child(activity_icon(
            Key::named("live-card-icon"),
            activity,
            icon::LG,
        ))
        .child(texts)
        .children(
            in_head
                .iter()
                .map(|action| worded(activity, *action, narrow_w / 2.0, cx)),
        )
        .children(
            glyphs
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
            .children((activity.kind == Kind::Files).then(|| tray(shown.files, cx)))
            .children(
                activity
                    .progress
                    .map(|percent| progress_bar(percent, inner_w)),
            )
            .children((!under.is_empty()).then(|| words_row(activity, &under, narrow_w, cx)))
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
    let camera = privacy.camera.first().map(|first| {
        dot(
            camera_key(),
            "camera",
            Role::Success,
            copy::live_camera(&first.who),
        )
    });
    let screen = privacy.screen.as_ref().map(|_| {
        dot(
            screen_key(),
            "monitor",
            Role::Success,
            copy::LIVE_SCREEN.to_owned(),
        )
    });
    mic.into_iter()
        .chain(camera)
        .chain(screen)
        .fold(clock, View::child)
}

/// The card of the dots: a row for each, with its button in words.
fn privacy_card(shown: &Shown<'_>, privacy: &Privacy, surface_w: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let line = |key: Key, title: &str, detail: &str, control: Option<View>| {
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
        centred(view::row(key))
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
            Key::named("live-privacy-mic"),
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
        let key = Key::named("live-privacy-screen");
        line(key, copy::LIVE_SCREEN, "", stop)
    });
    let cameras = privacy.camera.iter().enumerate().map(|(place, camera)| {
        line(
            Key::indexed("live-privacy-camera", place as u64),
            copy::LIVE_CAMERA,
            &copy::live_camera_detail(&camera.who, &camera.since),
            None,
        )
    });
    under_line(
        shown,
        surface_w,
        view::col(Key::named("live-card-privacy"))
            .padding(shown.settings.card_padding as f32)
            .gap(shown.settings.row_gap as f32)
            .children(mic.into_iter().chain(cameras).chain(screen)),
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
    let below = if shown.slot == Slot::Closed {
        shown
            .of(shown.layout.below)
            .map(|a| card(shown, a, surface_w, cx))
            .or_else(|| {
                let privacy = shown.privacy.filter(|_| shown.privacy_open)?;
                Some(privacy_card(shown, privacy, surface_w, cx))
            })
    } else {
        let h = shown.settings.drop_slot_h as f32;
        let lit = shown.slot == Slot::Lit;
        Some(slot::view(shown.card_w, h, lit, surface_w, cx))
    };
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
