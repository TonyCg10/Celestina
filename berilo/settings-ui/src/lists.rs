//! The lists the file keeps (never-sleep sites, own engines, own filter lists and rules, sites whose cookie notices are left, sites without packages): their rows, and adding and removing.

use berilo_core::{omnibox::ENGINES, package::VAULT_SITES};
use berilo_settings::{ActionId, OwnEngine, Settings, TextRule, MAX_LIST};

/// One row of a list sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListRow {
    /// What removing it names.
    pub key: String,
    pub title: String,
    pub detail: String,
    pub removable: bool,
}

/// Whether the list of `action` lives in [`Settings`].
pub fn owned(action: ActionId) -> bool {
    matches!(
        action,
        ActionId::BarOrder
            | ActionId::NeverSleep
            | ActionId::Engines
            | ActionId::OwnLists
            | ActionId::OwnRules
            | ActionId::CookieSites
            | ActionId::PackageBlocked
    )
}

fn texts(settings: &Settings, action: ActionId) -> &[String] {
    match action {
        ActionId::NeverSleep => &settings.never_sleep,
        ActionId::OwnLists => &settings.own_lists,
        ActionId::OwnRules => &settings.own_rules,
        ActionId::CookieSites => &settings.cookie_sites,
        ActionId::PackageBlocked => &settings.package_blocked,
        _ => &[],
    }
}

fn texts_mut(settings: &mut Settings, action: ActionId) -> Option<(&mut Vec<String>, TextRule)> {
    match action {
        ActionId::NeverSleep => Some((&mut settings.never_sleep, TextRule::Site)),
        ActionId::OwnLists => Some((&mut settings.own_lists, TextRule::List)),
        ActionId::OwnRules => Some((&mut settings.own_rules, TextRule::FilterRule)),
        ActionId::CookieSites => Some((&mut settings.cookie_sites, TextRule::Site)),
        ActionId::PackageBlocked => Some((&mut settings.package_blocked, TextRule::Site)),
        _ => None,
    }
}

/// The rows of an [`owned`] list; `house` names the house engines.
pub fn rows(action: ActionId, settings: &Settings, house: &[(&str, &str)]) -> Vec<ListRow> {
    let row = |key: &str, title: &str, detail: &str, removable| ListRow {
        key: key.to_owned(),
        title: title.to_owned(),
        detail: detail.to_owned(),
        removable,
    };
    if action == ActionId::PackageBlocked {
        // The vault's own come first and cannot be taken out.
        return VAULT_SITES
            .iter()
            .map(|site| row(site, site, "", false))
            .chain(texts(settings, action).iter().map(|t| row(t, t, "", true)))
            .collect();
    }
    if action != ActionId::Engines {
        return texts(settings, action)
            .iter()
            .map(|t| row(t, t, "", true))
            .collect();
    }
    let house = ENGINES.iter().map(|e| {
        let name = house.iter().find(|(k, _)| *k == e.keyword);
        row(
            e.keyword,
            name.map_or(e.keyword, |(_, n)| n),
            e.keyword,
            false,
        )
    });
    let own = settings.own_engines.iter().map(|e| {
        row(
            &e.keyword,
            &e.name,
            &format!("{} \u{b7} {}", e.keyword, e.template),
            true,
        )
    });
    house.chain(own).collect()
}

/// The settings with what was typed added; `None` when it is refused.
pub fn add(action: ActionId, settings: &Settings, typed: &[String]) -> Option<Settings> {
    let mut next = settings.clone();
    if action == ActionId::Engines {
        let [keyword, name, template] = typed else {
            return None;
        };
        return next
            .add_engine(OwnEngine::new(keyword, name, template)?)
            .then_some(next);
    }
    let (list, rule) = texts_mut(&mut next, action)?;
    let text = rule.clean(typed.first()?)?;
    let refused = match action {
        ActionId::OwnRules => !berilo_blocker::lists::keeps(&text),
        ActionId::PackageBlocked => VAULT_SITES.contains(&text.as_str()),
        _ => false,
    };
    if refused || list.len() >= MAX_LIST || list.contains(&text) {
        return None;
    }
    list.push(text);
    Some(next)
}

/// The settings without the row `key`.
pub fn remove(action: ActionId, settings: &Settings, key: &str) -> Settings {
    let mut next = settings.clone();
    if action == ActionId::Engines {
        next.remove_engine(key);
    } else if let Some((list, _)) = texts_mut(&mut next, action) {
        list.retain(|t| t != key);
    }
    next
}
