//! The fake and the helpers the Antivirus tests share: a `Spy` over the preview's data, the page
//! drawn through the control surface and the keys it offers.
// language-contract: product-copy

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

use calisto_client::{
    proto::{
        EngineItem, EngineState, Item, Job, QuarantineItem, QuarantineState, ScanKind, ScansItem,
        WatchKind, Watched,
    },
    Action, ActionKind, ActionResult, Area, AreaState, AreaView, CallError, FakeSource, Link,
    ScanWhat, Source, NEEDS_NEWER,
};
use celestina_app::{
    controls::testing::{laid_out, texts},
    App, ControlSurface, SurfaceLook, UiEvent, View,
};
use celestina_paint::Theme;
use celestina_ui::{Key, Tree};

use super::{Antivirus, Outcome, UNDO};
use crate::{
    app::{Barita, Section},
    clock::Zone,
    source::{Env, Workers},
};

pub(super) const WIDE: (f32, f32) = (1000.0, 680.0);
pub(super) const NARROW: (f32, f32) = (640.0, 420.0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Call {
    Scan(ScanWhat),
    Stop,
    Dry(Vec<Action>),
    Act(Vec<Action>),
}

/// The fake with a patched engine, which records what the page asks.
pub(super) struct Spy {
    pub(super) inner: FakeSource,
    pub(super) calls: Mutex<Vec<Call>>,
    pub(super) engine: fn(&mut EngineItem),
    /// Changes every area after the engine patch.
    pub(super) area: fn(Area, &mut AreaView),
    /// Changes what a dry run answers.
    pub(super) dry: fn(&mut ActionResult),
    /// Changes what a real `act` answers.
    pub(super) acted: fn(&mut ActionResult),
}

impl Spy {
    pub(super) fn new() -> Spy {
        Spy {
            inner: FakeSource::preview(),
            calls: Mutex::new(Vec::new()),
            engine: |_| {},
            area: |_, _| {},
            dry: |_| {},
            acted: |_| {},
        }
    }

    fn log(&self, call: Call) {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(call);
    }

    pub(super) fn calls(&self) -> Vec<Call> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Source for Spy {
    fn link(&self) -> Link {
        self.inner.link()
    }

    fn actions(&self) -> Vec<ActionKind> {
        self.inner.actions()
    }

    fn area(&self, area: Area) -> AreaView {
        let mut view = self.inner.area(area);
        if area == Area::Scans {
            for item in &mut view.items {
                if let Item::Scans(ScansItem::Engine(engine)) = item {
                    (self.engine)(engine);
                }
            }
        }
        (self.area)(area, &mut view);
        view
    }

    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        if dry_run {
            self.log(Call::Dry(actions.to_vec()));
            let mut answer = self.inner.act(actions, true);
            if let Ok(result) = &mut answer {
                (self.dry)(result);
            }
            return answer;
        }
        self.log(Call::Act(actions.to_vec()));
        let mut answer = self.inner.act(actions, false);
        if let Ok(result) = &mut answer {
            (self.acted)(result);
        }
        answer
    }

    fn scan(&self, what: &ScanWhat) -> Result<ActionResult, CallError> {
        self.log(Call::Scan(what.clone()));
        self.inner.scan(what)
    }

    fn scan_stop(&self) -> Result<ActionResult, CallError> {
        self.log(Call::Stop);
        self.inner.scan_stop()
    }

    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.inner.undo(id)
    }
}

pub(super) fn spied(spy: Spy) -> (Env, Arc<Spy>) {
    let spy = Arc::new(spy);
    let env = Env {
        source: Arc::clone(&spy) as Arc<dyn Source>,
        workers: Workers::new(),
        zone: Zone::utc(),
    };
    (env, spy)
}

pub(super) fn with_engine(engine: fn(&mut EngineItem)) -> (Env, Arc<Spy>) {
    spied(Spy {
        engine,
        ..Spy::new()
    })
}

