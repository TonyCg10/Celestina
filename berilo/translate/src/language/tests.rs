// language-contract: allow-non-english
//! The language of a page, by samples in several languages.

use super::*;

const ENGLISH: &str = "The lighthouse stood at the end of the long pier, and every evening the \
    keeper climbed the stairs to light the lamp before the boats came home from the sea.";
const SPANISH: &str = "El faro se alzaba al final del largo muelle, y cada tarde el farero subía \
    las escaleras para encender la lámpara antes de que los barcos volvieran del mar.";

fn lang(code: &str) -> Option<Lang> {
    Lang::of(code)
}

#[test]
fn the_pages_word_is_taken_when_its_text_agrees_or_is_short() {
    assert_eq!(page_language(Some("en-US"), ENGLISH), lang("en"));
    assert_eq!(page_language(Some("fr"), "Accueil"), lang("fr"));
    assert_eq!(page_language(Some("fr"), ""), lang("fr"));
}

#[test]
fn a_page_without_a_language_is_read() {
    for said in [None, Some(""), Some("und"), Some("{{ lang }}"), Some("x")] {
        assert_eq!(page_language(said, SPANISH), lang("es"), "{said:?}");
    }
    assert_eq!(page_language(None, "OK"), None);
    assert_eq!(page_language(None, "12345 67890 !!! ..."), None);
}

#[test]
fn a_text_that_disagrees_wins() {
    assert_eq!(page_language(Some("en"), SPANISH), lang("es"));
    assert_eq!(page_language(Some("es"), ENGLISH), lang("en"));
    // Named and not translated, but its text is.
    assert_eq!(page_language(Some("cy"), ENGLISH), lang("en"));
}

#[test]
fn a_language_the_reader_does_not_know_keeps_the_pages_word() {
    let galician = "O faro erguíase ao final do longo peirao, e cada tarde o fareiro subía as \
        escaleiras para acender a lámpada antes de que os barcos volvesen do mar.";
    assert_eq!(page_language(Some("gl"), galician), lang("gl"));
    // Irish is neither translated nor known to the reader.
    assert_eq!(page_language(Some("ga"), ENGLISH), None);
}

#[test]
fn close_languages_do_not_overrule_the_page() {
    let norwegian = "Fyret sto ved enden av den lange brygga, og hver kveld gikk fyrvokteren opp \
        trappene for å tenne lampen før båtene kom hjem fra havet.";
    assert_eq!(page_language(Some("da"), norwegian), lang("da"));
}

#[test]
fn tags_as_pages_write_them() {
    for (tag, code) in [
        ("EN", "en"),
        (" pt_BR ", "pt"),
        ("zh", "zh-Hans"),
        ("zh-CN", "zh-Hans"),
        ("zh-TW", "zh-Hant"),
        ("zh-Hant-HK", "zh-Hant"),
        ("zh-Hans-HK", "zh-Hans"),
        ("no", "nb"),
        ("iw", "he"),
    ] {
        assert_eq!(Lang::from_tag(tag), lang(code), "{tag}");
    }
    for tag in ["", "e", "english", "zxx", "ñ", "12"] {
        assert_eq!(Lang::from_tag(tag), None, "{tag}");
    }
}

#[test]
fn every_language_of_the_reader_has_its_place() {
    for read in Read::all() {
        let here = LANGS.iter().any(|(_, r)| *r == Some(*read));
        let there = OTHERS.iter().any(|(_, r)| r == read);
        assert!(here || there, "{read:?}");
    }
}
