//! Calisto's antivirus scan and camera sensor for the Island (CEL-D-050): the
//! client's lifetime, what of its `scans` and `sensors` areas is shown, and
//! the scan's stop, and the queue of the scans the shell asks for.
//!
//! The client owns its threads; each change posts [`Message::Calisto`] and the
//! loop reads what is held. Without Calisto there is nothing to show, and that
//! is no error.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::Duration,
};

use calisto_client::{
    Area, AreaView, CalistoConfig, CallError, Client, EngineItem, EngineState, ErrorCode, Item,
    Link, Reason, ResultStatus, ScanKind, ScanWhat, ScansItem, SensorKind, Source,
};
use celestina_settings::island::IslandSettings;
use celestina_shell::bounded::bounded;
use celestina_wayland::Sender;

use crate::{
    copy,
    island::{clock, live::sources::Camera},
    message::Message,
};

/// The longest file name or application name taken from Calisto.
const MAX_NAME_UNITS: usize = 64;
/// The most scans that wait for their turn.
const MAX_WAITING: usize = 100;
/// How long an engine that says it is busy is left before it is asked again.
const BUSY_RETRY: Duration = Duration::from_secs(1);

/// The running scan, as its activity says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scan {
    pub title: String,
    pub detail: String,
    /// `None` while the files are still being counted.
    pub progress: Option<u8>,
    pub paused: bool,
}

fn engine(scans: &AreaView) -> Option<&EngineItem> {
    scans.items.iter().find_map(|item| match item {
        Item::Scans(ScansItem::Engine(engine)) => Some(engine),
        _ => None,
    })
}

/// How the engine answered a scan asked of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Started,
    /// Another scan runs or waits: it can be asked again.
    Busy,
    Refused,
}

/// The paths the person sent to be scanned, one after another: Calisto takes
/// one at a time.
#[derive(Debug, Default)]
pub struct ScanQueue {
    /// The first one is asked for while `asking`, and leaves once answered.
    waiting: VecDeque<PathBuf>,
    asking: bool,
    /// What the last scan that started looks at, until its job ends.
    launched: Option<PathBuf>,
    /// Its job was seen running.
    seen: bool,
}

impl ScanQueue {
    /// Adds `paths` at the end, but those that wait already.
    pub fn add(&mut self, paths: impl Iterator<Item = PathBuf>) {
        for path in paths {
            if self.waiting.len() < MAX_WAITING && !self.waiting.contains(&path) {
                self.waiting.push_back(path);
            }
        }
    }

    /// The path to ask for now, if any; `busy` is whether the engine has a
    /// job. [`ScanQueue::answered`] is owed for it.
    pub fn next(&mut self, busy: bool) -> Option<PathBuf> {
        if busy {
            self.seen = self.launched.is_some();
            return None;
        }
        if std::mem::take(&mut self.seen) {
            self.launched = None;
        }
        if self.asking {
            return None;
        }
        let path = self.waiting.front()?.clone();
        self.asking = true;
        Some(path)
    }

    /// The engine answered for `path`; whether that scan is to be stopped, for
    /// the queue was emptied meanwhile.
    pub fn answered(&mut self, path: PathBuf, asked: Asked) -> bool {
        self.asking = false;
        let wanted = self.waiting.front() == Some(&path);
        if asked == Asked::Busy {
            return false;
        }
        if wanted {
            self.waiting.pop_front();
        }
        if asked != Asked::Started {
            return false;
        }
        self.launched = wanted.then_some(path);
        self.seen = false;
        !wanted
    }

    /// The person stopped the scan: what waits goes too.
    pub fn stop(&mut self) {
        self.waiting.clear();
    }

    /// What the running scan looks at, when the shell started it.
    #[must_use]
    pub fn launched(&self) -> Option<&Path> {
        self.launched.as_deref()
    }
}

