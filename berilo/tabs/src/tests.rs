//! Lifecycle tests against a fake engine.

use std::path::PathBuf;

use berilo_core::{Profile, ProfileId, Space, SpaceId, Tab, TabId, TabState};
use berilo_engine::{
    Answer, CdpCall, DataSession, Engine, EngineError, EngineEvent, InputEvent, RequestId, ViewId,
    ViewSize,
};

use super::Lifecycle;
use super::SleepRules;

#[derive(Default)]
struct Fake {
    next: u64,
    open: Vec<(ViewId, String)>,
    hidden: Vec<(ViewId, bool)>,
    reloads: Vec<ViewId>,
    sized: Vec<(ViewId, u32)>,
    events: Vec<EngineEvent>,
    /// The session folder each view was made in.
    sessions: Vec<PathBuf>,
}

impl Engine for Fake {
    fn data_session(&mut self, dir: &std::path::Path) -> Result<DataSession, EngineError> {
        Ok(DataSession::fake(dir.to_path_buf()))
    }
    fn create_view(
        &mut self,
        session: &DataSession,
        url: &str,
        _: ViewSize,
    ) -> Result<ViewId, EngineError> {
        self.sessions.push(session.dir().to_path_buf());
        self.next += 1;
        let id = ViewId(self.next);
        self.open.push((id, url.to_owned()));
        Ok(id)
    }
    fn close(&mut self, view: ViewId) {
        self.open.retain(|(id, _)| *id != view);
    }
    fn navigate(&mut self, _: ViewId, _: &str) {}
    fn back(&mut self, _: ViewId) {}
    fn forward(&mut self, _: ViewId) {}
    fn reload(&mut self, view: ViewId) {
        self.reloads.push(view);
    }
    fn stop(&mut self, _: ViewId) {}
    fn resize(&mut self, view: ViewId, size: ViewSize) {
        self.sized.push((view, size.width));
    }
    fn set_hidden(&mut self, view: ViewId, hidden: bool) {
        self.hidden.push((view, hidden));
    }
    fn send(&mut self, _: ViewId, _: InputEvent) {}
    fn cdp(&mut self, _: ViewId, _: CdpCall) -> u32 {
        0
    }
    fn answer(&mut self, _: RequestId, _: Answer) {}
    fn drain(&mut self) -> Vec<EngineEvent> {
        std::mem::take(&mut self.events)
    }
}

const SIZE: ViewSize = ViewSize {
    width: 800,
    height: 600,
    scale: 1.0,
};

fn setup(urls: &[&str]) -> (Lifecycle, Fake, Profile) {
    let mut profile = Profile::new(ProfileId("p".into()), "P");
    let mut space = Space::new(SpaceId(1), "S");
    for (i, url) in urls.iter().enumerate() {
        space.tabs.push(Tab::new(TabId(i as u64 + 1), *url));
    }
    profile.spaces.push(space);
    let session = DataSession::fake(PathBuf::from("/tmp/p"));
    (Lifecycle::new(session, SIZE), Fake::default(), profile)
}

fn state(profile: &Profile, id: u64) -> TabState {
    profile.spaces[0].tabs[id as usize - 1].state
}

#[test]
fn inactive_tab_sleeps_after_timeout() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut engine, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    life.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    life.show(&mut engine, &mut profile, &[TabId(2)], 10)?;
    // 30 min default: tab 1 idle since 0, tab 2 on screen.
    assert!(life.tick(&mut engine, &mut profile, 29 * 60).is_empty());
    assert_eq!(
        life.tick(&mut engine, &mut profile, 31 * 60),
        vec![TabId(1)]
    );
    assert_eq!(state(&profile, 1), TabState::Sleeping);
    assert_eq!(state(&profile, 2), TabState::Live);
    assert_eq!(life.view_of(TabId(1)), None);
    assert_eq!(engine.open.len(), 1);

    life.show(&mut engine, &mut profile, &[TabId(1)], 32 * 60)?;
    assert_eq!(state(&profile, 1), TabState::Live);
    assert!(engine.open.iter().any(|(_, url)| url == "https://a.test/"));
    Ok(())
}

