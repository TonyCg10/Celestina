//! Tests of the NetworkManager secret agent's request model: kinds, facts,
//! bounds, secret keys, endings, the reply's shape and the gate.

use super::*;
use std::time::Instant;

const PATH: &str = "/org/freedesktop/NetworkManager/Settings/7";
const UUID: &str = "2c1f0c5e-6c0c-4b7e-9d7b-0a6f5d3c1b2a";
const WIFI: &str = "802-11-wireless-security";
const OPENVPN: &str = "org.freedesktop.NetworkManager.openvpn";

fn text(value: &str) -> Value {
    Value::Str(value.to_owned())
}

fn section(name: &str, keys: &[(&str, Value)]) -> (String, Vec<(String, Value)>) {
    (
        name.to_owned(),
        keys.iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect(),
    )
}

fn named(conn_type: &str) -> (String, Vec<(String, Value)>) {
    section(
        "connection",
        &[
            ("id", text("Casa")),
            ("type", text(conn_type)),
            ("uuid", text(UUID)),
        ],
    )
}

fn wifi(keys: &[(&str, Value)]) -> Settings {
    vec![named("802-11-wireless"), section(WIFI, keys)]
}

fn dot1x(keys: &[(&str, Value)]) -> Settings {
    vec![named("802-11-wireless"), section("802-1x", keys)]
}

fn vpn(service: &str, data: &[(&str, &str)]) -> Settings {
    let data = data
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    vec![
        named("vpn"),
        section(
            "vpn",
            &[
                ("service-type", text(service)),
                ("data", Value::StrMap(data)),
            ],
        ),
    ]
}

fn eap(name: &str) -> (&'static str, Value) {
    ("eap", Value::StrList(vec![name.to_owned()]))
}

fn ask(connection: &Settings, setting: &str, hints: &[&str]) -> Result<Parsed, Refusal> {
    ask_with(connection, setting, hints, ALLOW_INTERACTION)
}

fn ask_with(
    connection: &Settings,
    setting: &str,
    hints: &[&str],
    flags: u32,
) -> Result<Parsed, Refusal> {
    let hints: Vec<String> = hints.iter().map(|hint| (*hint).to_owned()).collect();
    parse(connection, PATH, setting, &hints, flags)
}

fn request(connection: &Settings, setting: &str, hints: &[&str]) -> Request {
    match ask(connection, setting, hints) {
        Ok(parsed) => parsed.request,
        Err(refusal) => panic!("refused: {refusal}"),
    }
}

fn dialog(connection: &Settings, hints: &[&str], flags: u32) -> VpnDialogInput {
    ask_with(connection, "vpn", hints, flags)
        .ok()
        .and_then(|parsed| parsed.vpn)
        .expect("a VPN request")
}

fn fact(label: FactLabel, value: &str) -> Fact {
    Fact {
        label,
        value: FactValue::Text(value.to_owned()),
        mono: false,
    }
}

fn security(security: Security) -> Fact {
    Fact {
        label: FactLabel::Security,
        value: FactValue::Security(security),
        mono: false,
    }
}

fn keys(request: &Request) -> Vec<&str> {
    request
        .fields
        .iter()
        .map(|field| field.key.as_str())
        .collect()
}

