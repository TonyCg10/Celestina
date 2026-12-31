//! What a list of programs hides and why it is empty.

use std::path::Path;

use pirita_core::{Activity, BottleSlug, Home, ListSection};
use pirita_io::library::Library;
use pirita_io::listing::{why_empty, Empty, Scope};

use crate::library::{bottle_file, entry, program};

fn juegos(programs: Vec<pirita_core::Program>) -> Library {
    Library {
        entries: vec![entry(
            Path::new("/b/juegos"),
            bottle_file("Juegos", programs),
        )],
    }
}

#[test]
fn an_empty_list_says_why() {
    let none = juegos(Vec::new());
    let mut out = program("h", "Oculto", Home::Loose);
    out.hidden_in = ListSection::ALL.into();
    let all_hidden = juegos(vec![out]);
    let why = |library: &Library, scope: &Scope, query: &str| {
        why_empty(library, scope, &Activity::default(), query)
    };
    let bottle = Scope::Bottle(BottleSlug::from_name("Juegos"));
    for scope in [Scope::Everything, Scope::Loose] {
        assert_eq!(why(&none, &scope, ""), Empty::Library);
    }
    assert_eq!(why(&none, &bottle, ""), Empty::Scope);
    assert_eq!(why(&all_hidden, &Scope::Loose, ""), Empty::Scope);
    for scope in [Scope::Everything, bottle] {
        assert_eq!(why(&all_hidden, &scope, ""), Empty::Hidden(1));
    }
    assert_eq!(why(&all_hidden, &Scope::Everything, "x"), Empty::NoMatch);
}
