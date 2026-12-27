//! The Actualizaciones page: the pending updates in three groups, the reboot notice, the Arch
//! news since the last upgrade, «Actualizar todo» and «Comprobar».

use std::{
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use celestina_app::{
    controls::{button, button_with_icon, ButtonKind},
    AppCx, TickCx, UiEvent, View, ViewCx,
};
use celestina_app_pieces::{chip, Tone};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Align, Key};
use celestina_updates::{
    checkupdates_outcome, flatpak_outcome, paru_outcome, Origin, Outcome, Package, Snapshot,
};
use malaquita_core::{
    history,
    install::HelperState,
    news::{self, NewsItem},
    run::curl::{self, Fetch},
};

use crate::{
    copy, exec,
    jobs::{names_of, Job},
    section::{Load, PageRequest, SectionMessage, SectionView},
    source::Env,
    widgets::{blank, column, helper_hint, id_of, note, plate, style, Scroller},
};

/// Repository rows shown before «Mostrar las N restantes».
const FIRST_ROWS: usize = 8;
/// Most news items shown.
const MAX_NEWS: usize = 3;
const NEWS_URL: &str = "https://archlinux.org/feeds/news/";
const PACMAN_LOG: &str = "/var/log/pacman.log";
/// How much of `pacman.log` is read for the last upgrade: its tail.
const LOG_TAIL: u64 = 8 * 1024 * 1024;
const CHECK_TIMEOUT: Duration = Duration::from_secs(120);
const OUTPUT_CAP: u64 = 4 * 1024 * 1024;
const NEWS_FRESH: Duration = Duration::from_secs(3600);

/// What one check read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdatesRead {
    pub snapshot: Snapshot,
    /// The Arch news published after the last upgrade, newest first.
    pub news: Vec<NewsItem>,
    /// The feed could not be read.
    pub news_failed: bool,
}

