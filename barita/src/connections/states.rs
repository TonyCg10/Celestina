//! Conexiones: what stands in for the page when calistod is not there or the area cannot be read
//! (the preview's sheet 7), told apart by the reason the area carries.

use calisto_client::{Area, AreaState, AreaView, Link, NEEDS_NEWER};
use celestina_app::{
    controls::{button_with_icon, ButtonKind},
    View, ViewCx,
};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key};

use crate::{
    app::Section,
    copy,
    source::{self, Env},
    states,
    widgets::{blank, column_width, hint, line, page_area, plate, Line, Tone},
};

const NOT_RUNNING: &str = "calistod is not running";
const SWITCHED_OFF: &str = "is disabled";
const REFUSED: &str = "calistod refused this session";
const CONNECTING: &str = "connecting to calistod";

/// The key of «Copiar orden» on the board that tells how to start calistod.
pub fn copy_key() -> Key {
    Key::named("barita-conn-state-copy")
}

/// Which board an area stands behind, from its state and reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    /// Nothing: the page shows.
    Page,
    NoService,
    SwitchedOff,
    Refused,
    Loading,
    Newer,
    Empty,
    /// Any other reason: an error card that quotes it.
    Error,
}

/// What `view` (the area of the connections) calls for.
pub fn stand(view: &AreaView) -> Stand {
    let reason = view.reason.as_deref();
    match (reason, &view.state) {
        (Some(NEEDS_NEWER), _) => Stand::Newer,
        (Some(NOT_RUNNING), _) => Stand::NoService,
        (Some(reason), _) if reason.ends_with(SWITCHED_OFF) => Stand::SwitchedOff,
        (_, AreaState::Disabled) => Stand::SwitchedOff,
        (Some(REFUSED), _) => Stand::Refused,
        (Some(CONNECTING), _) | (_, AreaState::Starting) => Stand::Loading,
        (_, AreaState::Ready) => {
            if source::connections(view).is_empty() {
                Stand::Empty
            } else {
                Stand::Page
            }
        }
        _ => Stand::Error,
    }
}

/// What stands where the page would: `None` when the connections are there to be read.
pub fn board(env: &Env, cx: &ViewCx<'_>) -> Option<View> {
    if !matches!(env.source.link(), Link::ReadOnly | Link::Ready) {
        return states::board(env, Section::Connections, cx);
    }
    let area = env.source.area(Area::Connections);
    let size = page_area(cx.size);
    let theme = cx.theme;
    let text = copy::connections::calisto_says;
    Some(match stand(&area) {
        Stand::Page => return None,
        Stand::NoService => blank(
            "barita-conn-state-absent",
            "unplug",
            copy::connections::ABSENT_TITLE,
            copy::connections::ABSENT_TEXT,
            vec![
                states::code_line(
                    "barita-conn-state-command",
                    copy::connections::SERVICE_COMMAND,
                    cx,
                ),
                button_with_icon(
                    copy_key(),
                    "copy",
                    copy::states::COPY_COMMAND,
                    ButtonKind::Normal,
                    true,
                    cx,
                ),
            ],
            size,
            theme,
        ),
        Stand::SwitchedOff => blank(
            "barita-conn-state-off",
            "power",
            copy::connections::OFF_TITLE,
            copy::connections::OFF_TEXT,
            vec![states::code_line(
                "barita-conn-state-off-command",
                copy::connections::OFF_COMMAND,
                cx,
            )],
            size,
            theme,
        ),
        Stand::Refused => blank(
            "barita-conn-state-denied",
            "lock",
            copy::connections::DENIED_TITLE,
            copy::connections::DENIED_TEXT,
            Vec::new(),
            size,
            theme,
        ),
        Stand::Loading => states::loading(size, cx),
        Stand::Newer => blank(
            "barita-conn-state-newer",
            "circle-alert",
            copy::connections::OLD_TITLE,
            copy::connections::OLD_TEXT,
            Vec::new(),
            size,
            theme,
        ),
        Stand::Empty => blank(
            "barita-conn-state-empty",
            "wifi",
            copy::connections::EMPTY_TITLE,
            copy::connections::EMPTY_TEXT,
            Vec::new(),
            size,
            theme,
        ),
        Stand::Error => {
            let reason = area.reason.as_deref().unwrap_or(copy::states::NO_REASON);
            let width = column_width(size.0);
            let row = line(
                "barita-conn-state-error",
                Line {
                    id: 0,
                    icon: "circle-alert",
                    badge: None,
                    tone: Tone::Warn,
                    title: copy::connections::UNREADABLE.to_owned(),
                    sub: Some(text(reason)),
                    trailing: Vec::new(),
                    trail: 0.0,
                    interactive: false,
                    selected: false,
                },
                width - 2.0 * spacing::CARD_INSET,
                theme,
            );
            view::col(Key::named("barita-conn-state-error-page"))
                .size(size.0, size.1)
                .gap(spacing::SM)
                .child(plate(
                    Key::named("barita-conn-state-error-card"),
                    vec![row],
                    width,
                    cx,
                ))
                .child(hint(
                    Key::named("barita-conn-state-error-hint"),
                    "info",
                    copy::connections::STILL_WORKS,
                    width,
                    theme,
                ))
        }
    })
}
