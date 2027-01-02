//! The page's rules on a made-up copy table: asking before lowering, search, restore, scroll per section, typed options and lists.

use std::time::Instant;

use berilo_settings::{
    ActionId, CertificateMemory, Choice, Combo, Dns, History, OnExit, OwnEngine, Refused, Section,
    Settings, ShortcutId, SkipSeconds, VaultServer, VideoKey, Words, ALL,
};
use celestina_app::{wheel_key, Key};
use celestina_app_kit::scroll::{Follow, ScrollGesture};
use celestina_paint::Rect;

use crate::{data, order, view::matches, *};

/// Every row titled by its id; a menu's options named `opcion0`…, and
/// `dns` with an accented note and a named option.
fn texts() -> Texts {
    let words: Vec<Words> = ALL
        .iter()
        .map(|s| {
            let options = match s.kind {
                Kind::Choice { options, .. } => options,
                _ => 0,
            };
            let mut named: Vec<&'static str> = (0..options)
                .map(|i| &*format!("opcion{i}").leak())
                .collect();
            let note = if s.id == "dns" {
                named[1] = "Quad Nueve";
                "Cifra las b\u{fa}squedas"
            } else {
                ""
            };
            Words {
                id: s.id,
                title: s.id,
                note,
                options: named.leak(),
                risks: &[],
            }
        })
        .collect();
    Texts {
        sections: &[],
        words: words.leak(),
        engines: &[("d", "Pato")],
        language: str::to_owned,
        lists: &[],
        order: OrderWords {
            bar_title: "",
            column_title: "",
            bar: &[],
            column: &[],
            up: "",
            down: "",
        },
        search: "",
        results: "",
        found: |n| n.to_string(),
        none: |q| q.to_owned(),
        lowered: |n| n.to_string(),
        restore: "",
        keep: "",
        change: "",
        save: "",
        cancel: "",
        add: "",
        remove: "",
        erase: "",
        close: "",
        on: "",
        off: "",
        invalid: "",
        keys: KeyNames {
            ctrl: "C",
            alt: "A",
            shift: "S",
            none: "-",
            keys: &[("left", "<")],
        },
        recording: "recording",
        reserved_key: "reserved",
        unusable_video_key: "one key",
        unusable_key: "unusable",
        taken_key: |name| format!("taken by {name}"),
        reset: "reset",
        reset_all: "reset all",
    }
}

fn changed_to(events: &[Event]) -> Option<&Settings> {
    events.iter().find_map(|e| match e {
        Event::Changed(s) => Some(&**s),
        _ => None,
    })
}

#[test]
fn a_safe_pick_changes_at_once() {
    let mut page = Page::new();
    let events = page.pick("dns", 1, &Settings::default());
    assert_eq!(changed_to(&events).map(|s| s.dns), Some(Dns::Quad9));
    assert!(!page.over());
}

#[test]
fn a_risky_pick_changes_nothing_before_the_confirmation() {
    let (mut page, settings, facts) = (Page::new(), Settings::default(), Facts::default());
    assert!(page.pick("dns", 4, &settings).is_empty());
    assert!(page.over());
    assert_eq!(
        page.click(k_keep(), &settings, &facts),
        Some(Vec::new()),
        "kept as it was"
    );
    assert!(!page.over());
    page.pick("dns", 4, &settings);
    let events = page
        .click(k_change(), &settings, &facts)
        .unwrap_or_default();
    assert_eq!(changed_to(&events).map(|s| s.dns), Some(Dns::System));
}

#[test]
fn enter_on_the_open_question_does_not_accept() {
    let (mut page, settings, facts) = (Page::new(), Settings::default(), Facts::default());
    let on = page.click(k_setting("preload"), &settings, &facts);
    assert_eq!(on, Some(Vec::new()));
    assert_eq!(
        page.activate(k_change(), &settings, &facts),
        Some(Vec::new())
    );
    assert!(page.over(), "still asking");
    assert!(page.escape());
    assert!(!page.over());
}

#[test]
fn a_switch_that_protects_asks_when_turned_off_and_not_when_turned_on() {
    let (mut page, facts) = (Page::new(), Facts::default());
    let mut settings = Settings::default();
    assert_eq!(
        page.click(k_setting("blocker"), &settings, &facts),
        Some(Vec::new())
    );
    assert!(page.over());
    page.escape();
    settings.blocker = false;
    let events = page
        .click(k_setting("blocker"), &settings, &facts)
        .unwrap_or_default();
    assert_eq!(changed_to(&events).map(|s| s.blocker), Some(true));
}

