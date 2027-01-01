//! The gallery card: only the download button asks for a download, and thumbnails are cut to
//! their tile. Its fit is checked with the other dialogs in `berilo-ui`.

use berilo_gallery::parse;

use super::*;

fn listed(count: usize) -> Gallery {
    let rows: Vec<_> = (0..count)
        .map(|i| (format!("https://a.example/{i}.jpg"), 4000, 2667))
        .collect();
    let list = serde_json::to_string(&rows).unwrap_or_default();
    let mut gallery = Gallery::default();
    gallery.search(ViewId(1), "a.example".to_owned(), true);
    gallery.listed(ViewId(1), Choice::new(parse(&list, "https://a.example/")));
    gallery
}

#[test]
fn only_the_button_asks_for_the_download() {
    let mut gallery = listed(2);
    for key in [k_tile(0), k_size(), k_all(), k_none()] {
        assert_eq!(gallery.click(key), (true, None));
    }
    assert!(gallery.press().is_none(), "none chosen");
    assert_eq!(gallery.click(k_tile(1)), (true, None));
    assert_eq!(gallery.click(k_download()), (true, Some(Click::Download)));
    assert!(gallery
        .press()
        .is_some_and(|(.., q)| q.progress() == (0, 0, 1)));
}

#[test]
fn a_thumbnail_is_cut_not_stretched_and_an_old_card_s_is_dropped() {
    assert_eq!(cropped(vec![0; 4 * 4 * 4], (4, 4)).1, (4, 2));
    assert_eq!(cropped(vec![0; 64 * 9 * 4], (64, 9)).1, (16, 9));
    let mut gallery = listed(8);
    let asked = gallery.wanted();
    assert_eq!(asked.len(), ASKING);
    assert!(gallery.wanted().is_empty());
    let old = asked[0].0;
    gallery.search(ViewId(1), "a.example".to_owned(), true);
    gallery.thumbnail_arrived(old, None);
    assert!(gallery.open.is_some_and(|c| c.thumbs.is_empty()));
}

#[test]
fn a_finished_card_offers_the_folder_and_a_retry_only_when_something_failed() {
    let now = Instant::now();
    let mut gallery = listed(1);
    let Some((.., mut queue)) = gallery.press() else {
        return assert!(gallery.open.is_none());
    };
    assert_eq!(gallery.click(k_open()), (false, None), "still under way");
    let url = queue.due(now).remove(0);
    queue.refused(&url);
    assert!(gallery.progress(ViewId(1), &queue));
    assert_eq!(gallery.click(k_retry()), (true, Some(Click::Retry)));
    assert_eq!(gallery.click(k_open()), (true, Some(Click::OpenFolder)));
}

#[test]
fn a_chosen_folder_is_of_its_own_card() {
    let mut gallery = listed(1);
    assert_eq!(gallery.click(k_folder()), (true, Some(Click::ChooseFolder)));
    let serial = gallery.serial().unwrap_or_default();
    gallery.chose(serial.wrapping_sub(1), "/tmp/old".into());
    let site = Target::Site("a.example".to_owned());
    assert_eq!(gallery.open.as_ref().map(Card::target), Some(site));
    gallery.chose(serial, "/tmp/new".into());
    assert_eq!(
        gallery.press().map(|(_, to, _)| to),
        Some(Target::Chosen("/tmp/new".into()))
    );
}

#[test]
fn the_wheel_over_a_thumbnail_scrolls_the_grid() {
    let mut gallery = listed(40);
    for card in gallery.open.iter_mut() {
        card.scroll.set_extent(1000.0, 100.0);
    }
    assert!(gallery.wheel(wheel_key(k_list()), 10.0));
    assert!(gallery.wheel(k_tile(3), 10.0));
    assert!(!gallery.wheel(k_close(), 10.0));
    assert!(!gallery.wheel(k_tile(99), 10.0));
}

#[test]
fn thumbnails_are_asked_for_the_tiles_near_the_view() {
    let mut gallery = listed(400);
    for card in gallery.open.iter_mut() {
        card.grid.set(Some((4, 100.0, 200.0)));
    }
    let mut asked = Vec::new();
    loop {
        let more = gallery.wanted();
        if more.is_empty() {
            break;
        }
        for (tag, _) in more {
            asked.push(tag & 0xffff);
            gallery.thumbnail_arrived(tag, None);
        }
    }
    // Two rows in view and one past them.
    assert_eq!(asked, (0..16).collect::<Vec<_>>());
}

#[test]
fn a_card_over_another_tab_follows_its_queue() {
    let now = Instant::now();
    let mut of = listed(1);
    let Some((from, to, mut queue)) = of.press() else {
        return assert!(of.open.is_none());
    };
    let mut gallery = Gallery::default();
    gallery.watch(ViewId(2), "a.example".to_owned(), true, &to, (from, &queue));
    assert_eq!(gallery.waits_on(), Some(from));
    let url = queue.due(now).remove(0);
    queue.refused(&url);
    assert!(gallery.progress(from, &queue));
    assert_eq!(gallery.waits_on(), None);
}
