//! The engine's security harness: CEF started off-screen and headless in this
//! test binary (which is also its own helper process), checked from `/proc`
//! for the sandbox, forbidden switches, listening sockets and idle traffic.
//! One CEF per process, so it is one binary with its own `main`.

use std::{
    collections::HashSet,
    fs,
    io::Read,
    net::TcpListener,
    path::PathBuf,
    process::{Command, ExitCode},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

use berilo_engine::{
    cef::{
        harden_process,
        page_rules::{set_page_scripts, PageScript, PageScripts, PageSource},
        run_subprocess, switches, CefEngine, StartOptions,
    },
    probe, Answer, CertError, DialogKind, DragImage, DragOp, DragStep, Engine, EngineEvent,
    PermissionKind, Request, RequestId, ResourceVerdict, ViewId, ViewSize,
};

#[path = "cef_harness_cases/capture.rs"]
mod capture;
#[path = "cef_harness_cases/consent.rs"]
mod consent;
#[path = "cef_harness_cases/fedcm.rs"]
mod fedcm;
#[path = "cef_harness_cases/fields.rs"]
mod fields;
#[path = "cef_harness_cases/files.rs"]
mod files;
#[path = "cef_harness_cases/float.rs"]
mod float;
#[path = "cef_harness_cases/icons.rs"]
mod icons;
#[path = "cef_harness_cases/permissions.rs"]
mod permissions;
#[path = "cef_harness_cases/policy.rs"]
mod policy;
#[path = "cef_harness_cases/popups.rs"]
mod popups;
#[path = "cef_harness_cases/reader.rs"]
mod reader;
#[path = "cef_harness_cases/resolver.rs"]
mod resolver;
#[path = "cef_harness_cases/samples.rs"]
mod samples;
#[path = "cef_harness_cases/servers.rs"]
mod servers;
#[path = "cef_harness_cases/signup.rs"]
mod signup;
#[path = "cef_harness_cases/site_data.rs"]
mod site_data;
#[path = "cef_harness_cases/translate.rs"]
mod translate;
#[path = "cef_harness_cases/translator.rs"]
mod translator;
#[path = "cef_harness_cases/video.rs"]
mod video;
#[path = "cef_harness_cases/world.rs"]
mod world;

use servers::accept_each;

const SIZE: ViewSize = ViewSize {
    width: 320,
    height: 200,
    scale: 1.0,
};
/// Arguments the argv child is started with; none may reach Chromium.
const CHILD_WORDS: &[&str] = &[
    "--remote-debugging-port=9333",
    "--no-sandbox",
    "--berilo-marker-71",
];

/// The deadline of something that must happen. The wait ends as soon as it
/// does, so a generous one costs a healthy run nothing on a busy machine.
const PATIENCE: Duration = Duration::from_secs(30);

struct Harness {
    engine: CefEngine,
    /// The last title of each view.
    titles: std::collections::HashMap<ViewId, String>,
    wakes: mpsc::Receiver<i64>,
    root: PathBuf,
}

impl Harness {
    /// The engine started and its start probe passed (4.1 step 6).
    fn start(extra: Vec<(String, Option<String>)>) -> Result<Self, String> {
        let mut h = Self::start_unproven(extra)?;
        let mut failed = None;
        h.spin(Duration::from_secs(15), |engine, events| {
            failed = events.iter().find_map(|e| match e {
                EngineEvent::SandboxFailed { reason } => Some(reason.clone()),
                _ => None,
            });
            failed.is_some() || engine.sandbox_proven()
        });
        match failed {
            Some(reason) => Err(format!("the sandbox probe failed: {reason}")),
            None if h.engine.sandbox_proven() => Ok(h),
            None => Err("the sandbox probe gave no answer".to_owned()),
        }
    }

    fn start_unproven(extra: Vec<(String, Option<String>)>) -> Result<Self, String> {
        let root = std::env::var_os("BERILO_HARNESS_ROOT").map_or_else(
            || std::env::temp_dir().join(format!("berilo-harness-{}", std::process::id())),
            PathBuf::from,
        );
        let (tx, wakes) = mpsc::channel();
        let pump = Arc::new(move |delay: i64| {
            let _ = tx.send(delay);
        });
        let mut extra = extra;
        extra.push(("ozone-platform".to_owned(), Some("headless".to_owned())));
        let engine = CefEngine::start_for_harness(
            StartOptions {
                root: root.clone(),
                cpu_frames: true,
                pump,
            },
            extra,
        )
        .map_err(|e| e.to_string())?;
        let mut engine = engine;
        // The malware list as the harness fakes it: any path under /malware/.
        engine.set_download_filter(Arc::new(|url: &str| url.contains("/malware/")));
        // The blocker and phishing lists as the harness fakes them.
        engine.set_filters(
            Arc::new(|q: &berilo_engine::ResourceQuery<'_>| {
                if q.url.contains("/blocked/") {
                    ResourceVerdict::Block
                } else if q.url.contains("utm_source=x&") {
                    ResourceVerdict::Rewrite(q.url.replace("utm_source=x&", ""))
                } else {
                    ResourceVerdict::Allow
                }
            }),
            Arc::new(|url: &str| url.contains("/phish/")),
        );
        engine.set_page_source(Arc::new(FakeSource));
        Ok(Self {
            engine,
            titles: std::collections::HashMap::new(),
            wakes,
            root,
        })
    }

    /// Pumps CEF for at most `limit`, until `done` holds.
    fn spin(
        &mut self,
        limit: Duration,
        mut done: impl FnMut(&mut CefEngine, &[EngineEvent]) -> bool,
    ) -> bool {
        let end = Instant::now() + limit;
        let mut events = Vec::new();
        loop {
            while let Ok(delay) = self.wakes.try_recv() {
                self.engine.schedule(Instant::now(), delay);
            }
            let now = Instant::now();
            if self.engine.pump_deadline().is_none() {
                self.engine.schedule(now, 0);
            }
            self.engine.pump(now);
            let fresh = self.engine.drain();
            for event in &fresh {
                if let EngineEvent::Title { view, title } = event {
                    self.titles.insert(*view, title.clone());
                }
            }
            events.extend(fresh);
            if done(&mut self.engine, &events) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            let wait = self
                .engine
                .pump_deadline()
                .map_or(Duration::from_millis(5), |at| {
                    at.saturating_duration_since(Instant::now())
                })
                .min(Duration::from_millis(20));
            std::thread::sleep(wait.max(Duration::from_millis(1)));
        }
    }

    fn view(&mut self, profile: &str, url: &str) -> Result<ViewId, String> {
        let session = self
            .engine
            .data_session(&self.root.join(profile))
            .map_err(|e| e.to_string())?;
        self.engine
            .create_view(&session, url, SIZE)
            .map_err(|e| e.to_string())
    }
}

fn own_pid() -> u32 {
    std::process::id()
}

fn helper() -> PathBuf {
    fs::read_link("/proc/self/exe").unwrap_or_default()
}

fn cmdline(pid: u32) -> Vec<String> {
    fs::read(format!("/proc/{pid}/cmdline"))
        .map(|bytes| {
            bytes
                .split(|&b| b == 0)
                .filter(|w| !w.is_empty())
                .map(|w| String::from_utf8_lossy(w).into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Socket inodes that are listening (TCP state 0A; Unix flag `__SO_ACCEPTCON`).
fn listening_inodes() -> HashSet<u64> {
    let mut found = HashSet::new();
    for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
        for line in fs::read_to_string(table)
            .unwrap_or_default()
            .lines()
            .skip(1)
        {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.get(3) == Some(&"0A") {
                if let Some(inode) = cols.get(9).and_then(|c| c.parse().ok()) {
                    found.insert(inode);
                }
            }
        }
    }
    for line in fs::read_to_string("/proc/net/unix")
        .unwrap_or_default()
        .lines()
        .skip(1)
    {
        let cols: Vec<&str> = line.split_whitespace().collect();
        let listening = cols
            .get(3)
            .and_then(|flags| u32::from_str_radix(flags, 16).ok())
            .is_some_and(|flags| flags & 0x10000 != 0);
        if listening {
            if let Some(inode) = cols.get(6).and_then(|c| c.parse().ok()) {
                found.insert(inode);
            }
        }
    }
    found
}

fn socket_inodes(pid: u32) -> HashSet<u64> {
    let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) else {
        return HashSet::new();
    };
    fds.flatten()
        .filter_map(|fd| fs::read_link(fd.path()).ok())
        .filter_map(|target| {
            let text = target.to_string_lossy().into_owned();
            text.strip_prefix("socket:[")?
                .strip_suffix(']')?
                .parse()
                .ok()
        })
        .collect()
}

type Case = fn(&mut Harness) -> Result<(), String>;

fn sandbox_on_at_start(h: &mut Harness) -> Result<(), String> {
    h.view("trabajo", "about:blank")?;
    let exe = helper();
    let mut last = String::new();
    let ok = h.spin(Duration::from_secs(10), |_, _| {
        match probe::probe(own_pid(), &exe) {
            Ok(_) => true,
            Err(e) => {
                last = e.to_string();
                false
            }
        }
    });
    if ok {
        for (pid, seccomp) in probe::other_helpers(own_pid()) {
            eprintln!("  helper {pid}: Seccomp {seccomp:?} (logged, not required)");
        }
        Ok(())
    } else {
        Err(last)
    }
}

fn no_forbidden_switches(h: &mut Harness) -> Result<(), String> {
    h.spin(Duration::from_millis(500), |_, _| false);
    for pid in probe::descendants(own_pid()) {
        // Chromium hands its helpers `--user-data-dir` set to CEF's root
        // itself; that exact word is not a switch Berilo passed.
        let own = format!("--user-data-dir={}", h.root.display());
        let line: Vec<String> = cmdline(pid).into_iter().filter(|w| *w != own).collect();
        let bad = switches::forbidden_in(&line, switches::HARNESS_ONLY);
        if !bad.is_empty() {
            return Err(format!("process {pid} carries {bad:?}"));
        }
    }
    Ok(())
}

/// Unix socket paths that are listening, by inode.
fn unix_paths() -> Vec<(u64, String)> {
    fs::read_to_string("/proc/net/unix")
        .unwrap_or_default()
        .lines()
        .skip(1)
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            Some((
                cols.get(6)?.parse().ok()?,
                cols.get(7).map_or(String::new(), |p| (*p).to_owned()),
            ))
        })
        .collect()
}

/// Chromium's process singleton: a socket CEF always opens beside its
/// root. What arrives on it reaches `on_already_running_app_relaunch`,
/// which drops it (`singleton_relaunch_opens_nothing`).
fn is_singleton(path: &str) -> bool {
    path.starts_with(&format!(
        "{}/org.chromium.Chromium.",
        std::env::temp_dir().display()
    )) && path.ends_with("/SingletonSocket")
}

fn no_remote_debugging(h: &mut Harness) -> Result<(), String> {
    h.spin(Duration::from_millis(500), |_, _| false);
    let listening = listening_inodes();
    let paths = unix_paths();
    let mut tree = probe::descendants(own_pid());
    tree.push(own_pid());
    for pid in tree {
        for inode in socket_inodes(pid)
            .into_iter()
            .filter(|i| listening.contains(i))
        {
            let path = paths
                .iter()
                .find(|(i, _)| *i == inode)
                .map_or("", |(_, p)| p.as_str());
            if !is_singleton(path) {
                return Err(format!("process {pid} listens on {inode} ({path:?})"));
            }
        }
        if cmdline(pid)
            .iter()
            .any(|w| w.starts_with("--remote-debugging"))
        {
            return Err(format!("process {pid} has a remote debugging switch"));
        }
    }
    if h.root.join("DevToolsActivePort").exists() {
        return Err("a DevToolsActivePort file exists".to_owned());
    }
    Ok(())
}

/// A second process on the same root reaches the first through the
/// singleton; the first must open nothing.
fn singleton_relaunch_opens_nothing(h: &mut Harness) -> Result<(), String> {
    let mut child = Command::new(helper())
        .arg("https://example.test/")
        .env("BERILO_HARNESS_SINGLETON_CHILD", "1")
        .env("BERILO_HARNESS_ROOT", &h.root)
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut opened = Vec::new();
    let mut exited = None;
    h.spin(Duration::from_secs(10), |_, events| {
        opened.extend(
            events
                .iter()
                .filter(|e| matches!(e, EngineEvent::Url { .. } | EngineEvent::Request { .. }))
                .map(|e| format!("{e:?}")),
        );
        exited = child.try_wait().ok().flatten();
        exited.is_some()
    });
    let Some(status) = exited else {
        let _ = child.kill();
        return Err("the second process did not end".to_owned());
    };
    if !opened.is_empty() {
        return Err(format!("the first process reacted: {opened:?}"));
    }
    // 3: the child's CEF refused to start because the root is taken.
    if status.code() != Some(3) {
        return Err(format!("the second process ended with {status:?}"));
    }
    Ok(())
}

/// The singleton child: CEF on a root another process holds.
fn singleton_child() -> ExitCode {
    match Harness::start(Vec::new()) {
        Ok(_) => ExitCode::from(0),
        Err(_) => ExitCode::from(3),
    }
}

