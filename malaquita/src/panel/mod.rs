//! The bottom panel of the running operation: the queue (one at a time), the progress, «Ver
//! registro», the review stop and what each outcome says.

pub mod live;
pub mod run;
pub mod steps;

use std::{collections::VecDeque, sync::Arc};

use calisto_client::appimages::JobPhase;
use celestina_app::{
    controls::{button, button_with_icon, spinner, ButtonKind},
    ViewCx,
};
use celestina_paint::Theme;
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, radius};
use celestina_ui::{view, Align, Justify, Key, UiEvent, View};
use malaquita_core::run::{Operation, Phase, Question, RunEvent};
use malaquita_proto::{Answer, Event, Name, Outcome, Stage};

use self::run::{Control, Decision, RunMsg};
use crate::{
    copy,
    dialogs::{question_answer, question_view},
    jobs::{Job, Step},
    widgets::style,
};

/// The box of the head's spinner or glyph.
const LEAD: f32 = 32.0;
/// Height of the strip with the title, the text and the buttons.
const HEAD: f32 = 56.0;
const BAR: f32 = 4.0;
const LOG_HEIGHT: f32 = 132.0;
const LOG_LINES: usize = 8;

/// A job that starts now: the window hands it to a worker.
#[derive(Clone, Debug)]
pub struct Started {
    pub id: u64,
    pub job: Job,
    pub control: Arc<Control>,
}

/// What a click on the panel asks of the window.
#[derive(Debug)]
pub enum PanelAction {
    Start(Started),
    OpenReview(String),
    Retry(Job),
    UpgradeAndInstall(Vec<Name>),
}

/// The job on the panel.
#[derive(Debug)]
pub struct Current {
    pub id: u64,
    pub job: Job,
    pub step: usize,
    /// The steps that failed while the job went on: what «Reintentar» runs again.
    pub failed: Vec<usize>,
    pub op: Operation,
    /// The helper began its transaction: cancelling is refused from here.
    pub committed: bool,
    pub control: Arc<Control>,
    pub log_open: bool,
    pub cancelling: bool,
}

/// The queue and the job on screen.
#[derive(Debug, Default)]
pub struct Panel {
    next_id: u64,
    queue: VecDeque<(u64, Job)>,
    current: Option<Current>,
}

pub fn log_key() -> Key {
    Key::named("malaquita-panel-log")
}
pub fn cancel_key() -> Key {
    Key::named("malaquita-panel-cancel")
}
pub fn close_key() -> Key {
    Key::named("malaquita-panel-close")
}
pub fn review_key() -> Key {
    Key::named("malaquita-panel-review")
}
pub fn resume_key() -> Key {
    Key::named("malaquita-panel-resume")
}
pub fn cancel_review_key() -> Key {
    Key::named("malaquita-panel-cancel-review")
}
pub fn upgrade_key() -> Key {
    Key::named("malaquita-panel-upgrade")
}
pub fn retry_key() -> Key {
    Key::named("malaquita-panel-retry")
}

impl Panel {
    pub fn new() -> Panel {
        Panel::default()
    }

    fn begin(&mut self, id: u64, job: Job) -> Started {
        let control = Control::new();
        self.current = Some(Current {
            id,
            job: job.clone(),
            step: 0,
            failed: Vec::new(),
            op: Operation::default(),
            committed: false,
            control: Arc::clone(&control),
            log_open: false,
            cancelling: false,
        });
        Started { id, job, control }
    }

    /// Queues `job`; it starts at once when nothing is on the panel.
    pub fn enqueue(&mut self, job: Job) -> Option<Started> {
        self.next_id += 1;
        let id = self.next_id;
        let idle = self
            .current
            .as_ref()
            .is_none_or(|c| matches!(c.op.phase, Phase::Finished(_)));
        // A retry or an upgrade clears `current` while others wait: that job goes first.
        if self.current.is_none() || (idle && self.queue.is_empty()) {
            return Some(self.begin(id, job));
        }
        self.queue.push_back((id, job));
        None
    }

    /// The id of the job queued last.
    pub fn last_id(&self) -> u64 {
        self.next_id
    }

    pub fn current(&self) -> Option<&Current> {
        self.current.as_ref()
    }