/// A tab read for longer than the limit does not sleep the moment another
/// space or tab takes its place.
#[test]
fn a_tab_long_on_screen_stays_awake_when_left() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut engine, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    life.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    life.show(&mut engine, &mut profile, &[TabId(2)], 45 * 60)?;
    assert!(life.tick(&mut engine, &mut profile, 46 * 60).is_empty());
    assert_eq!(
        life.tick(&mut engine, &mut profile, 76 * 60),
        vec![TabId(1)]
    );
    Ok(())
}

#[test]
fn audio_tab_never_sleeps() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut engine, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    life.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    life.show(&mut engine, &mut profile, &[TabId(2)], 0)?;
    let view = life.view_of(TabId(1)).ok_or("value missing")?;
    engine.events.push(EngineEvent::Audio {
        view,
        playing: true,
    });
    life.pump(&mut engine, &mut profile);
    assert!(life.tick(&mut engine, &mut profile, 10_000).is_empty());
    assert_eq!(state(&profile, 1), TabState::Live);

    engine.events.push(EngineEvent::Audio {
        view,
        playing: false,
    });
    life.pump(&mut engine, &mut profile);
    life.set_busy([view].into());
    assert!(life.tick(&mut engine, &mut profile, 10_000).is_empty());
    life.set_busy(std::collections::HashSet::new());
    assert_eq!(life.tick(&mut engine, &mut profile, 10_000), vec![TabId(1)]);
    Ok(())
}

#[test]
fn a_listed_site_never_sleeps_and_pinned_tabs_only_when_asked(
) -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut engine, mut profile) = setup(&[
        "https://mail.a.test/",
        "https://nota.test/",
        "https://b.test/",
        "https://c.test/",
    ]);
    profile.pin_tab(TabId(3));
    for id in 1..=4 {
        life.show(&mut engine, &mut profile, &[TabId(id)], 0)?;
    }
    life.set_sleep_rules(SleepRules {
        pinned: false,
        never: vec!["a.test".into()],
    });
    let hours = u64::from(berilo_settings::SleepAfter::Hours12.minutes()) * 60;
    profile.settings.sleep_minutes = berilo_settings::SleepAfter::Hours12.minutes();
    assert!(life.tick(&mut engine, &mut profile, hours - 1).is_empty());
    assert_eq!(life.tick(&mut engine, &mut profile, hours), vec![TabId(2)]);
    assert!(
        !life.sleep(&mut engine, &mut profile, TabId(1))?,
        "by hand too"
    );
    life.set_sleep_rules(SleepRules {
        pinned: true,
        never: Vec::new(),
    });
    let slept = life.tick(&mut engine, &mut profile, hours);
    assert!(slept.contains(&TabId(3)) && slept.contains(&TabId(1)));
    Ok(())
}

#[test]
fn a_busy_view_does_not_sleep() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut engine, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    life.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    life.show(&mut engine, &mut profile, &[TabId(2)], 0)?;
    let view = life.view_of(TabId(1)).ok_or("value missing")?;
    life.set_busy(std::iter::once(view).collect());
    assert!(life.tick(&mut engine, &mut profile, 10_000).is_empty());
    Ok(())
}

#[test]
fn hidden_views_are_hidden_and_crash_reloads() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut engine, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    life.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    life.show(&mut engine, &mut profile, &[TabId(2)], 0)?;
    let (v1, v2) = (
        life.view_of(TabId(1)).ok_or("value missing")?,
        life.view_of(TabId(2)).ok_or("value missing")?,
    );
    let hidden = &engine.hidden;
    assert!(hidden.contains(&(v1, true)) && hidden.contains(&(v2, false)));

    engine.events.push(EngineEvent::Crashed { view: v2 });
    life.pump(&mut engine, &mut profile);
    assert_eq!(state(&profile, 2), TabState::Crashed);
    life.wake(&mut engine, &mut profile, TabId(2), 5)?;
    assert_eq!(state(&profile, 2), TabState::Live);
    assert_eq!(engine.reloads, vec![v2]);
    Ok(())
}