/// A worker's answer.
#[derive(Debug)]
pub enum Msg {
    Read(UpdatesRead),
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn run_tool(program: &str, args: &[&str]) -> Option<exec::Capture> {
    let path = exec::which(program)?;
    let nice = exec::which("nice");
    match nice {
        Some(nice) => {
            let mut all = vec!["-n", "19", path.to_str()?];
            all.extend_from_slice(args);
            exec::capture(&nice, &all, CHECK_TIMEOUT, OUTPUT_CAP).ok()
        }
        None => exec::capture(&path, args, CHECK_TIMEOUT, OUTPUT_CAP).ok(),
    }
}

/// Reads the real machine; blocks. `cache` is where the news feed is kept.
pub fn read_system(cache: Option<&Path>) -> UpdatesRead {
    let repo = run_tool("checkupdates", &[]).map_or(Outcome::Failed, |got| {
        checkupdates_outcome(got.exit, &got.stdout)
    });
    let aur = exec::which("paru").map(|_| {
        run_tool("paru", &["-Qua"]).map_or(Outcome::Failed, |got| {
            paru_outcome(got.exit, &got.stdout, &got.stderr)
        })
    });
    let flatpak = exec::which("flatpak").map(|_| {
        run_tool(
            "flatpak",
            &[
                "remote-ls",
                "--updates",
                "--columns=application,arch,branch,version,name",
            ],
        )
        .map_or(Outcome::Failed, |got| {
            flatpak_outcome(got.exit, &got.stdout)
        })
    });
    let installed = run_tool(
        "flatpak",
        &["list", "--columns=application,arch,branch,version"],
    )
    .map(|got| got.stdout)
    .unwrap_or_default();
    let snapshot = Snapshot::merged(
        repo,
        aur,
        flatpak,
        &installed,
        now_unix(),
        &Snapshot::default(),
    );
    let (news, news_failed) = read_news(cache);
    UpdatesRead {
        snapshot,
        news,
        news_failed,
    }
}

fn read_news(cache: Option<&Path>) -> (Vec<NewsItem>, bool) {
    let dir = cache
        .map(|c| c.join("news"))
        .unwrap_or_else(|| std::env::temp_dir().join("malaquita-news"));
    let target = curl::cache_path(&dir, NEWS_URL);
    // The feed changes: a copy older than an hour is fetched again.
    let stale = std::fs::metadata(&target)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_none_or(|age| age > NEWS_FRESH);
    if stale {
        let _ = std::fs::remove_file(&target);
    }
    let Some(curl_path) = exec::which("curl") else {
        return (Vec::new(), true);
    };
    let fetched = curl::fetch(
        &curl_path,
        &Fetch {
            url: NEWS_URL,
            dest_dir: &dir,
            max_bytes: 1 << 20,
            max_secs: 15,
        },
    );
    let Ok(path) = fetched else {
        return (Vec::new(), true);
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return (Vec::new(), true);
    };
    let log = exec::read_tail(Path::new(PACMAN_LOG), LOG_TAIL).unwrap_or_default();
    let last = history::last_upgrade(&history::read(&log, 500));
    (news::since(&news::parse_rss(&text), last), false)
}

fn scroll_key() -> Key {
    Key::named("malaquita-updates-scroll")
}
pub fn all_key() -> Key {
    Key::named("malaquita-updates-all")
}
pub fn terminal_key() -> Key {
    Key::named("malaquita-updates-terminal")
}
pub fn check_key() -> Key {
    Key::named("malaquita-updates-check")
}
pub fn retry_key() -> Key {
    Key::named("malaquita-updates-retry")
}
pub fn group_key(origin: Origin) -> Key {
    Key::indexed("malaquita-updates-group", origin as u64)
}
fn more_key() -> Key {
    Key::named("malaquita-updates-more")
}
pub fn news_key(index: usize) -> Key {
    Key::indexed("malaquita-updates-news", index as u64)
}

/// The page.
pub struct Updates {
    env: Env,
    load: Load<UpdatesRead>,
    /// A check runs over data already shown.
    checking: bool,
    read_at: Option<Instant>,
    expanded: bool,
    helper: Option<HelperState>,
    requests: Vec<PageRequest>,
    scroller: Scroller,
}

/// The page of this section.
pub fn page(env: &Env) -> Box<dyn SectionView> {
    Box::new(Updates::new(env.clone()))
}

impl Updates {
    pub fn new(env: Env) -> Updates {
        Updates {
            env,
            load: Load::Idle,
            checking: false,
            read_at: None,
            expanded: false,
            helper: None,
            requests: Vec::new(),
            scroller: Scroller::default(),
        }
    }

    fn start(&mut self) {
        if self.load.ready().is_some() {
            self.checking = true;
        } else {
            self.load = Load::Loading;
        }
        let source = std::sync::Arc::clone(&self.env.source);
        if let Err(error) = self.env.workers.spawn(
            move || Msg::Read(source.updates()),
            |msg| crate::app::Message::Section(SectionMessage::Updates(msg)),
        ) {
            eprintln!("malaquita: no thread for the update check: {error}");
        }
    }

    /// What a check read.
    pub fn read(&mut self, read: UpdatesRead) {
        self.checking = false;
        self.read_at = Some(Instant::now());
        self.load = Load::Ready(read);
    }

    pub fn data(&self) -> Option<&UpdatesRead> {
        self.load.ready()
    }

    fn packages(&self, origin: Origin) -> Vec<&Package> {
        self.data().map_or_else(Vec::new, |read| {
            read.snapshot
                .packages
                .iter()
                .filter(|p| p.origin == origin)
                .collect()
        })
    }

    /// The system packages in this update that ask for a reboot.
    pub fn reboot_packages(&self) -> Vec<&Package> {
        self.packages(Origin::Repo)
            .into_iter()
            .filter(|p| news::needs_reboot(std::slice::from_ref(&p.name)))
            .collect()
    }

    fn blocked(&self) -> Option<&HelperState> {
        self.helper
            .as_ref()
            .filter(|state| **state != HelperState::Ready)
    }