pub(super) fn preview() -> Env {
    spied(Spy::new()).0
}

pub(super) fn job(kind: ScanKind, total: Option<u64>, paused: bool) -> Job {
    Job {
        kind,
        done: 4210,
        total,
        current: Some("/home/user/Juegos/game.x86_64".to_owned()),
        paused,
    }
}

pub(super) fn quick(engine: &mut EngineItem) {
    engine.state = EngineState::Running;
    engine.job = Some(job(ScanKind::Quick, Some(10_137), false));
}

pub(super) fn paused(engine: &mut EngineItem) {
    engine.job = Some(job(ScanKind::Daily, Some(10_137), true));
}

pub(super) fn added(engine: &mut EngineItem) {
    engine.watched.push(Watched {
        path: "/home/user/Juegos".to_owned(),
        kind: WatchKind::Added,
        exists: true,
        files: 3400,
    });
}

pub(super) fn path_running(engine: &mut EngineItem) {
    added(engine);
    engine.state = EngineState::Running;
    engine.job = Some(job(ScanKind::Path, None, false));
}

pub(super) fn old(engine: &mut EngineItem) {
    engine.old = true;
}

pub(super) fn fail(engine: &mut EngineItem) {
    engine.state = EngineState::Unavailable;
    engine.reason = Some("clamd exited: no database".to_owned());
}

pub(super) fn late(engine: &mut EngineItem) {
    engine.daily.late = true;
}

pub(super) fn missing(engine: &mut EngineItem) {
    engine.state = EngineState::Missing;
}

pub(super) fn off(engine: &mut EngineItem) {
    engine.state = EngineState::Off;
}

pub(super) fn surface(
    size: (f32, f32),
    make: impl FnOnce(&celestina_app::ViewCx<'_>) -> View,
) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), make)
}

/// The page at `size`, laid out so a layout that cannot be solved fails here.
pub(super) fn page(a: &Antivirus, env: &Env, size: (f32, f32)) -> View {
    let _ = laid_out(surface(size, |cx| a.view(env, cx)), size);
    surface(size, |cx| a.view(env, cx))
}

