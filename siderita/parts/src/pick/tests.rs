//! The portal options read from another process: bounds, mnemonics, filters,
//! the current file and the choices' state.

use std::path::PathBuf;

use zbus::zvariant::{OwnedValue, Value};

use super::{
    choices::{choice_key, Choosing, Press},
    options::{self, Options},
};

fn options_of(entries: Vec<(&str, Value<'_>)>) -> Options {
    entries
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_owned(), OwnedValue::try_from(value).ok()?)))
        .collect()
}

fn pairs(n: usize) -> Vec<(String, String)> {
    (0..n).map(|i| (format!("o{i}"), "x".repeat(400))).collect()
}

#[test]
fn mnemonics_go() {
    assert_eq!(options::strip_mnemonic("_Abrir"), "Abrir");
    assert_eq!(options::strip_mnemonic("a__b"), "a_b");
    assert_eq!(options::strip_mnemonic("fin_"), "fin");
}

/// A choice as the portal sends it: id, label, options and the selected id.
type RawChoice = (String, String, Vec<(String, String)>, String);

#[test]
fn too_many_choices_are_bounded() {
    let mut list: Vec<RawChoice> = vec![
        ("y".repeat(300), "Long id".into(), Vec::new(), "true".into()),
        (
            "gone".into(),
            "All ids long".into(),
            vec![("z".repeat(300), "a".into())],
            String::new(),
        ),
    ];
    list.extend((0..40).map(|i| (format!("c{i}"), "_L".repeat(600), pairs(100), "nope".into())));
    let kept = options::choices(&options_of(vec![("choices", Value::from(list))]));
    // The first 16 are read; two of them have ids too long to answer with.
    assert_eq!(kept.len(), 14);
    assert!(kept.iter().all(|c| c.options.len() == 64));
    assert!(kept.iter().all(|c| c.label.chars().count() <= 256));
    assert!(kept[0].options[0].1.chars().count() == 256);
    assert_eq!(kept[0].selected, "o0");
}

#[test]
fn a_choice_toggles_and_takes_a_menu_row() {
    let list = vec![
        (
            "enc",
            "_Latin",
            vec![("utf8", "UTF-8"), ("l1", "Latin-1")],
            "",
        ),
        ("ro", "Read only", Vec::new(), "junk"),
    ];
    let list: Vec<RawChoice> = list
        .into_iter()
        .map(|(a, b, c, d)| {
            let c = c.into_iter().map(|(a, b)| (a.into(), b.into())).collect();
            (a.into(), b.into(), c, d.into())
        })
        .collect();
    let mut choosing = Choosing::new(options::choices(&options_of(vec![(
        "choices",
        Value::from(list),
    )])));
    let answer = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(
        choosing.picked(),
        [answer("enc", "utf8"), answer("ro", "false")]
    );
    assert!(matches!(
        choosing.press(choice_key(1)),
        Some(Press::Toggled)
    ));
    let rows = match choosing.press(choice_key(0)) {
        Some(Press::Menu(0, items)) => items.len(),
        _ => 0,
    };
    assert_eq!(rows, 2);
    choosing.picked_option(0, 1);
    choosing.picked_option(0, 9);
    assert_eq!(
        choosing.picked(),
        [answer("enc", "l1"), answer("ro", "true")]
    );
}

#[test]
fn a_current_filter_not_listed_is_added() {
    let png = ("Png".to_owned(), vec![(0u32, "*.png".to_owned())]);
    let text = ("Text".to_owned(), vec![(0u32, "*.txt".to_owned())]);
    let asked = options_of(vec![
        ("filters", Value::from(vec![png.clone()])),
        ("current_filter", Value::from(text.clone())),
    ]);
    let got = options::filtering(&asked);
    assert_eq!(got.wire, [png.clone(), text]);
    assert_eq!(got.current.as_ref(), got.filters.get(1));
    let listed = options_of(vec![
        ("filters", Value::from(vec![png.clone()])),
        ("current_filter", Value::from(png)),
    ]);
    assert_eq!(options::filtering(&listed).filters.len(), 1);
}

#[test]
fn only_a_sane_current_file_and_parent_are_taken() {
    let file = |bytes: &[u8]| {
        options::current_file(&options_of(vec![(
            "current_file",
            Value::from(bytes.to_vec()),
        )]))
    };
    assert_eq!(file(b"/a/b.txt\0junk"), Some(PathBuf::from("/a/b.txt")));
    assert_eq!(file(b"rel.txt\0"), None);
    assert_eq!(file(&[b'/'; 5000]), None);
    assert_eq!(
        options::parent_handle("wayland:ab").as_deref(),
        Some("wayland:ab")
    );
    let long = format!("wayland:{}", "a".repeat(600));
    for word in ["", "wayland:", "x11:1", long.as_str()] {
        assert_eq!(options::parent_handle(word), None);
    }
}
