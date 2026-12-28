//! The notices (CEL-D-011): the Island growing the newest notification under its clock,
//! older ones stacked behind it and listed under it on hover, on the focused output's
//! own `celestina-toasts` layer surface. This file is what that surface
//! paints and hears: the notification cards (the content of a notice), what
//! a click on one means, the painter of an [`IslandNotice`]'s look and the
//! surface's regions. The motion is the model's (`island_notice.rs`); the
//! app creates and destroys the surface and hands the capsule over
//! (`handover.rs`).

use std::time::{Duration, Instant};

use celestina_app::{
    controls::{button, ButtonKind},
    ControlSurface, SurfaceLook, ViewCx,
};
use celestina_paint::{
    Caster, IconKey, Painter, PixmapId, Rect, Role, Shadow, Theme, Weight, LINE_HEIGHT,
};
use celestina_shell::notifications::{ActionStyle, IconRole, Image, Notification, Origin};
use celestina_tokens::generated::{border, control};
use celestina_ui::{view, Interaction, Key, Plate, Tree, UiEvent, View, ViewKind, BTN_LEFT};
use celestina_wayland::{
    Anchoring, FrameCx, InputEvent, KeyboardInteractivity, Layer, LayerSpec, OutputId,
};
use taffy::{AlignItems, JustifyContent};

use super::{
    excerpt,
    island_notice::{
        FaceKind, Gesture, IslandNotice, Level, NoticeLook, Rest, SheetLook, WheelLatch, LEVEL_H,
        LEVEL_W, MORE_H, MORE_W, NOTICE_H, NOTICE_H_BUTTONS,
    },
};
use crate::{
    copy,
    island::{
        live::view::card_key as live_card_key,
        state::CAPSULE_H,
        text_scale_of,
        view::{centred, text_style},
        BTN_MIDDLE, BTN_RIGHT,
    },
    providers::notifications::NotificationsCommand,
    sheet::silhouette,
};

/// The banners' layer-shell namespace.
pub const NAMESPACE: &str = "celestina-toasts";
/// A notice's width, logical px.
pub const BANNER_W: f32 = 420.0;
/// The surface's least height, before its output's is known: the notice, a
/// few sheets fanned under it, a level display and the page's card.
pub const SURFACE_H: u32 = 440;
/// How far a blurred face's layer reaches past what it paints: three
/// sigmas of the strongest blur, and the offset.
const LAYER_REACH: f32 = 24.0;
/// How far around a card its shadow is painted.
const SHADOW_REACH: f32 = 64.0;
/// A blur this weak is drawn plain.
const BLUR_MIN: f32 = 0.05;
/// A banner's icon.
pub const ICON_SIZE: f32 = 32.0;
/// The dismiss button's square and its glyph.
pub const DISMISS_SIZE: f32 = 24.0;
const DISMISS_GLYPH: f32 = 16.0;
/// The action key a click on the banner's body runs when offered.
pub const DEFAULT_ACTION: &str = "default";
/// The icon of a notification without a themed icon name (a path is
/// never read: it only selects this fallback).
const FALLBACK_ICON: &str = "bell";
const DISMISS_ICON: &str = "x";

/// The banner of notification `id`; a click on it runs its default.
#[must_use]
pub fn banner_key(id: u32) -> Key {
    Key::indexed("banner", u64::from(id))
}

/// The dismiss button of notification `id`.
#[must_use]
pub fn dismiss_key(id: u32) -> Key {
    Key::indexed("banner-dismiss", u64::from(id))
}

/// The `index`th action button of notification `id`.
#[must_use]
pub fn action_key(id: u32, index: usize) -> Key {
    Key::indexed(
        "banner-action",
        (u64::from(id) << 8) | (index as u64 & 0xff),
    )
}

/// The spinner of busy notification `id`.
#[must_use]
pub fn banner_spinner_key(id: u32) -> Key {
    Key::indexed("banner-spinner", u64::from(id))
}

/// The kind of an action's button: a destructive one when its notice asked
/// for the danger style, an ordinary one otherwise. No style asks for the
/// accent: a notice has no main action besides its body's.
#[must_use]
pub(crate) fn action_kind(style: ActionStyle) -> ButtonKind {
    match style {
        ActionStyle::Danger => ButtonKind::Destructive,
        ActionStyle::Neutral => ButtonKind::Normal,
    }
}

/// How long the spinner takes for one turn.
const SPINNER_TURN_MS: u64 = 900;
/// The steps one turn is drawn in: the cards are rebuilt per step, not per
/// frame.
const SPINNER_STEPS: u64 = 12;
/// The spinner's glyph. The gap between it and the text is the theme's
/// `spacing.sm`.
pub(crate) const SPINNER_SIZE: f32 = 16.0;

/// How far the spinner has turned after `elapsed`, in degrees: a full turn
/// every 900 ms, in 12 steps of 30 degrees. A reduced motion draws it
/// still, at 0.
#[must_use]
pub(crate) fn spinner_angle(elapsed: Duration, reduced: bool) -> f32 {
    if reduced {
        return 0.0;
    }
    let step = elapsed.as_millis() as u64 * SPINNER_STEPS / SPINNER_TURN_MS;
    step as f32 * (360.0 / SPINNER_STEPS as f32)
}

/// The spinner's angle at `now`, turns counted from `born`.
#[must_use]
pub(crate) fn spinner_at(born: Instant, now: Instant, reduced: bool) -> f32 {
    let ms = now.saturating_duration_since(born).as_millis() as u64;
    spinner_angle(Duration::from_millis(ms % SPINNER_TURN_MS), reduced)
}

/// How long until the spinner turns to its next step at `now`.
#[must_use]
pub(crate) fn spinner_wait(born: Instant, now: Instant) -> Duration {
    let ms = now.saturating_duration_since(born).as_millis() as u64 % SPINNER_TURN_MS;
    let step_ms = SPINNER_TURN_MS / SPINNER_STEPS;
    Duration::from_millis(step_ms - ms % step_ms)
}

/// The accessible name of node `key` among the cards of `shown`: the
/// spinner of a busy notice (a glyph with no button to name it).
#[must_use]
pub fn spinner_name(shown: &[Notification], key: Key) -> Option<&'static str> {
    shown
        .iter()
        .any(|n| n.busy && key == banner_spinner_key(n.id))
        .then_some(copy::BANNER_BUSY)
}

/// What a person's gesture on the stack asks the app to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BannerAction {
    /// Hand this command to the notification server.
    Send(NotificationsCommand),
    /// Open the Notifications page on the Island of the banners' output.
    OpenPage,
}

/// What a click on node `key` of the stack showing `shown` asks for: the
/// body runs the default action when offered, only opens the page while the
/// notice is busy (its work goes on), else opens the page and closes the
/// banner; an action button invokes its key; the dismiss button closes.
/// Anything else asks for nothing.
#[must_use]
pub fn actions_for(shown: &[Notification], key: Key) -> Vec<BannerAction> {
    for n in shown {
        if key == banner_key(n.id) {
            if n.offers(DEFAULT_ACTION) {
                return vec![BannerAction::Send(NotificationsCommand::Invoke(
                    n.id,
                    DEFAULT_ACTION.to_owned(),
                ))];
            }
            if n.busy {
                return vec![BannerAction::OpenPage];
            }
            return vec![
                BannerAction::OpenPage,
                BannerAction::Send(NotificationsCommand::Close(n.id)),
            ];
        }
        if key == dismiss_key(n.id) {
            return vec![BannerAction::Send(NotificationsCommand::Close(n.id))];
        }
        if let Some((_, k)) = buttons(n).find(|(i, _)| key == action_key(n.id, *i)) {
            return vec![BannerAction::Send(NotificationsCommand::Invoke(
                n.id,
                k.to_owned(),
            ))];
        }
    }
    Vec::new()
}

/// The action buttons of `n`, numbered as drawn: every offered action but
/// the default, which is the body's. A busy notice draws none: its spinner
/// stands in for them.
pub(crate) fn buttons(n: &Notification) -> impl Iterator<Item = (usize, &str)> {
    n.actions
        .iter()
        .filter(|a| !n.busy && a.key != DEFAULT_ACTION)
        .map(|a| a.key.as_str())
        .enumerate()
}

/// The hover command when the pointer goes from over the stack (`was`) to
/// `now`: the server's clock stops while a person reads.
#[must_use]
pub fn hover_command(was: bool, now: bool) -> Option<NotificationsCommand> {
    (was != now).then_some(NotificationsCommand::Hover(now))
}

/// The height of one text line of `size` px, rounded up so a clip of whole
/// lines never shows a sliver of the next.
pub(crate) fn line(size: f32) -> f32 {
    (size * LINE_HEIGHT).ceil()
}

/// A notice's height: the large row (two rows) with 12 px above and below,
/// plus a row of buttons when it has any (the model's 88 and 120), and taller
/// when the theme's text or spacing does not fit in that.
#[must_use]
pub fn banner_height(theme: &Theme, with_buttons: bool) -> f32 {
    let base = if with_buttons {
        NOTICE_H_BUTTONS
    } else {
        NOTICE_H
    };
    base.max(content_height(theme, with_buttons) + 2.0 * theme.spacing.sm)
}

/// The height of a card's column: the header, two lines of body and the row
/// of buttons.
fn content_height(theme: &Theme, with_buttons: bool) -> f32 {
    let header = line(theme.type_scale.row_title).max(DISMISS_SIZE);
    let buttons = if with_buttons {
        theme.spacing.xs + control::CAPSULE_BUTTON_HEIGHT
    } else {
        0.0
    };
    header + theme.spacing.xs + 2.0 * line(theme.type_scale.body) + buttons
}

/// The surface's layer-shell request on `output`: the output's width (top,
/// left and right anchors), `output_h` tall (never under [`SURFACE_H`]) so
/// the hovered list reaches as far as the output, on the Overlay layer so a
/// fullscreen window does not hide it, with no keyboard. Its exclusive zone
/// is -1: it ignores the panel's zone, so its y 0 is the output's top edge
/// and the Island it paints sits exactly over the panel's (a zone of 0 would
/// place it under the bar's 48 px). Its blur and input regions are what it
/// paints.
#[must_use]
pub fn layer_spec(output: OutputId, output_h: u32) -> LayerSpec {
    LayerSpec {
        output: Some(output),
        namespace: NAMESPACE,
        layer: Layer::Overlay,
        anchor: Anchoring::TopWide,
        size: (0, output_h.max(SURFACE_H)),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::None,
    }
}

/// The shapes a surface painting `look` shows: the Island, the sheets with
/// any glass and the pill.
fn shapes(look: &NoticeLook) -> Vec<silhouette::Shape> {
    let sheets = look.sheets.iter().filter(|s| s.glass > 0.0);
    std::iter::once(look.island)
        .chain(sheets.map(|s| (s.rect, s.radius)))
        .chain(look.more.map(|m| (m.rect, MORE_H / 2.0)))
        .collect()
}

/// The blur region of a surface painting `look`: its shapes, never past
/// their edges.
#[must_use]
pub fn blur_region(look: &NoticeLook) -> Vec<Rect> {
    silhouette::blur(&shapes(look))
}

/// The input region of a surface painting `look`: its shapes, so a click
/// beside them reaches what is underneath, without the resting Island's
/// `line`, which the panel under this surface answers for; and none while the
/// level display is the face, which takes no input.
#[must_use]
pub fn input_regions(look: &NoticeLook, line: Rect) -> Vec<Rect> {
    if look
        .faces
        .first()
        .is_some_and(|f| f.kind == FaceKind::Level)
    {
        return Vec::new();
    }
    silhouette::union(&shapes(look))
        .into_iter()
        .flat_map(|band| around(band, line))
        .collect()
}

