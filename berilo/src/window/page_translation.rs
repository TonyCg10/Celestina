//! Page translation in the window: what each page's language brings, its text between the page and the
//! translator, the card under the address bar and the rules' part of the settings. What happens when is
//! `berilo_translate::Page`'s; the models are `translate`'s. The page is read and written by its script in Berilo's
//! isolated world (threat model 6.16).

use std::{collections::HashMap, sync::LazyLock};

use berilo_core::ProfileId;
use berilo_engine::{
    world::{Feature, FrameId, Frames, Said, Script},
    EngineEvent, ViewId,
};
use berilo_translate::{
    message::{text, Command, Report},
    page_language,
    script::script,
    Adding, Arrival, Batch, BatchId, Card, Ends, Found, Lang, Next, Offers, Page, Reason, Route,
    Rule, Rules, Stage, Step, Told,
};
use celestina_app::{AppCx, Key, UiEvent, ViewCx, WindowId};
use celestina_ui::View;

use super::{Browser, Host};
use crate::{
    copy, prefs_ui,
    ui::{sheets, Effect},
    web::{
        translate_card::{self, changed, choices, Click, End, Slot},
        translate_rules::{self as rules_ui, Dialog, RuleRow, Says},
    },
};

static SCRIPT: LazyLock<Script> = LazyLock::new(|| {
    let feature = Feature::Translate;
    let source = script(feature.report(), feature.hear());
    Script::new(feature, Frames::Top, source)
});

/// Every page that can be translated, by its view.
#[derive(Default)]
pub(super) struct Pages {
    of: HashMap<ViewId, Page>,
    /// The views that have the script, and the document of each whose script
    /// spoke last.
    heard: HashMap<ViewId, Option<FrameId>>,
    /// The last run handed out; each document's is its own.
    runs: u32,
    /// Pages whose language came before the rules or the models were read.
    early: Vec<(ViewId, Lang)>,
    /// The settings' dialog that adds a rule.
    pub(super) form: Option<Form>,
}

impl Pages {
    pub(super) fn of(&self, view: ViewId) -> Option<&Page> {
        self.of.get(&view)
    }
}

#[derive(Clone)]
pub(super) struct Form {
    window: Option<WindowId>,
    profile: ProfileId,
    pair: (Lang, Lang),
}

/// The page of a view and the translator.
struct At<'a, E> {
    engine: &'a mut E,
    view: ViewId,
    frame: Option<FrameId>,
}

impl<E: Host> Ends for At<'_, E> {
    fn blocks(&mut self, run: u32) -> bool {
        self.frame
            .is_some_and(|frame| self.engine.page_blocks(self.view, frame, run))
    }
    fn put(&mut self, run: u32, block: u32, text: &str) -> bool {
        self.frame
            .is_some_and(|frame| self.engine.page_put(self.view, frame, run, block, text))
    }
    fn restore(&mut self, run: u32) {
        if let Some(frame) = self.frame {
            self.engine.page_restore(self.view, frame, run);
        }
    }
    fn translate(&mut self, route: Route, batch: Batch) -> BatchId {
        self.engine.translate(route, batch)
    }
    fn stop(&mut self, batch: BatchId) {
        self.engine.stop_translating(batch);
    }
}

impl<E: Host> Browser<E> {
    /// Gives the script to every view that has none yet.
    pub(super) fn arm_translation(&mut self) {
        if !self.engine.reads_pages() {
            return;
        }
        let tabs = std::iter::once(&self.tabs).chain(self.parked.iter().map(|p| &p.tabs));
        for view in tabs.flat_map(|tabs| tabs.live_views()) {
            self.models.pages.heard.entry(view).or_insert_with(|| {
                self.engine.world(view, &SCRIPT);
                None
            });
        }
    }

    /// After `models_heard`, which drops the page of a document that is gone.
    pub(super) fn page_script_heard(&mut self, event: &EngineEvent, cx: &mut AppCx<'_>) {
        match event {
            // The new document may have spoken before this reset: it says its
            // language again. To one that is gone nothing goes.
            EngineEvent::CertState { view, .. } => {
                if let Some(heard) = self.models.pages.heard.get_mut(view) {
                    let check = text(Command::Check);
                    *heard = heard.filter(|frame| {
                        let feature = Feature::Translate;
                        self.engine.world_send_anew(*view, *frame, feature, &check)
                    });
                }
            }
            EngineEvent::World { view, said } if said.feature == Feature::Translate => {
                self.page_said(*view, said, cx);
            }
            EngineEvent::Closed { view } => {
                self.models.pages.heard.remove(view);
            }
            _ => {}
        }
    }

