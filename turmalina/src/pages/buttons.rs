//! Boards 1A and 1C: a row per control with its drop-down, and the five
//! nested rows of the gesture control.

use celestina_app::{controls::section_label, ViewCx};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View};
use turmalina_core::{
    action::{Gestures, PlainAction},
    Action, Capability, Control, ControlId, Device,
};

use super::{
    parts::{Gesture, Part, Slot},
    rows::{self, Row},
};
use crate::{
    action_menu, copy,
    page::Shown,
    profiles::{binding_own, Scope},
};

/// The controls `device` declares, in its order.
pub fn controls(device: &Device) -> &[Control] {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::Controls { controls } => Some(controls.as_slice()),
            _ => None,
        })
        .unwrap_or_default()
}

/// What a control does as the scope being edited sees it: the overlay's own
/// binding, else the device's.
pub fn binding(device: &Device, shown: &Shown, control: ControlId) -> Action {
    shown
        .overlay()
        .and_then(|profile| profile.bindings.get(&control))
        .cloned()
        .or_else(|| {
            controls(device)
                .iter()
                .find(|candidate| candidate.id == control)
                .map(|candidate| candidate.binding.clone())
        })
        .unwrap_or(Action::Default)
}

/// The device's own binding of a control: what a profile inherits.
pub fn base_binding(device: &Device, control: ControlId) -> Action {
    controls(device)
        .iter()
        .find(|candidate| candidate.id == control)
        .map_or(Action::Default, |candidate| candidate.binding.clone())
}

fn gestures_of(action: &Action) -> Gestures {
    match action {
        Action::Gestures(gestures) => gestures.clone(),
        _ => Gestures::default(),
    }
}

/// One gesture's action.
pub fn gesture(gestures: &Gestures, which: Gesture) -> PlainAction {
    match which {
        Gesture::Press => gestures.press.clone(),
        Gesture::Up => gestures.up.clone(),
        Gesture::Down => gestures.down.clone(),
        Gesture::Left => gestures.left.clone(),
        Gesture::Right => gestures.right.clone(),
    }
}

/// `gestures` with `which` set to `action`.
pub fn with_gesture(mut gestures: Gestures, which: Gesture, action: PlainAction) -> Gestures {
    match which {
        Gesture::Press => gestures.press = action,
        Gesture::Up => gestures.up = action,
        Gesture::Down => gestures.down = action,
        Gesture::Left => gestures.left = action,
        Gesture::Right => gestures.right = action,
    }
    gestures
}

/// The name of a gesture's row.
pub const fn gesture_title(which: Gesture) -> &'static str {
    match which {
        Gesture::Press => copy::GESTURE_PRESS,
        Gesture::Up => copy::GESTURE_UP,
        Gesture::Down => copy::GESTURE_DOWN,
        Gesture::Left => copy::GESTURE_LEFT,
        Gesture::Right => copy::GESTURE_RIGHT,
    }
}

const fn gesture_icon(which: Gesture) -> &'static str {
    match which {
        Gesture::Press => "circle",
        Gesture::Up => "go-up",
        Gesture::Down => "arrow-down",
        Gesture::Left => "go-previous",
        Gesture::Right => "go-next",
    }
}

/// Whether a gesture row carries "Propio": the overlay holds its own
/// gestures and this one differs from the device's.
pub fn gesture_own(device: &Device, shown: &Shown, control: ControlId, which: Gesture) -> bool {
    let Some(Action::Gestures(own)) = shown
        .overlay()
        .and_then(|profile| profile.bindings.get(&control))
    else {
        return false;
    };
    let base = gestures_of(&base_binding(device, control));
    gesture(own, which) != gesture(&base, which)
}

/// What a row's detail says: the base's wording in "Todas las aplicaciones",
/// "Como en todas" in a profile that does not change the row.
fn detail<'a>(scope: &Scope, own: bool, plain: &'a str) -> &'a str {
    match scope {
        Scope::App(_) if !own => copy::AS_IN_ALL,
        _ => plain,
    }
}

/// The control's row title.
pub fn title<'a>(device: &'a Device, control: &'a Control) -> &'a str {
    copy::control_name(control.id.0)
        .or(control.name.as_deref())
        .unwrap_or(device.name.as_str())
}

/// The buttons plate (boards 1A, 1C and 3).
pub fn plate(device: &Device, shown: &Shown, key: Key, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let mut children = vec![section_label(
        Key::named("turmalina-label-buttons"),
        copy::GROUP_BUTTONS,
        cx,
    )];
    for control in controls(device) {
        let action = binding(device, shown, control.id);
        let own = binding_own(shown.overlay(), control.id);
        let hint = control.gestures;
        let row = Row {
            part: Part::Binding(control.id, Slot::Whole),
            icon: None,
            title: title(device, control),
            detail: if hint && !matches!(shown.scope, Scope::App(_)) {
                copy::GESTURE_HINT
            } else if hint {
                detail(&shown.scope, own, copy::GESTURE_HINT)
            } else {
                detail(&shown.scope, own, "")
            },
            own,
            inset: None,
            title_size: scale.row_title,
        };
        children.push(rows::dropdown(
            &row,
            &action_menu::name(&action, copy::natural_action(control.id.0)),
            cx,
        ));
        if action.with_double(PlainAction::Nothing).is_some() {
            let current = action
                .double()
                .cloned()
                .map_or(Action::Nothing, Action::from);
            let base = base_binding(device, control.id);
            let row = Row {
                part: Part::Binding(control.id, Slot::Double),
                icon: None,
                title: copy::DOUBLE_PRESS,
                detail: "",
                own: own && action.double() != base.double(),
                inset: Some(crate::look::NESTED_INSET),
                title_size: scale.body,
            };
            children.push(rows::dropdown(
                &row,
                &action_menu::name(&current, copy::natural_action(control.id.0)),
                cx,
            ));
        }
        if let Action::Gestures(gestures) = &action {
            for which in Gesture::ALL {
                let own = gesture_own(device, shown, control.id, which);
                let current = Action::from(gesture(gestures, which));
                let row = Row {
                    part: Part::Binding(control.id, Slot::Gesture(which)),
                    icon: Some(gesture_icon(which)),
                    title: gesture_title(which),
                    detail: "",
                    own,
                    inset: Some(crate::look::NESTED_INSET),
                    title_size: scale.body,
                };
                children.push(rows::dropdown(
                    &row,
                    &action_menu::name(&current, copy::natural_action(control.id.0)),
                    cx,
                ));
            }
        }
    }
    celestina_app::controls::card(
        key,
        vec![view::col(Key::named("turmalina-buttons-rows"))
            .gap(spacing::XS)
            .children(children)],
        cx,
    )
}