/// What is left of `band` without `hole`: above, below and beside it.
fn around(band: Rect, hole: Rect) -> impl Iterator<Item = Rect> {
    let (right, bottom) = (band.x + band.w, band.y + band.h);
    let clamp_x = |x: f32| x.clamp(band.x, right);
    let clamp_y = |y: f32| y.clamp(band.y, bottom);
    let (left_end, right_start) = (clamp_x(hole.x), clamp_x(hole.x + hole.w));
    let (top_end, bottom_start) = (clamp_y(hole.y), clamp_y(hole.y + hole.h));
    let part = |x: f32, y: f32, x_end: f32, y_end: f32| Rect {
        x,
        y,
        w: x_end - x,
        h: y_end - y,
    };
    [
        part(band.x, band.y, right, top_end),
        part(band.x, bottom_start, right, bottom),
        part(band.x, top_end, left_end, bottom_start),
        part(right_start, top_end, right, bottom_start),
    ]
    .into_iter()
    .filter(|r| r.w > 0.0 && r.h > 0.0)
}

/// How strong the line between the clock and what this surface puts under it
/// is: none on an Island with nothing there, and what a live card's own line
/// leaves while that one (`carded`) shows.
fn edge_opacity(look: &NoticeLook, carded: bool) -> f32 {
    if look.island.0.h <= CAPSULE_H + border::HAIRLINE {
        return 0.0;
    }
    let rest = look.faces.iter().find(|f| f.kind == FaceKind::Rest);
    1.0 - rest.filter(|_| carded).map_or(0.0, |f| f.opacity)
}

/// The icon a banner draws: the uploaded picture, the desktop entry's file or
/// the themed name (all chosen by [`super::pictures`]), else the semantic bell
/// tinted like secondary text. A path still unresolved selects the bell:
/// nothing here reads a file a producer pointed at.
pub(crate) fn icon_of(image: Option<&Image>) -> (IconKey, Option<Role>) {
    match image {
        Some(Image::Name(name)) => (IconKey::Theme(name.clone()), None),
        Some(Image::Texture(id)) => (IconKey::Pixmap(PixmapId(*id)), None),
        Some(Image::File(path)) => (IconKey::File(path.clone()), None),
        Some(Image::Path(_) | Image::Pixels(_)) | None => {
            (IconKey::Semantic(FALLBACK_ICON), Some(Role::TextLo))
        }
    }
}

/// The suite's own icons a shell notice may name: the painter resolves them
/// from `celestina-style/icons`, where a theme lookup would find nothing.
const SHELL_ICONS: [&str; 1] = ["hourglass"];

/// The icon of `n`: [`icon_of`], except that a shell notice naming one of
/// [`SHELL_ICONS`] draws it as a semantic icon in its role's colour.
fn notice_icon(n: &Notification) -> (IconKey, Option<Role>) {
    if let (Origin::Shell(_), Some(Image::Name(name))) = (n.origin, &n.image) {
        if let Some(icon) = SHELL_ICONS.iter().find(|icon| **icon == name) {
            let tint = match n.icon_role {
                Some(IconRole::Warning) => Role::Warning,
                Some(IconRole::Danger) => Role::Danger,
                None => Role::TextLo,
            };
            return (IconKey::Semantic(icon), Some(tint));
        }
    }
    icon_of(n.image.as_ref())
}

/// The cards of `shown`, one under the other at their own places (the
/// painter moves each to where its face or sheet is).
fn cards_view(
    theme: &Theme,
    shown: &[&Notification],
    more: usize,
    spinner: f32,
    cx: &ViewCx<'_>,
) -> View {
    view::col(Key::named("notice-cards"))
        .absolute(0.0, 0.0)
        .width(BANNER_W)
        .gap(theme.spacing.sm)
        .children(shown.iter().map(|n| {
            card(
                theme,
                n,
                Shape {
                    width: BANNER_W,
                    pad: (theme.spacing.lg, theme.spacing.md),
                    height: banner_height(theme, buttons(n).next().is_some()),
                },
                spinner,
                cx,
            )
        }))
        .children((more > 0).then(|| more_pill(theme, more)))
}

/// The key of the pill that counts the notices the list leaves out.
fn more_key() -> Key {
    Key::named("notice-more")
}

/// The pill that says how many notices the list leaves out.
fn more_pill(theme: &Theme, count: usize) -> View {
    let mut pill = centred(view::row(more_key()))
        .size(MORE_W, MORE_H)
        .child(view::text(
            Key::named("notice-more-text"),
            &copy::notifications_more(count),
            text_style(theme.type_scale.body, Weight::Regular, true, Role::TextHi),
        ));
    pill.style.justify_content = JustifyContent::CENTER;
    pill
}

/// The page card's height, and with buttons.
pub const PAGE_CARD_H: f32 = 80.0;
pub const PAGE_CARD_H_BUTTONS: f32 = 112.0;
/// Where it sits in the page: from the sides and from the top.
pub const PAGE_CARD_X: f32 = 12.0;
pub const PAGE_CARD_Y: f32 = 8.0;

/// The card's width in a page `page_w` wide: the page's width less the
/// card's distance from each side.
#[must_use]
pub fn page_card_width(page_w: f32) -> f32 {
    (page_w - 2.0 * PAGE_CARD_X).max(0.0)
}

/// The height the card of `n` has in a page.
#[must_use]
pub fn page_card_height(theme: &Theme, n: &Notification) -> f32 {
    let with_buttons = buttons(n).next().is_some();
    let base = if with_buttons {
        PAGE_CARD_H_BUTTONS
    } else {
        PAGE_CARD_H
    };
    base.max(content_height(theme, with_buttons) + 2.0 * theme.spacing.xs)
}

/// The room a card takes at the top of a page: its height and the gap under
/// it, which is also what the page grows by.
#[must_use]
pub fn page_card_room(theme: &Theme, n: &Notification) -> f32 {
    page_card_height(theme, n) + PAGE_CARD_Y
}

/// The card of `n` in an open page (§5.5): the notice's content on the
/// control fill, placed at its corner of the page. The same keys as the
/// Island's notice, so a click means what it means there.
#[must_use]
pub fn page_card(
    theme: &Theme,
    n: &Notification,
    page_w: f32,
    spinner: f32,
    cx: &ViewCx<'_>,
) -> View {
    card(
        theme,
        n,
        Shape {
            width: page_card_width(page_w),
            pad: (theme.spacing.md, theme.spacing.sm),
            height: page_card_height(theme, n),
        },
        spinner,
        cx,
    )
    .fill(Role::ControlFill)
    .radius(theme.radius_md)
    .absolute(PAGE_CARD_X, PAGE_CARD_Y)
}

/// How a notice's content is laid out: the notice on the Island and the
/// card in a page differ only in this.
#[derive(Clone, Copy)]
struct Shape {
    width: f32,
    /// Padding across and down.
    pad: (f32, f32),
    height: f32,
}

/// One notice's content: the icon, the summary on one line beside the
/// dismiss button, the body clipped to two lines and the buttons (a busy
/// notice's body follows a spinner turned `spinner` degrees, and it has no
/// buttons). No glass of its own: the Island or a sheet is the glass behind
/// it. With `cx` the buttons are the suite's; without, the page card's own.
fn card(theme: &Theme, n: &Notification, shape: Shape, spinner: f32, cx: &ViewCx<'_>) -> View {
    let id = u64::from(n.id);
    let text_w = shape.width - 2.0 * shape.pad.0 - ICON_SIZE - theme.spacing.md;
    let summary_w = text_w - DISMISS_SIZE - theme.spacing.sm;
    let (icon_key, tint) = notice_icon(n);
    let icon = View::new(
        Key::indexed("banner-icon", id),
        ViewKind::Icon {
            key: icon_key,
            tint,
            size: ICON_SIZE,
        },
    )
    .size(ICON_SIZE, ICON_SIZE);
    let summary_size = theme.type_scale.row_title;
    let summary = view::col(Key::indexed("banner-summary", id))
        .height(line(summary_size))
        .clip()
        .grow()
        .child(
            view::text(
                Key::indexed("banner-summary-text", id),
                &n.summary,
                text_style(summary_size, Weight::Semibold, false, Role::TextHi),
            )
            .max_width(summary_w),
        );
    let mut dismiss = centred(view::row(dismiss_key(n.id)))
        .size(DISMISS_SIZE, DISMISS_SIZE)
        .radius(theme.radius_sm)
        .interactive()
        .child(
            view::icon(
                Key::indexed("banner-dismiss-icon", id),
                DISMISS_ICON,
                DISMISS_GLYPH,
            )
            .tint(Role::TextLo),
        );
    dismiss.style.justify_content = JustifyContent::CENTER;
    let header = centred(view::row(Key::indexed("banner-header", id)))
        .gap(theme.spacing.sm)
        .child(summary)
        .child(dismiss);
    let body_size = theme.type_scale.body;
    let body_text = |width: f32| {
        view::text(
            Key::indexed("banner-body-text", id),
            excerpt(&n.body),
            text_style(body_size, Weight::Regular, false, Role::TextLo),
        )
        .max_width(width)
    };
    let body = if n.busy {
        // One node for the glyph, turned by the caller's angle, at once: the
        // tree would otherwise spring it back every frame.
        let mut row = view::row(Key::indexed("banner-body", id))
            .height(2.0 * line(body_size))
            .gap(theme.spacing.sm)
            .clip()
            .child(
                view::icon(banner_spinner_key(n.id), "loader-circle", SPINNER_SIZE)
                    .tint(Role::TextLo)
                    .rotate(spinner)
                    .at_once(),
            )
            .children(
                (!n.body.is_empty()).then(|| body_text(text_w - SPINNER_SIZE - theme.spacing.sm)),
            );
        row.style.align_items = AlignItems::FLEX_START;
        Some(row)
    } else {
        (!n.body.is_empty()).then(|| {
            view::col(Key::indexed("banner-body", id))
                .height(2.0 * line(body_size))
                .clip()
                .child(body_text(text_w))
        })
    };
    let buttons: Vec<View> = buttons(n)
        .map(|(i, key)| {
            let action = n.actions.iter().find(|a| a.key == key);
            let label = action.map_or(key, |a| a.label.as_str());
            let style = action.map_or(ActionStyle::Neutral, |a| a.style);
            // The notice routes the click only: the button is no tab stop.
            let mut b = button(action_key(n.id, i), label, action_kind(style), true, cx);
            b.focusable = false;
            b
        })
        .collect();
    let with_buttons = !buttons.is_empty();
    // The row is as tall as its buttons and never gives up height to the
    // text above it.
    let row_h = control::CAPSULE_BUTTON_HEIGHT;
    let row = with_buttons.then(|| {
        let mut row = view::row(Key::indexed("banner-buttons", id))
            .height(row_h)
            .gap(theme.spacing.sm)
            .children(buttons);
        row.style.flex_shrink = 0.0;
        row
    });
    let mut content = view::col(Key::indexed("banner-content", id))
        .grow()
        .gap(theme.spacing.xs)
        .child(header)
        .children(body)
        .children(row);
    content.style.justify_content = JustifyContent::CENTER;
    centred(view::row(banner_key(n.id)))
        .size(shape.width, shape.height)
        .padding_xy(shape.pad.0, shape.pad.1)
        .gap(theme.spacing.md)
        .interactive()
        .plate(Plate::Row)
        .child(icon)
        .child(content)
}

/// The level face's icon, as the bottom display draws it.
const LEVEL_ICON: f32 = 18.0;
/// The level face's track, as long as the bottom display's bar.
const LEVEL_TRACK_W: f32 = 160.0;
/// The room kept for `100 %`, so the level never moves the track.
const LEVEL_LABEL_W: f32 = 40.0;
/// The face's padding and gap: the Island's capsule keeps its size in every
/// density.
const LEVEL_PAD: f32 = 16.0;
const LEVEL_GAP: f32 = 12.0;

