//! The zoom's rewrites, the order of its candidates and when two pictures are one.

use super::*;

const SHOWN: &str = "https://a.example/f-800x450.jpg";

fn search(named: &[&str], page: &[&str]) -> Search {
    let owned = |list: &[&str]| list.iter().map(|u| (*u).to_owned()).collect();
    Search {
        shown: SHOWN.to_owned(),
        width: 800,
        height: 450,
        link: None,
        named: owned(named),
        page: owned(page),
    }
}

fn linked(link: &str, named: &[&str], page: &[&str]) -> Search {
    Search {
        link: Some(link.to_owned()),
        ..search(named, page)
    }
}

fn ordered(search: &Search, rewritten: &[&str], remembered: Option<Kind>) -> Vec<(String, Kind)> {
    let rewritten = rewritten.iter().map(|u| (*u).to_owned()).collect();
    order(search, rewritten, remembered)
        .into_iter()
        .map(|c| (c.url, c.kind))
        .collect()
}

fn pair(url: &str, kind: Kind) -> (String, Kind) {
    (url.to_owned(), kind)
}

#[test]
fn order_names_each_kind_and_tries_them_in_turn() {
    let search = linked(
        "https://a.example/big.JPG?v=1",
        &["https://a.example/set.webp"],
        &["https://a.example/og"],
    );
    let rewritten = ["https://cdn.example/o.jpg", "https://a.example/f.jpg"];
    assert_eq!(
        ordered(&search, &rewritten, None),
        [
            pair("https://a.example/big.JPG?v=1", Kind::Link),
            pair("https://a.example/set.webp", Kind::Srcset),
            pair("https://a.example/og", Kind::LinkedPage),
            pair("https://a.example/f.jpg", Kind::Rewrite),
            pair("https://cdn.example/o.jpg", Kind::Rules),
        ]
    );
}

#[test]
fn order_takes_no_srcset_entry_for_the_link() {
    assert_eq!(
        ordered(&search(&["https://a.example/big.jpg"], &[]), &[], None),
        [pair("https://a.example/big.jpg", Kind::Srcset)]
    );
}

#[test]
fn order_keeps_https_only() {
    let long = format!("https://a.example/{}", "a".repeat(URL_MAX));
    let search = linked(
        "http://a.example/l.jpg",
        &["http://a.example/b.jpg", "data:image/png;base64,AA"],
        &["file:///etc/passwd", "https://u:p@a.example/c.jpg"],
    );
    let rewritten = ["blob:https://a.example/x", "nonsense", long.as_str()];
    assert!(ordered(&search, &rewritten, None).is_empty());
}

#[test]
fn order_dedupes_and_leaves_the_shown_one_out() {
    let search = linked(
        "https://a.example/b.jpg",
        &["https://A.example:443/b.jpg#x"],
        &["https://a.example/f-800x450.jpg#big"],
    );
    let rewritten = [SHOWN, "https://a.example/b.jpg"];
    assert_eq!(
        ordered(&search, &rewritten, None),
        [pair("https://a.example/b.jpg", Kind::Link)]
    );
}

#[test]
fn order_caps_at_eight() {
    let many: Vec<String> = (0..40).map(|n| format!("https://a.example/{n}")).collect();
    let found = order(&search(&[], &[]), many, None);
    assert_eq!(found.len(), CANDIDATES_MAX);
}

#[test]
fn order_puts_the_remembered_kind_first_and_past_the_cap() {
    let mut rewritten: Vec<String> = (0..12)
        .map(|n| format!("https://cdn.example/{n}"))
        .collect();
    rewritten.push("https://a.example/f.jpg".into());
    let search = search(&["https://a.example/b.jpg"], &[]);
    let found = order(&search, rewritten, Some(Kind::Rules));
    assert_eq!(found.len(), CANDIDATES_MAX);
    assert!(found.iter().all(|c| c.kind == Kind::Rules));
}

