//! What the four credential prompts (polkit, keyring, NetworkManager secret,
//! access) share on screen: keys, focus order, neutral glyph, dialog buttons.

use std::time::Instant;

use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::{Role, TextStyle, Theme};
use celestina_shell::access::{Choice, Identity, Kind, Request};
use celestina_shell::keyring::prompter::{PromptKind, PromptText};
use celestina_shell::nm_secrets;
use celestina_ui::{Key, SecretFieldState, Tree, View, ViewKind};

use crate::{access, keyring, nm_secrets::view as nm, polkit};

const SIZE: (f32, f32) = (1280.0, 800.0);

fn built(f: impl FnOnce(&Theme, &ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let look = SurfaceLook {
        theme: &theme,
        size: SIZE,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &Tree::new(true, &theme), Instant::now(), |cx| {
        f(&theme, cx)
    })
}

/// The keys of `view` among `wanted`, in tree order.
fn order(view: &View, wanted: &[Key]) -> Vec<Key> {
    let mut found = wanted
        .contains(&view.key)
        .then_some(view.key)
        .into_iter()
        .collect::<Vec<_>>();
    for child in &view.children {
        found.extend(order(child, wanted));
    }
    found
}

/// The glyph is neutral and the buttons close the card, in `keys`' order.
fn check(card: &View, glyph: &str, keys: &[Key]) {
    assert_eq!(order(card, keys), keys);
    let node = polkit::view::field_probe::find(card, Key::named(glyph)).expect("glyph");
    assert!(matches!(
        node.kind,
        ViewKind::Icon { tint: Some(tint), .. } if tint == Role::TextHi
    ));
}

#[test]
fn each_prompt_keeps_its_keys_and_focus() {
    let model = polkit::view::CardModel {
        message: "Run a program",
        action_id: "org.example.run",
        account: "ada",
        pam_prompt: None,
        pam_line: None,
        failure: None,
        field: SecretFieldState::Empty,
        focus: polkit::view::Focus::Field,
        phase: polkit::view::Phase::Asking,
    };
    check(
        &built(|theme, cx| polkit::view::card(theme, &model, cx)),
        "polkit-glyph",
        &[
            polkit::view::field_key(),
            polkit::view::cancel_key(),
            polkit::view::authenticate_key(),
        ],
    );
    assert_eq!(
        polkit::view::Focus::Field.next(),
        polkit::view::Focus::Authenticate
    );

    let text = PromptText {
        password_new: true,
        choice_offered: true,
        ..PromptText::default()
    };
    let model = keyring::view::CardModel {
        kind: PromptKind::Password,
        text: &text,
        field1: SecretFieldState::Empty,
        field2: SecretFieldState::Empty,
        same: true,
        chosen: false,
        focus: keyring::view::Focus::Field1,
        phase: keyring::view::Phase::Asking,
    };
    check(
        &built(|theme, cx| keyring::view::card(theme, &model, cx)),
        "keyring-glyph",
        &[
            keyring::view::field1_key(),
            keyring::view::field2_key(),
            keyring::view::choice_row_key(),
            keyring::view::cancel_key(),
            keyring::view::continue_key(),
        ],
    );
    use keyring::view::Focus as K;
    assert_eq!(
        model.parts(),
        [K::Field1, K::Field2, K::Choice, K::Continue, K::Cancel]
    );

    let request = nm_secrets::Request {
        path: "/connection/1".to_owned(),
        setting: "setting".to_owned(),
        kind: nm_secrets::Kind::SimPin,
        name: None,
        facts: Vec::new(),
        fields: vec![nm_secrets::FieldSpec {
            key: "pin".to_owned(),
            label: nm_secrets::FieldLabel::Pin,
            digits_only: true,
            max_chars: 8,
        }],
        quote: None,
        hints: Vec::new(),
        request_new: false,
        interactive: true,
        no_errors: false,
    };
    let model = nm::CardModel {
        request: &request,
        fields: vec![SecretFieldState::Empty],
        error: None,
        focus: nm::Focus::Field(0),
        phase: nm::Phase::Asking,
        spin: 0.0,
    };
    check(
        &built(|theme, cx| nm::card(theme, &model, cx)),
        "nm-secret-glyph",
        &[nm::field_key(0), nm::cancel_key(), nm::main_key()],
    );
    assert_eq!(
        model.parts(),
        [nm::Focus::Field(0), nm::Focus::Cancel, nm::Focus::Main]
    );

    let request = access_request(Vec::new());
    let model = access_model(&request);
    check(
        &built(|theme, cx| access::view::card(theme, &model, cx)),
        "access-glyph",
        &[access::view::deny_key(), access::view::grant_key()],
    );
    use access::view::Focus as A;
    assert_eq!(model.parts(), [A::Deny, A::Grant]);
}

fn access_request(choices: Vec<Choice>) -> Request {
    Request {
        identity: Identity::Host,
        kind: Kind::Camera,
        modal: true,
        choices,
    }
}

fn access_model(request: &Request) -> access::view::CardModel<'_> {
    access::view::CardModel {
        request,
        focus: access::view::Focus::Deny,
        phase: access::view::Phase::Asking,
        guard: false,
    }
}

#[test]
fn long_picks_stay_inside_the_access_card() {
    let long = "a very long option label that no segment can hold".to_owned();
    let request = access_request(vec![Choice::Pick {
        id: "p".to_owned(),
        label: "Device".to_owned(),
        options: vec![("a".to_owned(), long.clone()), ("b".to_owned(), long)],
        selected: 0,
    }]);
    let model = access_model(&request);
    let view = built(|theme, cx| access::view::card_surface_in(theme, SIZE, &model, true, cx));
    let theme = Theme::dark();
    let mut tree = Tree::new(true, &theme);
    tree.apply(view, Instant::now());
    tree.layout_measured(SIZE, |s: &str, _: &TextStyle, max: Option<f32>| {
        let width = 7.0 * s.chars().count() as f32;
        (max.map_or(width, |max| width.min(max)), 16.0)
    });
    let rect = |key| tree.node_by_key(key).map(|id| tree.rect(id)).expect("node");
    let card = rect(access::view::card_key());
    for index in 0..2 {
        let segment = rect(celestina_app::controls::segment_key(
            &access::view::choice_key(0),
            index,
        ));
        assert!(
            segment.x >= card.x && segment.x + segment.w <= card.x + card.w,
            "{segment:?} in {card:?}"
        );
    }
}