    /// Jobs waiting behind the current one.
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// A job is on its way: closing the window would leave it unseen.
    pub fn running(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|c| !matches!(c.op.phase, Phase::Finished(_)))
    }

    pub fn question(&self) -> Option<&Question> {
        self.current.as_ref().and_then(|c| c.op.question.as_ref())
    }

    /// The panel's height in the window, 0 when empty.
    pub fn height(&self, theme: &Theme) -> f32 {
        let gap = theme.spacing.sm;
        match &self.current {
            None => 0.0,
            Some(c) => {
                2.0 * gap + HEAD + BAR + gap + if c.log_open { LOG_HEIGHT + gap } else { 0.0 }
            }
        }
    }

    /// A worker's messages for job `id`. The job that finished and the next to start, when the
    /// finished one ended `Done` and others wait.
    pub fn apply(&mut self, id: u64, msgs: Vec<RunMsg>) -> Applied {
        let Some(current) = self.current.as_mut().filter(|c| c.id == id) else {
            return Applied::default();
        };
        for msg in msgs {
            match msg {
                RunMsg::Step(at) => {
                    current.step = at;
                    current.op.stage = None;
                    current.op.package.clear();
                    current.op.done = 0;
                    current.op.total = 0;
                    current.op.appimage = None;
                    // Each `AppImage` step is a job of its own in Calisto, cancellable anew.
                    if matches!(current.job.steps.get(at), Some(Step::Appimage(_))) {
                        current.committed = false;
                        current.cancelling = false;
                    }
                }
                RunMsg::Failed(at) => current.failed.push(at),
                // The window keeps these for the page that asked.
                RunMsg::Trashed(_) | RunMsg::Withdrawn | RunMsg::WithdrawFailed => {}
                RunMsg::Event(event) => {
                    // Past the switch Calisto no longer cuts the job.
                    if let RunEvent::Appimage {
                        phase: JobPhase::Switch,
                        ..
                    } = &event
                    {
                        current.committed = true;
                    }
                    if let RunEvent::Event(Event::Progress { stage, .. }) = &event {
                        let helper =
                            matches!(current.job.steps.get(current.step), Some(Step::Helper(_)));
                        // The helper commits before it downloads and stops reading stdin from then on.
                        if helper
                            && matches!(
                                stage,
                                Stage::Download
                                    | Stage::Verify
                                    | Stage::Install
                                    | Stage::Remove
                                    | Stage::Hooks
                            )
                        {
                            current.committed = true;
                        }
                    }
                    current.op.apply(event);
                }
            }
        }
        let Some(outcome) = current.op.outcome().cloned() else {
            return Applied::default();
        };
        let mut applied = Applied {
            finished: Some(outcome.clone()),
            next: None,
        };
        if outcome == Outcome::Done && !self.queue.is_empty() {
            applied.next = self.advance();
        }
        applied
    }

    /// Closes the finished job and starts the next.
    fn advance(&mut self) -> Option<Started> {
        self.current = None;
        let (id, job) = self.queue.pop_front()?;
        Some(self.begin(id, job))
    }

    /// What a click on the panel or on its question does.
    pub fn event(&mut self, ev: &UiEvent) -> Option<PanelAction> {
        let key = match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => *key,
            _ => return None,
        };
        let current = self.current.as_mut()?;
        if key == log_key() {
            current.log_open = !current.log_open;
        } else if key == cancel_key() || key == cancel_review_key() {
            if !current.committed && !current.cancelling {
                current.cancelling = true;
                current.control.cancel();
            }
        } else if key == review_key() {
            if let Phase::InReview { pkgbase } = &current.op.phase {
                return Some(PanelAction::OpenReview(pkgbase.clone()));
            }
        } else if key == resume_key() {
            if current.control.decide(Decision::Resume) {
                current.op.resumed();
            }
        } else if key == close_key() {
            return self.advance().map(PanelAction::Start);
        } else if key == retry_key() {
            let mut job = current.job.clone();
            if !current.failed.is_empty() {
                job.steps = current
                    .failed
                    .iter()
                    .filter_map(|at| current.job.steps.get(*at).cloned())
                    .collect();
            }
            self.current = None;
            return Some(PanelAction::Retry(job));
        } else if key == upgrade_key() {
            let names = current.job.install_names.clone();
            self.current = None;
            return Some(PanelAction::UpgradeAndInstall(names));
        }
        None
    }

    /// The person answered the open question through a button.
    pub fn answer_event(&mut self, ev: &UiEvent) -> bool {
        let Some(current) = self.current.as_mut() else {
            return false;
        };
        let Some(answer) = current
            .op
            .question
            .as_ref()
            .and_then(|q| question_answer(q, ev))
        else {
            return false;
        };
        self.answer(answer)
    }

    /// Escape on a question: «no».
    pub fn dismiss_question(&mut self) -> bool {
        let Some(id) = self.question().map(|q| q.id) else {
            return false;
        };
        self.answer(Answer { id, choice: 0 })
    }

    fn answer(&mut self, answer: Answer) -> bool {
        let Some(current) = self.current.as_mut() else {
            return false;
        };
        // A helper that is gone has nobody to hear it; the panel moves on either way.
        let _ = current.control.answer(answer);
        current.op.answered();
        true
    }

    /// The dock for a window `width` wide.
    pub fn view(&self, width: f32, cx: &ViewCx<'_>) -> Option<View> {
        let current = self.current.as_ref()?;
        let theme = cx.theme;
        let finished = current.op.outcome().cloned();
        let (glyph, ink) = match &finished {
            None => ("loader-circle", Role::AccentLink),
            Some(Outcome::Done) => ("check", Role::Success),
            Some(Outcome::Cancelled) => ("circle-stop", Role::TextLo),
            Some(_) => ("circle-alert", Role::Danger),
        };
        let (title, line) = self.words(current, finished.as_ref());
        let mut lead = view::row(Key::named("malaquita-panel-lead"))
            .size(LEAD, LEAD)
            .shrink(0.0)
            .align(Align::Center)
            .justify(Justify::Center);
        lead = if finished.is_none() {
            lead.child(spinner(Key::named("malaquita-panel-spinner"), cx))
        } else {
            lead.child(view::icon(Key::named("malaquita-panel-glyph"), glyph, icon::MD).tint(ink))
        };
        let words = view::col(Key::named("malaquita-panel-words"))
            .grow()
            .min_width(0.0)
            .child(
                view::text(
                    Key::named("malaquita-panel-title"),
                    &title,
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
                    Key::named("malaquita-panel-line"),
                    &line,
                    style(
                        theme.type_scale.row_secondary,
                        Weight::Regular,
                        false,
                        Role::TextLo,
                    ),
                )
                .elide(),
            );
        let mut head = view::row(Key::named("malaquita-panel-head"))
            .height(HEAD)
            .gap(theme.spacing.md)
            .align(Align::Center)
            .child(lead)
            .child(words);
        for control in self.buttons(current, finished.as_ref(), cx) {
            head = head.child(control);
        }
        let fraction = match &finished {
            Some(_) => 1.0,
            None => progress_fraction(current),
        };
        let fill_role = match &finished {
            Some(Outcome::Done) => Role::Success,
            Some(Outcome::Cancelled) | None => Role::Accent,
            Some(_) => Role::Danger,
        };
        let track_width = width - 2.0 * theme.spacing.md;
        let mut track = view::row(Key::named("malaquita-panel-track"))
            .size(track_width, BAR)
            .radius(radius::PILL)
            .fill(Role::ControlFill)
            .clip()
            .label(copy::panel::progress_label(fraction));
        track = track.child(
            view::row(Key::named("malaquita-panel-fill"))
                .size(track_width * fraction.clamp(0.0, 1.0), BAR)
                .radius(radius::PILL)
                .fill(fill_role),
        );
        let mut dock = view::col(Key::named("malaquita-panel"))
            .width(width)
            .radius(theme.radius_lg)
            .fill(Role::Card)
            .glass_plate()
            .gap(theme.spacing.sm)
            .padding_xy(theme.spacing.md, theme.spacing.sm)
            .label(format!("{title}. {line}"))
            .child(head)
            .child(track);
        if current.log_open {
            let mut log = view::col(Key::named("malaquita-panel-logbox"))
                .size(track_width, LOG_HEIGHT)
                .clip()
                .label(copy::panel::LOG);
            let skip = current.op.log.len().saturating_sub(LOG_LINES);
            for (at, text) in current.op.log.iter().skip(skip).enumerate() {
                log = log.child(
                    view::text(
                        Key::indexed("malaquita-panel-logline", at as u64),
                        text,
                        style(
                            theme.type_scale.caption,
                            Weight::Regular,
                            true,
                            Role::TextLo,
                        ),
                    )
                    .elide(),
                );
            }
            dock = dock.child(log);
        }
        Some(dock)
    }

    fn words(&self, current: &Current, finished: Option<&Outcome>) -> (String, String) {
        if let Some(outcome) = finished {
            let (title, mut text) =
                copy::panel::outcome(outcome, &current.job.title, current.job.reboot);
            // Only `AppImage` steps are skipped, and they come after the system's.
            let system_done = !current.failed.is_empty() && current.job.reboot;
            if system_done && matches!(outcome, Outcome::Failed { .. }) {
                text = format!("{text} {}", copy::panel::SYSTEM_REBOOT);
            }
            return (title, text);
        }
        let op = &current.op;
        let line = match &op.phase {
            Phase::InReview { pkgbase } => copy::panel::review_line(pkgbase),
            Phase::Asking => copy::panel::ASKING.to_owned(),
            _ if current.cancelling => copy::panel::CANCELLING.to_owned(),
            _ => {
                let label = (current.job.steps.len() > 1).then(|| {
                    (
                        current.step + 1,
                        current.job.steps.len(),
                        current.job.steps[current.step].label(),
                    )
                });
                if let Some((phase, done, total)) = &op.appimage {
                    let line = copy::appimage::phase_line(phase_word(phase), *done, *total);
                    return (self.titled(&current.job.title), line);
                }
                copy::panel::running_line(
                    op.stage,
                    &op.package,
                    op.done,
                    op.total,
                    op.bytes,
                    label,
                    current.committed,
                )
            }
        };
        (self.titled(&current.job.title), line)
    }

    fn titled(&self, title: &str) -> String {
        match self.queue.len() {
            0 => title.to_owned(),
            queued => copy::panel::with_queue(title, queued),
        }
    }

    fn buttons(&self, current: &Current, finished: Option<&Outcome>, cx: &ViewCx<'_>) -> Vec<View> {
        let log = button(
            log_key(),
            if current.log_open {
                copy::panel::HIDE_LOG
            } else {
                copy::panel::SHOW_LOG
            },
            ButtonKind::Cancel,
            true,
            cx,
        );
        match (&current.op.phase, finished) {
            (Phase::InReview { .. }, _) => vec![
                button_with_icon(
                    review_key(),
                    "shield",
                    copy::panel::REVIEW,
                    ButtonKind::Main,
                    true,
                    cx,
                ),
                button(
                    resume_key(),
                    copy::panel::RESUME,
                    ButtonKind::Normal,
                    true,
                    cx,
                ),
                button(
                    cancel_review_key(),
                    copy::panel::CANCEL_INSTALL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ),
            ],
            (_, None) => vec![
                log,
                button(
                    cancel_key(),
                    copy::panel::CANCEL,
                    ButtonKind::Cancel,
                    !current.committed && !current.cancelling,
                    cx,
                ),
            ],
            (_, Some(outcome)) => {
                let mut out = vec![log];
                if *outcome == Outcome::NeedsUpgrade && !current.job.install_names.is_empty() {
                    out.push(button(
                        upgrade_key(),
                        copy::panel::UPGRADE_AND_INSTALL,
                        ButtonKind::Main,
                        true,
                        cx,
                    ));
                } else if !matches!(outcome, Outcome::Done | Outcome::Cancelled) {
                    out.push(button(
                        retry_key(),
                        copy::panel::RETRY,
                        ButtonKind::Normal,
                        true,
                        cx,
                    ));
                }
                out.push(button(
                    close_key(),
                    copy::panel::CLOSE,
                    ButtonKind::Normal,
                    true,
                    cx,
                ));
                out
            }
        }
    }

    /// The dialog of the open question, when there is one.
    pub fn question_dialog(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.question().map(|q| question_view(q, cx))
    }
}

/// What `apply` found out.
#[derive(Debug, Default)]
pub struct Applied {
    pub finished: Option<Outcome>,
    pub next: Option<Started>,
}

fn phase_word(phase: &JobPhase) -> &'static str {
    use copy::appimage as words;
    match phase {
        JobPhase::Download => words::DOWNLOADING,
        JobPhase::Verify => words::VERIFYING,
        JobPhase::Extract => words::EXTRACTING,
        JobPhase::Scan => words::SCANNING,
        _ => words::SWITCHING,
    }
}

fn progress_fraction(current: &Current) -> f32 {
    let steps = current.job.steps.len().max(1) as f32;
    let inside = if current.op.total > 0 {
        (current.op.done as f32 / current.op.total as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (current.step as f32 + inside) / steps
}