#[test]
fn wifi_kinds() {
    let psk = request(&wifi(&[("key-mgmt", text("wpa-psk"))]), WIFI, &["psk"]);
    assert_eq!(psk.kind, Kind::WifiPersonal { sae: false });
    assert_eq!(psk.path, PATH);
    assert_eq!(psk.setting, WIFI);
    assert_eq!(psk.name.as_deref(), Some("Casa"));
    assert_eq!(
        psk.facts,
        [
            fact(FactLabel::Network, "Casa"),
            security(Security::Wpa2Personal)
        ]
    );
    assert_eq!(
        psk.fields,
        [FieldSpec {
            key: "psk".to_owned(),
            label: FieldLabel::Password,
            digits_only: false,
            max_chars: 64,
        }]
    );

    let sae = request(&wifi(&[("key-mgmt", text("sae"))]), WIFI, &[]);
    assert_eq!(sae.kind, Kind::WifiPersonal { sae: true });
    assert_eq!(sae.facts[1], security(Security::Wpa3Personal));
    assert_eq!(keys(&sae), ["psk"]);

    let wep = |index| {
        wifi(&[
            ("key-mgmt", text("none")),
            ("wep-tx-keyidx", Value::U32(index)),
        ])
    };
    let second = request(&wep(2), WIFI, &[]);
    assert_eq!(second.kind, Kind::WifiWep { index: 2 });
    assert_eq!(second.facts[1], security(Security::Wep));
    assert_eq!(keys(&second), ["wep-key2"]);
    assert_eq!(second.fields[0].label, FieldLabel::WepKey);
    let unset = request(&wifi(&[("key-mgmt", text("none"))]), WIFI, &[]);
    assert_eq!(keys(&unset), ["wep-key0"]);
    assert_eq!(
        ask(&wep(4), WIFI, &[]).err(),
        Some(Refusal::InvalidConnection)
    );
}

#[test]
fn other_wifi_security_needs_a_hint_that_names_the_secret() {
    for key_mgmt in ["owe", "wpa-eap", "ieee8021x", "leap", "made-up"] {
        let connection = wifi(&[("key-mgmt", text(key_mgmt)), ("auth-alg", text("leap"))]);
        for hints in [&[][..], &["leap-password"][..]] {
            assert_eq!(
                ask(&connection, WIFI, hints).err(),
                Some(Refusal::NoSecrets),
                "{key_mgmt}"
            );
        }
        for hint in ["psk", "password"] {
            let other = request(&connection, WIFI, &[hint]);
            assert_eq!(
                other.kind,
                Kind::Other {
                    conn_type: "802-11-wireless".to_owned()
                }
            );
            assert_eq!(keys(&other), [hint]);
        }
    }
}

#[test]
fn enterprise_kinds() {
    let peap = request(
        &dot1x(&[eap("peap"), ("identity", text("antonio@uni.es"))]),
        "802-1x",
        &[],
    );
    assert_eq!(peap.kind, Kind::Enterprise { eap: Eap::Peap });
    assert_eq!(
        peap.facts,
        [
            fact(FactLabel::Network, "Casa"),
            security(Security::Wpa2Enterprise(Eap::Peap)),
            fact(FactLabel::Identity, "antonio@uni.es"),
        ]
    );
    assert_eq!(Eap::Peap.name(), "PEAP");
    assert_eq!(keys(&peap), ["password"]);

    let tls = request(&dot1x(&[eap("tls"), ("identity", text(""))]), "802-1x", &[]);
    assert_eq!(tls.kind, Kind::EnterpriseTls);
    assert_eq!(keys(&tls), ["private-key-password"]);
    assert_eq!(tls.fields[0].label, FieldLabel::PrivateKeyPassword);
    assert_eq!(
        tls.facts,
        [
            fact(FactLabel::Network, "Casa"),
            security(Security::Wpa2Enterprise(Eap::Tls)),
        ]
    );
    for (name, kind) in [
        ("ttls", Eap::Ttls),
        ("pwd", Eap::Pwd),
        ("fast", Eap::Fast),
        ("leap", Eap::Leap),
    ] {
        let parsed = request(&dot1x(&[eap(name)]), "802-1x", &[]);
        assert_eq!(parsed.kind, Kind::Enterprise { eap: kind });
        assert_eq!(kind.name(), name.to_uppercase());
    }
    let unknown = request(&dot1x(&[eap("md5")]), "802-1x", &[]);
    assert!(matches!(unknown.kind, Kind::Other { .. }));
    assert_eq!(keys(&unknown), ["password"]);
}