/// The level display's face (§5.4): the kind's icon, the track filled to the
/// level and `NN %`. It sits at the tree's
/// origin and is [`LEVEL_W`] by [`LEVEL_H`]; the Island supplies the glass.
#[must_use]
pub fn level_view(theme: &Theme, level: Level) -> View {
    let percent = level.percent.min(100);
    // A muted device keeps its level, drawn faint.
    let fill = if level.muted {
        Role::TextFaint
    } else {
        Role::Accent
    };
    let track_h = theme.linear_track_height;
    let filled = LEVEL_TRACK_W * f32::from(percent) / 100.0;
    let track = view::row(Key::named("level-track"))
        .size(LEVEL_TRACK_W, track_h)
        .radius(track_h / 2.0)
        .fill(Role::ControlFill)
        .clip()
        .child(
            view::row(Key::named("level-fill"))
                .size(filled, track_h)
                .radius(track_h / 2.0)
                .fill(fill),
        );
    let mut label = centred(view::row(Key::named("level-label"))).width(LEVEL_LABEL_W);
    label.style.justify_content = JustifyContent::FLEX_END;
    let label = label.child(view::text(
        Key::named("level-label-text"),
        &copy::osd_percent(percent),
        text_style(theme.type_scale.body, Weight::Semibold, true, Role::TextHi),
    ));
    let icon = icon_of_level(level);
    let row = centred(view::row(Key::named("level-row")))
        .size(LEVEL_W, LEVEL_H)
        .padding_xy(LEVEL_PAD, 0.0)
        .gap(LEVEL_GAP)
        .child(view::icon(Key::named("level-icon"), icon, LEVEL_ICON).tint(Role::TextHi))
        .child(track)
        .child(label);
    view::col(Key::named("level-root"))
        .size(LEVEL_W, LEVEL_H)
        .child(row)
}

/// The semantic icon of `level`: the display's own, muted or not.
fn icon_of_level(level: Level) -> &'static str {
    use celestina_shell::osd::{Reading, Shown};
    crate::osd::view::icon_of(Shown {
        kind: level.kind,
        reading: Reading {
            percent: level.percent,
            muted: level.muted,
        },
    })
}

/// What one input event on the surface asks for, and whether a frame is
/// due.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoticeInput {
    pub actions: Vec<BannerAction>,
    pub redraw: bool,
}

/// Where a pointer is on a notice or a sheet.
#[derive(Clone, Copy, Debug)]
struct Spot {
    /// The notification it shows.
    id: u32,
    /// Where its card's top-left corner is painted.
    anchor: (f32, f32),
    /// The card is visible (a sheet collapsed has none to click).
    content: bool,
}

/// The surface's content: an [`IslandNotice`] and what it paints, the
/// cards, and what the pointer does on them. The painting is the only part
/// that needs a GPU painter.
#[derive(Debug)]
pub struct NoticePainter {
    theme: Theme,
    model: IslandNotice,
    /// The panel's resting Island, which this one grows from and shrinks to.
    rest: Rest,
    /// The cards of the notifications on screen or still fading, laid out
    /// one under the other.
    cards: Tree,
    /// The level face's tree, built for `level_applied`.
    level: Tree,
    level_applied: Option<Level>,
    input: Interaction,
    /// Every notification the model gave that can still be seen.
    known: Vec<Notification>,
    /// The ids the cards tree holds, in its order.
    shown: Vec<u32>,
    /// The count the cards tree's pill says (0 for none).
    left_out: usize,
    stale: bool,
    size: (f32, f32),
    dpr: f32,
    /// The server's clock is held (the last hover command sent).
    held: bool,
    /// The scroll gesture that last closed a notice.
    wheel: WheelLatch,
    /// The notification whose collapsed sheet a left press began on.
    sheet_down: Option<u32>,
    /// Motion is reduced: the spinner is drawn without turning.
    reduced: bool,
    /// When the spinner's turns are counted from.
    born: Instant,
    /// The angle the cards were last built with.
    spun: f32,
    /// The action buttons' gliding values, beside the cards' tree.
    controls: ControlSurface,
    /// The cards are built once more after the buttons land.
    settling: bool,
}

impl NoticePainter {
    /// An Island at rest on `rest`, in `theme`, under `reduced` motion.
    #[must_use]
    pub fn new(theme: &Theme, rest: Rest, reduced: bool) -> NoticePainter {
        let mut model = IslandNotice::new(theme, reduced);
        model.set_rest(rest, Instant::now());
        NoticePainter {
            theme: theme.clone(),
            model,
            rest,
            // The cards never slide on their own: the model owns every
            // motion, and the painter puts each card where its face is.
            cards: Tree::new(true, theme),
            level: Tree::new(true, theme),
            level_applied: None,
            input: Interaction::new(),
            known: Vec::new(),
            shown: Vec::new(),
            left_out: 0,
            stale: true,
            size: (0.0, SURFACE_H as f32),
            dpr: 1.0,
            held: false,
            wheel: WheelLatch::default(),
            sheet_down: None,
            reduced,
            born: Instant::now(),
            spun: 0.0,
            controls: ControlSurface::new(),
            settling: false,
        }
    }

    /// Whether a busy notice is on screen and its spinner turns: a frame
    /// is owed per turn step while it is, and none otherwise.
    fn spinning(&self) -> bool {
        !self.reduced
            && self
                .shown
                .iter()
                .any(|id| self.known.iter().any(|n| n.id == *id && n.busy))
    }

    /// The spinner's angle at `now`.
    fn spinner_at(&self, now: Instant) -> f32 {
        spinner_at(self.born, now, self.reduced)
    }

    /// The model, for what the app asks of it (rest, animation).
    #[must_use]
    pub fn model(&self) -> &IslandNotice {
        &self.model
    }

    /// Whether the surface has something to show at `now`: a notice, a
    /// level or a motion still running. The surface exists while it does.
    #[must_use]
    pub fn wants_surface(&self, now: Instant) -> bool {
        !self.model.at_rest(now)
    }

    /// The notifications on screen (`toasts`, newest first); whether
    /// anything changed. The pointer cannot be over notices that are gone.
    pub fn set_toasts(&mut self, toasts: &[Notification], now: Instant) -> bool {
        for n in toasts {
            match self.known.iter_mut().find(|k| k.id == n.id) {
                Some(k) => *k = n.clone(),
                None => self.known.push(n.clone()),
            }
        }
        let changed = self.model.set_toasts(toasts, now);
        if self.model.toasts().is_empty() {
            self.model.set_hovered(false, now);
        }
        self.stale |= changed;
        changed
    }

    /// Whether a change `changed` of the toasts is worth a frame at `now`:
    /// only while the surface has something to show or a motion to run, so
    /// a surface at rest never draws a frame that animates nothing.
    #[must_use]
    pub fn needs_frame(&self, changed: bool, now: Instant) -> bool {
        changed && self.wants_surface(now)
    }

    /// The level display shows `level`, or leaves with `None`.
    pub fn set_level(&mut self, level: Option<Level>, now: Instant) {
        self.model.set_level(level, now);
    }

    /// The panel's resting Island, which this one follows.
    pub fn set_rest(&mut self, rest: Rest, now: Instant) {
        if rest != self.rest {
            self.rest = rest;
            self.model.set_rest(rest, now);
        }
    }

    /// The hover command when the server's clock must start or stop being
    /// held (the pointer is over a notice, or a level shows), once per
    /// change.
    pub fn take_hold(&mut self) -> Option<NotificationsCommand> {
        let holds = self.model.holds_timeouts();
        let command = hover_command(self.held, holds);
        self.held = holds;
        command
    }

    /// The surface is going away: the hold ends with it, so the server's
    /// clock runs again.
    pub fn release_hover(&mut self) -> Option<NotificationsCommand> {
        let command = hover_command(self.held, false);
        self.held = false;
        command
    }

    /// Where a card is painted for the Island's notice: its final rect,
    /// centred on the clock under the Island's line.
    fn island_anchor(&self) -> (f32, f32) {
        (
            self.rest.centre - BANNER_W / 2.0,
            self.rest.rect.y + CAPSULE_H,
        )
    }

