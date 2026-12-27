//! The open-with dialog: the applications that declare the file's type, each with its
//! icon, the default preselected, a make-default button beside open.

use std::path::PathBuf;

use celestina_app::{controls::ButtonKind, Key, ViewCx};
use celestina_app_pieces::{row as list_row, Cut, Lead, RowSpec};
use celestina_paint::{PixmapId, Role, Weight};
use celestina_ui::{view, View, ViewKind};

use super::{
    cancel_button, cancel_key, confirm_button, confirm_key, framed, second_key, text_style, Answer,
    Confirmed,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppIcon {
    /// The icon the app uploaded.
    Image(PixmapId),
    /// An icon file found off the loop (SVG or PNG); the painter draws it.
    File(PathBuf),
    /// The generic application glyph: no upload yet.
    Generic,
}

/// One application row, as the open-with dialog and the portal's chooser
/// draw it: icon, name and a muted badge, on the suite's list row.
pub fn app_row(
    cx: &ViewCx<'_>,
    key: Key,
    lead: View,
    name: &str,
    badge: Option<&str>,
    selected: bool,
) -> View {
    let badge = badge.map(|badge| {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        std::hash::Hash::hash(&key, &mut hasher);
        view::text(
            Key::indexed("sid-app-row-badge", std::hash::Hasher::finish(&hasher)),
            badge,
            text_style(cx, cx.theme.type_scale.mini, Weight::Regular, Role::TextLo),
        )
    });
    let spec = RowSpec {
        lead: Lead::View(lead),
        title: name,
        detail: None,
        detail_cut: Cut::End,
        selected,
        enabled: true,
        trailing: badge.into_iter().collect(),
    };
    list_row(key, spec, cx)
}

/// The icon of an application, at the rows' size.
pub fn app_icon(key: Key, icon: AppIcon) -> View {
    match icon {
        AppIcon::Image(id) => view::image(key, id, 1.0),
        AppIcon::File(path) => View::new(
            key,
            ViewKind::Icon {
                key: celestina_paint::IconKey::File(path),
                tint: None,
                size: ICON_SIZE,
            },
        ),
        AppIcon::Generic => view::icon(key, "app-window", ICON_SIZE).tint(Role::TextLo),
    }
    .size(ICON_SIZE, ICON_SIZE)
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
        let mut list = view::col(Key::named("sid-open-list")).gap(2.0); // style: allow off the spacing ladder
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
                    let badge =
                        (c.default_index == Some(i)).then_some(copy::OPEN_WITH_DEFAULT_BADGE);
                    list = list.child(app_row(
                        cx,
                        row_key(i),
                        app_icon(icon_key(i), self.icon_of(i)),
                        &app.name,
                        badge,
                        self.selected == Some(i),
                    ));
                }
            }
        }
        let on = self.selected.is_some();
        framed(
            "sid-open",
            &copy::open_with_title(&name),
            vec![list],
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
            cx,
        )
    }
}