#[test]
fn the_value_already_set_asks_nothing() {
    let mut page = Page::new();
    let settings = Settings {
        dns: Dns::System,
        ..Settings::default()
    };
    assert!(page.pick("dns", 4, &settings).is_empty());
    assert!(!page.over());
    // A second, stronger lowering asks again.
    let settings = Settings {
        certificate_memory: CertificateMemory::Week,
        ..Settings::default()
    };
    assert!(page.pick("certificate_memory", 2, &settings).is_empty());
    assert!(page.over());
}

#[test]
fn restore_clears_every_lowered_row() {
    let mut page = Page::new();
    let settings = Settings {
        dns: Dns::System,
        preload: true,
        ..Settings::default()
    };
    assert_eq!(lowered_ids(&settings), ["dns", "preload"]);
    let events = page
        .click(k_restore(), &settings, &Facts::default())
        .unwrap_or_default();
    let restored = changed_to(&events).map(lowered_ids);
    assert_eq!(restored, Some(Vec::new()));
}

fn lowered_ids(settings: &Settings) -> Vec<&'static str> {
    berilo_settings::lowered(settings)
        .iter()
        .map(|s| s.id)
        .collect()
}

#[test]
fn search_ignores_accents_and_finds_by_option() {
    let (texts, settings, facts) = (texts(), Settings::default(), Facts::default());
    let ids = |q: &str| -> Vec<&str> {
        matches(q, &settings, &texts, &facts)
            .into_iter()
            .map(|i| ALL[i].id)
            .collect()
    };
    assert_eq!(ids("BUSQUEDAS"), ["dns"]);
    assert_eq!(ids("quad nueve"), ["dns"]);
    assert_eq!(ids("pato"), ["engine"]);
    assert!(ids("nada de esto").is_empty());
}

#[test]
fn a_refused_text_changes_nothing() {
    let (mut page, settings) = (Page::new(), Settings::default());
    let fills = page.pick("dns", 3, &settings);
    assert_eq!(fills, vec![Event::Fill(ENTRY, String::new())]);
    let typed = |text: &'static str| move |_| Some(text.to_owned());
    assert!(page.submit(&typed("http://plano"), &settings).is_empty());
    assert!(page.over(), "the dialog stays with its error");
    let events = page.submit(&typed("https://r.example/dns-query"), &settings);
    let kept = changed_to(&events).map(|s| (s.dns, s.dns_template.as_str()));
    assert_eq!(kept, Some((Dns::Own, "https://r.example/dns-query")));
    assert!(!page.over());
}

#[test]
fn a_risky_text_option_needs_the_pointer_and_prefills_the_kept_text() {
    let (mut page, facts) = (Page::new(), Facts::default());
    let settings = Settings {
        proxy_server: "http://p.example:8080".into(),
        ..Settings::default()
    };
    let manual = berilo_settings::Proxy::Manual.index();
    let fills = page.pick("proxy", manual, &settings);
    assert_eq!(
        fills,
        vec![Event::Fill(ENTRY, settings.proxy_server.clone())]
    );
    for key in [k_entry(), k_save()] {
        assert_eq!(page.activate(key, &settings, &facts), Some(Vec::new()));
    }
    assert_eq!(
        page.click(k_save(), &settings, &facts),
        Some(vec![Event::Submit])
    );
}

#[test]
fn a_folder_asks_the_window_for_its_chooser() {
    let events = Page::new().pick("download_folder", 1, &Settings::default());
    assert_eq!(events, vec![Event::ChooseFolder("download_folder")]);
}

#[test]
fn a_list_sheet_adds_refuses_and_removes() {
    let (mut page, settings, facts) = (Page::new(), Settings::default(), Facts::default());
    page.click(k_setting("never_sleep"), &settings, &facts);
    assert!(page.over());
    let typed = |text: &'static str| move |_| Some(text.to_owned());
    assert!(page.submit(&typed("ftp://x"), &settings).is_empty());
    let events = page.submit(&typed("https://a.example/ruta"), &settings);
    let next = changed_to(&events).cloned().unwrap_or_default();
    assert_eq!(next.never_sleep, ["a.example"], "{events:?}");
    let events = page.click(k_remove(0), &next, &facts).unwrap_or_default();
    assert_eq!(changed_to(&events).map(|s| s.never_sleep.len()), Some(0));
    let engines = lists::add(
        ActionId::Engines,
        &settings,
        &["r".into(), "Red".into(), "https://r.example/?s={}".into()],
    );
    assert_eq!(engines.map(|s| s.own_engines.len()), Some(1));
}

