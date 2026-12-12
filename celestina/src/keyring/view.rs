//! The keyring prompt's card (CEL-I-047): polkit's card's look, metrics and
//! material over a dimmed output, as a pure function of what the card may
//! show.
//!
//! What the card says comes from exactly two places: the daemon's own words
//! (title, message, description, button labels and, on a confirmation, its
//! warning; all sanitised by the prompter) and the shell's labels in
//! `copy.rs`. A password field shows no glyph of the password: one dot per
//! character up to [`celestina_ui::MAX_SECRET_DOTS`], as polkit's does.

use celestina_app::{controls::secret_text_field_of_enabled, ViewCx};
use celestina_paint::{Role, Theme, Weight};
use celestina_shell::keyring::prompter::{PromptKind, PromptText};
use celestina_ui::{view, Key, SecretFieldState, View};
use taffy::{AlignItems, JustifyContent};

use crate::copy;
use crate::island::view::{button_filled, centred, text_style};
use crate::polkit::view::{CARD_W, GLYPH_SIZE, LOCK_GLYPH};

/// The size of the tick inside a ticked checkbox, logical px.
const CHECK_SIZE: f32 = 14.0;

/// Which part of the card the keyboard acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The password field.
    Field1,
    /// The second field of a new password.
    Field2,
    /// The checkbox.
    Choice,
    /// The continue control.
    Continue,
    /// The cancel control.
    Cancel,
}

/// Where the prompt stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The card takes the answer.
    Asking,
    /// The answer is with the daemon.
    Checking,
}

/// Everything the card shows, borrowed from the state.
#[derive(Clone, Copy, Debug)]
pub struct CardModel<'a> {
    /// What the daemon asks for.
    pub kind: PromptKind,
    /// The daemon's words, sanitised.
    pub text: &'a PromptText,
    /// Whether anything is typed in the password field.
    pub field1: SecretFieldState,
    /// Whether anything is typed in the second field of a new password.
    pub field2: SecretFieldState,
    /// The two fields hold the same password.
    pub same: bool,
    /// The checkbox is ticked.
    pub chosen: bool,
    /// Where the keyboard acts.
    pub focus: Focus,
    /// Where the prompt stands.
    pub phase: Phase,
}