    fn page_said(&mut self, view: ViewId, said: &Said, cx: &mut AppCx<'_>) {
        let Some(report) = Report::parse(&said.text).filter(|_| said.frame.top) else {
            return;
        };
        let Some(heard) = self.models.pages.heard.get_mut(&view) else {
            return;
        };
        if heard.replace(said.frame.id) != Some(said.frame.id) {
            self.page_left(view);
        }
        match report {
            Report::Language { lang, sample } => {
                self.page_language_heard(view, lang.as_deref(), &sample, cx);
            }
            Report::Blocks { run, found } => self.page_blocks_heard(view, run, found, cx),
        }
    }

    /// The document of `view`, in the handled window, says its language, and
    /// the start of its text. Both are the page's word.
    fn page_language_heard(
        &mut self,
        view: ViewId,
        attribute: Option<&str>,
        sample: &str,
        cx: &mut AppCx<'_>,
    ) {
        let fresh = self.tabs.owns(view) && !self.models.pages.of.contains_key(&view);
        if !fresh || !self.engine.reads_pages() {
            return;
        }
        if let Some(from) = page_language(attribute, sample) {
            self.page_in(view, from, cx);
            self.sync_translation();
            cx.redraw();
        }
    }

    /// The document of `view` gave text, for the run it was asked with.
    fn page_blocks_heard(&mut self, view: ViewId, run: u32, found: Found, cx: &mut AppCx<'_>) {
        self.with_page(view, |page, at| page.found(run, found, at));
        self.sync_translation();
        cx.redraw();
    }