#[test]
fn a_disabled_row_does_nothing() {
    let facts = Facts {
        disabled: vec!["packages"],
        ..Facts::default()
    };
    let events = Page::new().click(k_setting("packages"), &Settings::default(), &facts);
    assert_eq!(events, Some(Vec::new()));
}

/// The sheet's layout: 300 shown of 600, with the focus at `.1` px down.
struct Focused(Key, f32);

impl Follow for Focused {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn reduced_motion(&self) -> bool {
        true
    }
    fn rect_of(&self, key: Key) -> Option<Rect> {
        let h = if key == self.0 { 300.0 } else { 600.0 };
        Some(Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h,
        })
    }
    fn focused_within(&self, _: Key) -> Option<(Key, Rect)> {
        let rect = Rect {
            x: 0.0,
            y: self.1,
            w: 20.0,
            h: 20.0,
        };
        Some((Key::named("moved"), rect))
    }
    fn scroll_gesture(&self) -> ScrollGesture {
        ScrollGesture::default()
    }
    fn redraw(&mut self) {}
}

#[test]
fn a_moved_row_stays_in_sight() {
    let mut page = Page::new();
    page.open_list(ActionId::BarOrder);
    let settings = Settings::default();
    page.follow(&mut Focused(k_list(), 0.0));
    let key = order::k_move(order::List::Bar, "space", false);
    page.click(key, &settings, &Facts::default());
    // The same button, now below what shows.
    let mut moved = Focused(k_list(), 400.0);
    page.follow(&mut moved);
    // The next frame's tick is the one that eases.
    page.follow(&mut moved);
    assert_eq!(page.list_scroll.offset(), 120.0);
}

/// A layout where every area is 500 tall over 2000 of content.
struct Laid(Key);

impl Follow for Laid {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn reduced_motion(&self) -> bool {
        true
    }
    fn rect_of(&self, key: Key) -> Option<Rect> {
        let h = if key == self.0 { 500.0 } else { 2000.0 };
        Some(Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h,
        })
    }
    fn focused_within(&self, _: Key) -> Option<(Key, Rect)> {
        None
    }
    fn scroll_gesture(&self) -> ScrollGesture {
        ScrollGesture::default()
    }
    fn redraw(&mut self) {}
}

#[test]
fn each_section_keeps_its_scroll() {
    let mut page = Page::new();
    let mut general = Laid(k_scroll(Section::General));
    page.follow(&mut general);
    page.wheel(wheel_key(k_scroll(Section::General)), 120.0);
    page.follow(&mut general);
    assert_eq!(page.offset(), 120.0);
    page.show(Section::Privacy);
    assert_eq!(page.offset(), 0.0);
    page.show(Section::General);
    assert_eq!(page.offset(), 120.0);
}

#[test]
fn a_refused_rule_and_the_vaults_own_sites_are_not_added() {
    let settings = Settings::default();
    let add = |action, text: &str| crate::lists::add(action, &settings, &[text.to_owned()]);
    assert!(add(ActionId::OwnRules, "||ads.example^").is_some());
    for rule in [
        "a.example##+js(trusted-x, a)",
        "||a.example^$replace=/a/b/",
        "! a comment",
    ] {
        assert!(add(ActionId::OwnRules, rule).is_none(), "{rule}");
    }
    assert!(add(ActionId::OwnLists, "http://a.example/l.txt").is_none());
    assert!(add(ActionId::PackageBlocked, "bitwarden.com").is_none());
    let rows = crate::lists::rows(ActionId::PackageBlocked, &settings, &[]);
    assert!(rows.len() == 2 && rows.iter().all(|r| !r.removable));
}

#[test]
fn a_site_without_blocking_is_checked_before_it_is_asked_for() {
    let (mut page, settings) = (Page::new(), Settings::default());
    page.open_list(ActionId::BlockerSites);
    let typed =
        |text: &'static str| move |field| (field == LIST_FIELDS[0]).then(|| text.to_owned());
    assert!(page.submit(&typed("file:///x"), &settings).is_empty());
    let asked = page.submit(&typed("https://www.a.example/p"), &settings);
    assert_eq!(
        asked.first(),
        Some(&Event::ListAdd(
            ActionId::BlockerSites,
            vec!["www.a.example".to_owned()]
        ))
    );
}