impl CardModel<'_> {
    /// Whether the prompt asks for a password.
    #[must_use]
    pub fn is_password(&self) -> bool {
        self.kind == PromptKind::Password
    }

    /// Whether the prompt asks for a new password, typed twice.
    #[must_use]
    pub fn is_new(&self) -> bool {
        self.is_password() && self.text.password_new
    }

    /// Whether the continue control acts: a new password needs both fields
    /// equal (both empty included), another password needs something typed,
    /// and a confirmation is always ready, all while asking.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.phase == Phase::Asking
            && match self.kind {
                PromptKind::Confirm => true,
                PromptKind::Password if self.text.password_new => self.same,
                PromptKind::Password => self.field1 != SecretFieldState::Empty,
            }
    }

    /// The parts of the card in Tab order; absent parts are left out.
    #[must_use]
    pub fn parts(&self) -> Vec<Focus> {
        let mut parts = Vec::with_capacity(5);
        if self.is_password() {
            parts.push(Focus::Field1);
        }
        if self.is_new() {
            parts.push(Focus::Field2);
        }
        if self.text.choice_offered {
            parts.push(Focus::Choice);
        }
        parts.extend([Focus::Continue, Focus::Cancel]);
        parts
    }

    /// The part after (or before, `backwards`) the focused one, wrapping.
    #[must_use]
    pub fn cycle(&self, backwards: bool) -> Focus {
        let parts = self.parts();
        let count = parts.len();
        let at = parts.iter().position(|&p| p == self.focus).unwrap_or(0);
        let next = if backwards {
            (at + count - 1) % count
        } else {
            (at + 1) % count
        };
        parts.get(next).copied().unwrap_or(Focus::Continue)
    }

    /// The title: the daemon's, or the shell's for a password prompt that
    /// sent none; a confirmation without one has none.
    #[must_use]
    pub fn title(&self) -> &str {
        if !self.text.title.is_empty() {
            return &self.text.title;
        }
        match self.kind {
            PromptKind::Password if self.text.password_new => copy::KEYRING_TITLE_NEW,
            PromptKind::Password => copy::KEYRING_TITLE_UNLOCK,
            PromptKind::Confirm => "",
        }
    }

    /// The continue control's label: the daemon's, or the shell's by kind.
    #[must_use]
    pub fn continue_label(&self) -> &str {
        if !self.text.continue_label.is_empty() {
            return &self.text.continue_label;
        }
        match self.kind {
            PromptKind::Password if self.text.password_new => copy::KEYRING_CREATE,
            PromptKind::Password => copy::KEYRING_UNLOCK,
            PromptKind::Confirm => copy::KEYRING_CONTINUE,
        }
    }

    /// The cancel control's label: the daemon's, or the shell's.
    #[must_use]
    pub fn cancel_label(&self) -> &str {
        if self.text.cancel_label.is_empty() {
            copy::KEYRING_CANCEL
        } else {
            &self.text.cancel_label
        }
    }

    /// The line under the fields and its role, the first that holds: the two
    /// new passwords differ, both are empty, the daemon warned about a
    /// password (a wrong one: the shell's phrase), the daemon warned about a
    /// confirmation (its own words).
    #[must_use]
    pub fn line(&self) -> Option<(&str, Role)> {
        let field1_empty = self.field1 == SecretFieldState::Empty;
        let field2_empty = self.field2 == SecretFieldState::Empty;
        if self.is_new() && !field2_empty && !self.same {
            return Some((copy::KEYRING_MISMATCH, Role::Danger));
        }
        if self.is_new() && field1_empty && field2_empty {
            return Some((copy::KEYRING_UNENCRYPTED, Role::Warning));
        }
        if self.text.warning.is_empty() {
            return None;
        }
        match self.kind {
            PromptKind::Password => Some((copy::KEYRING_WRONG, Role::Danger)),
            PromptKind::Confirm => Some((&self.text.warning, Role::Danger)),
        }
    }
}

/// The surface: the root of the view, filled with the scrim.
#[must_use]
pub fn surface_key() -> Key {
    Key::named("keyring-surface")
}

/// The card.
#[must_use]
pub fn card_key() -> Key {
    Key::named("keyring-card")
}

/// The password field.
#[must_use]
pub fn field1_key() -> Key {
    Key::named("keyring-field-1")
}

/// The second field of a new password.
#[must_use]
pub fn field2_key() -> Key {
    Key::named("keyring-field-2")
}

/// The checkbox's box, which carries the focus ring.
#[must_use]
pub fn choice_key() -> Key {
    Key::named("keyring-choice")
}

/// The checkbox's row, box and label: a click on it toggles the box.
#[must_use]
pub fn choice_row_key() -> Key {
    Key::named("keyring-choice-row")
}

/// The continue control.
#[must_use]
pub fn continue_key() -> Key {
    Key::named("keyring-continue")
}

/// The cancel control.
#[must_use]
pub fn cancel_key() -> Key {
    Key::named("keyring-cancel")
}

/// The node that carries `focus`.
#[must_use]
pub fn focus_key(focus: Focus) -> Key {
    match focus {
        Focus::Field1 => field1_key(),
        Focus::Field2 => field2_key(),
        Focus::Choice => choice_key(),
        Focus::Continue => continue_key(),
        Focus::Cancel => cancel_key(),
    }
}

/// The checkbox's accessible state.
#[must_use]
pub fn choice_accessible(chosen: bool) -> &'static str {
    if chosen {
        copy::KEYRING_CHOICE_ON
    } else {
        copy::KEYRING_CHOICE_OFF
    }
}