    fn with_page<R>(
        &mut self,
        view: ViewId,
        act: impl FnOnce(&mut Page, &mut At<'_, E>) -> R,
    ) -> Option<R> {
        let frame = self.models.pages.heard.get(&view).copied().flatten();
        let page = self.models.pages.of.get_mut(&view)?;
        let engine = &mut self.engine;
        Some(act(
            page,
            &mut At {
                engine,
                view,
                frame,
            },
        ))
    }

    fn page_in(&mut self, view: ViewId, from: Lang, cx: &mut AppCx<'_>) {
        let rules = self.translation_rules().filter(|_| self.models().known());
        let Some(rules) = rules else {
            self.models.pages.early.retain(|(v, _)| *v != view);
            self.models.pages.early.push((view, from));
            return;
        };
        let (pair, ruled) = match rules.arrival(from, self.offers()) {
            Arrival::Nothing => return,
            Arrival::Offer(from, to) => ((from, to), false),
            Arrival::Translate(from, to) => ((from, to), true),
        };
        let page = Page::new(pair.0, pair.1);
        self.models.pages.of.insert(view, page);
        if !ruled {
            return;
        }
        if self.models().ready(pair.0, pair.1) {
            self.page_begins(view);
        } else if let Some(next) = self.follow_rule(view, from, cx) {
            self.page_waits(view, next);
        }
    }

    fn offers(&self) -> Offers {
        Offers {
            on: self.settings.translate_offer,
            into: self.settings.translate_to,
        }
    }

    /// The person changed what is offered: so do the pages still in their own
    /// language. One that had no button gets it with its next document.
    pub(super) fn offers_changed(&mut self) {
        let offers = self.offers();
        let (own, parked) = ((&self.tabs, &self.profile.id), &self.parked);
        let rules = &self.rules;
        self.models.pages.of.retain(|view, page| {
            let panes = parked.iter().map(|p| (&p.tabs, &p.profile));
            let mut windows = std::iter::once(own).chain(panes);
            let profile = windows.find(|(tabs, _)| tabs.owns(*view)).map(|w| w.1);
            let Some(rules) = profile.and_then(|id| rules.get(id)) else {
                return true;
            };
            if page.stage() != Stage::Original {
                return true;
            }
            match rules.arrival(page.pair().0, offers) {
                Arrival::Nothing => return false,
                Arrival::Offer(from, to) => {
                    page.choose(from, to);
                }
                Arrival::Translate(..) => {}
            }
            true
        });
    }

    /// Takes the pages that came too early, now that something was read.
    pub(super) fn early_pages(&mut self, cx: &mut AppCx<'_>) {
        let back = self.live_window();
        for (view, from) in std::mem::take(&mut self.models.pages.early) {
            if self.owner_of(view).is_some_and(|owner| self.enter(owner)) {
                self.page_in(view, from, cx);
            }
        }
        self.enter(back);
        self.sync_translation();
    }

    fn page_begins(&mut self, view: ViewId) {
        let run = self.models.pages.runs.wrapping_add(1).max(1);
        self.models.pages.runs = run;
        self.with_page(view, |page, at| page.begin(run, at));
    }

    fn page_waits(&mut self, view: ViewId, next: Next) {
        match next {
            Next::Ready => self.page_begins(view),
            Next::Asked | Next::Started | Next::Busy => {
                self.with_page(view, |page, _| page.await_models());
            }
            Next::Impossible => {}
        }
    }

    /// Part of a batch came back; `true` when the handled window changed.
    pub(super) fn page_told(&mut self, told: &Told) -> bool {
        let mut moved = None;
        for (view, page) in &mut self.models.pages.of {
            let (view, before) = (*view, page.stage());
            let mut at = At {
                engine: &mut self.engine,
                view,
                frame: self.models.pages.heard.get(&view).copied().flatten(),
            };
            if page.heard(told, &mut at) {
                moved = (page.open || page.stage() != before).then_some(view);
                break;
            }
        }
        let Some(view) = moved else { return false };
        self.sync_translation();
        // What the translator says belongs to no window: the page's may be
        // another one.
        let owner = self.owner_of(view).flatten();
        if let Some(wake) = owner.and_then(|id| self.wakers.get(&id)) {
            wake();
        }
        true
    }

    /// The document of `view` is gone; `true` when it could be translated.
    pub(super) fn page_left(&mut self, view: ViewId) -> bool {
        self.models.pages.early.retain(|(v, _)| *v != view);
        self.with_page(view, |page, at| page.leave(at));
        let had = self.models.pages.of.remove(&view).is_some();
        if had {
            self.sync_translation();
        }
        had
    }

    /// Goes on with who waited, once no question nor download is under way.
    pub(super) fn models_settled(&mut self) {
        if self.models.desk.busy() {
            return;
        }
        let failed = self.models.desk.shown();
        let asked = self.models.asked.as_ref().and_then(|(view, _)| *view);
        let held = failed.and(asked);
        let pages = self.models.pages.of.iter();
        let waiting: Vec<(ViewId, (Lang, Lang))> = pages
            .filter(|(_, page)| page.stage() == Stage::Models)
            .map(|(view, page)| (*view, page.pair()))
            .collect();
        for (view, (from, to)) in waiting {
            if self.models.desk.ready(from, to) {
                self.page_begins(view);
            } else if Some(view) != held {
                self.with_page(view, |page, _| page.no_models());
            }
        }
        if failed.is_none() {
            self.ask_for_form();
        }
    }

    /// The person refused the models the card asked for: it closes.
    pub(super) fn page_refused_models(&mut self) {
        let asked = self.models.asked.as_ref().and_then(|(view, _)| *view);
        let paged = self.models.desk.shown().map(|s| s.reason) == Some(Reason::Page);
        match asked {
            Some(view) if paged => {
                self.with_page(view, |page, _| page.open = false);
            }
            Some(_) => {}
            None => self.models.pages.form = None,
        }
    }

    /// A question or a failure on show gives way to what the person asks
    /// now; a download goes on.
    fn models_give_way(&mut self) {
        let shown = self.models.desk.shown();
        if shown.is_some_and(|s| !matches!(s.step, Step::Downloading(_))) {
            if matches!(self.models.asked, Some((None, _))) {
                self.models.pages.form = None;
            }
            self.models_dropped();
        }
    }

    fn page_translates(&mut self, view: ViewId, cx: &mut AppCx<'_>) {
        let Some((from, to)) = self.models.pages.of(view).map(Page::pair) else {
            return;
        };
        self.models_give_way();
        if self.models().ready(from, to) {
            self.page_begins(view);
            return;
        }
        let next = self.ask_models(Some(view), (from, to), Reason::Page, cx);
        self.page_waits(view, next);
    }

    /// The address bar's button.
    pub(super) fn translate_toggled(&mut self, cx: &mut AppCx<'_>) {
        if let Some(shown) = self.models_in(self.window) {
            if !matches!(shown.step, Step::Downloading(_)) {
                self.models_click(crate::web::models_card::Click::No, cx);
            }
            return;
        }
        if let Some(view) = self.card_page(self.window) {
            self.with_page(view, |page, _| page.open = !page.open);
        }
    }

    /// The card of `window` and its page, unless the models' question is in
    /// its place.
    fn translate_in(&self, window: Option<WindowId>) -> Option<(ViewId, Card)> {
        let view = self.card_page(window)?;
        let page = self.models.pages.of(view).filter(|page| page.open)?;
        if self.models_in(window).is_some() {
            return None;
        }
        let rules = self.rules.get(&self.drawn(window)?.profile.id)?;
        Some((view, page.card(rules)))
    }

    pub(super) fn translate_card(&self, window: Option<WindowId>, cx: &ViewCx<'_>) -> Option<View> {
        let (_, card) = self.translate_in(window)?;
        Some(sheets::hang(self.drawn(window)?.ui, cx, |at| {
            translate_card::view(&card, at, sheets::ANCHOR_WIDTH, cx)
        }))
    }

    /// The card, for a press outside it, while a window shows it.
    pub(super) fn translate_card_key(&self) -> Option<Key> {
        let mut windows = self.windows().into_iter();
        let up = windows.any(|window| self.translate_in(window).is_some());
        up.then(translate_card::k_card)
    }

    pub(super) fn close_translate_card(&mut self, cx: &mut AppCx<'_>) {
        if let Some((view, _)) = self.translate_in(self.window) {
            self.with_page(view, |page, _| page.open = false);
            self.sync_translation();
            cx.redraw();
        }
    }

    /// A click on the card, or on the settings' rows and dialog; `true` when
    /// `ev` was of one.
    pub(super) fn translate_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        let (UiEvent::Click(key) | UiEvent::Activate(key)) = ev else {
            return false;
        };
        let effects = if let Some(click) = translate_card::clicked(*key) {
            self.card_click(click, *key, cx)
        } else if let Some(click) = rules_ui::clicked(*key) {
            self.rules_click(click, *key)
        } else {
            return false;
        };
        self.apply(effects, cx);
        true
    }