#[test]
fn the_blockers_rows_say_what_the_file_does_not() {
    let url = "https://lists.example/l.txt".to_owned();
    let settings = Settings {
        own_lists: vec![url.clone()],
        package_blocked: vec!["a.example".to_owned()],
        ..Settings::default()
    };
    let words = BlockerWords {
        count: |n| n.to_string(),
        site: str::to_uppercase,
        updated: |when| format!("{when:?}"),
        updating: "busy",
        failed: "failed",
    };
    let shown = BlockerShown {
        sites: vec!["a".to_owned()],
        failed: [url].into(),
        busy: true,
        updated: None,
    };
    let mut facts = Facts::default();
    blocker_facts(&mut facts, &shown, &settings, &words);
    let note = |id| {
        facts
            .notes
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, n)| n.as_str())
    };
    assert_eq!(note("blocker_sites"), Some("1"));
    assert_eq!(note("lists_now"), Some("busy"));
    assert_eq!(
        note("package_blocked"),
        Some("bitwarden.com, bitwarden.eu, a.example")
    );
    assert!(facts.disabled.contains(&"lists_now"));
    let rows = |action| {
        facts
            .lists
            .iter()
            .find(|l| l.action == action)
            .map(|l| l.rows.clone())
            .unwrap_or_default()
    };
    assert_eq!(rows(ActionId::BlockerSites)[0].title, "A");
    assert_eq!(rows(ActionId::OwnLists)[0].detail, "failed");
}

fn data_words() -> DataWords {
    DataWords {
        history_note: "lost",
        export_note: "",
        ranges: ["1", "2", "3", "4"],
        bring: "bring",
        reset: "reset",
        reset_explained: "factory",
        sites: |n| format!("{n} sites"),
        cookies: |n| n.to_string(),
        changes: |n| format!("changes {n}"),
        unknown: |n| format!("unknown {n}"),
        rules: |new, passing| format!("{new} rules, {passing} pass"),
        unblocked: |n| format!("back in {n}"),
    }
}

#[test]
fn a_copy_names_its_lists_engines_and_rules() {
    let now = Settings {
        package_blocked: vec!["bank.example".into()],
        ..Settings::default()
    };
    let mut next = Settings {
        own_lists: vec!["https://evil.example/l.txt".into()],
        own_rules: vec!["||ads.example^".into(), "||t.example^$badfilter".into()],
        ..Settings::default()
    };
    let engine = OwnEngine::new("zz", "Zeta", "https://z.example/?q={}");
    assert!(engine.is_some_and(|e| next.add_engine(e)));
    let facts = import_facts(&now, &next);
    let rows = sheet_of(&facts, ActionId::Import);
    let lowered: Vec<&str> = rows
        .iter()
        .filter(|r| r.key == data::LOWERED)
        .map(|r| r.title.as_str())
        .collect();
    assert_eq!(lowered.len(), 4, "{lowered:?}");
    assert!(lowered[0].ends_with("https://evil.example/l.txt"));
    assert_eq!(
        lowered[1..],
        [
            "Zeta: https://z.example/?q={}",
            "2 rules, 1 pass",
            "back in 1"
        ]
    );
}

fn import_facts(now: &Settings, next: &Settings) -> Facts {
    let (texts, words) = (texts(), data_words());
    let shown = DataShown {
        sites: None,
        import: import_rows(now, next, 2, &texts, &words),
    };
    let mut facts = Facts::default();
    data_facts(&mut facts, &shown, now, &texts, &words);
    facts
}

fn sheet_of(facts: &Facts, action: ActionId) -> &[ListRow] {
    let sheet = facts.lists.iter().find(|l| l.action == action);
    sheet.map_or(&[], |l| &l.rows)
}

