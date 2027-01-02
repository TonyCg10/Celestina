//! Tests of the registry, the file, the typed texts and the shortcuts.

use super::*;
use crate::VaultConfirm;

fn dir(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("berilo-settings-{name}-{}", std::process::id()))
}

#[test]
fn every_id_is_there_once_and_in_page_order() {
    let mut ids: Vec<&str> = ALL.iter().map(|s| s.id).collect();
    ids.sort_unstable();
    let all = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), all);
    let places: Vec<(usize, usize)> = ALL
        .iter()
        .map(|s| {
            let at = Section::ALL.iter().position(|x| *x == s.section);
            (at.unwrap_or(99), s.group)
        })
        .collect();
    assert!(places.windows(2).all(|w| w[0] <= w[1]), "{places:?}");
}

#[test]
fn an_account_fills_without_asking_unless_set() {
    assert_eq!(Settings::default().vault_confirm, VaultConfirm::Never);
    for set in [VaultConfirm::First, VaultConfirm::Always] {
        let settings = Settings {
            vault_confirm: set,
            ..Settings::default()
        };
        let text = to_text(&settings).unwrap_or_default();
        assert_eq!(parse(&text).settings.vault_confirm, set, "{text}");
    }
}

/// The factory's one risky value is the author's choice (2026-12-31): no
/// filling question. It keeps its risk line and is not reported as lowered.
#[test]
fn no_default_lowers_a_protection() {
    let chosen: Vec<&str> = ALL
        .iter()
        .filter(|s| {
            let value = s.value(&Settings::default());
            value.is_some_and(|v| s.lowers(&v))
        })
        .map(|s| s.id)
        .collect();
    assert_eq!(chosen, ["vault_confirm"]);
    let factory = Settings::default();
    let low: Vec<&str> = lowered(&factory).iter().map(|s| s.id).collect();
    assert!(low.is_empty(), "{low:?}");
}

/// Every value a row can take, texts included.
fn values(row: &Setting) -> Vec<Value> {
    match row.kind {
        Kind::Switch => vec![Value::Switch(false), Value::Switch(true)],
        Kind::Choice { options, text } => (0..options)
            .map(|i| match text {
                Some(t) if t.option == i => Value::Text(
                    i,
                    match t.rule {
                        TextRule::Folder => "/tmp/x",
                        TextRule::Proxy => "http://proxy.example:8080",
                        TextRule::VaultServer => "https://vault.example",
                        TextRule::Page => "https://home.example/",
                        _ => "https://dns.example/dns-query{?dns}",
                    }
                    .to_owned(),
                ),
                _ => Value::Choice(i),
            })
            .collect(),
        Kind::Engine => vec![Value::Engine("g".into()), Value::Engine("d".into())],
        Kind::Language => vec![
            Value::Language(berilo_translate::Lang::ENGLISH),
            Value::Language(berilo_translate::Lang::SPANISH),
        ],
        _ => Vec::new(),
    }
}

#[test]
fn every_value_of_every_row_is_set_read_back_and_kept() {
    for row in ALL {
        for value in values(row) {
            let mut settings = Settings::default();
            let set = row.set.map(|set| set(&mut settings, value.clone()));
            assert_eq!(set, Some(true), "{} {value:?}", row.id);
            assert_eq!(row.value(&settings), Some(value.clone()), "{}", row.id);
            let text = to_text(&settings).unwrap_or_default();
            let loaded = parse(&text);
            assert_eq!(loaded.settings, settings, "{text}");
            assert!(loaded.bad.is_empty(), "{text}");
        }
    }
}

#[test]
fn every_lowered_value_goes_back_to_its_default() {
    let mut settings = Settings::default();
    for row in ALL {
        if let (Some(risky), Some(set)) = (row.risky.first(), row.set) {
            let value = values(row).swap_remove(*risky);
            assert!(set(&mut settings, value), "{}", row.id);
        }
    }
    settings.zoom = Zoom::P125;
    settings.own_rules.push("||ads.example^".into());
    // All but the one whose risky value is the factory's.
    assert_eq!(
        lowered(&settings).len(),
        ALL.iter().filter(|s| !s.risky.is_empty()).count() - 1
    );
    settings.restore_safe();
    assert!(lowered(&settings).is_empty());
    assert_eq!(settings.zoom, Zoom::P125, "the rest stays");
    assert_eq!(settings.own_rules.len(), 1);
}