    /// «Actualizar todo» as a job.
    pub fn update_all_job(&self) -> Job {
        let aur: Vec<String> = self
            .packages(Origin::Aur)
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let shown = names_of(&aur).unwrap_or_default();
        Job::update_all(
            shown,
            !self.packages(Origin::Flatpak).is_empty(),
            !self.reboot_packages().is_empty(),
        )
    }

    fn group_job(&self, origin: Origin) -> Job {
        match origin {
            Origin::Repo => Job::upgrade_system(!self.reboot_packages().is_empty()),
            Origin::Aur => {
                let names: Vec<String> = self
                    .packages(Origin::Aur)
                    .iter()
                    .map(|p| p.name.clone())
                    .collect();
                Job::update_aur(names_of(&names).unwrap_or_default())
            }
            Origin::Flatpak => Job::update_flatpak(),
        }
    }

    fn group_view(&self, origin: Origin, width: f32, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let packages = self.packages(origin);
        let inner = width - 2.0 * theme.metrics.plate_padding;
        let (title, button_label) = copy::updates::group(origin);
        let seed = id_of(title);
        let secondary = |role| style(theme.type_scale.row_secondary, Weight::Regular, false, role);
        let mut rows = Vec::new();
        let text = view::col(Key::indexed("malaquita-updates-head-text", seed))
            .grow()
            .min_width(0.0)
            .child(
                view::text(
                    Key::indexed("malaquita-updates-title", seed),
                    title,
                    style(
                        theme.type_scale.row_title,
                        Weight::Semibold,
                        false,
                        Role::TextHi,
                    ),
                )
                .elide(),
            )
            .child(
                view::text(
                    Key::indexed("malaquita-updates-count", seed),
                    &copy::updates::count(packages.len()),
                    secondary(Role::TextLo),
                )
                .elide(),
            );
        let mut head = view::row(Key::indexed("malaquita-updates-head", seed))
            .width(inner)
            .height(theme.metrics.large_row)
            .gap(theme.spacing.md)
            .padding_xy(theme.spacing.sm, 0.0)
            .align(Align::Center)
            .child(text);
        if !packages.is_empty() {
            let blocked = origin != Origin::Flatpak && self.blocked().is_some();
            head = head.child(button(
                group_key(origin),
                button_label,
                ButtonKind::Normal,
                !blocked,
                cx,
            ));
        }
        rows.push(head);
        if packages.is_empty() {
            rows.push(
                view::row(Key::indexed("malaquita-updates-empty", seed))
                    .height(theme.metrics.window_row)
                    .child(view::text(
                        Key::indexed("malaquita-updates-empty-text", seed),
                        copy::updates::NOTHING_HERE,
                        secondary(Role::TextFaint),
                    )),
            );
        } else {
            let mut ordered: Vec<&Package> = packages.clone();
            ordered.sort_by_key(|p| {
                (
                    !news::needs_reboot(std::slice::from_ref(&p.name)),
                    p.name.clone(),
                )
            });
            let limit = if origin == Origin::Repo && !self.expanded {
                FIRST_ROWS
            } else {
                ordered.len()
            };
            for (at, package) in ordered.iter().take(limit).enumerate() {
                rows.push(package_row(at, origin, package, inner, cx));
            }
            if ordered.len() > limit {
                rows.push(button(
                    more_key(),
                    &copy::updates::show_rest(ordered.len() - limit),
                    ButtonKind::Cancel,
                    true,
                    cx,
                ));
            }
        }
        plate(
            Key::indexed("malaquita-updates-card", seed),
            rows,
            width,
            cx,
        )
    }
}

fn package_row(at: usize, origin: Origin, package: &Package, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let seed = id_of(&format!("{origin:?}{at}{}", package.name));
    let reboot = origin == Origin::Repo && news::needs_reboot(std::slice::from_ref(&package.name));
    let name = style(
        theme.type_scale.row_title,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let version = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        true,
        Role::TextLo,
    );
    let mut row = view::row(Key::indexed("malaquita-updates-row", seed))
        .width(width)
        .height(theme.metrics.window_row)
        .gap(theme.spacing.md)
        .padding_xy(theme.spacing.sm, 0.0)
        .align(Align::Center)
        .child(
            view::text(
                Key::indexed("malaquita-updates-name", seed),
                &package.name,
                name,
            )
            .elide()
            .min_width(0.0),
        );
    if reboot {
        row = row.child(
            chip(
                Key::indexed("malaquita-updates-reboot", seed),
                copy::updates::ASKS_REBOOT,
                Tone::Warn,
                cx,
            )
            .shrink(0.0),
        );
    }
    let mut spacer = view::row(Key::indexed("malaquita-updates-spacer", seed)).grow();
    spacer.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    row.child(spacer).child(
        view::text(
            Key::indexed("malaquita-updates-versions", seed),
            &copy::updates::versions(&package.from, &package.to),
            version,
        )
        .elide()
        .min_width(0.0),
    )
}

impl SectionView for Updates {
    fn view(&self, area: (f32, f32), cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let read = match &self.load {
            Load::Idle | Load::Loading => {
                return blank(
                    "malaquita-updates-loading",
                    "view-refresh",
                    true,
                    copy::updates::CHECKING_TITLE,
                    copy::updates::CHECKING_TEXT,
                    None,
                    cx,
                )
            }
            Load::Failed => return self.failed_view(cx),
            Load::Ready(read) => read,
        };
        if read.snapshot.has_error() && read.snapshot.packages.is_empty() {
            return self.failed_view(cx);
        }
        let width = area.0;
        let total = read.snapshot.count();
        let mut content = column(Key::named("malaquita-updates-col"), width, theme);
        if let Some(state) = self.blocked() {
            content = content.children(helper_hint(state, width, cx));
        }
        // The top row: when it was checked, the check button and «Actualizar todo».
        let status = if self.checking {
            copy::updates::CHECKING_LINE.to_owned()
        } else {
            copy::updates::checked(self.read_at.map_or(0, |at| at.elapsed().as_secs() / 60))
        };
        let status = view::text(
            Key::named("malaquita-updates-status-text"),
            &status,
            style(
                theme.type_scale.row_secondary,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        )
        .elide()
        .grow()
        .min_width(0.0);
        let (key, glyph, words) = if self.blocked().is_some() {
            (terminal_key(), "terminal", copy::updates::IN_TERMINAL)
        } else {
            (all_key(), "arrow-down", copy::updates::ALL)
        };
        content = content.child(
            view::row(Key::named("malaquita-updates-bar"))
                .gap(theme.spacing.sm)
                .align(Align::Center)
                .child(status)
                .child(button_with_icon(
                    check_key(),
                    "view-refresh",
                    copy::updates::CHECK_NOW,
                    ButtonKind::Normal,
                    !self.checking,
                    cx,
                ))
                .child(button_with_icon(
                    key,
                    glyph,
                    words,
                    ButtonKind::Main,
                    total > 0,
                    cx,
                )),
        );
        if total == 0 && !read.snapshot.has_error() {
            content = content.child(blank(
                "malaquita-updates-uptodate",
                "check",
                false,
                copy::updates::UP_TO_DATE_TITLE,
                copy::updates::UP_TO_DATE_TEXT,
                None,
                cx,
            ));
        }
        let reboot = self.reboot_packages();
        if !reboot.is_empty() {
            let names: Vec<String> = reboot
                .iter()
                .map(|p| format!("{} {}", p.name, p.to))
                .collect();
            content = content.child(note(
                Key::named("malaquita-updates-reboot-note"),
                "rotate-cw",
                &copy::updates::reboot_notice(&names),
                width,
                cx,
            ));
        }
        if total > 0 {
            for (at, item) in read.news.iter().take(MAX_NEWS).enumerate() {
                let row = view::row(Key::indexed("malaquita-updates-news-row", at as u64))
                    .gap(theme.spacing.sm)
                    .align(Align::Center)
                    .child(
                        note(
                            Key::indexed("malaquita-updates-news-text", at as u64),
                            "info",
                            &copy::updates::news_line(&item.title),
                            width,
                            cx,
                        )
                        .shrink(1.0)
                        .min_width(0.0),
                    )
                    .child(
                        button(
                            news_key(at),
                            copy::updates::READ,
                            ButtonKind::Cancel,
                            true,
                            cx,
                        )
                        .shrink(0.0),
                    );
                content = content.child(row);
            }
            if read.news_failed {
                content = content.child(note(
                    Key::named("malaquita-updates-news-failed"),
                    "info",
                    copy::updates::NEWS_FAILED,
                    width,
                    cx,
                ));
            }
            for origin in [Origin::Repo, Origin::Aur, Origin::Flatpak] {
                content = content.child(self.group_view(origin, width, cx));
            }
            let split = read.snapshot.split();
            content = content.child(note(
                Key::named("malaquita-updates-note"),
                "info",
                &copy::updates::all_note(split.repo, split.flatpak, split.aur),
                width,
                cx,
            ));
        }
        self.scroller.view(scroll_key(), content, area.1)
    }

    fn event(&mut self, ev: &UiEvent, _cx: &mut AppCx<'_>) -> bool {
        match ev {
            UiEvent::Scroll(..) => self.scroller.event(ev),
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let key = *key;
                if key == check_key() || key == retry_key() {
                    if !self.checking {
                        self.start();
                    }
                    return true;
                }
                if key == all_key() {
                    self.requests.push(PageRequest::Run(self.update_all_job()));
                    return true;
                }
                if key == terminal_key() {
                    self.requests.push(PageRequest::TerminalUpdate);
                    return true;
                }
                if key == more_key() {
                    self.expanded = true;
                    return true;
                }
                for origin in [Origin::Repo, Origin::Aur, Origin::Flatpak] {
                    if key == group_key(origin) {
                        self.requests.push(PageRequest::Run(self.group_job(origin)));
                        return true;
                    }
                }
                let link = self.data().and_then(|read| {
                    read.news
                        .iter()
                        .take(MAX_NEWS)
                        .enumerate()
                        .find_map(|(at, item)| (key == news_key(at)).then(|| item.link.clone()))
                });
                match link {
                    Some(link) => {
                        self.requests.push(PageRequest::OpenUrl(link));
                        true
                    }
                    None => false,
                }
            }
            _ => false,
        }
    }