#[test]
fn a_tab_opened_behind_loads_hidden() -> Result<(), Box<dyn std::error::Error>> {
    let (mut tabs, mut engine, mut profile) = setup(&["https://a.example", "https://b.example"]);
    tabs.show(&mut engine, &mut profile, &[TabId(1)], 10)?;
    tabs.load_hidden(&mut engine, &mut profile, TabId(2), 11)?;
    let view = tabs.view_of(TabId(2)).ok_or("no view")?;
    assert!(engine.hidden.contains(&(view, true)));
    assert_eq!(state(&profile, 2), TabState::Live);
    assert_eq!(tabs.shown(), [TabId(1)]);
    Ok(())
}

#[test]
fn glance_promotes_to_tab() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut engine, mut profile) = setup(&["https://a.test/"]);
    life.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    let view = life.open_glance(&mut engine, "https://g.test/")?;
    engine.events.push(EngineEvent::Title {
        view,
        title: "G".into(),
    });
    life.pump(&mut engine, &mut profile);
    assert_eq!(life.visible_views().len(), 2);

    let id = life.promote_glance(&mut engine, &mut profile, 0, 7)?;
    assert_eq!(id, TabId(2));
    assert!(life.glance().is_none());
    let tab = &profile.spaces[0].tabs[1];
    assert_eq!(
        (tab.url.as_str(), tab.title.as_str()),
        ("https://g.test/", "G")
    );
    assert_eq!(life.view_of(id), Some(view));
    assert_eq!(life.shown(), [id]);
    assert_eq!(engine.open.len(), 2);
    Ok(())
}

#[test]
fn a_glance_keeps_its_card_size_until_it_becomes_a_tab() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut engine, mut profile) = setup(&["https://a.test/"]);
    life.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    let tab = life.view_of(TabId(1)).ok_or("no view")?;
    let view = life.open_glance(&mut engine, "https://g.test/")?;
    let size = |width| ViewSize {
        width,
        height: 100,
        scale: 1.0,
    };
    life.resize_glance(&mut engine, size(300));
    life.resize_glance(&mut engine, size(300));
    life.resize(&mut engine, size(500));
    assert_eq!(engine.sized, [(view, 300), (tab, 500)]);

    engine.events.push(EngineEvent::Url {
        view,
        url: "https://g.test/next".into(),
    });
    engine.events.push(EngineEvent::Audio {
        view,
        playing: true,
    });
    life.pump(&mut engine, &mut profile);
    assert!(life.glance().is_some_and(|g| g.committed));
    let id = life.promote_glance(&mut engine, &mut profile, 0, 7)?;
    assert_eq!(engine.sized.last(), Some(&(view, 500)));
    let tab = profile.tab(id).ok_or("no tab")?;
    assert!(tab.audio && tab.url == "https://g.test/next");
    Ok(())
}

#[test]
fn glance_close_closes_view() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut engine, mut profile) = setup(&["https://a.test/"]);
    life.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    life.open_glance(&mut engine, "https://g.test/")?;
    life.close_glance(&mut engine);
    assert_eq!(engine.open.len(), 1);
    assert!(life
        .promote_glance(&mut engine, &mut profile, 0, 1)
        .is_err());
    Ok(())
}

#[test]
fn split_focus_moves_address() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut engine, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    life.start_split(&mut engine, &mut profile, TabId(1), TabId(2), 0)?;
    assert_eq!(life.shown(), [TabId(1), TabId(2)]);
    assert_eq!(profile.spaces[0].tabs[0].split_partner, Some(TabId(2)));
    assert_eq!(life.address_url(&profile), Some("https://a.test/"));
    life.focus_split(TabId(2));
    assert_eq!(life.address_url(&profile), Some("https://b.test/"));
    assert_eq!(
        life.tick(&mut engine, &mut profile, 100_000),
        Vec::<TabId>::new()
    );
    life.end_split(&mut profile);
    assert_eq!(profile.spaces[0].tabs[1].split_partner, None);
    assert!(life
        .start_split(&mut engine, &mut profile, TabId(1), TabId(1), 0)
        .is_err());
    Ok(())
}

