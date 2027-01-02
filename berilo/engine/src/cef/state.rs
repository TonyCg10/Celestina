//! What CEF's handlers and the engine share on the UI thread: the views by
//! browser id, their pictures, the events not yet drained, and the shared GL
//! context the frames are imported on.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    num::NonZeroU32,
};

use celestina_wayland::egl::{DmabufPicture, GlHandle};

use super::{drag::Drag, requests::Held};
use crate::seam::{EngineEvent, RequestId, ViewId, ViewSize};

/// A picture of a view's page or popup.
#[derive(Default)]
pub struct Pictures {
    pub gpu: Option<DmabufPicture>,
    /// The last CPU frame (`BERILO_CPU_FRAMES=1`, the harness), RGBA.
    pub cpu: Option<(Vec<u8>, (u32, u32))>,
    /// Bumped when `gpu`'s texture is a new one.
    pub generation: u64,
    pub frames: u64,
}

/// One view as the handlers see it.
pub struct ViewState {
    pub id: ViewId,
    pub size: ViewSize,
    pub page: Pictures,
    pub popup: Pictures,
    pub popup_rect: Option<(i32, i32, u32, u32)>,
    pub url: String,
    /// The session's index; `None` for DevTools.
    pub session: Option<usize>,
    /// A DevTools view (8.1): no navigation, no bridge, no page script.
    pub devtools: bool,
}

/// Hosts let through, by browser id.
pub type Passed = HashMap<i32, std::collections::HashSet<String>>;

#[derive(Default)]
pub struct Shared {
    pub gl: Option<GlHandle>,
    pub views: HashMap<i32, ViewState>,
    pub events: Vec<EngineEvent>,
    /// Frames that failed to import.
    pub failures: u64,
    /// Requests waiting for Berilo, with their view's browser id.
    pub held: HashMap<RequestId, (i32, Held)>,
    pub next_request: u64,
    /// Requests of a browser CEF is still creating, whose view has no number
    /// yet: its first address may already be one that is stopped. `None`
    /// when none is being created.
    pub early: Option<Vec<(i32, crate::seam::Request, Held)>>,
    pub downloads: super::downloads::Downloads,
    /// Hosts a person passed the phishing warning for, per browser.
    pub fetches: super::fetch::Fetches,
    pub resolver: super::resolver::Resolver,
    pub samples: super::samples::Samples,
    pub worlds: super::world::Worlds,
    pub captures: super::capture::Captures,
    pub translator: super::translator::Translator,
    pub flood: crate::bridge::Flood,
    /// The browser the person holds the left button on: only its page may
    /// start a drag.
    pub pressed: Option<i32>,
    pub drag: Option<Drag>,
    /// Browsers files were dropped on, until Berilo next navigates them:
    /// none of them may open a `file:` address.
    pub dropped: std::collections::HashSet<i32>,
    /// DevTools browsers CEF created, for the engine to adopt.
    pub adopt: Vec<(crate::seam::ViewId, cef::Browser)>,
    /// Pop-ups made and not yet taken: opener, pop-up, address asked.
    pub popups: Vec<(crate::seam::ViewId, crate::seam::ViewId, String)>,
    /// Floating windows made and not yet taken: opener, window.
    pub floats: Vec<(crate::seam::ViewId, crate::seam::ViewId)>,
    /// Pop-ups refused before CEF finished making them.
    pub refused: Vec<crate::seam::ViewId>,
    /// How many pop-ups have been made, for their ids.
    pub popup_count: u32,
    /// Frames come by copy, not as dmabuf.
    pub cpu_frames: bool,
    /// The settings block pop-ups.
    pub popups_blocked: bool,
    /// Bridge messages dropped as malformed or unknown.
    pub bridge_dropped: u64,
    pub phishing_passed: Passed,
    /// The same for `http:` pages, until the view leaves the host.
    pub http_passed: Passed,
    /// Each profile's own zooms, by session.
    pub zooms: Vec<BTreeMap<String, u32>>,
    /// Every profile's request context, for resets that span them all.
    pub contexts: Vec<cef::RequestContext>,
    /// Views whose top frame committed past a certificate error, by browser
    /// id (5.4).
    pub cert_errors: std::collections::HashSet<i32>,
    pub policy: crate::policy::Policy,
}

thread_local! {
    static SHARED: RefCell<Shared> = RefCell::new(Shared::default());
}

/// Runs `f` on the shared state; `None` when it is borrowed already (a
/// handler called from inside another, which CEF does not do on one thread).
pub fn with<R>(f: impl FnOnce(&mut Shared) -> R) -> Option<R> {
    SHARED.with(|cell| cell.try_borrow_mut().ok().map(|mut shared| f(&mut shared)))
}

/// Queues an event for the browser `browser`'s view, if it still has one.
pub fn emit(browser: i32, event: impl FnOnce(ViewId) -> EngineEvent) {
    with(|s| {
        if let Some(view) = s.views.get(&browser).map(|v| v.id) {
            s.events.push(event(view));
        }
    });
}

/// A GPU picture's texture, size and generation.
pub fn texture(p: &Pictures) -> Option<(NonZeroU32, (u32, u32), u64)> {
    let gpu = p.gpu.as_ref()?;
    Some((gpu.texture()?, gpu.size(), p.generation))
}

/// Work handed from another CEF thread (IO) to the UI thread, where the
/// shared state lives.
mod ui_task {
    use cef::*;

    pub(super) type Job = Box<dyn FnOnce() + Send>;

    wrap_task! {
        pub(super) struct UiJob {
            job: std::sync::Arc<std::sync::Mutex<Option<Job>>>,
        }

        impl Task {
            fn execute(&self) {
                let job = self.job.lock().ok().and_then(|mut slot| slot.take());
                if let Some(job) = job {
                    job();
                }
            }
        }
    }
}

/// Runs `job` on CEF's UI thread: now when already there, else queued.
pub fn on_ui(job: impl FnOnce() + Send + 'static) {
    if cef::currently_on(cef::ThreadId::UI) != 0 {
        job();
        return;
    }
    post_ui(job);
}

/// Queues `job` on CEF's UI thread, after the tasks already queued.
pub fn post_ui(job: impl FnOnce() + Send + 'static) {
    let mut task = ui_task::UiJob::new(std::sync::Arc::new(std::sync::Mutex::new(Some(Box::new(
        job,
    )))));
    cef::post_task(cef::ThreadId::UI, Some(&mut task));
}

/// [`post_ui`] once `delay` has passed.
pub fn post_ui_after(delay: std::time::Duration, job: impl FnOnce() + Send + 'static) {
    let mut task = ui_task::UiJob::new(std::sync::Arc::new(std::sync::Mutex::new(Some(Box::new(
        job,
    )))));
    let delay = i64::try_from(delay.as_millis()).unwrap_or(i64::MAX);
    cef::post_delayed_task(cef::ThreadId::UI, Some(&mut task), delay);
}

/// An authentication callback taken from the IO thread to the UI thread.
pub struct SendAuth(pub cef::AuthCallback);

// SAFETY: CEF's callback objects are reference counted atomically and CEF
// documents its callbacks as callable from any thread; the wrapper only
// moves one to the UI thread, where it is used once.
unsafe impl Send for SendAuth {}