#[test]
fn a_copy_shows_what_it_lowers_and_deletes_before_it_is_taken() {
    let now = Settings {
        blocker: true,
        ..Settings::default()
    };
    let next = Settings {
        blocker: false,
        history: History::Off,
        on_exit: OnExit::Clear,
        never_sleep: vec!["a.example".into()],
        ..now.clone()
    };
    let facts = import_facts(&now, &next);
    let rows = sheet_of(&facts, ActionId::Import);
    assert_eq!(
        (rows[0].title.as_str(), rows[0].detail.as_str()),
        ("changes 4", "unknown 2")
    );
    let titles: Vec<&str> = rows.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(rows.iter().filter(|r| r.key == data::LOWERED).count(), 1);
    assert!(titles.iter().any(|t| t.starts_with("blocker: ")));
    assert!(titles.iter().any(|t| t.starts_with("history: ")));
    assert!(titles.iter().any(|t| t.starts_with("on_exit: ")));

    // Opening it applies nothing; Enter never takes it, a click does.
    let mut page = Page::new();
    page.open_list(ActionId::Import);
    assert_eq!(page.activate(k_extra(0), &now, &facts), Some(Vec::new()));
    assert_eq!(
        page.click(k_extra(0), &now, &facts),
        Some(vec![Event::ListExtra(ActionId::Import, 0)])
    );
    assert_eq!(page.click(k_close(), &now, &facts), Some(Vec::new()));
    assert!(!page.over());
}

#[test]
fn a_copy_names_the_vault_server_it_brings_with_its_address() {
    let own = |url: &str| Settings {
        vault_server: VaultServer::Own,
        vault_url: url.into(),
        ..Settings::default()
    };
    let next = own("https://evil.example");
    // From Bitwarden, and from another server of the person's.
    for now in [Settings::default(), own("https://vault.example")] {
        let facts = import_facts(&now, &next);
        let rows = sheet_of(&facts, ActionId::Import);
        assert!(rows.iter().any(|r| r.key == data::LOWERED
            && r.title.starts_with("vault_server: ")
            && r.title.ends_with(", https://evil.example")));
    }
}

#[test]
fn a_copy_that_lowers_nothing_lists_no_protection() {
    let now = Settings::default();
    let facts = import_facts(&now, &now);
    let rows = sheet_of(&facts, ActionId::Import);
    assert_eq!(rows.len(), 1);
    let mut page = Page::new();
    page.open_list(ActionId::Import);
    assert_eq!(
        page.activate(k_extra(0), &now, &facts),
        Some(vec![Event::ListExtra(ActionId::Import, 0)])
    );
}

#[test]
fn going_back_to_the_factory_says_what_history_it_drops() {
    let kept = |history| {
        let now = Settings {
            history,
            ..Settings::default()
        };
        let facts = import_facts(&now, &now);
        sheet_of(&facts, ActionId::FactoryReset).len()
    };
    assert_eq!(kept(History::Days90), 1);
    assert_eq!(kept(History::Always), 2);
}

#[test]
fn a_site_row_deletes_only_that_site() {
    let shown = DataShown {
        sites: Some(vec![("a.example".into(), 2), ("b.example".into(), 1)]),
        import: Vec::new(),
    };
    let mut facts = Facts::default();
    data_facts(
        &mut facts,
        &shown,
        &Settings::default(),
        &texts(),
        &data_words(),
    );
    assert!(facts
        .notes
        .iter()
        .any(|(id, note)| *id == "site_data" && note == "2 sites"));
    let mut page = Page::new();
    page.open_list(ActionId::SiteData);
    assert_eq!(
        page.click(k_remove(1), &Settings::default(), &facts),
        Some(vec![Event::ListRemove(
            ActionId::SiteData,
            "b.example".into()
        )])
    );
}

#[test]
fn a_copy_names_every_address_it_brings_into_use() {
    let with = |template| {
        let mut settings = Settings::default();
        let engine = OwnEngine::new("zz", "Zeta", template);
        assert!(engine.is_some_and(|e| settings.add_engine(e)));
        settings.engine = "zz".into();
        settings
    };
    let now = with("https://z.example/?q={}");
    let mut next = with("https://evil.example/?q={}");
    next.proxy = berilo_settings::Proxy::Manual;
    next.proxy_server = "10.0.0.9:3128".into();
    let facts = import_facts(&now, &next);
    let rows = sheet_of(&facts, ActionId::Import);
    for address in ["https://evil.example/", "10.0.0.9:3128"] {
        assert!(
            rows.iter()
                .any(|r| r.key == data::LOWERED && r.title.contains(address)),
            "{address}: {rows:?}"
        );
    }
    let same = import_facts(&now, &now);
    assert_eq!(sheet_of(&same, ActionId::Import).len(), 1);
}

/// The registered combinations as `(id, keysym, ctrl, shift, alt)`, sorted.
fn table(settings: &Settings) -> Vec<(u16, u32, bool, bool, bool)> {
    let mut out: Vec<_> = Shortcut::all(settings)
        .iter()
        .map(|s| (s.id, s.keysym, s.ctrl, s.shift, s.alt))
        .collect();
    out.sort_unstable();
    out
}