    /// Builds the cards' view when the set of cards changed, then lays
    /// both trees out with `lay`.
    fn prepare_with(
        &mut self,
        look: &NoticeLook,
        now: Instant,
        lay: &mut dyn FnMut(&mut Tree, (f32, f32)),
    ) {
        let mut ids: Vec<u32> = self.model.toasts().iter().map(|n| n.id).collect();
        let fading = look
            .faces
            .iter()
            .filter_map(|f| match f.kind {
                FaceKind::Notice(id) => Some(id),
                _ => None,
            })
            .chain(look.sheets.iter().map(|s| s.id));
        for id in fading {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        self.known.retain(|n| ids.contains(&n.id));
        ids.retain(|id| self.known.iter().any(|n| n.id == *id));
        if ids != self.shown {
            self.shown = ids;
            self.stale = true;
        }
        let left_out = look.more.map_or(0, |m| m.count);
        if left_out != self.left_out {
            self.left_out = left_out;
            self.stale = true;
        }
        if self.spinning() {
            let angle = self.spinner_at(now);
            if angle != self.spun {
                self.spun = angle;
                self.stale = true;
            }
        }
        if self.stale {
            let cards: Vec<&Notification> = self
                .shown
                .iter()
                .filter_map(|id| self.known.iter().find(|n| n.id == *id))
                .collect();
            let look = SurfaceLook {
                theme: &self.theme,
                size: self.size,
                text_scale: text_scale_of(&self.theme),
                reduced_motion: self.reduced,
            };
            let view = self.controls.build(&look, &self.cards, now, |cx| {
                cards_view(&self.theme, &cards, self.left_out, self.spun, cx)
            });
            self.cards.apply(view, now);
            self.stale = false;
        }
        if let Some(level) = self.model.level() {
            if self.level_applied != Some(level) {
                self.level.apply(level_view(&self.theme, level), now);
                self.level_applied = Some(level);
            }
            lay(&mut self.level, self.size);
        }
        lay(&mut self.cards, self.size);
        for (name, tree) in [("cards", &mut self.cards), ("level", &mut self.level)] {
            if let Some(fault) = tree.take_fault() {
                tracing::warn!(%fault, name, "notices: layout fault");
            }
        }
    }

    /// Builds and lays out the cards so what the input hits is what the
    /// next frame paints.
    pub fn prepare(&mut self, painter: &mut Painter, now: Instant) {
        let look = self.model.look(now);
        let dpr = self.dpr;
        self.prepare_with(&look, now, &mut |tree: &mut Tree, room: (f32, f32)| {
            tree.layout(room, painter.text(), dpr);
        });
    }

    /// The notice or sheet under (`x`, `y`), by the look at `now`.
    fn spot_at(&self, look: &NoticeLook, x: f32, y: f32) -> Option<Spot> {
        // The level display takes no input (§5.4): the notice it hides gets
        // no click, and no sheet shows under it.
        if self.model.shows_level() {
            return None;
        }
        if let Some(newest) = self.model.toasts().first() {
            let line = Rest::line(self.rest.rect);
            if look.island.0.contains(x, y) && !line.contains(x, y) {
                return Some(Spot {
                    id: newest.id,
                    anchor: self.island_anchor(),
                    content: true,
                });
            }
        }
        look.sheets
            .iter()
            .find(|s| s.glass > 0.0 && s.rect.contains(x, y))
            .map(|s| Spot {
                id: s.id,
                anchor: (s.rect.x, s.rect.y),
                content: s.content >= 0.5,
            })
    }

    /// `ev` moved into the cards tree's own space, where the card of `spot`
    /// is laid out.
    fn moved_to_cards(&self, ev: &InputEvent, spot: Spot) -> InputEvent {
        let Some(card) = self.cards.node_by_key(banner_key(spot.id)) else {
            return ev.clone();
        };
        let laid = self.cards.rect(card);
        let (dx, dy) = (laid.x - spot.anchor.0, laid.y - spot.anchor.1);
        match ev.clone() {
            InputEvent::PointerMotion { x, y } => InputEvent::PointerMotion {
                x: x + dx,
                y: y + dy,
            },
            InputEvent::PointerPress {
                x,
                y,
                button,
                serial,
            } => InputEvent::PointerPress {
                x: x + dx,
                y: y + dy,
                button,
                serial,
            },
            InputEvent::PointerRelease {
                x,
                y,
                button,
                serial,
            } => InputEvent::PointerRelease {
                x: x + dx,
                y: y + dy,
                button,
                serial,
            },
            other => other,
        }
    }

    /// Pointer events: over a notice or a sheet holds the server's clock
    /// and fans the burst out; a left click runs what its card asks for;
    /// right click and the wheel towards the top close the notice; middle
    /// click closes every one. Acts on the release, as the bar does. The
    /// surface never takes the keyboard.
    pub fn pointer(&mut self, ev: &InputEvent, now: Instant) -> NoticeInput {
        let look = self.model.look(now);
        let before = self.cards.highlight();
        let point = match *ev {
            InputEvent::PointerMotion { x, y }
            | InputEvent::PointerPress { x, y, .. }
            | InputEvent::PointerRelease { x, y, .. }
            | InputEvent::Axis { x, y, .. } => Some((x, y)),
            _ => None,
        };
        let spot = point.and_then(|(x, y)| self.spot_at(&look, x, y));
        let leave = matches!(ev, InputEvent::PointerLeave);
        let was = self.model.holds_timeouts();
        if point.is_some() || leave {
            let on_pill =
                point.is_some_and(|(x, y)| look.more.is_some_and(|m| m.rect.contains(x, y)));
            self.model.set_hovered(spot.is_some() || on_pill, now);
        }
        let mut actions = Vec::new();
        let events = match (spot, point.is_some() || leave) {
            (Some(s), true) if s.content => {
                let moved = self.moved_to_cards(ev, s);
                self.input.pointer(&mut self.cards, &moved, now)
            }
            (_, true) => self
                .input
                .pointer(&mut self.cards, &InputEvent::PointerLeave, now),
            _ => Vec::new(),
        };
        if let Some(command) = self.take_hold() {
            actions.push(BannerAction::Send(command));
        }
        // The wheel's gesture ends with time only (300 ms without an axis
        // event on the surface): the layout moving under a still pointer
        // must not end it, or one swipe would close the next notice too. So
        // every axis event feeds the latch, over a notice or not.
        let wheel_up = match *ev {
            InputEvent::Axis { vertical, .. } => self.wheel.up(vertical, now),
            _ => false,
        };
        // A collapsed sheet has no card to click yet (the fan comes after
        // the hover): a left click on it is a click on its notice's body.
        let collapsed = spot.filter(|s| !s.content);
        match *ev {
            InputEvent::PointerPress { button, .. } if button == BTN_LEFT => {
                self.sheet_down = collapsed.map(|s| s.id);
            }
            InputEvent::PointerRelease { button, .. } if button == BTN_LEFT => {
                // The release counts on the same notice even if the fan gave
                // its sheet content between the press and the release.
                let down = self.sheet_down.take();
                if let Some(s) = spot.filter(|s| down == Some(s.id)) {
                    actions.extend(self.model.gesture(s.id, Gesture::Left(banner_key(s.id))));
                }
            }
            _ => {}
        }
        if let Some(s) = spot {
            for event in events {
                if let UiEvent::Click(key) = event {
                    actions.extend(self.model.gesture(s.id, Gesture::Left(key)));
                }
            }
            let gesture = match *ev {
                InputEvent::PointerRelease { button, .. } if button == BTN_RIGHT => {
                    Some(Gesture::Right)
                }
                InputEvent::PointerRelease { button, .. } if button == BTN_MIDDLE => {
                    Some(Gesture::Middle)
                }
                InputEvent::Axis { .. } if wheel_up => Some(Gesture::WheelUp),
                _ => None,
            };
            if let Some(gesture) = gesture {
                actions.extend(self.model.gesture(s.id, gesture));
            }
        }
        // The buttons read the highlight: the cards are built again for it.
        let lit = self.cards.highlight() != before;
        self.stale |= lit;
        NoticeInput {
            redraw: lit || was != self.model.holds_timeouts() || self.model.is_animating(now),
            actions,
        }
    }

    /// Draws one frame: the sheets, the Island's glass, then the faces
    /// (through a blur while theirs is above a hair), then the regions of
    /// what was painted. A frame follows only while something moves.
    /// `capsule` is the panel's own tree of the Island at `rest`, as it was
    /// last laid out. Whether the surface still has something to show.
    pub fn frame(
        &mut self,
        cx: &mut FrameCx<'_>,
        painter: &mut Painter,
        rest: Rest,
        capsule: &mut Tree,
    ) -> bool {
        let now = cx.now;
        if painter.theme() != &self.theme {
            self.theme = painter.theme().clone();
            self.cards.set_theme(&self.theme);
            self.level.set_theme(&self.theme);
            self.level_applied = None;
            self.stale = true;
        }
        self.size = cx.size;
        self.dpr = cx.scale as f32;
        self.model.set_room(cx.size.1, now);
        // A button glides: the cards are built again each frame until it
        // lands, and once more at the frame it lands on.
        if self.controls.is_animating(now) || self.settling {
            self.stale = true;
        }
        self.set_rest(rest, now);
        self.prepare(painter, now);
        // Sampled once the cards are built: a glide that starts with this
        // frame's build is still in flight.
        let gliding = self.controls.is_animating(now);
        self.settling = gliding;
        let look = self.model.look(now);
        painter.begin(self.size, self.dpr, cx.blur_available);
        self.paint(painter, &look, capsule, now);
        painter.end();
        cx.ctl.set_blur_region(&blur_region(&look));
        let line = Rest::line(self.rest.rect);
        cx.ctl.set_input_region(&input_regions(&look, line));
        if self.model.is_animating(now)
            || self.cards.is_animating(now)
            || capsule.is_animating(now)
            || gliding
            || self.spinning()
        {
            cx.ctl.request_redraw();
        }
        if let Some(wait) = capsule.ambient_wait(now) {
            cx.ctl.redraw_after(wait);
        }
        self.wants_surface(now)
    }

    fn paint(
        &mut self,
        painter: &mut Painter,
        look: &NoticeLook,
        capsule: &mut Tree,
        now: Instant,
    ) {
        let island_anchor = self.island_anchor();
        let shadow = self.theme.shadow.capsule;
        // Everything here lies on the liquid.
        painter.set_ink(true);
        let Self { cards, level, .. } = self;
        // Deepest first. Each card casts its shadow and then clears what is
        // behind it, so no outline and no shadow shows through its glass.
        for sheet in painting_order(&look.sheets) {
            stand(painter, &shadow, (sheet.rect, sheet.radius), sheet.glass);
            let draw = &mut |p: &mut Painter| {
                p.haze(sheet.rect, sheet.radius);
            };
            layered(painter, sheet.rect, sheet.glass, sheet.blur, draw);
            if sheet.content > 0.0 {
                painter.push_clip(sheet.rect, sheet.radius);
                paint_card(
                    painter,
                    cards,
                    sheet.id,
                    (sheet.rect.x, sheet.rect.y),
                    (sheet.rect, sheet.content, 0.0, 0.0),
                    now,
                );
                painter.pop_clip();
            }
        }
        if let Some(more) = look.more {
            let radius = more.rect.h / 2.0;
            stand(painter, &shadow, (more.rect, radius), more.opacity);
            layered(painter, more.rect, more.opacity, 0.0, &mut |p| {
                p.haze(more.rect, radius);
            });
            if let Some(node) = cards.node_by_key(more_key()) {
                let laid = cards.rect(node);
                layered(painter, more.rect, more.opacity, 0.0, &mut |p| {
                    p.push_state();
                    p.translate(more.rect.x - laid.x, more.rect.y - laid.y);
                    cards.paint_inside(p, now, node);
                    p.pop_state();
                });
            }
        }
        stand(painter, &shadow, look.island, 1.0);
        let (rect, radius) = look.island;
        painter.haze(rect, radius);
        painter.push_clip(rect, radius);
        capsule.paint_hiding(painter, now, &[live_card_key()]);
        let carded = capsule.node_by_key(live_card_key()).is_some();
        let below = Rect {
            y: rect.y + CAPSULE_H,
            h: (rect.h - CAPSULE_H).max(0.0),
            ..rect
        };
        painter.push_state();
        painter.opacity(edge_opacity(look, carded));
        let edge = painter.color(Role::Divider);
        painter.fill_rounded(
            Rect {
                h: border::HAIRLINE,
                ..below
            },
            0.0,
            edge,
        );
        painter.pop_state();
        // The wanted face is first in the look and goes on top.
        for face in look.faces.iter().rev() {
            let shape = (below, face.opacity, face.blur, face.dy);
            match face.kind {
                FaceKind::Rest => {
                    layered(painter, below, face.opacity, face.blur, &mut |p| {
                        p.push_state();
                        p.translate(0.0, face.dy);
                        capsule.paint_node(p, now, live_card_key());
                        p.pop_state();
                    });
                }
                FaceKind::Notice(id) => {
                    paint_card(painter, cards, id, island_anchor, shape, now);
                }
                FaceKind::Level => {
                    let (x, y) = (
                        below.x + below.w / 2.0 - LEVEL_W / 2.0,
                        below.y + below.h / 2.0 - LEVEL_H / 2.0 + face.dy,
                    );
                    layered(painter, below, face.opacity, face.blur, &mut |p| {
                        p.push_state();
                        p.translate(x, y);
                        level.paint(p, now);
                        p.pop_state();
                    });
                }
            }
        }
        painter.pop_clip();
    }
}

/// The visible cards in the order to paint them: a leaving one first, since
/// each card erases what lies under it, then deepest first.
fn painting_order(sheets: &[SheetLook]) -> impl Iterator<Item = &SheetLook> {
    let seen = |leaving| {
        sheets
            .iter()
            .rev()
            .filter(move |s| s.glass > 0.0 && s.leaving == leaving)
    };
    seen(true).chain(seen(false))
}

/// Readies the ground for a card of glass at `weight`: its shadow (IDN-4;
/// a notice is a small floating surface, so it casts the capsule's, not the
/// floating card's) and then nothing under the card itself.
fn stand(painter: &mut Painter, shadow: &Shadow, (rect, radius): (Rect, f32), weight: f32) {
    let caster = Caster {
        rect,
        radius,
        weight,
    };
    let around = Rect {
        x: rect.x - SHADOW_REACH,
        y: rect.y - SHADOW_REACH,
        w: rect.w + 2.0 * SHADOW_REACH,
        h: rect.h + 2.0 * SHADOW_REACH,
    };
    painter.shadow(shadow, &[caster], around);
    painter.erase_rounded(rect, radius);
}

/// `draw` at `opacity`, through a blur of `blur` px when that is above a
/// hair; `layer` is what the drawing covers.
fn layered(
    painter: &mut Painter,
    layer: Rect,
    opacity: f32,
    blur: f32,
    draw: &mut dyn FnMut(&mut Painter),
) {
    let reach = Rect {
        x: layer.x - LAYER_REACH,
        y: layer.y - LAYER_REACH,
        w: layer.w + 2.0 * LAYER_REACH,
        h: layer.h + 2.0 * LAYER_REACH,
    };
    painter.push_state();
    painter.opacity(opacity);
    if blur > BLUR_MIN {
        painter.blurred(reach, blur, draw);
    } else {
        draw(painter);
    }
    painter.pop_state();
}

/// The card of notification `id` with its corner at `anchor`: `look` is the
/// rect it sits in, its opacity, blur and offset.
fn paint_card(
    painter: &mut Painter,
    cards: &mut Tree,
    id: u32,
    anchor: (f32, f32),
    look: (Rect, f32, f32, f32),
    now: Instant,
) {
    let Some(node) = cards.node_by_key(banner_key(id)) else {
        return;
    };
    let laid = cards.rect(node);
    let (inside, opacity, blur, dy) = look;
    let card = Rect {
        x: anchor.0,
        y: anchor.1,
        w: laid.w,
        h: laid.h,
    };
    let covers = Rect {
        x: inside.x.min(card.x),
        y: inside.y.min(card.y),
        w: (inside.x + inside.w).max(card.x + card.w) - inside.x.min(card.x),
        h: (inside.y + inside.h).max(card.y + card.h) - inside.y.min(card.y),
    };
    layered(painter, covers, opacity, blur, &mut |p| {
        p.push_state();
        p.translate(anchor.0 - laid.x, anchor.1 - laid.y + dy);
        cards.paint_inside(p, now, node);
        p.pop_state();
    });
}

#[cfg(test)]
mod tests {
    use celestina_paint::TextStyle;
    use celestina_shell::notifications::{
        ActionStyle, CloseReason, Incoming, NoticeSource, Notifications, ShellOrigin, Urgency,
    };
    use std::time::Duration;

