//! The dialog that creates or edits a profile (name, colour, delete) and the delete confirm.

use berilo_core::ProfileId;
use berilo_profiles::registry::{self, NameError, COLOURS, MAX_NAME_CHARS};
use celestina_app::{
    controls::{button, text_field, ButtonKind},
    modal::{sized, DialogSize},
    Key, ViewCx,
};
use celestina_app_pieces::{self as pieces, Actions};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{
    centred, dot, k_dialog_cancel, k_dialog_delete, k_dialog_name, k_dialog_ok, space_dialog,
    text_style, Effect, Ui,
};
use crate::copy;

/// Why «Borrar perfil» is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteOff {
    /// It is this window's profile.
    Here,
    /// Another window shows it.
    Elsewhere,
}

impl DeleteOff {
    pub fn reason(self) -> &'static str {
        match self {
            DeleteOff::Here => copy::DELETE_OFF_HERE,
            DeleteOff::Elsewhere => copy::DELETE_OFF_ELSEWHERE,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProfileDialog {
    /// The profile being edited; `None` creates one.
    pub editing: Option<ProfileId>,
    /// The name the field starts with (the saved name, for the confirm's title).
    pub initial: String,
    /// Index into `COLOURS`.
    pub colour: usize,
    /// A saved colour off the palette, kept until a swatch is picked.
    pub kept: Option<String>,
    /// The last submit's problem with the name.
    pub error: Option<NameError>,
    /// The delete confirm is showing.
    pub confirm: bool,
    pub delete_off: Option<DeleteOff>,
}

pub fn k_profile_colour(i: usize) -> Key {
    Key::indexed("profile-colour", i as u64)
}

impl ProfileDialog {
    pub fn title(&self) -> &'static str {
        if self.editing.is_some() {
            copy::EDIT_PROFILE
        } else {
            copy::NEW_PROFILE
        }
    }

    fn error_text(&self) -> Option<String> {
        self.error.as_ref().map(|e| match e {
            NameError::Missing => copy::NAME_MISSING.to_owned(),
            NameError::Taken(other) => copy::name_taken(other),
            // The submit cuts the name to the limit, so this cannot show.
            NameError::TooLong => copy::NAME_MISSING.to_owned(),
        })
    }
}

impl Ui {
    /// «Nuevo perfil»: the first colour no profile uses.
    pub(crate) fn open_profile_create(&mut self) -> Vec<Effect> {
        let free = registry::first_free_among(self.profiles.iter().map(|p| p.colour.as_str()));
        self.open_profile_dialog(ProfileDialog {
            editing: None,
            initial: String::new(),
            colour: COLOURS.iter().position(|c| *c == free).unwrap_or(0),
            kept: None,
            error: None,
            confirm: false,
            delete_off: None,
        })
    }

    /// The pencil of picker row `i`.
    pub(crate) fn open_profile_edit(&mut self, i: usize) -> Vec<Effect> {
        let Some(entry) = self.profiles.get(i) else {
            return Vec::new();
        };
        let delete_off = if entry.id == self.current {
            Some(DeleteOff::Here)
        } else if entry.elsewhere {
            Some(DeleteOff::Elsewhere)
        } else {
            None
        };
        let place = COLOURS
            .iter()
            .position(|c| c.eq_ignore_ascii_case(&entry.colour));
        let dialog = ProfileDialog {
            editing: Some(entry.id.clone()),
            initial: entry.name.clone(),
            colour: place.unwrap_or(0),
            kept: place.is_none().then(|| entry.colour.clone()),
            error: None,
            confirm: false,
            delete_off,
        };
        self.open_profile_dialog(dialog)
    }

    fn open_profile_dialog(&mut self, dialog: ProfileDialog) -> Vec<Effect> {
        self.dialog = None;
        self.profile_dialog = Some(dialog);
        vec![Effect::OpenDialog]
    }

    pub(crate) fn profile_dialog_click(&mut self, key: Key) -> Option<Vec<Effect>> {
        let dialog = self.profile_dialog.as_mut()?;
        if key == k_dialog_cancel() {
            self.profile_dialog = None;
            return Some(Vec::new());
        }
        if dialog.confirm {
            if key != k_dialog_delete() {
                return Some(Vec::new());
            }
            let id = dialog.editing.take()?;
            self.profile_dialog = None;
            return Some(vec![Effect::DeleteProfile(id)]);
        }
        if key == k_dialog_ok() || key == k_dialog_name() {
            return Some(vec![Effect::SubmitDialog]);
        }
        if key == k_dialog_delete() {
            if dialog.delete_off.is_none() && dialog.editing.is_some() {
                dialog.confirm = true;
                return Some(vec![Effect::OpenDialog]);
            }
            return Some(Vec::new());
        }
        for i in 0..COLOURS.len() {
            if key == k_profile_colour(i) {
                dialog.colour = i;
                dialog.kept = None;
                return Some(Vec::new());
            }
        }
        None
    }