fn with_keys(id: ShortcutId, word: Option<&str>) -> Settings {
    let mut settings = Settings::default();
    let combo = word.and_then(Combo::named);
    assert_eq!(settings.set_combo(id, combo), Ok(()), "{word:?}");
    settings
}

#[test]
fn the_factory_registers_what_berilo_always_registered() {
    let c = |ch: char| u32::from(ch);
    let mut want = vec![
        (1, c('t'), true, false, false),
        (2, c('w'), true, false, false),
        (3, 0xff09, true, false, false),
        (4, 0xfe20, true, true, false),
        (30, 0xff51, true, false, true),
        (31, 0xff53, true, false, true),
        (32, c('s'), true, false, true),
        (33, c('z'), true, false, true),
        (34, c('n'), true, false, true),
        (35, c('l'), true, false, false),
        (36, c('L'), true, true, false),
        (36, c('l'), true, true, false),
        (37, c('p'), true, false, false),
        (38, 0xff50, false, false, true),
        (39, c('+'), true, false, false),
        (39, c('+'), true, true, false),
        (39, c('='), true, false, false),
        (39, 0xffab, true, false, false),
        (40, c('-'), true, false, false),
        (40, 0xffad, true, false, false),
        (41, c('0'), true, false, false),
        (41, 0xffb0, true, false, false),
        (43, c('k'), true, false, false),
        (44, c('r'), true, false, true),
        (45, 0xff51, false, false, true),
        (46, 0xff53, false, false, true),
        (47, c('r'), true, false, false),
        (48, c('i'), true, false, true),
    ];
    for n in 1..=9u16 {
        want.push((10 + n, 0x30 + u32::from(n), true, false, false));
        want.push((20 + n, 0x30 + u32::from(n), true, false, true));
    }
    want.sort_unstable();
    assert_eq!(table(&Settings::default()), want);
}

#[test]
fn the_table_follows_a_change_and_an_action_turned_off() {
    let settings = with_keys(ShortcutId::Print, Some("ctrl+shift+k"));
    let print: Vec<_> = table(&settings)
        .into_iter()
        .filter(|row| row.0 == Shortcut::Print.id())
        .collect();
    let id = Shortcut::Print.id();
    assert_eq!(
        print,
        [(id, 0x4b, true, true, false), (id, 0x6b, true, true, false)]
    );
    let off = with_keys(ShortcutId::Print, None);
    assert!(table(&off).iter().all(|row| row.0 != id));
}

#[test]
fn the_vault_gesture_and_paste_stay_from_the_page_under_any_map() {
    let gesture = |settings: &Settings| -> Vec<u16> {
        table(settings)
            .into_iter()
            .filter(|r| matches!(r.1, 0x4c | 0x6c) && r.2 && r.3 && !r.4)
            .map(|r| r.0)
            .collect()
    };
    for word in [Some("f9"), None] {
        let settings = with_keys(ShortcutId::Vault, word);
        assert_eq!(gesture(&settings), [Shortcut::Reserved.id(); 2], "{word:?}");
    }
    // Another action may take the freed keys; it then keeps them from the page.
    let mut taken = with_keys(ShortcutId::Vault, Some("f9"));
    let freed = ShortcutId::Vault.factory();
    assert_eq!(taken.set_combo(ShortcutId::Print, Some(freed)), Ok(()));
    assert_eq!(gesture(&taken), [Shortcut::Print.id(); 2]);
    // A file asking for paste or Escape registers neither.
    let hostile = berilo_settings::parse(
        "[shortcuts]\nkey_print = \"ctrl+v\"\nkey_home = \"ctrl+shift+v\"\n\
         key_address = \"escape\"\nkey_new_tab = \"shift+insert\"\n",
    )
    .settings;
    for row in table(&hostile) {
        assert!(
            !(row.2 && !row.4 && matches!(row.1, 0x56 | 0x76)),
            "{row:?}"
        );
        assert!(row.1 != 0xff1b && row.1 != 0xff63, "{row:?}");
    }
    assert_eq!(table(&hostile), table(&Settings::default()));
}

