//! The portal app chooser's windows inside the app: calls, reads off the
//! loop, the second windows' events and the launch token the answer waits for.

use std::time::Instant;

use celestina_app::{worker::run_worker, AppCx, TickCx, UiEvent, View, ViewCx, WindowId};
use siderita_parts::{
    chooser::{ChooseRequest, Loaded},
    message::Message,
};

use super::Siderita;
use crate::chooser::{
    load::{self, Job},
    window::SEARCH_FIELD,
    Ask, Fx,
};

impl Siderita {
    /// A call arrived from the portal.
    pub(super) fn choose_requested(&mut self, request: ChooseRequest, now: Instant) {
        let job = self.choosers.request(request);
        self.choose_read(job, now);
    }

    pub(super) fn choose_update(&mut self, token: &str, choices: Vec<String>, now: Instant) {
        if let Some(job) = self.choosers.update(token, choices) {
            self.choose_read(job, now);
        }
    }

    pub(super) fn choose_withdrawn(&mut self, token: &str) {
        self.choosers.withdraw(token);
    }

    pub(super) fn choose_loaded(&mut self, loaded: Loaded, now: Instant) {
        if let Some(job) = self.choosers.loaded(loaded, now) {
            self.choose_read(job, now);
        }
    }

    /// Reads `job` on a worker; without a loop (tests) at once.
    fn choose_read(&mut self, job: Job, now: Instant) {
        let Some(post) = self.posts.delivery() else {
            let loaded = load::read(&job);
            self.choose_loaded(loaded, now);
            return;
        };
        let (token, first) = (job.token.clone(), job.first);
        let started = run_worker(
            "siderita-chooser",
            move || load::read(&job),
            |loaded| Message::ChooserLoaded(Box::new(loaded)),
            move |message| {
                let _ = post(message);
            },
        );
        if let Err(error) = started {
            eprintln!("siderita: no worker for the chooser: {error}");
            // An open window keeps the rows it has; a call without one has
            // nobody else to answer it.
            if first {
                self.choosers.withdraw(&token);
            }
        }
    }

    /// Carries out what the choosers asked for the host.
    pub(super) fn choose_flush(&mut self, cx: &mut AppCx<'_>) {
        for ask in self.choosers.take_asks() {
            match ask {
                Ask::Open {
                    token,
                    spec,
                    parent,
                } => {
                    let id = cx.open_window(spec);
                    if let Some(handle) = parent {
                        cx.set_window_parent(id, &handle);
                    }
                    self.choosers.bound(&token, id);
                }
                Ask::Close(token) => {
                    if let Some(id) = self.choosers.unbind(&token) {
                        cx.close_window(id);
                    }
                }
            }
        }
    }

    pub(super) fn choose_view(&self, id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        self.choosers
            .drawn(id)
            .map(|window| window.view(cx, cx.now))
    }

    fn choose_apply(&mut self, id: WindowId, fx: Fx, cx: &mut AppCx<'_>) {
        if fx.redraw {
            cx.redraw();
        }
        if let Some(key) = fx.focus {
            cx.focus(key);
        }
        if let Some(app) = fx.ask_token {
            let request = cx.request_launch_token(&app);
            self.choosers.token_requested(id, request);
        }
        self.choose_flush(cx);
    }

    pub(super) fn choose_event(&mut self, id: WindowId, ev: UiEvent, cx: &mut AppCx<'_>) {
        if let UiEvent::FieldChanged(field) = &ev {
            if *field == SEARCH_FIELD {
                let text = cx.field_text(SEARCH_FIELD).unwrap_or("").to_owned();
                self.choosers.typed(id, &text);
                cx.redraw();
            }
            return;
        }
        if let Some(fx) = self.choosers.event(id, &ev, Instant::now()) {
            self.choose_apply(id, fx, cx);
        }
    }

    /// The window took the keyboard: its first focus goes where it wants it.
    pub(super) fn choose_activated(&mut self, id: WindowId, cx: &mut AppCx<'_>) {
        let key = self
            .choosers
            .get_mut(id)
            .and_then(|window| window.focus_wanted.take());
        if let Some(key) = key {
            cx.focus(key);
        }
    }

    pub(super) fn choose_close_requested(&mut self, id: WindowId) {
        self.choosers.close_requested(id);
    }

    pub(super) fn choose_closed(&mut self, id: WindowId) {
        self.choosers.closed(id);
    }

    pub(super) fn choose_tick(&mut self, id: WindowId, cx: &mut TickCx<'_>) {
        let was = self.choosers.get(id).is_some();
        if self.choosers.tick(id, cx.now(), cx.reduced_motion()) {
            cx.redraw();
        }
        if let Some(window) = self.choosers.get_mut(id) {
            window.follow(cx);
        } else if was {
            // The wait ran out: the answer is sent, the window closes on the
            // next message.
            if let Some(post) = self.posts.delivery() {
                let _ = post(Message::ChooserFlush);
            }
        }
    }

    /// The compositor's token for `request`, asked from the window that runs
    /// this handler.
    pub(super) fn choose_launch_token(
        &mut self,
        request: u64,
        token: Option<String>,
        cx: &mut AppCx<'_>,
    ) {
        if let Some(id) = cx.window() {
            self.choosers.launch_token(id, request, token);
            self.choose_flush(cx);
        }
    }
}
