//! The open-with dialog: the applications that declare the file's type, each with its
//! icon, the default preselected, a make-default button beside open.

use std::path::PathBuf;

use celestina_app::{controls::ButtonKind, Key, ViewCx};
use celestina_paint::{PixmapId, Role, Weight};
use celestina_tokens::generated::{radius, spacing};
use celestina_ui::{view, View};

use super::{
    buttons, cancel_button, cancel_key, column, confirm_button, confirm_key, heading, second_key,
    text_style, Answer, Confirmed,
};
use crate::apps::Choices;
use crate::copy;
use celestina_app::controls::button;

/// An application's icon on screen: 20 px, as the rows of the preview.
pub const ICON_SIZE: f32 = 20.0;

pub fn row_key(index: usize) -> Key {
    Key::indexed("sid-open-row", index as u64)
}

pub fn icon_key(index: usize) -> Key {
    Key::indexed("sid-open-icon", index as u64)
}

/// What a row's leading mark is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppIcon {
    /// The icon the app uploaded.
    Image(PixmapId),
    /// The generic application glyph: no upload yet.
    Generic,
}

#[derive(Debug)]
pub struct OpenWithDialog {
    path: PathBuf,
    choices: Option<Choices>,
    selected: Option<usize>,
    /// Uploaded icons by the `.desktop` id of their application.
    icons: Vec<(String, PixmapId)>,
}

impl OpenWithDialog {
    /// Opens empty: the applications are read off the loop and arrive with
    /// [`OpenWithDialog::loaded`].
    pub fn new(path: PathBuf) -> OpenWithDialog {
        OpenWithDialog {
            path,
            choices: None,
            selected: None,
            icons: Vec::new(),
        }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    /// The applications are known; the default one is preselected.
    pub fn loaded(&mut self, choices: Option<Choices>) {
        let choices = choices.unwrap_or_default();
        self.selected = choices.default_index.or(if choices.apps.is_empty() {
            None
        } else {
            Some(0)
        });
        self.choices = Some(choices);
    }

    pub fn set_icons(&mut self, icons: Vec<(String, PixmapId)>) {
        self.icons = icons;
    }

    pub fn is_loading(&self) -> bool {
        self.choices.is_none()
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn app_count(&self) -> usize {
        self.choices.as_ref().map_or(0, |c| c.apps.len())
    }

    /// The icon of the application in row `index`.
    pub fn icon_of(&self, index: usize) -> AppIcon {
        let id = self
            .choices
            .as_ref()
            .and_then(|c| c.apps.get(index))
            .map(|app| app.id.as_str());
        id.and_then(|id| self.icons.iter().find(|(k, _)| k == id))
            .map_or(AppIcon::Generic, |(_, pixmap)| AppIcon::Image(*pixmap))
    }

    /// Up and Down move the selection by `delta`, stopping at the ends.
    pub fn move_selection(&mut self, delta: isize) {
        let count = self.app_count();
        if count == 0 {
            return;
        }
        let at = self.selected.unwrap_or(0) as isize + delta;
        self.selected = Some(at.clamp(0, count as isize - 1) as usize);
    }

    fn pick(&self, make_default: bool) -> Answer {
        let app = self
            .selected
            .and_then(|i| self.choices.as_ref()?.apps.get(i));
        match app {
            Some(app) => Answer::Confirm(Confirmed::OpenWith {
                path: self.path.clone(),
                app_id: app.id.clone(),
                make_default,
            }),
            None => Answer::Stay,
        }
    }

    pub fn press(&mut self, key: Key) -> Answer {
        if key == cancel_key() {
            return Answer::Close;
        }
        if key == confirm_key() {
            return self.pick(false);
        }
        if key == second_key() {
            return self.pick(true);
        }
        if let Some(i) = (0..self.app_count()).find(|i| row_key(*i) == key) {
            self.selected = Some(i);
        }
        Answer::Stay
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let name = self
            .path
            .file_name()
            .unwrap_or(self.path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let size = cx.theme.type_scale.body;
        let mut list = view::col(Key::named("sid-open-list")).gap(2.0);
        match &self.choices {
            None => {
                list = list.child(view::text(
                    Key::named("sid-open-loading"),
                    copy::OPEN_WITH_LOADING,
                    text_style(cx, size, Weight::Regular, Role::TextLo),
                ));
            }
            Some(c) if c.apps.is_empty() => {
                list = list.child(view::text(
                    Key::named("sid-open-empty"),
                    copy::OPEN_WITH_EMPTY,
                    text_style(cx, size, Weight::Regular, Role::TextLo),
                ));
            }
            Some(c) => {
                for (i, app) in c.apps.iter().enumerate() {
                    let chosen = self.selected == Some(i);
                    let lead = match self.icon_of(i) {
                        AppIcon::Image(id) => {
                            view::image(icon_key(i), id, 1.0).size(ICON_SIZE, ICON_SIZE)
                        }
                        AppIcon::Generic => {
                            view::icon(icon_key(i), "app-window", ICON_SIZE).tint(Role::TextLo)
                        }
                    };
                    let mut row = view::row(row_key(i))
                        .gap(spacing::MD)
                        .padding_xy(spacing::MD, spacing::SM)
                        .radius(radius::SM)
                        .interactive()
                        .focusable();
                    row.style.align_items = taffy::AlignItems::CENTER;
                    let mut parts = vec![
                        lead,
                        view::text(
                            Key::indexed("sid-open-name", i as u64),
                            &app.name,
                            text_style(
                                cx,
                                size,
                                Weight::Regular,
                                if chosen { Role::Accent } else { Role::TextHi },
                            ),
                        )
                        .grow(),
                    ];
                    if c.default_index == Some(i) {
                        parts.push(view::text(
                            Key::indexed("sid-open-badge", i as u64),
                            copy::OPEN_WITH_DEFAULT_BADGE,
                            text_style(cx, cx.theme.type_scale.mini, Weight::Regular, Role::TextLo),
                        ));
                    }
                    row = row.children(parts);
                    if chosen {
                        row = row.fill(Role::AccentSoft);
                    }
                    list = list.child(row);
                }
            }
        }
        let on = self.selected.is_some();
        column(
            "sid-open",
            vec![
                heading(cx, "sid-open-title", &copy::open_with_title(&name)),
                list,
                buttons(
                    "sid-open-buttons",
                    vec![
                        cancel_button(cx, copy::DIALOG_CANCEL),
                        button(
                            second_key(),
                            copy::OPEN_WITH_MAKE_DEFAULT,
                            ButtonKind::Normal,
                            on,
                            cx,
                        ),
                        confirm_button(cx, copy::OPEN_WITH_OPEN, ButtonKind::Main, on),
                    ],
                ),
            ],
        )
    }
}
