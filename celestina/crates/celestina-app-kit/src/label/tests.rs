//! The label text's tests: how the name, the reason and the key join.
use super::*;

#[test]
fn label_text_joins_name_reason_and_key() {
    let label = Label::new("Kill").off_because("Pick a process").key("Del");
    assert_eq!(label.text(false), "Kill · Pick a process · Del");
    assert_eq!(Label::new("Kill").key("Del").text(true), "Kill · Del");
    assert_eq!(Label::new("Kill").text(true), "Kill");
    assert_eq!(Label::owned(String::from("Mouse")).text(true), "Mouse");
}

#[test]
fn the_reason_shows_only_while_disabled() {
    let label = Label::new("Kill").off_because("Pick a process");
    assert_eq!(label.text(true), "Kill");
    assert_eq!(label.text(false), "Kill · Pick a process");
}

fn style() -> celestina_paint::TextStyle {
    celestina_paint::TextStyle {
        size: 12.0,
        weight: celestina_paint::Weight::Regular,
        tabular: false,
        role: celestina_paint::Role::TextHi,
    }
}

#[test]
fn the_walk_finds_an_icon_control_with_no_label() {
    use celestina_ui::{view, Key};
    let bare = view::row(Key::named("bare"))
        .interactive()
        .child(view::icon(Key::named("glyph"), "gauge", 16.0));
    assert_eq!(icon_labels(&bare).unlabelled, [Key::named("bare")]);
    let named = icon_labels(&bare.clone().label("Name"));
    assert_eq!((named.labelled, named.unlabelled.len()), (1, 0));
    // A control that shows words needs no label.
    let worded = bare.child(view::text(Key::named("words"), "Words", style()));
    assert_eq!(icon_labels(&worded), IconLabels::default());
}
