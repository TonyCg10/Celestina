//! The Actualizaciones page: the pending updates in three groups, the reboot notice, the Arch
//! news since the last upgrade, «Actualizar todo» and «Comprobar».

use std::{
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use calisto_client::appimages::{AppimageItem, CheckResult, UpdateKind};
use calisto_client::{Action, Reason};
use celestina_app::{
    controls::{button, button_with_icon, ButtonKind},
    AppCx, TickCx, UiEvent, View, ViewCx,
};
use celestina_app_pieces::{chip, row as list_row, Cut, Lead, RowSpec, Tone};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Align, Justify, Key, Track};
use celestina_updates::{
    checkupdates_outcome, flatpak_outcome, paru_outcome, Origin, Outcome, Package, Snapshot,
};
use malaquita_core::{
    appimage::update_actions,
    history,
    install::HelperState,
    news::{self, NewsItem},
    run::curl::{self, Fetch},
};

use crate::{
    copy, exec,
    jobs::{names_of, Job, Step},
    section::{Load, PageRequest, SectionMessage, SectionView},
    source::Env,
    widgets::{blank, flat_column, helper_hint, id_of, note, plate, style, Scroller},
};
use celestina_app_kit::page;

/// Below this width the summary's actions go under its words.
const STACK_BELOW: f32 = 520.0;
/// A wrapping line of the summary card.
fn words_line(key: &'static str, text: &str, size: f32, weight: Weight, role: Role) -> View {
    view::text(Key::named(key), text, style(size, weight, false, role)).wrap()
}

/// The line between two parts of the summary card.
fn rule(part: u64) -> View {
    view::col(Key::indexed("malaquita-updates-rule", part))
        .height(1.0)
        .fill(Role::Divider)
}

/// Repository rows shown before «Mostrar las N restantes».
const FIRST_ROWS: usize = 8;
/// The most of a package row its name column takes.
const NAME_SHARE: f32 = 0.45;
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
    /// What `appimage_check` answered, or why it did not.
    Checked(
        Option<String>,
        Result<Result<Vec<CheckResult>, Reason>, String>,
    ),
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
pub fn system_retry_key() -> Key {
    Key::named("malaquita-updates-system-retry-button")
}
pub fn retry_key() -> Key {
    Key::named("malaquita-updates-retry")
}
pub fn group_key(origin: Origin) -> Key {
    Key::indexed("malaquita-updates-group", origin as u64)
}
pub fn appimage_key() -> Key {
    Key::named("malaquita-updates-appimage")
}
pub fn appimage_review_key(index: usize) -> Key {
    Key::indexed("malaquita-updates-appimage-review", index as u64)
}
pub fn appimage_retry_key(index: usize) -> Key {
    Key::indexed("malaquita-updates-appimage-retry", index as u64)
}
pub fn reboot_key() -> Key {
    Key::named("malaquita-updates-reboot-toggle")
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
    /// Whether the card lists every package that asks for a reboot.
    reboot_open: bool,
    helper: Option<HelperState>,
    requests: Vec<PageRequest>,
    scroller: Scroller,
    /// Calisto's items, read again when its areas change.
    apps: Vec<AppimageItem>,
    /// What the checks answered, one entry per app asked about.
    checked: Vec<CheckResult>,
    /// The last check of everything did not answer: it counts for every app without an entry.
    unanswered: bool,
    /// Calisto refused the last check: it is turned off there, not broken.
    refused: Option<Reason>,
}

/// The page of this section.
pub fn page(env: &Env) -> Box<dyn SectionView> {
    Box::new(Updates::new(env.clone()))
}