#[test]
fn close_drops_the_view_and_the_tab() {
    let (mut life, mut engine, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    assert!(life
        .show(&mut engine, &mut profile, &[TabId(1)], 100)
        .is_ok());
    assert!(life.close(&mut engine, &mut profile, TabId(1)).is_ok());
    assert!(engine.open.is_empty());
    assert!(life.shown().is_empty());
    assert!(profile.tab(TabId(1)).is_none());
    assert!(life.close(&mut engine, &mut profile, TabId(1)).is_err());
}

type Outcome = Result<(), Box<dyn std::error::Error>>;

#[test]
fn switching_shows_the_new_profiles_tabs_in_its_session() -> Outcome {
    let (mut life, mut engine, mut old) = setup(&["https://a.example/"]);
    life.show(&mut engine, &mut old, &[TabId(1)], 0)?;
    let (_, _, mut new) = setup(&["https://b.example/"]);
    let session = engine.data_session(std::path::Path::new("/tmp/q"))?;
    life.leave(
        &mut engine,
        &mut old,
        &std::collections::HashSet::new(),
        Some(session),
    );
    assert_eq!(state(&old, 1), TabState::Sleeping);
    assert!(engine.open.is_empty(), "the old profile's views are closed");
    life.show(&mut engine, &mut new, &[TabId(1)], 0)?;
    assert_eq!(engine.sessions.last(), Some(&PathBuf::from("/tmp/q")));
    assert_eq!(engine.open.len(), 1);
    Ok(())
}

#[test]
fn a_tab_live_in_another_window_stays_live_when_one_leaves() -> Outcome {
    let (mut here, mut engine, mut profile) = setup(&["https://a.example/"]);
    let mut there = Lifecycle::new(here.session().clone(), SIZE);
    here.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    there.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    let elsewhere = there.held().collect();
    here.leave(&mut engine, &mut profile, &elsewhere, None);
    assert_eq!(state(&profile, 1), TabState::Live);
    assert_eq!(engine.open.len(), 1);
    Ok(())
}

#[test]
fn a_tab_shown_elsewhere_moves_here() -> Outcome {
    let (mut here, mut engine, mut profile) = setup(&["https://a.example/", "https://b.example/"]);
    let mut there = Lifecycle::new(here.session().clone(), SIZE);
    there.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    let view = there.view_of(TabId(1)).ok_or("no view")?;
    assert!(
        there.forget(&mut engine, TabId(1)),
        "it was on screen there"
    );
    here.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    assert!(!there.owns(view) && there.shown().is_empty());
    let moved = here.view_of(TabId(1)).ok_or("no view")?;
    assert!(here.owns(moved));
    assert_eq!(engine.open.len(), 1, "one view of the tab is left");
    Ok(())
}

#[test]
fn closing_a_tab_closes_its_view_in_every_pane() -> Outcome {
    let (mut here, mut engine, mut profile) = setup(&["https://a.example/", "https://b.example/"]);
    let mut there = Lifecycle::new(here.session().clone(), SIZE);
    here.show(&mut engine, &mut profile, &[TabId(2)], 0)?;
    there.wake(&mut engine, &mut profile, TabId(1), 0)?;
    here.wake(&mut engine, &mut profile, TabId(1), 0)?;
    here.close(&mut engine, &mut profile, TabId(1))?;
    there.forget(&mut engine, TabId(1));
    assert!(!there.holds(TabId(1)));
    assert_eq!(engine.open.len(), 1);
    Ok(())
}

#[test]
fn engine_events_name_their_view() {
    let event = EngineEvent::Closed { view: ViewId(7) };
    assert_eq!(super::event_view(&event), Some(ViewId(7)));
}

#[test]
fn a_tab_whose_video_floats_neither_hides_nor_sleeps() -> Result<(), Box<dyn std::error::Error>> {
    let (mut tabs, mut engine, mut profile) = setup(&["https://a.example", "https://b.example"]);
    tabs.show(&mut engine, &mut profile, &[TabId(1)], 0)?;
    let view = tabs.view_of(TabId(1)).ok_or("no view")?;
    tabs.set_floating(Some(view));
    tabs.show(&mut engine, &mut profile, &[TabId(2)], 0)?;
    assert!(!engine.hidden.contains(&(view, true)));
    assert!(!tabs.sleep(&mut engine, &mut profile, TabId(1))?);
    assert!(tabs.tick(&mut engine, &mut profile, 1 << 30).is_empty());
    tabs.set_floating(None);
    assert!(tabs.sleep(&mut engine, &mut profile, TabId(1))?);
    Ok(())
}
