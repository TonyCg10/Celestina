//! Translating a page in the window's own order, against an engine whose pages can be read.

use berilo_engine::{
    world::{Feature, FrameId, Said, WorldFrame},
    EngineEvent, ViewId,
};
use berilo_translate::{Failure, Fault, Lang, Reason, Route, Rule, Stage, Told};
use celestina_app::UiEvent;
use celestina_ui::Key;

use super::{bench::*, translate_tests::bench, Message};
use crate::{
    prefs::ActionId,
    ui::translate::k_translate,
    web::{
        models_card::{k_no, k_yes},
        translate_card::{self as card, End, Slot},
        translate_rules as rules_ui,
    },
};

const EN: Lang = Lang::ENGLISH;
const ES: Lang = Lang::SPANISH;
const ENGLISH: &str =
    "The quick brown fox jumps over the lazy dog while the people of the town watch.";

fn speaks() -> String {
    format!(r#"{{"kind":"language","lang":"en","sample":"{ENGLISH}"}}"#)
}

type Checked = Result<(), &'static str>;

fn readable(models: bool) -> Result<(Bench, ViewId), &'static str> {
    let (mut b, view) = bench()?;
    b.browser.engine.reads = true;
    if models {
        b.has_models(EN, ES)?;
    }
    Ok((b, view))
}

impl Bench {
    fn has_models(&mut self, from: Lang, to: Lang) -> Checked {
        let route = Route::between(from, to).ok_or("no route")?;
        self.say(Message::ModelsFound(route.files().collect()));
        Ok(())
    }

    fn rule(&mut self, from: Lang, to: Lang) {
        let waiting = false;
        let rule = Rule { from, to, waiting };
        self.browser.change_translation_rules(|r| r.put(rule));
    }

    fn arrives(&mut self, view: ViewId) {
        self.says(view, 1, true, &speaks());
    }

    /// The translation's script in a document of `view` says `text`.
    fn says(&mut self, view: ViewId, document: u64, top: bool, text: &str) {
        let frame = WorldFrame {
            id: FrameId::fake(document),
            top,
            url: String::new(),
        };
        let (feature, text) = (Feature::Translate, text.to_owned());
        let said = Said {
            frame,
            feature,
            text,
        };
        self.told(EngineEvent::World { view, said });
    }

    fn up(&mut self, key: Key) -> bool {
        self.main.draw(&self.browser);
        self.main.tree.node_by_key(key).is_some()
    }

    fn stage(&self, view: ViewId) -> Option<Stage> {
        self.browser.models.pages.of(view).map(|p| p.stage())
    }