/// The scan to show: the engine's job, unless it looks at what has just
/// arrived in a watched folder. `launched` is what the shell last asked it to
/// scan.
#[must_use]
pub fn scan(scans: &AreaView, launched: Option<&Path>) -> Option<Scan> {
    let job = engine(scans)?.job.as_ref()?;
    if !matches!(job.kind, ScanKind::Quick | ScanKind::Path | ScanKind::Daily) {
        return None;
    }
    let current = job.current.as_deref().map(Path::new);
    // Another scan may have started since.
    let ours = launched.filter(|path| {
        job.kind == ScanKind::Path && current.is_none_or(|current| current.starts_with(path))
    });
    // What was asked for, else the folder `current` is in: the file changes
    // many times a second. Only its name: a path is never shown whole.
    let name = ours
        .or_else(|| current?.parent())
        .and_then(Path::file_name)
        .map(|name| bounded(&name.to_string_lossy(), MAX_NAME_UNITS));
    let progress = job.total.and_then(|total| {
        let percent = job.done.min(total).saturating_mul(100).checked_div(total)?;
        u8::try_from(percent).ok()
    });
    Some(Scan {
        title: copy::live_scan_title(name.as_deref()),
        detail: copy::live_scan_detail(job.done, job.total),
        progress,
        paused: job.paused,
    })
}

/// The `HH:MM` of an RFC 3339 UTC time, `offset` seconds east of UTC; empty
/// for one in another shape.
fn local_hm(utc: &str, offset: i64) -> String {
    let read = || {
        let (_, time) = utc.strip_suffix('Z')?.split_once('T')?;
        let mut parts = time.split(':');
        let hours: u64 = parts.next()?.parse().ok().filter(|h| *h < 24)?;
        let minutes: u64 = parts.next()?.parse().ok().filter(|m| *m < 60)?;
        Some(clock::format_local(hours * 3600 + minutes * 60, offset))
    };
    read().unwrap_or_default()
}

/// The applications with the camera open: one for each, since its first use.
#[must_use]
pub fn cameras(sensors: &AreaView, offset: i64) -> Vec<Camera> {
    let mut open: Vec<(&str, &str, &str)> = Vec::new();
    for item in &sensors.items {
        let Item::Sensor(sensor) = item else {
            continue;
        };
        if sensor.kind != SensorKind::Camera {
            continue;
        }
        let (id, name, since) = (
            sensor.app.id.as_str(),
            sensor.app.name.as_str(),
            sensor.since.as_str(),
        );
        match open.iter_mut().find(|known| known.0 == id) {
            Some(known) => known.2 = known.2.min(since),
            None => open.push((id, name, since)),
        }
    }
    open.into_iter()
        .map(|(id, name, since)| Camera {
            who: bounded(if name.is_empty() { id } else { name }, MAX_NAME_UNITS),
            since: local_hm(since, offset),
        })
        .collect()
}

fn takes_scans(scans: &AreaView) -> bool {
    engine(scans).is_some_and(|e| !matches!(e.state, EngineState::Off | EngineState::Missing))
}

/// Asks for a scan of `path`; blocks.
fn ask(client: &impl Source, path: &Path) -> Asked {
    let Some(path) = path.to_str() else {
        tracing::info!("scan: a name that is not UTF-8 cannot be asked for");
        return Asked::Refused;
    };
    match client.scan(&ScanWhat::Path(path.to_owned())) {
        Ok(result) => {
            tracing::info!(status = ?result.status, reason = ?result.reason, "scan: asked for");
            match (result.status, result.reason) {
                (ResultStatus::Applied | ResultStatus::Accepted | ResultStatus::Already, _) => {
                    Asked::Started
                }
                (_, Some(Reason::Busy)) => Asked::Busy,
                _ => Asked::Refused,
            }
        }
        Err(CallError::Service(err)) if err.code == ErrorCode::Busy => Asked::Busy,
        Err(err) => {
            tracing::warn!(%err, "scan: not asked for");
            Asked::Refused
        }
    }
}