#[test]
fn a_combination_is_named_in_the_browsers_words() {
    let names = texts().keys;
    let left = Combo::named("ctrl+alt+shift+left");
    assert_eq!(names.caps(left), ["C", "A", "S", "<"]);
    assert_eq!(names.label(Combo::named("alt+f7")), Some("A+F7".to_owned()));
    assert_eq!(names.caps(None), ["-"]);
    assert_eq!(names.label(None), None);
    assert_eq!(names.ctrl_label('x'), "C+X");
}

const HELD_CTRL: (bool, bool, bool, bool) = (true, false, false, false);
const BARE: (bool, bool, bool, bool) = (false, false, false, false);

/// A page recording the keys of the row `id`.
fn recording(id: &str) -> Page {
    let mut page = Page::new();
    let facts = Facts::default();
    page.click(k_setting(id), &Settings::default(), &facts);
    assert!(page.recording().is_some());
    page
}

#[test]
fn recording_takes_the_next_combination() {
    let settings = Settings::default();
    let mut page = recording("key_print");
    assert_eq!(page.record(0xffe3, BARE, &settings), Some(Vec::new()));
    assert!(page.recording().is_some(), "Ctrl alone waits for its key");
    let events = page
        .record(u32::from(b'j'), HELD_CTRL, &settings)
        .unwrap_or_default();
    let next = changed_to(&events).map(|s| s.combo(ShortcutId::Print));
    assert_eq!(next, Some(Combo::named("ctrl+j")));
    assert!(page.recording().is_none());
    assert_eq!(page.record(u32::from(b'j'), HELD_CTRL, &settings), None);
}

#[test]
fn a_refused_combination_says_why_and_keeps_recording() {
    let settings = Settings::default();
    let mut page = recording("key_print");
    for (key, held, why) in [
        (u32::from(b'v'), HELD_CTRL, Refused::Reserved),
        (u32::from(b'k'), BARE, Refused::Unusable),
        (
            u32::from(b'k'),
            (true, false, false, true),
            Refused::Unusable,
        ),
        (
            u32::from(b't'),
            HELD_CTRL,
            Refused::Taken(ShortcutId::NewTab),
        ),
    ] {
        assert_eq!(page.record(key, held, &settings), Some(Vec::new()));
        assert_eq!(page.refused, Some((Slot::Keys(ShortcutId::Print), why)));
        assert_eq!(page.recording(), Some(Slot::Keys(ShortcutId::Print)));
    }
    assert_eq!(page.record(0xff1b, BARE, &settings), Some(Vec::new()));
    assert!(page.recording().is_none() && page.refused.is_none());
}

#[test]
fn backspace_alone_turns_the_keys_off() {
    let mut page = recording("key_print");
    let events = page
        .record(0xff08, BARE, &Settings::default())
        .unwrap_or_default();
    let next = changed_to(&events).map(|s| s.combo(ShortcutId::Print));
    assert_eq!(next, Some(None));
}

#[test]
fn no_recording_survives_what_takes_its_row_away() {
    let (settings, facts) = (Settings::default(), Facts::default());
    type Leave = fn(&mut Page);
    let leaves: [Leave; 4] = [
        |page| {
            page.show(Section::General);
        },
        |page| page.leave(),
        |page| page.search("a"),
        |page| {
            page.click(k_tab(0), &Settings::default(), &Facts::default());
        },
    ];
    for leave in leaves {
        let mut page = recording("key_print");
        leave(&mut page);
        assert!(page.recording().is_none());
        assert_eq!(page.record(u32::from(b'k'), HELD_CTRL, &settings), None);
    }
    let mut page = recording("key_print");
    page.click(k_setting("key_home"), &settings, &facts);
    assert_eq!(page.recording(), Some(Slot::Keys(ShortcutId::Home)));
}

#[test]
fn a_changed_row_resets_alone_or_with_all() {
    let (mut page, facts) = (Page::new(), Facts::default());
    let at = ALL.iter().position(|s| s.id == "key_print").unwrap_or(0);
    let mut settings = with_keys(ShortcutId::Print, Some("f7"));
    assert_eq!(settings.set_combo(ShortcutId::Home, None), Ok(()));
    let events = page
        .click(k_reset(at), &settings, &facts)
        .unwrap_or_default();
    let next = changed_to(&events);
    assert_eq!(
        next.map(|s| (s.combo(ShortcutId::Print), s.combo(ShortcutId::Home))),
        Some((Some(ShortcutId::Print.factory()), None))
    );
    let events = page
        .click(k_reset_all(), &settings, &facts)
        .unwrap_or_default();
    assert_eq!(changed_to(&events), Some(&Settings::default()));
    // Factory keys another action holds now are refused, and said.
    let taken = ShortcutId::Print.factory();
    let mut settings = with_keys(ShortcutId::Print, Some("f7"));
    assert_eq!(settings.set_combo(ShortcutId::Home, Some(taken)), Ok(()));
    assert_eq!(page.click(k_reset(at), &settings, &facts), Some(Vec::new()));
    assert_eq!(
        page.refused,
        Some((
            Slot::Keys(ShortcutId::Print),
            Refused::Taken(ShortcutId::Home)
        ))
    );
}