#[test]
fn order_past_the_cap_keeps_some_of_each_kind() {
    let many = |end: &str| -> Vec<String> {
        (0..4)
            .map(|n| format!("https://a.example/{n}{end}"))
            .collect()
    };
    let (named, page) = (many(".jpg"), many("/og"));
    let refs = |list: &[String]| {
        list.iter()
            .map(|u| u.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let (named, page) = (refs(&named), refs(&page));
    let search = linked(
        "https://a.example/l.jpg",
        &named.split(' ').collect::<Vec<_>>(),
        &page.split(' ').collect::<Vec<_>>(),
    );
    let mut rewritten = many("/rule");
    rewritten.push("https://a.example/f.jpg".into());
    let found = order(&search, rewritten, None);
    assert_eq!(found.len(), CANDIDATES_MAX);
    for kind in [
        Kind::Link,
        Kind::Srcset,
        Kind::LinkedPage,
        Kind::Rewrite,
        Kind::Rules,
    ] {
        assert!(found.iter().any(|c| c.kind == kind), "{kind:?}");
    }
    assert!(found.is_sorted_by_key(|c| c.kind));
}

#[test]
fn order_refuses_this_machine_and_its_network() {
    let hosts = [
        "127.0.0.1",
        "127.1",
        "0x7f000001",
        "0.0.0.0",
        "10.0.0.1",
        "172.16.3.4",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",
        "224.0.0.1",
        "255.255.255.255",
        "[::1]",
        "[::]",
        "[fe80::1]",
        "[fd00::1]",
        "[ff02::1]",
        "[::ffff:192.168.1.1]",
        "[::ffff:127.0.0.1]",
        "[::10.0.0.1]",
        "[64:ff9b::a00:1]",
        "[2002:c0a8:101::1]",
        "localhost",
        "LOCALHOST.",
        "x.localhost",
        "nas.local",
        "nas.local.",
        "router",
    ];
    for host in hosts {
        let url = format!("https://{host}/o.jpg");
        assert!(!fetchable(&url), "{url}");
        let all = ordered(&search(&[&url], &[&url]), &[&url], None);
        assert!(all.is_empty(), "{url}");
    }
    for host in [
        "a.example",
        "1.1.1.1",
        "[2606:4700::1111]",
        "[64:ff9b::101:101]",
    ] {
        assert!(fetchable(&format!("https://{host}/o.jpg")), "{host}");
    }
    for url in [
        "http://a.example/",
        "https://u:p@a.example/",
        "data:,x",
        "file:///x",
        "",
    ] {
        assert!(!fetchable(url), "{url}");
    }
}

#[test]
fn only_what_the_page_names_for_the_image_needs_no_comparison() {
    assert!(!Kind::Link.needs_comparison());
    assert!(!Kind::Srcset.needs_comparison());
    for kind in [Kind::LinkedPage, Kind::Rewrite, Kind::Rules] {
        assert!(kind.needs_comparison());
    }
}

#[test]
fn same_picture_allows_two_percent_of_aspect() {
    let near = |b| same_picture((1000, 1000), b, Some(0), "", "");
    assert!(near((2000, 2000)));
    assert!(near((1020, 1000)));
    assert!(near((980, 1000)));
    assert!(!near((1021, 1000)));
    assert!(!near((979, 1000)));
    assert!(!near((0, 0)));
    assert!(!same_picture((0, 0), (10, 10), Some(0), "", ""));
    let most = (u32::MAX, u32::MAX);
    assert!(same_picture(most, most, Some(0), "", ""));
}

#[test]
fn same_picture_allows_a_mean_of_twelve() {
    let mean = |n| same_picture((8, 4), (80, 40), Some(n), SHOWN, SHOWN);
    assert!(mean(12));
    assert!(!mean(13));
}

#[test]
fn same_picture_without_a_mean_goes_by_the_file_stem() {
    let named = |b: &str| same_picture((8, 4), (80, 40), None, "https://a.example/s/f.jpg", b);
    assert!(named("https://cdn.example/full/f.webp?x=1"));
    assert!(!named("https://a.example/s/logo.jpg"));
    assert!(!named("https://a.example/"));
    assert!(!named("nonsense"));
}

#[test]
fn same_picture_without_a_mean_reads_past_the_size_in_a_name() {
    let same = |a: &str, b: &str| {
        let at = |file: &str| format!("https://a.example/{file}");
        same_picture((8, 4), (80, 40), None, &at(a), &at(b))
    };
    assert!(same("f-800x450.jpg", "f.jpg"));
    assert!(same("thumb/a/ab/F.jpg/280px-F.jpg", "a/ab/F.jpg"));
    assert!(same("f-80x45.jpg", "f-1600x900.webp"));
    assert!(!same("f-800x450.jpg", "logo.jpg"));
    assert!(!same("f-800x450.jpg", "g-800x450.jpg"));
    // No size, so part of the name.
    assert!(!same("f-800x.jpg", "f.jpg"));
    assert!(!same("apx-F.jpg", "F.jpg"));
    assert!(!same("-800x450.jpg", "280px-.jpg"));
}

#[test]
fn rewrites_drop_a_size_suffix() {
    assert_eq!(rewrites(SHOWN), ["https://a.example/f.jpg"]);
    assert!(rewrites("https://a.example/-800x450.jpg").is_empty());
    assert!(rewrites("https://a.example/f-8x.jpg").is_empty());
    assert!(rewrites("https://a.example/f-axb.jpg").is_empty());
}

#[test]
fn rewrites_drop_the_size_keys_of_a_query() {
    assert_eq!(
        rewrites("https://a.example/f.jpg?w=200"),
        ["https://a.example/f.jpg"]
    );
    assert_eq!(
        rewrites("https://a.example/i?id=%207&Width=1&h=2&resize=3&fit=c&height=4"),
        ["https://a.example/i?id=%207"]
    );
    assert!(rewrites("https://a.example/f.jpg?version=2").is_empty());
}

#[test]
fn rewrites_leave_a_mediawiki_thumb_folder() {
    let thumb = "https://up.example/wiki/thumb/a/ab/F.jpg/280px-F.jpg";
    assert_eq!(rewrites(thumb), ["https://up.example/wiki/a/ab/F.jpg"]);
    let page = "https://up.example/thumb/a/ab/F.pdf/page1-280px-F.pdf.jpg";
    assert_eq!(rewrites(page), ["https://up.example/a/ab/F.pdf"]);
    assert!(rewrites("https://up.example/thumb/F.jpg").is_empty());
    assert!(rewrites("https://up.example/a/F.jpg/280px-F.jpg").is_empty());
}

#[test]
fn rewrites_give_all_at_once_first() {
    assert_eq!(
        rewrites("https://a.example/f-8x4.jpg?w=2"),
        [
            "https://a.example/f.jpg",
            "https://a.example/f.jpg?w=2",
            "https://a.example/f-8x4.jpg",
        ]
    );
}

#[test]
fn rewrites_of_no_web_address_are_none() {
    let long = format!("https://a.example/{}-8x4.jpg", "a".repeat(URL_MAX));
    for url in [
        "",
        "data:,x",
        "file:///a-8x4.jpg",
        "https://",
        long.as_str(),
    ] {
        assert!(rewrites(url).is_empty(), "{url}");
    }
    for url in ["https://a.example/px-", "https://a.example/\u{e9}.jpg/px-"] {
        assert!(rewrites(url).is_empty(), "{url}");
    }
}
