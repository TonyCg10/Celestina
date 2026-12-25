//! The dialog that creates or edits a space: name, icon and the profile it lives in.

use berilo_core::{profile::MAX_SPACES, Profile, SpaceId};
use celestina_app::{
    controls::{button, text_field, ButtonKind},
    modal::{sized, DialogSize},
    FieldId, Key, ViewCx,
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
}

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

/// The 388 px column of a dialog with its title; shared with the profile dialog.
pub fn frame(key: Key, title: &str, cx: &ViewCx<'_>) -> View {
    view::col(key).gap(12.0).child(view::text(
        Key::named("dialog-title"),
        title,
        text_style(
            cx.theme.type_scale.row_title,
            Weight::Semibold,
            Role::TextHi,
        ),
    ))
}

/// The dialog's content; the window puts it in the modal's card.
pub fn view(dialog: &SpaceDialog, cx: &ViewCx<'_>) -> View {
    let mut icons = view::col(Key::named("dialog-icons")).gap(6.0);
    for (r, chunk) in ICONS.chunks(ICON_COLUMNS).enumerate() {
        let mut row = view::row(Key::indexed("dialog-icon-row", r as u64))
            .gap(6.0)
            .height(40.0);
        for (c, name) in chunk.iter().enumerate() {
            let i = r * ICON_COLUMNS + c;
            let mut cell = centred(view::row(k_dialog_icon(i)))
                .grow()
                .radius(10.0)
                .interactive()
                .focusable();
            cell.style.justify_content = taffy::JustifyContent::CENTER;
            if i == dialog.icon {
                cell = cell.fill(Role::AccentSoft);
            }
            row =
                row.child(cell.child(glyph(Key::named("dialog-glyph"), name, 20.0, Role::TextHi)));
        }
        icons = icons.child(row);
    }
    let size = cx.theme.type_scale.row_secondary;
    let mut buttons = centred(view::row(Key::named("dialog-buttons"))).gap(8.0);
    if dialog.editing.is_some() {
        buttons = buttons.child(button(
            k_dialog_delete(),
            copy::MENU_DELETE_SPACE,
            ButtonKind::Destructive,
            true,
            cx,
        ));
    }
    buttons = buttons
        .child(view::row(Key::named("dialog-buttons-fill")).grow())
        .child(button(
            k_dialog_cancel(),
            copy::CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ))
        .child(button(
            k_dialog_ok(),
            if dialog.editing.is_some() {
                copy::SAVE
            } else {
                copy::CREATE
            },
            ButtonKind::Main,
            true,
            cx,
        ));
    let error = dialog.missing_name.then_some(copy::NAME_REQUIRED);
    let card = frame(Key::named("space-dialog"), dialog.title(), cx)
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
                .height(40.0)
                .gap(10.0)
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
        )
        .child(buttons);
    sized(DialogSize::Wide, card)
}

fn k_dialog_profile_row() -> Key {
    Key::named("dialog-profile-row")
}
