//! The secret card's view: its words by kind, one field per secret, the
//! quote, and which button acts in each phase.

use celestina_shell::nm_secrets::Eap;
use celestina_ui::ViewKind;

use super::*;
use crate::polkit::view::field_probe;

const SIZE: (f32, f32) = (1280.0, 800.0);

fn fact(label: FactLabel, value: FactValue) -> Fact {
    Fact {
        label,
        value,
        mono: false,
    }
}

fn spec(key: &str, label: FieldLabel) -> FieldSpec {
    FieldSpec {
        key: key.to_owned(),
        label,
        digits_only: false,
        max_chars: 64,
    }
}

fn request(kind: Kind, facts: Vec<Fact>, fields: Vec<FieldSpec>) -> Request {
    Request {
        path: "/connection/1".to_owned(),
        setting: "setting".to_owned(),
        kind,
        name: Some("Office".to_owned()),
        facts,
        fields,
        quote: None,
        hints: Vec::new(),
        request_new: false,
        interactive: true,
        no_errors: false,
    }
}

fn wifi() -> Request {
    request(
        Kind::WifiPersonal { sae: false },
        vec![
            fact(FactLabel::Network, FactValue::Text("Office".to_owned())),
            fact(
                FactLabel::Security,
                FactValue::Security(Security::Wpa2Personal),
            ),
        ],
        vec![spec("psk", FieldLabel::Password)],
    )
}

fn vpn() -> Request {
    request(
        Kind::Vpn {
            service: "org.example.vpn".to_owned(),
        },
        vec![
            fact(FactLabel::Vpn, FactValue::Text("Office".to_owned())),
            Fact {
                mono: true,
                ..fact(
                    FactLabel::Type,
                    FactValue::Text("org.example.vpn".to_owned()),
                )
            },
            fact(FactLabel::User, FactValue::Text("ada".to_owned())),
        ],
        vec![
            spec("password", FieldLabel::Password),
            spec("otp", FieldLabel::Plugin("One-time code".to_owned())),
        ],
    )
}

fn sim() -> Request {
    request(
        Kind::SimPin,
        vec![fact(FactLabel::Connection, FactValue::Unnamed)],
        vec![spec("pin", FieldLabel::Pin)],
    )
}

fn model(request: &Request) -> CardModel<'_> {
    CardModel {
        request,
        fields: vec![SecretFieldState::Empty; request.fields.len()],
        error: None,
        focus: Focus::Field(0),
        phase: Phase::Asking,
        spin: 0.0,
    }
}

fn typed(dots: usize) -> SecretFieldState {
    SecretFieldState::HasContent { dots }
}

fn card_of(model: &CardModel<'_>) -> View {
    card_surface(&Theme::dark(), SIZE, model)
}

fn text(view: &View, key: &str) -> Option<String> {
    match &field_probe::find(view, Key::named(key))?.kind {
        ViewKind::Text { text, .. } => Some(text.clone()),
        _ => None,
    }
}

fn has(view: &View, key: &str) -> bool {
    field_probe::find(view, Key::named(key)).is_some()
}

/// The facts as the card shows them: each label, its value and whether the
/// value is monospaced.
fn shown_facts(request: &Request) -> Vec<(String, String, bool)> {
    let view = card_of(&model(request));
    (0..)
        .map_while(|index| {
            let label = text(&view, &format!("nm-secret-fact-{index}-label"))?;
            let node = field_probe::find(&view, Key::named(&format!("nm-secret-fact-{index}")))?;
            match &node.kind {
                ViewKind::Text { text, style, .. } => {
                    Some((label, text.clone(), style.weight == Weight::Mono))
                }
                _ => None,
            }
        })
        .collect()
}

#[test]
fn one_field_per_secret_with_its_label() {
    let request = vpn();
    let view = card_of(&model(&request));
    assert_eq!(
        text(&view, "nm-secret-field-0-label").as_deref(),
        Some(copy::NMS_FIELD_PASSWORD)
    );
    assert_eq!(
        text(&view, "nm-secret-field-1-label").as_deref(),
        Some("One-time code")
    );
    assert!(field_probe::find(&view, field_key(0)).is_some());
    assert!(field_probe::find(&view, field_key(1)).is_some());
    assert!(field_probe::find(&view, field_key(2)).is_none());

    for (label, words) in [
        (FieldLabel::WepKey, copy::NMS_FIELD_WEP),
        (FieldLabel::PrivateKeyPassword, copy::NMS_FIELD_PRIVATE_KEY),
        (FieldLabel::Pin, copy::NMS_FIELD_PIN),
    ] {
        assert_eq!(field_label(&label), words);
    }
}

#[test]
fn a_field_shows_dots_and_the_pin_its_own_placeholder() {
    let request = sim();
    let mut model = model(&request);
    assert_eq!(
        field_probe::shown(&card_of(&model), field_key(0)).as_deref(),
        Some(copy::NMS_FIELD_PIN_PLACEHOLDER)
    );
    model.fields = vec![typed(5)];
    assert_eq!(field_probe::dots(&card_of(&model), field_key(0)), 5);
}

