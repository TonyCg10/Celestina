//! Translation models in the window: asking for the ones a page or a rule needs, their download one file
//! after another, the ones on disk for the translator, and each profile's rules. What may be downloaded and when is `berilo-translate`'s.

use std::time::Instant;

use berilo_core::ProfileId;
use berilo_engine::{seam::FetchError, EngineEvent, FetchId, ModelFiles, ViewId};
use berilo_translate::{
    store, Desk, Ended, File, Lang, Model, Next, Reason, Rules, Shown, Step, Trouble,
};
use celestina_app::{AppCx, Rect, TickCx, UiEvent, ViewCx, WindowId};
use celestina_ui::View;

use super::{library_dir, page_translation::Pages, Browser, Host, Message};
use crate::{
    prompts::ARM_AFTER,
    ui::sheets,
    web::{
        models_card::{self, Click},
        translate_card,
    },
};

/// What a question asks, whatever its download's progress.
type Asks = (Lang, Lang, Reason, std::mem::Discriminant<Step>);

/// A question as the person saw it: its window, what it asks and, on the
/// page's card, where its buttons are.
#[derive(Clone, Copy, PartialEq)]
struct Seen {
    window: Option<WindowId>,
    asks: Asks,
    at: [Option<Rect>; 2],
}

fn asks(shown: &Shown) -> Asks {
    let step = std::mem::discriminant(&shown.step);
    (shown.from, shown.to, shown.reason, step)
}

/// The models and what is being asked or downloaded, one for the browser.
#[derive(Default)]
pub(super) struct Models {
    pub(super) desk: Desk,
    /// Who asked: the page the card stands over, none for the settings', and
    /// whose rules change.
    pub(super) asked: Option<(Option<ViewId>, ProfileId)>,
    /// The question on show and since when: a page chooses when it comes up.
    seen: Option<(Seen, Instant)>,
    /// The question a second frame was asked for, to read its layout.
    framed: Option<(Option<WindowId>, Asks)>,
    /// The fetch under way or, once it ended, the one being kept.
    fetch: Option<(FetchId, &'static File)>,
    /// The models a worker is deleting.
    pub(super) leaving: Vec<&'static Model>,
    pub(super) pages: Pages,
}

impl<E: Host> Browser<E> {
    /// Reads which models are on disk, once.
    pub(super) fn scan_models(&self) {
        let Some(sender) = &self.sender else { return };
        let dir = store::folder(&self.data);
        let _ = celestina_app::worker::spawn_worker(
            "berilo-models",
            sender,
            move || store::scan(&dir),
            Message::ModelsFound,
        );
    }

    pub(super) fn models_found(&mut self, files: Vec<&'static File>) {
        self.models.desk.found(files);
        self.models_settled();
    }

    /// The models on disk and the download under way.
    pub fn models(&self) -> &Desk {
        &self.models.desk
    }

    pub fn models_mut(&mut self) -> &mut Desk {
        &mut self.models.desk
    }

    /// The translator needs `model`: read and checked on a worker.
    fn load_model(&mut self, model: &'static Model) {
        let dir = store::folder(&self.data);
        let work = move || {
            let files = store::load(&dir, model);
            if let Err(error) = &files {
                eprintln!("berilo: a translation model was not read: {error}");
            }
            (model, files.ok())
        };
        let started = self.sender.as_ref().is_some_and(|sender| {
            celestina_app::worker::spawn_worker("berilo-models", sender, work, |(model, files)| {
                Message::ModelLoaded(model, files)
            })
            .is_ok()
        });
        if !started {
            self.engine.hand_model(model, None);
        }
    }

    /// `model` was read, or is not whole on disk any more and will be asked
    /// for again.
    pub(super) fn model_loaded(&mut self, model: &'static Model, files: Option<ModelFiles>) {
        if files.is_none() {
            self.models_mut().lost(model);
        }
        self.engine.hand_model(model, files);
    }

