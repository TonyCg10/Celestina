//! Lifecycle tests against a fake engine.

use std::path::PathBuf;

use berilo_core::{Profile, ProfileId, Space, SpaceId, Tab, TabId, TabState};
use berilo_engine::{
    Answer, CdpCall, DataSession, Engine, EngineError, EngineEvent, InputEvent, RequestId, ViewId,
    ViewSize,
};

use super::Lifecycle;

#[derive(Default)]
struct Fake {
    next: u64,
    open: Vec<(ViewId, String)>,
    hidden: Vec<(ViewId, bool)>,
    reloads: Vec<ViewId>,
    events: Vec<EngineEvent>,
}

impl Engine for Fake {
    fn data_session(&mut self, dir: &std::path::Path) -> Result<DataSession, EngineError> {
        Ok(DataSession::fake(dir.to_path_buf()))
    }
    fn create_view(
        &mut self,
        _: &DataSession,
        url: &str,
        _: ViewSize,
    ) -> Result<ViewId, EngineError> {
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
    fn resize(&mut self, _: ViewId, _: ViewSize) {}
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

fn setup(urls: &[&str]) -> (Lifecycle<Fake>, Profile) {
    let mut profile = Profile::new(ProfileId("p".into()), "P");
    let mut space = Space::new(SpaceId(1), "S");
    for (i, url) in urls.iter().enumerate() {
        space.tabs.push(Tab::new(TabId(i as u64 + 1), *url));
    }
    profile.spaces.push(space);
    let session = DataSession::fake(PathBuf::from("/tmp/p"));
    (Lifecycle::new(Fake::default(), session, SIZE), profile)
}

fn state(profile: &Profile, id: u64) -> TabState {
    profile.spaces[0].tabs[id as usize - 1].state
}

#[test]
fn inactive_tab_sleeps_after_timeout() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    life.show(&mut profile, &[TabId(1)], 0)?;
    life.show(&mut profile, &[TabId(2)], 10)?;
    // 30 min default: tab 1 idle since 0, tab 2 on screen.
    assert!(life.tick(&mut profile, 29 * 60).is_empty());
    assert_eq!(life.tick(&mut profile, 31 * 60), vec![TabId(1)]);
    assert_eq!(state(&profile, 1), TabState::Sleeping);
    assert_eq!(state(&profile, 2), TabState::Live);
    assert_eq!(life.view_of(TabId(1)), None);
    assert_eq!(life.engine().open.len(), 1);

    life.show(&mut profile, &[TabId(1)], 32 * 60)?;
    assert_eq!(state(&profile, 1), TabState::Live);
    assert!(life
        .engine()
        .open
        .iter()
        .any(|(_, url)| url == "https://a.test/"));
    Ok(())
}

#[test]
fn audio_tab_never_sleeps() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    life.show(&mut profile, &[TabId(1)], 0)?;
    life.show(&mut profile, &[TabId(2)], 0)?;
    let view = life.view_of(TabId(1)).ok_or("value missing")?;
    life.engine().events.push(EngineEvent::Audio {
        view,
        playing: true,
    });
    life.pump(&mut profile);
    assert!(life.tick(&mut profile, 10_000).is_empty());
    assert_eq!(state(&profile, 1), TabState::Live);

    life.engine().events.push(EngineEvent::Audio {
        view,
        playing: false,
    });
    life.pump(&mut profile);
    life.set_dirty(TabId(1), true);
    assert!(life.tick(&mut profile, 10_000).is_empty());
    life.set_dirty(TabId(1), false);
    assert_eq!(life.tick(&mut profile, 10_000), vec![TabId(1)]);
    Ok(())
}

#[test]
fn hidden_views_are_hidden_and_crash_reloads() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    life.show(&mut profile, &[TabId(1)], 0)?;
    life.show(&mut profile, &[TabId(2)], 0)?;
    let (v1, v2) = (
        life.view_of(TabId(1)).ok_or("value missing")?,
        life.view_of(TabId(2)).ok_or("value missing")?,
    );
    let hidden = &life.engine().hidden;
    assert!(hidden.contains(&(v1, true)) && hidden.contains(&(v2, false)));

    life.engine().events.push(EngineEvent::Crashed { view: v2 });
    life.pump(&mut profile);
    assert_eq!(state(&profile, 2), TabState::Crashed);
    life.wake(&mut profile, TabId(2), 5)?;
    assert_eq!(state(&profile, 2), TabState::Live);
    assert_eq!(life.engine().reloads, vec![v2]);
    Ok(())
}

#[test]
fn glance_promotes_to_tab() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut profile) = setup(&["https://a.test/"]);
    life.show(&mut profile, &[TabId(1)], 0)?;
    let view = life.open_glance("https://g.test/")?;
    life.engine().events.push(EngineEvent::Title {
        view,
        title: "G".into(),
    });
    life.pump(&mut profile);
    assert_eq!(life.visible_views().len(), 2);

    let id = life.promote_glance(&mut profile, 0, 7)?;
    assert_eq!(id, TabId(2));
    assert!(life.glance().is_none());
    let tab = &profile.spaces[0].tabs[1];
    assert_eq!(
        (tab.url.as_str(), tab.title.as_str()),
        ("https://g.test/", "G")
    );
    assert_eq!(life.view_of(id), Some(view));
    assert_eq!(life.shown(), [id]);
    assert_eq!(life.engine().open.len(), 2);
    Ok(())
}

#[test]
fn glance_close_closes_view() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut profile) = setup(&["https://a.test/"]);
    life.show(&mut profile, &[TabId(1)], 0)?;
    life.open_glance("https://g.test/")?;
    life.close_glance();
    assert_eq!(life.engine().open.len(), 1);
    assert!(life.promote_glance(&mut profile, 0, 1).is_err());
    Ok(())
}

#[test]
fn split_focus_moves_address() -> Result<(), Box<dyn std::error::Error>> {
    let (mut life, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    life.start_split(&mut profile, TabId(1), TabId(2), 0)?;
    assert_eq!(life.shown(), [TabId(1), TabId(2)]);
    assert_eq!(profile.spaces[0].tabs[0].split_partner, Some(TabId(2)));
    assert_eq!(life.address_url(&profile), Some("https://a.test/"));
    life.focus_split(TabId(2));
    assert_eq!(life.address_url(&profile), Some("https://b.test/"));
    assert_eq!(life.tick(&mut profile, 100_000), Vec::<TabId>::new());
    life.end_split(&mut profile);
    assert_eq!(profile.spaces[0].tabs[1].split_partner, None);
    assert!(life
        .start_split(&mut profile, TabId(1), TabId(1), 0)
        .is_err());
    Ok(())
}

#[test]
fn close_drops_the_view_and_the_tab() {
    let (mut life, mut profile) = setup(&["https://a.test/", "https://b.test/"]);
    assert!(life.show(&mut profile, &[TabId(1)], 100).is_ok());
    assert!(life.close(&mut profile, TabId(1)).is_ok());
    assert!(life.engine.open.is_empty());
    assert!(life.shown().is_empty());
    assert!(profile.tab(TabId(1)).is_none());
    assert!(life.close(&mut profile, TabId(1)).is_err());
}
