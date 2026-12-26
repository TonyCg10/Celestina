//! The panic strip every page shows while Calisto's panic flag keeps isolated applications from
//! starting in their profiles, and the call that lifts it.

use std::sync::Arc;

use calisto_client::{Action, ActionKind, ActionResult, CallError, Link, ResultStatus, Source};
use celestina_app::{
    controls::{button, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, size, spacing};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, LengthPercentage};

use crate::{
    copy_profiles as words,
    source::Env,
    widgets::{style, GLYPH_SHARE},
};

pub fn lift_key() -> Key {
    Key::named("barita-panic-lift")
}

/// Whether Calisto says the panic flag is set.
pub fn on(env: &Env) -> bool {
    matches!(env.source.link(), Link::ReadOnly | Link::Ready) && env.source.panic_on() == Some(true)
}

/// The strip `width` wide and its height; `busy` while the lift waits for its answer.
pub fn strip(env: &Env, busy: bool, width: f32, cx: &ViewCx<'_>) -> (View, f32) {
    let theme = cx.theme;
    let enabled = !busy
        && env.source.link() == Link::Ready
        && env.source.actions().contains(&ActionKind::Panic);
    let label = theme.type_scale.body;
    let button_width =
        words::PANIC_LIFT.chars().count() as f32 * label * GLYPH_SHARE + 2.0 * spacing::LG;
    let room = (width - 2.0 * spacing::MD - icon::SM - button_width - 2.0 * spacing::SM).max(1.0);
    let lines = (words::PANIC_STRIP.chars().count() as f32 * label * GLYPH_SHARE / room)
        .ceil()
        .max(1.0);
    let height = (lines * label * 1.45).max(size::CONTROL_HEIGHT) + 2.0 * spacing::XS;
    let text = view::col(Key::named("barita-panic-text"))
        .width(room)
        .child(
            view::text(
                Key::named("barita-panic-words"),
                words::PANIC_STRIP,
                style(label, Weight::Semibold, false, Role::TextHi),
            )
            .max_width(room),
        );
    let mut row = view::row(Key::named("barita-panic"))
        .width(width)
        .height(height)
        .radius(theme.radius_md)
        .fill(Role::ControlFill)
        .gap(spacing::SM)
        .child(
            view::icon(Key::named("barita-panic-icon"), "circle-alert", icon::SM)
                .tint(Role::Warning),
        )
        .child(text)
        .child(button(
            lift_key(),
            words::PANIC_LIFT,
            ButtonKind::Normal,
            enabled,
            cx,
        ));
    row.style.align_items = AlignItems::CENTER;
    row.style.padding.left = LengthPercentage::length(spacing::MD);
    (row, height)
}

/// The call that lifts the panic flag, on its way to a worker.
pub struct Lift {
    source: Arc<dyn Source>,
}

impl Lift {
    pub fn new(env: &Env) -> Lift {
        Lift {
            source: Arc::clone(&env.source),
        }
    }

    /// Asks Calisto. Blocks until it answers: a worker's.
    pub fn run(self) -> Result<ActionResult, CallError> {
        self.source.act(&[Action::Panic { on: false }], false)
    }
}

/// What the answer means: the words to say, as a success or as a failure.
pub fn said(result: &Result<ActionResult, CallError>) -> Result<String, String> {
    match result {
        Ok(result) => match result.status {
            ResultStatus::Applied | ResultStatus::Already => Ok(words::PANIC_LIFTED.to_owned()),
            ref status => {
                Err(calisto_client::copy::reason(status, result.reason.as_ref()).to_owned())
            }
        },
        Err(error) => Err(calisto_client::copy::call_error(error)),
    }
}

#[cfg(test)]
mod tests {
    use calisto_client::FakeSource;

    use super::*;
    use crate::{clock::Zone, source::Workers};

    fn env() -> Env {
        let source = FakeSource::preview();
        assert!(source.act(&[Action::Panic { on: true }], false).is_ok());
        Env {
            source: Arc::new(source),
            workers: Workers::new(),
            zone: Zone::utc(),
        }
    }

    #[test]
    fn lifting_it_takes_the_flag_away_and_says_what_stays_blocked() {
        let env = env();
        assert!(on(&env));
        let result = Lift::new(&env).run();
        assert_eq!(said(&result), Ok(words::PANIC_LIFTED.to_owned()));
        assert!(!on(&env));
    }

    #[test]
    fn a_call_that_got_no_answer_is_a_failure() {
        assert!(said(&Err(CallError::Dropped)).is_err());
    }
}