/// The client, while the scan notice or the camera dot is on.
pub struct CalistoHandle {
    config: CalistoConfig,
    sender: Sender<Message>,
    client: RefCell<Option<Arc<Client>>>,
    /// The camera was in use at the last read: losing Calisto then is logged.
    camera_on: Cell<bool>,
}

impl std::fmt::Debug for CalistoHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CalistoHandle")
            .field("running", &self.client.borrow().is_some())
            .finish()
    }
}

impl CalistoHandle {
    /// A handle with no client; [`CalistoHandle::apply`] starts it.
    #[must_use]
    pub fn new(config: CalistoConfig, sender: Sender<Message>) -> CalistoHandle {
        CalistoHandle {
            config,
            sender,
            client: RefCell::new(None),
            camera_on: Cell::new(false),
        }
    }

    /// Starts or drops the client as `settings` asks: none while both the scan
    /// notice and the camera dot are off.
    pub fn apply(&self, settings: &IslandSettings) {
        let wanted = settings.scan_enabled || settings.camera_dot;
        let mut client = self.client.borrow_mut();
        if !wanted {
            *client = None;
            self.camera_on.set(false);
        } else if client.is_none() {
            let sender = self.sender.clone();
            *client = Some(Arc::new(Client::spawn(
                self.config.clone(),
                &[Area::Sensors, Area::Scans],
                // A closed loop takes nothing: the shell is leaving.
                move || {
                    let _ = sender.send(Message::Calisto);
                },
            )));
        }
    }

    /// The client, for a request of its own (each call blocks: never on the
    /// loop thread).
    #[must_use]
    pub fn client(&self) -> Option<Arc<Client>> {
        self.client.borrow().clone()
    }

    /// The scan to show now; `launched` as [`scan`] takes it.
    #[must_use]
    pub fn scan(&self, launched: Option<&Path>) -> Option<Scan> {
        scan(&self.client()?.area(Area::Scans), launched)
    }

    /// Whether a scan can be asked for: Calisto takes actions and its
    /// antivirus is installed and on.
    #[must_use]
    pub fn takes_scans(&self) -> bool {
        self.client().is_some_and(|client| {
            client.link() == Link::Ready && takes_scans(&client.area(Area::Scans))
        })
    }

    /// Whether the engine has a job, one of an arrival too.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.client()
            .is_some_and(|c| engine(&c.area(Area::Scans)).is_some_and(|e| e.job.is_some()))
    }

    /// Asks for a scan of `path`, from a thread of its own.
    /// [`Message::ScanAsked`] answers, always.
    pub fn launch(&self, path: PathBuf) {
        let sender = self.sender.clone();
        let answer = move |path, asked| {
            let _ = sender.send(Message::ScanAsked(path, asked));
        };
        let Some(client) = self.client() else {
            return answer(path, Asked::Refused);
        };
        let (asked, refused) = (path.clone(), answer.clone());
        let spawned = thread::Builder::new()
            .name("calisto-scan".to_owned())
            .spawn(move || {
                let asked = ask(&*client, &path);
                if asked == Asked::Busy {
                    // The view of the engine may not say so yet, or no more.
                    thread::sleep(BUSY_RETRY);
                }
                answer(path, asked);
            });
        if let Err(err) = spawned {
            tracing::warn!(%err, "scan: no thread to ask for it");
            refused(asked, Asked::Refused);
        }
    }

    /// The applications using the camera now; none once the link is lost.
    #[must_use]
    pub fn cameras(&self) -> Vec<Camera> {
        let Some(client) = self.client() else {
            return Vec::new();
        };
        let link = client.link();
        let linked = matches!(link, Link::Ready | Link::ReadOnly);
        let cameras = if linked {
            cameras(&client.area(Area::Sensors), clock::utc_offset())
        } else {
            Vec::new()
        };
        if self.camera_on.replace(!cameras.is_empty()) && !linked {
            tracing::info!(?link, "calisto: link lost while the camera was in use");
        }
        cameras
    }

    /// Stops the running scan, from a thread of its own.
    pub fn stop_scan(&self) {
        let Some(client) = self.client() else {
            tracing::info!("scan: no Calisto client; nothing was stopped");
            return;
        };
        let spawned = thread::Builder::new()
            .name("calisto-stop".to_owned())
            .spawn(move || match client.scan_stop() {
                Ok(result) => tracing::info!(status = ?result.status, "scan: asked to stop"),
                Err(err) => tracing::warn!(%err, "scan: not stopped"),
            });
        if let Err(err) = spawned {
            tracing::warn!(%err, "scan: no thread to stop it");
        }
    }
}