#[test]
fn facts_follow_the_kind() {
    let row = |label: &str, value: &str, mono| (label.to_owned(), value.to_owned(), mono);
    assert_eq!(
        shown_facts(&wifi()),
        vec![
            row(copy::NMS_FACT_NETWORK, "Office", false),
            row(copy::NMS_FACT_SECURITY, copy::NMS_WPA2_PERSONAL, false),
        ]
    );
    assert_eq!(
        shown_facts(&vpn()),
        vec![
            row(copy::NMS_FACT_VPN, "Office", false),
            row(copy::NMS_FACT_TYPE, "org.example.vpn", true),
            row(copy::NMS_FACT_USER, "ada", false),
        ]
    );
    assert_eq!(
        shown_facts(&sim()),
        vec![row(copy::NMS_FACT_CONNECTION, copy::NET_UNNAMED, false)]
    );
    assert_eq!(fact_label(FactLabel::Identity), copy::NMS_FACT_IDENTITY);
    for (security, words) in [
        (Security::Wpa3Personal, copy::NMS_WPA3_PERSONAL.to_owned()),
        (Security::Wep, copy::NET_WEP.to_owned()),
        (
            Security::Wpa2Enterprise(Eap::Peap),
            copy::nms_wpa2_enterprise("PEAP"),
        ),
    ] {
        assert_eq!(fact_value(&FactValue::Security(security)), words);
    }
}

#[test]
fn the_title_the_glyph_and_the_main_button_follow_the_kind() {
    let cases = [
        (
            Kind::WifiPersonal { sae: true },
            copy::NMS_TITLE_WIFI,
            "wifi",
            copy::NMS_CONNECT,
        ),
        (
            Kind::WifiWep { index: 0 },
            copy::NMS_TITLE_WIFI,
            "wifi",
            copy::NMS_CONNECT,
        ),
        (
            Kind::Enterprise { eap: Eap::Peap },
            copy::NMS_TITLE_ENTERPRISE,
            "key",
            copy::NMS_CONNECT,
        ),
        (
            Kind::EnterpriseTls,
            copy::NMS_TITLE_ENTERPRISE,
            "key",
            copy::NMS_CONNECT,
        ),
        (
            Kind::Vpn {
                service: String::new(),
            },
            copy::NMS_TITLE_VPN,
            "lock",
            copy::NMS_CONNECT,
        ),
        (Kind::SimPin, copy::NMS_TITLE_SIM, "hash", copy::NMS_UNLOCK),
        (
            Kind::Other {
                conn_type: String::new(),
            },
            copy::NMS_TITLE_OTHER,
            "shield",
            copy::NMS_CONNECT,
        ),
    ];
    for (kind, title, icon, main) in cases {
        let request = Request { kind, ..wifi() };
        let model = model(&request);
        assert_eq!(model.title(), title);
        assert_eq!(model.main_label(), main);
        assert_eq!(glyph(&request.kind), icon);
        assert_eq!(
            has(&card_of(&model), "nm-secret-body"),
            request.kind == Kind::SimPin
        );
    }
}

#[test]
fn the_quote_is_labelled_lo_que_dice_el_servidor() {
    let mut request = vpn();
    assert!(!has(&card_of(&model(&request)), "nm-secret-quote-block"));
    request.quote = Some("Enter Authenticator Code".to_owned());
    let view = card_of(&model(&request));
    assert_eq!(
        text(&view, "nm-secret-quote-label").as_deref(),
        Some(copy::NMS_QUOTE_LABEL)
    );
    assert_eq!(
        text(&view, "nm-secret-quote").as_deref(),
        Some("Enter Authenticator Code")
    );
}

#[test]
fn the_error_is_under_the_first_field_and_a_sim_has_its_own() {
    let request = vpn();
    let mut card = model(&request);
    for (error, words) in [
        (CardError::SavedFailed, copy::NMS_SAVED_FAILED),
        (CardError::Wrong, copy::NMS_WRONG),
    ] {
        card.error = Some(error);
        let view = card_of(&card);
        assert_eq!(
            field_probe::error(&view, field_key(0)).as_deref(),
            Some(words)
        );
        assert_eq!(field_probe::error(&view, field_key(1)), None);
    }
    let request = sim();
    let mut card = model(&request);
    for (error, words) in [
        (CardError::SavedFailed, copy::NMS_PIN_SAVED_FAILED),
        (CardError::Wrong, copy::NMS_PIN_WRONG),
    ] {
        card.error = Some(error);
        assert_eq!(card.error_line(), Some(words));
    }
}

#[test]
fn each_phase_says_what_it_does_and_which_buttons_act() {
    let request = wifi();
    let mut card = model(&request);
    card.fields = vec![typed(8)];
    assert_eq!((card.status(), card.can_cancel()), (None, true));
    assert!(card.ready());
    let interactive = |model: &CardModel<'_>, key: Key| {
        field_probe::find(&card_of(model), key).map(|node| node.interactive)
    };
    assert_eq!(interactive(&card, main_key()), Some(true));
    assert!(!has(&card_of(&card), "nm-secret-status"));

    card.phase = Phase::Preparing;
    assert_eq!(card.status(), Some(copy::NMS_PREPARING));
    assert!(!card.ready() && !card.can_cancel());
    assert_eq!(interactive(&card, cancel_key()), Some(false));
    assert!(!has(&card_of(&card), "nm-secret-spinner"));

    card.phase = Phase::Waiting;
    assert_eq!(card.status(), Some(copy::NMS_CONNECTING));
    assert!(!card.ready() && card.can_cancel());
    assert_eq!(interactive(&card, cancel_key()), Some(true));
    assert_eq!(interactive(&card, main_key()), Some(false));
    assert_eq!(interactive(&card, field_key(0)), Some(false));
    assert!(has(&card_of(&card), "nm-secret-spinner"));
    assert_eq!(card.parts(), vec![Focus::Cancel]);

    let request = sim();
    let mut card = model(&request);
    card.phase = Phase::Waiting;
    assert_eq!(card.status(), Some(copy::NMS_UNLOCKING));
}