/// A surface that only dims: the other outputs, which take no keyboard.
#[must_use]
pub fn dim(size: (f32, f32)) -> View {
    let mut root = view::col(surface_key())
        .size(size.0, size.1)
        .fill(Role::Scrim);
    root.style.align_items = AlignItems::CENTER;
    root.style.justify_content = JustifyContent::CENTER;
    root
}

/// The card's surface: the dim with the card centred on it, its fields
/// built with `cx`.
#[must_use]
pub fn card_surface_in(
    theme: &Theme,
    size: (f32, f32),
    model: &CardModel<'_>,
    cx: &ViewCx<'_>,
) -> View {
    dim(size).child(card(theme, model, cx))
}

/// [`card_surface_in`] with its fields at rest, for the tests of views that
/// match the card's look.
#[cfg(test)]
#[must_use]
pub fn card_surface(theme: &Theme, size: (f32, f32), model: &CardModel<'_>) -> View {
    let look = celestina_app::SurfaceLook {
        theme,
        size,
        text_scale: crate::island::text_scale_of(theme),
        reduced_motion: true,
    };
    let tree = celestina_ui::Tree::new(true, theme);
    celestina_app::ControlSurface::new().build(&look, &tree, std::time::Instant::now(), |cx| {
        card_surface_in(theme, size, model, cx)
    })
}

fn wrapped(theme: &Theme, key: &'static str, text: &str, size: f32, role: Role) -> View {
    view::text(
        Key::named(key),
        text,
        text_style(size, Weight::Regular, false, role),
    )
    .max_width(CARD_W - 2.0 * theme.spacing.lg)
}

/// A password field: the suite's password box keyed `key`, its dots and
/// never a glyph of the password, with `error` under it. It takes the
/// pointer and shows its focus line only while the card asks.
fn field(
    model: &CardModel<'_>,
    key: Key,
    state: SecretFieldState,
    error: Option<&str>,
    cx: &ViewCx<'_>,
) -> View {
    let enabled = model.phase == Phase::Asking;
    secret_text_field_of_enabled(key, state, "", error, enabled, cx)
}

/// Whether the field `focus` names shows an error under it.
#[must_use]
pub fn field_has_error(model: &CardModel<'_>, focus: Focus) -> bool {
    let lines = Lines::of(model);
    match focus {
        Focus::Field1 => lines.field1.is_some(),
        Focus::Field2 => lines.field2.is_some(),
        _ => false,
    }
}

/// Where the line under the fields shows: a wrong password is the first
/// field's error, two new passwords that differ the second's, and any other
/// line (a warning, a confirmation's words) stands alone under the fields.
struct Lines<'a> {
    field1: Option<&'a str>,
    field2: Option<&'a str>,
    loose: Option<(&'a str, Role)>,
}

impl<'a> Lines<'a> {
    fn of(model: &'a CardModel<'a>) -> Lines<'a> {
        let none = Lines {
            field1: None,
            field2: None,
            loose: None,
        };
        match model.line() {
            Some((line, _)) if model.is_new() && line == copy::KEYRING_MISMATCH => Lines {
                field2: Some(line),
                ..none
            },
            Some((line, _)) if model.is_password() && line == copy::KEYRING_WRONG => Lines {
                field1: Some(line),
                ..none
            },
            loose => Lines { loose, ..none },
        }
    }
}

fn choice(theme: &Theme, chosen: bool) -> View {
    let side = theme.checkbox_indicator_size;
    let mut tick = centred(view::row(choice_key()))
        .size(side, side)
        .radius(theme.radius_xs);
    tick.style.justify_content = JustifyContent::CENTER;
    let tick = if chosen {
        tick.fill(Role::Accent).child(
            view::icon(Key::named("keyring-check"), "check", CHECK_SIZE).tint(Role::AccentInk),
        )
    } else {
        tick.fill(Role::ControlFill).stroke(Role::ControlHover)
    };
    centred(view::row(choice_row_key()))
        .gap(theme.spacing.sm)
        .interactive()
        .child(tick)
        .child(view::text(
            Key::named("keyring-choice-label"),
            copy::KEYRING_CHOICE,
            text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi),
        ))
}

