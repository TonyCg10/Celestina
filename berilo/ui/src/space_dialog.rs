//! The dialog that creates or edits a space: name, icon and the profile it lives in.

use berilo_core::{profile::MAX_SPACES, Profile, SpaceId};
use celestina_app::{
    controls::{button, text_field, ButtonKind},
    modal::{sized, DialogSize},
    FieldId, Key, ViewCx,
};
use celestina_app_pieces::{
    self as pieces, cancel_key, confirm, confirm_key, tile_selected, Actions, Confirm,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{
    centred, dot, glyph, k_dialog_cancel, k_dialog_delete, k_dialog_icon, k_dialog_name,
    k_dialog_ok, text_style, Effect, Ui,
};
use crate::copy;

/// The name field of the dialog.
pub const FIELD: FieldId = FieldId(0xBE01);
/// The icons a space can have (the preview's twelve).
pub const ICONS: [&str; 12] = [
    "music",
    "go-home",
    "folder-down",
    "star",
    "monitor",
    "paintbrush",
    "folder",
    "gamepad-2",
    "film",
    "calendar",
    "mail",
    "plane",
];
const ICON_COLUMNS: usize = 6;
/// Longest space name.
pub const MAX_NAME_CHARS: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub struct SpaceDialog {
    /// The space being edited; `None` creates one.
    pub editing: Option<SpaceId>,
    /// The name the field starts with.
    pub initial: String,
    pub icon: usize,
    pub profile_name: String,
    pub profile_colour: String,
    /// The last submit had no name.
    pub missing_name: bool,
    /// The question before deleting is showing: how many tabs go with it.
    pub confirm: Option<usize>,
}

/// The prefix of the delete question's keys.
pub const PREFIX: &str = "space";

impl SpaceDialog {
    pub fn create(profile: &Profile) -> Option<Self> {
        if profile.spaces.len() >= MAX_SPACES {
            return None;
        }
        Some(Self {
            editing: None,
            initial: String::new(),
            icon: 0,
            profile_name: profile.name.clone(),
            profile_colour: profile.colour.clone(),
            missing_name: false,
            confirm: None,
        })
    }

    pub fn edit(profile: &Profile, id: SpaceId) -> Option<Self> {
        let space = profile.space(id)?;
        Some(Self {
            editing: Some(id),
            initial: space.name.clone(),
            icon: ICONS.iter().position(|i| *i == space.icon).unwrap_or(6),
            profile_name: profile.name.clone(),
            profile_colour: profile.colour.clone(),
            missing_name: false,
            confirm: None,
        })
    }

    /// A space needs a name that is not only spaces.
    pub fn clean_name(name: &str) -> Option<String> {
        let trimmed: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    }

    pub fn title(&self) -> &'static str {
        if self.editing.is_some() {
            copy::EDIT_SPACE_TITLE
        } else {
            copy::NEW_SPACE
        }
    }
}

impl Ui {
    pub(crate) fn dialog_click(&mut self, key: Key, profile: &Profile) -> Option<Vec<Effect>> {
        let dialog = self.dialog.as_mut()?;
        if dialog.confirm.is_some() {
            let id = dialog.editing.filter(|_| key == confirm_key(PREFIX));
            if id.is_some() || key == cancel_key(PREFIX) {
                self.dialog = None;
            }
            return Some(id.map(Effect::DeleteSpace).into_iter().collect());
        }
        if key == k_dialog_cancel() {
            self.dialog = None;
            return Some(Vec::new());
        }
        if key == k_dialog_ok() || key == k_dialog_name() {
            return Some(vec![Effect::SubmitDialog]);
        }
        if key == k_dialog_delete() {
            return Some(match dialog.editing {
                Some(id) => self.delete_space(id, profile),
                None => Vec::new(),
            });
        }
        for i in 0..ICONS.len() {
            if key == k_dialog_icon(i) {
                dialog.icon = i;
                return Some(Vec::new());
            }
        }
        None
    }

