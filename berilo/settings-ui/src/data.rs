//! The data rows' sheets: clearing history, the sites with cookies, what a copy being imported would change, and going back to the factory.

use berilo_settings::{ActionId, Setting, Settings, ShortcutId, Value, VideoKey, ALL};

use crate::{label_of, Facts, ListData, ListRow, Texts};

/// The key of the rows of a copy that lower a protection or send traffic to
/// an address of the copy: such a copy is never accepted with Enter.
pub(crate) const LOWERED: &str = "lowered";

/// What the window knows that the file does not.
#[derive(Clone, Debug, Default)]
pub struct DataShown {
    /// Each site with its cookies, once read.
    pub sites: Option<Vec<(String, u32)>>,
    /// The sheet of the copy being imported, from [`import_rows`].
    pub import: Vec<ListRow>,
}

/// The browser's copy for those rows.
pub struct DataWords {
    pub history_note: &'static str,
    pub export_note: &'static str,
    /// The last hour, today, seven days, everything.
    pub ranges: [&'static str; 4],
    pub bring: &'static str,
    pub reset: &'static str,
    /// What going back to the factory does and keeps.
    pub reset_explained: &'static str,
    pub sites: fn(usize) -> String,
    pub cookies: fn(u32) -> String,
    pub changes: fn(usize) -> String,
    pub unknown: fn(usize) -> String,
    /// New own rules, and how many of them let something through.
    pub rules: fn(usize, usize) -> String,
    /// Sites where packages would run again.
    pub unblocked: fn(usize) -> String,
}

fn row(key: &str, title: String, detail: String) -> ListRow {
    ListRow {
        key: key.to_owned(),
        title,
        detail,
        removable: false,
    }
}

/// The address of the search engine chosen, when it is one of the person's.
fn engine_address(settings: &Settings) -> Option<&str> {
    let own = settings.own_engines.iter();
    own.clone()
        .find(|e| e.keyword == settings.engine)
        .map(|e| e.template.as_str())
}

/// `<title>: <value>` of a row as `settings` hold it, with the typed text or
/// address it stands for.
fn named(setting: &Setting, settings: &Settings, texts: &Texts) -> String {
    let title = texts.of(setting.id).map_or(setting.id, |w| w.title);
    let what = match setting.value(settings) {
        Some(Value::Switch(on)) => (if on { texts.on } else { texts.off }).to_owned(),
        Some(value) => {
            let label = label_of(setting, &value, settings, texts);
            let typed = match &value {
                Value::Text(_, text) => Some(text.as_str()),
                Value::Engine(_) => engine_address(settings),
                _ => None,
            };
            typed.map_or_else(|| label.clone(), |typed| format!("{label}, {typed}"))
        }
        None => String::new(),
    };
    format!("{title}: {what}")
}

/// How many things differ between the two.
fn changes(now: &Settings, next: &Settings) -> usize {
    let rows = ALL.iter().filter(|s| s.value(now) != s.value(next)).count();
    let lists = [
        now.bar_order != next.bar_order,
        now.column_order != next.column_order,
        now.never_sleep != next.never_sleep,
        now.own_engines != next.own_engines,
        now.own_lists != next.own_lists,
        now.own_rules != next.own_rules,
        now.cookie_sites != next.cookie_sites,
        now.package_blocked != next.package_blocked,
    ];
    let keys = ShortcutId::ALL
        .into_iter()
        .filter(|id| now.combo(*id) != next.combo(*id))
        .count();
    let video = VideoKey::ALL
        .into_iter()
        .filter(|k| now.video_key(*k) != next.video_key(*k))
        .count();
    rows + lists.iter().filter(|differs| **differs).count() + keys + video
}

/// What taking `next` would delete: history past a shorter retention, and
/// cookies from the next exit on.
fn losses(now: &Settings, next: &Settings, texts: &Texts, words: &DataWords) -> Vec<ListRow> {
    let days = |s: &Settings| s.history.days().map_or(u32::MAX, |d| d);
    let mut out = Vec::new();
    for (id, lost, detail) in [
        ("history", days(next) < days(now), words.history_note),
        (
            "on_exit",
            next.on_exit != now.on_exit && next.on_exit == berilo_settings::OnExit::Clear,
            "",
        ),
    ] {
        if let Some(setting) = berilo_settings::setting(id).filter(|_| lost) {
            out.push(row(id, named(setting, next, texts), detail.to_owned()));
        }
    }
    out
}

/// The sheet before a copy is taken: how much changes, every protection it
/// would lower by name with its risk, every address it would bring into use
/// (DNS, proxy, search engines, filter lists), the rules it adds, and what it
/// would delete.
pub fn import_rows(
    now: &Settings,
    next: &Settings,
    unknown: usize,
    texts: &Texts,
    words: &DataWords,
) -> Vec<ListRow> {
    let detail = if unknown > 0 {
        (words.unknown)(unknown)
    } else {
        String::new()
    };
    let mut out = vec![row("", (words.changes)(changes(now, next)), detail)];
    for setting in ALL {
        let Some(value) = setting.value(next) else {
            continue;
        };
        let same = setting.value(now).as_ref() == Some(&value);
        let steers = match &value {
            Value::Text(..) => !same,
            Value::Engine(_) => {
                let address = engine_address(next);
                address.is_some() && address != engine_address(now)
            }
            _ => false,
        };
        if !steers && (same || !setting.lowers(&value)) {
            continue;
        }
        let at = Setting::index(&value);
        let risk = texts
            .of(setting.id)
            .and_then(|w| w.risks.iter().find(|(o, _)| *o == at))
            .map_or("", |(_, risk)| *risk);
        out.push(row(LOWERED, named(setting, next, texts), risk.to_owned()));
    }
    out.extend(steering(now, next, texts, words));
    out.extend(losses(now, next, texts, words));
    out
}

/// What the lists of `next` add that contacts an address or lets something
/// through: lists, engines, rules, and sites packages come back to.
fn steering(now: &Settings, next: &Settings, texts: &Texts, words: &DataWords) -> Vec<ListRow> {
    let title = |id: &str| texts.of(id).map_or("", |w| w.title);
    let lowered = |line: String| row(LOWERED, line, String::new());
    let mut out = Vec::new();
    for list in next.own_lists.iter().filter(|l| !now.own_lists.contains(l)) {
        out.push(lowered(format!("{}: {list}", title("own_lists"))));
    }
    // The chosen one has its row already.
    let engines = next.own_engines.iter();
    for engine in engines.filter(|e| !now.own_engines.contains(e) && e.keyword != next.engine) {
        out.push(lowered(format!("{}: {}", engine.name, engine.template)));
    }
    let rules = next.own_rules.iter().filter(|r| !now.own_rules.contains(r));
    let (new, passing) = rules.fold((0, 0), |(new, passing), rule| {
        (new + 1, passing + usize::from(lets_through(rule)))
    });
    if new > 0 {
        out.push(lowered((words.rules)(new, passing)));
    }
    let back = now.package_blocked.iter();
    let back = back.filter(|s| !next.package_blocked.contains(s)).count();
    if back > 0 {
        out.push(lowered((words.unblocked)(back)));
    }
    out
}

/// Whether a filter rule is an exception, of the network or of a page, or
/// cancels another rule.
fn lets_through(rule: &str) -> bool {
    rule.starts_with("@@") || rule.contains("#@") || rule.contains("badfilter")
}

/// Adds the rows' notes and sheets to `facts`.
pub fn data_facts(
    facts: &mut Facts,
    shown: &DataShown,
    values: &Settings,
    texts: &Texts,
    words: &DataWords,
) {
    facts.notes.extend([
        ("history", words.history_note.to_owned()),
        ("export", words.export_note.to_owned()),
    ]);
    if let Some(sites) = &shown.sites {
        facts.notes.push(("site_data", (words.sites)(sites.len())));
    }
    let sites = shown.sites.iter().flatten().map(|(site, cookies)| ListRow {
        key: site.clone(),
        title: site.clone(),
        detail: (words.cookies)(*cookies),
        removable: true,
    });
    let mut reset = vec![row("", words.reset_explained.to_owned(), String::new())];
    reset.extend(losses(values, &Settings::default(), texts, words));
    for (action, rows, extra) in [
        (ActionId::ClearHistory, Vec::new(), words.ranges.to_vec()),
        (ActionId::SiteData, sites.collect(), Vec::new()),
        (ActionId::Import, shown.import.clone(), vec![words.bring]),
        (ActionId::FactoryReset, reset, vec![words.reset]),
    ] {
        facts.lists.push(ListData {
            action,
            rows,
            extra,
        });
    }
}
