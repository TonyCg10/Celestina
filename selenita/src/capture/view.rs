//! The capture line's view: the first line (what to capture, the delay, the
//! destinations and the camera) and, while «Pantalla» is chosen, the outputs
//! line; and the countdown the top bar shows.

use celestina_app::{
    controls::{segmented, segmented_icons, tool_switch, Label},
    View, ViewCx,
};
use celestina_paint::{Role, Theme};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key};
use selenita_core::{names::CAPTURES_FOLDER, target::DELAYS, TargetKind};
use taffy::{AlignItems, FlexWrap, LengthPercentageAuto};

use super::{camera_key, copy_key, delay_key, output_key, save_key, target_key, Capture};
use crate::{
    app, copy,
    round::{accent_round, Face},
};

/// The three targets' icons, in the order of [`TargetKind::ALL`].
const TARGET_ICONS: [&str; 3] = ["monitor", "app-window", "crop"];

/// The icons of the destinations and the camera.
const COPY_ICON: &str = "copy";
const SAVE_ICON: &str = "folder-down";
const CAMERA_ICON: &str = "camera";
const DELAY_ICON: &str = "hourglass";
const OUTPUT_ICON: &str = "monitor";

/// The lines of the capture part of the tool card, top to bottom: the first
/// line, then the outputs line while the screen is chosen, each after a
/// divider but the first.
pub fn lines(capture: &Capture, cx: &ViewCx<'_>) -> Vec<View> {
    let mut lines = vec![first_line(capture, cx)];
    if capture.kind() == TargetKind::Screen {
        lines.push(divider("selenita-divider-outputs"));
        lines.push(outputs_line(capture, cx));
    }
    lines
}

pub fn divider(name: &'static str) -> View {
    view::row(Key::named(name)).height(1.0).fill(Role::Divider)
}

fn first_line(capture: &Capture, cx: &ViewCx<'_>) -> View {
    let mut line = view::row(Key::named("selenita-capture-line"))
        .gap(cx.theme.spacing.md)
        .padding_xy(cx.theme.spacing.sm, cx.theme.spacing.sm)
        .child(targets(capture, cx))
        .child(delay(capture, cx))
        .child(destinations(capture, cx));
    line.style.align_items = AlignItems::CENTER;
    // Under the preview's width the destinations and the camera go on a
    // second line instead of being cut.
    line.style.flex_wrap = FlexWrap::Wrap;
    line
}

fn targets(capture: &Capture, cx: &ViewCx<'_>) -> View {
    let names = [
        copy::TARGET_SCREEN,
        copy::TARGET_WINDOW,
        copy::TARGET_REGION,
    ];
    let items: Vec<(&'static str, Label)> = TARGET_ICONS
        .into_iter()
        .zip(names)
        .zip(copy::KEY_TARGETS)
        .map(|((icon, name), key)| (icon, Label::new(name).key(key)))
        .collect();
    let selected = TargetKind::ALL
        .iter()
        .position(|kind| *kind == capture.kind())
        .unwrap_or(0);
    segmented_icons(target_key(), &items, selected, cx)
}

fn delay(capture: &Capture, cx: &ViewCx<'_>) -> View {
    let selected = DELAYS
        .iter()
        .position(|seconds| *seconds == capture.delay())
        .unwrap_or(0);
    let mut group = view::row(Key::named("selenita-delay-group"))
        .gap(cx.theme.spacing.sm)
        .child(
            view::icon(Key::named("selenita-delay-icon"), DELAY_ICON, icon::SM)
                .tint(Role::TextLo)
                .label(copy::DELAY),
        )
        .child(segmented(delay_key(), &copy::DELAYS, selected, cx));
    group.style.align_items = AlignItems::CENTER;
    group
}

/// The copy and save switches and the camera, kept at the line's right end.
fn destinations(capture: &Capture, cx: &ViewCx<'_>) -> View {
    let fixed = capture.copy_is_fixed();
    let copy_label = if fixed {
        Label::new(copy::COPY).off_because(copy::NIRI_COPIES)
    } else {
        Label::new(copy::COPY)
    };
    let copy_switch = tool_switch(
        copy_key(),
        COPY_ICON,
        copy_label,
        capture.copies(),
        !fixed,
        cx,
    );
    let folder = Label::owned(format!("{} {CAPTURES_FOLDER}", copy::SAVE_IN_FOLDER));
    let save_switch = tool_switch(save_key(), SAVE_ICON, folder, capture.saves(), true, cx);
    let mut group = view::row(Key::named("selenita-destinations"))
        .gap(cx.theme.spacing.sm)
        .child(copy_switch)
        .child(save_switch)
        .child(camera(capture, cx));
    group.style.align_items = AlignItems::CENTER;
    group.style.margin.left = LengthPercentageAuto::auto();
    group
}

/// The round accent camera: it shows the seconds left while a delay runs,
/// and is off while a capture is under way or the picture has no destination.
fn camera(capture: &Capture, cx: &ViewCx<'_>) -> View {
    let off = capture.why_off();
    let label = Label::new(copy::CAPTURE)
        .key(copy::KEY_ENTER)
        .off_because(if capture.is_busy() {
            copy::CAPTURE_UNDER_WAY
        } else {
            copy::NO_DESTINATION
        });
    let face = match capture.seconds_left() {
        Some(left) => Face::Text(left.to_string()),
        None => Face::Icon(CAMERA_ICON),
    };
    accent_round(camera_key(), &face, &label, off.is_none(), cx)
}

fn outputs_line(capture: &Capture, cx: &ViewCx<'_>) -> View {
    let mut names = vec![copy::ALL_OUTPUTS];
    names.extend(capture.outputs().iter().map(String::as_str));
    let mut line = view::row(Key::named("selenita-outputs-line"))
        .gap(cx.theme.spacing.sm)
        .padding_xy(cx.theme.spacing.sm, cx.theme.spacing.sm)
        .child(
            view::icon(Key::named("selenita-outputs-icon"), OUTPUT_ICON, icon::SM)
                .tint(Role::TextLo)
                .label(copy::OUTPUTS),
        )
        .child(segmented(
            output_key(),
            &names,
            capture.selected_output(),
            cx,
        ));
    line.style.align_items = AlignItems::CENTER;
    line
}

/// The top bar's status while a delay runs: the hourglass and the seconds
/// left; nothing otherwise.
pub fn status(capture: &Capture, theme: &Theme) -> Option<View> {
    let left = capture.seconds_left()?;
    let mut status = view::row(Key::named("selenita-status-delay"))
        .gap(theme.spacing.xs)
        .child(
            view::icon(
                Key::named("selenita-status-delay-icon"),
                DELAY_ICON,
                icon::SM,
            )
            .tint(Role::TextLo),
        )
        .child(app::status_text(theme, &copy::seconds_left(left)));
    status.style.align_items = AlignItems::CENTER;
    Some(status)
}