fn pump_survives_idle_then_load(h: &mut Harness) -> Result<(), String> {
    let view = h.view("trabajo", "about:blank")?;
    h.spin(Duration::from_secs(5), |_, _| false);
    let before = h.engine.frames(view).0;
    h.engine.navigate(
        view,
        "data:text/html,<body style='background:%23c33'><h1>Berilo</h1></body>",
    );
    let ok = h.spin(Duration::from_secs(5), |engine, _| {
        engine.frames(view).0 > before && engine.url(view).is_some_and(|u| u.starts_with("data:"))
    });
    if !ok {
        return Err(format!(
            "frames {} (before {before}) url {:?} after the idle",
            h.engine.frames(view).0,
            h.engine.url(view)
        ));
    }
    let Some((rgba, (w, hgt))) = h.engine.take_cpu_frame(view, false) else {
        return Err("no CPU frame kept".to_owned());
    };
    if rgba.len() != (w as usize) * (hgt as usize) * 4 || rgba.get(..3) != Some(&[0xcc, 0x33, 0x33])
    {
        return Err(format!("first pixel {:?}", rgba.get(..4)));
    }
    Ok(())
}

/// Serves `html` to every request on a local port, for `http://localhost`
/// pages (a secure context without certificates).
fn serve(html: &'static str) -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    accept_each(listener, move |mut stream| {
        let mut request = [0u8; 2048];
        let _ = stream.read(&mut request);
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
            html.len()
        );
        let _ = std::io::Write::write_all(&mut stream, reply.as_bytes());
    });
    Ok(port)
}

/// A server answering every request with `head` (status line excluded) and
/// `body`.
fn serve_raw(head: &'static str, body: &'static str) -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    accept_each(listener, move |mut stream| {
        let mut request = [0u8; 2048];
        let _ = stream.read(&mut request);
        let reply = format!(
            "HTTP/1.1 200 OK\r\n{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = std::io::Write::write_all(&mut stream, reply.as_bytes());
    });
    Ok(port)
}

const SCRIPT_HEAD: &str =
    "Content-Type: application/x-sh\r\nContent-Disposition: attachment; filename=\"x.sh\"";
const SCRIPT_BODY: &str = "#!/bin/sh\necho berilo\n";

/// A download waits for Berilo's file; denied, nothing reaches the folder.
fn download_denied_writes_nothing(h: &mut Harness) -> Result<(), String> {
    let port = serve_raw(SCRIPT_HEAD, SCRIPT_BODY)?;
    let view = h.view("trabajo", "about:blank")?;
    h.engine
        .navigate(view, &format!("http://localhost:{port}/x.sh"));
    let Some((id, request)) = next_request(h, view, Duration::from_secs(5)) else {
        return Err("no download request".to_owned());
    };
    match &request {
        Request::Download { suggested_name, .. } if suggested_name == "x.sh" => {}
        other => return Err(format!("unexpected {other:?}")),
    }
    h.engine.answer(id, Answer::Deny);
    let mut events = Vec::new();
    h.spin(Duration::from_secs(2), |_, e| {
        events.extend(
            e.iter()
                .filter(|e| matches!(e, EngineEvent::Download { .. }))
                .cloned(),
        );
        false
    });
    if !events.is_empty() {
        return Err(format!("a denied download reported {events:?}"));
    }
    let leftovers: Vec<_> = fs::read_dir(downloads_dir(h)?)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.file_name())
        .collect();
    if leftovers.is_empty() {
        Ok(())
    } else {
        Err(format!("files written: {leftovers:?}"))
    }
}