impl Updates {
    pub fn new(env: Env) -> Updates {
        let apps = crate::appimage::installed(&*env.calisto);
        Updates {
            apps,
            checked: Vec::new(),
            unanswered: false,
            refused: None,
            env,
            load: Load::Idle,
            checking: false,
            read_at: None,
            expanded: false,
            reboot_open: false,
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
        self.check_appimages(None);
    }

    fn check_appimages(&mut self, name: Option<String>) {
        let calisto = std::sync::Arc::clone(&self.env.calisto);
        if let Err(error) = self.env.workers.spawn(
            move || {
                let result = calisto
                    .appimage_check(name.as_deref())
                    .map_err(|e| calisto_client::copy::call_error(&e));
                Msg::Checked(name, result)
            },
            |msg| crate::app::Message::Section(SectionMessage::Updates(msg)),
        ) {
            eprintln!("malaquita: no thread for the AppImage check: {error}");
        }
    }

    /// What `appimage_check` answered for `name`, or for every app (`None`). The answer about
    /// one app says nothing about the others.
    pub fn checked(
        &mut self,
        name: Option<String>,
        result: Result<Result<Vec<CheckResult>, Reason>, String>,
    ) {
        if let Ok(Err(reason)) = &result {
            if name.is_none() || *reason == Reason::Disabled {
                self.refused = Some(reason.clone());
                return;
            }
        }
        self.refused = None;
        let answer = match result {
            Ok(Ok(results)) => Ok(results),
            Ok(Err(reason)) => Err(copy::appimage::refusal(&reason)),
            Err(error) => Err(error),
        };
        match name {
            None => {
                self.unanswered = answer.is_err();
                self.checked = answer.unwrap_or_default();
            }
            Some(name) => {
                let entry = match answer {
                    Ok(results) => results.into_iter().find(|r| r.name == name),
                    Err(error) => Some(CheckResult {
                        name: name.clone(),
                        available: None,
                        error: Some(error),
                    }),
                };
                self.checked.retain(|r| r.name != name);
                self.checked.push(entry.unwrap_or(CheckResult {
                    name,
                    available: None,
                    error: None,
                }));
            }
        }
    }

    /// Whether the check of `item` failed.
    fn check_error(&self, item: &AppimageItem) -> bool {
        match self.checked.iter().find(|r| r.name == item.key) {
            Some(result) => result.error.is_some(),
            None => {
                item.update.error.is_some()
                    || (self.unanswered && item.update.kind != UpdateKind::None)
            }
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

    /// The updates the `AppImage` group can run now.
    fn appimage_actions(&self) -> Vec<Action> {
        update_actions(&self.apps)
    }

    /// What is pending in all four groups.
    fn pending(&self) -> usize {
        self.data().map_or(0, |read| read.snapshot.count()) + self.appimage_actions().len()
    }

    /// «Actualizar todo» as a job.
    pub fn update_all_job(&self) -> Job {
        let aur: Vec<String> = self
            .packages(Origin::Aur)
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let shown = names_of(&aur).unwrap_or_default();
        let flatpak = !self.packages(Origin::Flatpak).is_empty();
        let mut job = Job::update_all(shown, flatpak, !self.reboot_packages().is_empty());
        // With only AppImages pending there is nothing to ask a password for.
        let system = self.data().is_some_and(|read| read.snapshot.count() > 0);
        if !system && !self.appimage_actions().is_empty() {
            job.steps.clear();
        }
        job.steps
            .extend(self.appimage_actions().into_iter().map(Step::Appimage));
        job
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
            rows.push(package_grid(
                origin,
                &ordered[..limit.min(ordered.len())],
                inner,
                cx,
            ));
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

    /// When it was checked and what there is, with the two actions.
    fn summary_head(&self, read: &UpdatesRead, total: usize, width: f32, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let title = if total == 0 && read.snapshot.has_error() {
            copy::updates::NOT_CHECKED.to_owned()
        } else {
            copy::updates::count(total)
        };
        let status = if self.checking {
            copy::updates::CHECKING_LINE.to_owned()
        } else {
            copy::updates::checked(self.read_at.map_or(0, |at| at.elapsed().as_secs() / 60))
        };
        let words = view::col(Key::named("malaquita-updates-status"))
            .child(words_line(
                "malaquita-updates-status-title",
                &title,
                theme.type_scale.title,
                Weight::Semibold,
                Role::TextHi,
            ))
            .child(words_line(
                "malaquita-updates-status-text",
                &status,
                theme.type_scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            ));
        // The terminal updates the system only: with just AppImages left it has nothing to do.
        let terminal = self.blocked().is_some() && read.snapshot.count() > 0;
        let (key, glyph, label) = if terminal {
            (terminal_key(), "terminal", copy::updates::IN_TERMINAL)
        } else {
            (all_key(), "arrow-down", copy::updates::ALL)
        };
        let actions = view::row(Key::named("malaquita-updates-actions"))
            .gap(theme.spacing.sm)
            .justify(Justify::End)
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
                label,
                ButtonKind::Main,
                total > 0,
                cx,
            ));
        if width < STACK_BELOW {
            view::col(Key::named("malaquita-updates-bar"))
                .width(width)
                .gap(theme.spacing.sm)
                .child(words)
                .child(actions)
        } else {
            view::row(Key::named("malaquita-updates-bar"))
                .width(width)
                .gap(theme.spacing.sm)
                .align(Align::Center)
                .child(words.grow().min_width(0.0))
                .child(actions)
        }
    }

    /// Which packages ask for a reboot: two names, or all of them once opened.
    fn reboot_block(&self, width: f32, cx: &ViewCx<'_>) -> Vec<View> {
        let theme = cx.theme;
        let reboot = self.reboot_packages();
        if reboot.is_empty() {
            return Vec::new();
        }
        let names: Vec<&str> = reboot.iter().map(|p| p.name.as_str()).collect();
        let words = view::col(Key::named("malaquita-updates-reboot-words"))
            .grow()
            .min_width(0.0)
            .child(words_line(
                "malaquita-updates-reboot-title",
                &copy::updates::reboot_title(names.len()),
                theme.type_scale.row_title,
                Weight::Semibold,
                Role::TextHi,
            ))
            .child(words_line(
                "malaquita-updates-reboot-names",
                &copy::updates::reboot_names(&names),
                theme.type_scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            ));
        let mut head = view::row(Key::named("malaquita-updates-reboot"))
            .width(width)
            .gap(theme.spacing.sm)
            .align(Align::Center)
            .child(words);
        // Two names are already all of them.
        if reboot.len() > 2 {
            let label = if self.reboot_open {
                copy::updates::REBOOT_HIDE
            } else {
                copy::updates::REBOOT_SHOW
            };
            head =
                head.child(button(reboot_key(), label, ButtonKind::Normal, true, cx).shrink(0.0));
        }
        let mut block = vec![rule(0), head];
        if self.reboot_open && reboot.len() > 2 {
            let all: Vec<String> = reboot
                .iter()
                .map(|p| format!("{} {}", p.name, p.to))
                .collect();
            block.push(note(
                Key::named("malaquita-updates-reboot-note"),
                "rotate-cw",
                &all.join(" · "),
                width,
                cx,
            ));
        }
        block
    }

    fn appimage_view(&self, width: f32, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let inner = width - 2.0 * theme.metrics.plate_padding;
        let actions = self.appimage_actions().len();
        let head_line = if self.unanswered || self.refused.is_some() {
            copy::updates::NOT_CHECKED.to_owned()
        } else {
            copy::updates::count(actions)
        };
        let mut head = vec![list_row(
            Key::named("malaquita-updates-appimage-head"),
            RowSpec {
                lead: Lead::None,
                title: copy::updates::APPIMAGE,
                detail: Some(&head_line),
                detail_cut: Cut::End,
                selected: false,
                enabled: true,
                trailing: Vec::new(),
            },
            cx,
        )];
        if actions > 0 {
            head.push(
                view::row(Key::named("malaquita-updates-appimage-actions"))
                    .justify(Justify::End)
                    .child(button(
                        appimage_key(),
                        copy::updates::APPIMAGE_UPDATE,
                        ButtonKind::Normal,
                        true,
                        cx,
                    )),
            );
        }
        let mut rows = head;
        if let Some(reason) = &self.refused {
            let why = match reason {
                Reason::Disabled => copy::updates::CHECK_OFF.to_owned(),
                other => copy::appimage::refusal(other),
            };
            rows.push(note(
                Key::named("malaquita-updates-appimage-refused"),
                "info",
                &why,
                inner,
                cx,
            ));
        }
        for (at, item) in self.apps.iter().enumerate() {
            let host = item.update.r#where.as_deref();
            let mut trailing = Vec::new();
            let line = if item.review.is_some() {
                trailing.push(
                    button(
                        appimage_review_key(at),
                        copy::appimage::REVIEW,
                        ButtonKind::Main,
                        true,
                        cx,
                    )
                    .shrink(0.0),
                );
                format!(
                    "{} {}",
                    copy::appimage::REVIEW_NEEDED,
                    copy::updates::REVIEW_LINE
                )
            } else if let Some(to) = &item.update.available {
                copy::updates::available(item.version.as_deref(), to, host)
            } else if self.check_error(item) {
                trailing.push(
                    button(
                        appimage_retry_key(at),
                        copy::updates::RETRY,
                        ButtonKind::Normal,
                        true,
                        cx,
                    )
                    .shrink(0.0),
                );
                copy::updates::check_failed(host)
            } else if let Some(failure) = &item.last_failure {
                copy::appimage::past_refusal(&failure.reason, self.env.calisto.x11_support())
            } else {
                let state = if item.update.kind == UpdateKind::None {
                    copy::updates::NOT_BY_ITSELF
                } else {
                    copy::updates::CURRENT
                };
                match &item.version {
                    Some(version) => format!("{state} · {version}"),
                    None => state.to_owned(),
                }
            };
            rows.push(list_row(
                Key::indexed("malaquita-updates-appimage-row", at as u64),
                RowSpec {
                    lead: Lead::None,
                    title: &item.name,
                    detail: Some(&line),
                    detail_cut: Cut::Wrap,
                    selected: false,
                    enabled: true,
                    trailing,
                },
                cx,
            ));
        }
        plate(
            Key::named("malaquita-updates-appimage-card"),
            rows,
            inner + 2.0 * theme.metrics.plate_padding,
            cx,
        )
    }
}

/// One group's packages: name, reboot badge and versions in columns, so the badges line up.
fn package_grid(origin: Origin, packages: &[&Package], width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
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
    let mut grid = view::grid(Key::indexed(
        "malaquita-updates-grid",
        id_of(&format!("{origin:?}")),
    ))
    .width(width)
    .padding_xy(theme.spacing.sm, 0.0)
    .columns(&[Track::Auto, Track::Auto, Track::Share(1.0)]);
    grid.style.gap.width = taffy::LengthPercentage::length(theme.spacing.md);
    for (at, package) in packages.iter().enumerate() {
        let seed = id_of(&format!("{origin:?}{at}{}", package.name));
        let cell = |part: &'static str| {
            view::row(Key::indexed(part, seed))
                .height(theme.metrics.window_row)
                .min_width(0.0)
                .align(Align::Center)
        };
        // A long name is cut before it takes the versions' room.
        let mut named = cell("malaquita-updates-row");
        named.style.max_size.width = taffy::LengthPercentageAuto::length(width * NAME_SHARE);
        grid = grid.child(
            named.child(
                view::text(
                    Key::indexed("malaquita-updates-name", seed),
                    &package.name,
                    name,
                )
                .elide()
                .min_width(0.0),
            ),
        );
        let mut mark = cell("malaquita-updates-mark");
        if origin == Origin::Repo && news::needs_reboot(std::slice::from_ref(&package.name)) {
            mark = mark.child(
                chip(
                    Key::indexed("malaquita-updates-reboot", seed),
                    copy::updates::ASKS_REBOOT,
                    Tone::Warn,
                    cx,
                )
                .shrink(0.0),
            );
        }
        grid = grid.child(mark).child(
            cell("malaquita-updates-end").justify(Justify::End).child(
                view::text(
                    Key::indexed("malaquita-updates-versions", seed),
                    &copy::updates::versions(&package.from, &package.to),
                    version,
                )
                .elide()
                .min_width(0.0),
            ),
        );
    }
    grid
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
        if read.snapshot.has_error() && read.snapshot.packages.is_empty() && self.apps.is_empty() {
            return self.failed_view(cx);
        }
        let width = area.0;
        let total = self.pending();
        let mut content = flat_column(Key::named("malaquita-updates-col"), width, theme);
        if let Some(state) = self.blocked() {
            content = content.children(helper_hint(state, width, cx));
        }
        // One card on top: the state, its actions and everything said about the update.
        let inner = width - 2.0 * theme.spacing.lg;
        let mut summary = vec![self.summary_head(read, total, inner, cx)];
        summary.extend(self.reboot_block(inner, cx));
        // The other groups' failed check is said even with AppImages to list.
        if read.snapshot.has_error() && read.snapshot.packages.is_empty() {
            summary.push(note(
                Key::named("malaquita-updates-system-failed"),
                "circle-alert",
                copy::updates::FAILED_TEXT,
                inner,
                cx,
            ));
            summary.push(
                view::row(Key::named("malaquita-updates-system-retry"))
                    .justify(Justify::End)
                    .child(button(
                        system_retry_key(),
                        copy::updates::RETRY,
                        ButtonKind::Normal,
                        !self.checking,
                        cx,
                    )),
            );
        }
        let attention = self
            .apps
            .iter()
            .any(|a| a.review.is_some() || self.check_error(a))
            || (self.refused.is_some() && !self.apps.is_empty());
        if let Some(why) = crate::appimage::unavailable(&*self.env.calisto) {
            summary.push(note(
                Key::named("malaquita-updates-calisto"),
                "circle-alert",
                why,
                inner,
                cx,
            ));
            summary.push(
                view::row(Key::named("malaquita-updates-calisto-actions"))
                    .justify(Justify::End)
                    .child(button(
                        retry_key(),
                        copy::updates::RETRY,
                        ButtonKind::Normal,
                        true,
                        cx,
                    )),
            );
        }
        if total > 0 || attention {
            for (at, item) in read.news.iter().take(MAX_NEWS).enumerate() {
                let row = view::row(Key::indexed("malaquita-updates-news-row", at as u64))
                    .gap(theme.spacing.sm)
                    .align(Align::Center)
                    .child(
                        note(
                            Key::indexed("malaquita-updates-news-text", at as u64),
                            "info",
                            &copy::updates::news_line(&item.title),
                            inner,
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
                summary.push(row);
            }
            if read.news_failed {
                summary.push(note(
                    Key::named("malaquita-updates-news-failed"),
                    "info",
                    copy::updates::NEWS_FAILED,
                    inner,
                    cx,
                ));
            }
            let split = read.snapshot.split();
            let mut lines = vec![copy::updates::all_note(
                split.repo,
                split.flatpak,
                split.aur,
            )];
            if !self.apps.is_empty() {
                lines.push(copy::updates::APPIMAGE_NOTE.to_owned());
            }
            summary.push(rule(1));
            for (at, line) in lines.iter().enumerate() {
                summary.push(note(
                    Key::indexed("malaquita-updates-note", at as u64),
                    "info",
                    line,
                    inner,
                    cx,
                ));
            }
        }
        content = content.child(
            plate(Key::named("malaquita-updates-summary"), summary, width, cx)
                .gap(theme.spacing.md)
                .padding_xy(theme.spacing.lg, theme.spacing.lg),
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
        if total > 0 || attention {
            // The source cards and the AppImages' one share the page's columns.
            let apps = usize::from(!self.apps.is_empty());
            let each = page::column_width(width, 3 + apps);
            let mut cards: Vec<(View, usize)> = [Origin::Repo, Origin::Aur, Origin::Flatpak]
                .map(|origin| {
                    let rows = read
                        .snapshot
                        .packages
                        .iter()
                        .filter(|p| p.origin == origin)
                        .count();
                    // Only the repositories' card folds its rows away.
                    let shown = if origin == Origin::Repo && !self.expanded {
                        rows.min(FIRST_ROWS)
                    } else {
                        rows
                    };
                    (self.group_view(origin, each, cx), 1 + shown)
                })
                .into();
            if apps == 1 {
                let weight = 1 + self.apps.len();
                cards.push((self.appimage_view(each, cx), weight));
            }
            content = content.child(page::cards("malaquita-updates", width, cards));
        }
        self.scroller.view(scroll_key(), content, area.1)
    }

    fn event(&mut self, ev: &UiEvent, _cx: &mut AppCx<'_>) -> bool {
        match ev {
            UiEvent::Scroll(..) => self.scroller.event(ev),
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let key = *key;
                if key == check_key() || key == retry_key() || key == system_retry_key() {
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
                if key == appimage_key() {
                    let job = Job::appimage_updates(self.appimage_actions());
                    self.requests.push(PageRequest::Run(job));
                    return true;
                }
                for (at, item) in self.apps.iter().enumerate() {
                    if key == appimage_review_key(at) {
                        self.requests
                            .push(PageRequest::OpenProfile(item.profile.clone()));
                        return true;
                    }
                    if key == appimage_retry_key(at) {
                        let name = item.key.clone();
                        self.check_appimages(Some(name));
                        return true;
                    }
                }
                if key == reboot_key() {
                    self.reboot_open = !self.reboot_open;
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
        match msg {
            SectionMessage::Updates(Msg::Read(read)) => self.read(read),
            SectionMessage::Updates(Msg::Checked(name, result)) => self.checked(name, result),
            _ => {}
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

    fn calisto_changed(&mut self) {
        self.apps = crate::appimage::installed(&*self.env.calisto);
        // A check that found nobody is asked again once Calisto is back.
        if self.unanswered && crate::appimage::ready(&*self.env.calisto) {
            self.unanswered = false;
            self.check_appimages(None);
        }
    }

    fn invalidate(&mut self) {
        self.calisto_changed();
        if !matches!(self.load, Load::Loading) && !self.checking {
            self.load = Load::Idle;
            self.expanded = false;
            self.reboot_open = false;
        }
    }

    fn set_helper(&mut self, state: &HelperState) {
        self.helper = Some(state.clone());
    }

    fn take_requests(&mut self) -> Vec<PageRequest> {
        std::mem::take(&mut self.requests)
    }

    fn badge(&self) -> u32 {
        u32::try_from(self.pending()).unwrap_or(u32::MAX)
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
