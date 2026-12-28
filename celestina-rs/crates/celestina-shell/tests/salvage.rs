//! The two contracts the salvage adds on top of the copied modules: the
//! shell's own settings file carries only do-not-disturb, the duties, the
//! energy switches and the wallpaper, and the notifications history keeps
//! fifty while its page shows twenty.

use celestina_settings::shell_file::{Settings, Store, WriteOutcome, SCHEMA_VERSION};
use celestina_shell::notifications::{
    CloseReason, Incoming, Notifications, MAX_HISTORY, PAGE_HISTORY,
};

#[test]
fn settings_round_trips_only_the_shells_own_choices() {
    let settings = Settings {
        do_not_disturb: true,
        ..Settings::default()
    };

    let bytes = settings.to_bytes().expect("the settings serialize");
    let text = String::from_utf8(bytes.clone()).expect("the settings are UTF-8");
    let value: serde_json::Value = serde_json::from_str(&text).expect("the file is JSON");
    let keys: Vec<&str> = value
        .as_object()
        .expect("the file is one object")
        .keys()
        .map(String::as_str)
        .collect();
    // CEL-2-B adds the `energy` table, CEL-2-C the `osd` one and CEL-2-E the
    // `wallpaper` one; the `duties` table carries both units' switches (all
    // default-valued), and CEL-D-049 the `island` one. The `bar` table (CEL-2-A) is written only once chosen,
    // and the `duties.bar` switch of that unit is gone since the cutover
    // (CEL-2-M): the bar is always on and the key is never written.
    assert!(value["duties"].get("bar").is_none());
    // CEL-2-K's `weather` location is likewise written only once chosen.
    assert!(value.get("weather").is_none());
    // CEL-2-G adds `duties.clipboard`; since the cutover (CEL-2-M) it is
    // written on like the other shipped duties, and so are the lock and the
    // polkit agent since their live rows passed (CEL-2-M-LOCK-POLKIT).
    assert_eq!(value["duties"]["clipboard"], "on");
    assert_eq!(value["duties"]["lock"], "on");
    assert_eq!(value["duties"]["polkit"], "on");
    assert_eq!(
        keys,
        [
            "do_not_disturb",
            "duties",
            "energy",
            "island",
            "osd",
            "schema_version",
            "wallpaper"
        ]
    );
    assert_eq!(SCHEMA_VERSION, 1);
    assert_eq!(Settings::from_bytes(&bytes), Some(settings));

    // A file that still carries the halted shell's other choices is read for
    // the one it shares, and the next write drops the rest.
    let older = br#"{"schema_version":1,"do_not_disturb":true,"caffeine":true,"tray_items":{}}"#;
    let read = Settings::from_bytes(older).expect("a file with extra keys is ours");
    assert!(read.do_not_disturb);
    let rewritten = String::from_utf8(read.to_bytes().expect("serialize")).expect("UTF-8");
    let rewritten: serde_json::Value = serde_json::from_str(&rewritten).expect("JSON");
    assert!(rewritten.get("caffeine").is_none());
    assert!(rewritten.get("tray_items").is_none());

    // The durable-before-published rule survives the reduction.
    let mut store = Store::new(Settings::default());
    let pending = store.stage(|settings| settings.do_not_disturb = true);
    assert!(!store.apply(pending.clone(), WriteOutcome::Failed));
    assert!(!store.current().do_not_disturb);
    assert!(store.apply(pending, WriteOutcome::Durable));
    assert!(store.current().do_not_disturb);
}

#[test]
fn notifications_history_cap_is_fifty_and_the_page_shows_twenty() {
    assert_eq!(MAX_HISTORY, 50);
    assert_eq!(PAGE_HISTORY, 20);

    let mut server = Notifications::new();
    for index in 0..MAX_HISTORY + 7 {
        let id = server.post(
            &Incoming {
                summary: format!("notice {index}"),
                expire_timeout: -1,
                ..Incoming::default()
            },
            u64::try_from(index).expect("a small index"),
        );
        server.close(id, CloseReason::Dismissed);
    }

    assert_eq!(server.history().len(), MAX_HISTORY);
    let page = server.history_page();
    assert_eq!(page.len(), PAGE_HISTORY);
    // The page is the newest twenty, newest first.
    assert_eq!(page[0].summary, format!("notice {}", MAX_HISTORY + 6));
    assert_eq!(
        page[PAGE_HISTORY - 1].summary,
        server.history()[PAGE_HISTORY - 1].summary
    );

    server.clear_history();
    assert!(server.history_page().is_empty());
}

#[test]
fn the_salvaged_readers_keep_their_exact_text_contracts() {
    use celestina_shell::audio::{parse_wpctl_volume, AudioLevel};
    use celestina_shell::brightness::{parse_brightness, parse_detect};

    // The volume line is read as text, with no float: hundredths are percent.
    assert_eq!(
        parse_wpctl_volume("Volume: 0.70 [MUTED]"),
        Some(AudioLevel {
            percent: 70,
            muted: true
        })
    );
    assert_eq!(parse_wpctl_volume("Node 51 not found"), None);

    // A monitor that does not answer DDC is not a display; the connector loses
    // its card prefix; the reading is a percent of the monitor's own maximum.
    let displays = parse_detect(
        "Invalid display\n   DRM connector:    card1-HDMI-A-1\n\nDisplay 1\n   DRM connector:    card1-DP-1\n",
    );
    assert_eq!(displays.len(), 1);
    assert_eq!(displays[0].connector, "DP-1");
    assert_eq!(parse_brightness("VCP 10 C 40 80\n"), Some(50));
    assert_eq!(parse_brightness("VCP 10 C 50 0\n"), None);
}
