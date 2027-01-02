//! The models' card in the window's own order: the question, the presses, the engine's answers and the
//! rule each one leaves.

use std::time::{Duration, Instant};

use berilo_engine::{seam::FetchError, EngineEvent, FetchId, ViewId};
use berilo_translate::{Lang, Next, Reason, Route, Rules, Trouble};
use celestina_app::{App, Rect, TickCx, UiEvent};
use celestina_ui::Key;

use super::{bench::*, Message};
use crate::{
    prompts::ARM_AFTER,
    web::models_card::{k_card, k_no, k_yes, Click},
};

const PAIR: (Lang, Lang) = (Lang::ENGLISH, Lang::SPANISH);
const RULE: Reason = Reason::Rule { replaces: None };
/// Where a question's button is.
const PLACE: Rect = Rect {
    x: 60.0,
    y: 60.0,
    w: 90.0,
    h: 28.0,
};

pub(super) fn bench() -> Result<(Bench, ViewId), &'static str> {
    let mut b = Bench::new();
    b.browser
        .guard
        .loaded(crate::guard::Loaded::default(), std::time::Instant::now());
    let profile = b.browser.profile.id.clone();
    b.browser.rules.insert(profile, Rules::default());
    b.say(Message::ModelsFound(Vec::new()));
    let view = b.browser.active_view().ok_or("no view")?;
    Ok((b, view))
}

impl Bench {
    fn needs(&mut self, view: ViewId, reason: Reason) -> Next {
        self.browser
            .ask_models(Some(view), PAIR, reason, &mut self.main.cx())
    }

    pub(super) fn told(&mut self, event: EngineEvent) {
        self.browser.engine.events = vec![event];
        self.browser.pump(&mut self.main.cx());
    }

    /// The question on show was there long enough to answer.
    pub(super) fn arm_question(&mut self) {
        let before = Instant::now() - ARM_AFTER - Duration::from_millis(1);
        self.browser.models_seen([None, None], before);
        self.browser.models_seen([Some(PLACE), None], before);
    }

    /// Presses a button the person had time to read.
    pub(super) fn press(&mut self, key: Key) {
        if [k_yes(), k_no()].contains(&key) {
            self.arm_question();
        }
        self.press_now(key);
    }

    /// The frames the host makes after something changed, as many as the
    /// ticks ask for: each tick reads the layout of the window's content,
    /// which has no dialog, and then it is drawn.
    pub(super) fn frames(&mut self) {
        for _ in 0..10 {
            let win = &mut self.main;
            let mut cx = TickCx::new(Instant::now(), true, &mut win.tree, win.view.as_ref());
            App::tick(&mut self.browser, &mut cx);
            let again = cx.wants_redraw();
            win.draw(&self.browser);
            if !again {
                return;
            }
        }
        unreachable!("it never rests");
    }

    /// The question's half second goes by with nothing drawn.
    pub(super) fn waits_out(&mut self) {
        std::thread::sleep(ARM_AFTER + Duration::from_millis(10));
    }

    pub(super) fn press_now(&mut self, key: Key) {
        let ev = UiEvent::Click(key);
        self.browser.window_event_here(ev, &mut self.main.cx());
    }

    pub(super) fn card_up(&mut self) -> bool {
        self.main.draw(&self.browser);
        self.main.tree.node_by_key(k_card()).is_some()
    }

    pub(super) fn fetched(&self) -> usize {
        self.browser.engine.models.len()
    }

    /// The fetch started last.
    pub(super) fn last(&self) -> FetchId {
        FetchId(self.fetched() as u32)
    }

    fn waits(&self) -> Option<bool> {
        let rule = self.browser.translation_rules()?.rule(PAIR.0)?;
        Some(rule.waiting)
    }
}