    /// The person deletes `model`. It counts as there until it is gone, so
    /// nothing downloads it again under the worker.
    pub(super) fn delete_model(&mut self, model: &'static Model) {
        let Some(sender) = &self.sender else { return };
        if self.models.leaving.contains(&model) {
            return;
        }
        let dir = store::folder(&self.data);
        let work = move || {
            let result = store::delete(&dir, model);
            if let Err(error) = &result {
                eprintln!("berilo: a translation model was not deleted: {error}");
            }
            (model, result.is_ok())
        };
        let started =
            celestina_app::worker::spawn_worker("berilo-models", sender, work, |(model, gone)| {
                Message::ModelDeleted(model, gone)
            });
        if started.is_ok() {
            self.models.leaving.push(model);
        }
    }

    pub(super) fn model_deleted(&mut self, model: &'static Model, gone: bool) {
        self.models.leaving.retain(|m| *m != model);
        if gone {
            self.models_mut().lost(model);
        } else {
            let text = crate::copy::KEPT_NOT_DELETED.to_owned();
            self.ui.post("circle-alert", text, None);
        }
        self.sync_translation();
    }

    /// The rules of the handled window's profile, once they were read.
    pub fn translation_rules(&self) -> Option<&Rules> {
        self.rules.get(&self.profile.id)
    }

    /// Changes them, and writes the file when `change` says so.
    pub fn change_translation_rules(&mut self, change: impl FnOnce(&mut Rules) -> bool) {
        let profile = self.profile.id.clone();
        self.change_rules_of(&profile, change);
    }

    fn change_rules_of(&mut self, profile: &ProfileId, change: impl FnOnce(&mut Rules) -> bool) {
        let Some(rules) = self.rules.get_mut(profile) else {
            return;
        };
        if !change(rules) {
            return;
        }
        let rules = rules.clone();
        if let Some(dir) = library_dir(&self.data, &profile.0) {
            self.write_file(move || rules.save(&dir));
        }
    }

    /// The page of `view`, or a new rule of the handled profile, needs the models from
    /// `from` into `to`. [`Next::Asked`] puts the card up.
    pub fn ask_models(
        &mut self,
        view: Option<ViewId>,
        (from, to): (Lang, Lang),
        reason: Reason,
        cx: &mut AppCx<'_>,
    ) -> Next {
        let next = self.models.desk.ask(from, to, reason);
        self.models_asked(view, next, cx)
    }

    /// The page of `view` is in `from`: what its profile's rule needs.
    /// `None`: no rule.
    pub fn follow_rule(&mut self, view: ViewId, from: Lang, cx: &mut AppCx<'_>) -> Option<Next> {
        let rule = self.translation_rules()?.rule(from)?;
        let next = self.models.desk.follow(rule);
        Some(self.models_asked(Some(view), next, cx))
    }

    fn models_asked(&mut self, view: Option<ViewId>, next: Next, cx: &mut AppCx<'_>) -> Next {
        if matches!(next, Next::Asked | Next::Started) {
            self.models.asked = Some((view, self.profile.id.clone()));
            self.fetch_models();
            cx.redraw();
        }
        next
    }

    /// Fetches the file the desk names, if it names one.
    fn fetch_models(&mut self) {
        if let Some(file) = self.models.desk.next_file() {
            self.models.fetch = Some((self.engine.fetch_model(file), file));
        }
    }

    /// The card's answer.
    pub fn models_click(&mut self, click: Click, cx: &mut AppCx<'_>) {
        match click {
            Click::Yes => {
                let ended = self.models.desk.yes();
                self.models_ended(ended);
                self.fetch_models();
            }
            Click::No => {
                self.page_refused_models();
                self.models_dropped();
            }
        }
        self.sync_translation();
        cx.redraw();
    }

    pub(super) fn models_dropped(&mut self) {
        self.models.desk.no();
        self.models.asked = None;
        // The same question of the next document is another one.
        (self.models.seen, self.models.framed) = (None, None);
        if let Some((id, _)) = self.models.fetch.take() {
            self.engine.stop_fetch(id);
        }
        self.models_settled();
    }

