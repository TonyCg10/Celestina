//! The prompt's views (design section 5.2): a dimmed whole-output surface and,
//! on one of them, a Haze card centred on it. Pure functions of what the card
//! may show.
//!
//! What the card says comes from exactly two places: polkit's own words (the
//! message, the action id and the account, from
//! [`celestina_shell::polkit::Request::display`], after the display
//! sanitiser; and PAM's lines, decoded and sanitised) and the shell's labels
//! in `copy.rs`. The card composes no description of the action itself (design
//! N-18). The icon is the shell's own glyph, never the `icon_name` polkit
//! sent (N-20).
//!
//! The answer field shows **no glyph of the answer** (design S-4, amended by
//! CEL-I-040 to show the length): empty, or
//! one dot per typed character up to `MAX_SECRET_DOTS` (CEL-I-040, the
//! author's choice of 2026-12-03, which replaced the fixed row of twelve).
//! Colours, radii and spacing are the theme's tokens.

use celestina_app::{
    controls::{button, secret_text_field_of_enabled, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, Theme, Weight};
use celestina_ui::{view, Key, SecretFieldState, View};
use taffy::{AlignItems, JustifyContent};

use crate::{
    copy,
    island::view::{centred, text_style},
};

/// The glyph on the card: the shell's own semantic icon, the closest the
/// suite's icon set has to a lock (`celestina-style/icons` has no
/// `lock.svg` yet).
pub const LOCK_GLYPH: &str = "key";
/// The card's width, logical px.
pub const CARD_W: f32 = 440.0;
/// The glyph's size, logical px: the keyring card shares it.
pub const GLYPH_SIZE: f32 = 28.0;

/// Which part of the card the keyboard acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The answer field: characters edit, Enter sends.
    Field,
    /// The authenticate control: Enter or Space sends.
    Authenticate,
    /// The cancel control: Enter or Space gives the request up.
    Cancel,
}

impl Focus {
    /// The next part in Tab order, wrapping.
    #[must_use]
    pub fn next(self) -> Focus {
        match self {
            Focus::Field => Focus::Authenticate,
            Focus::Authenticate => Focus::Cancel,
            Focus::Cancel => Focus::Field,
        }
    }

    /// The previous part in Tab order, wrapping.
    #[must_use]
    pub fn previous(self) -> Focus {
        match self {
            Focus::Field => Focus::Cancel,
            Focus::Authenticate => Focus::Field,
            Focus::Cancel => Focus::Authenticate,
        }
    }
}

/// Where the conversation with the helper stands, as the card shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The card is not ready yet: the keyboard is not proven.
    Preparing,
    /// The card takes the answer. It does not wait for PAM, which is not
    /// contacted before the first submit; it shows PAM's own words only for a
    /// second question.
    Asking,
    /// The answer is with the helper.
    Checking,
}

/// Everything the card shows, borrowed from the state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardModel<'a> {
    /// Polkit's message, sanitised.
    pub message: &'a str,
    /// The action id, sanitised.
    pub action_id: &'a str,
    /// The account being asked for.
    pub account: &'a str,
    /// PAM's prompt of a second question (a second factor), decoded and
    /// sanitised; `None` shows the card's own label.
    pub pam_prompt: Option<&'a str>,
    /// PAM's last words, an error or an information line.
    pub pam_line: Option<&'a str>,
    /// The line after a wrong answer.
    pub failure: Option<&'a str>,
    /// Whether anything is typed.
    pub field: SecretFieldState,
    /// Where the keyboard acts.
    pub focus: Focus,
    /// Where the conversation stands.
    pub phase: Phase,
}

/// The surface: the root of the view, filled with the scrim.
#[must_use]
pub fn surface_key() -> Key {
    Key::named("polkit-surface")
}

/// The card.
#[must_use]
pub fn card_key() -> Key {
    Key::named("polkit-card")
}

/// The answer field.
#[must_use]
pub fn field_key() -> Key {
    Key::named("polkit-field")
}

