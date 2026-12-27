//! The worker side of an `AppImage` job: asks Calisto and follows its job until it ends.

use std::time::Duration;

use calisto_client::appimages::{AppimageItem, JobPhase};
use calisto_client::{Action, Area, CallError, Link, ResultStatus, Source, X11Support};
use malaquita_core::run::RunEvent;
use malaquita_proto::Outcome;

use crate::{copy::appimage as copy, panel::run::Control};

/// How often the job is looked at.
const POLL: Duration = Duration::from_millis(500);
/// A link that stays down this long ends the step: the job may well go on in Calisto.
const LOST: Duration = Duration::from_secs(10);
/// How long to wait for a job Calisto accepted to show in the area.
const UNSEEN: Duration = Duration::from_secs(10);

fn failed(message: impl Into<String>) -> Outcome {
    Outcome::Failed {
        message: message.into(),
    }
}

fn find(calisto: &dyn Source, name: &str) -> Option<AppimageItem> {
    calisto.appimages().into_iter().find(|a| a.key == name)
}

/// What a job that is over did, told from how the item stood before the request: a failure or
/// review that was not there, or a program that changed. `None` when nothing shows.
fn settled(
    before: Option<&AppimageItem>,
    now: Option<&AppimageItem>,
    x11: X11Support,
) -> Option<Outcome> {
    let now = now?;
    if let Some(failure) = &now.last_failure {
        if before.and_then(|b| b.last_failure.as_ref()) != Some(failure) {
            return Some(failed(copy::past_refusal(&failure.reason, x11)));
        }
    }
    if now.review.is_some() && before.is_none_or(|b| b.review != now.review) {
        return Some(failed(copy::REVIEW_NEEDED));
    }
    let changed = now.installed_at.is_some()
        && before.is_none_or(|b| {
            b.version != now.version
                || b.installed_at != now.installed_at
                || b.previous != now.previous
        });
    changed.then_some(Outcome::Done)
}

/// Sends `action` and follows it. `wait` sleeps between looks.
pub fn run(
    calisto: &dyn Source,
    action: &Action,
    control: &Control,
    sink: &mut dyn FnMut(RunEvent),
    wait: &mut dyn FnMut(Duration),
) -> Outcome {
    // How the item stood before is only known once the area is read.
    let mut unread = Duration::ZERO;
    while !super::ready(calisto) {
        if control.is_cancelled() {
            return Outcome::Cancelled;
        }
        let link = calisto.link();
        if !matches!(link, Link::Ready | Link::ReadOnly) {
            return failed(calisto_client::copy::call_error(&CallError::Unreachable(
                link,
            )));
        }
        if unread > LOST {
            // Nothing was sent: there is no job to speak of.
            return failed(calisto_client::copy::call_error(&CallError::Unreachable(
                Link::Stopped,
            )));
        }
        unread += POLL;
        wait(POLL);
    }
    if control.is_cancelled() {
        return Outcome::Cancelled;
    }
    let known = calisto.appimages();
    let result = match calisto.act(std::slice::from_ref(action), false) {
        Ok(result) => result,
        Err(error) => return failed(calisto_client::copy::call_error(&error)),
    };
    match result.status {
        ResultStatus::Accepted => {}
        ResultStatus::Applied | ResultStatus::Already => return Outcome::Done,
        ref status => {
            return failed(match &result.reason {
                Some(reason) => copy::refusal(reason),
                None => calisto_client::copy::reason(status, None).to_owned(),
            })
        }
    }
    let Some(name) = result
        .job
        .or_else(|| action.appimage_name().map(str::to_owned))
    else {
        return failed(copy::NOT_CONFIRMED);
    };
    let before = known.iter().find(|a| a.key == name);
    let (mut down, mut waited) = (Duration::ZERO, Duration::ZERO);
    let (mut seen, mut asked, mut cut) = (false, false, false);
    // A Calisto that restarts forgets the job: the link drops, or the revision goes back.
    let (mut revision, mut dropped) = (calisto.area(Area::Appimages).revision, false);
    loop {
        if super::ready(calisto) {
            let now = calisto.area(Area::Appimages).revision;
            dropped |= now < revision;
            revision = now;
            down = Duration::ZERO;
            if control.is_cancelled() && !asked && seen {
                asked = true;
                let cancel = Action::AppimageCancel { name: name.clone() };
                cut = calisto
                    .act(&[cancel], false)
                    .is_ok_and(|r| r.status == ResultStatus::Applied);
            }
            let item = find(calisto, &name);
            if let Some(job) = item.as_ref().and_then(|i| i.job.as_ref()) {
                seen = true;
                sink(RunEvent::Appimage {
                    phase: job.phase.clone(),
                    done: job.done,
                    total: job.total,
                });
                if job.phase == JobPhase::Switch {
                    cut = false;
                }
            } else if let Some(outcome) = settled(before, item.as_ref(), calisto.x11_support()) {
                return outcome;
            } else if seen || cut {
                // It ran and left nothing: cancelled, here or elsewhere. A cancelled first
                // install leaves no item at all.
                return if dropped && !cut {
                    failed(copy::LOST)
                } else {
                    Outcome::Cancelled
                };
            } else {
                waited += POLL;
                if waited > UNSEEN {
                    return failed(copy::NOT_CONFIRMED);
                }
            }
        } else {
            dropped = true;
            down += POLL;
            if down > LOST {
                return failed(copy::LOST);
            }
        }
        wait(POLL);
    }
}