    fn card_click(&mut self, click: Click, key: Key, cx: &mut AppCx<'_>) -> Vec<Effect> {
        let asks = self.models_in(self.window).is_some();
        let card = self.translate_in(self.window).map(|(view, _)| view);
        let front = self.card_page(self.window).filter(|_| asks);
        let Some(view) = card.or(front) else {
            return Vec::new();
        };
        let Some(pair) = self.models.pages.of(view).map(Page::pair) else {
            return Vec::new();
        };
        match click {
            Click::Translate => self.page_translates(view, cx),
            Click::Pick(end) => {
                let now = match end {
                    End::From => pair.0,
                    End::To => pair.1,
                };
                let all = choices(end, pair);
                return self.ui.pick_language(key, Slot::Card(end), Some(now), &all);
            }
            Click::Never => self.never_offered(pair.0),
            Click::Original | Click::Cancel | Click::Close => {
                self.with_page(view, |page, at| {
                    page.open = false;
                    // Closing the card leaves a translation as it is.
                    if click != Click::Close || !page.lit() {
                        page.original(at);
                    }
                });
            }
            Click::Always => self.always_toggled(view, pair, cx),
        }
        Vec::new()
    }

    fn never_offered(&mut self, lang: Lang) {
        self.change_translation_rules(|rules| rules.refuse(lang));
        let tabs = &self.tabs;
        self.models.pages.of.retain(|view, page| {
            let offers = page.stage() == Stage::Original && page.pair().0 == lang;
            !(offers && tabs.owns(*view))
        });
    }

    fn always_toggled(&mut self, view: ViewId, (from, to): (Lang, Lang), cx: &mut AppCx<'_>) {
        let adding = self.translation_rules().map(|r| r.adding(from, to));
        match adding {
            Some(Adding::Same) => self.change_translation_rules(|rules| rules.remove(from)),
            Some(Adding::New) => self.change_translation_rules(|rules| {
                rules.put(Rule {
                    from,
                    to,
                    waiting: false,
                })
            }),
            Some(Adding::Changes(now)) => {
                self.models_give_way();
                let replaces = Some(now);
                let reason = Reason::Rule { replaces };
                if self.ask_models(Some(view), (from, to), reason, cx) == Next::Busy {
                    self.ui
                        .post("circle-alert", copy::RULE_BUSY.to_owned(), None);
                }
            }
            Some(Adding::Impossible) | None => {}
        }
    }