/// The authenticate control.
#[must_use]
pub fn authenticate_key() -> Key {
    Key::named("polkit-authenticate")
}

/// The cancel control.
#[must_use]
pub fn cancel_key() -> Key {
    Key::named("polkit-cancel")
}

/// The node that carries `focus`.
#[must_use]
pub fn focus_key(focus: Focus) -> Key {
    match focus {
        Focus::Field => field_key(),
        Focus::Authenticate => authenticate_key(),
        Focus::Cancel => cancel_key(),
    }
}

/// The accessible name and state of the answer field: its state says only
/// whether something is typed, never what or how much (design S-5).
#[must_use]
pub fn field_accessible(state: SecretFieldState) -> (&'static str, &'static str) {
    let state = match state {
        SecretFieldState::Empty => copy::POLKIT_FIELD_EMPTY,
        SecretFieldState::HasContent { .. } => copy::POLKIT_FIELD_HAS_CONTENT,
    };
    (copy::POLKIT_FIELD_NAME, state)
}

fn surface(size: (f32, f32)) -> View {
    let mut root = view::col(surface_key())
        .size(size.0, size.1)
        .fill(Role::Scrim);
    root.style.align_items = AlignItems::CENTER;
    root.style.justify_content = JustifyContent::CENTER;
    root
}

/// A surface that only dims: the other outputs of a prompt, which take no
/// keyboard.
#[must_use]
pub fn dim(size: (f32, f32)) -> View {
    surface(size)
}

/// The card's surface: the dim with the card centred on it, its buttons
/// built with `cx`.
#[must_use]
pub fn card_surface_in(
    theme: &Theme,
    size: (f32, f32),
    model: &CardModel<'_>,
    cx: &ViewCx<'_>,
) -> View {
    surface(size).child(card(theme, model, cx))
}

/// [`card_surface_in`] with its buttons at rest, for the tests of views that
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

fn label(theme: &Theme, key: &'static str, text: &str) -> View {
    view::text(
        Key::named(key),
        text,
        text_style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::TextLo,
        ),
    )
}

fn wrapped(theme: &Theme, key: &'static str, text: &str, size: f32, role: Role) -> View {
    view::text(
        Key::named(key),
        text,
        text_style(size, Weight::Regular, false, role),
    )
    .max_width(CARD_W - 2.0 * theme.spacing.lg)
}

/// The answer field: the suite's password box keyed [`field_key`], its dots
/// and never a glyph of the answer. It takes the pointer and shows its focus
/// line only while the card asks (`enabled`); polkit's failure line is its
/// error, under the box.
fn field(model: &CardModel<'_>, cx: &ViewCx<'_>) -> View {
    // No placeholder: the prompt line above names the field. (The card
    // holds no string literal but its view keys.)
    secret_text_field_of_enabled(
        field_key(),
        model.field,
        <&str>::default(),
        model.failure,
        model.phase == Phase::Asking,
        cx,
    )
}

/// What the tests read of a suite field in a view, by the names the suite
/// gives its parts: the polkit card's, the keyring card's and the Island's
/// steps' tests share it.
#[cfg(test)]
pub(crate) mod field_probe {
    use celestina_paint::Role;
    use celestina_ui::{Key, View, ViewKind};

    /// The key of the part `name` of the field keyed `key`.
    pub(crate) fn part(key: Key, name: &str) -> Key {
        Key::named(&format!("{key:?}/{name}"))
    }

    /// The node keyed `key` in `view`.
    pub(crate) fn find(view: &View, key: Key) -> Option<&View> {
        if view.key == key {
            return Some(view);
        }
        view.children.iter().find_map(|c| find(c, key))
    }

    fn text_of(view: &View, key: Key) -> Option<String> {
        match &find(view, key)?.kind {
            ViewKind::Text { text, .. } => Some(text.clone()),
            _ => None,
        }
    }

    /// What the field keyed `key` shows on its line: its dots, its value or
    /// its placeholder.
    pub(crate) fn shown(view: &View, key: Key) -> Option<String> {
        text_of(view, part(key, "text"))
    }

