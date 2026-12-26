//! Ajustes: the settings page in the content area, its list of sub-pages and the state the window feeds it.

pub mod general;
pub mod imports;
pub mod packages;
pub mod vault_page;

use celestina_app::{
    controls::{card, row, section_label, RowState},
    scroll_area, Key, MenuIcon, MenuItem, MenuItemKind, ScrollState, TickCx, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, UiEvent, View};

use super::{centred, glyph, text_style, window, Effect, MenuAction, Ui};
use crate::{copy, settings_io};

pub use packages::{AddedLine, InstallShown, PackageRow, PackagesShown, PermLine, UpdateShown};
pub use vault_page::{VaultOff, VaultSettingsShown};

/// Width of the list of sub-pages (preview 11); token candidate.
const LIST_WIDTH: f32 = 168.0;
/// Width of the sub-page's column; token candidate.
const CONTENT_WIDTH: f32 = 680.0;
const PAGE_TOP: f32 = 28.0;
const PAGE_GAP: f32 = 16.0;
const TITLE_SIZE: f32 = 19.0;
/// Vault lock times the select offers, in minutes (1 to 60).
pub const LOCK_CHOICES: [u32; 5] = [1, 5, 15, 30, 60];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubPage {
    General,
    Vault,
    Packages,
    Import,
}

impl SubPage {
    pub const ALL: [SubPage; 4] = [Self::General, Self::Vault, Self::Packages, Self::Import];

    pub fn title(self) -> &'static str {
        match self {
            Self::General => copy::SETTINGS_GENERAL,
            Self::Vault => copy::SETTINGS_VAULT,
            Self::Packages => copy::SETTINGS_PACKAGES,
            Self::Import => copy::SETTINGS_IMPORT,
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::General => "settings",
            Self::Vault => "key",
            Self::Packages => "package",
            Self::Import => "folder-down",
        }
    }
}

/// What the settings page holds beside the profile.
#[derive(Debug, Default)]
pub struct State {
    pub(crate) page: Option<SubPage>,
    pub(crate) scroll: ScrollState,
    pub(crate) values: settings_io::Settings,
    /// `None` until the worker has read it (or when it could not).
    pub(crate) default_browser: Option<bool>,
    pub(crate) engine_weeks: Option<u32>,
    pub(crate) vault: Option<VaultSettingsShown>,
    pub(crate) confirm_disconnect: bool,
    pub(crate) email_invalid: bool,
    pub(crate) email_fill: Option<String>,
    pub(crate) packages: PackagesShown,
}

fn k_scroll() -> Key {
    Key::named("settings-scroll")
}

pub fn k_tab(i: usize) -> Key {
    Key::indexed("settings-tab", i as u64)
}

/// The label of a section, over its rows, inside one card.
fn group(name: &str, label: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    let mut children = vec![section_label(
        Key::named(&format!("{name}-label")),
        label,
        cx,
    )];
    children.extend(rows);
    card(Key::named(name), children, cx)
}

/// A row that shows state and takes no focus: icon, title, line under it, then `end`.
fn info_row(
    name: &str,
    icon: Option<&'static str>,
    title: &str,
    sub: Option<&str>,
    role: Role,
    end: Vec<View>,
    cx: &ViewCx<'_>,
) -> View {
    let scale = &cx.theme.type_scale;
    let mut text = view::col(Key::named(&format!("{name}-text")))
        .grow()
        .child(view::text(
            Key::named(&format!("{name}-title")),
            title,
            text_style(scale.body, Weight::Regular, role),
        ));
    if let Some(sub) = sub {
        text = text.child(view::text(
            Key::named(&format!("{name}-sub")),
            sub,
            text_style(scale.caption, Weight::Regular, Role::TextLo),
        ));
    }
    let mut row = centred(view::row(Key::named(name)))
        .padding_xy(8.0, 6.0)
        .gap(10.0)
        .height(44.0);
    if let Some(icon) = icon {
        row = row.child(glyph(Key::named(&format!("{name}-icon")), icon, 20.0, role));
    }
    row.child(text).children(end)
}

/// A focusable row keyed `key`: glyph or other lead, then the title.
fn pick_row(key: Key, lead: View, title: &str, selected: bool, cx: &ViewCx<'_>) -> View {
    let text = view::text(
        Key::named(&format!("{key:?}-title")),
        title,
        text_style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
    )
    .grow();
    let row = row(key, vec![lead, text], RowState::Control, cx);
    if selected {
        row.fill(Role::AccentSoft)
    } else {
        row
    }
}

fn page_title(text: &str, cx: &ViewCx<'_>) -> View {
    let _ = cx;
    view::text(
        Key::named("settings-title"),
        text,
        text_style(TITLE_SIZE, Weight::Regular, Role::TextHi),
    )
}

