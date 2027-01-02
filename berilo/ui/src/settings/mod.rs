//! Ajustes in the window: the state around `berilo-settings-ui`'s page, the facts and cards the window adds to it, and its events as effects.

pub mod packages;

use berilo_core::{import::Browser, permissions::Kind};
use berilo_translate::Lang;
use celestina_app::{
    controls::{card, Label},
    FieldId, Key, ScrollState, TickCx, ViewCx,
};
use celestina_paint::Role;
use celestina_ui::{UiEvent, View};

use super::{
    address::{Search, Sources},
    window::page_margins,
    Effect, MenuAction, Ui,
};
use crate::{
    copy,
    prefs::{ActionId, DownloadFolder, LiveId, Section, Settings, ShortcutId},
    prefs_ui::{self, info_row, BlockerShown, Event, Extras, Facts, ListData, ListRow, Page},
    prompts::{SiteRow, What},
    web::{
        translate_card::{by_name, Slot},
        translate_rules,
        vault_page::group,
    },
};

pub use crate::web::vault_page::{self, OwnShown, VaultOff, VaultSettingsShown};
pub use packages::{AddedLine, InstallShown, PackageRow, PackagesShown, PermLine, UpdateShown};

/// What the settings page holds beside the profile.
#[derive(Debug)]
pub struct State {
    pub open: bool,
    pub(crate) page: Page,
    /// The section last seen, to notice a move.
    seen: Section,
    pub(crate) values: Settings,
    /// Field texts the window sets once their fields show.
    fills: Vec<(FieldId, String)>,
    /// `None` until the worker has read it (or when it could not).
    pub(crate) default_browser: Option<bool>,
    pub engine_weeks: Option<u32>,
    pub(crate) vault: Option<VaultSettingsShown>,
    /// The translation rules; `None` while no page can be translated.
    translation: Option<translate_rules::Shown>,
    /// The sites whose sign-ups bring up no offer to save them.
    vault_never: usize,
    /// The paginators remembered, over the profiles read.
    pagers_kept: usize,
    pub(crate) confirm_disconnect: bool,
    pub(crate) email_invalid: bool,
    pub(crate) email_fill: Option<String>,
    pub(crate) packages: PackagesShown,
    /// The install sheet's body, when it is taller than the sheet.
    install_scroll: ScrollState,
    data: prefs_ui::DataShown,
    blocker: BlockerShown,
    /// The profile's sites with a dark choice of their own.
    dark_sites: Vec<(String, crate::dark::SiteDark)>,
    /// The profile's stored permissions, and how many sites hold them.
    permission_sites: (Vec<ListRow>, usize),
}

impl Default for State {
    fn default() -> Self {
        Self {
            open: false,
            page: Page::new(),
            seen: Section::General,
            values: Settings::default(),
            fills: Vec::new(),
            default_browser: None,
            engine_weeks: None,
            vault: None,
            translation: None,
            vault_never: 0,
            pagers_kept: 0,
            confirm_disconnect: false,
            email_invalid: false,
            email_fill: None,
            packages: PackagesShown::default(),
            install_scroll: ScrollState::new(),
            data: prefs_ui::DataShown::default(),
            blocker: BlockerShown::default(),
            dark_sites: Vec::new(),
            permission_sites: (Vec::new(), 0),
        }
    }
}

fn permission_list(rows: &[ListRow]) -> ListData {
    ListData {
        action: ActionId::PermissionSites,
        rows: rows.to_vec(),
        extra: if rows.is_empty() {
            Vec::new()
        } else {
            vec![copy::FORGET_ALL]
        },
    }
}

fn permission_row(row: &SiteRow) -> ListRow {
    let what = match &row.what {
        What::Kind(Kind::Camera) => copy::PERM_CAMERA.to_owned(),
        What::Kind(Kind::Microphone) => copy::PERM_MICROPHONE.to_owned(),
        What::Kind(Kind::ClipboardRead) => copy::PERM_CLIPBOARD.to_owned(),
        What::Kind(_) => copy::PERM_NOTIFICATIONS.to_owned(),
        What::Protocol(scheme) => copy::protocol_links(scheme),
    };
    ListRow {
        key: row.key(),
        // An `http:` site shows its scheme: it is not the `https:` one.
        title: row
            .site
            .strip_prefix("https://")
            .unwrap_or(&row.site)
            .to_owned(),
        detail: copy::decision_line(&what, row.allowed),
        removable: true,
    }
}

