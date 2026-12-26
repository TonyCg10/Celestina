//! The open-with dialog: the applications that declare the file's type, each with its
//! icon, the default preselected, a make-default button beside open.

use std::path::PathBuf;

use celestina_app::{controls::ButtonKind, Key, ViewCx};
use celestina_paint::{PixmapId, Role, Weight};
use celestina_tokens::generated::{radius, spacing};
use celestina_ui::{fit_end, view, View};

use super::{
    buttons, cancel_button, cancel_key, column, confirm_button, confirm_key, heading, second_key,
    text_style, Answer, Confirmed,
};
use crate::apps::Choices;
use crate::copy;
use celestina_app::controls::button;

/// An application's icon on screen: 20 px, as the rows of the preview.
pub const ICON_SIZE: f32 = 20.0;

/// A row's height, logical px.
pub const ROW_HEIGHT: f32 = 40.0;

/// A row's width: the wide dialog's 440 px (the chooser window's too) less
/// its padding on both sides.
pub const ROW_WIDTH: f32 = 440.0 - 2.0 * spacing::XL;

/// The width `text` takes at type `size`, estimated on the wide side: a view
/// has no text measure. CJK and emoji fill the em, the suite's own font 0.6
/// of it at most.
pub(crate) fn estimated_width(text: &str, size: f32) -> f32 {
    let em = |c: char| if c >= '\u{2E80}' { 1.0 } else { 0.6 };
    text.chars().map(em).sum::<f32>() * size
}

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

struct RowKeys {
    row: Key,
    icon: Key,
    name: Key,
    badge: Key,
}

/// One application row, as the open-with dialog and the portal's chooser
/// draw it: icon, name, a muted badge; the selected one on `AccentSoft`, the
/// hovered one on `SurfaceHover`. Its parts' keys derive from `key`.
pub fn app_row(
    cx: &ViewCx<'_>,
    key: Key,
    icon: AppIcon,
    name: &str,
    badge: Option<&str>,
    selected: bool,
) -> View {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    let n = hasher.finish();
    let keys = RowKeys {
        row: key,
        icon: Key::indexed("sid-app-row-icon", n),
        name: Key::indexed("sid-app-row-name", n),
        badge: Key::indexed("sid-app-row-badge", n),
    };
    keyed_row(cx, keys, icon, name, badge, selected)
}

fn keyed_row(
    cx: &ViewCx<'_>,
    keys: RowKeys,
    icon: AppIcon,
    name: &str,
    badge: Option<&str>,
    selected: bool,
) -> View {
    let size = cx.theme.type_scale.body;
    let lead = match icon {
        AppIcon::Image(id) => view::image(keys.icon, id, 1.0).size(ICON_SIZE, ICON_SIZE),
        AppIcon::File(path) => celestina_ui::View::new(
            keys.icon,
            celestina_ui::ViewKind::Icon {
                key: celestina_paint::IconKey::File(path),
                tint: None,
                size: ICON_SIZE,
            },
        )
        .size(ICON_SIZE, ICON_SIZE),
        AppIcon::Generic => view::icon(keys.icon, "app-window", ICON_SIZE).tint(Role::TextLo),
    };
    let mut row = view::row(keys.row)
        .gap(spacing::MD)
        .padding_xy(spacing::MD, spacing::SM)
        .height(ROW_HEIGHT)
        .radius(radius::SM)
        .interactive()
        .focusable();
    row.style.align_items = taffy::AlignItems::CENTER;
    // The name gives way, never the badge.
    let badge_room = badge.map_or(0.0, |badge| {
        spacing::MD + estimated_width(badge, cx.theme.type_scale.mini)
    });
    let name_room = ROW_WIDTH - 3.0 * spacing::MD - ICON_SIZE - badge_room;
    let mut parts = vec![
        lead,
        view::text(
            keys.name,
            &fit_end(name, name_room, |t| estimated_width(t, size)),
            text_style(
                cx,
                size,
                Weight::Regular,
                if selected { Role::Accent } else { Role::TextHi },
            ),
        )
        .grow(),
    ];
    if let Some(badge) = badge {
        parts.push(view::text(
            keys.badge,
            badge,
            text_style(cx, cx.theme.type_scale.mini, Weight::Regular, Role::TextLo),
        ));
    }
    row = row.children(parts);
    if selected {
        row = row.fill(Role::AccentSoft);
    } else if cx.lit(keys.row).hovered {
        row = row.fill(Role::SurfaceHover);
    }
    row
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
                    let badge =
                        (c.default_index == Some(i)).then_some(copy::OPEN_WITH_DEFAULT_BADGE);
                    list = list.child(keyed_row(
                        cx,
                        RowKeys {
                            row: row_key(i),
                            icon: icon_key(i),
                            name: Key::indexed("sid-open-name", i as u64),
                            badge: Key::indexed("sid-open-badge", i as u64),
                        },
                        self.icon_of(i),
                        &app.name,
                        badge,
                        self.selected == Some(i),
                    ));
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