/// The page, when it is open: the list of sub-pages and the shown one.
pub fn page(ui: &Ui, profile: &berilo_core::Profile, cx: &ViewCx<'_>) -> Option<View> {
    let sub = ui.settings.page?;
    let mut list = view::col(Key::named("settings-list"))
        .width(LIST_WIDTH)
        .gap(2.0);
    for (i, p) in SubPage::ALL.iter().enumerate() {
        list = list.child(pick_row(
            k_tab(i),
            glyph(
                Key::named("settings-tab-icon"),
                p.icon(),
                20.0,
                Role::TextHi,
            ),
            p.title(),
            *p == sub,
            cx,
        ));
    }
    let body = match sub {
        SubPage::General => general::view(ui, profile, cx),
        SubPage::Vault => vault_page::view(ui, cx),
        SubPage::Packages => packages::view(ui, cx),
        SubPage::Import => imports::view(cx),
    };
    let mut content = view::col(Key::named("settings-content")).grow().gap(12.0);
    // `max_width` only wraps text: a column caps and shrinks through its style.
    content.style.max_size.width = taffy::LengthPercentageAuto::length(CONTENT_WIDTH);
    content.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    // Packages draws its own title row, with the buttons beside it.
    if sub != SubPage::Packages {
        content = content.child(page_title(sub.title(), cx));
    }
    // The shown sub-page scrolls under the list, which stays.
    let (_, height) = cx.size;
    let room = (height - 2.0 * window::PAGE_INSET_COMPACT - PAGE_TOP).max(0.0);
    let mut content = view::col(Key::named("settings-content-area"))
        .grow()
        .child(scroll_area(
            k_scroll(),
            &ui.settings.scroll,
            room,
            content.child(body).padding_sides(0.0, 0.0, PAGE_TOP),
        ));
    content.style.max_size.width = taffy::LengthPercentageAuto::length(CONTENT_WIDTH);
    content.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let mut columns = view::row(Key::named("settings-columns"))
        .grow()
        .gap(PAGE_GAP);
    columns.style.max_size.width =
        taffy::LengthPercentageAuto::length(LIST_WIDTH + PAGE_GAP + CONTENT_WIDTH);
    columns.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    columns = columns.child(list).child(content);
    let mut outer = view::row(Key::named("settings-page"))
        .grow()
        .fill(Role::Canvas)
        .padding_sides(PAGE_TOP, PAGE_GAP, 0.0);
    outer.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    outer.style.justify_content = taffy::JustifyContent::CENTER;
    outer.style.align_items = taffy::AlignItems::START;
    Some(outer.child(columns))
}

/// The install sheet, drawn over the window by the modal layer.
pub fn modal(ui: &Ui, cx: &ViewCx<'_>) -> Option<View> {
    ui.settings
        .packages
        .install
        .as_ref()
        .map(|i| packages::install_sheet(i, cx))
}

pub(crate) fn engine_label(keyword: &str) -> &'static str {
    match keyword {
        "g" => copy::ENGINE_GOOGLE,
        "w" => copy::ENGINE_WIKIPEDIA,
        "y" => copy::ENGINE_YOUTUBE,
        _ => copy::ENGINE_DUCKDUCKGO,
    }
}

fn menu_entry(label: &str, chosen: bool) -> MenuItem {
    MenuItem {
        label: label.to_owned(),
        kind: MenuItemKind::Action,
        icon: chosen.then_some(MenuIcon::Semantic("check")),
        ..MenuItem::default()
    }
}

/// Whether `effect` leaves the settings page: another tab or address shows.
fn leaves(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Show(_) | Effect::Navigate(_) | Effect::OpenGlance(_)
    )
}

impl Ui {
    pub fn settings_page(&self) -> Option<SubPage> {
        self.settings.page
    }

    /// The choices the General page keeps.
    pub fn settings_values(&self) -> &settings_io::Settings {
        &self.settings.values
    }

    /// The values read at start (or changed): they also steer the address bar's engine.
    pub fn set_settings_values(&mut self, values: settings_io::Settings) {
        self.address.engine = values.engine();
        self.settings.values = values;
    }

    pub fn set_default_browser(&mut self, is_default: Option<bool>) {
        self.settings.default_browser = is_default;
    }

    /// The weeks the engine is out of date, when it is past the threshold.
    pub fn set_engine_weeks(&mut self, weeks: Option<u32>) {
        self.settings.engine_weeks = weeks;
    }