#[test]
fn another_setting_is_asked_for_the_secret_its_hint_names() {
    let connection = vec![(
        "connection".to_owned(),
        vec![("type".to_owned(), text("made-up"))],
    )];
    for (setting, hint) in [
        ("wireguard", "private-key"),
        ("macsec", "mka-cak"),
        ("pppoe", "password"),
    ] {
        assert_eq!(keys(&request(&connection, setting, &[hint])), [hint]);
    }
    assert_eq!(keys(&request(&connection, "pppoe", &[])), ["password"]);
    assert_eq!(
        ask(&connection, "wireguard", &["peers.key.other"]).err(),
        Some(Refusal::NoSecrets)
    );
}

#[test]
fn a_wpa3_password_may_be_longer_than_a_wpa2_one() {
    let limit = |key_mgmt| {
        let connection = wifi(&[("key-mgmt", text(key_mgmt))]);
        request(&connection, WIFI, &[]).fields[0].max_chars
    };
    assert_eq!(limit("wpa-psk"), 64);
    assert_eq!(limit("sae"), MAX_SECRET_CHARS);
}

#[test]
fn vpn_facts() {
    let connection = vpn(
        OPENVPN,
        &[("username", "antonio"), ("remote", "vpn.uni.es")],
    );
    let hints = [
        "x-vpn-message:Enter Authenticator Code",
        "x-dynamic-challenge:challenge-response",
    ];
    let known = request(&connection, "vpn", &hints);
    assert_eq!(
        known.facts,
        [
            fact(FactLabel::Vpn, "Casa"),
            fact(FactLabel::Type, "OpenVPN"),
            fact(FactLabel::User, "antonio"),
        ]
    );
    assert_eq!(known.quote.as_deref(), Some("Enter Authenticator Code"));
    assert_eq!(known.hints, hints);
    assert!(known.fields.is_empty());

    let unknown = request(&vpn("org.example.wire", &[("username", "")]), "vpn", &[]);
    assert_eq!(
        unknown.facts[1..],
        [Fact {
            mono: true,
            ..fact(FactLabel::Type, "org.example.wire")
        }]
    );
    assert_eq!(unknown.quote, None);
    // Only a VPN has a message of its own.
    let psk = wifi(&[("key-mgmt", text("wpa-psk"))]);
    assert_eq!(request(&psk, WIFI, &["x-vpn-message:hi"]).quote, None);
}

#[test]
fn the_vpn_dialog_gets_its_arguments_raw() {
    let connection = vpn(
        OPENVPN,
        &[
            ("username", "antonio"),
            ("password", "hunter2"),
            ("password-flags", "2"),
        ],
    );
    let hints = ["password", "x-dynamic-challenge-echo:challenge-response"];
    let input = dialog(&connection, &hints, ALLOW_INTERACTION | REQUEST_NEW);
    assert_eq!(input.uuid, UUID);
    assert_eq!(input.name, "Casa");
    assert_eq!(input.service, OPENVPN);
    assert_eq!(input.hints, hints);
    assert!(input.request_new);
    assert_eq!(
        input.data,
        [("username", "antonio"), ("password-flags", "2")]
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
    );
    let psk = wifi(&[("key-mgmt", text("wpa-psk"))]);
    assert!(ask(&psk, WIFI, &[]).is_ok_and(|parsed| parsed.vpn.is_none()));
}