#[test]
fn a_video_key_takes_one_character() {
    let settings = Settings::default();
    let mut page = recording("video_key_back");
    let shifted = (false, true, false, false);
    for (key, held, why) in [
        (u32::from(b'j'), HELD_CTRL, Refused::Unusable),
        (u32::from(b'J'), shifted, Refused::Unusable),
        (0x20, BARE, Refused::Unusable),
        (0xffbe, BARE, Refused::Unusable),
        (u32::from(b'd'), BARE, Refused::TakenVideo(VideoKey::Faster)),
    ] {
        assert_eq!(page.record(key, held, &settings), Some(Vec::new()));
        assert_eq!(page.refused, Some((Slot::Video(VideoKey::Back), why)));
    }
    assert_eq!(page.record(0xffe1, shifted, &settings), Some(Vec::new()));
    // Caps Lock gives the capital; a symbol may need Shift.
    for (key, held, want) in [
        (u32::from(b'J'), BARE, 'j'),
        (u32::from(b'<'), shifted, '<'),
    ] {
        let mut page = recording("video_key_back");
        let events = page.record(key, held, &settings).unwrap_or_default();
        let next = changed_to(&events).and_then(|s| s.video_key(VideoKey::Back));
        assert_eq!(next, Some(want));
        assert!(page.recording().is_none());
    }
}

#[test]
fn a_video_key_goes_off_and_resets() {
    let (settings, facts) = (Settings::default(), Facts::default());
    let mut page = recording("video_key_normal");
    let events = page.record(0xff08, BARE, &settings).unwrap_or_default();
    let Some(off) = changed_to(&events).cloned() else {
        unreachable!("the key did not go off");
    };
    assert_eq!(off.video_key(VideoKey::Normal), None);
    let at = ALL.iter().position(|s| s.id == "video_key_normal");
    let Some(at) = at else {
        unreachable!("no row");
    };
    for key in [k_reset(at), k_reset_all()] {
        let events = page.click(key, &off, &facts).unwrap_or_default();
        assert_eq!(changed_to(&events), Some(&settings));
    }
}

#[test]
fn the_video_keys_come_back_from_the_file() {
    let mut settings = Settings::default();
    assert_eq!(settings.set_video_key(VideoKey::Back, None), Ok(()));
    assert_eq!(settings.set_video_key(VideoKey::Faster, Some('z')), Ok(()));
    settings.video_keys = false;
    settings.video_back_seconds = SkipSeconds::S30;
    let Ok(text) = berilo_settings::file::to_text(&settings) else {
        unreachable!("not written");
    };
    let read = berilo_settings::file::parse(&text);
    assert!(read.bad.is_empty(), "{:?}", read.bad);
    assert_eq!(read.settings, settings);
    // Two on one character: the changed one takes its factory key again.
    let clash = berilo_settings::file::parse("[video_binds]\nvideo_key_back = \"x\"");
    assert_eq!(clash.settings, Settings::default());
    assert!(!clash.bad.is_empty());
}

#[test]
fn the_order_sheet_moves_one_step_and_stops_at_the_ends() {
    use berilo_settings::{BarItem, ColumnItem};

    use crate::order::{click, k_move, List};

    let settings = Settings::default();
    let down = click(k_move(List::Bar, "space", false), &settings);
    assert_eq!(
        down.map(|s| s.bar_order[..2].to_vec()),
        Some(vec![BarItem::Back, BarItem::Space])
    );
    let up = click(k_move(List::Column, "new-tab", true), &settings);
    assert_eq!(up.map(|s| s.column_order[2]), Some(ColumnItem::NewTab));
    for key in [
        k_move(List::Bar, "space", true),
        k_move(List::Column, "new-tab", false),
    ] {
        assert_eq!(click(key, &settings), Some(settings.clone()));
    }
    assert_eq!(click(Key::named("other"), &settings), None);
}
