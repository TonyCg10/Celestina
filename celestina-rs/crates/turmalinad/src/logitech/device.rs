//! One HID++ device on a link: its capabilities read from the features it
//! has, each `SetValue` written and read back, and control diversion.

use turmalina_core::profile::Effective;
use turmalina_core::{Action, Capability, Control as CoreControl, ControlId, SetValue};
use turmalina_hidpp::controls::{self, Control};
use turmalina_hidpp::{
    backlight, battery, dpi, fn_inversion, hosts, names, thumb_wheel, wheel, FeatureTable,
    HidppError, Link, Transport,
};

/// Thumb-wheel speed until one is chosen; the window's slider runs 1..=100.
pub(crate) const THUMB_SPEED_DEFAULT: u8 = 50;

pub(crate) use crate::driver::NOT_HERE;

/// Every capability the device's features give, in the window's order.
/// A feature that fails to read is left out; the device stays listed.
pub(crate) fn capabilities<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    controls: &[Control],
    kept: &Effective,
) -> Vec<Capability> {
    let mut out = Vec::new();
    if let Ok(b) = battery::read(link, slot, table) {
        out.push(Capability::Battery { cells: b.cells() });
    }
    if !controls.is_empty() {
        out.push(controls_capability(controls, kept));
    }
    for field in FIELDS {
        if let Ok(c) = read(link, slot, table, field, kept) {
            out.push(c);
        }
    }
    out
}

/// The features a set reads back, by the capability they fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Feature {
    PointerSpeed,
    Wheel,
    ThumbWheel,
    Backlight,
    FnInversion,
    Hosts,
}

const FIELDS: [Feature; 6] = [
    Feature::PointerSpeed,
    Feature::Wheel,
    Feature::ThumbWheel,
    Feature::Backlight,
    Feature::FnInversion,
    Feature::Hosts,
];

pub(crate) fn controls_capability(controls: &[Control], kept: &Effective) -> Capability {
    Capability::Controls {
        controls: controls
            .iter()
            .map(|c| CoreControl {
                id: ControlId(c.cid),
                name: names::control_name(c.cid).map(str::to_owned),
                gestures: c.raw_xy,
                binding: kept
                    .bindings
                    .get(&ControlId(c.cid))
                    .cloned()
                    .unwrap_or(Action::Default),
            })
            .collect(),
    }
}

/// The controls Turmalina can bind: divertable, not virtual.
pub(crate) fn bindable<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Vec<Control> {
    if !table.has(controls::REPROG_CONTROLS_V4) {
        return Vec::new();
    }
    controls::list(link, slot, table)
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.divertable && !c.virtual_)
        .collect()
}

pub(crate) fn read<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    feature: Feature,
    kept: &Effective,
) -> Result<Capability, HidppError> {
    Ok(match feature {
        Feature::PointerSpeed => {
            let range = dpi::range(link, slot, table)?;
            let now = dpi::get(link, slot, table)?;
            Capability::PointerSpeed {
                min: range.min,
                max: range.max,
                step: range.step,
                value: now.current,
            }
        }
        Feature::Wheel => {
            let shift = wheel::get_smartshift(link, slot, table)?;
            let hires = wheel::get_hires(link, slot, table)?;
            Capability::Wheel {
                auto_free_spin: shift.auto_disengage.is_some(),
                threshold: shift.auto_disengage.unwrap_or(shift.default_disengage),
                smooth: hires.high_res,
                natural: hires.invert,
            }
        }
        Feature::ThumbWheel => {
            let state = thumb_wheel::get(link, slot, table)?;
            // Action and speed live in the daemon, not the device.
            let (action, speed) = kept
                .thumb_wheel
                .as_ref()
                .map_or((Action::Default, THUMB_SPEED_DEFAULT), |t| {
                    (t.action.clone(), t.speed)
                });
            Capability::ThumbWheel {
                action,
                speed,
                inverted: state.invert,
            }
        }
        Feature::Backlight => {
            let b = backlight::get(link, slot, table)?;
            Capability::Backlight {
                on: b.on,
                auto: b.auto,
                level: b.level,
                levels: b.levels,
                timeout_s: b.timeout_s,
            }
        }
        Feature::FnInversion => {
            let host = fn_inversion::current_host(link, slot, table)?;
            Capability::FnInversion {
                on: fn_inversion::get(link, slot, table, host)?.on,
            }
        }
        Feature::Hosts => {
            let (slots, current) = hosts::read(link, slot, table)?;
            Capability::Hosts { slots, current }
        }
    })
}

