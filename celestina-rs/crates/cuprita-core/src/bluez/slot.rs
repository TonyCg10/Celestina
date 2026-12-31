//! The one-waiting-call slot both BlueZ agents share: claim, deliver, cancel,
//! and the `Answer` future whose drop frees the slot.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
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
    /// The number of the last claim.
    claim: u64,
    /// How often the service has withdrawn, something waiting or not.
    pub(super) withdrawn: u64,
    waker: Option<Waker>,
}

impl<A> Default for Slot<A> {
    fn default() -> Self {
        Self {
            waiting: None,
            answer: None,
            claim: 0,
            withdrawn: 0,
            waker: None,
        }
    }
}

pub(super) type Shared<A> = Arc<Mutex<Slot<A>>>;

pub(super) fn lock<A>(slot: &Shared<A>) -> MutexGuard<'_, Slot<A>> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Never reused, so an answer kept from an earlier agent names nothing.
static CLAIMS: AtomicU64 = AtomicU64::new(1);

/// Leaves `answer` in the locked slot, runs `told`, then wakes the call.
fn settle<A>(mut slot: MutexGuard<'_, Slot<A>>, answer: A, told: impl FnOnce()) {
    slot.answer = Some(answer);
    told();
    let waker = slot.waker.take();
    drop(slot);
    if let Some(waker) = waker {
        waker.wake();
    }
}

/// Hands `answer` to whatever call waits; dropped when nothing does. Only for
/// tests: an answer from outside names its claim ([`deliver_to`]).
#[cfg(test)]
pub(super) fn deliver<A>(slot: &Shared<A>, answer: A) {
    let slot = lock(slot);
    if slot.waiting.is_some() {
        settle(slot, answer, || {});
    }
}

/// [`deliver`] to the call of `claim` only: an answer to an earlier request
/// never reaches the one that waits now.
pub(super) fn deliver_to<A>(slot: &Shared<A>, claim: u64, answer: A) {
    let slot = lock(slot);
    if slot.waiting.is_some() && slot.claim == claim {
        settle(slot, answer, || {});
    }
}

/// Gives up on the call of `claim`, unless it was answered or is over; `told`
/// as in [`cancel_waiting_telling`].
pub(super) fn expire<A>(slot: &Shared<A>, claim: u64, answer: A, told: impl FnOnce()) {
    let slot = lock(slot);
    if slot.waiting.is_some() && slot.claim == claim && slot.answer.is_none() {
        settle(slot, answer, told);
    }
}

/// Takes the slot for `id`'s request and returns the claim's number; `None`
/// while another one waits.
pub(super) fn claim<A>(slot: &Shared<A>, id: &str) -> Option<u64> {
    let mut slot = lock(slot);
    if slot.waiting.is_some() {
        return None;
    }
    slot.waiting = Some(id.to_owned());
    slot.claim = CLAIMS.fetch_add(1, Ordering::Relaxed);
    slot.answer = None;
    slot.waker = None;
    Some(slot.claim)
}

/// Answers the waiting request with `answer` when it is `id`'s; `None` names
/// whatever waits. The services' `Cancel` carries no id: it withdraws the one
/// request outstanding with the agent, which is the waiting one, since every
/// other blocking request was refused at once. `true` when one was cancelled.
#[cfg(test)]
pub(super) fn cancel_waiting<A>(slot: &Shared<A>, id: Option<&str>, answer: A) -> bool {
    let mut cancelled = false;
    cancel_waiting_telling(slot, id, answer, |waited| cancelled = waited);
    cancelled
}

/// Cancels as `cancel_waiting` describes and runs `told` with the slot still
/// locked, saying whether a request was cancelled: what it says comes before
/// the cancelled call resumes and before any later claim. `told` must not
/// block or take the slot.
pub(super) fn cancel_waiting_telling<A>(
    slot: &Shared<A>,
    id: Option<&str>,
    answer: A,
    told: impl FnOnce(bool),
) {
    let mut slot = lock(slot);
    slot.withdrawn += 1;
    let matches = match (&slot.waiting, id) {
        (Some(_), None) => true,
        (Some(waiting), Some(id)) => waiting == id,
        (None, _) => false,
    };
    if matches {
        settle(slot, answer, || told(true));
    } else {
        told(false);
    }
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

/// A waker that notes, the moment a call is woken, what its listener had
/// been told by then.
#[cfg(test)]
pub(super) struct OnWake<T>(pub(super) Mutex<(std::sync::mpsc::Receiver<T>, Option<T>)>);

#[cfg(test)]
impl<T: Send + 'static> std::task::Wake for OnWake<T> {
    fn wake(self: Arc<Self>) {
        let mut seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        seen.1 = seen.0.try_recv().ok();
    }
}