    use super::*;
    use crate::providers::notifications::snapshot;
    use celestina_app::controls;

    /// 7 px per char, 16 px tall.
    fn fake_measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
        (7.0 * s.chars().count() as f32, 16.0)
    }

    fn incoming(summary: &str, urgency: Urgency, actions: &[&str]) -> Incoming {
        Incoming {
            app_name: "app".to_owned(),
            replaces_id: 0,
            app_icon: String::new(),
            summary: summary.to_owned(),
            body: "body".to_owned(),
            actions: actions.iter().map(|s| (*s).to_owned()).collect(),
            urgency,
            image: None,
            expire_timeout: -1,
            ..Incoming::default()
        }
    }

    fn machine_with(n: usize) -> Notifications {
        let mut machine = Notifications::new();
        for i in 0..n {
            machine.post(&incoming(&format!("n{i}"), Urgency::Normal, &[]), i as u64);
        }
        machine
    }

    /// The panel's Island on a 1920 px output.
    fn rest() -> Rest {
        Rest {
            rect: Rect {
                x: 870.0,
                y: 8.0,
                w: 180.0,
                h: 40.0,
            },
            centre: 960.0,
        }
    }

    fn painter(reduced: bool) -> NoticePainter {
        let mut p = NoticePainter::new(&Theme::dark(), rest(), reduced);
        p.size = (1920.0, SURFACE_H as f32);
        p
    }

