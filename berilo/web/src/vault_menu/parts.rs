//! The pieces the menu's screens are made of: header, plate sections, rows, switches, the scrolling body and the bottom tabs.

use celestina_app::{
    controls::{
        button, button_with_icon, card as plate, check_capsule_mark, row, section_label,
        segment_key, segmented, segmented_tabs, tall_row, tool_button, ButtonKind, ImageHandle,
        Label, RowState,
    },
    scroll_area, Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::{control, icon};
use celestina_ui::{view, View};

use berilo_copy as copy;
use berilo_vault_io::{
    items::ItemKind,
    menu::{MenuShown, Screen},
};

use super::{State, Tab, MAX_HEIGHT};
use crate::kit::{centred, glyph, text_style};

pub(crate) fn k_body() -> Key {
    Key::named("vm-body")
}
pub(crate) fn k_scroll() -> Key {
    Key::named("vm-scroll")
}
/// What scrolls, one key per screen: the tree swaps it as the page changes.
pub(crate) fn k_content(screen: Screen) -> Key {
    Key::indexed("vm-content", screen as u64)
}
pub(crate) fn k_tabs() -> Key {
    Key::named("vm-tabs")
}
/// The tabs in the order they show.
pub(crate) const TABS: [Tab; 3] = [Tab::Vault, Tab::Generator, Tab::Trash];

pub(crate) fn text(key: Key, s: &str, size: f32, weight: Weight, role: Role) -> View {
    view::text(key, s, text_style(size, weight, role))
}

/// A wrapped line in the secondary size.
pub(crate) fn note(key: &str, s: &str, role: Role, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.caption;
    text(Key::named(key), s, size, Weight::Regular, role)
        .wrap()
        .min_width(0.0)
}

/// One line that gives way with an ellipsis.
pub(crate) fn elided(key: Key, s: &str, size: f32, weight: Weight, role: Role) -> View {
    text(key, s, size, weight, role).elide().min_width(0.0)
}

/// A filled round button of the header, named on hover.
pub(crate) fn tool(key: Key, icon: &'static str, name: &'static str, cx: &ViewCx<'_>) -> View {
    tool_button(key, icon, Label::new(name), true, true, cx)
}

/// A row of the header: what leads, the title and what follows.
pub(crate) fn head(back: bool, title: &str, actions: Vec<View>, cx: &ViewCx<'_>) -> View {
    let side = cx.theme.control.capsule_height;
    let lead = if back {
        tool(Key::named("vm-back"), "chevron-left", copy::VAULT_BACK, cx)
    } else {
        let mut lead = centred(view::row(Key::named("vm-lead")))
            .width(side)
            .child(glyph(
                Key::named("vm-lead-key"),
                "key",
                icon::MD,
                Role::TextHi,
            ));
        lead.style.justify_content = taffy::JustifyContent::CENTER;
        lead
    };
    let title = elided(
        Key::named("vm-title"),
        title,
        cx.theme.type_scale.row_title,
        Weight::Semibold,
        Role::TextHi,
    )
    .grow();
    let mut row = centred(view::row(Key::named("vm-head")))
        .height(side + cx.theme.spacing.xs)
        .gap(cx.theme.spacing.sm)
        .child(lead)
        .child(title)
        .children(actions);
    row.style.flex_shrink = 0.0;
    row
}

/// The part that takes what is left of the card and scrolls.
pub(crate) fn body(state: &State, screen: Screen, children: Vec<View>, cx: &ViewCx<'_>) -> View {
    let content = view::col(k_content(screen))
        .gap(cx.theme.spacing.lg)
        .children(children);
    // Before the first layout says how tall it is.
    let tall = state.body.unwrap_or(MAX_HEIGHT / 4.0);
    let mut body = view::col(k_body()).grow().clip().child(scroll_area(
        k_scroll(),
        &state.scroll,
        tall,
        content,
    ));
    body.style.flex_basis = taffy::Dimension::length(0.0);
    body.style.min_size.height = taffy::LengthPercentageAuto::length(0.0);
    body
}

/// A row that keeps its own height outside what scrolls.
pub(crate) fn foot(key: &str, mut row: View) -> View {
    row.key = Key::named(key);
    row.style.flex_shrink = 0.0;
    row
}

/// The three tabs, `at` lit.
pub(crate) fn tabs(at: Tab, cx: &ViewCx<'_>) -> View {
    let items = [
        ("key", copy::VAULT_TAB_VAULT),
        ("wand-sparkles", copy::VAULT_TAB_GENERATOR),
        ("user-trash", copy::VAULT_TAB_TRASH),
    ];
    let selected = TABS.iter().position(|tab| *tab == at).unwrap_or(0);
    segmented_tabs(k_tabs(), &items, selected, cx).shrink(0.0)
}

/// A segmented choice whose segments share the whole width.
pub(crate) fn modes(key: Key, options: &[&str], selected: usize, cx: &ViewCx<'_>) -> View {
    let mut modes = segmented(key, options, selected, cx).shrink(0.0);
    for (i, segment) in modes.children.iter_mut().enumerate() {
        if segment.key == segment_key(&key, i) {
            segment.style.flex_grow = 1.0;
            segment.style.flex_basis = taffy::Dimension::length(0.0);
            segment.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        }
    }
    modes
}

/// A plate of rows.
pub(crate) fn card(key: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    plate(Key::named(key), rows, cx).shrink(0.0)
}

/// A plate under its label and, at the label's end, how many it holds.
pub(crate) fn section(
    key: &str,
    title: &str,
    count: Option<usize>,
    rows: Vec<View>,
    cx: &ViewCx<'_>,
) -> View {
    let mut head = view::row(Key::named(&format!("{key}-head"))).child(
        view::col(Key::named(&format!("{key}-label-box")))
            .grow()
            .min_width(0.0)
            .child(section_label(
                Key::named(&format!("{key}-title")),
                title,
                cx,
            )),
    );
    if let Some(count) = count {
        head = head.child(text(
            Key::named(&format!("{key}-count")),
            &count.to_string(),
            cx.theme.type_scale.mini,
            Weight::Label,
            Role::TextFaint,
        ));
        head = head
            .padding_sides(0.0, 0.0, 0.0)
            .margin(0.0, cx.theme.spacing.lg, 0.0, 0.0);
    }
    view::col(Key::named(key))
        .shrink(0.0)
        .child(head)
        .child(card(&format!("{key}-card"), rows, cx))
}

/// What a row of a plate holds that is not a list row: inset as its text.
pub(crate) fn inset(key: Key, mut child: View, cx: &ViewCx<'_>) -> View {
    child.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    view::col(key)
        .padding_xy(cx.theme.spacing.sm, cx.theme.spacing.xs)
        .child(child)
}

/// A label and its check capsule; the whole row switches it.
pub(crate) fn switch_row(key: Key, label: &str, on: bool, enabled: bool, cx: &ViewCx<'_>) -> View {
    let words = elided(
        Key::named("vm-switch-label"),
        label,
        cx.theme.type_scale.body,
        Weight::Regular,
        Role::TextHi,
    )
    .grow();
    let mark = check_capsule_mark(key, Key::named(&format!("{key:?}-mark")), on, true, cx);
    let state = if enabled {
        RowState::Control
    } else {
        RowState::Disabled
    };
    row(key, vec![words, mark.shrink(0.0)], state, cx)
}

pub(crate) fn kind_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Login => copy::VAULT_TYPE_LOGIN,
        ItemKind::Note => copy::VAULT_TYPE_NOTE,
        ItemKind::Card => copy::VAULT_TYPE_CARD,
        ItemKind::Identity => copy::VAULT_IDENTITY,
        ItemKind::SshKey => copy::VAULT_SSH_KEY,
    }
}