#[test]
fn nothing_is_fetched_before_the_press() -> Result<(), &'static str> {
    let (mut b, view) = bench()?;
    assert!(!b.card_up());
    assert_eq!(b.needs(view, Reason::Page), Next::Asked);
    assert!(b.card_up());
    assert_eq!(b.fetched(), 0);
    b.press(k_yes());
    assert_eq!(b.fetched(), 1);
    // Each file is asked once the one before it was kept.
    let (first, second) = (b.last(), 2);
    b.say(Message::ModelKept(first, Ok(())));
    assert_eq!(b.fetched(), second);
    b.say(Message::ModelKept(first, Ok(())));
    assert_eq!(b.fetched(), second, "an answer heard twice");
    b.say(Message::ModelKept(b.last(), Ok(())));
    b.say(Message::ModelKept(b.last(), Ok(())));
    assert_eq!(b.fetched(), 3);
    assert!(b.browser.models().ready(PAIR.0, PAIR.1) && !b.card_up());
    assert_eq!(b.needs(view, Reason::Page), Next::Ready);
    Ok(())
}

#[test]
fn cancel_stops_the_fetch_and_its_late_answer_is_dropped() -> Result<(), &'static str> {
    let (mut b, view) = bench()?;
    b.needs(view, Reason::Page);
    b.press(k_yes());
    let id = b.last();
    b.press(k_no());
    assert_eq!(b.browser.engine.stopped, [id]);
    assert!(!b.card_up());
    b.say(Message::ModelKept(id, Ok(())));
    assert_eq!(b.fetched(), 1);
    Ok(())
}

#[test]
fn a_question_goes_with_its_page_and_a_download_stays() -> Result<(), &'static str> {
    let (mut b, view) = bench()?;
    let left = || EngineEvent::CertState { view, error: false };
    b.needs(view, Reason::Page);
    b.told(left());
    assert!(!b.card_up());
    b.needs(view, Reason::Page);
    b.press(k_yes());
    b.told(left());
    assert!(b.card_up() && b.browser.engine.stopped.is_empty());
    Ok(())
}

#[test]
fn a_failure_offers_another_try_and_a_redirect_elsewhere_is_no_network_fault(
) -> Result<(), &'static str> {
    for (error, rule) in [
        (FetchError::Failed, Some(true)),
        (FetchError::Status(503), Some(true)),
        (FetchError::Status(404), None),
        (FetchError::NotHttps, None),
        (FetchError::TooLarge, None),
    ] {
        let (mut b, view) = bench()?;
        b.needs(view, RULE);
        b.browser.models_click(Click::Yes, &mut b.main.cx());
        let id = b.last();
        b.told(EngineEvent::Fetched {
            id,
            result: Err(error),
        });
        assert_eq!(b.waits(), rule, "{error}");
        assert_eq!(b.fetched(), 1, "nothing goes on by itself");
        b.browser.models_click(Click::Yes, &mut b.main.cx());
        assert_eq!(b.fetched(), 2);
    }
    Ok(())
}

#[test]
fn a_waiting_rule_goes_on_without_a_card() -> Result<(), &'static str> {
    let (mut b, view) = bench()?;
    b.needs(view, RULE);
    b.browser.models_click(Click::Yes, &mut b.main.cx());
    b.say(Message::ModelKept(b.last(), Err(Trouble::Offline)));
    b.browser.models_click(Click::No, &mut b.main.cx());
    assert_eq!(b.waits(), Some(true));
    let next = b.browser.follow_rule(view, PAIR.0, &mut b.main.cx());
    assert_eq!(next, Some(Next::Started));
    assert!(!b.card_up());
    for _ in 0..3 {
        b.say(Message::ModelKept(b.last(), Ok(())));
    }
    assert_eq!(b.waits(), Some(false));
    let other = b.browser.follow_rule(view, PAIR.1, &mut b.main.cx());
    assert_eq!(other, None, "no rule");
    Ok(())
}