    fn message(&mut self, msg: SectionMessage, _cx: &mut AppCx<'_>) {
        if let SectionMessage::Updates(Msg::Read(read)) = msg {
            self.read(read);
        }
    }

    fn shown(&mut self) {
        if matches!(self.load, Load::Idle) {
            self.start();
        }
    }

    fn warm(&mut self) {
        self.shown();
    }

    fn invalidate(&mut self) {
        if !matches!(self.load, Load::Loading) && !self.checking {
            self.load = Load::Idle;
            self.expanded = false;
        }
    }

    fn set_helper(&mut self, state: &HelperState) {
        self.helper = Some(state.clone());
    }

    fn take_requests(&mut self) -> Vec<PageRequest> {
        std::mem::take(&mut self.requests)
    }

    fn badge(&self) -> u32 {
        self.data().map_or(0, |read| {
            u32::try_from(read.snapshot.count()).unwrap_or(u32::MAX)
        })
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroller.tick(scroll_key(), cx);
    }
}

impl Updates {
    fn failed_view(&self, cx: &ViewCx<'_>) -> View {
        let retry = button_with_icon(
            retry_key(),
            "rotate-cw",
            copy::updates::RETRY,
            ButtonKind::Normal,
            true,
            cx,
        );
        blank(
            "malaquita-updates-failed",
            "circle-alert",
            false,
            copy::updates::FAILED_TITLE,
            copy::updates::FAILED_TEXT,
            Some(retry),
            cx,
        )
    }
}