#[cfg(test)]
mod tests {
    use calisto_client::FakeSource;

    use super::*;

    /// The fake's engine, its job replaced by one of `kind`.
    fn running(kind: ScanKind, total: Option<u64>, current: Option<&str>) -> AreaView {
        let mut view = FakeSource::from_fixtures().area(Area::Scans);
        for item in &mut view.items {
            if let Item::Scans(ScansItem::Engine(engine)) = item {
                engine.job = Some(calisto_client::Job {
                    kind: kind.clone(),
                    done: 1204,
                    total,
                    current: current.map(str::to_owned),
                    paused: false,
                });
            }
        }
        view
    }

    fn sensors(items: &str) -> AreaView {
        let items: Vec<calisto_client::SensorItem> =
            serde_json::from_str(items).expect("sensor items");
        AreaView {
            items: items.into_iter().map(Item::Sensor).collect(),
            ..AreaView::default()
        }
    }

    #[test]
    fn an_arrival_scan_is_not_shown() {
        assert_eq!(
            scan(&running(ScanKind::Arrival, Some(10), None), None),
            None
        );
        for kind in [ScanKind::Quick, ScanKind::Path, ScanKind::Daily] {
            assert!(scan(&running(kind, Some(10), None), None).is_some());
        }
    }

    #[test]
    fn an_unknown_total_has_no_bar() {
        let counting = scan(&running(ScanKind::Quick, None, None), None).expect("a scan");
        assert_eq!(counting.progress, None);
        assert_eq!(counting.detail, copy::live_scan_detail(1204, None));
        let counted = scan(&running(ScanKind::Quick, Some(4460), None), None).expect("a scan");
        assert_eq!(counted.progress, Some(26));
        assert_eq!(counted.detail, "1.204 de 4.460 archivos");
    }

    #[test]
    fn a_scan_is_named_after_its_folder_and_never_by_the_whole_path() {
        for file in ["a.iso", "b.pdf"] {
            let path = format!("/home/u/private/Descargas/{file}");
            let shown = scan(&running(ScanKind::Path, None, Some(&path)), None).expect("a scan");
            assert_eq!(shown.title, copy::live_scan_title(Some("Descargas")));
            assert!(!shown.title.contains('/') && !shown.detail.contains('/'));
        }
        let top = scan(&running(ScanKind::Path, None, Some("/a.iso")), None).expect("a scan");
        assert_eq!(top.title, copy::live_scan_title(None));
    }

    #[test]
    fn a_scan_the_shell_asked_for_is_named_after_what_was_sent() {
        let sent = Some(Path::new("/home/u/Fotos"));
        let title = |kind, current| {
            scan(&running(kind, None, current), sent)
                .expect("a scan")
                .title
        };
        let ours = copy::live_scan_title(Some("Fotos"));
        assert_eq!(title(ScanKind::Path, None), ours);
        assert_eq!(
            title(ScanKind::Path, Some("/home/u/Fotos/2026/a.png")),
            ours
        );
        let another = copy::live_scan_title(Some("Fotos viejas"));
        assert_eq!(
            title(ScanKind::Path, Some("/home/u/Fotos viejas/a.png")),
            another
        );
        assert_eq!(title(ScanKind::Quick, None), copy::live_scan_title(None));
    }