#[test]
fn vpn_arguments_that_break_their_framing_are_invalid() {
    let refused = |connection: &Settings, hints: &[&str]| {
        assert_eq!(
            ask(connection, "vpn", hints).err(),
            Some(Refusal::InvalidConnection)
        );
    };
    for (key, value) in [
        ("remote", "a\nDONE"),
        ("remote", "a\rb"),
        ("remote", "a\0b"),
        ("re\nmote", "a"),
        ("re\rmote", "a"),
        ("re\0mote", "a"),
    ] {
        refused(&vpn(OPENVPN, &[(key, value)]), &[]);
    }
    refused(&vpn("org.x\0y", &[]), &[]);
    refused(&vpn("", &[]), &[]);
    refused(&vpn(OPENVPN, &[]), &["pass\0word"]);
    for bad in [
        ("id", "Ca\0sa"),
        ("uuid", "--help"),
        ("uuid", ""),
        ("uuid", "2c1f0c5e-6c0c-4b7e-9d7b-0a6f5d3c1b2g"),
        ("uuid", "2c1f0c5e06c0c-4b7e-9d7b-0a6f5d3c1b2a"),
    ] {
        let mut connection = vpn(OPENVPN, &[]);
        connection[0].1.retain(|(key, _)| key != bad.0);
        connection[0].1.push((bad.0.to_owned(), text(bad.1)));
        refused(&connection, &[]);
    }
}

#[test]
fn vpn_fields_are_bounded_and_sanitised() {
    let field = |key: &str, label: &str| FieldSpec {
        key: key.to_owned(),
        label: FieldLabel::Plugin(label.to_owned()),
        digits_only: false,
        max_chars: usize::MAX,
    };
    let fields = vec![
        field("password", "Pass\u{202E}word\n"),
        field("blank", "\u{200B}"),
        field("c", &"x".repeat(1000)),
        field("d", "D"),
        field("e", "E"),
    ];
    let request = request(&vpn(OPENVPN, &[]), "vpn", &[]).with_vpn_fields(fields);
    assert_eq!(keys(&request), ["password", "blank", "c", "d"]);
    assert_eq!(
        request.fields[0].label,
        FieldLabel::Plugin("Password".to_owned())
    );
    assert_eq!(request.fields[1].label, FieldLabel::Password);
    assert!(matches!(
        &request.fields[2].label,
        FieldLabel::Plugin(label) if label.chars().count() == LABEL_LIMIT.graphemes()
    ));
    assert_eq!(request.fields[0].max_chars, MAX_SECRET_CHARS);
}

#[test]
fn sim_pin() {
    let connection = vec![named("gsm")];
    for hints in [&["pin"][..], &[][..]] {
        let sim = request(&connection, "gsm", hints);
        assert_eq!(sim.kind, Kind::SimPin);
        assert_eq!(sim.facts, [fact(FactLabel::Connection, "Casa")]);
        assert_eq!(
            sim.fields,
            [FieldSpec {
                key: "pin".to_owned(),
                label: FieldLabel::Pin,
                digits_only: true,
                max_chars: 8,
            }]
        );
    }
    let password = request(&connection, "gsm", &["password"]);
    assert_eq!(keys(&password), ["password"]);
    assert_eq!(
        password.facts,
        [
            fact(FactLabel::Connection, "Casa"),
            Fact {
                mono: true,
                ..fact(FactLabel::Type, "gsm")
            },
        ]
    );
}

#[test]
fn without_interaction_is_no_secrets() {
    let connection = wifi(&[("key-mgmt", text("wpa-psk"))]);
    for flags in [0, REQUEST_NEW | USER_REQUESTED | ONLY_SYSTEM | NO_ERRORS] {
        assert_eq!(
            ask_with(&connection, WIFI, &[], flags).err(),
            Some(Refusal::NoSecrets)
        );
    }
}

fn flagged(flags: u32) -> Request {
    let connection = wifi(&[("key-mgmt", text("wpa-psk"))]);
    match ask_with(&connection, WIFI, &[], ALLOW_INTERACTION | flags) {
        Ok(parsed) => parsed.request,
        Err(refusal) => panic!("refused: {refusal}"),
    }
}

#[test]
fn request_new_is_kept() {
    assert!(flagged(REQUEST_NEW).request_new);
    assert!(!flagged(USER_REQUESTED | WPS_PBC_ACTIVE).request_new);
    assert!(flagged(0).interactive);
}

