//! Ajustes > General: search engine, tab sleep, the home page's sites, downloads, default browser and the engine-age notice.

use berilo_core::omnibox::ENGINES;
use celestina_app::{
    controls::{button, card, segment_key, segmented, select, ButtonKind},
    Key, ViewCx,
};
use celestina_paint::Role;
use celestina_ui::{view, View};

use super::{engine_label, group, info_row, menu_entry, pick_row};
use crate::{
    copy,
    settings_io::{Dns, DownloadsTo, SleepAfter},
    ui::{centred, glyph, Effect, MenuAction, Ui},
};

fn k_engine() -> Key {
    Key::named("settings-engine")
}
fn k_sleep() -> Key {
    Key::named("settings-sleep")
}
fn k_dns() -> Key {
    Key::named("settings-dns")
}
fn k_downloads_folder() -> Key {
    Key::named("settings-downloads-folder")
}
fn k_downloads_ask() -> Key {
    Key::named("settings-downloads-ask")
}
pub fn k_default_browser() -> Key {
    Key::named("settings-default-browser")
}

fn sleep_label(s: SleepAfter) -> &'static str {
    match s {
        SleepAfter::Min15 => copy::SLEEP_15_MIN,
        SleepAfter::Hour1 => copy::SLEEP_1_H,
        SleepAfter::Hours4 => copy::SLEEP_4_H,
        SleepAfter::Never => copy::SLEEP_NEVER,
    }
}

fn dns_label(dns: Dns) -> &'static str {
    match dns {
        Dns::Cloudflare => copy::DNS_CLOUDFLARE,
        Dns::Quad9 => copy::DNS_QUAD9,
        Dns::Mullvad => copy::DNS_MULLVAD,
        Dns::System => copy::DNS_SYSTEM,
    }
}

fn radio(on: bool) -> View {
    let mut disc = centred(view::row(Key::named("settings-radio")))
        .size(20.0, 20.0)
        .radius(10.0)
        .fill(if on { Role::Accent } else { Role::ControlFill });
    disc.style.justify_content = taffy::JustifyContent::CENTER;
    if on {
        disc = disc.child(
            view::row(Key::named("settings-radio-dot"))
                .size(8.0, 8.0)
                .radius(4.0)
                .fill(Role::AccentInk),
        );
    }
    disc
}

pub fn view(ui: &Ui, profile: &berilo_core::Profile, cx: &ViewCx<'_>) -> View {
    let values = &ui.settings.values;
    let search = info_row(
        "settings-search",
        Some("search"),
        copy::SET_SEARCH,
        None,
        Role::TextHi,
        vec![select(k_engine(), engine_label(&values.engine), true, cx)],
        cx,
    );
    let labels: Vec<&str> = SleepAfter::ALL.iter().map(|s| sleep_label(*s)).collect();
    let chosen = SleepAfter::ALL
        .iter()
        .position(|s| *s == values.sleep)
        .unwrap_or(1);
    let sleep = info_row(
        "settings-sleep-row",
        Some("moon"),
        copy::SET_SLEEP_AFTER,
        None,
        Role::TextHi,
        vec![segmented(k_sleep(), &labels, chosen, cx)],
        cx,
    );
    let home = info_row(
        "settings-home-row",
        Some("go-home"),
        copy::SET_HOME_SITES,
        Some(copy::SET_HOME_SITES_NOTE),
        Role::TextHi,
        vec![
            crate::ui::home::restore_button(profile, cx),
            crate::ui::home::sites_switch(profile, cx),
        ],
        cx,
    );
    let downloads = vec![
        pick_row(
            k_downloads_folder(),
            radio(values.downloads == DownloadsTo::Folder),
            copy::SET_DOWNLOADS_FOLDER,
            false,
            cx,
        ),
        pick_row(
            k_downloads_ask(),
            radio(values.downloads == DownloadsTo::Ask),
            copy::SET_DOWNLOADS_ASK,
            false,
            cx,
        ),
    ];
    let browser = match ui.settings.default_browser {
        Some(true) => info_row(
            "settings-default",
            Some("globe"),
            copy::SET_IS_DEFAULT,
            None,
            Role::TextHi,
            vec![glyph(
                Key::named("settings-default-ok"),
                "check",
                20.0,
                Role::Success,
            )],
            cx,
        ),
        _ => info_row(
            "settings-default",
            Some("globe"),
            copy::SET_DEFAULT_BROWSER,
            None,
            Role::TextHi,
            vec![button(
                k_default_browser(),
                copy::SET_MAKE_DEFAULT,
                ButtonKind::Normal,
                true,
                cx,
            )],
            cx,
        ),
    };
    let dns = info_row(
        "settings-dns-row",
        Some("lock"),
        copy::SET_DNS,
        Some(copy::SET_DNS_NOTE),
        Role::TextHi,
        vec![select(k_dns(), dns_label(values.dns), true, cx)],
        cx,
    );
    let mut page = view::col(Key::named("settings-general"))
        .gap(12.0)
        .child(group(
            "settings-group-search",
            copy::SET_SEARCH_GROUP,
            vec![search],
            cx,
        ))
        .child(group(
            "settings-group-tabs",
            copy::SET_TABS_GROUP,
            vec![sleep],
            cx,
        ))
        .child(group(
            "settings-group-home",
            copy::SET_HOME_GROUP,
            vec![home],
            cx,
        ))
        .child(group(
            "settings-group-downloads",
            copy::SET_DOWNLOADS_GROUP,
            downloads,
            cx,
        ))
        .child(group(
            "settings-group-browser",
            copy::SET_BROWSER_GROUP,
            vec![browser, dns],
            cx,
        ));
    if let Some(weeks) = ui.settings.engine_weeks {
        page = page.child(card(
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
    page
}

pub(super) fn click(ui: &mut Ui, key: Key) -> Option<Vec<Effect>> {
    if key == k_engine() {
        let chosen = ui.settings.values.engine.clone();
        let items = ENGINES
            .iter()
            .map(|e| menu_entry(engine_label(e.keyword), e.keyword == chosen))
            .collect();
        ui.menu = Some(
            (0..ENGINES.len())
                .map(|i| Some(MenuAction::Engine(i)))
                .collect(),
        );
        return Some(vec![Effect::Menu(k_engine(), items)]);
    }
    if key == k_dns() {
        let chosen = ui.settings.values.dns;
        let items = Dns::ALL
            .iter()
            .map(|dns| menu_entry(dns_label(*dns), *dns == chosen))
            .collect();
        ui.menu = Some(
            Dns::ALL
                .iter()
                .map(|dns| Some(MenuAction::Dns(*dns)))
                .collect(),
        );
        return Some(vec![Effect::Menu(k_dns(), items)]);
    }
    for (i, s) in SleepAfter::ALL.iter().enumerate() {
        if key == segment_key(&k_sleep(), i) {
            ui.settings.values.sleep = *s;
            return Some(ui.values_changed());
        }
    }
    if key == k_downloads_folder() || key == k_downloads_ask() {
        ui.settings.values.downloads = if key == k_downloads_ask() {
            DownloadsTo::Ask
        } else {
            DownloadsTo::Folder
        };
        return Some(ui.values_changed());
    }
    if key == k_default_browser() {
        return Some(vec![Effect::DefaultBrowser]);
    }
    None
}