    /// Creates or renames the space with the name the field holds. Without a
    /// name nothing changes and the dialog stays open, asking for one.
    pub fn submit_dialog(&mut self, name: &str, profile: &mut Profile) -> Vec<Effect> {
        if self.profile_dialog.is_some() {
            return self.submit_profile_dialog(name);
        }
        let Some(dialog) = self.dialog.as_mut() else {
            return Vec::new();
        };
        let Some(name) = SpaceDialog::clean_name(name) else {
            dialog.missing_name = true;
            return Vec::new();
        };
        let icon = ICONS.get(dialog.icon).copied().unwrap_or("folder");
        let editing = dialog.editing;
        self.dialog = None;
        match editing {
            Some(id) => {
                if let Some(space) = profile.spaces.iter_mut().find(|s| s.id == id) {
                    space.name = name;
                    space.icon = icon.to_owned();
                }
                Vec::new()
            }
            None => match profile.add_space(name, icon) {
                Some(id) => self.switch_space(id, profile),
                None => Vec::new(),
            },
        }
    }
}

/// The dialog's content; the window puts it in the modal's card.
pub fn view(dialog: &SpaceDialog, cx: &ViewCx<'_>) -> View {
    if let Some(tabs) = dialog.confirm {
        let title = copy::delete_space_title(&dialog.initial);
        let spec = Confirm {
            title: &title,
            body: Some(&copy::delete_space_body(tabs)),
            verb: copy::DELETE,
            busy: false,
        };
        return confirm(PREFIX, spec, cx);
    }
    let mut icons = view::col(Key::named("dialog-icons")).gap(6.0); // style: allow off the spacing ladder
    for (r, chunk) in ICONS.chunks(ICON_COLUMNS).enumerate() {
        let mut row = view::row(Key::indexed("dialog-icon-row", r as u64))
            .gap(6.0) // style: allow off the spacing ladder
            .height(cx.theme.metrics.window_row);
        for (c, name) in chunk.iter().enumerate() {
            let i = r * ICON_COLUMNS + c;
            let mut cell = centred(view::row(k_dialog_icon(i)))
                .grow()
                .radius(cx.theme.radius_button)
                .interactive()
                .focusable();
            cell.style.justify_content = taffy::JustifyContent::CENTER;
            if i == dialog.icon {
                cell = tile_selected(cell, cx.theme);
            }
            row =
                row.child(cell.child(glyph(Key::named("dialog-glyph"), name, 20.0, Role::TextHi)));
        }
        icons = icons.child(row);
    }
    let size = cx.theme.type_scale.row_secondary;
    let delete = dialog.editing.map(|_| {
        let label = copy::MENU_DELETE_SPACE;
        button(k_dialog_delete(), label, ButtonKind::Destructive, true, cx)
    });
    let ok = if dialog.editing.is_some() {
        copy::SAVE
    } else {
        copy::CREATE
    };
    let end = vec![
        button(
            k_dialog_cancel(),
            copy::CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ),
        button(k_dialog_ok(), ok, ButtonKind::Main, true, cx),
    ];
    let error = dialog.missing_name.then_some(copy::NAME_REQUIRED);
    let body = view::col(Key::named("space-dialog"))
        .gap(cx.theme.spacing.md)
        .child(text_field(
            k_dialog_name(),
            FIELD,
            copy::NAME_PLACEHOLDER,
            error,
            true,
            cx,
        ))
        .child(icons)
        .child(
            centred(view::row(k_dialog_profile_row()))
                .height(cx.theme.metrics.window_row)
                .gap(10.0) // style: allow off the spacing ladder
                .child(
                    view::col(Key::named("dialog-profile-text"))
                        .grow()
                        .child(view::text(
                            Key::named("dialog-profile-label"),
                            copy::PROFILE,
                            text_style(size, Weight::Regular, Role::TextHi),
                        ))
                        .child(view::text(
                            Key::named("dialog-profile-hint"),
                            copy::PROFILE_HINT,
                            text_style(
                                cx.theme.type_scale.caption,
                                Weight::Regular,
                                Role::TextFaint,
                            ),
                        )),
                )
                .child(dot(
                    Key::named("dialog-profile-dot"),
                    &dialog.profile_colour,
                    10.0,
                ))
                .child(view::text(
                    Key::named("dialog-profile-name"),
                    &dialog.profile_name,
                    text_style(size, Weight::Regular, Role::TextHi),
                )),
        );
    let actions = Actions { apart: delete, end };
    sized(
        DialogSize::Wide,
        pieces::dialog(PREFIX, dialog.title(), body, actions, cx),
    )
}

fn k_dialog_profile_row() -> Key {
    Key::named("dialog-profile-row")
}