/// A box of one size for what leads a row.
fn lead_box(key: Key, child: View) -> View {
    let side = control::ICON_BUTTON_SIZE;
    let mut boxed = centred(view::row(key)).size(side, side).child(child);
    boxed.style.justify_content = taffy::JustifyContent::CENTER;
    boxed.style.flex_shrink = 0.0;
    boxed
}

/// The type's glyph, in the box a site's icon will stand in.
pub(crate) fn icon_box(key: Key, kind: ItemKind) -> View {
    let name = match kind {
        ItemKind::Login => "globe",
        ItemKind::Note => "file-text",
        ItemKind::Card => "layout-template",
        ItemKind::Identity => "smile",
        ItemKind::SshKey => "terminal",
    };
    lead_box(
        key,
        glyph(Key::named("vm-kind-glyph"), name, icon::MD, Role::TextHi),
    )
}

/// An item's row: its box, name over `sub`, and `actions`.
pub(crate) fn item_row(
    key: Key,
    kind: ItemKind,
    name: &str,
    sub: &str,
    actions: Vec<View>,
    site: Option<ImageHandle>,
    cx: &ViewCx<'_>,
) -> View {
    let mut words = view::col(Key::named("vm-row-words"))
        .grow()
        .child(elided(
            Key::named("vm-row-name"),
            name,
            cx.theme.type_scale.row_title,
            Weight::Regular,
            Role::TextHi,
        ))
        .child(elided(
            Key::named("vm-row-sub"),
            sub,
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
        ));
    words.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let actions = actions.into_iter().map(|action| action.shrink(0.0));
    let children = std::iter::once(row_icon(kind, site, cx))
        .chain([words])
        .chain(actions)
        .collect();
    tall_row(key, children, RowState::Static, cx)
}