    /// The page gives two texts for the last run it was asked.
    fn gives(&mut self) -> Checked {
        let (view, run) = *self.browser.engine.read.last().ok_or("not asked")?;
        let blocks = r#"[[1,"one"],[2,"two"]]"#;
        let text = format!(r#"{{"kind":"blocks","run":{run},"blocks":{blocks},"more":false}}"#);
        self.says(view, 1, true, &text);
        Ok(())
    }

    /// The translator answers the last batch whole.
    fn translates(&mut self) -> Checked {
        let batch = berilo_translate::BatchId(self.browser.engine.batches.len() as u32);
        let blocks = self.browser.engine.batches.last().ok_or("no batch")?;
        for block in blocks.blocks.clone() {
            self.told(EngineEvent::Translated(Told::Block {
                batch,
                block: block.id,
                text: Some(block.text.to_uppercase()),
            }));
        }
        let result = Ok(());
        self.told(EngineEvent::Translated(Told::Ended { batch, result }));
        Ok(())
    }

    fn downloads_all(&mut self) {
        for _ in 0..3 {
            self.say(Message::ModelKept(self.last(), Ok(())));
        }
    }

    fn settings(&mut self) {
        self.press(crate::ui::k_settings());
        assert!(self.up(crate::prefs_ui::k_search()));
    }

    fn picks(&mut self, slot: Slot, lang: Lang) {
        let effects = vec![crate::ui::Effect::Language(slot, lang)];
        self.browser.apply(effects, &mut self.main.cx());
    }

    fn target(&self) -> Option<Lang> {
        Some(self.browser.translation_rules()?.rule(EN)?.to)
    }
}

#[test]
fn an_engine_that_reads_no_page_shows_nothing() -> Checked {
    let (mut b, view) = bench()?;
    b.arrives(view);
    assert!(b.stage(view).is_none() && !b.up(k_translate()));
    b.settings();
    assert!(!b.up(crate::prefs_ui::k_setting("translate_always")));
    Ok(())
}

#[test]
fn the_button_offers_and_the_page_is_translated_and_back() -> Checked {
    let (mut b, view) = readable(true)?;
    b.arrives(view);
    assert!(b.up(k_translate()) && !b.up(card::k_card()));
    b.press(k_translate());
    assert!(b.up(card::k_translate()));
    assert!(b.browser.engine.read.is_empty(), "nothing read before");
    b.press(card::k_translate());
    b.gives()?;
    b.translates()?;
    let put: Vec<_> = b.browser.engine.put.iter().map(|p| p.2.clone()).collect();
    assert_eq!(put, ["ONE", "TWO"]);
    assert!(b.up(card::k_original()));
    b.press(card::k_original());
    assert_eq!(b.browser.engine.restored.len(), 1);
    assert!(!b.up(card::k_card()) && b.up(k_translate()));
    Ok(())
}

#[test]
fn a_rule_translates_by_itself() -> Checked {
    let (mut b, view) = readable(true)?;
    b.rule(EN, ES);
    b.arrives(view);
    assert_eq!(b.browser.engine.read.len(), 1);
    b.gives()?;
    b.translates()?;
    assert_eq!(b.stage(view), Some(Stage::Translated));
    assert!(!b.up(card::k_card()), "no card came up");
    Ok(())
}

#[test]
fn a_page_heard_before_the_rules_waits_for_them() -> Checked {
    let (mut b, view) = readable(true)?;
    b.rule(EN, ES);
    let id = b.browser.profile.id.clone();
    let rules = b.browser.rules.remove(&id).ok_or("no rules")?;
    b.arrives(view);
    assert!(b.stage(view).is_none());
    b.browser.rules.insert(id, rules);
    b.browser.early_pages(&mut b.main.cx());
    assert_eq!(b.stage(view), Some(Stage::Reading));
    Ok(())
}

#[test]
fn missing_models_are_asked_for_and_then_the_page_is_read() -> Checked {
    let (mut b, view) = readable(false)?;
    b.arrives(view);
    b.press(k_translate());
    b.press(card::k_translate());
    assert!(b.card_up() && b.fetched() == 0);
    b.press(k_yes());
    b.downloads_all();
    assert_eq!(b.stage(view), Some(Stage::Reading));

    let (mut b, view) = readable(false)?;
    b.arrives(view);
    b.press(k_translate());
    b.press(card::k_translate());
    b.press(k_no());
    assert_eq!(b.stage(view), Some(Stage::Original));
    assert!(!b.card_up() && !b.up(card::k_card()));
    Ok(())
}

#[test]
fn another_language_is_asked_about_anew() -> Checked {
    let (mut b, view) = readable(false)?;
    let french = Lang::of("fr").ok_or("no French")?;
    b.arrives(view);
    b.press(k_translate());
    b.press(card::k_translate());
    b.picks(Slot::Card(End::To), french);
    let shown = b.browser.models().shown().ok_or("no question")?;
    assert_eq!((shown.from, shown.to), (EN, french));
    // The offer itself asks nothing until its button.
    let (mut b, view) = readable(false)?;
    b.arrives(view);
    b.press(k_translate());
    b.picks(Slot::Card(End::To), french);
    assert!(b.browser.models().shown().is_none() && b.up(card::k_translate()));
    Ok(())
}

#[test]
fn leaving_stops_the_translation() -> Checked {
    let (mut b, view) = readable(true)?;
    b.rule(EN, ES);
    b.arrives(view);
    b.gives()?;
    b.told(EngineEvent::CertState { view, error: false });
    assert_eq!(b.browser.engine.batches_stopped.len(), 1);
    assert!(b.stage(view).is_none() && !b.up(k_translate()));
    b.translates()?;
    assert!(
        b.browser.engine.put.is_empty(),
        "nothing into the next page"
    );
    Ok(())
}

#[test]
fn another_document_is_another_page() -> Checked {
    let (mut b, view) = readable(true)?;
    b.rule(EN, ES);
    b.arrives(view);
    b.gives()?;
    // Its language comes before the reset of the document it replaced.
    b.says(view, 2, true, &speaks());
    assert_eq!(b.browser.engine.batches_stopped.len(), 1);
    assert_eq!(b.browser.engine.read.len(), 2);
    b.browser.engine.sends.clear();
    b.told(EngineEvent::CertState { view, error: false });
    let check = (Feature::Translate, r#"{"op":"check"}"#.to_owned());
    assert!(b.stage(view).is_none() && b.browser.engine.sends.contains(&check));
    b.says(view, 2, true, &speaks());
    assert_eq!(b.stage(view), Some(Stage::Reading));
    Ok(())
}

#[test]
fn a_frame_or_a_made_up_report_is_not_heard() -> Checked {
    let (mut b, view) = readable(true)?;
    b.says(view, 1, false, &speaks());
    b.says(view, 1, true, "en");
    assert!(b.stage(view).is_none());
    Ok(())
}

#[test]
fn a_translator_that_fails_says_so_and_restores() -> Checked {
    let (mut b, view) = readable(true)?;
    b.arrives(view);
    b.press(k_translate());
    b.press(card::k_translate());
    b.gives()?;
    let batch = berilo_translate::BatchId(1);
    let result = Err(Failure::Translator);
    b.told(EngineEvent::Translated(Told::Ended { batch, result }));
    assert_eq!(b.browser.engine.restored.len(), 1);
    assert!(b.up(card::k_close()) && b.up(card::k_translate()));
    Ok(())
}

#[test]
fn what_the_page_does_not_take_is_seen() -> Checked {
    let (mut b, view) = readable(true)?;
    b.rule(EN, ES);
    b.arrives(view);
    b.gives()?;
    b.browser.engine.gone = true;
    let batch = berilo_translate::BatchId(1);
    let (block, text) = (1, Some("ONE".to_owned()));
    b.told(EngineEvent::Translated(Told::Block { batch, block, text }));
    let failed = |fault| Some(Stage::Failed(fault));
    assert_eq!(b.stage(view), failed(Fault::Translator));
    assert_eq!(b.browser.engine.restored.len(), 1);
    b.press(k_translate());
    b.press(card::k_translate());
    assert_eq!(b.stage(view), failed(Fault::NoText), "not reading for ever");
    Ok(())
}

#[test]
fn never_this_language_takes_the_button_away() -> Checked {
    let (mut b, view) = readable(true)?;
    b.arrives(view);
    b.press(k_translate());
    b.press(card::k_never());
    assert!(b.stage(view).is_none() && !b.up(k_translate()));
    b.arrives(view);
    assert!(b.stage(view).is_none());
    Ok(())
}

#[test]
fn the_cards_switch_keeps_and_drops_the_rule() -> Checked {
    let (mut b, view) = readable(true)?;
    b.arrives(view);
    b.press(k_translate());
    b.press(card::k_translate());
    b.gives()?;
    b.translates()?;
    b.press(card::k_always());
    assert_eq!(b.target(), Some(ES));
    b.press(card::k_always());
    assert_eq!(b.target(), None);
    // Another target for the same language is asked about.
    let french = Lang::of("fr").ok_or("no French")?;
    b.rule(EN, french);
    b.press(card::k_always());
    assert_eq!(b.target(), Some(french));
    assert!(b.card_up());
    b.press(k_yes());
    assert_eq!(b.target(), Some(ES));
    assert!(b.up(card::k_original()), "the card is back");
    Ok(())
}

#[test]
fn a_rule_is_added_from_the_settings() -> Checked {
    let (mut b, _) = readable(false)?;
    b.settings();
    assert!(b.up(crate::prefs_ui::k_setting("translate_always")));
    let add = |b: &mut Bench| {
        let event = crate::prefs_ui::Event::Action(ActionId::TranslateAlways);
        let effects = vec![crate::ui::Effect::SettingsAsk(Box::new(event))];
        b.browser.apply(effects, &mut b.main.cx());
    };
    let asks = |b: &Bench| b.browser.models().shown().map(|s| s.reason);
    add(&mut b);
    assert_eq!(asks(&b), Some(Reason::Rule { replaces: None }));
    b.press(k_no());
    assert!(asks(&b).is_none() && b.target().is_none());
    add(&mut b);
    b.press(k_yes());
    b.downloads_all();
    assert_eq!(b.target(), Some(ES));
    assert!(b.browser.models.pages.form.is_none());

    // The same source into another language asks before it changes.
    let french = Lang::of("fr").ok_or("no French")?;
    b.picks(Slot::Into(EN), french);
    let replaces = Some(ES);
    assert_eq!(asks(&b), Some(Reason::Rule { replaces }));
    assert!(b.browser.rule_form_dismissed(&mut b.main.cx()));
    assert_eq!(b.target(), Some(ES));
    b.press(rules_ui::k_remove(EN));
    assert_eq!(b.target(), None);

    // Its models are here already: nothing is downloaded.
    let fetched = b.fetched();
    add(&mut b);
    b.press(rules_ui::k_add());
    assert_eq!((b.target(), b.fetched()), (Some(ES), fetched));
    Ok(())
}

#[test]
fn the_settings_question_arms_in_the_frames() -> Checked {
    for typed in [false, true] {
        let (mut b, _) = readable(false)?;
        b.settings();
        let event = crate::prefs_ui::Event::Action(ActionId::TranslateAlways);
        let effects = vec![crate::ui::Effect::SettingsAsk(Box::new(event))];
        b.browser.apply(effects, &mut b.main.cx());
        b.frames();
        assert!(!b.up(k_yes()), "the dialog is not in the content");
        b.press_now(k_yes());
        assert_eq!(b.fetched(), 0, "too soon");
        b.waits_out();
        let press = if typed {
            UiEvent::Activate
        } else {
            UiEvent::Click
        };
        b.browser
            .window_event_here(press(k_yes()), &mut b.main.cx());
        assert_eq!(b.fetched(), 1);
        b.frames();
        b.waits_out();
        b.press_now(k_no());
        assert!(b.browser.models().shown().is_none());
    }
    Ok(())
}

#[test]
fn a_refused_language_is_offered_again_from_the_settings() -> Checked {
    let (mut b, view) = readable(true)?;
    b.settings();
    b.picks(Slot::Never, EN);
    b.arrives(view);
    assert!(b.stage(view).is_none());
    b.press(rules_ui::k_offer(EN));
    b.arrives(view);
    assert_eq!(b.stage(view), Some(Stage::Original));
    Ok(())
}

#[test]
fn what_is_offered_and_into_what_are_the_settings() -> Checked {
    let (mut b, view) = readable(true)?;
    let french = Lang::of("fr").ok_or("no French")?;
    b.arrives(view);
    b.settings();
    assert!(b.up(crate::prefs_ui::k_setting("translate_to")));
    b.picks(Slot::Own, french);
    assert_eq!(b.browser.settings.translate_to, french);
    let pair = |b: &Bench| b.browser.models.pages.of(view).map(|p| p.pair());
    assert_eq!(pair(&b), Some((EN, french)));
    b.press(crate::prefs_ui::k_setting("translate_offer"));
    assert!(!b.browser.settings.translate_offer && pair(&b).is_none());
    b.arrives(view);
    assert!(pair(&b).is_none());
    // A rule holds all the same.
    b.rule(EN, ES);
    b.arrives(view);
    assert_eq!(b.stage(view), Some(Stage::Reading));
    Ok(())
}

#[test]
fn a_deleted_model_leaves_the_list_and_its_rule_says_so() -> Checked {
    let (mut b, _) = readable(true)?;
    b.rule(EN, ES);
    b.settings();
    let route = Route::between(EN, ES).ok_or("no route")?;
    let model = route.models().next().ok_or("no model")?;
    assert!(b.up(rules_ui::k_delete(model)));
    // It was not deleted: it stays.
    b.say(Message::ModelDeleted(model, false));
    assert!(b.browser.models().ready(EN, ES) && b.up(rules_ui::k_delete(model)));
    b.say(Message::ModelDeleted(model, true));
    assert!(!b.browser.models().ready(EN, ES) && !b.up(rules_ui::k_delete(model)));
    assert_eq!(b.target(), Some(ES), "the rule stays");
    Ok(())
}