/// The card for `model` in `theme`, its fields built with `cx`.
#[must_use]
pub fn card(theme: &Theme, model: &CardModel<'_>, cx: &ViewCx<'_>) -> View {
    let lines = Lines::of(model);
    let spacing = theme.spacing;
    let mut column = view::col(card_key())
        .haze(theme.radius_lg)
        .width(CARD_W)
        .padding(spacing.lg)
        .gap(spacing.md);
    column.style.align_items = AlignItems::STRETCH;
    let mut header = centred(view::col(Key::named("keyring-header")))
        .gap(spacing.sm)
        .child(view::icon(Key::named("keyring-glyph"), LOCK_GLYPH, GLYPH_SIZE).tint(Role::Accent));
    let title = model.title();
    if !title.is_empty() {
        header = header.child(view::text(
            Key::named("keyring-title"),
            title,
            text_style(
                theme.type_scale.title,
                Weight::Semibold,
                false,
                Role::TextHi,
            ),
        ));
    }
    column = column.child(header);
    if !model.text.message.is_empty() {
        column = column.child(wrapped(
            theme,
            "keyring-message",
            &model.text.message,
            theme.type_scale.body,
            Role::TextHi,
        ));
    }
    if !model.text.description.is_empty() {
        column = column.child(wrapped(
            theme,
            "keyring-description",
            &model.text.description,
            theme.type_scale.row_secondary,
            Role::TextLo,
        ));
    }
    if model.is_password() {
        let label = match model.phase {
            Phase::Asking => copy::KEYRING_PASSWORD_LABEL,
            Phase::Checking => copy::KEYRING_CHECKING,
        };
        column = column
            .child(wrapped(
                theme,
                "keyring-label-1",
                label,
                theme.type_scale.body,
                Role::TextLo,
            ))
            .child(field(model, field1_key(), model.field1, lines.field1, cx));
    }
    if model.is_new() {
        column = column
            .child(wrapped(
                theme,
                "keyring-label-2",
                copy::KEYRING_CONFIRM_LABEL,
                theme.type_scale.body,
                Role::TextLo,
            ))
            .child(field(model, field2_key(), model.field2, lines.field2, cx));
    }
    if let Some((line, role)) = lines.loose {
        column = column.child(wrapped(
            theme,
            "keyring-line",
            line,
            theme.type_scale.row_secondary,
            role,
        ));
    }
    if model.text.choice_offered {
        column = column.child(choice(theme, model.chosen));
    }
    let mut buttons = centred(view::row(Key::named("keyring-buttons"))).gap(spacing.sm);
    buttons.style.justify_content = JustifyContent::FLEX_END;
    let (fill, ink) = if model.ready() {
        (Role::Accent, Role::AccentInk)
    } else {
        (Role::ControlFill, Role::TextFaint)
    };
    let cancel_ink = match model.phase {
        Phase::Asking => Role::TextHi,
        Phase::Checking => Role::TextFaint,
    };
    column.child(
        buttons
            .child(button_filled(
                theme,
                cancel_key(),
                "keyring-cancel-label",
                model.cancel_label(),
                Role::ControlFill,
                cancel_ink,
            ))
            .child(button_filled(
                theme,
                continue_key(),
                "keyring-continue-label",
                model.continue_label(),
                fill,
                ink,
            )),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_app::{ControlSurface, SurfaceLook};
    use celestina_tokens::generated::{control, opacity};
    use celestina_ui::{Tree, ViewKind, MAX_SECRET_DOTS};

    use super::*;
    use crate::polkit::view::field_probe;

    /// The card built at rest with the keyboard on `focused`, as the state
    /// builds it.
    fn card_focused(theme: &Theme, m: &CardModel<'_>, focused: Option<Key>) -> View {
        let look = SurfaceLook {
            theme,
            size: (1280.0, 800.0),
            text_scale: 1.0,
            reduced_motion: true,
        };
        let tree = Tree::new(true, theme);
        ControlSurface::new().build_focused(&look, &tree, Instant::now(), focused, |cx| {
            card(theme, m, cx)
        })
    }

    /// The card at rest, nothing focused.
    fn card_of(theme: &Theme, m: &CardModel<'_>) -> View {
        card_focused(theme, m, None)
    }

    fn text() -> PromptText {
        PromptText {
            title: "Unlock Login keyring".to_owned(),
            message: "Authentication required".to_owned(),
            description: "An application wants access to the keyring.".to_owned(),
            ..PromptText::default()
        }
    }

    fn model(kind: PromptKind, text: &PromptText) -> CardModel<'_> {
        CardModel {
            kind,
            text,
            field1: SecretFieldState::Empty,
            field2: SecretFieldState::Empty,
            same: true,
            chosen: false,
            focus: Focus::Field1,
            phase: Phase::Asking,
        }
    }

    fn texts(view: &View) -> Vec<String> {
        let mut out = Vec::new();
        collect(view, &mut |v| {
            if let ViewKind::Text { text, .. } = &v.kind {
                out.push(text.clone());
            }
        });
        out.sort();
        out
    }

    fn collect<'a>(view: &'a View, f: &mut impl FnMut(&'a View)) {
        f(view);
        for child in &view.children {
            collect(child, f);
        }
    }

    fn sorted(items: &[&str]) -> Vec<String> {
        let mut out: Vec<String> = items.iter().map(|s| (*s).to_owned()).collect();
        out.sort();
        out
    }

    fn role_of(view: &View, wanted: &str) -> Option<Role> {
        let mut found = None;
        collect(view, &mut |v| {
            if let ViewKind::Text { text, style, .. } = &v.kind {
                if text == wanted {
                    found = Some(style.role);
                }
            }
        });
        found
    }

    #[test]
    fn the_card_text_is_the_daemons_and_the_shells_labels_and_nothing_else() {
        let theme = Theme::dark();
        let t = text();
        let shown = texts(&card_surface(
            &theme,
            (1280.0, 800.0),
            &model(PromptKind::Password, &t),
        ));
        assert_eq!(
            shown,
            sorted(&[
                "Unlock Login keyring",
                "Authentication required",
                "An application wants access to the keyring.",
                copy::KEYRING_PASSWORD_LABEL,
                // The empty field's placeholder: nothing.
                "",
                copy::KEYRING_CANCEL,
                copy::KEYRING_UNLOCK,
            ])
        );
        // A new password with the choice, the daemon's labels and no title.
        let t = PromptText {
            title: String::new(),
            password_new: true,
            choice_offered: true,
            continue_label: "Make it".to_owned(),
            cancel_label: "Leave".to_owned(),
            ..text()
        };
        let shown = texts(&card_of(&theme, &model(PromptKind::Password, &t)));
        assert_eq!(
            shown,
            sorted(&[
                copy::KEYRING_TITLE_NEW,
                "Authentication required",
                "An application wants access to the keyring.",
                copy::KEYRING_PASSWORD_LABEL,
                copy::KEYRING_CONFIRM_LABEL,
                "",
                "",
                copy::KEYRING_UNENCRYPTED,
                copy::KEYRING_CHOICE,
                "Leave",
                "Make it",
            ])
        );
        // A confirmation without a title, a message or a description.
        let t = PromptText::default();
        let shown = texts(&card_of(&theme, &model(PromptKind::Confirm, &t)));
        assert_eq!(
            shown,
            sorted(&[copy::KEYRING_CANCEL, copy::KEYRING_CONTINUE])
        );
    }

    #[test]
    fn one_dot_per_character_and_no_glyph() {
        let theme = Theme::dark();
        let t = PromptText {
            password_new: true,
            ..text()
        };
        let dots = field_probe::dots;
        let mut m = model(PromptKind::Password, &t);
        let empty = card_of(&theme, &m);
        assert_eq!(dots(&empty, field1_key()), 0);
        assert_eq!(dots(&empty, field2_key()), 0);
        for n in [1, 7, MAX_SECRET_DOTS] {
            m.field1 = SecretFieldState::HasContent { dots: n };
            m.field2 = SecretFieldState::HasContent { dots: 3 };
            m.same = false;
            let typed = card_of(&theme, &m);
            assert_eq!(dots(&typed, field1_key()), n, "one dot per character");
            assert_eq!(dots(&typed, field2_key()), 3);
            // Only the dots and the line under the fields change the text:
            // no glyph.
            let mut without_line = texts(&typed);
            without_line.retain(|s| s != copy::KEYRING_MISMATCH && !s.starts_with('\u{2022}'));
            let mut empty_text = texts(&empty);
            empty_text.retain(|s| s != copy::KEYRING_UNENCRYPTED && !s.is_empty());
            assert_eq!(without_line, empty_text);
        }
    }

    #[test]
    fn a_wrong_password_is_the_first_fields_error_and_a_mismatch_the_seconds() {
        let theme = Theme::dark();
        let new = PromptText {
            password_new: true,
            warning: "Bad".to_owned(),
            ..text()
        };
        let mut m = model(PromptKind::Password, &new);
        m.field1 = SecretFieldState::HasContent { dots: 2 };
        m.field2 = SecretFieldState::HasContent { dots: 1 };
        m.same = false;
        let view = card_focused(&theme, &m, Some(field2_key()));
        assert_eq!(field_probe::error(&view, field1_key()), None);
        assert_eq!(
            field_probe::error(&view, field2_key()).as_deref(),
            Some(copy::KEYRING_MISMATCH)
        );
        assert_eq!(
            field_probe::line_role(&view, field2_key()),
            Some(Role::Danger)
        );
        assert_eq!(
            texts(&view)
                .iter()
                .filter(|t| *t == copy::KEYRING_MISMATCH)
                .count(),
            1,
            "one message"
        );
        // Equal and typed: the daemon's warning is the first field's error.
        m.field2 = SecretFieldState::HasContent { dots: 2 };
        m.same = true;
        let view = card_focused(&theme, &m, Some(field1_key()));
        assert_eq!(
            field_probe::error(&view, field1_key()).as_deref(),
            Some(copy::KEYRING_WRONG)
        );
        assert_eq!(field_probe::error(&view, field2_key()), None);
        assert_eq!(
            field_probe::line_role(&view, field1_key()),
            Some(Role::Danger)
        );
        // The warning of a new password stands alone under the fields.
        m.field1 = SecretFieldState::Empty;
        m.field2 = SecretFieldState::Empty;
        let view = card_of(&theme, &m);
        assert_eq!(field_probe::error(&view, field1_key()), None);
        assert_eq!(field_probe::error(&view, field2_key()), None);
        assert!(find(&view, Key::named("keyring-line")).is_some());
        // So does a confirmation's.
        let confirm = PromptText {
            warning: "Careful".to_owned(),
            ..text()
        };
        let view = card_of(&theme, &model(PromptKind::Confirm, &confirm));
        assert!(find(&view, Key::named("keyring-line")).is_some());
    }

    fn find(view: &View, key: Key) -> Option<&View> {
        field_probe::find(view, key)
    }

    #[test]
    fn the_fields_are_the_suites_34_px_boxes_and_take_nothing_while_checking() {
        let theme = Theme::dark();
        let t = PromptText {
            password_new: true,
            ..text()
        };
        let mut m = model(PromptKind::Password, &t);
        m.field1 = SecretFieldState::HasContent { dots: 3 };
        let view = card_focused(&theme, &m, Some(field1_key()));
        for key in [field1_key(), field2_key()] {
            let node = find(&view, key).expect("field");
            assert!(node.interactive && node.focusable, "asking: {key:?}");
            let plate = find(&view, field_probe::part(key, "plate")).expect("box");
            assert_eq!(
                plate.style.size.height,
                taffy::Dimension::length(control::FIELD_HEIGHT)
            );
        }
        assert_eq!(
            field_probe::line_role(&view, field1_key()),
            Some(Role::Accent)
        );
        let lit = |view: &View, key| {
            find(view, field_probe::part(key, "line")).map(|l| l.style.size.width)
        };
        assert_eq!(
            lit(&view, field1_key()),
            Some(taffy::Dimension::percent(1.0))
        );
        assert_eq!(
            lit(&view, field2_key()),
            Some(taffy::Dimension::percent(0.0))
        );
        m.phase = Phase::Checking;
        let view = card_focused(&theme, &m, Some(field1_key()));
        for key in [field1_key(), field2_key()] {
            let node = find(&view, key).expect("field");
            assert!(!node.interactive && !node.focusable, "checking: {key:?}");
            let plate = find(&view, field_probe::part(key, "plate")).expect("box");
            assert_eq!(plate.opacity, opacity::DISABLED_CONTENT);
            assert_eq!(lit(&view, key), Some(taffy::Dimension::percent(0.0)));
        }
        assert_eq!(field_probe::dots(&view, field1_key()), 3);
    }

    #[test]
    fn the_lines_use_danger_and_warning_roles() {
        let theme = Theme::dark();
        let new = PromptText {
            password_new: true,
            warning: "Bad".to_owned(),
            ..text()
        };
        let mut m = model(PromptKind::Password, &new);
        let view = card_of(&theme, &m);
        assert_eq!(
            role_of(&view, copy::KEYRING_UNENCRYPTED),
            Some(Role::Warning)
        );
        m.field1 = SecretFieldState::HasContent { dots: 2 };
        m.field2 = SecretFieldState::HasContent { dots: 1 };
        m.same = false;
        let view = card_of(&theme, &m);
        assert_eq!(role_of(&view, copy::KEYRING_MISMATCH), Some(Role::Danger));
        assert_eq!(role_of(&view, copy::KEYRING_UNENCRYPTED), None);
        // Equal and typed: the daemon's warning, as the shell's phrase.
        m.field2 = SecretFieldState::HasContent { dots: 2 };
        m.same = true;
        let view = card_of(&theme, &m);
        assert_eq!(role_of(&view, copy::KEYRING_WRONG), Some(Role::Danger));
        assert_eq!(role_of(&view, "Bad"), None);
        // A confirmation shows the daemon's words.
        let confirm = PromptText {
            warning: "Careful".to_owned(),
            ..text()
        };
        let view = card_of(&theme, &model(PromptKind::Confirm, &confirm));
        assert_eq!(role_of(&view, "Careful"), Some(Role::Danger));
    }

    #[test]
    fn the_choice_box_is_ticked_with_the_accent_and_named_by_its_state() {
        let theme = Theme::dark();
        let t = PromptText {
            choice_offered: true,
            ..text()
        };
        let mut m = model(PromptKind::Password, &t);
        let boxed = |view: &View| {
            let mut found = None;
            collect(view, &mut |v| {
                if v.key == choice_key() {
                    found = Some(v.clone());
                }
            });
            found
        };
        let off = boxed(&card_of(&theme, &m));
        assert!(off.is_some_and(|v| matches!(
            v.kind,
            ViewKind::Box {
                fill: Some(Role::ControlFill),
                stroke: Some(Role::ControlHover),
                ..
            }
        ) && v.children.is_empty()));
        m.chosen = true;
        let on = boxed(&card_of(&theme, &m));
        assert!(on.is_some_and(|v| matches!(
            v.kind,
            ViewKind::Box {
                fill: Some(Role::Accent),
                ..
            }
        ) && v.children.len() == 1));
        assert_eq!(choice_accessible(true), copy::KEYRING_CHOICE_ON);
        assert_eq!(choice_accessible(false), copy::KEYRING_CHOICE_OFF);
    }
}