pub(super) fn texts_of(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

pub(super) fn shows(found: &[String], part: &str) -> bool {
    found.iter().any(|t| t.contains(part))
}

#[track_caller]
pub(super) fn assert_shows(found: &[String], parts: &[&str]) {
    for part in parts {
        assert!(shows(found, part), "no {part:?} in {found:#?}");
    }
}

pub(super) fn focusable(view: &View, out: &mut Vec<Key>) {
    if view.focusable {
        out.push(view.key);
    }
    for child in &view.children {
        focusable(child, out);
    }
}

pub(super) fn keys(view: &View) -> Vec<Key> {
    let mut out = Vec::new();
    focusable(view, &mut out);
    out
}

/// Activates `key` from the keyboard and runs the call it starts.
pub(super) fn press(a: &mut Antivirus, env: &Env, key: Key) -> Outcome {
    let handled = a.handle(&UiEvent::Activate(key), env);
    assert!(handled.taken, "{key:?} was not the page's");
    match handled.job {
        Some(job) => a.settle(job.run()),
        None => Outcome::Quiet,
    }
}

pub(super) fn choose(a: &mut Antivirus, env: &Env, tag: u32, path: &str) -> Outcome {
    let handled = a.choose_done(tag, &[PathBuf::from(path)], env);
    match handled.job {
        Some(job) => a.settle(job.run()),
        None => handled.failed.map_or(Outcome::Quiet, Outcome::Failed),
    }
}

pub(super) fn undo(a: &mut Antivirus, env: &Env) -> Outcome {
    let handled = a.handle(&UiEvent::NoticeAction(UNDO), env);
    match handled.job {
        Some(job) => a.settle(job.run()),
        None => Outcome::Quiet,
    }
}

pub(super) fn said(text: String, undoable: bool) -> Outcome {
    Outcome::Said { text, undoable }
}

pub(super) fn held(area: Area, view: &mut AreaView) {
    if area == Area::Quarantine {
        for item in &mut view.items {
            if let Item::Quarantine(QuarantineItem::Entry(entry)) = item {
                entry.state = QuarantineState::Held;
            }
        }
    }
}

pub(super) fn clean(area: Area, view: &mut AreaView) {
    if area == Area::Quarantine {
        view.items
            .retain(|item| !matches!(item, Item::Quarantine(QuarantineItem::Entry(_))));
    }
    if area == Area::Overview {
        for item in &mut view.items {
            if let Item::Overview(overview) = item {
                if let Some(antivirus) = overview.antivirus.as_mut() {
                    antivirus.quarantined = 0;
                }
            }
        }
    }
}

pub(super) fn older(area: Area, view: &mut AreaView) {
    if matches!(area, Area::Scans | Area::Quarantine) {
        *view = AreaView {
            state: AreaState::Unavailable,
            revision: 1,
            items: Vec::new(),
            reason: Some(NEEDS_NEWER.to_owned()),
        };
    }
}

pub(super) fn of_area(area: fn(Area, &mut AreaView)) -> Env {
    spied(Spy { area, ..Spy::new() }).0
}

pub(super) fn window(env: Env, section: Section, size: (f32, f32)) -> Vec<String> {
    let mut app = Barita::new(env);
    app.select(section);
    let view = surface(size, |cx| app.view(cx));
    let found = texts_of(&view);
    let _ = laid_out(view, size);
    found
}

/// The preview's daily run, stopped at `at`; the last complete pass stays at 15:20.
pub(super) fn stop_daily(view: &mut AreaView, at: &str) {
    for item in &mut view.items {
        if let Item::Scans(ScansItem::Run(run)) = item {
            if run.kind == ScanKind::Daily {
                run.stopped = true;
                run.at = at.to_owned();
                run.files = 412;
            }
        }
    }
}

pub(super) fn on_hold(area: Area, view: &mut AreaView) {
    if area == Area::Scans {
        stop_daily(view, "2026-12-24T16:00:00Z");
    }
}

pub(super) fn never_passed(area: Area, view: &mut AreaView) {
    on_hold(area, view);
    for item in &mut view.items {
        if let Item::Scans(ScansItem::Engine(engine)) = item {
            engine.daily.last = None;
        }
    }
}

/// Stopped, and a complete pass came after.
pub(super) fn passed_since(area: Area, view: &mut AreaView) {
    if area == Area::Scans {
        stop_daily(view, "2026-12-24T12:00:00Z");
    }
}

pub(super) fn unreadable_quarantine(area: Area, view: &mut AreaView) {
    if area == Area::Quarantine {
        view.state = AreaState::Unavailable;
        view.reason = Some("cannot read the quarantine index".to_owned());
    }
}

/// Every run's scope becomes a protocol word, with each kind over them.
pub(super) fn worded_scopes(area: Area, view: &mut AreaView) {
    if area == Area::Scans {
        let kinds = [
            ScanKind::Arrival,
            ScanKind::Daily,
            ScanKind::Quick,
            ScanKind::Path,
        ];
        let mut runs = Vec::new();
        for item in &view.items {
            if let Item::Scans(ScansItem::Run(run)) = item {
                runs.push(run.clone());
                break;
            }
        }
        view.items
            .retain(|item| !matches!(item, Item::Scans(ScansItem::Run(_))));
        let mut n = 0;
        for scope in ["watched", "quick", "daily", "path"] {
            for kind in &kinds {
                for run in &runs {
                    let mut run = run.clone();
                    n += 1;
                    run.key = format!("s-{n:06}");
                    run.kind = kind.clone();
                    run.scope = scope.to_owned();
                    view.items.push(Item::Scans(ScansItem::Run(run)));
                }
            }
        }
    }
}
