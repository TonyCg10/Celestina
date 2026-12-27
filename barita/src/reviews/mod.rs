//! AUR: the reviews that wait for the person (each opens a sheet to approve or reject it) above the
//! packages the person approved, and when (the preview's table of approvals).

mod sheet;

#[cfg(test)]
mod tests;

use std::{path::PathBuf, sync::Arc};

use calisto_client::{
    Action, ActionKind, Area, AreaState, CallError, Link, PendingReview, Reason, ResultStatus,
    ReviewItem, ReviewState, Source, WarningSeverity, NEEDS_NEWER,
};
use celestina_app::{
    table::{Align, Column, HeadKeys, Width},
    AppCx, Notice, NoticeAction, NoticeKind, TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::Role;
use celestina_ui::{view, Key};

use sheet::{Facts, Sheet, Standing};

use crate::{
    app::{Message, Section},
    clock::parse_iso,
    copy,
    source::{self, Acted, Env},
    widgets::{
        cell_key, id_of, label, line, note, page_area, plate, row_key, table_row, table_row_height,
        tag, text_cell, view_cell, Grid, GridEvent, GridSpec, Line, Measured, Scroller, Tone,
    },
};

/// `UiEvent::NoticeAction` id of «Deshacer» on this page's notices.
pub const UNDO: u32 = 7;
const PENDING_ROW: &str = "barita-pending";

const PREFIX: &str = "barita-reviews";

fn page_key() -> Key {
    Key::named("barita-reviews-scroll")
}

fn above_key() -> Key {
    Key::named("barita-reviews-pending")
}

fn below_key() -> Key {
    Key::named("barita-reviews-notes")
}
/// The preview's row: two lines tall. Token candidate: none names it.
const ROW: f32 = 46.0;
/// The rows the table keeps in sight before the page itself scrolls.
const LEAST_ROWS: usize = 3;

const COLUMNS: [Column; 5] = [
    Column {
        id: 0,
        title: copy::reviews::PACKAGE,
        width: Width::Flex(110.0),
        align: Align::Start,
        sortable: false,
    },
    Column {
        id: 1,
        title: copy::reviews::INSTALLED,
        width: Width::Flex(80.0),
        align: Align::Start,
        sortable: false,
    },
    Column {
        id: 2,
        title: copy::reviews::APPROVED,
        width: Width::Flex(130.0),
        align: Align::Start,
        sortable: false,
    },
    Column {
        id: 3,
        title: copy::reviews::STATE,
        width: Width::Fixed(150.0),
        align: Align::Start,
        sortable: false,
    },
    Column {
        id: 4,
        title: copy::reviews::ACCEPTED,
        width: Width::Flex(110.0),
        align: Align::Start,
        sortable: false,
    },
];

/// How a call is made.
#[derive(Clone, Debug)]
enum Run {
    Act(Vec<Action>),
    Undo(String),
}

/// A call on its way to a worker.
pub struct Job {
    source: Arc<dyn Source>,
    tag: u64,
    run: Run,
}

impl Job {
    /// Asks Calisto. Blocks until it answers: a worker's.
    pub fn run(self) -> Acted {
        let result = match &self.run {
            Run::Act(actions) => self.source.act(actions, false),
            Run::Undo(id) => self.source.undo(id),
        };
        Acted {
            section: Section::Reviews,
            tag: self.tag,
            result,
        }
    }
}

/// The call in flight: the sheet waits for it before it takes another.
#[derive(Debug)]
struct Inflight {
    tag: u64,
    /// The package and what the notice says when it worked; `None` for an undo.
    said: Option<(String, String)>,
}

/// What a worker's answer asks the window to tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Said { text: String, undoable: bool },
    Failed(String),
    Quiet,
}

/// What an event did.
pub struct Handled {
    pub taken: bool,
    pub job: Option<Job>,
    /// The folder of the package to hand to the system's opener.
    pub folder: Option<PathBuf>,
    /// The typed-name field must be emptied (the sheet opened, closed or reloaded).
    pub clear_field: bool,
}