    pub fn set_vault_settings(&mut self, shown: Option<VaultSettingsShown>) {
        if !matches!(shown, Some(VaultSettingsShown::Connected { .. })) {
            self.settings.confirm_disconnect = false;
        }
        self.settings.vault = shown;
    }

    pub fn set_packages(&mut self, shown: PackagesShown) {
        self.settings.packages = shown;
    }

    /// The package install sheet that is open, if any.
    pub fn package_install(&self) -> Option<&InstallShown> {
        self.settings.packages.install.as_ref()
    }

    /// The draft the email field is to be filled with, once.
    pub fn take_email_fill(&mut self) -> Option<String> {
        self.settings.email_fill.take()
    }

    /// The gear: opens the page on General (asking the window to read what it
    /// shows) or closes it.
    pub(crate) fn toggle_settings(&mut self) -> Vec<Effect> {
        if self.settings.page.is_some() {
            self.close_settings();
            return Vec::new();
        }
        self.show_sub(SubPage::General);
        vec![Effect::Settings]
    }

    pub fn close_settings(&mut self) -> bool {
        self.settings.confirm_disconnect = false;
        self.settings.email_invalid = false;
        self.settings.page.take().is_some()
    }

    /// A vertical wheel turn over the page.
    pub(crate) fn settings_wheel(&mut self, dy: f32) {
        self.settings.scroll.wheel(dy);
    }

    pub(crate) fn follow_settings(&mut self, cx: &mut TickCx<'_>) {
        if self.settings.page.is_some() {
            self.settings.scroll.follow(k_scroll(), cx);
        }
    }

    fn show_sub(&mut self, sub: SubPage) {
        if self.settings.page != Some(sub) {
            self.settings.scroll = ScrollState::new();
        }
        self.settings.page = Some(sub);
        self.settings.confirm_disconnect = false;
        self.settings.email_invalid = false;
        if sub == SubPage::Vault {
            if let Some(VaultSettingsShown::NotSetUp { email_draft }) = &self.settings.vault {
                if !email_draft.is_empty() {
                    self.settings.email_fill = Some(email_draft.clone());
                }
            }
        }
    }

    /// Esc with the install sheet open asks the parent to cancel it.
    pub(crate) fn escape_package(&self) -> Option<Vec<Effect>> {
        self.settings
            .packages
            .install
            .as_ref()
            .map(|_| vec![Effect::PackageCancel])
    }

    /// Drops the settings page once an effect moves to a tab or an address.
    pub(crate) fn leaving(&mut self, effects: Vec<Effect>) -> Vec<Effect> {
        if effects.iter().any(leaves) {
            self.close_settings();
        }
        effects
    }

    pub(crate) fn settings_event(&mut self, ev: &UiEvent) -> Option<Vec<Effect>> {
        self.settings.page?;
        match ev {
            UiEvent::FieldChanged(id) if *id == vault_page::FIELD_EMAIL => {
                self.settings.email_invalid = false;
                Some(Vec::new())
            }
            _ => None,
        }
    }

    pub(crate) fn settings_click(&mut self, key: Key) -> Option<Vec<Effect>> {
        if let Some(effects) = packages::click(self, key) {
            return Some(effects);
        }
        let sub = self.settings.page?;
        for (i, p) in SubPage::ALL.iter().enumerate() {
            if key == k_tab(i) {
                self.show_sub(*p);
                return Some(Vec::new());
            }
        }
        match sub {
            SubPage::General => general::click(self, key),
            SubPage::Vault => vault_page::click(self, key),
            SubPage::Packages => None,
            SubPage::Import => imports::click(key),
        }
    }

    /// The vault page's "Conectar": checks the address the field held.
    pub fn vault_connect(&mut self, email: &str) -> Vec<Effect> {
        let email = email.trim();
        if !vault_page::plausible_email(email) {
            self.settings.email_invalid = true;
            return Vec::new();
        }
        self.settings.email_invalid = false;
        vec![Effect::VaultConnect(email.to_owned())]
    }

    pub(crate) fn settings_menu(&mut self, action: &MenuAction) -> Option<Vec<Effect>> {
        match action {
            MenuAction::Engine(i) => {
                let engine = berilo_core::omnibox::ENGINES.get(*i)?;
                self.settings.values.engine = engine.keyword.to_owned();
                Some(self.values_changed())
            }
            MenuAction::Dns(dns) => {
                self.settings.values.dns = *dns;
                Some(self.values_changed())
            }
            MenuAction::LockAfter(minutes) => Some(vec![Effect::VaultLockAfter(*minutes)]),
            _ => None,
        }
    }

    fn values_changed(&mut self) -> Vec<Effect> {
        let values = self.settings.values.clone();
        self.address.engine = values.engine();
        vec![Effect::SettingsChanged(values)]
    }
}