#[test]
fn no_errors_is_kept() {
    assert!(flagged(NO_ERRORS).no_errors);
    assert!(!flagged(ONLY_SYSTEM).no_errors);
}

#[test]
fn oversized_connections_are_invalid() {
    let good = || wifi(&[("key-mgmt", text("wpa-psk"))]);
    let refused = |connection: &Settings, hints: &[&str]| {
        assert_eq!(
            ask(connection, WIFI, hints).err(),
            Some(Refusal::InvalidConnection)
        );
    };
    let fill = |count: usize| {
        let mut connection = good();
        while connection.len() < count {
            connection.push(section(&format!("s{}", connection.len()), &[]));
        }
        connection
    };
    assert!(ask(&fill(MAX_SETTINGS), WIFI, &[]).is_ok());
    refused(&fill(MAX_SETTINGS + 1), &[]);

    let with_keys = |count: usize| {
        let mut connection = good();
        let filler = (0..count).map(|n| (format!("k{n}"), Value::Other));
        connection.push(("filler".to_owned(), filler.collect()));
        connection
    };
    assert!(ask(&with_keys(MAX_KEYS), WIFI, &[]).is_ok());
    refused(&with_keys(MAX_KEYS + 1), &[]);

    let with_value = |value: Value| {
        let mut connection = good();
        connection.push(section("filler", &[("k", value)]));
        connection
    };
    let at = "x".repeat(MAX_VALUE_BYTES);
    let over = "x".repeat(MAX_VALUE_BYTES + 1);
    assert!(ask(&with_value(text(&at)), WIFI, &[]).is_ok());
    for value in [
        text(&over),
        Value::Bytes(over.clone().into_bytes()),
        Value::StrList(vec![over.clone()]),
        Value::StrList(vec![String::new(); MAX_KEYS + 1]),
        Value::StrMap(vec![("k".to_owned(), over.clone())]),
        Value::StrMap(vec![(over.clone(), String::new())]),
        Value::StrMap(vec![(String::new(), String::new()); MAX_KEYS + 1]),
    ] {
        refused(&with_value(value), &[]);
    }

    assert!(ask(&good(), WIFI, &["psk"; MAX_HINTS]).is_ok());
    refused(&good(), &["psk"; MAX_HINTS + 1]);
    refused(&good(), &["x".repeat(MAX_HINT_BYTES + 1).as_str()]);
    assert_eq!(
        parse(&good(), &over, WIFI, &[], ALLOW_INTERACTION).err(),
        Some(Refusal::InvalidConnection)
    );
    refused(&vec![(over, Vec::new())], &[]);
}

#[test]
fn wrong_types_are_invalid() {
    let cases = [
        (
            WIFI,
            vec![
                section("connection", &[("id", Value::U32(1))]),
                section(WIFI, &[("key-mgmt", text("wpa-psk"))]),
            ],
        ),
        (WIFI, wifi(&[("key-mgmt", Value::Bytes(Vec::new()))])),
        (
            WIFI,
            wifi(&[("key-mgmt", text("none")), ("wep-tx-keyidx", text("2"))]),
        ),
        ("802-1x", dot1x(&[("eap", text("peap"))])),
        ("802-1x", dot1x(&[eap("peap"), ("identity", Value::Other)])),
        (
            "vpn",
            vec![
                named("vpn"),
                section(
                    "vpn",
                    &[("service-type", text(OPENVPN)), ("data", text("x"))],
                ),
            ],
        ),
        ("vpn", vec![named("vpn")]),
        (
            WIFI,
            vec![
                section("802-11-wireless", &[("ssid", text("Casa"))]),
                section(WIFI, &[("key-mgmt", text("wpa-psk"))]),
            ],
        ),
    ];
    for (index, (setting, connection)) in cases.iter().enumerate() {
        assert_eq!(
            ask(connection, setting, &[]).err(),
            Some(Refusal::InvalidConnection),
            "case {index}"
        );
    }
}