    /// Takes what a model's fetch says; `true` when the card changed.
    pub(super) fn models_heard(&mut self, event: &mut EngineEvent) -> bool {
        match event {
            EngineEvent::ModelWanted(model) => {
                self.load_model(model);
                false
            }
            EngineEvent::FetchProgress { id, received } => {
                let own = self.models.fetch.is_some_and(|(own, _)| own == *id);
                if own {
                    self.models.desk.received(*received);
                }
                own
            }
            EngineEvent::Fetched { id, result } => {
                let Some((_, file)) = self.models.fetch.filter(|(own, _)| own == id) else {
                    return false;
                };
                match std::mem::replace(result, Ok(Vec::new())) {
                    Ok(bytes) => self.keep_model(*id, file, bytes),
                    Err(error) => {
                        eprintln!("berilo: a translation model did not arrive: {error}");
                        self.model_kept(*id, Err(trouble_of(error)));
                    }
                }
                true
            }
            EngineEvent::Translated(told) => self.page_told(told),
            // A question or a failure is about the document that was there; a
            // download the person allowed goes on.
            EngineEvent::CertState { view, .. }
            | EngineEvent::Closed { view }
            | EngineEvent::Crashed { view } => {
                let paged = self.page_left(*view);
                let asked = self.models.asked.as_ref().and_then(|(v, _)| *v);
                let own = asked == Some(*view);
                let stays = self.models.fetch.is_some();
                if own && !stays {
                    self.models_dropped();
                }
                paged || (own && !stays)
            }
            _ => false,
        }
    }

    fn keep_model(&mut self, id: FetchId, file: &'static File, bytes: Vec<u8>) {
        let Some(sender) = &self.sender else { return };
        let dir = store::folder(&self.data);
        let work = move || {
            let kept = store::keep(&dir, file, &bytes).map_err(|error| {
                eprintln!("berilo: a translation model was not kept: {error}");
                match error {
                    store::StoreError::Wrong => Trouble::Wrong,
                    _ => Trouble::Disk,
                }
            });
            (id, kept)
        };
        let started =
            celestina_app::worker::spawn_worker("berilo-models", sender, work, |(id, kept)| {
                Message::ModelKept(id, kept)
            });
        if started.is_err() {
            self.model_kept(id, Err(Trouble::Disk));
        }
    }

    /// The file of fetch `id` was checked and kept, or not.
    pub(super) fn model_kept(&mut self, id: FetchId, result: Result<(), Trouble>) {
        // The card was closed meanwhile.
        if !self.models.fetch.is_some_and(|(own, _)| own == id) {
            return;
        }
        self.models.fetch = None;
        let ended = self.models.desk.kept(result);
        self.models_ended(ended);
        self.fetch_models();
    }

    /// Keeps the rule a download was for, and goes on with who waited.
    fn models_ended(&mut self, ended: Option<Ended>) {
        let Some(ended) = ended else { return };
        if let Some((view, profile)) = self.models.asked.clone() {
            if let Some(rule) = ended.rule() {
                self.change_rules_of(&profile, |rules| rules.put(rule));
            }
            if view.is_none() && ended.result.is_ok() {
                self.models.pages.form = None;
            }
        }
        self.models_settled();
    }

    /// The card of `window`: over the page that asked, with nothing of
    /// Berilo in its place. The settings page shows its own questions.
    pub(super) fn models_in(&self, window: Option<WindowId>) -> Option<Shown> {
        let shown = self.models.desk.shown()?;
        let (asked, _) = self.models.asked.as_ref()?;
        let front = self.card_page(window)?;
        (Some(front) == *asked).then_some(shown)
    }

    /// The page in front in `window`, with nothing of Berilo in its place.
    pub(super) fn card_page(&self, window: Option<WindowId>) -> Option<ViewId> {
        let drawn = self.drawn(window)?;
        let front = drawn.active.and_then(|tab| drawn.tabs.view_of(tab))?;
        let free = !self.stopped
            && drawn.tabs.glance().is_none()
            && !drawn.ui.covers_page(drawn.profile)
            && drawn.ui.web.fullscreen.view().is_none();
        free.then_some(front)
    }