/// The feature a value is written to; `None` for values this driver does not take.
pub(crate) fn feature_of(value: &SetValue) -> Option<Feature> {
    use SetValue as S;
    Some(match value {
        S::PointerSpeed(_) => Feature::PointerSpeed,
        S::FreeSpinAuto(_) | S::FreeSpinThreshold(_) | S::SmoothScroll(_) | S::NaturalScroll(_) => {
            Feature::Wheel
        }
        S::ThumbWheelAction(_) | S::ThumbWheelSpeed(_) | S::ThumbWheelInverted(_) => {
            Feature::ThumbWheel
        }
        S::BacklightOn(_) | S::BacklightAuto(_) | S::BacklightLevel(_) => Feature::Backlight,
        S::FnInversion(_) => Feature::FnInversion,
        S::Host(_) => Feature::Hosts,
        _ => return None,
    })
}

/// Writes one value. The thumb wheel's action and speed are not the
/// device's: `thumb_divert` follows them.
pub(crate) fn write<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    value: &SetValue,
) -> Result<(), HidppError> {
    use SetValue as S;
    match value {
        S::PointerSpeed(v) => dpi::set(link, slot, table, *v),
        S::FreeSpinAuto(on) => {
            let mut s = wheel::get_smartshift(link, slot, table)?;
            s.auto_disengage = on.then_some(s.auto_disengage.unwrap_or(s.default_disengage));
            s.ratchet = true;
            wheel::set_smartshift(link, slot, table, &s)
        }
        S::FreeSpinThreshold(t) => {
            let mut s = wheel::get_smartshift(link, slot, table)?;
            s.auto_disengage = Some(*t);
            wheel::set_smartshift(link, slot, table, &s)
        }
        S::SmoothScroll(on) => {
            let mut m = wheel::get_hires(link, slot, table)?;
            m.high_res = *on;
            wheel::set_hires(link, slot, table, &m)
        }
        S::NaturalScroll(on) => {
            let mut m = wheel::get_hires(link, slot, table)?;
            m.invert = *on;
            wheel::set_hires(link, slot, table, &m)
        }
        S::ThumbWheelInverted(on) => {
            let mut t = thumb_wheel::get(link, slot, table)?;
            t.invert = *on;
            thumb_wheel::set(link, slot, table, &t)
        }
        S::BacklightOn(on) => {
            let mut b = backlight::get(link, slot, table)?;
            b.on = *on;
            backlight::set(link, slot, table, &b)
        }
        S::BacklightAuto(on) => {
            let mut b = backlight::get(link, slot, table)?;
            b.auto = *on;
            backlight::set(link, slot, table, &b)
        }
        S::BacklightLevel(level) => {
            let mut b = backlight::get(link, slot, table)?;
            b.level = *level;
            b.auto = false;
            backlight::set(link, slot, table, &b)
        }
        S::FnInversion(on) => {
            let host = fn_inversion::current_host(link, slot, table)?;
            fn_inversion::set(link, slot, table, host, *on)
        }
        S::Host(host) => hosts::switch(link, slot, table, *host),
        _ => Err(HidppError::Malformed),
    }
}

/// Diverts a control when its binding is not the device's own (raw XY for
/// gestures), and gives it back to the device otherwise.
pub(crate) fn divert_for<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    control: &Control,
    binding: &Action,
) -> Result<(), HidppError> {
    let on = *binding != Action::Default;
    let raw = on && control.raw_xy && matches!(binding, Action::Gestures(_));
    controls::divert(link, slot, table, control, on, raw)
}

/// The thumb wheel is diverted when the daemon turns its rotation into
/// something: an action, or scroll at a speed of its own.
pub(crate) fn thumb_divert<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    action: &Action,
    speed: u8,
) -> Result<(), HidppError> {
    let mut t = thumb_wheel::get(link, slot, table)?;
    let divert = *action != Action::Default || speed != THUMB_SPEED_DEFAULT;
    if t.divert == divert {
        return Ok(());
    }
    t.divert = divert;
    thumb_wheel::set(link, slot, table, &t)
}

/// `WheelModeToggle`: ratchet and free spin swap.
pub(crate) fn toggle_ratchet<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<(), HidppError> {
    let mut s = wheel::get_smartshift(link, slot, table)?;
    s.ratchet = !s.ratchet;
    wheel::set_smartshift(link, slot, table, &s)
}

/// `PointerSpeedCycle`: the next of a few common speeds the device takes,
/// back to the first after the last.
pub(crate) fn next_speed(min: u16, max: u16, now: u16) -> u16 {
    const STEPS: [u16; 4] = [400, 800, 1600, 3200];
    let usable: Vec<u16> = STEPS
        .into_iter()
        .filter(|s| (min..=max).contains(s))
        .collect();
    usable
        .iter()
        .copied()
        .find(|s| *s > now)
        .or_else(|| usable.first().copied())
        .unwrap_or(now)
}
