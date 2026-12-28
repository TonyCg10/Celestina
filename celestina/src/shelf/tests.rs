//! Tests of the kept windows' store: what is asked, the lock and the closes.

use celestina_shell::{melibea::Window, thumbnail::Baked};

use super::*;

struct World {
    bubbles: Bubbles,
    sizes: TileSizes,
    settings: IslandSettings,
    theme: Theme,
    locked: bool,
    now: Instant,
}

impl World {
    /// Melibea keeps `ids`, the oldest first.
    fn with(ids: &[u64]) -> World {
        World {
            bubbles: Bubbles {
                windows: ids
                    .iter()
                    .map(|&id| Window {
                        id,
                        app_id: None,
                        title: Some(format!("secret {id}")),
                        icon_name: None,
                    })
                    .collect(),
                link: Link::Live,
            },
            sizes: TileSizes::default(),
            settings: IslandSettings::default(),
            theme: Theme::dark(),
            locked: false,
            now: Instant::now(),
        }
    }

    fn cx(&self) -> Cx<'_> {
        Cx {
            bubbles: &self.bubbles,
            sizes: &self.sizes,
            settings: &self.settings,
            theme: &self.theme,
            scale: 1.5,
            locked: self.locked,
            now: self.now,
            reduced: true,
        }
    }

    fn open(&self, kept: &mut Kept) {
        let place = Place::under(44.0, (1920, 1080), &self.settings);
        let output = (OutputId(1), "DP-1".to_owned());
        kept.open(output, SurfaceId(9), SurfaceId(8), place, &self.cx());
    }
}

fn asked(out: &Outcome) -> Vec<u64> {
    out.wishes.iter().map(|w| w.window).collect()
}

fn reply(window: u64) -> ShelfReply {
    ShelfReply {
        generation: 1,
        window,
        picture: Baked {
            width: 8,
            height: 8,
            rgba: vec![0; 8 * 8 * 4],
        },
    }
}

#[test]
fn pictures_are_asked_once_newest_first() {
    let world = World::with(&[1, 2, 3]);
    let mut kept = Kept::default();
    let out = kept.sync(true, &world.cx());
    assert_eq!(asked(&out), [3, 2, 1]);
    assert_eq!(out.wishes[0].within, (330, 210));
    assert_eq!(kept.count(), 3);
    assert_eq!(asked(&kept.sync(true, &world.cx())), [0u64; 0]);
}

#[test]
fn another_thumbnail_size_asks_again() {
    let mut world = World::with(&[1]);
    let mut kept = Kept::default();
    kept.sync(true, &world.cx());
    world.settings.windows_thumb_w = 300;
    let out = kept.sync(true, &world.cx());
    assert!(out.drop_generation);
    assert_eq!(asked(&out), [1]);
}

#[test]
fn the_thumbnails_close_with_the_last_window_the_duty_and_the_link() {
    let world = World::with(&[1]);
    let mut lost = World::with(&[]);
    lost.bubbles.link = Link::Unavailable;
    for (on, after) in [(false, &world), (true, &lost), (true, &World::with(&[]))] {
        let mut kept = Kept::default();
        kept.sync(true, &world.cx());
        world.open(&mut kept);
        assert!(!kept.sync(true, &world.cx()).close);
        assert!(kept.sync(on, &after.cx()).close);
        assert_eq!(kept.count(), 0);
    }
}

#[test]
fn a_locked_session_shows_and_asks_nothing() {
    let mut world = World::with(&[1]);
    let mut kept = Kept::default();
    kept.sync(true, &world.cx());
    kept.shot(reply(1), world.now);
    world.open(&mut kept);
    let out = kept.locked();
    assert!(out.close && out.drop_generation);
    world.locked = true;
    assert_eq!(asked(&kept.sync(true, &world.cx())), [0u64; 0]);
    // At the release the pictures are asked again.
    world.locked = false;
    assert_eq!(asked(&kept.sync(true, &world.cx())), [1]);
}

#[test]
fn the_stack_closes_the_thumbnails_of_its_own_output_only() {
    let world = World::with(&[1]);
    let mut kept = Kept::default();
    kept.sync(true, &world.cx());
    assert!(!kept.open_on(OutputId(1)));
    world.open(&mut kept);
    assert!(kept.open_on(OutputId(1)));
    assert!(!kept.open_on(OutputId(2)));
}

#[test]
fn the_thumbnails_follow_the_island_of_their_own_output() {
    let world = World::with(&[1]);
    let mut kept = Kept::default();
    kept.sync(true, &world.cx());
    world.open(&mut kept);
    let lower = Place::under(144.0, (1920, 1080), &world.settings);
    assert_eq!(kept.follow(OutputId(2), lower), None);
    assert_eq!(kept.follow(OutputId(1), lower), Some(SurfaceId(9)));
    assert_eq!(kept.follow(OutputId(1), lower), None);
}

#[test]
fn debug_says_no_title() {
    let world = World::with(&[1]);
    let mut kept = Kept::default();
    kept.sync(true, &world.cx());
    assert!(!format!("{kept:?}").contains("secret"));
}
