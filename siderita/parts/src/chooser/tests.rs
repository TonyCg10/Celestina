// language-contract: allow-non-english
//! The chooser model's tests: ids, badges, selection, search, updates and the
//! copy the window reads.

use siderita_model::copy;

use super::{
    badge, bounded, display_line, valid_id, Badge, Chooser, Row, MAX_CHOICES, NAME_CHARS,
    SEARCH_FROM,
};

fn row(id: &str, name: &str) -> Row {
    Row {
        id: id.to_owned(),
        name: name.to_owned(),
        badge: None,
    }
}

fn rows(n: usize) -> Vec<Row> {
    (0..n)
        .map(|i| row(&format!("app{i}"), &format!("App {i}")))
        .collect()
}

fn named() -> Vec<Row> {
    let mut list = rows(12);
    list.push(row("grafita", "Grafita"));
    list.push(row("gimp", "GIMP"));
    list
}

#[test]
fn ids() {
    for good in ["org.mozilla.firefox", "vim", "krita_png", "a-b.c_d"] {
        assert!(valid_id(good), "{good}");
    }
    let long = "a".repeat(256);
    for bad in ["", "a/b", "a b", "a\0b", "é", long.as_str()] {
        assert!(!valid_id(bad), "{bad:?}");
    }
    assert!(valid_id(&"a".repeat(255)));
}

#[test]
fn bounded_keeps_512_and_drops_bad_and_repeated_ids() {
    let many: Vec<String> = (0..600).map(|i| format!("app{i}")).collect();
    let kept = bounded(many.clone());
    assert_eq!(kept.len(), MAX_CHOICES);
    assert_eq!(kept[..], many[..MAX_CHOICES]);
    let mixed = ["b", "a/b", "a", "b", "", "c", "a"]
        .map(str::to_owned)
        .to_vec();
    assert_eq!(bounded(mixed), ["b", "a", "c"]);
}

#[test]
fn long_names_are_cut() {
    let hostile = format!("{}\n\u{7}{}", "x".repeat(1000), "y".repeat(1000));
    let line = display_line(&hostile);
    assert!(!line.chars().any(char::is_control));
    assert_eq!(line.chars().count(), NAME_CHARS);
    assert!(line.ends_with('…'));
    assert_eq!(display_line("a\tb\nc"), "abc");
    assert_eq!(display_line("notas.txt"), "notas.txt");
    assert_eq!(display_line("foto\u{202E}gpj.exe"), "fotogpj.exe");
}

#[test]
fn badges() {
    assert_eq!(badge("a", Some("a"), Some("a")), Some(Badge::Default));
    assert_eq!(badge("a", Some("a"), None), Some(Badge::Default));
    assert_eq!(badge("a", Some("b"), Some("a")), Some(Badge::Last));
    assert_eq!(badge("a", None, Some("a")), Some(Badge::Last));
    assert_eq!(badge("a", Some("b"), Some("c")), None);
}

#[test]
fn initial_selection() {
    assert_eq!(Chooser::new(rows(3), Some("app2")).selected(), Some("app2"));
    assert_eq!(Chooser::new(rows(3), Some("gone")).selected(), Some("app0"));
    assert_eq!(Chooser::new(rows(3), None).selected(), Some("app0"));
    assert_eq!(Chooser::new(Vec::new(), None).selected(), None);
}

#[test]
fn arrows_stop_at_the_ends() {
    let mut chooser = Chooser::new(rows(3), None);
    chooser.move_selection(-1);
    assert_eq!(chooser.selected(), Some("app0"));
    chooser.move_selection(1);
    chooser.move_selection(1);
    chooser.move_selection(1);
    assert_eq!(chooser.selected(), Some("app2"));
    chooser.move_selection(-1);
    assert_eq!(chooser.selected(), Some("app1"));
}

#[test]
fn search() {
    assert_eq!(SEARCH_FROM, 8);
    assert!(Chooser::new(rows(14), None).has_search());
    assert!(!Chooser::new(rows(7), None).has_search());

    let mut chooser = Chooser::new(named(), Some("app3"));
    chooser.set_query("gr");
    assert_eq!(chooser.query(), "gr");
    assert_eq!(chooser.visible().len(), 1);
    assert_eq!(chooser.selected(), Some("grafita"));
    chooser.set_query("xyz");
    assert!(chooser.visible().is_empty());
    assert_eq!(chooser.selected(), None);
    chooser.move_selection(1);
    assert_eq!(chooser.selected(), None);
    chooser.set_query("");
    assert_eq!(chooser.visible().len(), 14);
    assert_eq!(chooser.selected(), Some("app3"));
}

#[test]
fn select_only_takes_a_visible_row() {
    let mut chooser = Chooser::new(named(), None);
    chooser.select("gimp");
    assert_eq!(chooser.selected(), Some("gimp"));
    chooser.select("nothing");
    assert_eq!(chooser.selected(), Some("gimp"));
    chooser.set_query("gr");
    chooser.select("gimp");
    assert_eq!(chooser.selected(), Some("grafita"));
}

#[test]
fn updates_keep_the_id() {
    let list = vec![
        row("gimp", "GIMP"),
        row("gmic_qt", "G'MIC"),
        row("zed", "Zed"),
    ];
    let mut chooser = Chooser::new(list, Some("zed"));
    chooser.select("gimp");
    let update = chooser.update(vec![
        row("gimp", "GIMP"),
        row("krita_png", "Krita"),
        row("zed", "Zed"),
    ]);
    assert_eq!(chooser.selected(), Some("gimp"));
    assert_eq!(update.entered, ["krita_png"]);
    assert_eq!(update.left, ["gmic_qt"]);

    // The selected app left: the last choice, else the first row.
    chooser.update(vec![row("krita_png", "Krita"), row("zed", "Zed")]);
    assert_eq!(chooser.selected(), Some("zed"));
    let mut chooser = Chooser::new(vec![row("a", "A"), row("b", "B")], None);
    chooser.select("b");
    chooser.update(vec![row("a", "A"), row("c", "C")]);
    assert_eq!(chooser.selected(), Some("a"));
    chooser.update(Vec::new());
    assert_eq!(chooser.selected(), None);
}

#[test]
fn copy_of_the_chooser() {
    assert_eq!(
        copy::chooser_subtitle(Some("Documento de texto"), "text/plain"),
        "Documento de texto · text/plain"
    );
    assert_eq!(copy::chooser_subtitle(None, "model/stl"), "model/stl");
    assert_eq!(
        copy::chooser_title_link("example.org"),
        "Abrir example.org con"
    );
    assert_eq!(
        copy::chooser_no_match("xyz"),
        "Ninguna aplicación coincide con «xyz»."
    );
    assert_eq!(copy::chooser_requester("Floorp"), "Lo pide Floorp");
    assert_eq!(copy::CHOOSER_WINDOW_TITLE, "Abrir con");
    assert_eq!(copy::OPEN_WITH_LAST_BADGE, "la última vez");
    assert_eq!(
        copy::CHOOSER_EMPTY,
        "Ninguna aplicación instalada abre este tipo de archivo."
    );
    assert_eq!(copy::CHOOSER_SEARCH_PLACEHOLDER, "Buscar aplicación");
    assert_eq!(copy::CHOOSER_STORE, "Buscar en la tienda");
}