    /// A language picked from a menu.
    pub(super) fn language_picked(&mut self, slot: Slot, lang: Lang, cx: &mut AppCx<'_>) {
        match slot {
            Slot::Card(end) => {
                let Some(view) = self.card_page(self.window) else {
                    return;
                };
                let Some(pair) = self.models.pages.of(view).map(Page::pair) else {
                    return;
                };
                // A question is asked again about the new pair; models that
                // are there wait for the card's own button.
                let asked = self.models_in(self.window).is_some();
                if asked {
                    self.models_give_way();
                }
                let (from, to) = changed(end, lang, pair);
                let free = self.with_page(view, |page, _| {
                    page.open = true;
                    page.choose(from, to)
                });
                if asked && free == Some(true) && !self.models().ready(from, to) {
                    self.page_translates(view, cx);
                }
            }
            Slot::Rule(end) => {
                if let Some(form) = self.form_here() {
                    self.rule_form(changed(end, lang, form.pair));
                }
            }
            Slot::Into(from) => {
                let now = self.translation_rules().and_then(|r| r.rule(from));
                if now.is_some_and(|rule| rule.to != lang) {
                    self.rule_form((from, lang));
                }
            }
            Slot::Never => self.change_translation_rules(|rules| rules.refuse(lang)),
            Slot::Own if lang.is_target() => {
                let mut values = self.settings.clone();
                values.translate_to = lang;
                self.apply_settings(values, true);
            }
            Slot::Own => {}
        }
    }

    /// The settings row that adds a rule was pressed.
    pub(super) fn rule_adding(&mut self) {
        let Some(rules) = self.translation_rules() else {
            return;
        };
        let own = self.settings.translate_to;
        let first = if own == Lang::ENGLISH {
            Lang::SPANISH
        } else {
            Lang::ENGLISH
        };
        let others = choices(End::From, (first, own)).into_iter();
        let mut from = std::iter::once(first).chain(others.filter(|l| *l != own));
        let from = from.find(|from| rules.rule(*from).is_none());
        self.rule_form((from.unwrap_or(first), own));
    }

    /// The settings row that adds a language never offered was pressed.
    pub(super) fn never_adding(&mut self) -> Vec<Effect> {
        let Some(rules) = self.translation_rules() else {
            return Vec::new();
        };
        let own = self.settings.translate_to;
        let can = |from: &Lang| Route::between(*from, own).is_some();
        let mut all: Vec<Lang> = Lang::all().filter(can).collect();
        all.retain(|lang| !rules.never().contains(lang));
        translate_card::by_name(&mut all);
        let anchor = prefs_ui::k_setting("translate_never");
        self.ui.pick_language(anchor, Slot::Never, None, &all)
    }

    /// The dialog about the rule of `pair`, with the question its models
    /// need or the one for changing another rule.
    fn rule_form(&mut self, pair: (Lang, Lang)) {
        self.models_give_way();
        self.models.pages.form = Some(Form {
            window: self.window,
            profile: self.profile.id.clone(),
            pair,
        });
        self.ask_for_form();
    }

    fn ask_for_form(&mut self) {
        let Some(form) = self.models.pages.form.clone() else {
            return;
        };
        let (from, to) = form.pair;
        let adding = self.rules.get(&form.profile).map(|r| r.adding(from, to));
        let replaces = match adding {
            Some(Adding::New) => None,
            Some(Adding::Changes(now)) => Some(now),
            _ => return,
        };
        let reason = Reason::Rule { replaces };
        if self.models.desk.ask(from, to, reason) == Next::Asked {
            self.models.asked = Some((None, form.profile));
        }
    }

    fn form_here(&self) -> Option<&Form> {
        let form = self.models.pages.form.as_ref()?;
        (form.window == self.window && self.ui.settings_page().is_some()).then_some(form)
    }

    /// Whether the handled window's dialog shows the models' question.
    pub(super) fn rule_asks(&self) -> bool {
        let own = matches!(self.models.asked, Some((None, _)));
        own && self.form_here().is_some() && self.models.desk.shown().is_some()
    }

    /// Escape over the dialog; `true` when it was up.
    pub(super) fn rule_form_dismissed(&mut self, cx: &mut AppCx<'_>) -> bool {
        let here = self.form_here().is_some();
        if here {
            self.rule_form_closed();
            self.sync_translation();
            cx.redraw();
        }
        here
    }