/// A row's icon box: its site's picture, else the type's glyph.
fn row_icon(kind: ItemKind, site: Option<ImageHandle>, cx: &ViewCx<'_>) -> View {
    let key = Key::named("vm-row-icon");
    let Some(image) = site else {
        return icon_box(key, kind);
    };
    let picture = view::picture(
        Key::named("vm-row-site"),
        image.id,
        image.size,
        cx.theme.radius_xs,
    )
    .size(icon::MD, icon::MD);
    lead_box(key, picture)
}

/// A screen with nothing but its words: locked, off or not read yet.
pub(crate) fn message(off: Option<&str>, shown: &MenuShown, cx: &ViewCx<'_>) -> Vec<View> {
    let mut col = view::col(Key::named("vm-message"))
        .grow()
        .gap(cx.theme.spacing.sm);
    col.style.align_items = taffy::AlignItems::CENTER;
    col.style.justify_content = taffy::JustifyContent::CENTER;
    col = col.child(glyph(
        Key::named("vm-locked-icon"),
        "lock",
        control::ICON_BUTTON_SIZE,
        Role::TextHi,
    ));
    match off {
        Some(reason) => col = col.child(note("vm-off", reason, Role::TextHi, cx)),
        None => {
            col = col
                .child(text(
                    Key::named("vm-locked"),
                    copy::VAULT_LOCKED,
                    cx.theme.type_scale.row_title,
                    Weight::Semibold,
                    Role::TextHi,
                ))
                .child(note(
                    "vm-locked-hint",
                    copy::VAULT_LOCKED_HINT,
                    Role::TextFaint,
                    cx,
                ))
                .child(button(
                    Key::named("vm-unlock"),
                    copy::VAULT_UNLOCK,
                    ButtonKind::Main,
                    !shown.busy,
                    cx,
                ));
        }
    }
    if let Some(notice) = shown.notice {
        col = col.child(note("vm-notice", notice, Role::TextHi, cx));
    }
    vec![head(false, copy::VAULT_TITLE, Vec::new(), cx), col]
}

/// The line a fill asks first.
pub(crate) fn confirm(line: &str, cx: &ViewCx<'_>) -> View {
    let actions = view::row(Key::named("vm-confirm-actions"))
        .gap(cx.theme.spacing.sm)
        .child(button(
            Key::named("vm-confirm"),
            copy::VAULT_SEND,
            ButtonKind::Main,
            true,
            cx,
        ))
        .child(button(
            Key::named("vm-cancel-confirm"),
            copy::VAULT_CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ));
    let col = view::col(Key::named("vm-confirm-row"))
        .gap(cx.theme.spacing.xs)
        .child(note("vm-confirm-line", line, Role::TextHi, cx))
        .child(actions);
    foot("vm-confirm-row", col)
}

/// The notice of the last thing done, which stays in sight over what scrolls.
pub(crate) fn notice(shown: &MenuShown, cx: &ViewCx<'_>) -> Option<View> {
    let words = shown.notice?;
    let col = view::col(Key::named("vm-notice-row"))
        .padding_xy(cx.theme.spacing.sm, 0.0)
        .child(note("vm-notice", words, Role::TextHi, cx));
    Some(foot("vm-notice-row", col))
}

/// The offline line, at the top of what scrolls.
pub(crate) fn warnings(shown: &MenuShown, cx: &ViewCx<'_>) -> Vec<View> {
    if !shown.offline {
        return Vec::new();
    }
    let col = view::col(Key::named("vm-offline"))
        .gap(cx.theme.spacing.xs)
        .padding_xy(cx.theme.spacing.sm, 0.0)
        .child(note(
            "vm-offline-title",
            copy::VAULT_OFFLINE,
            Role::TextHi,
            cx,
        ))
        .child(note(
            "vm-offline-line",
            copy::VAULT_OFFLINE_LINE,
            Role::TextFaint,
            cx,
        ))
        .child(
            view::row(Key::named("vm-offline-actions")).child(button_with_icon(
                Key::named("vm-retry"),
                "view-refresh",
                copy::VAULT_RETRY,
                ButtonKind::Normal,
                true,
                cx,
            )),
        );
    vec![foot("vm-offline", col)]
}