    /// Builds and lays out the cards at `now` with the fake measure.
    fn prepare(p: &mut NoticePainter, now: Instant) {
        let look = p.model.look(now);
        p.prepare_with(&look, now, &mut |tree: &mut Tree, room: (f32, f32)| {
            tree.layout_measured(room, fake_measure);
        });
    }

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    #[test]
    fn a_leaving_card_paints_under_the_one_taking_its_place() {
        let card = |id, leaving| SheetLook {
            id,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 10.0,
                h: 10.0,
            },
            radius: 0.0,
            glass: 1.0,
            content: 1.0,
            blur: 0.0,
            leaving,
        };
        // Slot order: the leaving card and the one moving up, then a deeper one.
        let sheets = [card(1, true), card(2, false), card(3, false)];
        let order: Vec<u32> = painting_order(&sheets).map(|s| s.id).collect();
        assert_eq!(order, [1, 3, 2]);
    }

    #[test]
    fn the_surface_spans_the_output_and_is_at_least_440_high() {
        assert_eq!(layer_spec(OutputId(3), 1440).size.1, 1440);
        let spec = layer_spec(OutputId(3), 0);
        assert_eq!(spec.output, Some(OutputId(3)));
        assert_eq!(spec.namespace, "celestina-toasts");
        assert_eq!(spec.layer, Layer::Overlay);
        assert_eq!(spec.anchor, Anchoring::TopWide, "top, left and right");
        assert_eq!(spec.size.1, 440);
        assert_eq!(
            spec.exclusive_zone, -1,
            "over the panel's zone, not under it"
        );
        assert_eq!(spec.keyboard, KeyboardInteractivity::None);
    }

    #[test]
    fn regions_are_the_painted_island_and_sheets_only() {
        let t0 = Instant::now();
        let mut p = painter(false);
        let snap = snapshot(&machine_with(3));
        p.set_toasts(&snap.toasts, t0);
        let look = p.model.look(ms(t0, 2000));
        let region = blur_region(&look);
        let mut shapes = vec![look.island];
        shapes.extend(look.sheets.iter().map(|s| (s.rect, s.radius)));
        assert_eq!(look.sheets.len(), 2);
        assert_eq!(region, silhouette::blur(&shapes));
        // At rest the only shape is the rest Island.
        let calm = painter(false).model.look(t0);
        assert_eq!(blur_region(&calm), silhouette::blur(&[calm.island]));
        // Nothing outside them: every slice is inside the Island or a sheet.
        for slice in &region {
            assert!(
                shapes.iter().any(|(r, _)| slice.y >= r.y
                    && slice.y + slice.h <= r.y + r.h
                    && slice.x >= r.x
                    && slice.x + slice.w <= r.x + r.w),
                "{slice:?}"
            );
        }
    }

    #[test]
    fn the_line_of_the_resting_island_is_left_to_the_panel() {
        let (p, _, now, _) = showing(3);
        let look = p.model.look(now);
        let line = rest().rect;
        let whole = silhouette::union(&shapes(&look));
        let left = input_regions(&look, line);
        let covers = |bands: &[Rect], x: f32, y: f32| bands.iter().any(|b| b.contains(x, y));
        let island = look.island.0;
        for y in 0..200 {
            for x in 740..1180 {
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let expected = covers(&whole, x, y) && !line.contains(x, y);
                assert_eq!(covers(&left, x, y), expected, "{x} {y}");
            }
        }
        // The glass beside the line is still the notice's.
        assert!(covers(&left, island.x + 30.0, line.y + 20.0));
    }

    #[test]
    fn one_line_parts_the_clock_from_what_is_under_it() {
        let t0 = Instant::now();
        let mut p = painter(false);
        assert_eq!(edge_opacity(&p.model.look(t0), false), 0.0);
        let mut carded = rest();
        carded.rect.h = 120.0;
        p.set_rest(carded, t0);
        assert_eq!(edge_opacity(&p.model.look(t0), true), 0.0);
        p.set_toasts(&snapshot(&machine_with(1)).toasts, t0);
        let up = p.model.look(ms(t0, 1_000));
        assert_eq!(
            (edge_opacity(&up, false), edge_opacity(&up, true)),
            (1.0, 1.0)
        );
        // A live card brings its own: the two never add up.
        p.set_toasts(&[], ms(t0, 1_000));
        let mid = p.model.look(ms(t0, 1_170));
        let rest = mid.faces[0];
        assert_eq!(rest.kind, FaceKind::Rest);
        assert_eq!(edge_opacity(&mid, true), 1.0 - rest.opacity);
    }

    #[test]
    fn a_card_is_as_tall_as_its_notice_and_the_height_is_the_models() {
        let theme = Theme::dark();
        assert_eq!(banner_height(&theme, false), 88.0);
        assert_eq!(banner_height(&theme, true), 120.0);
        let t0 = Instant::now();
        let mut p = painter(false);
        let mut machine = Notifications::new();
        machine.post(&incoming("plain", Urgency::Normal, &[]), 0);
        machine.post(&incoming("with", Urgency::Normal, &["reply", "Reply"]), 1);
        let snap = snapshot(&machine);
        p.set_toasts(&snap.toasts, t0);
        prepare(&mut p, ms(t0, 2000));
        for n in &snap.toasts {
            let Some(node) = p.cards.node_by_key(banner_key(n.id)) else {
                panic!("no card for {}", n.id);
            };
            let r = p.cards.rect(node);
            assert_eq!(
                (r.w, r.h),
                (BANNER_W, banner_height(&theme, buttons(n).count() > 0))
            );
        }
        // The model's Island reaches the same height.
        let look = p.model.look(ms(t0, 2000));
        assert_eq!(look.island.0.h, CAPSULE_H + banner_height(&theme, true));
        assert_eq!(theme.radius_lg, look.island.1);
    }

    fn at(p: &mut NoticePainter, t0: Instant) -> Instant {
        // Past the spring, the faces and every settle.
        let now = ms(t0, 2000);
        prepare(p, now);
        now
    }

    fn click_at(
        p: &mut NoticePainter,
        (x, y): (f32, f32),
        button: u32,
        now: Instant,
    ) -> Vec<BannerAction> {
        let press = InputEvent::PointerPress {
            x,
            y,
            button,
            serial: 1,
        };
        let release = InputEvent::PointerRelease {
            x,
            y,
            button,
            serial: 2,
        };
        let mut actions = p.pointer(&press, now).actions;
        actions.extend(p.pointer(&release, now).actions);
        actions
    }

    fn hover(on: bool) -> BannerAction {
        BannerAction::Send(NotificationsCommand::Hover(on))
    }

    /// A painter showing `n` notices, past every motion; the Island's
    /// notice centre and a point on its body.
    fn showing(n: usize) -> (NoticePainter, Instant, Instant, (f32, f32)) {
        let t0 = Instant::now();
        let mut p = painter(false);
        p.set_toasts(&snapshot(&machine_with(n)).toasts, t0);
        let now = at(&mut p, t0);
        let island = p.model.look(now).island.0;
        let body = (island.x + island.w / 2.0, island.y + island.h - 8.0);
        (p, t0, now, body)
    }

    #[test]
    fn right_click_wheel_up_and_middle_click_send_their_commands() {
        let (mut p, _, now, at) = showing(1);
        let hold = hover(true);
        // Right click closes the notice (after the hover the pointer
        // brought).
        let got = click_at(&mut p, at, BTN_RIGHT, now);
        assert_eq!(
            got,
            vec![
                hold.clone(),
                BannerAction::Send(NotificationsCommand::Close(1))
            ]
        );
        // Middle click closes every one.
        assert_eq!(
            click_at(&mut p, at, BTN_MIDDLE, now),
            vec![BannerAction::Send(NotificationsCommand::DismissAll)]
        );
        // The wheel towards the top closes; towards the bottom does not.
        let wheel = |vertical| InputEvent::Axis {
            x: at.0,
            y: at.1,
            horizontal: 0.0,
            vertical,
            notches: 0.0,
        };
        assert_eq!(
            p.pointer(&wheel(-10.0), now).actions,
            vec![BannerAction::Send(NotificationsCommand::Close(1))]
        );
        assert!(p.pointer(&wheel(10.0), now).actions.is_empty());
        // Beside the Island none of it reaches a notice.
        let away = (at.0 + 400.0, at.1);
        assert!(click_at(&mut p, away, BTN_RIGHT, now)
            .iter()
            .all(|a| matches!(a, BannerAction::Send(NotificationsCommand::Hover(_)))));
        assert!(p
            .pointer(
                &InputEvent::Axis {
                    x: away.0,
                    y: away.1,
                    horizontal: 0.0,
                    vertical: -10.0,
                    notches: 0.0,
                },
                now
            )
            .actions
            .is_empty());
    }

    #[test]
    fn a_sheet_takes_the_gestures_of_its_notice() {
        let (mut p, _, now, _) = showing(3);
        let look = p.model.look(now);
        let sheet = look.sheets[0];
        // The strip of it that shows under the Island.
        let (x, y) = (
            sheet.rect.x + sheet.rect.w / 2.0,
            look.island.0.y + look.island.0.h + 3.0,
        );
        // Over a collapsed sheet: its own id, not the Island's.
        assert_eq!(sheet.id, 2);
        p.pointer(&InputEvent::PointerLeave, now);
        let got = click_at(&mut p, (x, y), BTN_RIGHT, now);
        assert!(got.contains(&BannerAction::Send(NotificationsCommand::Close(2))));
        // A left click on a collapsed sheet is a click on its notice's body
        // (§5.6), without waiting for the fan.
        let left = click_at(&mut p, (x, y), celestina_ui::BTN_LEFT, now);
        assert!(left.contains(&BannerAction::OpenPage), "{left:?}");
        assert!(left.contains(&BannerAction::Send(NotificationsCommand::Close(2))));
        // A press that began elsewhere does not click it.
        let away = (x + 600.0, y);
        p.pointer(
            &InputEvent::PointerPress {
                x: away.0,
                y: away.1,
                button: celestina_ui::BTN_LEFT,
                serial: 3,
            },
            now,
        );
        let release = InputEvent::PointerRelease {
            x,
            y,
            button: celestina_ui::BTN_LEFT,
            serial: 4,
        };
        assert!(!p
            .pointer(&release, now)
            .actions
            .contains(&BannerAction::OpenPage));
    }

    #[test]
    fn a_press_on_a_sheet_that_fans_out_before_the_release_still_clicks() {
        let (mut p, _, now, _) = showing(3);
        let look = p.model.look(now);
        let sheet = look.sheets[0];
        let press_at = (
            sheet.rect.x + sheet.rect.w / 2.0,
            look.island.0.y + look.island.0.h + 3.0,
        );
        p.pointer(&InputEvent::PointerLeave, now);
        p.pointer(
            &InputEvent::PointerMotion {
                x: press_at.0,
                y: press_at.1,
            },
            now,
        );
        p.pointer(
            &InputEvent::PointerPress {
                x: press_at.0,
                y: press_at.1,
                button: celestina_ui::BTN_LEFT,
                serial: 1,
            },
            now,
        );
        // The hover fans the sheets out; the release comes once sheet 2 is a
        // card with its content, over that card.
        let later = ms(now, 600);
        prepare(&mut p, later);
        let fanned = p.model.look(later);
        let card = fanned
            .sheets
            .iter()
            .find(|s| s.id == 2)
            .expect("sheet 2 fanned");
        assert!(card.content > 0.5, "fanned: {card:?}");
        let release = InputEvent::PointerRelease {
            x: card.rect.x + card.rect.w / 2.0,
            y: card.rect.y + card.rect.h / 2.0,
            button: celestina_ui::BTN_LEFT,
            serial: 2,
        };
        let got = p.pointer(&release, later).actions;
        assert!(got.contains(&BannerAction::OpenPage), "{got:?}");
        assert!(got.contains(&BannerAction::Send(NotificationsCommand::Close(2))));
    }

    #[test]
    fn a_left_click_on_the_notice_body_reaches_the_app() {
        let (mut p, _, now, at) = showing(1);
        let got = click_at(&mut p, at, celestina_ui::BTN_LEFT, now);
        assert!(got.contains(&BannerAction::OpenPage), "{got:?}");
        assert!(got.contains(&BannerAction::Send(NotificationsCommand::Close(1))));
    }

    #[test]
    fn the_close_button_closes_it() {
        let (mut p, _, now, _) = showing(1);
        let Some(node) = p.cards.node_by_key(dismiss_key(1)) else {
            panic!("no close button");
        };
        let r = p.cards.rect(node);
        let anchor = p.island_anchor();
        let Some(card) = p.cards.node_by_key(banner_key(1)) else {
            panic!("no card");
        };
        let laid = p.cards.rect(card);
        // The button's place on screen: its place in the card moved to
        // where the Island paints the card.
        let at = (
            r.x - laid.x + anchor.0 + r.w / 2.0,
            r.y - laid.y + anchor.1 + r.h / 2.0,
        );
        let got = click_at(&mut p, at, celestina_ui::BTN_LEFT, now);
        assert!(got.contains(&BannerAction::Send(NotificationsCommand::Close(1))));
    }

    #[test]
    fn a_hovered_notice_takes_the_row_wash_and_no_hairline() {
        let (mut p, _, now, at) = showing(2);
        let motion = InputEvent::PointerMotion { x: at.0, y: at.1 };
        p.pointer(&motion, now);
        let Some(card) = p.cards.node_by_key(banner_key(2)) else {
            panic!("no card");
        };
        assert_eq!(p.cards.highlight().hovered, Some(card));
        assert_eq!(p.cards.box_roles(card), (Some(Role::RowHover), None));
        assert_eq!(p.cards.box_hairline(card), None);
    }

    #[test]
    fn hover_and_leave_send_hover_commands_and_release_on_destroy() {
        let (mut p, _, now, at) = showing(2);
        let motion = |x: f32, y: f32| InputEvent::PointerMotion { x, y };
        assert_eq!(
            p.pointer(&motion(at.0, at.1), now).actions,
            vec![hover(true)]
        );
        assert!(p.model().holds_timeouts());
        // Moving within the notice says nothing new.
        assert!(p
            .pointer(&motion(at.0 + 3.0, at.1 - 2.0), now)
            .actions
            .is_empty());
        // Beside it is leaving.
        assert_eq!(
            p.pointer(&motion(at.0 + 500.0, at.1), now).actions,
            vec![hover(false)]
        );
        p.pointer(&motion(at.0, at.1), now);
        assert_eq!(
            p.pointer(&InputEvent::PointerLeave, now).actions,
            vec![hover(false)]
        );
        // A surface that goes away while hovered lets the clock run again.
        p.pointer(&motion(at.0, at.1), now);
        assert_eq!(p.release_hover(), Some(NotificationsCommand::Hover(false)));
        assert_eq!(p.release_hover(), None, "once");
        // The notices all went while hovered: the hover goes with them.
        let (mut p, t0, now, at) = showing(1);
        p.pointer(&motion(at.0, at.1), now);
        p.set_toasts(&[], ms(t0, 2100));
        assert!(!p.model().holds_timeouts());
        assert_eq!(p.take_hold(), Some(NotificationsCommand::Hover(false)));
    }

    fn vol(percent: u8, muted: bool) -> Level {
        Level {
            kind: celestina_shell::osd::Kind::Volume,
            percent,
            muted,
        }
    }

    fn laid_level(level: Level) -> Tree {
        let mut tree = Tree::new(true, &Theme::dark());
        tree.apply(level_view(&Theme::dark(), level), Instant::now());
        tree.layout_measured((1920.0, 440.0), fake_measure);
        tree
    }

    fn rect_by(tree: &Tree, name: &'static str) -> Rect {
        let node = tree.node_by_key(Key::named(name)).expect("node");
        tree.rect(node)
    }

    #[test]
    fn the_level_face_is_274_by_40_with_icon_track_and_label() {
        let tree = laid_level(vol(50, false));
        let row = rect_by(&tree, "level-row");
        assert_eq!((row.w, row.h), (274.0, 40.0));
        let icon = rect_by(&tree, "level-icon");
        assert_eq!((icon.w, icon.h), (18.0, 18.0));
        assert_eq!(icon.x - row.x, 16.0, "padding");
        let track = rect_by(&tree, "level-track");
        assert_eq!(
            (track.w, track.h),
            (160.0, Theme::dark().linear_track_height)
        );
        assert_eq!(track.x - (icon.x + icon.w), 12.0, "gap");
        assert_eq!(rect_by(&tree, "level-fill").w, 80.0);
        let label = rect_by(&tree, "level-label");
        assert_eq!(label.w, 40.0);
        assert_eq!(label.x - (track.x + track.w), 12.0, "gap");
        assert_eq!(row.x + row.w - (label.x + label.w), 16.0, "padding");
        // 100 % fills the track; over 100 is clamped.
        assert_eq!(rect_by(&laid_level(vol(100, false)), "level-fill").w, 160.0);
        assert_eq!(rect_by(&laid_level(vol(250, false)), "level-fill").w, 160.0);
    }

    #[test]
    fn the_level_face_uses_the_displays_icons_muted_or_not() {
        assert_eq!(icon_of_level(vol(7, false)), "media-volume");
        assert_eq!(icon_of_level(vol(7, true)), "media-volume-muted");
        let mic = Level {
            kind: celestina_shell::osd::Kind::Microphone,
            percent: 7,
            muted: true,
        };
        assert_eq!(icon_of_level(mic), "mic-off");
    }

    #[test]
    fn a_level_holds_the_notice_timeout_once_and_lets_go_once() {
        let t0 = Instant::now();
        let mut p = painter(false);
        p.set_toasts(&snapshot(&machine_with(1)).toasts, t0);
        assert_eq!(p.take_hold(), None);
        p.set_level(Some(vol(40, false)), ms(t0, 100));
        assert_eq!(p.take_hold(), Some(NotificationsCommand::Hover(true)));
        // Another reading changes nothing for the server.
        p.set_level(Some(vol(45, false)), ms(t0, 200));
        assert_eq!(p.take_hold(), None);
        // The notice closed by its program while held: still held.
        p.set_toasts(&[], ms(t0, 300));
        assert_eq!(p.take_hold(), None);
        p.set_level(None, ms(t0, 400));
        assert_eq!(p.take_hold(), Some(NotificationsCommand::Hover(false)));
        assert_eq!(p.take_hold(), None);
        assert!(!p.wants_surface(ms(t0, 5000)));
    }

    #[test]
    fn a_level_alone_keeps_the_surface_until_it_leaves_and_the_island_is_back() {
        let t0 = Instant::now();
        let mut p = painter(false);
        assert!(!p.wants_surface(t0));
        p.set_level(Some(vol(40, false)), t0);
        assert!(p.wants_surface(ms(t0, 5000)));
        p.set_level(None, ms(t0, 5000));
        assert!(p.wants_surface(ms(t0, 5100)), "still shrinking");
        assert!(!p.wants_surface(ms(t0, 6000)));
        // A level that dies with its surface lets the clock run.
        p.set_level(Some(vol(40, false)), ms(t0, 7000));
        assert_eq!(p.take_hold(), Some(NotificationsCommand::Hover(true)));
        assert_eq!(p.release_hover(), Some(NotificationsCommand::Hover(false)));
    }

    #[test]
    fn the_level_face_is_laid_out_when_it_shows() {
        let t0 = Instant::now();
        let mut p = painter(false);
        p.set_level(Some(vol(30, false)), t0);
        prepare(&mut p, ms(t0, 400));
        assert_eq!(p.level_applied, Some(vol(30, false)));
        assert!(p.level.node_by_key(Key::named("level-row")).is_some());
        p.set_level(Some(vol(35, true)), ms(t0, 500));
        prepare(&mut p, ms(t0, 600));
        assert_eq!(p.level_applied, Some(vol(35, true)));
    }

    #[test]
    fn a_change_that_shows_nothing_asks_for_no_frame() {
        let t0 = Instant::now();
        let mut p = painter(false);
        let toasts = snapshot(&machine_with(1)).toasts;
        let changed = p.set_toasts(&toasts, t0);
        assert!(p.needs_frame(changed, t0), "a notice arriving animates");
        let same = p.set_toasts(&toasts, ms(t0, 3000));
        assert!(!p.needs_frame(same, ms(t0, 3000)), "nothing changed");
        // Settled at rest, a change that leaves nothing to show is no frame.
        let calm = painter(false);
        assert!(!calm.needs_frame(true, t0));
    }

    /// The level display is on `showing(n)`'s Island, past its motions; the
    /// level's centre.
    fn with_level(n: usize) -> (NoticePainter, Instant, (f32, f32)) {
        let (mut p, t0, _, _) = showing(n);
        let on = ms(t0, 2100);
        p.set_level(Some(vol(40, false)), on);
        let now = ms(on, 2000);
        prepare(&mut p, now);
        p.take_hold();
        let island = p.model.look(now).island.0;
        (
            p,
            now,
            (island.x + island.w / 2.0, island.y + island.h / 2.0),
        )
    }

    #[test]
    fn the_level_display_takes_no_input() {
        for toasts in [0, 1, 3] {
            let (mut p, now, at) = with_level(toasts);
            assert_eq!(p.model.look(now).faces[0].kind, FaceKind::Level);
            for button in [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE] {
                assert_eq!(
                    click_at(&mut p, at, button, now),
                    vec![],
                    "{toasts} {button}"
                );
            }
            let wheel = InputEvent::Axis {
                x: at.0,
                y: at.1,
                horizontal: 0.0,
                vertical: -10.0,
                notches: 0.0,
            };
            assert!(p.pointer(&wheel, now).actions.is_empty(), "{toasts}");
            // Its glass lets every click through.
            assert!(input_regions(&p.model.look(now), rest().rect).is_empty());
        }
    }

    #[test]
    fn the_island_takes_input_again_when_the_level_leaves() {
        let (mut p, now, _) = with_level(1);
        p.set_level(None, now);
        let back = ms(now, 2000);
        prepare(&mut p, back);
        let look = p.model.look(back);
        assert!(!input_regions(&look, rest().rect).is_empty());
        let at = (
            look.island.0.x + look.island.0.w / 2.0,
            look.island.0.y + CAPSULE_H + 30.0,
        );
        let got = click_at(&mut p, at, BTN_RIGHT, back);
        assert!(got.contains(&BannerAction::Send(NotificationsCommand::Close(1))));
    }

    #[test]
    fn one_scroll_closes_one_notice() {
        let (mut p, _, now, at) = showing(3);
        let wheel = |vertical| InputEvent::Axis {
            x: at.0,
            y: at.1,
            horizontal: 0.0,
            vertical,
            notches: 0.0,
        };
        let close = BannerAction::Send(NotificationsCommand::Close(3));
        // A touchpad swipe: events every 16 ms, a second long.
        let mut closes = 0;
        for i in 0..60 {
            let got = p.pointer(&wheel(-3.0), ms(now, i * 16)).actions;
            closes += got
                .iter()
                .filter(|a| matches!(a, BannerAction::Send(NotificationsCommand::Close(_))))
                .count();
        }
        assert_eq!(closes, 1);
        // A burst of three events closes one too, and so does the swipe's
        // tail that turns downwards.
        let t = ms(now, 5000);
        let mut closes = 0;
        for (i, v) in [-15.0, -15.0, -15.0, 4.0, -2.0].into_iter().enumerate() {
            let got = p.pointer(&wheel(v), ms(t, i as u64 * 40)).actions;
            closes += got.iter().filter(|a| **a == close).count();
        }
        assert_eq!(closes, 1);
        // 300 ms without an axis event ends the gesture: the next closes.
        let later = ms(t, 160 + 300);
        assert!(p.pointer(&wheel(-15.0), later).actions.contains(&close));
        // The gesture ends only with time: a swipe that passes over no
        // notice (the layout moved under a still pointer, or a gap) and
        // comes back within 300 ms closes nothing more.
        assert!(!p
            .pointer(&wheel(-15.0), ms(later, 20))
            .actions
            .contains(&close));
        let gap = InputEvent::Axis {
            x: at.0 + 500.0,
            y: at.1,
            horizontal: 0.0,
            vertical: -15.0,
            notches: 0.0,
        };
        assert!(!p.pointer(&gap, ms(later, 36)).actions.contains(&close));
        assert!(!p
            .pointer(&wheel(-15.0), ms(later, 52))
            .actions
            .contains(&close));
        // 300 ms after the last event, the next scroll closes again.
        assert!(p
            .pointer(&wheel(-15.0), ms(later, 52 + 300))
            .actions
            .contains(&close));
    }

    #[test]
    fn the_cards_of_a_notice_that_left_stay_while_it_fades() {
        let (mut p, t0, now, _) = showing(2);
        assert_eq!(p.shown.len(), 2);
        // The newest closes: its face fades, so its card stays in the tree
        // until the fade is done; the next notice's card is there too.
        let rest = snapshot(&machine_with(2)).toasts[1..].to_vec();
        let gone = ms(t0, 2100);
        p.set_toasts(&rest, gone);
        prepare(&mut p, ms(gone, 20));
        assert!(p.shown.contains(&2), "fading");
        assert!(p.shown.contains(&1));
        prepare(&mut p, ms(gone, 3000));
        assert_eq!(p.shown, vec![1], "gone");
        assert!(now < gone);
    }

    #[test]
    fn every_live_notice_is_kept_and_has_a_card() {
        let snap = snapshot(&machine_with(8));
        let ids: Vec<u32> = snap.toasts.iter().map(|n| n.id).collect();
        assert_eq!(ids, vec![8, 7, 6, 5, 4, 3, 2, 1]);
        let (p, ..) = showing(8);
        assert_eq!(p.model().toasts().len(), 8);
        assert!(p.cards.node_by_key(banner_key(8)).is_some());
    }

    #[test]
    fn reduced_motion_makes_the_geometry_jump() {
        let t0 = Instant::now();
        let mut p = painter(true);
        p.set_toasts(&snapshot(&machine_with(1)).toasts, t0);
        let look = p.model.look(t0);
        assert_eq!(look.island.0.w, BANNER_W);
        assert_eq!(
            look.island.0.h,
            CAPSULE_H + banner_height(&Theme::dark(), false)
        );
    }

    fn one(actions: &[&str]) -> Notification {
        let mut machine = Notifications::new();
        machine.post(&incoming("s", Urgency::Normal, actions), 0);
        machine.live()[0].clone()
    }

    #[test]
    fn click_runs_the_default_action_or_opens_the_page() {
        let with = one(&["default", "Open", "reply", "Reply"]);
        assert_eq!(
            actions_for(std::slice::from_ref(&with), banner_key(with.id)),
            vec![BannerAction::Send(NotificationsCommand::Invoke(
                with.id,
                DEFAULT_ACTION.to_owned()
            ))]
        );
        let without = one(&["reply", "Reply"]);
        assert_eq!(
            actions_for(std::slice::from_ref(&without), banner_key(without.id)),
            vec![
                BannerAction::OpenPage,
                BannerAction::Send(NotificationsCommand::Close(without.id))
            ]
        );
        // The default is the body's: its button is not drawn, so the
        // first button is the reply.
        assert_eq!(
            actions_for(std::slice::from_ref(&with), action_key(with.id, 0)),
            vec![BannerAction::Send(NotificationsCommand::Invoke(
                with.id,
                "reply".to_owned()
            ))]
        );
        assert_eq!(
            actions_for(std::slice::from_ref(&with), dismiss_key(with.id)),
            vec![BannerAction::Send(NotificationsCommand::Close(with.id))]
        );
        // Another banner's keys, an unknown button: nothing.
        assert!(actions_for(std::slice::from_ref(&with), banner_key(99)).is_empty());
        assert!(actions_for(std::slice::from_ref(&with), action_key(with.id, 3)).is_empty());
        assert!(actions_for(std::slice::from_ref(&with), Key::named("banners")).is_empty());
    }

    #[test]
    fn dismiss_all_closes_every_live_notification_with_reason_dismissed() {
        let mut machine = machine_with(4);
        machine.post(&incoming("c", Urgency::Critical, &[]), 9);
        let closed = machine.dismiss_all();
        assert_eq!(closed.len(), 5);
        assert!(closed.iter().all(|c| c.reason == CloseReason::Dismissed));
        let snap = snapshot(&machine);
        assert!(snap.toasts.is_empty() && snap.live.is_empty());
        assert_eq!(snap.history.len(), 5);
        assert_eq!(snap.unread, 0, "a dismissal is the person having seen it");
        // Each banner's dismiss names its own notification.
        let machine = machine_with(3);
        let snap = snapshot(&machine);
        for n in &snap.toasts {
            assert_eq!(
                actions_for(&snap.toasts, dismiss_key(n.id)),
                vec![BannerAction::Send(NotificationsCommand::Close(n.id))]
            );
        }
    }

    #[test]
    fn do_not_disturb_hides_banners_but_keeps_history() {
        let mut machine = machine_with(2);
        machine.set_quiet(true);
        machine.post(&incoming("c", Urgency::Critical, &[]), 5);
        let snap = snapshot(&machine);
        let ids: Vec<u32> = snap.toasts.iter().map(|n| n.id).collect();
        assert_eq!(ids, vec![3], "only the critical one interrupts");
        assert_eq!(snap.live.len(), 3, "the others wait for the page");
        let rows = super::super::history::history_rows(&snap, 0, 0);
        assert_eq!(rows.len(), 3);
        // Nothing but critical: no banner at all, and the page keeps them.
        let quiet = snapshot(&{
            let mut m = machine_with(2);
            m.set_quiet(true);
            m
        });
        assert!(quiet.toasts.is_empty());
        let mut painter = painter(false);
        let t0 = Instant::now();
        assert!(!painter.set_toasts(&quiet.toasts, t0));
        assert!(painter.model().at_rest(t0), "no notice, no surface");
        assert_eq!(super::super::history::history_rows(&quiet, 0, 0).len(), 2);
    }

    #[test]
    fn the_icon_is_a_theme_name_or_the_fallback_and_a_path_is_never_read() {
        assert_eq!(
            icon_of(Some(&Image::Name("firefox".to_owned()))),
            (IconKey::Theme("firefox".to_owned()), None)
        );
        for image in [Some(Image::Path("/etc/passwd".to_owned())), None] {
            assert_eq!(
                icon_of(image.as_ref()),
                (IconKey::Semantic(FALLBACK_ICON), Some(Role::TextLo))
            );
        }
    }
    fn with_style(mut n: Notification, style: ActionStyle) -> Notification {
        for a in &mut n.actions {
            a.style = style;
        }
        n
    }

    fn busy(n: Notification) -> Notification {
        Notification { busy: true, ..n }
    }

    fn view_find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| view_find(c, key))
    }

    fn island_card(n: &Notification) -> View {
        let theme = Theme::dark();
        with_cx(&theme, |cx| cards_view(&theme, &[n], 0, 0.0, cx))
    }

    /// The page card of `n`, built at rest.
    fn page_in(n: &Notification, w: f32, spin: f32) -> View {
        let theme = Theme::dark();
        with_cx(&theme, |cx| page_card(&theme, n, w, spin, cx))
    }

    /// `f` with a `ViewCx` at rest over an empty tree, in `theme`.
    fn with_cx<R>(theme: &Theme, f: impl FnOnce(&ViewCx<'_>) -> R) -> R {
        let look = SurfaceLook {
            theme,
            size: (1920.0, SURFACE_H as f32),
            text_scale: 1.0,
            reduced_motion: true,
        };
        ControlSurface::new().build(&look, &Tree::new(true, theme), Instant::now(), f)
    }

    /// The suite's button for the `i`th action of `n` as the banner names it.
    fn suite_button(n: &Notification, i: usize, label: &str, kind: ButtonKind) -> View {
        let mut b = with_cx(&Theme::dark(), |cx| {
            controls::button(action_key(n.id, i), label, kind, true, cx)
        });
        // The banner routes the click only: no tab stop.
        b.focusable = false;
        b
    }

    #[test]
    fn a_dangerous_action_uses_the_destructive_kind() {
        let n = with_style(one(&["go", "Go"]), ActionStyle::Danger);
        let tree = island_card(&n);
        let b = view_find(&tree, action_key(n.id, 0)).expect("button");
        assert_eq!(*b, suite_button(&n, 0, "Go", ButtonKind::Destructive));
    }

    #[test]
    fn banner_actions_map_roles_to_kinds_and_keep_their_keys() {
        // No action style asks for the accent: a banner has no main button.
        assert_eq!(action_kind(ActionStyle::Danger), ButtonKind::Destructive);
        assert_eq!(action_kind(ActionStyle::Neutral), ButtonKind::Normal);
        let mut n = one(&["default", "Open", "reply", "Reply", "del", "Delete"]);
        for a in &mut n.actions {
            if a.key == "del" {
                a.style = ActionStyle::Danger;
            }
        }
        let tree = island_card(&n);
        for (i, key, label, kind) in [
            (0, "reply", "Reply", ButtonKind::Normal),
            (1, "del", "Delete", ButtonKind::Destructive),
        ] {
            let b = view_find(&tree, action_key(n.id, i)).expect("button");
            assert_eq!(*b, suite_button(&n, i, label, kind), "action {key}");
            assert_eq!(
                actions_for(std::slice::from_ref(&n), action_key(n.id, i)),
                vec![BannerAction::Send(NotificationsCommand::Invoke(
                    n.id,
                    key.to_owned()
                ))]
            );
        }
        assert!(
            view_find(&tree, action_key(n.id, 2)).is_none(),
            "the default is the body's"
        );
    }

    #[test]
    fn a_banners_buttons_fit_at_text_scales_1_0_and_1_3() {
        for scale in [1.0, 1.3] {
            let theme = Theme::dark().scaled(scale);
            let t0 = Instant::now();
            let mut p = NoticePainter::new(&theme, rest(), false);
            p.size = (1920.0, SURFACE_H as f32);
            let mut machine = Notifications::new();
            machine.post(&incoming("with", Urgency::Normal, &["reply", "Reply"]), 0);
            let snap = snapshot(&machine);
            p.set_toasts(&snap.toasts, t0);
            prepare(&mut p, ms(t0, 2000));
            let n = &snap.toasts[0];
            let rect = |key| {
                p.cards
                    .node_by_key(key)
                    .map(|node| p.cards.rect(node))
                    .unwrap_or_else(|| panic!("no node for {key:?}"))
            };
            let (card, b) = (rect(banner_key(n.id)), rect(action_key(n.id, 0)));
            assert_eq!(
                b.h,
                celestina_tokens::generated::control::CAPSULE_BUTTON_HEIGHT,
                "at {scale}"
            );
            assert!(
                b.y >= card.y && b.y + b.h <= card.y + card.h,
                "the button is inside its banner at {scale}: {b:?} in {card:?}"
            );
            let row = rect(Key::indexed("banner-buttons", u64::from(n.id)));
            assert!(row.h >= b.h, "the row does not cut the button at {scale}");
        }
    }

    #[test]
    fn cards_fit_at_roomy_130() {
        use celestina_tokens::{Density, Roundness};
        let theme = Theme::with_look(
            &celestina_paint::MaterialStyle::default(),
            Density::Roomy,
            Roundness::Current,
        )
        .scaled(1.3);
        let inside = |tree: &Tree, root: Key| {
            let root = tree
                .node_by_key(root)
                .unwrap_or_else(|| panic!("no {root:?}"));
            let card = tree.rect(root);
            for part in ["banner-header", "banner-body", "banner-buttons"] {
                if let Some(node) = tree.node_by_key(Key::indexed(part, 1)) {
                    let r = tree.rect(node);
                    assert!(
                        r.y >= card.y && r.y + r.h <= card.y + card.h,
                        "{part} {r:?} leaves {card:?}"
                    );
                }
            }
        };
        for actions in [&[][..], &["reply", "Reply"][..]] {
            let mut machine = Notifications::new();
            machine.post(&incoming("summary", Urgency::Normal, actions), 0);
            let snap = snapshot(&machine);
            let n = &snap.toasts[0];
            // The Island's notice.
            let t0 = Instant::now();
            let mut p = NoticePainter::new(&theme, rest(), false);
            p.size = (1920.0, SURFACE_H as f32);
            p.set_toasts(&snap.toasts, t0);
            prepare(&mut p, ms(t0, 2000));
            inside(&p.cards, banner_key(n.id));
            assert_eq!(
                p.model.look(ms(t0, 2000)).island.0.h,
                CAPSULE_H + banner_height(&theme, !actions.is_empty())
            );
            // The card in a page.
            let card = with_cx(&theme, |cx| page_card(&theme, n, 400.0, 0.0, cx));
            let mut tree = Tree::new(true, &theme);
            tree.apply(
                view::col(Key::named("page")).size(400.0, 400.0).child(card),
                t0,
            );
            tree.layout_measured((400.0, 400.0), fake_measure);
            inside(&tree, banner_key(n.id));
        }
        // The level face keeps the capsule's size, whatever the density.
        let level = Level {
            kind: celestina_shell::osd::Kind::Volume,
            percent: 100,
            muted: false,
        };
        let mut tree = Tree::new(true, &theme);
        tree.apply(level_view(&theme, level), Instant::now());
        tree.layout_measured((LEVEL_W, LEVEL_H), fake_measure);
        let label = tree
            .node_by_key(Key::named("level-label"))
            .map(|node| tree.rect(node))
            .expect("the label");
        assert!(label.x + label.w <= LEVEL_W, "{label:?}");
    }

    #[test]
    fn the_page_card_draws_its_actions_with_the_suites_buttons() {
        for (style, kind) in [
            (ActionStyle::Danger, ButtonKind::Destructive),
            (ActionStyle::Neutral, ButtonKind::Normal),
        ] {
            let n = with_style(one(&["go", "Go"]), style);
            let card = page_in(&n, 400.0, 0.0);
            let b = view_find(&card, action_key(n.id, 0)).expect("button");
            assert_eq!(*b, suite_button(&n, 0, "Go", kind), "{style:?}");
        }
    }

    #[test]
    fn a_shell_notice_icon_is_drawn_in_its_role() {
        let shell = |role| Notification {
            image: Some(Image::Name("hourglass".to_owned())),
            app_icon: None,
            last_picture: None,
            desktop_entry: None,
            origin: Origin::Shell(ShellOrigin {
                source: NoticeSource::Unresponsive,
                slot: 1,
            }),
            icon_role: role,
            ..one(&[])
        };
        for (role, tint) in [
            (Some(IconRole::Warning), Role::Warning),
            (Some(IconRole::Danger), Role::Danger),
            (None, Role::TextLo),
        ] {
            let n = shell(role);
            let key = Key::indexed("banner-icon", u64::from(n.id));
            for tree in [island_card(&n), page_in(&n, 400.0, 0.0)] {
                let icon = view_find(&tree, key).expect("icon");
                assert!(matches!(
                    &icon.kind,
                    ViewKind::Icon { key: IconKey::Semantic("hourglass"), tint: Some(t), .. }
                        if *t == tint
                ));
            }
        }
        let bus = Notification {
            origin: Origin::Bus,
            ..shell(None)
        };
        assert_eq!(
            notice_icon(&bus),
            (IconKey::Theme("hourglass".to_owned()), None)
        );
    }

    #[test]
    fn a_busy_notice_shows_a_spinner_and_no_buttons() {
        let n = busy(one(&["go", "Go"]));
        for tree in [island_card(&n), page_in(&n, 400.0, 0.0)] {
            assert!(view_find(&tree, action_key(n.id, 0)).is_none());
            assert!(view_find(&tree, Key::indexed("banner-buttons", u64::from(n.id))).is_none());
            let spinner = view_find(&tree, banner_spinner_key(n.id)).expect("spinner");
            assert!(matches!(
                &spinner.kind,
                ViewKind::Icon {
                    key: IconKey::Semantic("loader-circle"),
                    tint: Some(Role::TextLo),
                    ..
                }
            ));
            assert!(view_find(&tree, dismiss_key(n.id)).is_some(), "the x stays");
        }
        let idle = one(&["go", "Go"]);
        assert!(view_find(&island_card(&idle), banner_spinner_key(idle.id)).is_none());
    }

    #[test]
    fn a_busy_notice_has_the_height_without_buttons() {
        let n = busy(one(&["go", "Go"]));
        assert_eq!(buttons(&n).count(), 0);
        assert_eq!(page_card_height(&Theme::dark(), &n), PAGE_CARD_H);
        let t0 = Instant::now();
        let mut model = IslandNotice::new(&Theme::dark(), true);
        model.set_rest(rest(), t0);
        model.set_toasts(std::slice::from_ref(&n), t0);
        assert_eq!(
            model.look(t0).island.0.h,
            CAPSULE_H + banner_height(&Theme::dark(), false)
        );
    }

    #[test]
    fn the_spinner_turns_a_full_turn_in_900_ms() {
        assert_eq!(spinner_angle(Duration::from_millis(900), false), 360.0);
        assert_eq!(spinner_angle(Duration::from_millis(450), false), 180.0);
        assert_eq!(spinner_angle(Duration::ZERO, false), 0.0);
    }

    #[test]
    fn the_spinner_turns_in_twelve_steps() {
        let at = |ms| spinner_angle(Duration::from_millis(ms), false);
        assert_eq!(at(74), 0.0);
        assert_eq!(at(75), 30.0);
        assert_eq!(at(899), 330.0);
        let born = Instant::now();
        assert_eq!(spinner_wait(born, born), Duration::from_millis(75));
        assert_eq!(spinner_wait(born, ms(born, 70)), Duration::from_millis(5));
        assert_eq!(spinner_wait(born, ms(born, 75)), Duration::from_millis(75));
    }

    #[test]
    fn a_busy_notice_names_its_spinner_and_a_click_on_it_never_invokes_the_default() {
        let n = busy(one(&["default", "Open", "go", "Go"]));
        let shown = std::slice::from_ref(&n);
        assert_eq!(
            spinner_name(shown, banner_spinner_key(n.id)),
            Some(copy::BANNER_BUSY)
        );
        let idle = one(&["go", "Go"]);
        assert_eq!(
            spinner_name(std::slice::from_ref(&idle), banner_spinner_key(idle.id)),
            None
        );
        // The work goes on: the body opens the page and neither invokes nor
        // closes, so the producer never reads a dismissal as a cancel.
        assert_eq!(
            actions_for(shown, banner_key(n.id)),
            vec![BannerAction::OpenPage]
        );
    }

    #[test]
    fn the_page_card_turns_the_spinner_by_the_angle_it_is_given() {
        let n = busy(one(&["go", "Go"]));
        let card = page_in(&n, 400.0, 90.0);
        let spinner = view_find(&card, banner_spinner_key(n.id)).expect("spinner");
        assert_eq!(spinner.rotation, 90.0);
    }

    #[test]
    fn reduced_motion_keeps_the_spinner_still() {
        assert_eq!(spinner_angle(Duration::from_millis(450), true), 0.0);
        let t0 = Instant::now();
        let mut p = painter(true);
        p.set_toasts(&[busy(one(&["go", "Go"]))], t0);
        prepare(&mut p, t0);
        assert!(!p.spinning(), "no frame per turn when reduced");
    }

    #[test]
    fn a_frame_per_turn_is_owed_only_while_a_busy_notice_is_shown() {
        let t0 = Instant::now();
        let mut p = painter(false);
        let idle = one(&["go", "Go"]);
        p.set_toasts(std::slice::from_ref(&idle), t0);
        prepare(&mut p, t0);
        assert!(!p.spinning());
        let working = busy(Notification { id: 9, ..idle });
        p.set_toasts(std::slice::from_ref(&working), ms(t0, 10));
        prepare(&mut p, ms(t0, 10));
        assert!(p.spinning());
        let node = p.cards.node_by_key(banner_spinner_key(9)).expect("spinner");
        let first = p.cards.rotation(node, ms(t0, 10));
        prepare(&mut p, ms(t0, 460));
        assert_ne!(p.cards.rotation(node, ms(t0, 460)), first, "it turns");
    }

    #[test]
    fn actions_for_ignores_buttons_of_a_busy_notice() {
        let n = busy(one(&["go", "Go"]));
        assert!(actions_for(std::slice::from_ref(&n), action_key(n.id, 0)).is_empty());
    }
}