fn by_ssid(ssid: &[u8]) -> Request {
    let connection = vec![
        section("connection", &[("id", text(""))]),
        section("802-11-wireless", &[("ssid", Value::Bytes(ssid.to_vec()))]),
        section(WIFI, &[("key-mgmt", text("wpa-psk"))]),
    ];
    request(&connection, WIFI, &[])
}

#[test]
fn a_non_utf8_ssid_reads_unnamed() {
    assert_eq!(by_ssid(b"Bar").name.as_deref(), Some("Bar"));
    for ssid in [&[0xff, 0xfe][..], &[], "\u{200B}".as_bytes()] {
        let unnamed = by_ssid(ssid);
        assert_eq!(unnamed.name, None);
        assert_eq!(unnamed.facts[0].value, FactValue::Unnamed);
    }
}

#[test]
fn control_characters_are_sanitised() {
    assert_eq!(by_ssid(b"Ca\x1bsa\n").name.as_deref(), Some("Casa"));
    let long = "x".repeat(200);
    let connection = vec![
        section("connection", &[("id", text(&long))]),
        section(
            "802-1x",
            &[eap("peap"), ("identity", text("a\u{202E}b\u{7}"))],
        ),
    ];
    let peap = request(&connection, "802-1x", &[]);
    let name = peap.name.as_deref().unwrap_or_default();
    assert_eq!(name.chars().count(), NAME_LIMIT.graphemes());
    assert_eq!(peap.facts[0], fact(FactLabel::Network, name));
    assert_eq!(peap.facts[2], fact(FactLabel::Identity, "ab"));

    let hint = format!("{VPN_MESSAGE_HINT}one\ntwo\u{200B}{}", "x".repeat(900));
    let asked = request(&vpn("org.x.\u{202E}y", &[]), "vpn", &[&hint]);
    let quote = asked.quote.unwrap_or_default();
    assert!(quote.starts_with("one twox"));
    assert_eq!(quote.chars().count(), QUOTE_LIMIT.graphemes());
    assert_eq!(
        asked.kind,
        Kind::Vpn {
            service: "org.x.y".to_owned()
        }
    );
}

#[test]
fn secret_keys_never_reach_the_request() {
    let secret = [
        (WIFI, "psk"),
        (WIFI, "wep-key0"),
        (WIFI, "wep-key1"),
        (WIFI, "wep-key2"),
        (WIFI, "wep-key3"),
        (WIFI, "leap-password"),
        ("802-1x", "password"),
        ("802-1x", "password-raw"),
        ("802-1x", "private-key"),
        ("802-1x", "private-key-password"),
        ("802-1x", "phase2-private-key"),
        ("802-1x", "phase2-private-key-password"),
        ("802-1x", "ca-cert-password"),
        ("802-1x", "client-cert-password"),
        ("802-1x", "phase2-ca-cert-password"),
        ("802-1x", "phase2-client-cert-password"),
        ("802-1x", "pin"),
        ("gsm", "pin"),
        ("gsm", "password"),
        ("cdma", "password"),
        ("pppoe", "password"),
        ("adsl", "password"),
        ("vpn", "secrets"),
        ("wireguard", "private-key"),
        ("macsec", "mka-cak"),
        ("made-up", "Some Password"),
        ("made-up", "group-psk"),
    ];
    for (setting, key) in secret {
        assert!(is_secret_key(setting, key), "{setting}.{key}");
    }
    let read = [
        ("connection", "id"),
        ("connection", "type"),
        ("connection", "uuid"),
        ("802-11-wireless", "ssid"),
        (WIFI, "key-mgmt"),
        (WIFI, "wep-tx-keyidx"),
        (WIFI, "wep-key-type"),
        (WIFI, "psk-flags"),
        ("802-1x", "eap"),
        ("802-1x", "identity"),
        ("802-1x", "password-flags"),
        ("vpn", "service-type"),
        ("vpn", "data"),
    ];
    for (setting, key) in read {
        assert!(!is_secret_key(setting, key), "{setting}.{key}");
    }

    // A secret the bus side let through is still not kept.
    let connection = wifi(&[("key-mgmt", text("wpa-psk")), ("psk", text("hunter2"))]);
    let shown = format!("{:?}", request(&connection, WIFI, &["psk"]));
    assert!(!shown.contains("hunter2"));
}