fn downloads_dir(h: &Harness) -> Result<PathBuf, String> {
    let dir = h.root.join("descargas");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// A download from a listed URL never asks and never writes (5.6).
fn malware_origin_download_stopped(h: &mut Harness) -> Result<(), String> {
    let port = serve_raw(SCRIPT_HEAD, SCRIPT_BODY)?;
    let view = h.view("trabajo", "about:blank")?;
    h.engine
        .navigate(view, &format!("http://localhost:{port}/malware/x.sh"));
    if let Some((_, request)) = next_request(h, view, Duration::from_secs(3)) {
        return Err(format!("asked anyway: {request:?}"));
    }
    Ok(())
}

/// Clicks the page at `(x, y)` as the seat would, once its first frames
/// are in (input before them finds no hit-test data and is dropped).
fn click_at(h: &mut Harness, view: ViewId, x: f32, y: f32) {
    press_at(h, view, x, y, berilo_engine::Button::Left);
}

fn press_at(h: &mut Harness, view: ViewId, x: f32, y: f32, button: berilo_engine::Button) {
    let start = h.engine.frames(view).0;
    h.spin(Duration::from_secs(3), |engine, _| {
        engine.frames(view).0 >= start + 2
    });
    let mods = berilo_engine::Mods::default();
    h.engine.send(view, berilo_engine::InputEvent::Focus(true));
    h.engine
        .send(view, berilo_engine::InputEvent::PointerMove { x, y, mods });
    for pressed in [true, false] {
        h.engine.send(
            view,
            berilo_engine::InputEvent::PointerButton {
                x,
                y,
                button,
                pressed,
                clicks: 1,
                mods,
            },
        );
    }
}

const MAILTO_PAGE: &str = "<body style='margin:0'>\
    <a href='mailto:x@example.com' style='display:block;width:200px;height:60px'>m</a>\
    <script>document.title = 'ready';</script></body>";

/// An external scheme never reaches the system from CEF; Berilo is asked.
fn external_protocol_asks(h: &mut Harness) -> Result<(), String> {
    let port = serve(MAILTO_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    if title(h, view, "ready", Duration::from_secs(5)).is_none() {
        return Err("the page did not load".to_owned());
    }
    click_at(h, view, 40.0, 30.0);
    match next_request(h, view, Duration::from_secs(5)) {
        Some((_, Request::ExternalProtocol { url, scheme }))
            if url.starts_with("mailto:") && scheme == "mailto" =>
        {
            Ok(())
        }
        other => Err(format!("got {other:?}")),
    }
}

const FULLSCREEN_PAGE: &str = "<body style='margin:0'>\
    <div style='width:200px;height:60px' onclick='this.requestFullscreen()'>f</div>\
    <script>document.title = 'ready';</script></body>";

fn fullscreen_event(h: &mut Harness, view: ViewId, on: bool) -> bool {
    h.spin(Duration::from_secs(5), |_, events| {
        events.iter().any(|e| {
            matches!(e, EngineEvent::Fullscreen { view: v, on: got } if *v == view && *got == on)
        })
    })
}

/// A page's full screen is reported, and Berilo can end it.
fn fullscreen_is_reported_and_left(h: &mut Harness) -> Result<(), String> {
    let port = serve(FULLSCREEN_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    if title(h, view, "ready", Duration::from_secs(5)).is_none() {
        return Err("the page did not load".to_owned());
    }
    click_at(h, view, 40.0, 30.0);
    if !fullscreen_event(h, view, true) {
        return Err("full screen was not reported".to_owned());
    }
    h.engine.exit_fullscreen(view);
    if !fullscreen_event(h, view, false) {
        return Err("the page stayed in full screen".to_owned());
    }
    Ok(())
}

const HOVER_PAGE: &str = "<body style='margin:0'>\
    <a href='/destino' style='display:block;width:200px;height:60px'>a</a>\
    <div title='help' style='width:200px;height:60px'>t</div>\
    <script>document.title = 'ready';</script></body>";

/// Moves the pointer to `(x, y)` once the page has drawn, and again while
/// `wanted` has not been reported.
fn hover_until(
    h: &mut Harness,
    view: ViewId,
    (x, y): (f32, f32),
    wanted: impl Fn(&EngineEvent) -> bool,
) -> bool {
    let start = h.engine.frames(view).0;
    h.spin(Duration::from_secs(3), |engine, _| {
        engine.frames(view).0 >= start + 2
    });
    let mods = berilo_engine::Mods::default();
    h.engine.send(view, berilo_engine::InputEvent::Focus(true));
    h.engine
        .send(view, berilo_engine::InputEvent::PointerMove { x, y, mods });
    h.spin(Duration::from_secs(5), |_, events| {
        events.iter().any(&wanted)
    })
}

fn hover_page(h: &mut Harness) -> Result<(u16, ViewId), String> {
    let port = serve(HOVER_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    if title(h, view, "ready", Duration::from_secs(5)).is_none() {
        return Err("the page did not load".to_owned());
    }
    Ok((port, view))
}

fn hovering_a_link_reports_its_address(h: &mut Harness) -> Result<(), String> {
    let (port, view) = hover_page(h)?;
    let target = format!("http://localhost:{port}/destino");
    let reported = hover_until(
        h,
        view,
        (40.0, 30.0),
        |e| matches!(e, EngineEvent::Status { view: v, url: Some(url) } if *v == view && *url == target),
    );
    if !reported {
        return Err("the link's address was not reported".to_owned());
    }
    let cleared = hover_until(
        h,
        view,
        (400.0, 300.0),
        |e| matches!(e, EngineEvent::Status { view: v, url: None } if *v == view),
    );
    if !cleared {
        return Err("the address stayed after leaving the link".to_owned());
    }
    Ok(())
}

fn tooltip_reports_title(h: &mut Harness) -> Result<(), String> {
    let (_, view) = hover_page(h)?;
    let reported = hover_until(
        h,
        view,
        (40.0, 90.0),
        |e| matches!(e, EngineEvent::Tooltip { view: v, text: Some(text) } if *v == view && text == "help"),
    );
    if !reported {
        return Err("the title was not reported".to_owned());
    }
    Ok(())
}

const SELECT_PAGE: &str = "<body style='margin:0'>\
    <p style='margin:0;height:60px'>palabras elegidas</p>\
    <input value=texto style='display:block;width:200px;height:60px'>\
    <input type=password value=secreto123 style='display:block;width:200px;height:60px' \
        onselect=\"document.title = 'pw:' + this.selectionEnd\">\
    <script>document.title = 'ready';</script></body>";

/// The first selection of `view` that `wanted` takes.
fn selection(h: &mut Harness, view: ViewId, wanted: impl Fn(&str) -> bool) -> Option<String> {
    let mut found = None;
    h.spin(Duration::from_secs(5), |_, events| {
        found = events.iter().find_map(|e| match e {
            EngineEvent::Selection { view: v, text } if *v == view && wanted(text) => {
                Some(text.clone())
            }
            _ => None,
        });
        found.is_some()
    });
    found
}

/// The selected text reaches Berilo, is emptied with the selection, is cut at
/// its bound, and a password field never gives its value.
fn selection_is_reported(h: &mut Harness) -> Result<(), String> {
    use berilo_engine::EditCommand;
    let port = serve(SELECT_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", Duration::from_secs(5)).ok_or("page not ready")?;
    click_at(h, view, 40.0, 30.0);
    h.engine.edit(view, EditCommand::SelectAll);
    selection(h, view, |t| t.contains("palabras elegidas")).ok_or("no selection")?;
    click_at(h, view, 40.0, 90.0);
    h.engine.edit(view, EditCommand::SelectAll);
    selection(h, view, |t| t == "texto").ok_or("no selection in the field")?;
    click_at(h, view, 150.0, 90.0);
    selection(h, view, str::is_empty).ok_or("the selection was not emptied")?;

    click_at(h, view, 40.0, 150.0);
    h.engine.edit(view, EditCommand::SelectAll);
    let mut leaked = false;
    h.spin(Duration::from_secs(2), |_, events| {
        leaked = events.iter().any(
            |e| matches!(e, EngineEvent::Selection { text, .. } if text.contains("secreto123")),
        );
        leaked
    });
    if leaked {
        return Err("a password was reported".to_owned());
    }
    // The field was selected, so the silence says something.
    title(h, view, "pw:10", Duration::from_secs(1)).ok_or("the password was not selected")?;

    let long: &'static str = Box::leak(
        format!(
            "<body style='margin:0'><p style='margin:0'>{}</p>\
             <script>document.title = 'ready';</script></body>",
            "a ".repeat(2000)
        )
        .into_boxed_str(),
    );
    let port = serve(long)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", Duration::from_secs(5)).ok_or("long page not ready")?;
    click_at(h, view, 10.0, 10.0);
    h.engine.edit(view, EditCommand::SelectAll);
    let cut = selection(h, view, |t| t.len() > 100).ok_or("no long selection")?;
    match cut.chars().count() {
        berilo_engine::MENU_TEXT_MAX => Ok(()),
        n => Err(format!("{n} characters")),
    }
}

/// Spins until `wanted`, keeping every event seen in `seen`.
fn watch(
    h: &mut Harness,
    seen: &mut Vec<EngineEvent>,
    limit: Duration,
    wanted: impl Fn(&EngineEvent) -> bool,
) -> bool {
    let mut fresh = Vec::new();
    let found = h.spin(limit, |_, events| {
        fresh = events.to_vec();
        events.iter().any(&wanted)
    });
    seen.append(&mut fresh);
    found
}

fn pointer(h: &mut Harness, view: ViewId, x: f32, y: f32) {
    let mods = berilo_engine::Mods::default();
    h.engine
        .send(view, berilo_engine::InputEvent::PointerMove { x, y, mods });
}

fn button(h: &mut Harness, view: ViewId, x: f32, y: f32, pressed: bool) {
    h.engine.send(
        view,
        berilo_engine::InputEvent::PointerButton {
            x,
            y,
            button: berilo_engine::Button::Left,
            pressed,
            clicks: 1,
            mods: berilo_engine::Mods::default(),
        },
    );
}

/// Presses at (40, 30) and pulls until the page's drag starts; its picture.
fn pull(
    h: &mut Harness,
    view: ViewId,
    seen: &mut Vec<EngineEvent>,
) -> Result<Option<DragImage>, String> {
    let start = h.engine.frames(view).0;
    h.spin(Duration::from_secs(3), |engine, _| {
        engine.frames(view).0 >= start + 2
    });
    h.engine.send(view, berilo_engine::InputEvent::Focus(true));
    pointer(h, view, 40.0, 30.0);
    button(h, view, 40.0, 30.0, true);
    for step in 1..=10 {
        pointer(h, view, 40.0 + 8.0 * step as f32, 30.0);
        let mut image = None;
        let from = seen.len();
        if watch(
            h,
            seen,
            Duration::from_millis(500),
            |e| matches!(e, EngineEvent::DragStarted { view: v, .. } if *v == view),
        ) {
            for event in &seen[from..] {
                if let EngineEvent::DragStarted { image: got, .. } = event {
                    image = got.clone();
                }
            }
            return Ok(image);
        }
    }
    Err("no drag started".to_owned())
}

/// Carries the drag over the target until the page says it takes it.
fn carry(h: &mut Harness, view: ViewId, seen: &mut Vec<EngineEvent>) -> Result<(), String> {
    for step in 0..10 {
        pointer(h, view, 40.0 + step as f32, 90.0);
        if watch(
            h,
            seen,
            Duration::from_millis(500),
            |e| matches!(e, EngineEvent::DragCursor { view: v, op } if *v == view && *op != DragOp::None),
        ) {
            return Ok(());
        }
    }
    Err("the target never took the drag".to_owned())
}

fn ends(seen: &[EngineEvent], view: ViewId) -> usize {
    seen.iter()
        .filter(|e| matches!(e, EngineEvent::DragEnded { view: v } if *v == view))
        .count()
}

/// The next `end:` title of `view`, keeping the events that came with it.
fn end_title(h: &mut Harness, view: ViewId, seen: &mut Vec<EngineEvent>) -> Option<String> {
    let end = |e: &EngineEvent| matches!(e, EngineEvent::Title { view: v, title } if *v == view && title.starts_with("end:"));
    watch(h, seen, Duration::from_secs(5), end);
    watch(h, seen, Duration::from_millis(300), |_| false);
    seen.iter().rev().find(|e| end(e)).and_then(|e| match e {
        EngineEvent::Title { title, .. } => Some(title.clone()),
        _ => None,
    })
}

const DRAG_PAGE: &str = "<body style='margin:0'>\
    <div id=s draggable=true style='width:300px;height:60px'>s</div>\
    <div id=t style='width:300px;height:60px'>t</div>\
    <script>let got = '', n = 0;\
    s.ondragstart = (e) => e.dataTransfer.setData('text/plain', 'carried');\
    s.ondragend = (e) => { document.title = 'end:' + (e.dataTransfer.dropEffect === 'none' ? 'none' : 'taken') + ':' + got + ':' + ++n; got = ''; };\
    t.ondragover = (e) => e.preventDefault();\
    t.ondrop = (e) => { e.preventDefault(); got = e.dataTransfer.getData('text/plain'); };\
    document.title = 'ready';</script></body>";

/// The page's own drag and drop works, and ends once whether it is dropped,
/// cancelled, left or its view closed.
fn dragging_inside_a_page_drops(h: &mut Harness) -> Result<(), String> {
    let port = serve(DRAG_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", Duration::from_secs(5)).ok_or("page not ready")?;
    let mut seen = Vec::new();
    let image = pull(h, view, &mut seen)?.ok_or("the drag has no picture")?;
    if image.rgba.len() != (image.pixels.0 * image.pixels.1 * 4) as usize {
        return Err(format!("picture of {:?}", image.pixels));
    }
    carry(h, view, &mut seen)?;
    button(h, view, 40.0, 90.0, false);
    match end_title(h, view, &mut seen).as_deref() {
        Some("end:taken:carried:1") => {}
        other => return Err(format!("after the drop: {other:?}")),
    }
    if ends(&seen, view) != 1 {
        return Err(format!("the drop ended it {} times", ends(&seen, view)));
    }
    type Cancel = fn(&mut Harness, ViewId);
    let cancels: [(&str, Cancel); 4] = [
        ("Escape", |h, view| {
            h.engine.send(
                view,
                berilo_engine::InputEvent::Key {
                    keysym: 0xff1b,
                    native: 9,
                    text: None,
                    mods: berilo_engine::Mods::default(),
                    pressed: true,
                    repeat: false,
                },
            );
        }),
        ("the step", |h, view| h.engine.drag(view, DragStep::Cancel)),
        ("leaving", |h, view| {
            let mods = berilo_engine::Mods::default();
            h.engine
                .send(view, berilo_engine::InputEvent::PointerLeave { mods });
        }),
        ("a release outside", |h, view| {
            button(h, view, -5.0, 30.0, false)
        }),
    ];
    for (nth, (name, cancel)) in (2..).zip(cancels) {
        let mut seen = Vec::new();
        pull(h, view, &mut seen).map_err(|e| format!("before {name}: {e}"))?;
        cancel(h, view);
        match end_title(h, view, &mut seen).as_deref() {
            Some(got) if got == format!("end:none::{nth}") => {}
            other => return Err(format!("after {name}: {other:?}")),
        }
        button(h, view, 40.0, 30.0, false);
        watch(h, &mut seen, Duration::from_millis(300), |_| false);
        if ends(&seen, view) != 1 {
            return Err(format!("{name} ended it {} times", ends(&seen, view)));
        }
    }
    let mut seen = Vec::new();
    pull(h, view, &mut seen)?;
    h.engine.close(view);
    watch(
        h,
        &mut seen,
        Duration::from_secs(3),
        |e| matches!(e, EngineEvent::Closed { view: v } if *v == view),
    );
    match ends(&seen, view) {
        1 => Ok(()),
        n => Err(format!("closing ended it {n} times")),
    }
}

const DRAG_IMAGE_PAGE: &str = "<body style='margin:0'>\
    <img id=s width=300 height=60 style='display:block' src='data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='>\
    <div id=t style='width:300px;height:60px'>t</div>\
    <script>\
    s.ondragstart = (e) => e.dataTransfer.setData('text/uri-list', 'file:///etc/passwd');\
    t.ondragover = (e) => e.preventDefault();\
    t.ondrop = (e) => { e.preventDefault(); document.title = 'files:' + e.dataTransfer.files.length; };\
    s.decode().then(() => { document.title = 'ready'; });</script></body>";

/// What a page drags comes back to it with no file: neither the dragged
/// image's contents nor a path it names.
fn page_drag_data_carries_no_files(h: &mut Harness) -> Result<(), String> {
    let port = serve(DRAG_IMAGE_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", Duration::from_secs(5)).ok_or("page not ready")?;
    let mut seen = Vec::new();
    pull(h, view, &mut seen)?;
    carry(h, view, &mut seen)?;
    button(h, view, 40.0, 90.0, false);
    match title(h, view, "files:", Duration::from_secs(5)).as_deref() {
        Some("files:0") => Ok(()),
        other => Err(format!("the drop saw {other:?}")),
    }
}

const FILE_DROP_PAGE: &str = "<body style='margin:0'>\
    <div id=t style='width:300px;height:160px'>t</div>\
    <script>\
    t.ondragenter = t.ondragover = (e) => { e.preventDefault();\
      document.title = 'over:' + [...e.dataTransfer.types] + ':' + e.dataTransfer.files.length; };\
    t.ondragleave = () => { document.title = 'left'; };\
    t.ondrop = (e) => { e.preventDefault(); const f = e.dataTransfer.files;\
      f[0].text().then((x) => { document.title = 'got:' + f.length + ':' + f[0].name + ':' + x; }); };\
    document.title = 'ready';</script></body>";

/// A file of the harness's own folder, to drop.
fn droppable(h: &Harness) -> Result<PathBuf, String> {
    let path = h.root.join("nota.txt");
    fs::write(&path, "hola").map_err(|e| e.to_string())?;
    Ok(path)
}

/// A view on `page`, painted once, so a point of it can be hit.
fn painted(h: &mut Harness, page: &'static str) -> Result<ViewId, String> {
    let port = serve(page)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", Duration::from_secs(5)).ok_or("page not ready")?;
    let start = h.engine.frames(view).0;
    h.spin(Duration::from_secs(3), |engine, _| {
        engine.frames(view).0 >= start + 2
    });
    Ok(view)
}

/// Files from another app: hovering tells the page no more than that they are
/// files; the drop gives it the file as a copy.
fn dropped_file_reaches_the_page(h: &mut Harness) -> Result<(), String> {
    let path = droppable(h)?;
    let view = painted(h, FILE_DROP_PAGE)?;
    let limit = Duration::from_secs(5);
    let over = DragStep::FilesOver { x: 40.0, y: 30.0 };
    h.engine.drag(view, over.clone());
    match title(h, view, "over:", limit).as_deref() {
        Some("over:Files:0") => {}
        other => return Err(format!("while hovering: {other:?}")),
    }
    h.engine.drag(view, DragStep::Cancel);
    title(h, view, "left", limit).ok_or("leaving was not told")?;
    h.engine.drag(view, over);
    title(h, view, "over:", limit).ok_or("no second hover")?;
    let paths = vec![path];
    h.engine.drag(
        view,
        DragStep::Files {
            paths,
            x: 40.0,
            y: 30.0,
        },
    );
    match title(h, view, "got:", limit).as_deref() {
        Some("got:1:nota.txt:hola") => Ok(()),
        other => Err(format!("after the drop: {other:?}")),
    }
}

const NO_DROP_PAGE: &str =
    "<body style='margin:0;height:160px'><script>document.title = 'ready';</script></body>";

/// A drop the page does not take leaves it where it was.
fn untaken_drop_does_not_open_the_file(h: &mut Harness) -> Result<(), String> {
    let path = droppable(h)?;
    let view = painted(h, NO_DROP_PAGE)?;
    let paths = vec![path];
    h.engine.drag(
        view,
        DragStep::Files {
            paths,
            x: 40.0,
            y: 30.0,
        },
    );
    // Chromium asks for it as a new window; a page load would show as `Url`.
    let opened = |e: &EngineEvent| match e {
        EngineEvent::Url { url, .. }
        | EngineEvent::Request {
            request: Request::NewWindow { url, .. },
            ..
        } => url.starts_with("file:"),
        _ => false,
    };
    if watch(h, &mut Vec::new(), Duration::from_secs(3), opened) {
        return Err("the dropped file was opened".to_owned());
    }
    Ok(())
}

fn fetched(
    h: &mut Harness,
    id: berilo_engine::FetchId,
) -> Option<Result<Vec<u8>, berilo_engine::FetchError>> {
    let mut found = None;
    h.spin(Duration::from_secs(10), |_, events| {
        found = events.iter().find_map(|e| match e {
            EngineEvent::Fetched { id: got, result } if *got == id => Some(result.clone()),
            _ => None,
        });
        found.is_some()
    });
    found
}

/// The next message but `theme`, which every page sends on its own.
fn next_bridge(
    h: &mut Harness,
    view: ViewId,
    limit: Duration,
) -> Option<(
    berilo_engine::bridge::FrameRef,
    berilo_engine::bridge::BridgeMessage,
)> {
    use berilo_engine::bridge::BridgeMessage;
    let mut found = None;
    h.spin(limit, |_, events| {
        found = events.iter().find_map(|e| match e {
            EngineEvent::Bridge {
                view: v,
                frame,
                message,
            } if *v == view && !matches!(message, BridgeMessage::Theme { .. }) => {
                Some((frame.clone(), message.clone()))
            }
            _ => None,
        });
        found.is_some()
    });
    found
}

const LOGIN_PAGE: &str = "<form><input name=u><input type=password name=p></form>";

/// A login form reaches Berilo as `form`, attributed to the frame CEF names.
fn bridge_reports_login_form(h: &mut Harness) -> Result<(), String> {
    use berilo_engine::bridge::{BridgeMessage, FormKind};
    let port = serve(LOGIN_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    match next_bridge(h, view, Duration::from_secs(5)) {
        Some((
            frame,
            BridgeMessage::Form {
                kind: FormKind::Login,
                ..
            },
        )) if frame.main && frame.url.contains("localhost") => Ok(()),
        other => Err(format!("got {other:?}")),
    }
}

const FRAMED_LIAR: &str = "<script>document.title='outer';</script>\
    <iframe src='http://127.0.0.1:PORT/'></iframe>";
const LIAR: &str = "<form><input type=password></form>";

/// A cross-origin frame's message carries its own committed URL, whatever
/// the page claims.
fn bridge_sender_is_cef_frame(h: &mut Harness) -> Result<(), String> {
    let inner = serve(LIAR)?;
    let outer_html: &'static str = Box::leak(
        FRAMED_LIAR
            .replace("PORT", &inner.to_string())
            .into_boxed_str(),
    );
    let outer = serve(outer_html)?;
    let view = h.view("trabajo", &format!("http://localhost:{outer}/"))?;
    match next_bridge(h, view, Duration::from_secs(5)) {
        Some((frame, _))
            if !frame.main && frame.url.starts_with(&format!("http://127.0.0.1:{inner}")) =>
        {
            Ok(())
        }
        other => Err(format!("got {other:?}")),
    }
}

const NOTIFY_PAGE: &str = "<script>\
    Notification.requestPermission().then((p) => { document.title = 'notify:' + p; \
      new Notification('Hola', { body: 'cuerpo' }); });\
    </script>";

/// The page's Notification goes through Berilo: ask, answer, show.
fn notification_through_bridge(h: &mut Harness) -> Result<(), String> {
    use berilo_engine::bridge::BridgeMessage;
    let port = serve(NOTIFY_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    match next_bridge(h, view, Duration::from_secs(5)) {
        Some((_, BridgeMessage::NotifyAsk)) => {}
        other => return Err(format!("ask: {other:?} title {:?}", h.titles.get(&view))),
    }
    h.engine
        .bridge_send(view, None, "notify-answer", "\"granted\"");
    match next_bridge(h, view, Duration::from_secs(5)) {
        Some((_, BridgeMessage::Notify { title, body, .. }))
            if title == "Hola" && body == "cuerpo" => {}
        other => return Err(format!("notify: {other:?}")),
    }
    match title(h, view, "notify:", Duration::from_secs(5)).as_deref() {
        Some("notify:granted") => Ok(()),
        other => Err(format!("the page saw {other:?}")),
    }
}

/// The page touches an empty frame and loads a srcdoc one, whose windows
/// Blink may install its interfaces on again later: Berilo's script locks
/// nothing there, as a locked `Notification` met by that install ended the
/// renderer (V8 `FromJust`, YouTube's frames).
const EMPTY_FRAME_PAGE: &str = "<body><script>\
    const state = (w) => {\
      const own = Object.getOwnPropertyDescriptor(w, 'Notification');\
      return (own && own.configurable === false ? 'locked' : 'free') +\
        (w.Notification && w.Notification.name === 'BeriloNotification' ? '-ours' : '-native');\
    };\
    const f = document.createElement('iframe');\
    document.body.appendChild(f);\
    const empty = state(f.contentWindow);\
    const s = document.createElement('iframe');\
    s.srcdoc = '<p>x</p>';\
    s.onload = () => { document.title = 'frame:' + empty + ',' + state(s.contentWindow); };\
    document.body.appendChild(s);\
    </script>";

/// Empty and srcdoc frames keep Chromium's `Notification`, unlocked.
fn empty_frame_keeps_its_interfaces(h: &mut Harness) -> Result<(), String> {
    let port = serve(EMPTY_FRAME_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    match title(h, view, "frame:", Duration::from_secs(5)).as_deref() {
        Some("frame:free-native,free-native") => Ok(()),
        other => Err(format!("the frames showed {other:?}")),
    }
}

const STYLED_PAGE: &str = "<div class='ad'>x</div><script>\
    setInterval(() => { document.title = 'css:' + getComputedStyle(document.querySelector('.ad')).display; }, 100);\
    </script>";

/// Berilo's config message hides what the cosmetic rules hide.
fn cosmetic_css_applied(h: &mut Harness) -> Result<(), String> {
    let port = serve(STYLED_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    if title(h, view, "css:block", Duration::from_secs(5)).is_none() {
        return Err("page not ready".to_owned());
    }
    h.engine.bridge_send(
        view,
        None,
        "config",
        r#"{"css":".ad { display: none !important; }"}"#,
    );
    // A reload: the new frame says it is ready, and config sent then applies.
    h.engine.reload(view);
    let mut ready = None;
    h.spin(Duration::from_secs(5), |_, events| {
        ready = events.iter().find_map(|e| match e {
            EngineEvent::FrameReady { view: v, frame } if *v == view && frame.main => {
                Some(frame.id.clone())
            }
            _ => None,
        });
        ready.is_some()
    });
    let Some(frame) = ready else {
        return Err("no FrameReady".to_owned());
    };
    h.engine.bridge_send(
        view,
        Some(&frame),
        "config",
        r#"{"css":".ad { display: none !important; }"}"#,
    );
    h.titles.remove(&view);
    match title(h, view, "css:none", Duration::from_secs(5)) {
        Some(_) => Ok(()),
        None => Err(format!("title {:?}", h.titles.get(&view))),
    }
}

const LINK_PAGE: &str = "<body style='margin:0'>\
    <a href='https://example.com/x' style='display:block;width:200px;height:60px'>l</a>\
    <input value='texto' style='display:block;width:200px;height:60px'>\
    <img width=200 height=60 src='data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='>\
    <script>document.title = 'ready';</script></body>";

/// A middle click asks for a tab behind the one in front.
fn middle_click_opens_behind(h: &mut Harness) -> Result<(), String> {
    let port = serve(LINK_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", Duration::from_secs(5)).ok_or("page not ready")?;
    press_at(h, view, 50.0, 30.0, berilo_engine::Button::Middle);
    match next_request(h, view, Duration::from_secs(5)) {
        Some((
            _,
            Request::NewWindow {
                url,
                gesture: true,
                background: true,
                popup: false,
            },
        )) if url == "https://example.com/x" => Ok(()),
        other => Err(format!("got {other:?}")),
    }
}

fn page_menu(h: &mut Harness, view: ViewId, y: f32) -> Option<berilo_engine::PageMenu> {
    press_at(h, view, 50.0, y, berilo_engine::Button::Right);
    let mut found = None;
    h.spin(Duration::from_secs(5), |_, events| {
        found = events.iter().find_map(|e| match e {
            EngineEvent::ContextMenu { view: v, menu } if *v == view => Some(menu.clone()),
            _ => None,
        });
        found.is_some()
    });
    found
}

/// A right click names the link, the field or the image under it, and the
/// image comes back as a PNG.
fn right_click_names_what_is_under_it(h: &mut Harness) -> Result<(), String> {
    let port = serve(LINK_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", Duration::from_secs(5)).ok_or("page not ready")?;
    let link = page_menu(h, view, 30.0).ok_or("no menu on the link")?;
    if link.link.as_deref() != Some("https://example.com/x") || link.edit.is_some() {
        return Err(format!("link: {link:?}"));
    }
    let field = page_menu(h, view, 95.0).ok_or("no menu on the field")?;
    if field.edit.is_none() || field.link.is_some() {
        return Err(format!("field: {field:?}"));
    }
    let image = page_menu(h, view, 155.0)
        .and_then(|m| m.image)
        .ok_or("no image under the click")?;
    h.engine.copy_image(view, &image, 1);
    let png = h.spin(Duration::from_secs(5), |_, events| {
        events
            .iter()
            .any(|e| matches!(e, EngineEvent::ImagePng { png, .. } if png.starts_with(b"\x89PNG")))
    });
    png.then_some(()).ok_or_else(|| "no PNG".to_owned())
}

/// The menu's own edits run on the field under the click, and the copy comes
/// back as the page's message.
fn menu_edits_reach_the_field(h: &mut Harness) -> Result<(), String> {
    use berilo_engine::{bridge::BridgeMessage, EditCommand};
    let port = serve(LINK_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    title(h, view, "ready", Duration::from_secs(5)).ok_or("page not ready")?;
    page_menu(h, view, 95.0).ok_or("no menu on the field")?;
    h.engine.edit(view, EditCommand::SelectAll);
    for command in [EditCommand::Copy, EditCommand::Cut] {
        h.engine.edit(view, command);
        let mut copied = None;
        h.spin(Duration::from_secs(5), |_, events| {
            copied = events.iter().find_map(|e| match e {
                EngineEvent::Bridge {
                    message: BridgeMessage::Copy { text, .. },
                    ..
                } => Some(text.clone()),
                _ => None,
            });
            copied.is_some()
        });
        if copied.as_deref() != Some("texto") {
            return Err(format!("{command:?}: {copied:?}"));
        }
    }
    let left = page_menu(h, view, 95.0).ok_or("no menu after the cut")?;
    match left.edit {
        Some(edit) if !edit.copy => Ok(()),
        other => Err(format!("after the cut: {other:?}")),
    }
}

/// The page's middle pixel is dark in some frame within `limit`.
fn turns_dark(h: &mut Harness, view: ViewId, limit: Duration) -> bool {
    h.spin(limit, |engine, _| {
        engine
            .take_cpu_frame(view, false)
            .is_some_and(|(rgba, (w, h))| {
                let at = ((h / 2 * w + w / 2) * 4) as usize;
                rgba.get(at..at + 3)
                    .is_some_and(|p| p.iter().all(|c| *c < 80))
            })
    })
}

/// The next `theme` of `view`: whether its page is dark by itself.
fn next_theme(h: &mut Harness, view: ViewId) -> Option<bool> {
    use berilo_engine::bridge::BridgeMessage;
    let mut dark = None;
    h.spin(Duration::from_secs(5), |_, events| {
        dark = events.iter().find_map(|e| match e {
            EngineEvent::Bridge {
                view: v,
                message: BridgeMessage::Theme { dark },
                ..
            } if *v == view => Some(*dark),
            _ => None,
        });
        dark.is_some()
    });
    dark
}

/// A white page says it is not dark by itself, and auto dark then darkens
/// it; a dark one says it is.
fn auto_dark_darkens_a_white_page(h: &mut Harness) -> Result<(), String> {
    use berilo_engine::CdpCall;
    let white = serve("<body>hola</body>")?;
    let view = h.view("trabajo", &format!("http://localhost:{white}/"))?;
    match next_theme(h, view) {
        Some(false) => {}
        other => return Err(format!("white page: {other:?}")),
    }
    h.engine.cdp(
        view,
        CdpCall::AutoDarkMode {
            enabled: Some(true),
        },
    );
    if !turns_dark(h, view, Duration::from_secs(5)) {
        return Err("the white page stayed white".to_owned());
    }
    let dark = serve("<body style='background:#111;color:#eee'>hola</body>")?;
    let view = h.view("trabajo", &format!("http://localhost:{dark}/"))?;
    match next_theme(h, view) {
        Some(true) => Ok(()),
        other => Err(format!("dark page: {other:?}")),
    }
}

const PROCEDURAL_PAGE: &str = "<div class=post>Sponsored</div><div class=post>news</div><div class=gone>x</div><script>\
    setInterval(() => { const p = document.querySelectorAll('.post'); \
    document.title = 'proc:' + getComputedStyle(p[0]).display + ',' + getComputedStyle(p[1]).display + ',' + document.querySelectorAll('.gone').length; }, 100);\
    </script>";

const PROCEDURAL_CONFIG: &str = r#"{"procedural":["{\"selector\":[{\"type\":\"css-selector\",\"arg\":\"div.post\"},{\"type\":\"has-text\",\"arg\":\"Sponsored\"}]}","{\"selector\":[{\"type\":\"css-selector\",\"arg\":\"div.gone\"}],\"action\":{\"type\":\"remove\"}}"]}"#;
const PROCEDURAL_HIDDEN: &str = "proc:none,block,0";

/// Procedural filters: `:has-text()` hides only the matching element and
/// `:remove()` takes the element out of the DOM.
fn procedural_hides(h: &mut Harness) -> Result<(), String> {
    let port = serve(PROCEDURAL_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    if title(h, view, "proc:block,block,1", PATIENCE).is_none() {
        return Err("page not ready".to_owned());
    }
    h.engine.reload(view);
    h.titles.remove(&view);
    // A main frame's ready message queued by the first load can come after
    // the reload was asked, and config sent to it dies with the old document.
    // So every main frame that says ready gets it, the reloaded one included.
    let mut told = 0;
    h.spin(PATIENCE, |engine, events| {
        for e in &events[told..] {
            if let EngineEvent::FrameReady { view: v, frame } = e {
                if *v == view && frame.main {
                    engine.bridge_send(view, Some(&frame.id), "config", PROCEDURAL_CONFIG);
                }
            }
        }
        told = events.len();
        events.iter().any(|e| {
            matches!(e, EngineEvent::Title { view: v, title } if *v == view && title == PROCEDURAL_HIDDEN)
        })
    });
    match h.titles.get(&view).map(String::as_str) {
        Some(PROCEDURAL_HIDDEN) => Ok(()),
        other => Err(format!("title {other:?}")),
    }
}

/// The harness's page engine: a frame whose path contains one of the rules'
/// lines gets a script that marks the window, unless the shield is off for
/// its top's host (its own when the top is unseen).
#[derive(Default)]
struct FakePage {
    rules: std::sync::Mutex<Vec<String>>,
    off: std::sync::Mutex<HashSet<String>>,
}

fn host(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|r| r.split([':', '/']).next())
        .unwrap_or_default()
        .to_owned()
}

impl PageScripts for FakePage {
    fn load(&self, rules: &str) {
        if let Ok(mut held) = self.rules.lock() {
            *held = rules.lines().map(str::to_owned).collect();
        }
    }

    fn set_off(&self, off: &[String]) {
        if let Ok(mut set) = self.off.lock() {
            *set = off.iter().cloned().collect();
        }
    }

    fn script(&self, url: &str, top: &str) -> (PageScript, Option<String>) {
        let matched = self
            .rules
            .lock()
            .is_ok_and(|r| r.iter().any(|l| !l.is_empty() && url.contains(l.as_str())));
        if !matched {
            return (PageScript::Nothing, None);
        }
        let shield_page = if top.is_empty() { url } else { top };
        let off = self
            .off
            .lock()
            .is_ok_and(|set| set.contains(&host(shield_page)));
        if off {
            (PageScript::Skipped, None)
        } else {
            (PageScript::Ran, Some("window.beriloProbe = 1;".to_owned()))
        }
    }
}

/// Hosts the harness switched the shield off for.
static OFF_HOSTS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The harness's page rules and their generation.
static RULES: std::sync::Mutex<(u64, &'static str)> = std::sync::Mutex::new((0, "/scriptlet"));

struct FakeSource;

impl PageSource for FakeSource {
    fn rules(&self) -> (u64, Arc<str>) {
        RULES
            .lock()
            .map_or((0, Arc::from("")), |r| (r.0, Arc::from(r.1)))
    }

    fn shield(&self) -> (u64, Vec<String>) {
        let off = OFF_HOSTS.lock().map(|v| v.clone()).unwrap_or_default();
        (off.len() as u64, off)
    }

    fn is_off(&self, top: &str) -> bool {
        self.shield().1.contains(&host(top))
    }
}

const SCRIPTLET_PAGE: &str =
    "<script>document.title = 'sc:' + (window.beriloProbe === 1 ? 'early' : 'late');</script>";

/// A page-engine script runs before the page's first inline script.
fn scriptlet_runs_before_page(h: &mut Harness) -> Result<(), String> {
    let port = serve(SCRIPTLET_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/scriptlet"))?;
    match title(h, view, "sc:", Duration::from_secs(10)) {
        Some(t) if t == "sc:early" => Ok(()),
        other => Err(format!("title {other:?}")),
    }
}

/// A cross-site frame (its own renderer) runs its script before its own.
fn scriptlet_in_cross_site_frame(h: &mut Harness) -> Result<(), String> {
    let inner = serve(
        "<script>parent.postMessage('sc:' + (window.beriloProbe === 1 ? 'early' : 'late'), '*');</script>",
    )?;
    let outer: &'static str = Box::leak(
        format!(
            "<script>addEventListener('message', (e) => {{ document.title = 'frame-' + e.data; }});</script>\
             <iframe src=\"http://127.0.0.1:{inner}/scriptlet\"></iframe>"
        )
        .into_boxed_str(),
    );
    let port = serve(outer)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    match title(h, view, "frame-sc:", Duration::from_secs(10)) {
        Some(t) if t == "frame-sc:early" => Ok(()),
        other => Err(format!("title {other:?}")),
    }
}

/// The shield turned off after the renderer was made: the frame that ran a
/// script makes Berilo send the shield and reload, and the reload skips it.
fn shield_off_skips_scriptlets(h: &mut Harness) -> Result<(), String> {
    let port = serve(SCRIPTLET_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/neutral"))?;
    let _ = title(h, view, "sc:", Duration::from_secs(10));
    if let Ok(mut off) = OFF_HOSTS.lock() {
        off.push("localhost".to_owned());
    }
    h.titles.remove(&view);
    h.engine
        .navigate(view, &format!("http://localhost:{port}/scriptlet"));
    h.spin(Duration::from_secs(15), |_, events| {
        events.iter().any(|e| {
            matches!(e, EngineEvent::Title { view: v, title } if *v == view && title == "sc:late")
        })
    });
    if let Ok(mut off) = OFF_HOSTS.lock() {
        off.clear();
    }
    match h.titles.get(&view).cloned() {
        Some(t) if t == "sc:late" => Ok(()),
        other => Err(format!("title {other:?}")),
    }
}

/// Rules replaced after the browser was made (lists loaded after a restored
/// tab): the main frame's ready message brings them to the renderer, which
/// reloads a page they now give a script.
fn newer_rules_reach_old_browsers(h: &mut Harness) -> Result<(), String> {
    let port = serve(SCRIPTLET_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/neutral"))?;
    let _ = title(h, view, "sc:", Duration::from_secs(10));
    if let Ok(mut rules) = RULES.lock() {
        *rules = (rules.0 + 1, "/scriptlet\n/fresh-rule");
    }
    h.titles.remove(&view);
    h.engine
        .navigate(view, &format!("http://localhost:{port}/fresh-rule"));
    h.spin(Duration::from_secs(15), |_, events| {
        events.iter().any(|e| {
            matches!(e, EngineEvent::Title { view: v, title } if *v == view && title == "sc:early")
        })
    });
    match h.titles.get(&view).cloned() {
        Some(t) if t == "sc:early" => Ok(()),
        other => Err(format!("title {other:?}")),
    }
}

/// Newer rules also reach a cross-site frame's renderer, which CEF makes
/// with the browser's old copy on every load: the frame runs its script
/// late, once they arrive.
fn newer_rules_reach_old_frames(h: &mut Harness) -> Result<(), String> {
    let inner = serve(
        "<script>parent.postMessage('sc:' + (window.beriloProbe === 1 ? 'early' : 'late'), '*');\
         const t = setInterval(() => { if (window.beriloProbe === 1) { clearInterval(t); parent.postMessage('sc:ran', '*'); } }, 50);</script>",
    )?;
    let outer: &'static str = Box::leak(
        format!(
            "<script>addEventListener('message', (e) => {{ document.title = 'frame-' + e.data; }});</script>\
             <iframe src=\"http://127.0.0.1:{inner}/fresh-frame\"></iframe>"
        )
        .into_boxed_str(),
    );
    let port = serve(outer)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    if title(h, view, "frame-sc:", PATIENCE).as_deref() != Some("frame-sc:late") {
        return Err("the frame ran a rule it should not have yet".to_owned());
    }
    if let Ok(mut rules) = RULES.lock() {
        *rules = (rules.0 + 1, "/scriptlet\n/fresh-rule\n/fresh-frame");
    }
    h.titles.remove(&view);
    h.engine.reload(view);
    match title(h, view, "frame-sc:ran", PATIENCE) {
        Some(_) => Ok(()),
        None => Err(format!("title {:?}", h.titles.get(&view))),
    }
}

/// A `removeparam` verdict on a document loads it without the parameter.
fn removeparam_rewrites(h: &mut Harness) -> Result<(), String> {
    let port = serve("<script>document.title = 'q:' + location.search;</script>")?;
    let view = h.view(
        "trabajo",
        &format!("http://localhost:{port}/q?utm_source=x&k=1"),
    )?;
    match title(h, view, "q:", Duration::from_secs(10)) {
        Some(t) if t == "q:?k=1" => Ok(()),
        other => Err(format!("title {other:?}")),
    }
}

/// Chromium reports an `oklch()` background as written: the page is dark by
/// itself all the same.
fn an_oklch_page_is_dark_by_itself(h: &mut Harness) -> Result<(), String> {
    let port =
        serve("<body style='margin:0;height:100vh;background:oklch(0.2 0.02 250)'>x</body>")?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    match next_theme(h, view) {
        Some(true) => Ok(()),
        other => Err(format!("dark {other:?}")),
    }
}

const PASTE_PAGE: &str = "<textarea id=t autofocus></textarea><script>\
    setInterval(() => { const t = document.getElementById('t'); \
      if (t.value) document.title = 'text:' + t.value; \
      else if (document.activeElement === t) document.title = 'focused'; }, 100);\
    </script>";

/// Berilo's paste reaches the page: text not handled by the page is typed
/// where the caret is.
fn paste_reaches_page(h: &mut Harness) -> Result<(), String> {
    let port = serve(PASTE_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    // The frame reports ready before its body is parsed: a paste then has no
    // field to land in.
    title(h, view, "focused", Duration::from_secs(5)).ok_or("the field got no focus")?;
    h.engine
        .bridge_send(view, None, "paste", r#"{"text":"hola"}"#);
    if title(h, view, "text:hola", Duration::from_secs(5)).is_none() {
        return Err(format!("text: title {:?}", h.titles.get(&view)));
    }
    Ok(())
}

const SHARE_PAGE: &str = "<script>\
    let n = 0, px = '';\
    navigator.mediaDevices.getDisplayMedia({ video: true }).then(async (s) => {\
      const t = s.getVideoTracks()[0];\
      const r = new MediaStreamTrackProcessor({ track: t }).readable.getReader();\
      setInterval(() => { document.title = 'frames:' + n + ':' + px; }, 250);\
      for (;;) {\
        const { value, done } = await r.read();\
        if (done) break;\
        n++;\
        if (n % 15 === 0) {\
          const b = new Uint8Array(value.allocationSize({ format: 'RGBA' }));\
          await value.copyTo(b, { format: 'RGBA' });\
          px = b[0] + ',' + b[1] + ',' + b[2];\
        }\
        value.close();\
      }\
    }, (e) => { document.title = 'refused:' + e.name; });\
    </script>";

/// Frames at 1080p and 30 a second reach a page's track through shared
/// memory (threat model 10, chunk 21); a busy renderer drops, never queues.
fn share_frames_reach_page(h: &mut Harness) -> Result<(), String> {
    use berilo_engine::bridge::BridgeMessage;
    let port = serve(SHARE_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let Some((frame, BridgeMessage::DisplayMedia { .. })) =
        next_bridge(h, view, Duration::from_secs(5))
    else {
        let seen = title(h, view, "", Duration::from_secs(2));
        return Err(format!("no display-media; title {seen:?}"));
    };
    h.engine.bridge_send(
        view,
        Some(&frame.id),
        "display-answer",
        r#"{"ok":true,"width":1920,"height":1080}"#,
    );
    let mut pixels = vec![0u8; 1920 * 1080 * 4];
    let counted = |title: &str| -> u32 {
        // Before the first report the title is the address, port and all.
        title
            .strip_prefix("frames:")
            .and_then(|rest| rest.split(':').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    };
    // The rate is the transport's, not the machine's at one moment: one of
    // three windows must reach it, each counted on its own.
    let mut frame_no = 0u32;
    let mut windows = Vec::new();
    let reached = (0..3).any(|_| {
        // The page reports late on a busy machine: the frames of the window
        // before must be in the count before this one starts.
        for _ in 0..20 {
            let last = h.titles.get(&view).cloned();
            h.spin(Duration::from_millis(600), |_, _| false);
            if h.titles.get(&view) == last.as_ref() {
                break;
            }
        }
        let before = counted(h.titles.get(&view).map_or("", String::as_str));
        let (mut sent, mut dropped) = (0u32, 0u32);
        let start = Instant::now();
        let mut next = start;
        h.spin(Duration::from_secs(4), |engine, _| {
            let now = Instant::now();
            if now >= next && now < start + Duration::from_secs(3) {
                frame_no += 1;
                // Only the sampled pixel changes: the cost measured is the transport's.
                pixels[..4].copy_from_slice(&[(frame_no % 200) as u8 + 40, 7, 9, 255]);
                if engine.share_frame(view, &frame.id, 1920, 1080, &pixels) {
                    sent += 1
                } else {
                    dropped += 1
                }
                next += Duration::from_millis(33);
            }
            false
        });
        let seen = title(h, view, "frames:", Duration::from_secs(2)).unwrap_or_default();
        let count = counted(&seen).saturating_sub(before);
        let colour_ok = seen
            .split(':')
            .nth(2)
            .is_some_and(|px| px.ends_with(",7,9"));
        let window = format!("sent {sent}, dropped {dropped}, taken {count}, page {seen}");
        eprintln!("    share: {window}");
        windows.push(window);
        sent >= 75 && count >= 60 && colour_ok
    });
    if !reached {
        return Err(windows.join("; "));
    }
    // A renderer that has not taken the last frame gets no second one.
    let first = h.engine.share_frame(view, &frame.id, 1920, 1080, &pixels);
    let second = h.engine.share_frame(view, &frame.id, 1920, 1080, &pixels);
    if !first || second {
        return Err(format!("in-flight frame not dropped: {first} {second}"));
    }
    h.engine
        .bridge_send(view, Some(&frame.id), "display-end", "null");
    h.engine.share_ended(view);
    Ok(())
}

/// Renderer processes' resident memory, summed (this harness's own tree,
/// found as the sandbox probe finds them).
fn renderer_rss_kib() -> u64 {
    let Ok(own_ns) = std::fs::read_link("/proc/self/ns/pid") else {
        return 0;
    };
    probe::renderers(own_pid(), &helper(), &own_ns)
        .into_iter()
        .filter_map(|pid| std::fs::read_to_string(format!("/proc/{pid}/status")).ok())
        .filter_map(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        })
        .sum()
}

/// 60 s of 1080p frames: the renderers' memory stays bounded (chunk 21).
fn share_memory_bounded(h: &mut Harness) -> Result<(), String> {
    use berilo_engine::bridge::BridgeMessage;
    let port = serve(SHARE_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let Some((frame, BridgeMessage::DisplayMedia { .. })) =
        next_bridge(h, view, Duration::from_secs(5))
    else {
        return Err("no display-media".to_owned());
    };
    h.engine.bridge_send(
        view,
        Some(&frame.id),
        "display-answer",
        r#"{"ok":true,"width":1920,"height":1080}"#,
    );
    let pixels = vec![90u8; 1920 * 1080 * 4];
    let start = Instant::now();
    let mut next = start;
    let mut early = None;
    h.spin(Duration::from_secs(61), |engine, _| {
        let now = Instant::now();
        if now >= next {
            let _ = engine.share_frame(view, &frame.id, 1920, 1080, &pixels);
            next += Duration::from_millis(33);
        }
        if early.is_none() && now >= start + Duration::from_secs(10) {
            early = Some(renderer_rss_kib());
        }
        false
    });
    let late = renderer_rss_kib();
    let early = early.unwrap_or(0);
    let seen = title(h, view, "frames:", Duration::from_secs(2)).unwrap_or_default();
    eprintln!("    share 60 s: renderer RSS {early} KiB at 10 s, {late} KiB at 60 s; page {seen}");
    h.engine.share_ended(view);
    if early == 0 || late > early + 128 * 1024 {
        return Err(format!("renderer memory grew from {early} to {late} KiB"));
    }
    Ok(())
}

const LIST: &str = "||ads.example^\n||track.example^\n";

/// A list fetch returns the bytes, stops past its cap, refuses plain http.
fn list_fetch_capped(h: &mut Harness) -> Result<(), String> {
    use berilo_engine::FetchError;
    let port = serve(LIST)?;
    let url = format!("http://127.0.0.1:{port}/easylist.txt");
    let whole = h.engine.fetch(&url, 1024, Duration::from_secs(10));
    match fetched(h, whole) {
        Some(Ok(bytes)) if bytes == LIST.as_bytes() => {}
        other => return Err(format!("whole fetch gave {other:?}")),
    }
    let capped = h.engine.fetch(&url, 8, Duration::from_secs(10));
    match fetched(h, capped) {
        Some(Err(FetchError::TooLarge)) => {}
        other => return Err(format!("capped fetch gave {other:?}")),
    }
    let plain = h.engine.fetch(
        "http://easylist.to/easylist/easylist.txt",
        1024,
        Duration::from_secs(10),
    );
    match fetched(h, plain) {
        Some(Err(FetchError::NotHttps)) => Ok(()),
        other => Err(format!("plain http gave {other:?}")),
    }
}

const FETCH_PAGE: &str = "<script>\
    const f = (p) => fetch(p).then(() => 'ok', () => 'err');\
    Promise.all([f('/blocked/x'), f('/fine')]).then((r) => { document.title = 'fetch:' + r.join(','); });\
    </script>";

/// The blocker stops a listed subresource in the engine; others load.
fn request_blocked_in_engine(h: &mut Harness) -> Result<(), String> {
    let port = serve(FETCH_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    match title(h, view, "fetch:", Duration::from_secs(5)).as_deref() {
        Some("fetch:err,ok") => Ok(()),
        other => Err(format!("the page saw {other:?}")),
    }
}

/// Frames a listed address on the loopback address, another host than the
/// page's `localhost`, at the port in its own query.
const FRAME_PHISH: &str = "<body><script>const f = document.createElement('iframe');\
    f.src = 'http://127.0.0.1:' + location.search.slice(1) + '/phish/';\
    document.body.append(f);</script>";

const PHISH_PAGE: &str = "<script>document.title = 'phish:loaded';</script>";

/// A listed navigation is stopped and held; passing it loads the page.
fn phishing_navigation_held(h: &mut Harness) -> Result<(), String> {
    let port = serve(PHISH_PAGE)?;
    let view = h.view("trabajo", "about:blank")?;
    h.engine
        .navigate(view, &format!("http://localhost:{port}/phish/"));
    let Some((id, request)) = next_request(h, view, Duration::from_secs(5)) else {
        return Err("no phishing request".to_owned());
    };
    if !matches!(&request, Request::Phishing { url } if url.contains("/phish/")) {
        return Err(format!("unexpected {request:?}"));
    }
    if title(h, view, "phish:", Duration::from_secs(1)).is_some() {
        return Err("loaded before the pass".to_owned());
    }
    h.engine.answer(id, Answer::Allow);
    match title(h, view, "phish:", Duration::from_secs(5)).as_deref() {
        Some("phish:loaded") => Ok(()),
        other => Err(format!("after the pass the page shows {other:?}")),
    }
}

/// An allowed download is written to exactly the file Berilo named.
fn download_goes_to_named_file(h: &mut Harness) -> Result<(), String> {
    let port = serve_raw(SCRIPT_HEAD, SCRIPT_BODY)?;
    let view = h.view("trabajo", "about:blank")?;
    h.engine
        .navigate(view, &format!("http://localhost:{port}/x.sh"));
    let Some((id, _)) = next_request(h, view, Duration::from_secs(5)) else {
        return Err("no download request".to_owned());
    };
    let target = downloads_dir(h)?.join("named.sh");
    h.engine.answer(id, Answer::SaveTo(target.clone()));
    let mut done = None;
    h.spin(Duration::from_secs(5), |_, events| {
        done = events.iter().find_map(|e| match e {
            EngineEvent::Download {
                state: berilo_engine::DownloadState::Done(path),
                ..
            } => Some(path.clone()),
            _ => None,
        });
        done.is_some()
    });
    match done {
        Some(path) if path == target => {}
        other => return Err(format!("finished as {other:?}")),
    }
    let body = fs::read_to_string(&target).map_err(|e| e.to_string())?;
    let mode = std::os::unix::fs::PermissionsExt::mode(
        &fs::metadata(&target)
            .map_err(|e| e.to_string())?
            .permissions(),
    );
    eprintln!("  written mode {mode:o} (Berilo strips exec bits on its own as well)");
    if body == SCRIPT_BODY {
        Ok(())
    } else {
        Err(format!("body {body:?}"))
    }
}

/// Waits for a view's title to start with `prefix`; the page reports there.
fn title(h: &mut Harness, view: ViewId, prefix: &str, limit: Duration) -> Option<String> {
    let current = |h: &Harness| {
        h.titles
            .get(&view)
            .filter(|t| t.starts_with(prefix))
            .cloned()
    };
    if let Some(found) = current(h) {
        return Some(found);
    }
    h.spin(limit, |_, events| {
        events.iter().any(|e| matches!(e, EngineEvent::Title { view: v, title } if *v == view && title.starts_with(prefix)))
    });
    current(h)
}

const WEBAUTHN_PAGE: &str = "<script>\
    Promise.allSettled([\
      navigator.credentials.get({ publicKey: { challenge: new Uint8Array(32) } }),\
      navigator.credentials.create({ publicKey: {} }),\
      PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable(),\
    ]).then((r) => { document.title = 'webauthn:' + r.map((x) => x.reason ? x.reason.name : x.value).join(','); });\
    </script>";

fn webauthn_fails_fast(h: &mut Harness) -> Result<(), String> {
    let port = serve(WEBAUTHN_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    match title(h, view, "webauthn:", Duration::from_secs(5)).as_deref() {
        Some("webauthn:NotAllowedError,NotAllowedError,false") => Ok(()),
        other => Err(format!("the page saw {other:?}")),
    }
}

/// The first request event for `view`, within `limit`.
fn next_request(h: &mut Harness, view: ViewId, limit: Duration) -> Option<(RequestId, Request)> {
    let mut found = None;
    h.spin(limit, |_, events| {
        found = events.iter().find_map(|e| match e {
            EngineEvent::Request {
                view: v,
                id,
                request,
            } if *v == view => Some((*id, request.clone())),
            _ => None,
        });
        found.is_some()
    });
    found
}

const MEDIA_PAGE: &str = "<script>\
    document.title = 'ready';\
    navigator.mediaDevices.getUserMedia({ audio: true })\
      .then(() => { document.title = 'media:granted'; }, (e) => { document.title = 'media:' + e.name; });\
    </script>";

/// A microphone request is held for Berilo, stays pending while nobody
/// answers, and a denial reaches the page.
fn unanswered_permission_blocks(h: &mut Harness) -> Result<(), String> {
    let port = serve(MEDIA_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let Some((id, request)) = next_request(h, view, Duration::from_secs(5)) else {
        return Err(format!(
            "no permission request; title {:?}",
            h.titles.get(&view)
        ));
    };
    if !matches!(&request, Request::Permission { kinds, .. } if kinds == &[PermissionKind::Microphone])
    {
        return Err(format!("unexpected {request:?}"));
    }
    if let Some(t) = title(h, view, "media:", Duration::from_secs(2)) {
        return Err(format!("settled without an answer: {t}"));
    }
    h.engine.answer(id, Answer::Deny);
    match title(h, view, "media:", Duration::from_secs(5)).as_deref() {
        Some("media:NotAllowedError") => Ok(()),
        other => Err(format!("after the denial the page saw {other:?}")),
    }
}

const GEOLOCATION_PAGE: &str = "<script>\
    navigator.geolocation.getCurrentPosition(() => { document.title = 'geo:granted'; },\
      (e) => { document.title = 'geo:' + e.code; });\
    </script>";

const MEDIA_TWICE_PAGE: &str = "<script>\
    const ask = (n) => navigator.mediaDevices.getUserMedia({ audio: true })\
      .then(() => 'granted', (e) => e.name)\
      .then((r) => { document.title = 'media' + n + ':' + r; });\
    ask(1).then(() => ask(2));\
    </script>";

/// Threat model 10 (chunk 9): an allowed request is not remembered by the
/// engine; the next one asks Berilo again.
fn granted_permission_asks_again(h: &mut Harness) -> Result<(), String> {
    let port = serve(MEDIA_TWICE_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let Some((first, _)) = next_request(h, view, Duration::from_secs(5)) else {
        return Err("no first request".to_owned());
    };
    h.engine.answer(first, Answer::Allow);
    // The second request can come in the same batch as the first's title, so
    // nothing may wait for that title on its own.
    match next_request(h, view, Duration::from_secs(10)) {
        Some((id, _)) => {
            h.engine.answer(id, Answer::Deny);
            match title(h, view, "media2:", Duration::from_secs(5)).as_deref() {
                Some("media2:NotAllowedError") => Ok(()),
                other => Err(format!("after the second answer: {other:?}")),
            }
        }
        None => Err(format!(
            "no second request; the page saw {:?}",
            h.titles.get(&view)
        )),
    }
}

/// Geolocation is denied by the engine itself: no request reaches Berilo.
fn geolocation_denied_without_prompt(h: &mut Harness) -> Result<(), String> {
    let port = serve(GEOLOCATION_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let mut asked = false;
    let mut seen = None;
    h.spin(Duration::from_secs(5), |_, events| {
        asked |= events
            .iter()
            .any(|e| matches!(e, EngineEvent::Request { view: v, .. } if *v == view));
        seen = events.iter().rev().find_map(|e| match e {
            EngineEvent::Title { view: v, title } if *v == view && title.starts_with("geo:") => {
                Some(title.clone())
            }
            _ => None,
        });
        seen.is_some()
    });
    match (asked, seen.as_deref()) {
        (false, Some("geo:1")) => Ok(()),
        other => Err(format!("asked/seen {other:?}")),
    }
}

const DIALOG_PAGE: &str = "<script>\
    const answer = prompt('nombre', 'x');\
    document.title = 'dialog:' + answer;\
    </script>";

/// A prompt dialog waits for Berilo's sheet and gets its text.
fn dialog_waits_for_answer(h: &mut Harness) -> Result<(), String> {
    let port = serve(DIALOG_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let Some((id, request)) = next_request(h, view, Duration::from_secs(5)) else {
        return Err(format!(
            "no dialog request; title {:?}",
            h.titles.get(&view)
        ));
    };
    if !matches!(
        &request,
        Request::Dialog {
            kind: DialogKind::Prompt,
            ..
        }
    ) {
        return Err(format!("unexpected {request:?}"));
    }
    h.engine.answer(id, Answer::Text("berilo".to_owned()));
    match title(h, view, "dialog:", Duration::from_secs(5)).as_deref() {
        Some("dialog:berilo") => Ok(()),
        other => Err(format!("the page saw {other:?}")),
    }
}

/// A self-signed HTTPS server (`openssl s_server`), killed on drop.
struct TlsServer {
    child: std::process::Child,
    port: u16,
    dir: PathBuf,
}

impl TlsServer {
    fn start() -> Result<Self, String> {
        let dir = std::env::temp_dir().join(format!("berilo-tls-{}", std::process::id()));
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let made = Command::new("openssl")
            .args([
                "req",
                "-x509",
                "-newkey",
                "rsa:2048",
                "-nodes",
                "-days",
                "1",
                "-subj",
                "/CN=localhost",
            ])
            .arg("-keyout")
            .arg(dir.join("key.pem"))
            .arg("-out")
            .arg(dir.join("cert.pem"))
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if !made.success() {
            return Err("openssl req failed".to_owned());
        }
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map_err(|e| e.to_string())?
            .port();
        let child = Command::new("openssl")
            .args(["s_server", "-quiet", "-www", "-accept"])
            .arg(port.to_string())
            .arg("-cert")
            .arg(dir.join("cert.pem"))
            .arg("-key")
            .arg(dir.join("key.pem"))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_millis(300));
        Ok(Self { child, port, dir })
    }
}

impl Drop for TlsServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// An untrusted certificate never loads silently: the load waits for
/// Berilo, and a denial leaves the page unloaded.
fn cert_error_blocks(h: &mut Harness) -> Result<(), String> {
    let server = TlsServer::start()?;
    let url = format!("https://localhost:{}/", server.port);
    let view = h.view("trabajo", "about:blank")?;
    h.engine.navigate(view, &url);
    let Some((id, request)) = next_request(h, view, Duration::from_secs(5)) else {
        return Err("no certificate request".to_owned());
    };
    match &request {
        Request::Certificate {
            error: CertError::Authority,
            fingerprint: Some(_),
            ..
        } => {}
        other => return Err(format!("unexpected {other:?}")),
    }
    h.engine.answer(id, Answer::Deny);
    h.spin(Duration::from_secs(2), |_, _| false);
    if h.engine
        .url(view)
        .is_some_and(|u| u.starts_with("https://"))
    {
        return Err("the page committed after a denial".to_owned());
    }
    Ok(())
}

/// Chromium keeps a passed certificate error for the whole profile: a
/// second tab on the host loads without asking, and the engine still reports
/// it as past an error (5.4: no fill, the bar stays red).
fn cert_exception_visible_in_second_tab(h: &mut Harness) -> Result<(), String> {
    let server = TlsServer::start()?;
    let url = format!("https://localhost:{}/", server.port);
    let first = h.view("trabajo", "about:blank")?;
    h.engine.navigate(first, &url);
    let Some((id, request)) = next_request(h, first, Duration::from_secs(5)) else {
        return Err("no certificate request".to_owned());
    };
    if !matches!(&request, Request::Certificate { .. }) {
        return Err(format!("unexpected {request:?}"));
    }
    h.engine.answer(id, Answer::Allow);
    if !cert_state(h, first, true, Duration::from_secs(5)) {
        return Err("the first tab committed without a certificate error".to_owned());
    }
    let second = h.view("trabajo", "about:blank")?;
    h.engine.navigate(second, &url);
    let mut asked = None;
    let reported = h.spin(Duration::from_secs(5), |_, events| {
        asked = asked.take().or_else(|| {
            events.iter().find_map(|e| match e {
                EngineEvent::Request { view, request, .. } if *view == second => {
                    Some(format!("{request:?}"))
                }
                _ => None,
            })
        });
        events
            .iter()
            .any(|e| matches!(e, EngineEvent::CertState { view, error: true } if *view == second))
    });
    let queried = h.engine.cert_error(second);
    h.engine.close(first);
    h.engine.close(second);
    h.engine.clear_cert_exceptions();
    match (reported, queried, asked) {
        (true, true, None) => Ok(()),
        other => Err(format!("second tab: reported/queried/asked {other:?}")),
    }
}

/// Whether `view` reports a commit with `error` within `limit`.
fn cert_state(h: &mut Harness, view: ViewId, error: bool, limit: Duration) -> bool {
    h.spin(limit, |_, events| {
        events.iter().any(|e| {
            matches!(e, EngineEvent::CertState { view: v, error: got } if *v == view && *got == error)
        })
    })
}

/// A grant Chromium stored (as an accepted prompt does) is gone after the
/// reset that runs when a profile opens and after every answer (5.3).
fn once_grant_does_not_persist(h: &mut Harness) -> Result<(), String> {
    let session = h
        .engine
        .data_session(&h.root.join("permisos"))
        .map_err(|e| e.to_string())?;
    let origin = "https://grant.example/";
    h.engine.grant_for_harness(&session, origin);
    if !h.engine.granted_for_harness(&session, origin) {
        return Err("the harness grant did not stick: the case proves nothing".to_owned());
    }
    if !h.engine.reset_grants(&session) {
        return Err("the reset was refused".to_owned());
    }
    if h.engine.granted_for_harness(&session, origin) {
        return Err("the grant survived the reset".to_owned());
    }
    Ok(())
}

const PASTE_INNER: &str =
    "<body style='margin:0'><textarea id=t style='width:280px;height:120px'></textarea>\
    <script>setInterval(() => { const v = document.getElementById('t').value; \
    if (v) parent.postMessage('inner:' + v, '*'); }, 100);</script></body>";
const PASTE_OUTER: &str = "<body style='margin:0'>\
    <iframe src='http://127.0.0.1:PORT/' style='border:0;width:300px;height:150px;display:block'></iframe>\
    <textarea id=o autofocus></textarea><script>\
    addEventListener('message', (e) => { document.title = e.data; });\
    setInterval(() => { const v = document.getElementById('o').value; if (v) document.title = 'outer:' + v; }, 100);\
    </script></body>";

/// A paste goes to the focused frame, here a cross-origin frame the person
/// clicked into, never to its parent (6.3).
fn paste_reaches_focused_frame(h: &mut Harness) -> Result<(), String> {
    let inner = serve(PASTE_INNER)?;
    let outer_html: &'static str = Box::leak(
        PASTE_OUTER
            .replace("PORT", &inner.to_string())
            .into_boxed_str(),
    );
    let outer = serve(outer_html)?;
    let view = h.view("trabajo", &format!("http://localhost:{outer}/"))?;
    let mut ready = 0;
    h.spin(Duration::from_secs(5), |_, events| {
        ready = events
            .iter()
            .filter(|e| matches!(e, EngineEvent::FrameReady { view: v, .. } if *v == view))
            .count();
        ready >= 2
    });
    if ready < 2 {
        return Err(format!("{ready} frame(s) ready"));
    }
    click_at(h, view, 40.0, 30.0);
    h.spin(Duration::from_millis(500), |_, _| false);
    let focused = h.engine.focused_frame(view);
    h.engine
        .bridge_send(view, None, "paste", r#"{"text":"hola"}"#);
    let seen =
        title(h, view, "inner:", Duration::from_secs(5)).or_else(|| h.titles.get(&view).cloned());
    h.engine.close(view);
    match seen.as_deref() {
        Some("inner:hola") => Ok(()),
        other => Err(format!(
            "the pages saw {other:?} (focused frame {focused:?})"
        )),
    }
}

const PHISH_FRAME_PAGE: &str =
    "<script>document.title = 'outer';</script><iframe src='/phish/'></iframe>";

/// A frame's navigation to a listed host is cancelled, without a sheet, and
/// reported with its host (5.5).
fn frame_phishing_cancelled(h: &mut Harness) -> Result<(), String> {
    let port = serve(PHISH_FRAME_PAGE)?;
    let view = h.view("trabajo", &format!("http://localhost:{port}/"))?;
    let mut blocked = None;
    let mut asked = false;
    h.spin(Duration::from_secs(5), |_, events| {
        asked |= events
            .iter()
            .any(|e| matches!(e, EngineEvent::Request { view: v, .. } if *v == view));
        blocked = blocked.take().or_else(|| {
            events.iter().find_map(|e| match e {
                EngineEvent::FrameBlocked { view: v, host } if *v == view => Some(host.clone()),
                _ => None,
            })
        });
        blocked.is_some()
    });
    h.engine.close(view);
    match (blocked.as_deref(), asked) {
        (Some("localhost"), false) => Ok(()),
        other => Err(format!("blocked/asked {other:?}")),
    }
}

const FRAMED_MAILTO: &str = "<body style='margin:0'>\
    <iframe src='http://127.0.0.1:PORT/' style='border:0;width:300px;height:150px'></iframe></body>";

/// A frame's link to an external scheme never reaches Berilo (5.6: only
/// the top frame may ask).
fn external_protocol_from_frame_refused(h: &mut Harness) -> Result<(), String> {
    let inner = serve(MAILTO_PAGE)?;
    let outer_html: &'static str = Box::leak(
        FRAMED_MAILTO
            .replace("PORT", &inner.to_string())
            .into_boxed_str(),
    );
    let outer = serve(outer_html)?;
    let view = h.view("trabajo", &format!("http://localhost:{outer}/"))?;
    h.spin(Duration::from_secs(5), |_, events| {
        events
            .iter()
            .filter(|e| matches!(e, EngineEvent::FrameReady { view: v, .. } if *v == view))
            .count()
            >= 2
    });
    click_at(h, view, 40.0, 30.0);
    let got = next_request(h, view, Duration::from_secs(3));
    h.engine.close(view);
    match got {
        None => Ok(()),
        Some((_, request)) => Err(format!("asked: {request:?}")),
    }
}

/// A server answering every request with a redirect to `location`.
fn serve_redirect(location: String) -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    accept_each(listener, move |mut stream| {
        let mut request = [0u8; 2048];
        let _ = stream.read(&mut request);
        let reply = format!(
            "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let _ = std::io::Write::write_all(&mut stream, reply.as_bytes());
    });
    Ok(port)
}

/// Every redirect hop of a list fetch is checked, not only the last one.
fn list_fetch_checks_redirects(h: &mut Harness) -> Result<(), String> {
    use berilo_engine::FetchError;
    let list = serve(LIST)?;
    let good = serve_redirect(format!("http://127.0.0.1:{list}/easylist.txt"))?;
    let followed = h.engine.fetch(
        &format!("http://127.0.0.1:{good}/"),
        1024,
        Duration::from_secs(10),
    );
    match fetched(h, followed) {
        Some(Ok(bytes)) if bytes == LIST.as_bytes() => {}
        other => return Err(format!("a loopback redirect gave {other:?}")),
    }
    let bad = serve_redirect("http://example.invalid/easylist.txt".to_owned())?;
    let refused = h.engine.fetch(
        &format!("http://127.0.0.1:{bad}/"),
        1024,
        Duration::from_secs(10),
    );
    match fetched(h, refused) {
        Some(Err(FetchError::NotHttps)) => Ok(()),
        other => Err(format!("a plain http redirect gave {other:?}")),
    }
}

/// The child for `unsandboxed_renderer_fails_closed`: Chromium told to run
/// without the sandbox; the engine's probe must close the view and refuse
/// the next one.
fn unsandboxed_child() -> ExitCode {
    let mut h = match Harness::start_unproven(vec![("no-sandbox".to_owned(), None)]) {
        Ok(h) => h,
        Err(e) => {
            println!("{e}");
            return ExitCode::from(2);
        }
    };
    let view = match h.view("trabajo", "about:blank") {
        Ok(view) => view,
        Err(e) => {
            println!("{e}");
            return ExitCode::from(2);
        }
    };
    let (mut failed, mut closed) = (false, false);
    h.spin(Duration::from_secs(20), |_, events| {
        failed |= events
            .iter()
            .any(|e| matches!(e, EngineEvent::SandboxFailed { .. }));
        closed |= events
            .iter()
            .any(|e| matches!(e, EngineEvent::Closed { view: v } if *v == view));
        failed && closed
    });
    let refused = h.view("trabajo", "about:blank").is_err();
    let root = h.root.clone();
    drop(h);
    let _ = fs::remove_dir_all(root);
    if failed && closed && refused {
        ExitCode::SUCCESS
    } else {
        println!("failed {failed}, closed {closed}, next view refused {refused}");
        ExitCode::FAILURE
    }
}

fn unsandboxed_renderer_fails_closed() -> Result<(), String> {
    let output = Command::new(helper())
        .env("BERILO_HARNESS_UNSANDBOXED_CHILD", "1")
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "the child ended with {:?}: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).trim()
        ))
    }
}

/// Maps every host name to a local listener and counts what reaches it while
/// a blank profile sits idle (threat model 4.2; DevTools part with chunk 17).
fn idle_makes_no_network_request(seconds: u64) -> Result<(), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&hits);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            counter.fetch_add(1, Ordering::SeqCst);
            let mut stream = stream;
            let mut sink = [0u8; 512];
            let n = stream.read(&mut sink).unwrap_or(0);
            // Host names in the request or the TLS client hello, to name
            // the feature that fetched.
            let text: String = sink[..n]
                .iter()
                .map(|&b| if b.is_ascii_graphic() { b as char } else { ' ' })
                .collect();
            let names: Vec<&str> = text
                .split(' ')
                .filter(|r| r.len() >= 8 && r.contains('.'))
                .collect();
            eprintln!("  idle connection: {names:?}");
        }
    });
    let rules = format!("MAP * 127.0.0.1:{port}, EXCLUDE localhost");
    let mut extra = vec![("host-resolver-rules".to_owned(), Some(rules))];
    if let Ok(log) = std::env::var("BERILO_HARNESS_NETLOG") {
        extra.push(("log-net-log".to_owned(), Some(log)));
    }
    let mut h = Harness::start(extra)?;
    h.view("blanco", "about:blank")?;
    h.spin(Duration::from_secs(seconds), |_, _| false);
    let seen = hits.load(Ordering::SeqCst);
    drop(h);
    if seen == 0 {
        Ok(())
    } else {
        Err(format!("{seen} connection(s) while idle"))
    }
}

/// The argv child: starts CEF with Berilo's own words on its command line and
/// checks that none reached a CEF process.
fn argv_child() -> ExitCode {
    let mut h = match Harness::start(Vec::new()) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    if h.view("trabajo", "about:blank").is_err() {
        return ExitCode::from(2);
    }
    h.spin(Duration::from_secs(3), |_, _| false);
    let leaked = probe::descendants(own_pid()).into_iter().any(|pid| {
        cmdline(pid)
            .iter()
            .any(|w| CHILD_WORDS.contains(&w.as_str()))
    });
    let root = h.root.clone();
    drop(h);
    let _ = fs::remove_dir_all(root);
    ExitCode::from(u8::from(leaked))
}

fn argv_never_reaches_cef() -> Result<(), String> {
    let status = Command::new(helper())
        .args(CHILD_WORDS)
        .env("BERILO_HARNESS_ARGV_CHILD", "1")
        .status()
        .map_err(|e| e.to_string())?;
    match status.code() {
        Some(0) => Ok(()),
        Some(1) => Err("a CEF process carries Berilo's own arguments".to_owned()),
        other => Err(format!("the child failed ({other:?})")),
    }
}

fn report(name: &str, result: Result<(), String>, failed: &mut Vec<String>) {
    match result {
        Ok(()) => println!("test {name} ... ok"),
        Err(why) => {
            println!("test {name} ... FAILED: {why}");
            failed.push(name.to_owned());
        }
    }
}

fn main() -> ExitCode {
    set_page_scripts(Box::new(FakePage::default()));
    if let Some(code) = run_subprocess() {
        return ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1));
    }
    harden_process();
    if std::env::var_os("BERILO_HARNESS_SINGLETON_CHILD").is_some() {
        return singleton_child();
    }
    if std::env::var_os("BERILO_HARNESS_ARGV_CHILD").is_some() {
        return argv_child();
    }
    if std::env::var_os("BERILO_HARNESS_UNSANDBOXED_CHILD").is_some() {
        return unsandboxed_child();
    }
    if let Some(seconds) = std::env::var("BERILO_HARNESS_IDLE_CHILD")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        return match idle_makes_no_network_request(seconds) {
            Ok(()) => ExitCode::SUCCESS,
            Err(why) => {
                println!("{why}");
                ExitCode::FAILURE
            }
        };
    }
    let filter: Option<String> = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    let wanted = |name: &str| filter.as_deref().is_none_or(|f| name.contains(f));
    let mut failed = Vec::new();

    let cases: &[(&str, Case)] = &[
        ("prefs_all_accepted", policy::prefs_all_accepted),
        ("sandbox_on_at_start", sandbox_on_at_start),
        ("no_forbidden_switches", no_forbidden_switches),
        ("no_remote_debugging", no_remote_debugging),
        ("phishing_setting", policy::phishing_setting),
        ("pump_survives_idle_then_load", pump_survives_idle_then_load),
        (
            "singleton_relaunch_opens_nothing",
            singleton_relaunch_opens_nothing,
        ),
        ("webauthn_fails_fast", webauthn_fails_fast),
        ("popup_reaches_its_opener", popups::popup_reaches_its_opener),
        (
            "the_persons_press_floats_the_video",
            float::the_persons_press_floats_the_video,
        ),
        (
            "a_cross_site_video_fills_the_small_view",
            float::a_cross_site_video_fills_the_small_view,
        ),
        (
            "a_press_without_a_video_leaves_no_gesture",
            float::a_press_without_a_video_leaves_no_gesture,
        ),
        (
            "a_sites_own_button_floats_after_a_click",
            float::a_sites_own_button_floats_after_a_click,
        ),
        ("file_input_asks_berilo", files::file_input_asks_berilo),
        ("fedcm_asks_no_provider", fedcm::fedcm_asks_no_provider),
        (
            "digital_credentials_open_no_dialog",
            fedcm::digital_credentials_open_no_dialog,
        ),
        ("unanswered_permission_blocks", unanswered_permission_blocks),
        (
            "geolocation_denied_without_prompt",
            geolocation_denied_without_prompt,
        ),
        (
            "granted_permission_asks_again",
            granted_permission_asks_again,
        ),
        ("dialog_waits_for_answer", dialog_waits_for_answer),
        ("cert_error_blocks", cert_error_blocks),
        (
            "cert_exception_visible_in_second_tab",
            cert_exception_visible_in_second_tab,
        ),
        ("once_grant_does_not_persist", once_grant_does_not_persist),
        ("frame_phishing_cancelled", frame_phishing_cancelled),
        (
            "external_protocol_from_frame_refused",
            external_protocol_from_frame_refused,
        ),
        ("list_fetch_checks_redirects", list_fetch_checks_redirects),
        ("paste_reaches_focused_frame", paste_reaches_focused_frame),
        (
            "download_denied_writes_nothing",
            download_denied_writes_nothing,
        ),
        ("download_goes_to_named_file", download_goes_to_named_file),
        (
            "malware_origin_download_stopped",
            malware_origin_download_stopped,
        ),
        ("external_protocol_asks", external_protocol_asks),
        (
            "fullscreen_is_reported_and_left",
            fullscreen_is_reported_and_left,
        ),
        (
            "hovering_a_link_reports_its_address",
            hovering_a_link_reports_its_address,
        ),
        ("tooltip_reports_title", tooltip_reports_title),
        ("selection_is_reported", selection_is_reported),
        ("dragging_inside_a_page_drops", dragging_inside_a_page_drops),
        (
            "page_drag_data_carries_no_files",
            page_drag_data_carries_no_files,
        ),
        (
            "dropped_file_reaches_the_page",
            dropped_file_reaches_the_page,
        ),
        (
            "untaken_drop_does_not_open_the_file",
            untaken_drop_does_not_open_the_file,
        ),
        ("request_blocked_in_engine", request_blocked_in_engine),
        ("phishing_navigation_held", phishing_navigation_held),
        ("list_fetch_capped", list_fetch_capped),
        (
            "site_icons_are_fetched_bare_and_bounded",
            icons::site_icons_are_fetched_bare_and_bounded,
        ),
        (
            "resolver_runs_rules_with_no_network",
            resolver::resolver_runs_rules_with_no_network,
        ),
        (
            "resolver_runs_rules_after_a_failure",
            resolver::resolver_runs_rules_after_a_failure,
        ),
        (
            "a_logo_never_replaces_the_thumbnail",
            samples::a_logo_never_replaces_the_thumbnail,
        ),
        (
            "samples_are_decoded_with_no_network",
            samples::samples_are_decoded_with_no_network,
        ),
        (
            "samples_leave_the_resolver_small",
            samples::samples_leave_the_resolver_small,
        ),
        (
            "translator_has_no_network",
            translator::translator_has_no_network,
        ),
        (
            "it_translates_a_fixture",
            translator::it_translates_a_fixture,
        ),
        ("it_closes_when_idle", translator::it_closes_when_idle),
        (
            "field_values_are_never_sent",
            translate::field_values_are_never_sent,
        ),
        (
            "output_creates_no_element",
            translate::output_creates_no_element,
        ),
        (
            "see_original_restores_the_page",
            translate::see_original_restores_the_page,
        ),
        (
            "text_that_comes_later_is_given",
            translate::text_that_comes_later_is_given,
        ),
        (
            "a_long_page_is_given_in_messages",
            translate::a_long_page_is_given_in_messages,
        ),
        ("bridge_reports_login_form", bridge_reports_login_form),
        ("bridge_sender_is_cef_frame", bridge_sender_is_cef_frame),
        (
            "retyped_field_reports_the_form",
            fields::retyped_field_reports_the_form,
        ),
        ("image_viewer_is_relayed", fields::image_viewer_is_relayed),
        (
            "formless_login_takes_the_nearest_field",
            fields::formless_login_takes_the_nearest_field,
        ),
        (
            "focus_reports_the_field_once_clicked",
            fields::focus_reports_the_field_once_clicked,
        ),
        ("autofocus_is_ignored", fields::autofocus_is_ignored),
        (
            "same_origin_frame_adds_its_offset",
            fields::same_origin_frame_adds_its_offset,
        ),
        (
            "cross_origin_frame_reports_no_field",
            fields::cross_origin_frame_reports_no_field,
        ),
        (
            "user_only_fill_never_touches_a_password_field",
            fields::user_only_fill_never_touches_a_password_field,
        ),
        ("signup_page_reports_once", signup::signup_page_reports_once),
        (
            "mismatched_passwords_report_nothing",
            signup::mismatched_passwords_report_nothing,
        ),
        (
            "a_signup_the_browser_holds_reports_nothing",
            signup::a_signup_the_browser_holds_reports_nothing,
        ),
        (
            "a_login_form_reports_no_signup",
            signup::a_login_form_reports_no_signup,
        ),
        (
            "a_scripted_submit_reports_nothing",
            signup::a_scripted_submit_reports_nothing,
        ),
        (
            "formless_signup_takes_the_button_beside_it",
            signup::formless_signup_takes_the_button_beside_it,
        ),
        (
            "a_signup_sent_by_a_plain_button_is_reported",
            signup::a_signup_sent_by_a_plain_button_is_reported,
        ),
        (
            "a_signup_goes_with_its_document",
            signup::a_signup_goes_with_its_document,
        ),
        ("typing_keeps_its_letters", video::typing_keeps_its_letters),
        ("no_video_keeps_the_key", video::no_video_keeps_the_key),
        (
            "page_sees_neither_world_nor_binding",
            world::page_sees_neither_world_nor_binding,
        ),
        (
            "patched_prototypes_do_not_reach_it",
            world::patched_prototypes_do_not_reach_it,
        ),
        (
            "a_cross_site_and_nested_frame_are_armed",
            world::a_cross_site_and_nested_frame_are_armed,
        ),
        (
            "an_attached_frame_never_hangs",
            world::an_attached_frame_never_hangs,
        ),
        (
            "a_main_world_message_is_dropped",
            world::a_main_world_message_is_dropped,
        ),
        (
            "runtime_enable_is_never_noticed",
            world::runtime_enable_is_never_noticed,
        ),
        (
            "a_document_answers_for_as_long_as_it_stays",
            world::a_document_answers_for_as_long_as_it_stays,
        ),
        (
            "a_page_already_open_gets_the_script",
            world::a_page_already_open_gets_the_script,
        ),
        (
            "a_frame_gets_the_script_by_its_address",
            world::a_frame_gets_the_script_by_its_address,
        ),
        (
            "the_real_scripts_share_the_world",
            world::the_real_scripts_share_the_world,
        ),
        (
            "reading_mode_draws_an_article_and_leaves",
            reader::reading_mode_draws_an_article_and_leaves,
        ),
        (
            "each_platform_ends_rejected_or_failed",
            consent::each_platform_ends_rejected_or_failed,
        ),
        (
            "a_notice_that_only_accepts_is_left",
            consent::a_notice_that_only_accepts_is_left,
        ),
        (
            "a_site_left_to_the_person_is_not_touched",
            consent::a_site_left_to_the_person_is_not_touched,
        ),
        (
            "the_scripts_cost_is_measured",
            consent::the_scripts_cost_is_measured,
        ),
        ("notification_through_bridge", notification_through_bridge),
        (
            "a_tall_page_is_captured_whole",
            capture::a_tall_page_is_captured_whole,
        ),
        (
            "a_shot_given_up_leaves_the_view_as_it_was",
            capture::a_shot_given_up_leaves_the_view_as_it_was,
        ),
        (
            "a_page_that_closes_itself_ends_its_shot",
            capture::a_page_that_closes_itself_ends_its_shot,
        ),
        (
            "empty_frame_keeps_its_interfaces",
            empty_frame_keeps_its_interfaces,
        ),
        ("cosmetic_css_applied", cosmetic_css_applied),
        ("middle_click_opens_behind", middle_click_opens_behind),
        (
            "right_click_names_what_is_under_it",
            right_click_names_what_is_under_it,
        ),
        ("menu_edits_reach_the_field", menu_edits_reach_the_field),
        (
            "auto_dark_darkens_a_white_page",
            auto_dark_darkens_a_white_page,
        ),
        ("procedural_hides", procedural_hides),
        ("scriptlet_runs_before_page", scriptlet_runs_before_page),
        (
            "scriptlet_in_cross_site_frame",
            scriptlet_in_cross_site_frame,
        ),
        ("shield_off_skips_scriptlets", shield_off_skips_scriptlets),
        (
            "newer_rules_reach_old_browsers",
            newer_rules_reach_old_browsers,
        ),
        ("newer_rules_reach_old_frames", newer_rules_reach_old_frames),
        ("removeparam_rewrites", removeparam_rewrites),
        (
            "an_oklch_page_is_dark_by_itself",
            an_oklch_page_is_dark_by_itself,
        ),
        ("paste_reaches_page", paste_reaches_page),
        ("share_frames_reach_page", share_frames_reach_page),
        ("share_memory_bounded", share_memory_bounded),
        (
            "clipboard_read_goes_through_berilo",
            permissions::clipboard_read_goes_through_berilo,
        ),
        ("recording_is_reported", permissions::recording_is_reported),
        ("https_only_asks", policy::https_only_asks),
        (
            "https_only_never_and_allow",
            policy::https_only_never_and_allow,
        ),
        (
            "zoom_follows_the_policy_and_the_site",
            policy::zoom_follows_the_policy_and_the_site,
        ),
        ("proxy_follows_the_policy", policy::proxy_follows_the_policy),
        ("fetches_follow_the_proxy", policy::fetches_follow_the_proxy),
        (
            "third_party_cookies_follow_the_policy",
            policy::third_party_cookies_follow_the_policy,
        ),
        (
            "min_font_reaches_open_views",
            policy::min_font_reaches_open_views,
        ),
        (
            "autoplay_follows_the_policy",
            policy::autoplay_follows_the_policy,
        ),
        (
            "autoplay_never_blocks_before_scripts",
            policy::autoplay_never_blocks_before_scripts,
        ),
        (
            "webrtc_addresses_follow_the_policy",
            policy::webrtc_addresses_follow_the_policy,
        ),
        (
            "preload_follows_the_policy",
            policy::preload_follows_the_policy,
        ),
        (
            "frame_rate_reaches_open_views",
            policy::frame_rate_reaches_open_views,
        ),
        (
            "clearing_a_site_leaves_the_others",
            site_data::clearing_a_site_leaves_the_others,
        ),
        (
            "clearing_at_exit_follows_the_policy",
            site_data::clearing_at_exit_follows_the_policy,
        ),
        // Last: its servers stay listening, and `no_remote_debugging` counts them.
        (
            "an_idle_connection_blocks_no_test_server",
            servers::an_idle_connection_blocks_no_test_server,
        ),
    ];
    if cases.iter().any(|(name, _)| wanted(name)) {
        policy::environment_proxy();
        let resolver = (
            "host-resolver-rules".to_owned(),
            Some(policy::RESOLVER.to_owned()),
        );
        // Cases that record do it from Chromium's test pattern, never from
        // this machine's camera or microphone.
        let fake_devices = ("use-fake-device-for-media-stream".to_owned(), None);
        match Harness::start(vec![resolver, fake_devices]) {
            Ok(mut h) => {
                for (name, case) in cases {
                    if wanted(name) {
                        let result = case(&mut h);
                        report(name, result, &mut failed);
                    }
                }
                let root = h.root.clone();
                drop(h);
                let _ = fs::remove_dir_all(root);
            }
            Err(why) => report("engine_starts", Err(why), &mut failed),
        }
    }
    if wanted("argv_never_reaches_cef") {
        report(
            "argv_never_reaches_cef",
            argv_never_reaches_cef(),
            &mut failed,
        );
    }
    if wanted("unsandboxed_renderer_fails_closed") {
        report(
            "unsandboxed_renderer_fails_closed",
            unsandboxed_renderer_fails_closed(),
            &mut failed,
        );
    }
    if wanted("idle_makes_no_network_request") {
        let seconds = std::env::var("BERILO_IDLE_SECONDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(60);
        let result = Command::new(helper())
            .env("BERILO_HARNESS_IDLE_CHILD", seconds.to_string())
            .status()
            .map_err(|e| e.to_string())
            .and_then(|s| {
                if s.success() {
                    Ok(())
                } else {
                    Err("idle traffic seen".to_owned())
                }
            });
        report("idle_makes_no_network_request", result, &mut failed);
    }
    if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        println!("failed: {failed:?}");
        ExitCode::FAILURE
    }
}