    /// Creates or saves with the name the field holds; a bad name keeps the
    /// dialog open with its error.
    pub(crate) fn submit_profile_dialog(&mut self, name: &str) -> Vec<Effect> {
        let Some(dialog) = self.profile_dialog.as_mut() else {
            return Vec::new();
        };
        if dialog.confirm {
            return Vec::new();
        }
        // The toolkit's field has no length cap, so cut here.
        let cut: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
        let others = self.profiles.iter().map(|p| (&p.id, p.name.as_str()));
        let name = match registry::check_name_among(&cut, others, dialog.editing.as_ref()) {
            Ok(name) => name,
            Err(e) => {
                dialog.error = Some(e);
                return Vec::new();
            }
        };
        let colour = match &dialog.kept {
            Some(kept) => kept.clone(),
            None => COLOURS
                .get(dialog.colour)
                .unwrap_or(&COLOURS[0])
                .to_string(),
        };
        let editing = dialog.editing.clone();
        self.profile_dialog = None;
        vec![match editing {
            Some(id) => Effect::EditProfile { id, name, colour },
            None => Effect::CreateProfile { name, colour },
        }]
    }
}

fn swatches(dialog: &ProfileDialog) -> View {
    let mut row = view::row(Key::named("profile-swatches")).gap(10.0); // style: allow fixed geometry, no theme here
    for (i, hex) in COLOURS.iter().enumerate() {
        let mut cell = centred(view::row(k_profile_colour(i)))
            .size(32.0, 32.0) // style: allow fixed geometry
            .radius(16.0) // style: allow fixed geometry
            .interactive()
            .focusable()
            .label(copy::COLOUR_NAMES[i]);
        cell.style.justify_content = taffy::JustifyContent::CENTER;
        if i == dialog.colour && dialog.kept.is_none() {
            cell = cell.stroke(Role::TextHi);
        }
        row = row.child(cell.child(dot(Key::named("profile-swatch"), hex, 24.0)));
    }
    row
}

/// The dialog's content; the window puts it in the modal's card.
pub fn view(dialog: &ProfileDialog, cx: &ViewCx<'_>) -> View {
    if dialog.confirm {
        return confirm_view(dialog, cx);
    }
    let caption = cx.theme.type_scale.caption;
    let error = dialog.error_text();
    let delete = dialog.editing.as_ref().map(|_| {
        let enabled = dialog.delete_off.is_none();
        let label = copy::DELETE_PROFILE;
        button(
            k_dialog_delete(),
            label,
            ButtonKind::Destructive,
            enabled,
            cx,
        )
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
    let mut col = view::col(Key::named("profile-dialog"))
        .gap(cx.theme.spacing.md)
        .child(text_field(
            k_dialog_name(),
            space_dialog::FIELD,
            copy::PROFILE_NAME,
            error.as_deref(),
            true,
            cx,
        ))
        .child(view::text(
            Key::named("profile-colour-label"),
            copy::PROFILE_COLOUR,
            text_style(caption, Weight::Semibold, Role::TextFaint),
        ))
        .child(swatches(dialog));
    if let Some(off) = dialog.delete_off {
        col = col.child(
            view::text(
                Key::named("profile-delete-off"),
                off.reason(),
                text_style(caption, Weight::Regular, Role::TextFaint),
            )
            .wrap(),
        );
    }
    let actions = Actions { apart: delete, end };
    sized(
        DialogSize::Wide,
        pieces::dialog("profile", dialog.title(), col, actions, cx),
    )
}

fn confirm_view(dialog: &ProfileDialog, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_secondary;
    let caption = cx.theme.type_scale.caption;
    let line = |key: Key, text: &str, size: f32, role: Role| {
        view::text(key, text, text_style(size, Weight::Regular, role)).wrap()
    };
    let mut col = view::col(Key::named("profile-confirm"))
        .gap(cx.theme.spacing.md)
        .child(line(
            Key::named("confirm-lead"),
            copy::DELETE_LEAD,
            size,
            Role::TextHi,
        ));
    for (i, item) in copy::DELETE_LOST.iter().enumerate() {
        let bullet = Key::indexed("confirm-bullet", i as u64);
        let item = line(
            Key::indexed("confirm-item", i as u64),
            item,
            size,
            Role::TextHi,
        );
        col = col.child(
            view::row(Key::indexed("confirm-lost", i as u64))
                .gap(cx.theme.spacing.sm)
                .child(line(bullet, "\u{2022}", size, Role::TextFaint))
                .child(item.grow().min_width(0.0)),
        );
    }
    let kept = Key::named("confirm-kept");
    let col = col.child(line(kept, copy::DELETE_KEPT, caption, Role::TextFaint));
    let delete = button(
        k_dialog_delete(),
        copy::DELETE_PROFILE,
        ButtonKind::Destructive,
        true,
        cx,
    );
    let cancel = button(
        k_dialog_cancel(),
        copy::CANCEL,
        ButtonKind::Cancel,
        true,
        cx,
    );
    let actions = Actions {
        apart: None,
        end: vec![cancel, delete],
    };
    let title = copy::delete_title(&dialog.initial);
    pieces::dialog("profile", &title, col, actions, cx)
}