#[test]
fn only_an_answer_has_no_error() {
    let all = [
        Ending::Answered,
        Ending::Canceled,
        Ending::Unshown,
        Ending::Locked,
        Ending::Expired,
        Ending::NmCanceled,
    ];
    for ending in all {
        let (error, outcome) = match ending {
            Ending::Answered => (None, Outcome::Answered),
            Ending::Canceled | Ending::Unshown | Ending::Expired => {
                (Some("UserCanceled"), Outcome::Unanswered)
            }
            Ending::Locked => (Some("UserCanceled"), Outcome::Neutral),
            Ending::NmCanceled => (Some("AgentCanceled"), Outcome::Neutral),
        };
        let full = error.map(|name| format!("{ERROR_PREFIX}{name}"));
        assert_eq!(error_name(ending), full.as_deref(), "{ending:?}");
        assert_eq!(ending.outcome(), outcome, "{ending:?}");
    }
    for (name, tail) in [
        (Refusal::InvalidConnection.error_name(), "InvalidConnection"),
        (Refusal::NoSecrets.error_name(), "NoSecrets"),
        (ERROR_PERMISSION_DENIED, "PermissionDenied"),
    ] {
        assert_eq!(name, format!("{ERROR_PREFIX}{tail}"));
    }
}

#[test]
fn a_card_ends_before_network_manager_gives_up() {
    assert_eq!(EXPIRE_AFTER, Duration::from_secs(110));
}

// ---- the gate ----

const GAP: Duration = Duration::from_secs(4);

#[test]
fn the_seventh_in_a_minute_is_refused() {
    let mut gate = Gate::new();
    let mut now = Instant::now();
    for _ in 0..MAX_SHOWN_PER_MINUTE {
        assert_eq!(gate.admit(now), Admission::Show);
        gate.ended(Ending::Answered.outcome(), now);
        now += GAP;
    }
    assert_eq!(gate.admit(now), Admission::Refuse { notice: false });
}

#[test]
fn three_unanswered_start_a_cooldown_with_one_notice() {
    let mut gate = Gate::new();
    let mut now = Instant::now();
    for ending in [Ending::Canceled, Ending::Unshown, Ending::Expired] {
        assert_eq!(gate.admit(now), Admission::Show);
        gate.ended(ending.outcome(), now);
        now += GAP;
    }
    assert_eq!(gate.admit(now), Admission::Refuse { notice: true });
    assert_eq!(gate.admit(now), Admission::Refuse { notice: false });
    assert_eq!(gate.admit(now + BACKOFF_COOLDOWN), Admission::Show);
}

#[test]
fn an_nm_cancel_does_not_count() {
    let mut gate = Gate::new();
    let mut now = Instant::now();
    for ending in [
        Ending::Canceled,
        Ending::NmCanceled,
        Ending::Locked,
        Ending::Canceled,
        Ending::NmCanceled,
    ] {
        assert_eq!(gate.admit(now), Admission::Show);
        gate.ended(ending.outcome(), now);
        now += GAP;
    }
    assert_eq!(gate.admit(now), Admission::Show);
}

#[test]
fn a_fifth_waiting_is_refused() {
    let now = Instant::now();
    let mut gate = Gate::new();
    assert_eq!(gate.admit(now), Admission::Show);
    for _ in 0..MAX_QUEUED {
        assert_eq!(gate.admit(now), Admission::Queue);
    }
    assert_eq!(gate.admit(now), Admission::Refuse { notice: false });
}