    #[test]
    fn a_busy_engine_queues_the_next_file() {
        let source = FakeSource::from_fixtures();
        let _ = source.scan_stop();
        let busy = || engine(&source.area(Area::Scans)).is_some_and(|e| e.job.is_some());
        let (a, b) = (PathBuf::from("/home/u/a"), PathBuf::from("/home/u/b"));
        let mut queue = ScanQueue::default();
        queue.add([a.clone(), b.clone(), a.clone()].into_iter());

        assert_eq!(queue.next(busy()), Some(a.clone()));
        assert_eq!(queue.next(false), None, "one at a time");
        assert_eq!(ask(&source, &a), Asked::Started);
        assert!(!queue.answered(a.clone(), Asked::Started));
        assert_eq!(queue.launched(), Some(a.as_path()));

        // The view has not said that the job runs: the engine does.
        assert_eq!(queue.next(false), Some(b.clone()));
        assert_eq!(ask(&source, &b), Asked::Busy);
        assert!(!queue.answered(b.clone(), Asked::Busy));
        assert_eq!(queue.next(busy()), None, "it waits for the job to end");
        assert_eq!(queue.launched(), Some(a.as_path()));

        let _ = source.scan_stop();
        assert_eq!(queue.next(busy()), Some(b.clone()));
        assert_eq!(queue.launched(), None);
        assert_eq!(ask(&source, &b), Asked::Started);
        assert!(!queue.answered(b, Asked::Started));
        assert_eq!(queue.next(false), None, "nothing is left");
    }

    #[test]
    fn stopping_a_scan_empties_the_queue() {
        let (a, b) = (PathBuf::from("/a"), PathBuf::from("/b"));
        let mut queue = ScanQueue::default();
        queue.add([a.clone(), b].into_iter());
        assert_eq!(queue.next(false), Some(a.clone()));
        queue.stop();
        assert!(queue.answered(a, Asked::Started), "it started too late");
        assert_eq!(queue.launched(), None);
        assert_eq!(queue.next(false), None);
    }

    #[test]
    fn an_antivirus_that_is_off_or_missing_takes_no_scan() {
        let mut view = running(ScanKind::Quick, None, None);
        assert!(takes_scans(&view));
        for state in [EngineState::Off, EngineState::Missing] {
            for item in &mut view.items {
                if let Item::Scans(ScansItem::Engine(engine)) = item {
                    engine.state = state.clone();
                }
            }
            assert!(!takes_scans(&view));
        }
        assert!(!takes_scans(&AreaView::default()));
    }

    #[test]
    fn no_calisto_means_nothing() {
        assert_eq!(scan(&AreaView::default(), None), None);
        assert!(cameras(&AreaView::default(), 0).is_empty());
        let client = Client::spawn(
            CalistoConfig::at("/nonexistent/calisto.sock"),
            &[Area::Sensors, Area::Scans],
            || {},
        );
        assert_eq!(scan(&client.area(Area::Scans), None), None);
        assert!(cameras(&client.area(Area::Sensors), 0).is_empty());
    }

    #[test]
    fn the_camera_dot_follows_the_sensor() {
        let item = |key: &str, kind: &str, id: &str, name: &str, since: &str| {
            format!(
                r#"{{"key":"{key}","kind":"{kind}","app":{{"kind":"flatpak","id":"{id}","name":"{name}"}},"pid":1,"since":"{since}","via":"pipewire"}}"#
            )
        };
        let list = [
            item("1", "microphone", "a.Mic", "Mic", "2026-12-28T01:00:00Z"),
            item("2", "camera", "a.Web", "Chromium", "2026-12-28T01:30:00Z"),
            item("3", "camera", "a.Web", "Chromium", "2026-12-28T01:09:40Z"),
            item("4", "camera", "a.Bare", "", "soon"),
        ]
        .join(",");
        let open = cameras(&sensors(&format!("[{list}]")), -4 * 3600);
        let seen: Vec<_> = open
            .iter()
            .map(|c| (c.who.as_str(), c.since.as_str()))
            .collect();
        assert_eq!(seen, [("Chromium", "21:09"), ("a.Bare", "")]);
        assert!(cameras(&sensors("[]"), 0).is_empty());
    }
}