/// What the page's rows say that the file does not.
fn facts(ui: &Ui, profile: Option<&berilo_core::Profile>) -> Facts {
    let values = &ui.settings.values;
    let mut facts = Facts {
        notes: vec![
            ("never_sleep", copy::sites_count(values.never_sleep.len())),
            ("cookie_sites", copy::sites_count(values.cookie_sites.len())),
            ("vault_never", copy::sites_count(ui.settings.vault_never)),
            ("forget_pagers", copy::pagers_count(ui.settings.pagers_kept)),
            (
                "permission_sites",
                copy::sites_count(ui.settings.permission_sites.1),
            ),
        ],
        live: vec![(
            LiveId::ProfilePackages,
            profile.is_none_or(|p| !p.settings.packages_off),
        )],
        lists: vec![
            copy::dark_list(&ui.settings.dark_sites),
            permission_list(&ui.settings.permission_sites.0),
        ],
        ..Facts::default()
    };
    prefs_ui::data_facts(
        &mut facts,
        &ui.settings.data,
        values,
        &copy::SETTINGS_TEXTS,
        &copy::DATA_WORDS,
    );
    prefs_ui::blocker_facts(
        &mut facts,
        &ui.settings.blocker,
        values,
        &copy::BLOCKER_WORDS,
    );
    let engines: Vec<&str> = berilo_core::omnibox::ENGINES
        .iter()
        .map(|e| e.keyword)
        .chain(values.own_engines.iter().map(|e| e.keyword.as_str()))
        .collect();
    facts
        .notes
        .push(("own_engines", copy::engines_count(&engines)));
    if values.download_folder == DownloadFolder::Other {
        facts
            .notes
            .push(("download_folder", values.download_dir.clone()));
    }
    if ui.settings.default_browser == Some(true) {
        facts
            .notes
            .push(("default_browser", copy::SET_IS_DEFAULT.to_owned()));
        facts.disabled.push("default_browser");
    }
    if profile.is_some_and(|p| p.settings.home_hidden.is_empty()) {
        facts.disabled.push("home_restore");
    }
    match &ui.settings.translation {
        None => facts.hidden.extend([
            "translate_offer",
            "translate_to",
            "translate_always",
            "translate_never",
        ]),
        Some(shown) if shown.always.is_empty() => {
            let (id, note) = ("translate_always", copy::RULES_NONE_NOTE.to_owned());
            facts.titles.push((id, copy::RULES_NONE));
            facts.notes.push((id, note));
        }
        Some(_) => {}
    }
    let kept = ui.settings.translation.as_ref();
    if let Some(size) = kept.and_then(translate_rules::kept_size) {
        let title = copy::kept_title(size);
        facts.groups.push((Section::General, MODELS, title));
    }
    if ui.settings.pagers_kept == 0 {
        facts.disabled.push("forget_pagers");
    }
    if ui.settings.vault_never == 0 {
        facts.disabled.push("vault_never");
    }
    facts
}

/// The cards of the general section that translation's own rows go in.
const ALWAYS: usize = 5;
const NEVER: usize = 6;
const MODELS: usize = 7;

