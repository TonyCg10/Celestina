//! Boards 2 and 3: the pointer's speed, the wheel and the thumb wheel.

use celestina_app::{
    controls::{card, section_label, SliderSpec},
    ViewCx,
};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View};
use turmalina_core::{
    profile::{ThumbWheelSettings, WheelSettings},
    Action, Capability, Device,
};

use super::{
    parts::Part,
    rows::{self, Row},
};
use crate::{
    action_menu, copy,
    page::Shown,
    profiles::{self, base_speed, base_thumb, base_wheel, thumb_own, wheel_own},
};

/// The wheel's threshold runs 0 to this on the slider. Token candidate: the
/// preview's 10 sits at 40 %.
pub const THRESHOLD_MAX: u8 = 25;

/// The thumb wheel's speed runs 1 to this.
pub const THUMB_SPEED_MAX: u8 = 5;

/// What the slider of the pointer's speed spans: min, max, step.
pub fn speed_range(device: &Device) -> Option<(u16, u16, u16)> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::PointerSpeed { min, max, step, .. } => Some((*min, *max, (*step).max(1))),
            _ => None,
        })
}

/// The dpi a slider `level` stands for.
pub fn speed_at(range: (u16, u16, u16), level: u8) -> u16 {
    let (min, max, step) = range;
    min.saturating_add(u16::from(level).saturating_mul(step))
        .min(max)
}

/// The speed the pointer plate shows: the overlay's own, else the device's.
pub fn speed(device: &Device, shown: &Shown) -> Option<u16> {
    let base = base_speed(device)?;
    Some(
        match shown.overlay().map(|profile| &profile.pointer_speed) {
            Some(turmalina_core::Field::Own(own)) => *own,
            _ => base,
        },
    )
}

pub fn wheel(device: &Device, shown: &Shown) -> Option<WheelSettings> {
    Some(profiles::wheel_shown(&base_wheel(device)?, shown.overlay()))
}

pub fn thumb(device: &Device, shown: &Shown) -> Option<ThumbWheelSettings> {
    Some(profiles::thumb_shown(&base_thumb(device)?, shown.overlay()))
}

fn plain<'a>(shown: &Shown, own: bool, words: &'a str) -> &'a str {
    if matches!(shown.scope, profiles::Scope::App(_)) && !own {
        copy::AS_IN_ALL
    } else {
        words
    }
}

/// "Puntero": the speed.
pub fn pointer_plate(device: &Device, shown: &Shown, key: Key, cx: &ViewCx<'_>) -> View {
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-pointer"),
        copy::GROUP_POINTER,
        cx,
    )];
    if let (Some(range), Some(value)) = (speed_range(device), speed(device, shown)) {
        let own = matches!(
            shown.overlay().map(|profile| &profile.pointer_speed),
            Some(turmalina_core::Field::Own(_))
        );
        let range_text = copy::pointer_speed_range(range.0, range.1);
        let row = Row {
            part: Part::Speed,
            icon: Some("gauge"),
            title: copy::POINTER_SPEED,
            detail: plain(shown, own, &range_text),
            own,
            inset: None,
            title_size: cx.theme.type_scale.row_title,
        };
        let steps = (range.1.saturating_sub(range.0)) / range.2;
        let at = (value.saturating_sub(range.0)) / range.2;
        rows_in.push(rows::level(
            &row,
            &copy::dpi(value),
            &slider_spec(at, steps),
            true,
            cx,
        ));
    }
    card(key, vec![column("turmalina-pointer-rows", rows_in)], cx)
}

fn slider_spec(level: u16, max: u16) -> SliderSpec {
    SliderSpec {
        level: u8::try_from(level).unwrap_or(u8::MAX),
        max: u8::try_from(max).unwrap_or(u8::MAX),
        mark: None,
        glyph: None,
        muted: None,
    }
}

fn column(name: &str, rows_in: Vec<View>) -> View {
    view::col(Key::named(name))
        .gap(spacing::XS)
        .children(rows_in)
}

/// "Rueda": free spin, its threshold, smooth and natural scrolling.
pub fn wheel_plate(device: &Device, shown: &Shown, key: Key, cx: &ViewCx<'_>) -> View {
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-wheel"),
        copy::GROUP_WHEEL,
        cx,
    )];
    if let (Some(base), Some(now)) = (base_wheel(device), wheel(device, shown)) {
        let own = match shown.overlay() {
            Some(profile) => wheel_own(&base, &profile.wheel),
            None => profiles::WheelOwn::default(),
        };
        let size = cx.theme.type_scale.row_title;
        let row = |part, title, detail, own| Row {
            part,
            icon: None,
            title,
            detail,
            own,
            inset: None,
            title_size: size,
        };
        rows_in.push(rows::toggle(
            &row(
                Part::AutoSpin,
                copy::FREE_SPIN_AUTO,
                plain(shown, own.auto_free_spin, copy::FREE_SPIN_AUTO_DETAIL),
                own.auto_free_spin,
            ),
            now.auto_free_spin,
            cx,
        ));
        rows_in.push(rows::level(
            &row(
                Part::Threshold,
                copy::FREE_SPIN_THRESHOLD,
                plain(shown, own.threshold, ""),
                own.threshold,
            ),
            &now.threshold.to_string(),
            &slider_spec(u16::from(now.threshold), u16::from(THRESHOLD_MAX)),
            now.auto_free_spin,
            cx,
        ));
        rows_in.push(rows::toggle(
            &row(
                Part::Smooth,
                copy::SMOOTH_SCROLL,
                plain(shown, own.smooth, copy::SMOOTH_SCROLL_DETAIL),
                own.smooth,
            ),
            now.smooth,
            cx,
        ));
        rows_in.push(rows::toggle(
            &row(
                Part::Natural,
                copy::NATURAL_SCROLL,
                plain(shown, own.natural, copy::NATURAL_SCROLL_DETAIL),
                own.natural,
            ),
            now.natural,
            cx,
        ));
    }
    card(key, vec![column("turmalina-wheel-rows", rows_in)], cx)
}

/// "Rueda lateral": its action, speed and direction.
pub fn thumb_plate(device: &Device, shown: &Shown, key: Key, cx: &ViewCx<'_>) -> View {
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-thumb-wheel"),
        copy::GROUP_THUMB_WHEEL,
        cx,
    )];
    if let (Some(base), Some(now)) = (base_thumb(device), thumb(device, shown)) {
        let own = match shown.overlay() {
            Some(profile) => thumb_own(&base, &profile.thumb_wheel),
            None => profiles::ThumbOwn::default(),
        };
        let size = cx.theme.type_scale.row_title;
        let row = |part, title, own| Row {
            part,
            icon: None,
            title,
            detail: plain(shown, own, ""),
            own,
            inset: None,
            title_size: size,
        };
        let action: &Action = &now.action;
        rows_in.push(rows::dropdown(
            &row(Part::ThumbAction, copy::THUMB_ACTION, own.action),
            &action_menu::name(action, copy::THUMB_SCROLL_HORIZONTAL),
            cx,
        ));
        rows_in.push(rows::level(
            &row(Part::ThumbSpeed, copy::THUMB_SPEED, own.speed),
            copy::thumb_speed(now.speed),
            &slider_spec(u16::from(now.speed), u16::from(THUMB_SPEED_MAX)),
            true,
            cx,
        ));
        rows_in.push(rows::toggle(
            &row(Part::ThumbInvert, copy::THUMB_INVERT, own.inverted),
            now.inverted,
            cx,
        ));
    }
    card(key, vec![column("turmalina-thumb-rows", rows_in)], cx)
}
