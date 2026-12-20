//! Bottle slug tests.

use pirita_core::BottleSlug;

#[test]
fn slug_from_name() {
    assert_eq!(BottleSlug::from_name("Juegos-DW").as_str(), "juegos-dw");
    assert_eq!(
        BottleSlug::from_name("  My  Games!! 2 ").as_str(),
        "my-games-2"
    );
    assert_eq!(BottleSlug::from_name("\u{d1}and\u{fa}").as_str(), "and");
}

#[test]
fn empty_name_falls_back() {
    assert_eq!(BottleSlug::from_name("").as_str(), "bottle");
    assert_eq!(BottleSlug::from_name("***").as_str(), "bottle");
}

#[test]
fn parse_rejects_path_tricks() {
    assert!(BottleSlug::parse("../x").is_err());
    assert!(BottleSlug::parse("A").is_err());
    assert!(BottleSlug::parse("").is_err());
    assert!(BottleSlug::parse("ok-1").is_ok());
}