    /// The dialog goes, and its question or download with it: the rule is not
    /// added.
    fn rule_form_closed(&mut self) {
        self.models.pages.form = None;
        let own = matches!(self.models.asked, Some((None, _)));
        if own && self.models.desk.shown().is_some() {
            self.models_dropped();
        }
    }

    fn rules_click(&mut self, click: rules_ui::Click, key: Key) -> Vec<Effect> {
        let Some(rules) = self.translation_rules() else {
            return Vec::new();
        };
        let form = self.form_here().map(|form| form.pair);
        match click {
            rules_ui::Click::Into(from) => {
                let Some(Rule { to, .. }) = rules.rule(from) else {
                    return Vec::new();
                };
                let mut all = choices(End::To, (from, to));
                all.retain(|lang| *lang != from);
                return self.ui.pick_language(key, Slot::Into(from), Some(to), &all);
            }
            rules_ui::Click::Remove(from) => {
                self.change_translation_rules(|rules| rules.remove(from));
            }
            rules_ui::Click::Offer(lang) => {
                self.change_translation_rules(|rules| rules.offer_again(lang));
            }
            rules_ui::Click::Delete(model) => self.delete_model(model),
            rules_ui::Click::Pick(end) => {
                let Some(pair) = form else { return Vec::new() };
                let now = match end {
                    End::From => pair.0,
                    End::To => pair.1,
                };
                let all = choices(end, pair);
                return self.ui.pick_language(key, Slot::Rule(end), Some(now), &all);
            }
            rules_ui::Click::Add => {
                if let Some((from, to)) = form.filter(|p| self.models().ready(p.0, p.1)) {
                    self.change_translation_rules(|rules| {
                        let waiting = false;
                        rules.adding(from, to) == Adding::New
                            && rules.put(Rule { from, to, waiting })
                    });
                    self.models.pages.form = None;
                }
            }
            rules_ui::Click::Cancel => self.models.pages.form = None,
        }
        Vec::new()
    }

    fn rule_dialog(&self, form: &Form, rules: &Rules) -> Dialog {
        let (from, to) = form.pair;
        let asked = matches!(self.models.asked, Some((None, _)));
        if let Some(shown) = self.models.desk.shown().filter(|_| asked) {
            return Dialog::Models(shown);
        }
        let says = match rules.adding(from, to) {
            Adding::New if self.models().ready(from, to) => Says::Ready,
            Adding::New | Adding::Changes(_) => Says::Busy,
            Adding::Same => Says::Same,
            Adding::Impossible => Says::NoWay,
        };
        Dialog::Form { from, to, says }
    }

    /// Gives each window the buttons of its tabs and the settings page's
    /// rows. Nothing while no page can be read.
    pub(super) fn sync_translation(&mut self) {
        if !self.engine.reads_pages() {
            return;
        }
        let form = self.models.pages.form.as_ref();
        let orphan = form.is_some_and(|form| {
            let drawn = self.drawn(form.window);
            !drawn.is_some_and(|d| d.ui.settings_page().is_some())
        });
        if orphan {
            self.rule_form_closed();
        }
        let kept: Vec<_> = self.models().models().collect();
        let kept: Vec<_> = kept
            .into_iter()
            .map(|model| (model, self.models.leaving.contains(&model)))
            .collect();
        for window in self.windows() {
            let Some(drawn) = self.drawn(window) else {
                continue;
            };
            let pages = self.models.pages.of.iter();
            let buttons = pages
                .filter_map(|(view, page)| {
                    Some((drawn.tabs.tab_of(*view)?, page.open || page.lit()))
                })
                .collect();
            let rules = self.rules.get(&drawn.profile.id);
            let form = self.models.pages.form.as_ref();
            let form = form.filter(|form| form.window == window);
            let shown = rules.map(|rules| rules_ui::Shown {
                always: rules
                    .always()
                    .map(|rule| RuleRow::of(rule, self.models()))
                    .collect(),
                never: rules.never().to_vec(),
                kept: kept.clone(),
                dialog: form.map(|form| self.rule_dialog(form, rules)),
            });
            let ui = if self.window == window {
                &mut self.ui
            } else if let Some(pane) = self.parked.iter_mut().find(|p| p.window == window) {
                &mut pane.ui
            } else {
                continue;
            };
            ui.web.translate = buttons;
            ui.set_translation(shown);
        }
    }
}