/// A page chooses when the card comes up: a press that was on its way
/// answers nothing.
#[test]
fn a_question_takes_no_press_in_its_first_half_second() -> Result<(), &'static str> {
    let (mut b, view) = bench()?;
    b.needs(view, Reason::Page);
    b.press_now(k_yes());
    assert!(b.fetched() == 0 && b.card_up(), "never drawn");
    let start = Instant::now();
    b.browser.models_seen([Some(PLACE), None], start);
    b.press_now(k_yes());
    b.press_now(k_no());
    assert!(b.fetched() == 0 && b.card_up());
    let early = start + ARM_AFTER - Duration::from_millis(1);
    assert!(!b.browser.models_armed(early) && b.browser.models_armed(start + ARM_AFTER));
    // Moved, it counts anew.
    let moved = Rect { x: 0.0, ..PLACE };
    b.browser.models_seen([Some(moved), None], early);
    assert!(!b.browser.models_armed(start + ARM_AFTER));
    // So does another question in its place.
    b.arm_question();
    b.press_now(k_yes());
    assert_eq!(b.fetched(), 1);
    b.press_now(k_no());
    assert!(b.card_up(), "the download's own button");
    b.press(k_no());
    assert!(!b.card_up());
    Ok(())
}

#[test]
fn the_card_arms_in_the_frames_and_no_key_accepts_it() -> Result<(), &'static str> {
    let (mut b, view) = bench()?;
    b.needs(view, Reason::Page);
    b.frames();
    b.press_now(k_yes());
    assert_eq!(b.fetched(), 0, "too soon");
    b.waits_out();
    // Away and back, it counts again.
    b.browser.stopped = true;
    b.frames();
    assert!(!b.card_up());
    b.browser.stopped = false;
    b.frames();
    b.press_now(k_yes());
    assert!(b.fetched() == 0 && b.card_up(), "back just now");
    b.waits_out();
    let typed = UiEvent::Activate(k_yes());
    b.browser.window_event_here(typed, &mut b.main.cx());
    assert!(b.fetched() == 0 && b.card_up(), "by keyboard");
    b.press_now(k_yes());
    assert_eq!(b.fetched(), 1);
    b.frames();
    b.waits_out();
    let typed = UiEvent::Activate(k_no());
    b.browser.window_event_here(typed, &mut b.main.cx());
    assert!(!b.card_up(), "a key may refuse");
    Ok(())
}

/// A file the server will not give ends the waiting rule's yes, in sight.
#[test]
fn a_waiting_rule_stops_at_a_refusal_and_says_so() -> Result<(), &'static str> {
    let (mut b, view) = bench()?;
    b.needs(view, RULE);
    b.browser.models_click(Click::Yes, &mut b.main.cx());
    b.say(Message::ModelKept(b.last(), Err(Trouble::Offline)));
    b.browser.models_click(Click::No, &mut b.main.cx());
    b.browser.follow_rule(view, PAIR.0, &mut b.main.cx());
    assert!(!b.card_up());
    let (id, result) = (b.last(), Err(FetchError::Status(404)));
    b.told(EngineEvent::Fetched { id, result });
    assert!(b.card_up());
    assert_eq!((b.waits(), b.fetched()), (Some(false), 2));
    b.press(k_no());
    let next = b.browser.follow_rule(view, PAIR.0, &mut b.main.cx());
    assert_eq!((next, b.fetched()), (Some(Next::Asked), 2));
    Ok(())
}

#[test]
fn a_model_that_does_not_load_is_asked_for_again() -> Result<(), &'static str> {
    let (mut b, view) = bench()?;
    let route = Route::between(PAIR.0, PAIR.1).ok_or("no route")?;
    let model = route.models().next().ok_or("no model")?;
    b.say(Message::ModelsFound(route.files().collect()));
    assert_eq!(b.needs(view, Reason::Page), Next::Ready);
    b.say(Message::ModelLoaded(model, Some(Vec::new())));
    assert_eq!(b.needs(view, Reason::Page), Next::Ready);
    b.say(Message::ModelLoaded(model, None));
    assert_eq!(b.browser.engine.handed, [(model, true), (model, false)]);
    assert_eq!(b.needs(view, Reason::Page), Next::Asked);
    // A window without workers reads nothing, and says so.
    b.told(EngineEvent::ModelWanted(model));
    assert_eq!(b.browser.engine.handed.len(), 3);
    Ok(())
}