/// The cards the window adds to the shown section.
fn extras(ui: &Ui, cx: &ViewCx<'_>) -> Extras {
    let mut extras = Extras::default();
    match ui.settings.page.section() {
        Section::General => {
            if let Some(shown) = &ui.settings.translation {
                let always = translate_rules::always(shown, cx).into_iter();
                let never = translate_rules::never(shown, cx).into_iter();
                extras.rows.extend(always.map(|row| (ALWAYS, row)));
                let kept = translate_rules::kept(shown, cx).into_iter();
                extras.rows.extend(kept.map(|row| (MODELS, row)));
                extras.rows.extend(never.map(|row| (NEVER, row)));
            }
        }
        Section::Vault => {
            // Group 1 is "Desbloqueo".
            extras
                .rows
                .extend(vault_page::own_row(ui.settings.vault.as_ref(), cx).map(|row| (1, row)));
            extras.cards.push(vault_page::view(
                &vault_page::Page {
                    vault: ui.settings.vault.as_ref(),
                    values: &ui.settings.values,
                    email_invalid: ui.settings.email_invalid,
                    confirm_disconnect: ui.settings.confirm_disconnect,
                },
                cx,
            ));
        }
        Section::Packages => {
            extras.head = Some(packages::head(cx));
            extras.cards.push(packages::view(ui, cx));
        }
        Section::Security => {
            if let Some(weeks) = ui.settings.engine_weeks {
                extras.cards.push(card(
                    Key::named("settings-group-engine"),
                    vec![info_row(
                        "settings-engine-old",
                        Some("circle-alert"),
                        &copy::engine_old(weeks),
                        None,
                        Role::Danger,
                        Vec::new(),
                        cx,
                    )],
                    cx,
                ));
            }
        }
        _ => {}
    }
    extras
}

/// The page, when it is open.
pub fn page(ui: &Ui, profile: &berilo_core::Profile, cx: &ViewCx<'_>) -> Option<View> {
    if !ui.settings.open {
        return None;
    }
    let (side, top, bottom) = page_margins(ui, cx.theme);
    let room = (
        (cx.size.0 - ui.sidebar_width() - 2.0 * side).max(0.0),
        (cx.size.1 - top - bottom).max(0.0),
    );
    Some(prefs_ui::view(
        &ui.settings.page,
        &ui.settings.values,
        &copy::SETTINGS_TEXTS,
        &facts(ui, Some(profile)),
        extras(ui, cx),
        room,
        cx,
    ))
}

/// The install sheet, or the page's dialog, drawn over the window by the modal layer.
pub fn modal(ui: &Ui, cx: &ViewCx<'_>) -> Option<View> {
    if let Some(install) = &ui.settings.packages.install {
        return Some(packages::install_sheet(
            install,
            &ui.settings.install_scroll,
            cx,
        ));
    }
    if !ui.settings.open {
        return None;
    }
    if let Some(dialog) = ui.rule_dialog() {
        return Some(translate_rules::dialog(dialog, cx));
    }
    prefs_ui::modal(
        &ui.settings.page,
        &ui.settings.values,
        &copy::SETTINGS_TEXTS,
        &facts(ui, None),
        cx,
    )
}

/// The name of the engine `keyword`.
pub(crate) fn engine_label<'a>(values: &'a Settings, keyword: &str) -> &'a str {
    let house = copy::SETTINGS_TEXTS
        .engines
        .iter()
        .find(|(k, _)| *k == keyword);
    match house {
        Some((_, name)) => name,
        None => values
            .own_engines
            .iter()
            .find(|e| e.keyword == keyword)
            .map_or(copy::ENGINE_DUCKDUCKGO, |e| e.name.as_str()),
    }
}

/// What the address bar searches with under `values`.
fn search_of(values: &Settings) -> Search {
    Search {
        sources: Sources {
            tabs: values.suggest_tabs,
            history: values.suggest_history,
            bookmarks: values.suggest_bookmarks,
            engine: values.remote_suggestions,
            total: values.suggest_count.number(),
        },
        keyword: values.engine.clone(),
        name: engine_label(values, &values.engine).to_owned(),
        template: values.engine_template().to_owned(),
        own: values
            .own_engines
            .iter()
            .map(|e| (e.keyword.clone(), e.template.clone()))
            .collect(),
    }
}

/// Whether `effect` leaves the settings page: another tab or address shows.
fn leaves(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Show(_) | Effect::Navigate(_) | Effect::OpenGlance(_) | Effect::OpenTab(_)
    )
}

impl Ui {
    /// The section shown, when the page is open.
    pub fn settings_page(&self) -> Option<Section> {
        self.settings.open.then(|| self.settings.page.section())
    }

    pub fn settings_values(&self) -> &Settings {
        &self.settings.values
    }

    /// The keys of an action now, as menus and tooltips name them.
    pub(crate) fn key_label(&self, id: ShortcutId) -> Option<String> {
        copy::KEY_NAMES.label(self.settings.values.combo(id))
    }