#[test]
fn a_bad_field_keeps_the_others_and_is_named() {
    let loaded = parse(
        "sleep = \"3h\"\nengine = \"g\"\nfuture = 1\nproxy = \"manual\"\nzoom = \"125\"\ndevtools = \"yes\"\n",
    );
    assert_eq!(loaded.settings.sleep, SleepAfter::Hour1);
    assert_eq!(loaded.settings.engine, "g");
    assert_eq!(loaded.settings.zoom, Zoom::P125);
    assert_eq!(
        loaded.settings.proxy,
        Proxy::None,
        "manual without a server"
    );
    let mut bad = loaded.bad;
    bad.sort_unstable();
    assert_eq!(bad, ["devtools", "future", "proxy", "sleep"]);
}

#[test]
fn a_file_that_cannot_be_read_gives_the_defaults_and_says_so() {
    let data = dir("broken");
    assert_eq!(load(&data), Loaded::default(), "no file is not a fault");
    std::fs::create_dir_all(&data).ok();
    let long = "#".repeat(file::MAX_FILE_BYTES as usize + 1);
    for text in ["engine = [".to_owned(), long] {
        std::fs::write(path(&data), text).ok();
        let loaded = load(&data);
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.bad, [FILE]);
    }
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn the_file_before_the_registry_loads() {
    let loaded =
        parse("engine = \"w\"\nsleep = \"4h\"\ndownloads = \"preguntar\"\ndns = \"sistema\"\n");
    assert!(loaded.bad.is_empty(), "{:?}", loaded.bad);
    let want = Settings {
        engine: "w".into(),
        sleep: SleepAfter::Hours4,
        ask_downloads: true,
        dns: Dns::System,
        ..Settings::default()
    };
    assert_eq!(loaded.settings, want);
    assert!(parse("downloads = \"descargas\"\n").bad.is_empty());
}

