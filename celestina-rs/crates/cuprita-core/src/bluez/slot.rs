//! The one-waiting-call slot both BlueZ agents share: claim, deliver, cancel,
//! and the `Answer` future whose drop frees the slot.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

/// Where the window's answer meets the D-Bus call waiting for it. Only one
/// call waits at a time: a second blocking request while one waits (another
/// device asking during a pairing) is refused at once, so a request is never
/// both waiting and unshown, and an answer always reaches the request the
/// dialog shows.
pub(super) struct Slot<A> {
    /// The object path of the device or transfer whose request waits.
    pub(super) waiting: Option<String>,
    pub(super) answer: Option<A>,
    waker: Option<Waker>,
}

impl<A> Default for Slot<A> {
    fn default() -> Self {
        Self {
            waiting: None,
            answer: None,
            waker: None,
        }
    }
}

pub(super) type Shared<A> = Arc<Mutex<Slot<A>>>;

pub(super) fn lock<A>(slot: &Shared<A>) -> MutexGuard<'_, Slot<A>> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hands `answer` to the waiting call; dropped when nothing waits (a late
/// answer to a request the service already withdrew).
pub(super) fn deliver<A>(slot: &Shared<A>, answer: A) {
    let mut slot = lock(slot);
    if slot.waiting.is_some() {
        slot.answer = Some(answer);
        if let Some(waker) = slot.waker.take() {
            waker.wake();
        }
    }
}

/// Takes the slot for `id`'s request; `false` while another one waits.
pub(super) fn claim<A>(slot: &Shared<A>, id: &str) -> bool {
    let mut slot = lock(slot);
    if slot.waiting.is_some() {
        return false;
    }
    slot.waiting = Some(id.to_owned());
    slot.answer = None;
    slot.waker = None;
    true
}

/// Answers the waiting request with `answer` when it is `id`'s; `None` names
/// whatever waits. The services' `Cancel` carries no id: it withdraws the one
/// request outstanding with the agent, which is the waiting one, since every
/// other blocking request was refused at once. `true` when one was cancelled.
pub(super) fn cancel_waiting<A>(slot: &Shared<A>, id: Option<&str>, answer: A) -> bool {
    cancel_waiting_telling(slot, id, answer, || {})
}

/// [`cancel_waiting`], running `told` with the slot still locked: what it
/// says comes before the cancelled call resumes and before any later claim.
/// `told` must not block or take the slot.
pub(super) fn cancel_waiting_telling<A>(
    slot: &Shared<A>,
    id: Option<&str>,
    answer: A,
    told: impl FnOnce(),
) -> bool {
    let waker = {
        let mut slot = lock(slot);
        match (&slot.waiting, id) {
            (Some(_), None) => {}
            (Some(waiting), Some(id)) if waiting == id => {}
            _ => return false,
        }
        slot.answer = Some(answer);
        told();
        slot.waker.take()
    };
    if let Some(waker) = waker {
        waker.wake();
    }
    true
}

/// Resolves with the answer `deliver` leaves in the slot. Dropped unanswered
/// (the service gave up on the call), it frees the slot.
pub(super) struct Answer<A>(pub(super) Shared<A>);

impl<A> Drop for Answer<A> {
    fn drop(&mut self) {
        let mut slot = lock(&self.0);
        slot.waiting = None;
        slot.answer = None;
        slot.waker = None;
    }
}

impl<A> Future for Answer<A> {
    type Output = A;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<A> {
        let mut slot = lock(&self.0);
        match slot.answer.take() {
            Some(answer) => {
                slot.waiting = None;
                slot.waker = None;
                Poll::Ready(answer)
            }
            None => {
                slot.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}