    /// `label` with the keys of `id`, when it has any.
    pub(crate) fn with_key(&self, label: Label, id: ShortcutId) -> Label {
        match self.key_label(id) {
            Some(keys) => label.key(keys),
            None => label,
        }
    }

    /// A key pressed while a combination is recorded; `None` when none is.
    pub fn record_key(&mut self, keysym: u32, held: [bool; 4]) -> Option<Vec<Effect>> {
        if !self.settings.open || self.settings.packages.install.is_some() {
            self.stop_recording();
            return None;
        }
        let [ctrl, shift, alt, logo] = held;
        let State { page, values, .. } = &mut self.settings;
        let events = page.record(keysym, (ctrl, shift, alt, logo), values)?;
        Some(self.page_events(events))
    }

    /// Ends a recording; `true` when the page changes.
    pub fn stop_recording(&mut self) -> bool {
        self.settings.page.stop_recording()
    }

    /// The values read at start (or changed): they also steer the address bar's engine.
    pub fn set_settings_values(&mut self, values: Settings) {
        self.address.search = search_of(&values);
        self.settings.values = values;
    }

    pub fn set_default_browser(&mut self, is_default: Option<bool>) {
        self.settings.default_browser = is_default;
    }

    /// The weeks the engine is out of date, when it is past the threshold.
    pub fn set_engine_weeks(&mut self, weeks: Option<u32>) {
        self.settings.engine_weeks = weeks;
    }

    /// What the page shows of translation; `None` hides its rows.
    pub fn set_translation(&mut self, shown: Option<translate_rules::Shown>) {
        self.settings.translation = shown;
    }

    fn rule_dialog(&self) -> Option<&translate_rules::Dialog> {
        self.settings.translation.as_ref()?.dialog.as_ref()
    }

    /// `true` when the page shows something else now.
    pub fn set_vault_never(&mut self, sites: usize) -> bool {
        std::mem::replace(&mut self.settings.vault_never, sites) != sites
    }

    /// `true` when the page shows something else now.
    pub fn set_pagers_kept(&mut self, pages: usize) -> bool {
        std::mem::replace(&mut self.settings.pagers_kept, pages) != pages
    }

    /// `true` when the page shows something else now.
    pub fn set_vault_settings(&mut self, shown: Option<VaultSettingsShown>) -> bool {
        if self.settings.vault == shown {
            return false;
        }
        // A question asked about one state never answers for another.
        self.settings.confirm_disconnect = false;
        self.settings.vault = shown;
        true
    }

    /// The sheet of the per-site dark choices, with what it lists now.
    pub fn open_dark_sites(&mut self, sites: Vec<(String, crate::dark::SiteDark)>) -> Vec<Effect> {
        self.settings.dark_sites = sites;
        let events = self.settings.page.open_list(ActionId::DarkSites);
        self.page_events(events)
    }

    pub fn set_dark_sites(&mut self, sites: Vec<(String, crate::dark::SiteDark)>) {
        self.settings.dark_sites = sites;
    }

    /// The sheet of the sites with stored permissions.
    pub fn open_permission_sites(&mut self, rows: &[SiteRow]) -> Vec<Effect> {
        self.set_permission_sites(rows);
        let events = self.settings.page.open_list(ActionId::PermissionSites);
        self.page_events(events)
    }

    pub fn set_permission_sites(&mut self, rows: &[SiteRow]) {
        let sites: std::collections::BTreeSet<&str> =
            rows.iter().map(|r| r.site.as_str()).collect();
        self.settings.permission_sites = (rows.iter().map(permission_row).collect(), sites.len());
    }

    /// What the data rows show that the file does not.
    pub fn data_shown(&mut self) -> &mut prefs_ui::DataShown {
        &mut self.settings.data
    }

    /// Opens the sheet of a data row.
    pub fn open_data(&mut self, action: ActionId) -> Vec<Effect> {
        let events = self.settings.page.open_list(action);
        self.page_events(events)
    }

    pub fn close_data(&mut self) {
        self.settings.page.escape();
    }