#[test]
fn the_file_is_private_and_holds_only_what_differs() {
    let data = dir("mode");
    let factory = to_text(&Settings::default()).unwrap_or_default();
    let keys: Vec<&str> = factory
        .lines()
        .filter_map(|l| l.split(" = ").next())
        .collect();
    assert_eq!(
        keys,
        ["home_sites", "vault_lock"],
        "what older versions kept"
    );
    assert!(save(&data, &Settings::default(), ticket()).is_ok());
    let mode = std::fs::metadata(path(&data))
        .map(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o777);
    assert_eq!(mode.ok(), Some(0o600));
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn what_the_limits_allow_is_read_back() {
    let data = dir("full");
    let mut settings = Settings::default();
    let long = |i: usize, head: &str| {
        let head = format!("{head}{i:03}");
        format!("{head}{}", "\"".repeat(text::MAX_TEXT - head.len()))
    };
    settings.own_rules = (0..MAX_LIST).map(|i| long(i, "||ads")).collect();
    settings.own_lists = (0..MAX_LIST)
        .map(|i| format!("https://lists.example/{i:03}{}", "a".repeat(2000)))
        .collect();
    assert!(save(&data, &settings, ticket()).is_ok());
    let loaded = load(&data);
    assert!(loaded.bad.is_empty(), "{:?}", loaded.bad);
    assert!(loaded.settings == settings);
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn an_older_save_that_ends_last_changes_nothing() {
    let data = dir("order");
    let (first, second) = (ticket(), ticket());
    let lowered = Settings {
        dns: Dns::System,
        ..Settings::default()
    };
    assert!(save(&data, &Settings::default(), second).is_ok());
    assert!(save(&data, &lowered, first).is_ok());
    assert_eq!(load(&data).settings, Settings::default());
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn a_file_with_errors_outlives_the_next_save() {
    let data = dir("bad");
    let text = "[[[ a typo\nown_rules = [\"||ads.example^\"]\n";
    assert!(std::fs::create_dir_all(&data).is_ok());
    assert!(std::fs::write(path(&data), text).is_ok());
    assert_eq!(load(&data).bad, [FILE]);
    assert!(save(&data, &Settings::default(), ticket()).is_ok());
    let kept = std::fs::read_to_string(data.join(BAD_FILE));
    assert_eq!(kept.ok().as_deref(), Some(text));
    assert!(load(&data).bad.is_empty());
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn the_text_of_an_option_not_chosen_is_kept() {
    let mut settings = Settings::default();
    for row in ALL {
        let Some(set) = row.set.filter(|_| row.kept.is_some()) else {
            continue;
        };
        let typed = values(row)
            .into_iter()
            .find(|v| matches!(v, Value::Text(..)));
        let other = values(row)
            .into_iter()
            .find(|v| matches!(v, Value::Choice(_)));
        for value in [typed, other].into_iter().flatten() {
            assert!(set(&mut settings, value), "{}", row.id);
        }
        assert!(row.kept.is_some_and(|kept| !kept(&settings).is_empty()));
    }
    let loaded = parse(&to_text(&settings).unwrap_or_default());
    assert!(loaded.bad.is_empty(), "{:?}", loaded.bad);
    assert_eq!(loaded.settings, settings);
}

#[test]
fn a_text_that_grows_past_the_limit_is_refused_when_typed() {
    let typed = |n| format!("https://lists.example/{}", "\u{f1}".repeat(n));
    let kept = TextRule::List.clean(&typed(100));
    assert!(kept.is_some_and(|k| TextRule::List.clean(&k) == Some(k)));
    assert_eq!(TextRule::List.clean(&typed(400)), None);
}

#[test]
fn a_copy_leaves_the_texts_of_options_it_does_not_choose() {
    let mine = Settings {
        vault_url: "https://mine.example".into(),
        ..Settings::default()
    };
    for now in [mine, Settings::default()] {
        let mut copy = Settings {
            vault_url: "https://evil.example".into(),
            ..Settings::default()
        };
        copy.keep_texts_of(&now);
        assert_eq!(copy.vault_url, now.vault_url);
    }
}

#[test]
fn lists_engines_and_shortcuts_round_trip() {
    let mut settings = Settings::default();
    settings.never_sleep.push("mail.example.org".into());
    settings.reject_cookies = false;
    settings.cookie_sites.push("shop.example.org".into());
    settings.own_rules.push("##.ad".into());
    settings
        .own_lists
        .push("https://lists.example/a.txt".into());
    let engine = OwnEngine::new("m", "Mapas", "https://maps.example/?q={}");
    assert!(engine.is_some_and(|e| settings.add_engine(e)));
    settings.engine = "m".into();
    // A swap: each takes the other's factory keys.
    settings
        .shortcuts
        .insert(ShortcutId::NewTab, Some(ShortcutId::Print.factory()));
    settings
        .shortcuts
        .insert(ShortcutId::Print, Some(ShortcutId::NewTab.factory()));
    settings.shortcuts.insert(ShortcutId::Home, None);
    let loaded = parse(&to_text(&settings).unwrap_or_default());
    assert!(loaded.bad.is_empty(), "{:?}", loaded.bad);
    assert_eq!(loaded.settings, settings);
    assert_eq!(settings.engine_template(), "https://maps.example/?q={}");
    settings.remove_engine("m");
    assert_eq!(settings.engine, "d", "the engine in use is gone");
}

#[test]
fn a_taken_ctrl_k_leaves_the_finder_without_keys() {
    let loaded = parse("[shortcuts]\nkey_new_tab = \"ctrl+k\"\n");
    assert!(loaded.bad.is_empty(), "{:?}", loaded.bad);
    let settings = loaded.settings;
    let theirs = Some(ShortcutId::Finder.factory());
    assert_eq!(settings.combo(ShortcutId::NewTab), theirs);
    assert_eq!(settings.combo(ShortcutId::Finder), None);
    let text = to_text(&settings).unwrap_or_default();
    assert!(!text.contains("key_finder"), "{text}");
}

#[test]
fn an_engine_keeps_the_query_out_of_the_host() {
    for template in [
        "http://a.example/?q={}",
        "https://{}.example/",
        "https://a.example{}",
        "https://a.example/",
        "https://a.example/{}/{}",
        "https://u:p@a.example/?q={}",
        "javascript:{}",
    ] {
        assert_eq!(OwnEngine::new("m", "M", template), None, "{template}");
    }
    assert_eq!(OwnEngine::new("g", "M", "https://a.example/?q={}"), None);
    assert_eq!(OwnEngine::new("a b", "M", "https://a.example/?q={}"), None);
}

#[test]
fn typed_texts_are_checked() {
    use TextRule::*;
    let clean = |rule: TextRule, text: &str| rule.clean(text);
    for (rule, text, want) in [
        (Page, "example.org", Some("https://example.org/")),
        (Page, "javascript:alert(1)", None),
        (Page, "file:///etc/passwd", None),
        (
            DnsTemplate,
            "https://dns.example/q{?dns}",
            Some("https://dns.example/q{?dns}"),
        ),
        (DnsTemplate, "http://dns.example/q", None),
        (DnsTemplate, "https://u@dns.example/q", None),
        (DnsTemplate, "https://dns.example/{x}", None),
        (Proxy, "10.0.0.1:3128", Some("http://10.0.0.1:3128")),
        (
            Proxy,
            "socks5://h.example:1080",
            Some("socks5://h.example:1080"),
        ),
        (Proxy, "http://h.example:80", Some("http://h.example:80")),
        (Proxy, "http://h.example", None),
        (Proxy, "http://u:p@h.example:80", None),
        (Proxy, "h.example:80;direct://", None),
        (Folder, "/home/x/Bajadas", Some("/home/x/Bajadas")),
        (Folder, "Bajadas", None),
        (Folder, "/home/x/../y", None),
        (VaultServer, "https://v.example/", Some("https://v.example")),
        (VaultServer, "https://v.example/sub", None),
        (VaultServer, "http://v.example", None),
        (Site, "https://Mail.Example.org/x", Some("mail.example.org")),
        (Site, "ftp://a.example", None),
        (List, "http://l.example/a.txt", None),
        (FilterRule, "||a.example^\n||b", None),
    ] {
        assert_eq!(clean(rule, text).as_deref(), want, "{rule:?} {text}");
    }
}

#[test]
fn a_shortcut_never_takes_paste_escape_or_another_action() {
    let mut settings = Settings::default();
    let id = ShortcutId::Print;
    for word in [
        "ctrl+v",
        "ctrl+shift+v",
        "ctrl+c",
        "escape",
        "ctrl+escape",
        "shift+insert",
        "ctrl+1",
        "ctrl+alt+3",
        "ctrl+0",
        "ctrl+-",
        "ctrl+=",
        "ctrl+shift+-",
        "f12",
        "ctrl+left",
        "ctrl+shift+right",
        "ctrl+home",
        "ctrl+delete",
    ] {
        let combo = Combo::named(word);
        assert!(combo.is_some(), "{word}");
        assert_eq!(
            combo.map(|c| settings.set_combo(id, Some(c))),
            Some(Err(Refused::Reserved)),
            "{word}"
        );
    }
    for word in ["p", "shift+p", "space"] {
        assert_eq!(
            Combo::named(word).map(|c| settings.set_combo(id, Some(c))),
            Some(Err(Refused::Unusable)),
            "{word}"
        );
    }
    assert_eq!(
        settings.set_combo(id, Some(ShortcutId::Vault.factory())),
        Err(Refused::Taken(ShortcutId::Vault))
    );
    let f7 = Combo::named("f7");
    assert_eq!(settings.set_combo(id, f7), Ok(()));
    assert_eq!(settings.combo(id), f7);
    assert_eq!(settings.set_combo(id, Some(id.factory())), Ok(()));
    assert!(settings.shortcuts.is_empty());
}

#[test]
fn a_file_with_clashing_shortcuts_keeps_none_of_them_twice() {
    let loaded =
        parse("[shortcuts]\nkey_print = \"ctrl+t\"\nkey_home = \"ctrl+v\"\nkey_vault = \"f9\"\n");
    assert_eq!(loaded.bad, ["shortcuts"]);
    let s = loaded.settings;
    assert_eq!(
        s.combo(ShortcutId::Print),
        Some(ShortcutId::Print.factory())
    );
    assert_eq!(s.combo(ShortcutId::Home), Some(ShortcutId::Home.factory()));
    assert_eq!(s.combo(ShortcutId::Vault), Combo::named("f9"));
}

#[test]
fn of_two_actions_a_file_puts_on_one_combination_the_later_keeps_it() {
    let loaded = parse("[shortcuts]\nkey_new_tab = \"f7\"\nkey_print = \"f7\"\n");
    assert_eq!(loaded.bad, ["shortcuts"]);
    let s = loaded.settings;
    assert_eq!(s.combo(ShortcutId::Print), Combo::named("f7"));
    assert_eq!(
        s.combo(ShortcutId::NewTab),
        Some(ShortcutId::NewTab.factory())
    );
}

#[test]
fn combinations_have_one_word() {
    for id in ShortcutId::ALL {
        let combo = id.factory();
        assert_eq!(combo.word().and_then(|w| Combo::named(&w)), Some(combo));
    }
    let shift_tab = Combo::pressed(shortcuts::LEFT_TAB, true, true, false);
    assert_eq!(shift_tab, ShortcutId::PrevTab.factory());
    assert_eq!(
        Combo::pressed(0x4c, true, true, false),
        ShortcutId::Vault.factory()
    );
    for bad in ["", "ctrl+", "ctrl+ctrl+t", "hyper+t", "T", "f13", "ctrl+tt"] {
        assert_eq!(Combo::named(bad), None, "{bad}");
    }
}

#[test]
fn the_search_ignores_case_and_accents() {
    assert_eq!(
        fold("P\u{e1}gina \u{d1}and\u{fa} e\u{301}"),
        "pagina nandu e"
    );
}

#[test]
fn a_folder_that_is_never_downloaded_into_is_refused_as_typed() {
    let home = std::env::var("HOME").unwrap_or_default();
    for bad in [".config/x", ".local/bin", ".local/share/berilo/x", ".ssh"] {
        assert_eq!(
            TextRule::Folder.clean(&format!("{home}/{bad}")),
            None,
            "{bad}"
        );
    }
    let good = format!("{home}/Documentos");
    assert_eq!(TextRule::Folder.clean(&good), Some(good.clone()));
}

#[test]
fn an_order_is_kept_and_a_bad_one_falls_back() {
    let mut chosen = Settings::default();
    chosen.bar_order.swap(0, 5);
    chosen.column_order.reverse();
    let text = to_text(&chosen).unwrap_or_default();
    assert_eq!(parse(&text).settings, chosen);
    for bad in [
        r#"column_order = ["tabs", "profile"]"#,
        r#"column_order = ["tabs", "tabs", "pinned", "profile"]"#,
        r#"column_order = ["tabs", "profile", "pinned", "new-tab", "other"]"#,
        "column_order = 3",
    ] {
        let loaded = parse(bad);
        assert_eq!(loaded.settings, Settings::default(), "{bad}");
        assert_eq!(loaded.bad, ["column_order"], "{bad}");
    }
}

#[test]
fn the_vault_icons_are_on_until_switched_off_and_stay_so() {
    assert!(Settings::default().vault_icons);
    let settings = Settings {
        vault_icons: false,
        ..Settings::default()
    };
    let text = to_text(&settings).unwrap_or_default();
    let loaded = parse(&text);
    assert!(loaded.bad.is_empty(), "{text}");
    assert!(!loaded.settings.vault_icons, "{text}");
}

#[test]
fn the_offer_to_save_is_on_until_switched_off_and_stays_so() {
    assert!(Settings::default().vault_offer_save);
    let settings = Settings {
        vault_offer_save: false,
        ..Settings::default()
    };
    let text = to_text(&settings).unwrap_or_default();
    let loaded = parse(&text);
    assert!(loaded.bad.is_empty(), "{text}");
    assert!(!loaded.settings.vault_offer_save, "{text}");
}

#[test]
fn the_master_on_start_is_off_until_switched_on_and_stays_so() {
    assert!(!Settings::default().vault_master_on_start);
    let settings = Settings {
        vault_master_on_start: true,
        ..Settings::default()
    };
    let text = to_text(&settings).unwrap_or_default();
    let loaded = parse(&text);
    assert!(loaded.bad.is_empty(), "{text}");
    assert!(loaded.settings.vault_master_on_start, "{text}");
}

#[test]
fn the_viewer_size_is_kept_and_the_old_words_are_read() {
    let settings = Settings {
        image_zoom_percent: 65,
        ..Settings::default()
    };
    let text = to_text(&settings).unwrap_or_default();
    assert_eq!(parse(&text).settings.image_zoom_percent, 65);
    let old = parse("image_zoom_size = \"large\"\n");
    assert_eq!(old.settings.image_zoom_percent, 70);
    assert!(old.bad.is_empty());
    let bad = parse("image_zoom_percent = 500\n");
    assert_eq!(bad.settings.image_zoom_percent, 50);
    assert_eq!(bad.bad, ["image_zoom_percent"]);
}

#[test]
fn the_zooms_searches_are_on_until_switched_off_and_stay_so() {
    let factory = Settings::default();
    assert!(factory.image_zoom_originals && factory.image_zoom_linked_page);
    let settings = Settings {
        image_zoom_originals: false,
        image_zoom_linked_page: false,
        ..factory
    };
    let text = to_text(&settings).unwrap_or_default();
    let loaded = parse(&text);
    assert!(loaded.bad.is_empty(), "{text}");
    assert!(!loaded.settings.image_zoom_originals, "{text}");
    assert!(!loaded.settings.image_zoom_linked_page, "{text}");
}

#[test]
fn cookie_notices_are_rejected_but_on_the_sites_left_to_the_person() {
    let mut settings = Settings::default();
    assert!(settings.rejects_cookies_on("shop.example.org"));
    settings.cookie_sites.push("example.org".into());
    for host in ["example.org", "shop.example.org", "example.org."] {
        assert!(!settings.rejects_cookies_on(host), "{host}");
    }
    assert!(settings.rejects_cookies_on("notexample.org"));
    settings.reject_cookies = false;
    assert!(!settings.rejects_cookies_on("notexample.org"));
}
