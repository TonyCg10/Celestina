//! The suite's dialog body: title, content and actions, for `App::modal`
//! (whose card gives the 360 px width and the large padding), with the
//! confirmation and unsaved-changes dialogs built on it.

use celestina_app::controls::{button, ButtonKind};
use celestina_app::ViewCx;
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Justify, Key, View};

use crate::{copy, part, style};

/// The buttons of a [`dialog`]: `apart` alone on the left, `end` together on
/// the right. Too wide for one line, `end` goes below, still on the right.
pub struct Actions {
    pub apart: Option<View>,
    pub end: Vec<View>,
}

/// A question before something that cannot be taken back.
pub struct Confirm<'a> {
    pub title: &'a str,
    pub body: Option<&'a str>,
    /// What the dangerous button says.
    pub verb: &'a str,
    /// The action is running: its button takes no input.
    pub busy: bool,
}

/// The key of the dangerous button of [`confirm`] under `prefix`.
pub fn confirm_key(prefix: &'static str) -> Key {
    Key::named(&format!("{prefix}/confirm"))
}

/// The key of `Cancel` in [`confirm`] and [`unsaved`].
pub fn cancel_key(prefix: &'static str) -> Key {
    Key::named(&format!("{prefix}/cancel"))
}

/// The key of `Discard` in [`unsaved`].
pub fn discard_key(prefix: &'static str) -> Key {
    Key::named(&format!("{prefix}/discard"))
}

/// The key of `Save` in [`unsaved`]; the app returns it from
/// `App::modal_focus`.
pub fn save_key(prefix: &'static str) -> Key {
    Key::named(&format!("{prefix}/save"))
}

/// `title` over `body` over `actions`; an empty `title` shows no line.
pub fn dialog(
    prefix: &'static str,
    title: &str,
    body: View,
    actions: Actions,
    cx: &ViewCx<'_>,
) -> View {
    content(prefix, title, Some(body), actions, cx)
}

/// `Cancel`, then the verb in danger. `Cancel` comes first, so the dialog
/// opens on it; Escape reaches the app as `App::modal_dismissed`, which
/// cancels too.
pub fn confirm(prefix: &'static str, spec: Confirm<'_>, cx: &ViewCx<'_>) -> View {
    let cancel = button(
        cancel_key(prefix),
        copy::CANCEL,
        ButtonKind::Cancel,
        true,
        cx,
    );
    let verb = button(
        confirm_key(prefix),
        spec.verb,
        ButtonKind::Destructive,
        !spec.busy,
        cx,
    );
    let body = spec.body.map(|text| prose(prefix, text, cx));
    let actions = Actions {
        apart: None,
        end: vec![cancel, verb],
    };
    content(prefix, spec.title, body, actions, cx)
}

/// The unsaved changes of `name`: `Discard` apart on the left, `Cancel` and
/// `Save` on the right. Escape cancels; for the dialog to open on `Save` the
/// app returns [`save_key`] from `App::modal_focus`.
pub fn unsaved(prefix: &'static str, name: &str, busy: bool, cx: &ViewCx<'_>) -> View {
    let discard = button(
        discard_key(prefix),
        copy::DISCARD,
        ButtonKind::Destructive,
        !busy,
        cx,
    );
    let cancel = button(
        cancel_key(prefix),
        copy::CANCEL,
        ButtonKind::Cancel,
        true,
        cx,
    );
    let save = button(save_key(prefix), copy::SAVE, ButtonKind::Main, !busy, cx);
    let body = prose(prefix, &copy::unsaved_body(name), cx);
    let actions = Actions {
        apart: Some(discard),
        end: vec![cancel, save],
    };
    content(prefix, copy::UNSAVED_TITLE, Some(body), actions, cx)
}

fn prose(prefix: &'static str, text: &str, cx: &ViewCx<'_>) -> View {
    let body = style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi);
    view::text(Key::named(&format!("{prefix}/body")), text, body)
        .wrap()
        // A name longer than the card does not widen it.
        .min_width(0.0)
}

fn content(
    prefix: &'static str,
    title: &str,
    body: Option<View>,
    actions: Actions,
    cx: &ViewCx<'_>,
) -> View {
    let key = Key::named(&format!("{prefix}/dialog"));
    let heading = style(cx.theme.type_scale.title, Weight::Semibold, Role::TextHi);
    let gap = cx.theme.spacing.sm;
    // `end` grows over the rest of its line: at its own summed width, a
    // rounding hair under its buttons would wrap them.
    let end = view::row(part(key, "end"))
        .gap(gap)
        .grow()
        .justify(Justify::End)
        .wrap_items()
        .min_width(0.0)
        .children(actions.end);
    let buttons = view::row(part(key, "actions"))
        .gap(gap)
        .wrap_items()
        .children(actions.apart)
        .child(end);
    let title = (!title.is_empty()).then(|| view::text(part(key, "title"), title, heading).wrap());
    view::col(key)
        .gap(cx.theme.spacing.md)
        .children(title)
        .children(body)
        .child(buttons)
}
