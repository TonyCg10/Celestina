//! What a comparison fetches and lets through, for each thing that can be seen of a candidate.

use super::*;

const SHOWN: &str = "https://a.example/f-800x450.jpg";
const FULL: &str = "https://a.example/f.jpg";
const OTHER: &str = "https://cdn.example/o.jpg";

fn one(url: &str, kind: Kind) -> Candidate {
    let url = url.to_owned();
    Candidate { url, kind }
}

fn sample(size: (u32, u32), grey: u8) -> Look {
    let grey = Box::new([grey; GREY_LEN]);
    Ok(Sample { size, grey })
}

/// A comparison of `candidates` and the addresses it asked for; the n-th is
/// sample n.
fn started(candidates: Vec<Candidate>) -> (Comparison, Vec<String>) {
    let search = Search {
        shown: SHOWN.to_owned(),
        width: 800,
        height: 450,
        link: None,
        named: Vec::new(),
        page: Vec::new(),
    };
    let mut asked = Vec::new();
    let comparison = Comparison::start(search, candidates, |url| {
        asked.push(url.to_owned());
        asked.len() as u32
    });
    (comparison, asked)
}

/// What passes of `FULL` (a rewrite) and `OTHER` (a rule) after `looks` of
/// the shown one and of each.
fn passed(looks: [Option<Look>; 3]) -> Vec<String> {
    let (mut c, _) = started(vec![one(FULL, Kind::Rewrite), one(OTHER, Kind::Rules)]);
    for (id, look) in (1..).zip(looks) {
        if let Some(look) = look {
            assert!(c.heard(id, &look));
        }
    }
    c.answer().into_iter().map(|(url, _)| url).collect()
}

const BIG: (u32, u32) = (1600, 900);
const SMALL: (u32, u32) = (800, 450);

#[test]
fn what_the_page_names_passes_without_a_fetch() {
    let (c, asked) = started(vec![one(FULL, Kind::Link), one(OTHER, Kind::Srcset)]);
    assert!(asked.is_empty());
    assert!(c.settled());
    assert_eq!(c.answer().len(), 2);
}

#[test]
fn four_candidates_are_fetched_with_one_of_each_kind_first() {
    let named = |kind, n: u32| one(&format!("https://a.example/{kind:?}{n}"), kind);
    let mut all = vec![named(Kind::Link, 0)];
    for kind in [Kind::LinkedPage, Kind::Rewrite, Kind::Rules] {
        all.extend((0..3).map(|n| named(kind, n)));
    }
    let (c, asked) = started(all);
    assert_eq!(
        asked,
        [
            SHOWN,
            "https://a.example/LinkedPage0",
            "https://a.example/Rewrite0",
            "https://a.example/Rules0",
            "https://a.example/LinkedPage1",
        ]
    );
    assert_eq!(c.pending(), [1, 2, 3, 4, 5]);
    // The rest were not fetched, so they never pass.
    assert_eq!(
        c.answer(),
        [("https://a.example/Link0".to_owned(), Kind::Link)]
    );
}

#[test]
fn a_different_picture_never_passes_whatever_its_name() {
    let seen = [(SMALL, 90), (BIG, 200), (BIG, 95)];
    let looks = seen.map(|(size, grey)| Some(sample(size, grey)));
    assert_eq!(passed(looks), [OTHER]);
    // The same grey in another shape.
    let looks = [(SMALL, 90), ((900, 900), 90), (BIG, 90)];
    let looks = looks.map(|(size, grey)| Some(sample(size, grey)));
    assert_eq!(passed(looks), [OTHER]);
}

#[test]
fn what_answers_no_picture_never_passes() {
    let none = || Some(Err(Unseen::NoPicture));
    assert!(passed([Some(sample(SMALL, 90)), none(), none()]).is_empty());
    assert!(passed([none(), none(), none()]).is_empty());
}

#[test]
fn without_both_samples_only_the_same_file_name_passes() {
    let unknown = || Some(Err(Unseen::Unknown));
    assert_eq!(
        passed([Some(sample(SMALL, 90)), unknown(), unknown()]),
        [FULL]
    );
    assert_eq!(passed([None, None, None]), [FULL]);
    for shown in [unknown(), Some(Err(Unseen::NoPicture)), None] {
        let looks = [shown.clone(), Some(sample(BIG, 90)), Some(sample(BIG, 90))];
        assert_eq!(passed(looks), [FULL]);
        // Seen, and not of the shape the page shows.
        let looks = [shown, Some(sample((900, 900), 90)), None];
        assert!(passed(looks).is_empty());
    }
}

#[test]
fn a_sample_is_heard_once_and_only_by_its_search() {
    let (mut c, _) = started(vec![one(FULL, Kind::Rewrite)]);
    assert!(!c.settled());
    assert!(!c.heard(7, &sample(BIG, 1)));
    assert!(c.heard(2, &sample(BIG, 1)));
    assert!(!c.heard(2, &sample(BIG, 2)));
    assert_eq!(c.pending(), [1]);
    assert!(c.heard(1, &sample(SMALL, 1)));
    assert!(c.settled());
    assert_eq!(c.answer().len(), 1);
}

#[test]
fn an_engine_that_samples_nothing_settles_at_once() {
    let search = Search {
        shown: SHOWN.to_owned(),
        width: 800,
        height: 450,
        link: None,
        named: Vec::new(),
        page: Vec::new(),
    };
    let all = vec![one(FULL, Kind::Rewrite), one(OTHER, Kind::Rules)];
    let mut c = Comparison::start(search, all, |_| 0);
    assert!(c.settled());
    assert!(!c.heard(0, &sample(BIG, 1)));
    assert_eq!(c.answer(), [(FULL.to_owned(), Kind::Rewrite)]);
}

#[test]
fn the_mean_difference_rounds_up() {
    let (Ok(flat), Ok(mut other)) = (sample(BIG, 10), sample(BIG, 22)) else {
        unreachable!("samples");
    };
    assert_eq!(flat.mean_diff(&other), 12);
    other.grey[0] = 23;
    assert_eq!(flat.mean_diff(&other), 13);
    let (Ok(black), Ok(white)) = (sample(BIG, 0), sample(BIG, 255)) else {
        unreachable!("samples");
    };
    assert_eq!(black.mean_diff(&white), 255);
}