impl Handled {
    const IGNORED: Handled = Handled {
        taken: false,
        job: None,
        folder: None,
        clear_field: false,
    };
    const TAKEN: Handled = Handled {
        taken: true,
        job: None,
        folder: None,
        clear_field: false,
    };
}

#[derive(Debug)]
pub struct Reviews {
    grid: Grid,
    sheet: Option<Sheet>,
    scroll: Scroller,
    /// The list page scrolls when the window is too short for the table and what surrounds it.
    page: Scroller,
    above: Measured,
    below: Measured,
    /// The height the sheet's foot had at the last layout.
    foot: Measured,
    inflight: Option<Inflight>,
    undo_id: Option<String>,
    next_tag: u64,
}

/// Hands `dir` to the system's opener (the file manager); a thread waits for it so no zombie is
/// left. No shell: the path is one argument.
pub fn open_folder(dir: &std::path::Path) -> Result<(), String> {
    if !dir.is_absolute() || dir.to_str().is_none_or(|d| d.chars().any(char::is_control)) {
        return Err("not an absolute path".to_owned());
    }
    if !dir.is_dir() {
        return Err("not a folder".to_owned());
    }
    let mut child = std::process::Command::new("xdg-open")
        .arg(dir)
        .spawn()
        .map_err(|error| format!("xdg-open: {error}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

impl Default for Reviews {
    fn default() -> Reviews {
        Reviews::new()
    }
}

impl Reviews {
    pub fn new() -> Reviews {
        Reviews {
            grid: Grid::new(None),
            sheet: None,
            scroll: Scroller::default(),
            page: Scroller::default(),
            above: Measured::default(),
            below: Measured::default(),
            foot: Measured::default(),
            inflight: None,
            undo_id: None,
            next_tag: 0,
        }
    }

    /// Opens the sheet of `base`; a review not there yet is picked up when it arrives.
    pub fn open_pkg(&mut self, base: String) {
        self.sheet = Some(Sheet::new(base));
        self.scroll = Scroller::default();
    }

    /// Empties the typed-name field.
    pub fn clear_field(cx: &mut AppCx<'_>) {
        cx.set_field_text(sheet::TYPED, "");
    }

    /// The sheet shown, if any.
    pub fn sheet_of(&self) -> Option<&str> {
        self.sheet.as_ref().map(|sheet| sheet.pkgbase.as_str())
    }

    /// How many reviews wait for the person.
    pub fn waiting(env: &Env) -> u32 {
        let area = env.source.area(Area::AurPending);
        if area.state != AreaState::Ready {
            return 0;
        }
        u32::try_from(source::pending_reviews(&area).len()).unwrap_or(u32::MAX)
    }

    fn facts(&self, env: &Env) -> Facts {
        let actions = env.source.actions();
        Facts {
            can_approve: actions.contains(&ActionKind::AurApprove),
            can_reject: actions.contains(&ActionKind::AurReject),
            busy: self.inflight.is_some(),
            read_only: env.source.link() == Link::ReadOnly,
        }
    }

    fn start(&mut self, env: &Env, run: Run, said: Option<(String, String)>) -> Job {
        self.next_tag += 1;
        self.inflight = Some(Inflight {
            tag: self.next_tag,
            said,
        });
        Job {
            source: Arc::clone(&env.source),
            tag: self.next_tag,
            run,
        }
    }

    /// What an event does to the page: the state it changes and the call it starts.
    pub fn handle(&mut self, ev: &UiEvent, env: &Env, typed: Option<&str>) -> Handled {
        if let UiEvent::NoticeAction(id) = ev {
            if *id != UNDO {
                return Handled::IGNORED;
            }
            let free = self.inflight.is_none() && env.source.link() == Link::Ready;
            let job = if free {
                self.undo_id
                    .take()
                    .map(|id| self.start(env, Run::Undo(id), None))
            } else {
                None
            };
            return Handled {
                taken: true,
                job,
                ..Handled::IGNORED
            };
        }
        if self.sheet.is_none() {
            if matches!(ev, UiEvent::Scroll(key, ..) if *key == page_key()) {
                return Handled {
                    taken: self.page.event(ev),
                    ..Handled::IGNORED
                };
            }
            let (UiEvent::Click(key) | UiEvent::Activate(key)) = ev else {
                return Handled::IGNORED;
            };
            let area = env.source.area(Area::AurPending);
            let hit = source::pending_reviews(&area)
                .into_iter()
                .find(|r| row_key(PENDING_ROW, id_of(&r.pkgbase)) == *key)
                .map(|r| r.pkgbase.clone());
            return match hit {
                Some(base) => {
                    self.open_pkg(base);
                    Handled {
                        taken: true,
                        clear_field: true,
                        ..Handled::IGNORED
                    }
                }
                None => Handled::IGNORED,
            };
        }
        let facts = self.facts(env);
        let Some(sheet) = self.sheet.as_mut() else {
            return Handled::IGNORED;
        };
        match ev {
            UiEvent::FieldChanged(id) if *id == sheet::TYPED => {
                if let Some(text) = typed {
                    text.clone_into(&mut sheet.typed);
                }
                Handled::TAKEN
            }
            UiEvent::Scroll(..) => Handled {
                taken: self.scroll.event(ev),
                ..Handled::IGNORED
            },
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let standing = sheet.standing(env);
                let key = *key;
                if key == sheet::back_key() {
                    self.sheet = None;
                    return Handled {
                        taken: true,
                        clear_field: true,
                        ..Handled::IGNORED
                    };
                }
                if key == sheet::reload_key() {
                    if matches!(standing, Standing::Changed(_)) && !facts.busy {
                        sheet.reload();
                        return Handled {
                            taken: true,
                            clear_field: true,
                            ..Handled::IGNORED
                        };
                    }
                    return Handled::TAKEN;
                }
                if key == sheet::pkgbuild_key() {
                    return match standing.review() {
                        Some(review) => Handled {
                            taken: true,
                            folder: Some(PathBuf::from(&review.dir)),
                            ..Handled::IGNORED
                        },
                        None => Handled::TAKEN,
                    };
                }
                let Standing::Open(review) = standing else {
                    return Handled::TAKEN;
                };
                if facts.busy {
                    return Handled::TAKEN;
                }
                let pkgbase = review.pkgbase.clone();
                if key == sheet::approve_key()
                    && facts.can_approve
                    && sheet::approvable(&review, &sheet.typed)
                {
                    let typed = review.is_serious().then_some(sheet.typed.as_str());
                    let action = review.approve_action(typed);
                    let said = copy::reviews::approved(&pkgbase);
                    return Handled {
                        taken: true,
                        job: Some(self.start(env, Run::Act(vec![action]), Some((pkgbase, said)))),
                        ..Handled::IGNORED
                    };
                }
                if key == sheet::reject_key() && facts.can_reject {
                    let action = review.reject_action();
                    let said = copy::reviews::rejected(&pkgbase);
                    return Handled {
                        taken: true,
                        job: Some(self.start(env, Run::Act(vec![action]), Some((pkgbase, said)))),
                        ..Handled::IGNORED
                    };
                }
                Handled::TAKEN
            }
            _ => Handled::IGNORED,
        }
    }

    /// What a worker's answer means: it closes the sheet when the review is settled, keeps the undo
    /// and says what happened.
    pub fn settle(&mut self, acted: Acted) -> Outcome {
        let Some(inflight) = self.inflight.take_if(|call| call.tag == acted.tag) else {
            return Outcome::Quiet;
        };
        let undo = inflight.said.is_none();
        let result = match acted.result {
            Ok(result) => result,
            Err(error) => return Outcome::Failed(calisto_client::copy::call_error(&error)),
        };
        match result.status {
            ResultStatus::Applied => {
                self.undo_id = if undo { None } else { result.undo_id.clone() };
                if !undo {
                    self.sheet = None;
                }
                Outcome::Said {
                    text: inflight
                        .said
                        .map_or_else(|| copy::drift::UNDONE.to_owned(), |(_, text)| text),
                    undoable: self.undo_id.is_some(),
                }
            }
            ResultStatus::Already => Outcome::Quiet,
            status => {
                if result.reason == Some(Reason::Changed) {
                    if let Some(sheet) = &self.sheet {
                        sheet.mark_changed();
                    }
                }
                Outcome::Failed(
                    calisto_client::copy::reason(&status, result.reason.as_ref()).to_owned(),
                )
            }
        }
    }

    /// A worker that ran a call of this page answered.
    pub fn acted(&mut self, acted: Acted, cx: &mut AppCx<'_>) {
        let closed = self.sheet.is_some();
        let outcome = self.settle(acted);
        if closed && self.sheet.is_none() {
            Self::clear_field(cx);
        }
        match outcome {
            Outcome::Said { text, undoable } => {
                let notice = Notice {
                    icon: "check",
                    text,
                    kind: NoticeKind::Info,
                };
                if undoable {
                    cx.show_notice_with_action(
                        notice,
                        NoticeAction {
                            label: copy::drift::UNDO.to_owned(),
                            id: UNDO,
                        },
                    );
                } else {
                    cx.show_notice(notice);
                }
            }
            Outcome::Failed(text) => cx.show_notice(Notice {
                icon: "circle-alert",
                text,
                kind: NoticeKind::Error,
            }),
            Outcome::Quiet => {}
        }
    }

    /// The folder opener answered.
    pub fn folder_opened(result: Result<(), String>, cx: &mut AppCx<'_>) {
        if let Err(error) = result {
            eprintln!("barita: {error}");
            cx.show_notice(Notice {
                icon: "circle-alert",
                text: copy::reviews::FOLDER_FAILED.to_owned(),
                kind: NoticeKind::Error,
            });
        }
    }

    fn spec() -> GridSpec<'static> {
        GridSpec {
            list_key: Key::named("barita-reviews-list"),
            head: HeadKeys {
                row: Key::named("barita-reviews-head"),
                header: "barita-reviews-header",
                cell: "barita-reviews-head-cell",
            },
            columns: &COLUMNS,
            row_height: ROW,
            panel: Key::named("barita-reviews-panel"),
        }
    }

    /// How many packages have no approval of their installed version.
    pub fn pending(env: &Env) -> u32 {
        let area = env.source.area(Area::Reviews);
        source::reviews(&area)
            .iter()
            .filter(|item| item.state != ReviewState::Approved)
            .count() as u32
    }

    pub fn status(env: &Env) -> Option<String> {
        let area = env.source.area(Area::Reviews);
        let count = source::reviews(&area).len() as u32;
        let waiting = Self::waiting(env);
        Some(if waiting > 0 {
            copy::status::reviews_waiting(count, waiting)
        } else {
            copy::status::reviews(count, Self::pending(env))
        })
    }

    pub fn event(&mut self, ev: &UiEvent, env: &Env, cx: &mut AppCx<'_>) -> bool {
        let typed = match ev {
            UiEvent::FieldChanged(id) if *id == sheet::TYPED => {
                cx.field_text(sheet::TYPED).map(str::to_owned)
            }
            _ => None,
        };
        let handled = self.handle(ev, env, typed.as_deref());
        if handled.clear_field {
            Self::clear_field(cx);
        }
        if let Some(job) = handled.job {
            let started = env.workers.spawn(move || job.run(), Message::Acted);
            if !matches!(started, Ok(true)) {
                self.inflight = None;
                cx.show_notice(Notice {
                    icon: "circle-alert",
                    text: calisto_client::copy::call_error(&CallError::Dropped),
                    kind: NoticeKind::Error,
                });
            }
        }
        if let Some(dir) = handled.folder {
            let started = env
                .workers
                .spawn(move || open_folder(&dir), Message::Folder);
            if !matches!(started, Ok(true)) {
                Self::folder_opened(Err("no worker".to_owned()), cx);
            }
        }
        if handled.taken || self.sheet.is_some() {
            return handled.taken;
        }
        let count = source::reviews(&env.source.area(Area::Reviews)).len();
        self.grid.event(ev, &Self::spec(), count) != GridEvent::No
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        if self.sheet.is_some() {
            self.scroll.tick(sheet::scroll_key(), cx);
            self.foot.take(sheet::foot_key(), cx);
        } else {
            self.page.tick(page_key(), cx);
            self.above.take(above_key(), cx);
            self.below.take(below_key(), cx);
            self.grid.tick(Self::spec().list_key, cx);
        }
    }

    /// The group of reviews that wait for the person; `None` when Calisto has none to show (no
    /// review, or a service that does not speak protocol 4).
    fn pending_group(&self, env: &Env, width: f32, cx: &ViewCx<'_>) -> Option<Vec<View>> {
        let inner = width - 2.0 * cx.theme.metrics.plate_padding;
        let area = env.source.area(Area::AurPending);
        let rows: Vec<View> = match area.state {
            AreaState::Ready => {
                let mut items = source::pending_reviews(&area);
                items.sort_by(|a, b| a.created.cmp(&b.created).then(a.pkgbase.cmp(&b.pkgbase)));
                items
                    .into_iter()
                    .map(|review| pending_row(review, inner, cx))
                    .collect()
            }
            AreaState::Unavailable if area.reason.as_deref().is_some_and(|r| r != NEEDS_NEWER) => {
                vec![line(
                    "barita-pending-stopped",
                    Line {
                        id: 0,
                        icon: "circle-alert",
                        badge: None,
                        tone: Tone::Warn,
                        title: copy::reviews::STOPPED_TITLE.to_owned(),
                        sub: Some(copy::reviews::STOPPED_SUB.to_owned()),
                        trailing: Vec::new(),
                        interactive: false,
                        selected: false,
                    },
                    cx,
                )
                .width(inner)]
            }
            _ => Vec::new(),
        };
        if rows.is_empty() {
            return None;
        }
        Some(vec![
            label(
                Key::named("barita-pending-label"),
                copy::reviews::PENDING,
                cx,
            ),
            plate(Key::named("barita-pending-card"), rows, width, cx),
        ])
    }

    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        if let Some(sheet) = &self.sheet {
            let standing = sheet.standing(env);
            let last = standing
                .review()
                .and_then(|review| last_approved(env, review));
            return sheet::view(
                sheet,
                &standing,
                &self.facts(env),
                last.as_deref(),
                &self.scroll,
                &self.foot,
                cx,
            );
        }
        let theme = cx.theme;
        let (width, height) = page_area(cx);
        let group = self.pending_group(env, width, cx);
        let area = env.source.area(Area::Reviews);
        let mut items = source::reviews(&area);
        items.sort_by(|a, b| a.pkgbase.cmp(&b.pkgbase));
        let inner = width - 2.0 * cx.theme.metrics.plate_padding;
        let first_hint = if env.source.area(Area::AurPending).state == AreaState::Ready {
            copy::reviews::HINT_WINDOW
        } else {
            copy::reviews::HINT_TERMINAL
        };
        // The table takes what the rest leaves, never less than a few rows.
        let above = group
            .as_ref()
            .map_or(0.0, |_| self.above.or(0.0) + theme.spacing.sm);
        let room = height
            - above
            - self.below.or(0.0)
            - theme.spacing.sm
            - 2.0 * theme.metrics.plate_padding
            - table_row_height(theme)
            - 1.0;
        let viewport = room
            .max(LEAST_ROWS as f32 * ROW)
            .min(items.len() as f32 * ROW);
        let panel = self.grid.view(
            &Self::spec(),
            items.len(),
            (width, viewport),
            Some(copy::reviews::EMPTY),
            cx,
            |at, widths| match items.get(at) {
                Some(item) => self.row(item, widths, inner, env, cx),
                None => view::row(Key::indexed("barita-reviews-gap", at as u64)).height(ROW),
            },
        );
        let mut content = view::col(Key::named("barita-reviews-page"))
            .width(width)
            .gap(theme.spacing.sm);
        if let Some(views) = group {
            content = content.child(
                view::col(above_key())
                    .width(width)
                    .gap(theme.spacing.sm)
                    .children(views),
            );
        }
        let notes = view::col(below_key())
            .width(width)
            .gap(theme.spacing.sm)
            .child(note(
                Key::named("barita-reviews-hint-terminal"),
                "terminal",
                first_hint,
                cx,
            ))
            .child(note(
                Key::named("barita-reviews-hint-outside"),
                "info",
                copy::reviews::HINT_OUTSIDE,
                cx,
            ));
        self.page
            .view(page_key(), content.child(panel).child(notes), height)
    }

    fn row(
        &self,
        item: &ReviewItem,
        widths: &[f32],
        inner: f32,
        env: &Env,
        cx: &ViewCx<'_>,
    ) -> View {
        let theme = cx.theme;
        let id = id_of(&item.key);
        let w = |i: usize| widths.get(i).copied().unwrap_or(0.0);
        let approved = match (
            &item.approved,
            item.approved_at.as_deref().and_then(parse_iso),
        ) {
            (Some(version), Some(at)) => format!("{version} · {}", env.zone.day(at)),
            (Some(version), None) => version.clone(),
            (None, _) => copy::reviews::NEVER.to_owned(),
        };
        let accepted: Vec<&str> = item
            .accepted
            .iter()
            .map(|word| copy::reviews::rule(word))
            .chain(item.payload.iter().map(|word| copy::reviews::payload(word)))
            .chain(
                item.network_in_build
                    .then_some(copy::reviews::BUILDS_ONLINE),
            )
            .collect();
        let accepted = if accepted.is_empty() {
            copy::reviews::NOTHING.to_owned()
        } else {
            accepted.join(", ")
        };
        let state_role = if item.state == ReviewState::Approved {
            Role::BadgeAccentFill
        } else {
            Role::Warning
        };
        let chip = tag(
            Key::indexed("barita-reviews-chip", id),
            copy::reviews::state(&item.state),
            state_role,
            cx,
        );
        let cells = vec![
            text_cell(
                (PREFIX, id, 0),
                &item.pkgbase,
                (w(0), ROW),
                Align::Start,
                Role::TextHi,
                false,
                theme,
            ),
            text_cell(
                (PREFIX, id, 1),
                item.installed.as_deref().unwrap_or("—"),
                (w(1), ROW),
                Align::Start,
                Role::TextLo,
                true,
                theme,
            ),
            text_cell(
                (PREFIX, id, 2),
                &approved,
                (w(2), ROW),
                Align::Start,
                Role::TextLo,
                true,
                theme,
            ),
            view_cell(cell_key(PREFIX, id, 3), w(3), ROW, vec![chip], theme),
            text_cell(
                (PREFIX, id, 4),
                &accepted,
                (w(4), ROW),
                Align::Start,
                Role::TextLo,
                true,
                theme,
            ),
        ];
        table_row(
            Key::indexed("barita-reviews-row", id),
            inner,
            ROW,
            cells,
            false,
            false,
            theme,
        )
    }
}