    pub(super) fn models_card(&self, window: Option<WindowId>, cx: &ViewCx<'_>) -> Option<View> {
        let shown = self.models_in(window)?;
        let drawn = self.drawn(window)?;
        // The approved card of two models names its languages in its text.
        let picks = shown.reason == Reason::Page
            && shown.models == 1
            && self.models.pages.of(self.card_page(window)?).is_some();
        let pair = picks.then(|| translate_card::pair(shown.from, shown.to, cx));
        Some(sheets::hang(drawn.ui, cx, |at| {
            models_card::view(&shown, pair, at, sheets::ANCHOR_WIDTH, cx)
        }))
    }

    /// The question in the handled window: the card over its page or the
    /// settings' dialog.
    fn models_question(&self) -> Option<Shown> {
        let dialog = || self.models.desk.shown().filter(|_| self.rule_asks());
        self.models_in(self.window).or_else(dialog)
    }

    /// Reads the last layout: a question that appeared, moved or changed
    /// counts its half second again (5.1). Nothing else may draw after it
    /// comes up, so it asks for the frame that reads it.
    pub(super) fn models_tick(&mut self, cx: &mut TickCx<'_>) {
        let at = [models_card::k_yes(), models_card::k_no()].map(|key| cx.rect_of(key));
        let before = self.models.seen;
        self.models_seen(at, cx.now());
        let window = self.window;
        let up = self.models_question().map(|shown| (window, asks(&shown)));
        let new = up.is_some() && up != self.models.framed;
        // One that comes back is read again.
        if new || self.models.framed.is_some_and(|(of, _)| of == window) {
            self.models.framed = up;
        }
        if new || (up.is_some() && before != self.models.seen) {
            cx.redraw();
        }
    }

    pub(super) fn models_seen(&mut self, at: [Option<Rect>; 2], now: Instant) {
        let window = self.window;
        let shown = self.models_question();
        // A tick reads the window's content, where a dialog is not: the
        // person opened that one, so what it asks is enough.
        let drawn = shown.filter(|_| self.rule_asks() || at.iter().any(Option::is_some));
        let seen = drawn.map(|shown| Seen {
            window,
            asks: asks(&shown),
            at,
        });
        match (seen, &self.models.seen) {
            (Some(seen), Some((before, _))) if seen == *before => {}
            (Some(seen), _) => self.models.seen = Some((seen, now)),
            (None, Some((before, _))) if before.window == window => self.models.seen = None,
            (None, _) => {}
        }
    }

    /// Whether the question in the handled window takes a press (5.1).
    pub(super) fn models_armed(&self, now: Instant) -> bool {
        let shown = self.models_question();
        shown
            .zip(self.models.seen)
            .is_some_and(|(shown, (seen, at))| {
                seen.window == self.window
                    && seen.asks == asks(&shown)
                    && now.saturating_duration_since(at) >= ARM_AFTER
            })
    }

    /// A click on the card or on the same question in the settings; `true`
    /// when `ev` was of one.
    pub(super) fn models_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        let (UiEvent::Click(key) | UiEvent::Activate(key)) = ev else {
            return false;
        };
        let Some(click) = models_card::clicked(*key) else {
            return false;
        };
        // Enter and Space never accept what a page brought up (5.1); the
        // settings' dialog came from the person.
        let typed = matches!(ev, UiEvent::Activate(_));
        let refused = typed && click == Click::Yes && !self.rule_asks();
        if !refused && self.models_armed(Instant::now()) {
            self.models_click(click, cx);
        }
        true
    }
}

fn trouble_of(error: FetchError) -> Trouble {
    match error {
        FetchError::Failed | FetchError::TimedOut => Trouble::Offline,
        FetchError::Status(400..=499) => Trouble::Refused,
        FetchError::Status(_) => Trouble::Server,
        FetchError::TooLarge | FetchError::NotHttps => Trouble::Wrong,
    }
}