    /// How many dots the field keyed `key` shows.
    pub(crate) fn dots(view: &View, key: Key) -> usize {
        shown(view, key).map_or(0, |t| t.chars().filter(|&c| c == '\u{2022}').count())
    }

    /// The error under the field keyed `key`.
    pub(crate) fn error(view: &View, key: Key) -> Option<String> {
        text_of(view, part(key, "error"))
    }

    /// The role the field's focus line is drawn in.
    pub(crate) fn line_role(view: &View, key: Key) -> Option<Role> {
        match find(view, part(key, "line"))?.kind {
            ViewKind::Box { fill, .. } => fill,
            _ => None,
        }
    }
}

/// The card for `model` in `theme`, its buttons built with `cx`.
#[must_use]
pub fn card(theme: &Theme, model: &CardModel<'_>, cx: &ViewCx<'_>) -> View {
    let spacing = theme.spacing;
    let mut column = view::col(card_key())
        .haze(theme.radius_lg)
        .width(CARD_W)
        .padding(spacing.lg)
        .gap(spacing.md);
    column.style.align_items = AlignItems::STRETCH;
    let header = centred(view::col(Key::named("polkit-header")))
        .gap(spacing.sm)
        .child(view::icon(Key::named("polkit-glyph"), LOCK_GLYPH, GLYPH_SIZE).tint(Role::Accent))
        .child(view::text(
            Key::named("polkit-title"),
            copy::POLKIT_TITLE,
            text_style(
                theme.type_scale.title,
                Weight::Semibold,
                false,
                Role::TextHi,
            ),
        ));
    let facts = view::col(Key::named("polkit-facts"))
        .gap(spacing.xs)
        .child(label(
            theme,
            "polkit-action-label",
            copy::POLKIT_ACTION_LABEL,
        ))
        .child(wrapped(
            theme,
            "polkit-action",
            model.action_id,
            theme.type_scale.row_secondary,
            Role::TextHi,
        ))
        .child(label(
            theme,
            "polkit-account-label",
            copy::POLKIT_ACCOUNT_LABEL,
        ))
        .child(wrapped(
            theme,
            "polkit-account",
            model.account,
            theme.type_scale.row_secondary,
            Role::TextHi,
        ));
    let prompt = match model.phase {
        Phase::Preparing => copy::POLKIT_PREPARING,
        Phase::Asking => model.pam_prompt.unwrap_or(copy::POLKIT_PASSWORD_PROMPT),
        Phase::Checking => copy::POLKIT_CHECKING,
    };
    let mut column = column
        .child(header)
        .child(wrapped(
            theme,
            "polkit-message",
            model.message,
            theme.type_scale.body,
            Role::TextHi,
        ))
        .child(facts)
        .child(wrapped(
            theme,
            "polkit-prompt",
            prompt,
            theme.type_scale.body,
            Role::TextLo,
        ))
        .child(field(model, cx));
    if let Some(line) = model.pam_line {
        column = column.child(wrapped(
            theme,
            "polkit-pam-line",
            line,
            theme.type_scale.row_secondary,
            Role::TextLo,
        ));
    }
    let mut buttons = centred(view::row(Key::named("polkit-buttons"))).gap(spacing.sm);
    buttons.style.justify_content = JustifyContent::FLEX_END;
    let ready = model.phase == Phase::Asking && model.field != SecretFieldState::Empty;
    let mut authenticate = button(
        authenticate_key(),
        copy::POLKIT_AUTHENTICATE,
        ButtonKind::Main,
        ready,
        cx,
    );
    // Not ready, it only looks disabled: it takes the click and the focus it
    // always took, and the state sends nothing until something is typed.
    authenticate = authenticate.interactive().focusable();
    column.child(
        buttons
            .child(button(
                cancel_key(),
                copy::POLKIT_CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            ))
            .child(authenticate),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_app::{ControlSurface, SurfaceLook};
    use celestina_paint::TextStyle;
    use celestina_tokens::generated::{control, opacity};
    use celestina_ui::{Tree, ViewKind};

    use super::*;

    fn model<'a>(field: SecretFieldState) -> CardModel<'a> {
        CardModel {
            message: "Run a program",
            action_id: "org.example.Run_Thing",
            account: "toni",
            pam_prompt: Some("Password:"),
            pam_line: None,
            failure: None,
            field,
            focus: Focus::Field,
            phase: Phase::Asking,
        }
    }

    fn texts(view: &View) -> Vec<String> {
        let mut out = Vec::new();
        collect(view, &mut out);
        out
    }

    fn collect(view: &View, out: &mut Vec<String>) {
        if let ViewKind::Text { text, .. } = &view.kind {
            out.push(text.clone());
        }
        for child in &view.children {
            collect(child, out);
        }
    }

    fn fake_measure(s: &str, _: &TextStyle, max: Option<f32>) -> (f32, f32) {
        let width = 7.0 * s.chars().count() as f32;
        match max {
            Some(max) if width > max => (max, 16.0 * (width / max).ceil()),
            _ => (width, 16.0),
        }
    }

    #[test]
    fn the_card_text_is_polkits_and_the_shells_labels_and_nothing_else() {
        let theme = Theme::dark();
        let view = card_surface(&theme, (1280.0, 800.0), &model(SecretFieldState::Empty));
        let mut expected = vec![
            copy::POLKIT_TITLE,
            "Run a program",
            copy::POLKIT_ACTION_LABEL,
            "org.example.Run_Thing",
            copy::POLKIT_ACCOUNT_LABEL,
            "toni",
            "Password:",
            // The empty field's placeholder: nothing.
            "",
            copy::POLKIT_CANCEL,
            copy::POLKIT_AUTHENTICATE,
        ];
        let mut found = texts(&view);
        expected.sort_unstable();
        found.sort();
        assert_eq!(found, expected);
    }

    #[test]
    fn the_card_shows_one_dot_per_character_and_no_glyph() {
        let theme = Theme::dark();
        let empty = card_surface(&theme, (1280.0, 800.0), &model(SecretFieldState::Empty));
        let dots_of = |view: &View| field_probe::dots(view, field_key());
        assert_eq!(dots_of(&empty), 0, "nothing typed: no dots");
        for dots in [1, 7, celestina_ui::MAX_SECRET_DOTS] {
            let typed = card_surface(
                &theme,
                (1280.0, 800.0),
                &model(SecretFieldState::HasContent { dots }),
            );
            assert_eq!(dots_of(&typed), dots, "one dot per character");
            // Dots only: typing adds no text to the card.
            assert_eq!(texts(&empty).len(), texts(&typed).len());
        }
    }

    #[test]
    fn the_answer_field_names_only_whether_it_has_content() {
        assert_eq!(
            field_accessible(SecretFieldState::Empty),
            (copy::POLKIT_FIELD_NAME, copy::POLKIT_FIELD_EMPTY)
        );
        assert_eq!(
            field_accessible(SecretFieldState::HasContent { dots: 3 }),
            (copy::POLKIT_FIELD_NAME, copy::POLKIT_FIELD_HAS_CONTENT)
        );
    }

    #[test]
    fn the_icon_is_the_shells_own_glyph() {
        let theme = Theme::dark();
        let view = card_of(&theme, &model(SecretFieldState::Empty));
        fn glyph(view: &View) -> Option<&View> {
            if let ViewKind::Icon { .. } = view.kind {
                return Some(view);
            }
            view.children.iter().find_map(glyph)
        }
        let found = glyph(&view);
        assert!(found.is_some_and(|v| matches!(
            &v.kind,
            ViewKind::Icon { key: celestina_paint::IconKey::Semantic(name), .. } if *name == LOCK_GLYPH
        )));
    }

    #[test]
    fn the_card_is_centred_inside_the_dim_and_the_dim_alone_has_no_card() {
        let theme = Theme::dark();
        let size = (1280.0, 800.0);
        let mut tree = Tree::new(false, &theme);
        tree.apply(
            card_surface(&theme, size, &model(SecretFieldState::Empty)),
            Instant::now(),
        );
        tree.layout_measured(size, fake_measure);
        let root = tree.node_by_key(surface_key()).map(|id| tree.rect(id));
        assert_eq!(root.map(|r| (r.w, r.h)), Some(size));
        let card = tree.node_by_key(card_key()).map(|id| tree.rect(id));
        let Some(card) = card else {
            panic!("the card is laid out");
        };
        assert_eq!(card.w, CARD_W);
        assert!(
            ((card.x + card.w / 2.0) - size.0 / 2.0).abs() <= 1.0,
            "centred across"
        );
        assert!(
            ((card.y + card.h / 2.0) - size.1 / 2.0).abs() <= 1.0,
            "centred down"
        );

        let mut tree = Tree::new(false, &theme);
        tree.apply(dim(size), Instant::now());
        tree.layout_measured(size, fake_measure);
        assert!(tree.node_by_key(card_key()).is_none());
        assert!(tree.node_by_key(surface_key()).is_some());
    }

    /// `f` with a `ViewCx` at rest over an empty tree, in `theme`.
    fn with_cx<R>(theme: &Theme, f: impl FnOnce(&ViewCx<'_>) -> R) -> R {
        let look = SurfaceLook {
            theme,
            size: (1280.0, 800.0),
            text_scale: 1.0,
            reduced_motion: true,
        };
        ControlSurface::new().build(&look, &Tree::new(true, theme), Instant::now(), f)
    }

    fn card_of(theme: &Theme, m: &CardModel<'_>) -> View {
        with_cx(theme, |cx| card(theme, m, cx))
    }

    fn surface_of(theme: &Theme, size: (f32, f32), m: &CardModel<'_>) -> View {
        card_surface(theme, size, m)
    }

    fn find(view: &View, key: Key) -> Option<&View> {
        if view.key == key {
            return Some(view);
        }
        view.children.iter().find_map(|c| find(c, key))
    }

    #[test]
    fn the_polkit_buttons_are_a_cancel_and_a_main_32_px_capsule_and_keep_their_keys() {
        let theme = Theme::dark();
        let size = (1280.0, 800.0);
        let ready = model(SecretFieldState::HasContent { dots: 3 });
        let view = surface_of(&theme, size, &ready);
        let (cancel, authenticate) = with_cx(&theme, |cx| {
            (
                button(
                    cancel_key(),
                    copy::POLKIT_CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ),
                button(
                    authenticate_key(),
                    copy::POLKIT_AUTHENTICATE,
                    ButtonKind::Main,
                    true,
                    cx,
                ),
            )
        });
        assert_eq!(find(&view, cancel_key()), Some(&cancel));
        assert_eq!(find(&view, authenticate_key()), Some(&authenticate));
        // Nothing typed: the main button wears its disabled colours and
        // still takes the click it always took (the state ignores it).
        let empty = surface_of(&theme, size, &model(SecretFieldState::Empty));
        let idle = find(&empty, authenticate_key()).expect("authenticate");
        let disabled = with_cx(&theme, |cx| {
            button(
                authenticate_key(),
                copy::POLKIT_AUTHENTICATE,
                ButtonKind::Main,
                false,
                cx,
            )
        });
        assert_eq!(idle.kind, disabled.kind);
        assert_eq!(idle.children, disabled.children);
        assert!(idle.interactive && idle.focusable);
        for scale in [1.0, 1.3] {
            let theme = Theme::dark().scaled(scale);
            let mut tree = Tree::new(false, &theme);
            tree.apply(surface_of(&theme, size, &ready), Instant::now());
            tree.layout_measured(size, fake_measure);
            let rect = |key| tree.node_by_key(key).map(|id| tree.rect(id)).expect("node");
            let card = rect(card_key());
            for key in [cancel_key(), authenticate_key()] {
                let b = rect(key);
                assert_eq!(b.h, control::CAPSULE_BUTTON_HEIGHT, "at {scale}");
                assert!(
                    b.y >= card.y && b.y + b.h <= card.y + card.h,
                    "inside the card at {scale}: {b:?} in {card:?}"
                );
            }
        }
    }

    #[test]
    fn tab_order_wraps_both_ways() {
        let mut focus = Focus::Field;
        for expected in [Focus::Authenticate, Focus::Cancel, Focus::Field] {
            focus = focus.next();
            assert_eq!(focus, expected);
        }
        for expected in [Focus::Cancel, Focus::Authenticate, Focus::Field] {
            focus = focus.previous();
            assert_eq!(focus, expected);
        }
    }

    #[test]
    fn the_failure_and_pam_lines_appear_only_when_there_are_some() {
        let theme = Theme::dark();
        let mut m = model(SecretFieldState::Empty);
        assert!(!texts(&card_of(&theme, &m)).iter().any(|t| t == "Try again"));
        m.failure = Some("Try again");
        m.pam_line = Some("Account locked soon");
        let card = card_of(&theme, &m);
        let shown = texts(&card);
        assert!(shown.iter().any(|t| t == "Try again"));
        assert!(shown.iter().any(|t| t == "Account locked soon"));
        // The failure is the field's error, once, under its box.
        assert_eq!(
            field_probe::error(&card, field_key()).as_deref(),
            Some("Try again")
        );
        assert_eq!(shown.iter().filter(|t| *t == "Try again").count(), 1);
    }

    /// The card built with the keyboard on `focused`, as the state builds it.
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

    #[test]
    fn the_answer_field_is_the_suites_34_px_box_with_its_dots_and_its_line() {
        let theme = Theme::dark();
        let m = model(SecretFieldState::HasContent { dots: 4 });
        let view = card_focused(&theme, &m, Some(field_key()));
        let node = field_probe::find(&view, field_key()).expect("field");
        assert!(node.interactive && node.focusable);
        let plate =
            field_probe::find(&view, field_probe::part(field_key(), "plate")).expect("the box");
        assert_eq!(
            plate.style.size.height,
            taffy::Dimension::length(control::FIELD_HEIGHT)
        );
        assert!(matches!(
            plate.kind,
            ViewKind::Box { radius, fill: Some(Role::InputFill), .. }
                if radius == control::FIELD_RADIUS
        ));
        assert_eq!(field_probe::dots(&view, field_key()), 4);
        assert_eq!(
            field_probe::line_role(&view, field_key()),
            Some(Role::Accent)
        );
        let line =
            field_probe::find(&view, field_probe::part(field_key(), "line")).expect("the line");
        assert_eq!(line.style.size.width, taffy::Dimension::percent(1.0));
        // Without the keyboard the line is gone.
        let away = card_focused(&theme, &m, None);
        let line =
            field_probe::find(&away, field_probe::part(field_key(), "line")).expect("the line");
        assert_eq!(line.style.size.width, taffy::Dimension::percent(0.0));
    }

    #[test]
    fn a_failure_keeps_the_line_in_danger_with_or_without_the_focus() {
        let theme = Theme::dark();
        let mut m = model(SecretFieldState::Empty);
        m.failure = Some("Try again");
        for focused in [Some(field_key()), None] {
            let view = card_focused(&theme, &m, focused);
            assert_eq!(
                field_probe::line_role(&view, field_key()),
                Some(Role::Danger)
            );
            let line =
                field_probe::find(&view, field_probe::part(field_key(), "line")).expect("the line");
            assert_eq!(line.style.size.width, taffy::Dimension::percent(1.0));
            assert_eq!(texts(&view).iter().filter(|t| *t == "Try again").count(), 1);
        }
    }

    #[test]
    fn the_field_takes_nothing_and_is_dimmed_until_the_card_asks() {
        let theme = Theme::dark();
        for phase in [Phase::Preparing, Phase::Checking] {
            let mut m = model(SecretFieldState::HasContent { dots: 2 });
            m.phase = phase;
            let view = card_focused(&theme, &m, Some(field_key()));
            let node = field_probe::find(&view, field_key()).expect("field");
            assert!(!node.interactive && !node.focusable, "{phase:?}");
            let plate =
                field_probe::find(&view, field_probe::part(field_key(), "plate")).expect("the box");
            assert_eq!(plate.opacity, opacity::DISABLED_CONTENT, "{phase:?}");
            let line =
                field_probe::find(&view, field_probe::part(field_key(), "line")).expect("the line");
            assert_eq!(line.style.size.width, taffy::Dimension::percent(0.0));
        }
        let view = card_focused(&theme, &model(SecretFieldState::Empty), None);
        let node = field_probe::find(&view, field_key()).expect("field");
        assert!(node.interactive, "asking: the field takes the click");
        assert_eq!(field_probe::shown(&view, field_key()).as_deref(), Some(""));
    }

    #[test]
    fn the_field_box_keeps_its_height_inside_the_card_at_text_scale_1_and_1_3() {
        let size = (1280.0, 800.0);
        let mut m = model(SecretFieldState::HasContent { dots: 9 });
        m.failure = Some("Try again");
        for scale in [1.0, 1.3] {
            let theme = Theme::dark().scaled(scale);
            let mut tree = Tree::new(false, &theme);
            tree.apply(surface_of(&theme, size, &m), Instant::now());
            tree.layout_measured(size, scaled_measure);
            let rect = |key| tree.node_by_key(key).map(|id| tree.rect(id)).expect("node");
            let card = rect(card_key());
            let plate = rect(field_probe::part(field_key(), "plate"));
            let text = rect(field_probe::part(field_key(), "text"));
            let error = rect(field_probe::part(field_key(), "error"));
            assert_eq!(plate.h, control::FIELD_HEIGHT, "at {scale}");
            for inner in [plate, error] {
                assert!(
                    inner.y >= card.y && inner.y + inner.h <= card.y + card.h,
                    "inside the card at {scale}: {inner:?} in {card:?}"
                );
            }
            assert!(
                text.y >= plate.y && text.y + text.h <= plate.y + plate.h,
                "the dots fit the box at {scale}: {text:?} in {plate:?}"
            );
            assert!(error.y >= plate.y + plate.h, "the error is under the box");
        }
    }

    /// A measure whose line follows the style's size, as the real one does.
    fn scaled_measure(s: &str, style: &TextStyle, max: Option<f32>) -> (f32, f32) {
        let line = style.size * 1.3;
        let width = 0.6 * style.size * s.chars().count() as f32;
        match max {
            Some(max) if width > max => (max, line * (width / max).ceil()),
            _ => (width, line),
        }
    }

    #[test]
    fn the_prompt_line_follows_the_phase() {
        let theme = Theme::dark();
        let mut m = model(SecretFieldState::Empty);
        m.phase = Phase::Preparing;
        assert!(texts(&card_of(&theme, &m)).contains(&copy::POLKIT_PREPARING.to_owned()));
        m.phase = Phase::Checking;
        let shown = texts(&card_of(&theme, &m));
        assert!(shown.contains(&copy::POLKIT_CHECKING.to_owned()));
        assert!(!shown.contains(&"Password:".to_owned()));
    }

    #[test]
    fn asking_shows_the_cards_own_label_until_pam_asks_something_in_words_of_its_own() {
        let theme = Theme::dark();
        let mut m = model(SecretFieldState::Empty);
        m.phase = Phase::Asking;
        m.pam_prompt = None;
        let shown = texts(&card_of(&theme, &m));
        assert!(shown.contains(&copy::POLKIT_PASSWORD_PROMPT.to_owned()));
        assert!(!shown.contains(&copy::POLKIT_PREPARING.to_owned()));
        m.pam_prompt = Some("Verification code: ");
        let shown = texts(&card_of(&theme, &m));
        assert!(shown.contains(&"Verification code: ".to_owned()));
        assert!(!shown.contains(&copy::POLKIT_PASSWORD_PROMPT.to_owned()));
    }
}