    /// The window changes every value at once, as if the person had.
    pub fn adopt_settings(&mut self, values: Settings) -> Vec<Effect> {
        self.page_events(vec![Event::Changed(Box::new(values))])
    }

    pub fn set_blocker(&mut self, shown: BlockerShown) {
        self.settings.blocker = shown;
    }

    /// The sheet of the sites without blocking.
    pub fn open_blocker_sites(&mut self) -> Vec<Effect> {
        let events = self.settings.page.open_list(ActionId::BlockerSites);
        self.page_events(events)
    }

    pub fn set_packages(&mut self, shown: PackagesShown) {
        if shown.install.is_none() {
            self.settings.install_scroll = ScrollState::new();
        }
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

    /// The field texts the page asked for since the last call.
    pub fn take_settings_fills(&mut self) -> Vec<(FieldId, String)> {
        std::mem::take(&mut self.settings.fills)
    }

    /// The gear: opens the page on General (asking the window to read what it
    /// shows) or closes it.
    pub(crate) fn toggle_settings(&mut self) -> Vec<Effect> {
        if self.settings.open {
            self.close_settings();
            return Vec::new();
        }
        self.settings.page = Page::new();
        self.settings.seen = Section::General;
        self.settings.open = true;
        self.settings.confirm_disconnect = false;
        self.settings.email_invalid = false;
        self.settings.fills.push((prefs_ui::SEARCH, String::new()));
        vec![Effect::Settings]
    }

    pub fn close_settings(&mut self) -> bool {
        self.settings.confirm_disconnect = false;
        self.settings.email_invalid = false;
        self.settings.page.leave();
        std::mem::take(&mut self.settings.open)
    }

    /// Cancels the page's dialog or sheet, if one is open.
    pub(crate) fn escape_settings_dialog(&mut self) -> bool {
        self.settings.open && self.settings.page.escape()
    }

    /// A vertical wheel turn over `key` on the page.
    pub(crate) fn settings_wheel(&mut self, key: Key, dy: f32) {
        if self.settings.packages.install.is_some() {
            self.settings.install_scroll.wheel(dy);
        } else {
            self.settings.page.wheel(key, dy);
        }
    }

    pub fn follow_settings(&mut self, cx: &mut TickCx<'_>) {
        self.web.gallery.follow(cx);
        if self.settings.open {
            self.settings.page.follow(cx);
            if self.settings.packages.install.is_some() {
                let scroll = &mut self.settings.install_scroll;
                scroll.follow(packages::k_install_scroll(), cx);
            }
        }
    }

    /// After the section changed: what arriving there needs.
    fn arrived(&mut self) {
        self.settings.confirm_disconnect = false;
        self.settings.email_invalid = false;
        if self.settings.page.section() == Section::Vault {
            if let Some(VaultSettingsShown::NotSetUp { email_draft }) = &self.settings.vault {
                if !email_draft.is_empty() {
                    self.settings.email_fill = Some(email_draft.clone());
                }
            }
        }
    }

    /// Esc with the install sheet open asks the parent to cancel it.
    /// The sheets drawn over it close before.
    pub fn escape_package(&self) -> Option<Vec<Effect>> {
        if !self.link.is_empty() || self.import.is_some() {
            return None;
        }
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

    pub(crate) fn settings_event(
        &mut self,
        ev: &UiEvent,
        profile: &berilo_core::Profile,
    ) -> Option<Vec<Effect>> {
        if !self.settings.open {
            return None;
        }
        match ev {
            UiEvent::FieldChanged(id) if *id == vault_page::FIELD_EMAIL => {
                self.settings.email_invalid = false;
                Some(Vec::new())
            }
            UiEvent::FieldChanged(id) => {
                let events = self.settings.page.field_changed(*id)?;
                Some(self.page_events(events))
            }
            UiEvent::Activate(key) => {
                let facts = facts(self, Some(profile));
                let events = self
                    .settings
                    .page
                    .activate(*key, &self.settings.values, &facts)?;
                Some(self.after_page(events))
            }
            _ => None,
        }
    }

    pub(crate) fn settings_click(
        &mut self,
        key: Key,
        profile: &berilo_core::Profile,
    ) -> Option<Vec<Effect>> {
        if let Some(effects) = packages::click(self, key) {
            return Some(effects);
        }
        if !self.settings.open {
            return None;
        }
        if self.settings.page.section() == Section::Vault && !self.settings.page.over() {
            if let Some(click) = vault_page::click(self.settings.vault.as_ref(), key) {
                return Some(self.vault_page_click(click));
            }
        }
        let facts = facts(self, Some(profile));
        let events = self
            .settings
            .page
            .click(key, &self.settings.values, &facts)?;
        Some(self.after_page(events))
    }

    fn after_page(&mut self, events: Vec<Event>) -> Vec<Effect> {
        let arrived = self.arrived_if_moved();
        let mut effects = self.page_events(events);
        if arrived && self.settings.page.section() == Section::Vault {
            effects.push(Effect::VaultAskOwn);
        }
        effects
    }

    /// `true` when the shown section changed.
    fn arrived_if_moved(&mut self) -> bool {
        let now = self.settings.page.section();
        let moved = std::mem::replace(&mut self.settings.seen, now) != now;
        if moved {
            self.arrived();
        }
        moved
    }

    /// The page's events as the window's effects.
    fn page_events(&mut self, events: Vec<Event>) -> Vec<Effect> {
        let mut out = Vec::new();
        for event in events {
            match event {
                Event::Changed(values) => {
                    self.set_settings_values((*values).clone());
                    out.push(Effect::SettingsChanged(values));
                }
                Event::Menu(anchor, id, mut items) => {
                    Page::labels(id, &mut items, &self.settings.values, &copy::SETTINGS_TEXTS);
                    self.menu = Some(
                        (0..items.len())
                            .map(|i| Some(MenuAction::Setting(id, i)))
                            .collect(),
                    );
                    out.push(Effect::Menu(anchor, items));
                }
                Event::Languages(anchor) => {
                    let now = self.settings.values.translate_to;
                    let mut all: Vec<Lang> = Lang::all().filter(|l| l.is_target()).collect();
                    by_name(&mut all);
                    out.extend(self.pick_language(anchor, Slot::Own, Some(now), &all));
                }
                Event::Fill(field, text) => self.settings.fills.push((field, text)),
                Event::Action(ActionId::DefaultBrowser) => out.push(Effect::DefaultBrowser),
                Event::Action(ActionId::ImportBrowsers) => {
                    out.push(Effect::ImportRun(vec![Browser::Zen, Browser::Floorp]));
                }
                other => out.push(Effect::SettingsAsk(Box::new(other))),
            }
        }
        out
    }

    pub(crate) fn settings_menu(&mut self, id: &str, index: usize) -> Vec<Effect> {
        let events = self.settings.page.pick(id, index, &self.settings.values);
        self.page_events(events)
    }

    /// The search field's text, as the window read it.
    pub fn settings_search(&mut self, text: &str) {
        self.settings.page.search(text);
    }

    /// The texts of the open dialog's or sheet's fields.
    pub fn settings_submit(&mut self, field: &dyn Fn(FieldId) -> Option<String>) -> Vec<Effect> {
        let events = self.settings.page.submit(field, &self.settings.values);
        self.page_events(events)
    }

    /// The text dialog of a row, for an option the window has no chooser for.
    pub fn settings_type(&mut self, id: &str) -> Vec<Effect> {
        let events = self.settings.page.type_text(id, &self.settings.values);
        self.page_events(events)
    }

    fn vault_page_click(&mut self, click: vault_page::Click) -> Vec<Effect> {
        use vault_page::Click;
        match click {
            Click::Nothing => Vec::new(),
            Click::Connect => vec![Effect::ReadVaultEmail],
            Click::LockNow => vec![Effect::VaultLockNow],
            Click::OwnSet => vec![Effect::VaultOwnSet],
            Click::OwnRemove => vec![Effect::VaultOwnRemove],
            Click::Reset => vec![Effect::VaultReset],
            Click::Disconnect => {
                // The first press asks, the second does it.
                let sure = std::mem::replace(&mut self.settings.confirm_disconnect, true);
                if !sure {
                    return Vec::new();
                }
                self.settings.confirm_disconnect = false;
                vec![Effect::VaultDisconnect]
            }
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
}