/// The version Calisto last approved of the review's package, if it approved one.
fn last_approved(env: &Env, review: &PendingReview) -> Option<String> {
    let area = env.source.area(Area::Reviews);
    source::reviews(&area)
        .into_iter()
        .find(|item| item.pkgbase == review.pkgbase && item.state != ReviewState::Never)
        .and_then(|item| item.approved.clone())
}

/// One row of the group: the package, what Calisto found and how serious it is.
fn pending_row(review: &PendingReview, width: f32, cx: &ViewCx<'_>) -> View {
    let id = id_of(&review.pkgbase);
    let serious = review
        .warnings
        .iter()
        .filter(|w| w.severity == WarningSeverity::Serious)
        .count() as u32;
    let mild = review.warnings.len() as u32 - serious;
    let (word, role) = if serious > 0 {
        (copy::reviews::CHIP_SERIOUS, Role::Warning)
    } else if review.warnings.is_empty() && !review.payload_kinds.is_empty() {
        (copy::reviews::CHIP_PAYLOAD, Role::Warning)
    } else {
        (copy::reviews::CHIP_MILD, Role::AccentSoft)
    };
    let chip = tag(Key::indexed("barita-pending-chip", id), word, role, cx);
    let sub = copy::reviews::pending_sub(
        &review.version,
        &copy::reviews::findings(serious, mild, &review.payload_kinds),
    );
    line(
        PENDING_ROW,
        Line {
            id,
            icon: "package",
            badge: None,
            tone: Tone::Warn,
            title: review.pkgbase.clone(),
            sub: Some(sub),
            trailing: vec![chip],
            interactive: true,
            selected: false,
        },
        cx,
    )
    .width(width)
}
