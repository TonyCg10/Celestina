//! Permisos: the «Ventanas» row of an isolation profile — restricted Wayland or an X11 server of its
//! own (`xwayland-satellite`, `profile_set x11`) — and, before Calisto 0.12, the two fixed rows.

use calisto_client::{Action, ProfileItem, ProfileKey, X11Support};
use celestina_app::{
    controls::{check_capsule, segment_key, segmented},
    ViewCx,
};
use celestina_paint::Role;
use celestina_tokens::generated::opacity;
use celestina_ui::{Key, View};

use super::{
    profile::{row, Spec},
    Change, Kind,
};
use crate::{copy_profiles as words, widgets::tag};

pub fn windows_key() -> Key {
    Key::named("barita-iso-windows")
}

/// The rows that head the sockets card.
pub(super) fn rows(
    item: &ProfileItem,
    x11: X11Support,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> Vec<View> {
    let on = item.values.x11;
    // A profile with its own X server proves a Calisto that has them, whatever the overview says.
    if !on && matches!(x11, X11Support::Older | X11Support::Unknown) {
        return fixed(width, cx);
    }
    let choice = segmented(
        windows_key(),
        &[words::WINDOWS_WAYLAND, words::WINDOWS_OWN_X11],
        usize::from(on),
        cx,
    );
    let choice = if enabled {
        choice
    } else {
        inert(choice).opacity(opacity::DISABLED_CONTENT)
    };
    vec![row(
        Spec {
            id: 2,
            title: words::WINDOWS,
            mono: Some(if on { "sockets=x11" } else { "sockets=wayland" }),
            text: Some(if on {
                words::OWN_X11_TEXT
            } else {
                words::WINDOWS_WAYLAND_TEXT
            }),
            warn: (on && x11 == X11Support::BridgeMissing).then_some(words::BRIDGE_GONE),
            trailing: vec![choice],
            ..Spec::default()
        },
        width,
        cx,
    )]
}

/// A control that takes no change takes neither focus nor the pointer.
fn inert(mut view: View) -> View {
    view.interactive = false;
    view.focusable = false;
    view.children = view.children.into_iter().map(inert).collect();
    view
}

/// Before 0.12: Wayland is fixed and X11 is not offered.
fn fixed(width: f32, cx: &ViewCx<'_>) -> Vec<View> {
    let wayland = row(
        Spec {
            id: 2,
            title: words::WAYLAND,
            mono: Some("sockets=wayland"),
            text: Some(words::WAYLAND_TEXT),
            trailing: vec![tag(
                Key::named("barita-iso-restricted"),
                words::RESTRICTED,
                Role::ControlFill,
                cx,
            )],
            ..Spec::default()
        },
        width,
        cx,
    );
    let off = check_capsule(Key::named("barita-iso-x11"), false, false, cx).label(words::X11);
    let x11 = row(
        Spec {
            id: 3,
            title: words::X11,
            mono: Some("sockets=x11"),
            text: Some(words::X11_TEXT),
            muted: true,
            trailing: vec![off],
            ..Spec::default()
        },
        width,
        cx,
    );
    vec![wayland, x11]
}

/// The call a choice makes, or `None`: another control, the side already chosen, or a Calisto that
/// has no such choice.
pub(super) fn change(key: Key, item: &ProfileItem, x11: X11Support) -> Option<Change> {
    if !item.values.x11 && matches!(x11, X11Support::Older | X11Support::Unknown) {
        return None;
    }
    // The segments are in the order of the value: Wayland, then the own X11.
    let value = [false, true]
        .into_iter()
        .find(|value| key == segment_key(&windows_key(), usize::from(*value)))?;
    (value != item.values.x11).then(|| Change {
        actions: vec![Action::ProfileSet {
            name: item.key.clone(),
            key: ProfileKey::X11,
            value,
        }],
        done: words::windows_changed(&item.name, value, item.running > 0),
        name: item.name.clone(),
        what: words::WINDOWS.to_owned(),
        kind: Kind::Other,
    })
}
