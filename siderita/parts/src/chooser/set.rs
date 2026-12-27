//! The portal app chooser's windows: [`Choosers`] reads each call's rows off
//! the loop, keeps one [`ChooserWindow`] per call and answers each once.

use std::time::Instant;

use celestina_app::{Key, SecondWindowSpec, UiEvent, WindowId, WindowInput};
use siderita_model::copy;

use crate::pick::options::parent_handle;

use super::{
    load::Job,
    window::{self, ChooserWindow},
    Choice, ChooseRequest, Loaded,
};

/// What the host must do for the choosers, in order.
#[derive(Debug, PartialEq)]
pub enum Ask {
    Open {
        token: String,
        spec: SecondWindowSpec,
        parent: Option<String>,
    },
    Close(String),
}

/// What an event asks of the host.
#[derive(Debug, Default, PartialEq)]
pub struct Fx {
    pub redraw: bool,
    pub focus: Option<Key>,
    /// The launcher to ask the toolkit a token for; the host answers with
    /// [`Choosers::token_requested`].
    pub ask_token: Option<String>,
}

/// A call whose rows are being read.
struct Pending {
    request: ChooseRequest,
    /// `UpdateChoices` came while the first read ran.
    stale: bool,
}

type Spawner = Box<dyn FnMut(&str) + Send>;

pub struct Choosers {
    pending: Vec<Pending>,
    open: Vec<ChooserWindow>,
    /// Answered windows the host may still draw until it closes them.
    closing: Vec<ChooserWindow>,
    asks: Vec<Ask>,
    bound: Vec<(String, WindowId)>,
    /// Starts the store on a content type; tests record it.
    spawner: Spawner,
}

impl std::fmt::Debug for Choosers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Choosers")
            .field("open", &self.open.len())
            .finish()
    }
}

impl Default for Choosers {
    fn default() -> Choosers {
        Choosers::with_spawner(Box::new(|content_type| {
            if let Err(error) = siderita_model::apps::search_store(content_type) {
                eprintln!("siderita: the store did not start: {error}");
            }
        }))
    }
}

impl Choosers {
    pub fn with_spawner(spawner: Spawner) -> Choosers {
        Choosers {
            pending: Vec::new(),
            open: Vec::new(),
            closing: Vec::new(),
            asks: Vec::new(),
            bound: Vec::new(),
            spawner,
        }
    }

    pub fn owns(&self, id: WindowId) -> bool {
        self.open.iter().any(|w| w.window == Some(id))
    }

    pub fn get(&self, id: WindowId) -> Option<&ChooserWindow> {
        self.open.iter().find(|w| w.window == Some(id))
    }

    pub fn get_mut(&mut self, id: WindowId) -> Option<&mut ChooserWindow> {
        self.open.iter_mut().find(|w| w.window == Some(id))
    }

    /// The window drawn as `id`, answered or not.
    pub fn drawn(&self, id: WindowId) -> Option<&ChooserWindow> {
        let mut windows = self.open.iter().chain(&self.closing);
        windows.find(|w| w.window == Some(id))
    }

    pub fn take_asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }

    /// A call arrived: the first read to run.
    pub fn request(&mut self, request: ChooseRequest) -> Job {
        let job = Job {
            token: request.token.clone(),
            generation: 0,
            choices: request.choices.clone(),
            last_choice: request.last_choice.clone(),
            content_type: request.content_type.clone(),
            app_id: request.app_id.clone(),
            first: true,
        };
        // Windows the host was told to close are gone by the next call.
        let bound = &self.bound;
        self.closing
            .retain(|w| bound.iter().any(|(token, _)| *token == w.token));
        self.pending.push(Pending {
            request,
            stale: false,
        });
        job
    }

    /// A read finished: the window opens on the first one; a later one
    /// replaces the rows. Gives the read an update owes, if any.
    pub fn loaded(&mut self, loaded: Loaded, now: Instant) -> Option<Job> {
        if let Some(at) = self
            .pending
            .iter()
            .position(|p| p.request.token == loaded.token)
        {
            let Pending { request, stale } = self.pending.remove(at);
            let choices = request.choices.clone();
            let parent = parent_handle(&request.parent_window);
            let mut window = ChooserWindow::open(request, loaded);
            self.asks.push(Ask::Open {
                token: window.token.clone(),
                spec: SecondWindowSpec {
                    title: copy::CHOOSER_WINDOW_TITLE.to_owned(),
                    size: window.size(),
                    min_size: None,
                    input: WindowInput::Controls,
                },
                parent,
            });
            let job = stale.then(|| {
                window.generation += 1;
                job_of(&window, choices)
            });
            self.open.push(window);
            return job;
        }
        if let Some(window) = self.open.iter_mut().find(|w| w.token == loaded.token) {
            if loaded.generation >= window.generation {
                window.update(loaded, now);
            }
        }
        None
    }

    /// `UpdateChoices`: the read to run for it.
    pub fn update(&mut self, token: &str, choices: Vec<String>) -> Option<Job> {
        if let Some(pending) = self.pending.iter_mut().find(|p| p.request.token == token) {
            pending.request.choices = choices;
            pending.stale = true;
            return None;
        }
        let window = self.open.iter_mut().find(|w| w.token == token)?;
        window.generation += 1;
        Some(job_of(window, choices))
    }

    /// The call of `token` is over without a choice: the portal withdrew it,
    /// or its rows could not be read. Its answer is `None` unless it had one.
    pub fn withdraw(&mut self, token: &str) {
        self.pending.retain(|p| {
            let over = p.request.token == token;
            if over {
                p.request.answer.send(None);
            }
            !over
        });
        self.finish(token, None);
    }

    /// The host opened the window of `token`.
    pub fn bound(&mut self, token: &str, id: WindowId) {
        let mut windows = self.open.iter_mut().chain(&mut self.closing);
        if let Some(window) = windows.find(|w| w.token == token) {
            window.window = Some(id);
        }
        self.bound.push((token.to_owned(), id));
    }

    /// The window of `token` is to be closed by the host: its id.
    pub fn unbind(&mut self, token: &str) -> Option<WindowId> {
        let at = self.bound.iter().position(|(t, _)| t == token)?;
        Some(self.bound.remove(at).1)
    }

    /// The window `id` is gone: its call is cancelled if still open.
    pub fn closed(&mut self, id: WindowId) {
        self.bound.retain(|(_, bound)| *bound != id);
        self.closing.retain(|w| w.window != Some(id));
        if let Some(at) = self.open.iter().position(|w| w.window == Some(id)) {
            self.open.remove(at).answer(None);
        }
    }

    /// The compositor asked to close window `id`: cancelled.
    pub fn close_requested(&mut self, id: WindowId) {
        if let Some(window) = self.get(id) {
            window.answer(None);
        }
    }

    fn finish(&mut self, token: &str, choice: Option<Choice>) {
        if let Some(at) = self.open.iter().position(|w| w.token == token) {
            let window = self.open.remove(at);
            window.answer(choice);
            self.closing.push(window);
            self.asks.push(Ask::Close(token.to_owned()));
        }
    }

    /// An event of window `id`.
    pub fn event(&mut self, id: WindowId, ev: &UiEvent, now: Instant) -> Option<Fx> {
        let window = self.get_mut(id)?;
        let token = window.token.clone();
        let outcome = window.event(ev, now);
        let focus = window.focus_wanted.take();
        match outcome {
            window::Outcome::Stay => Some(Fx {
                redraw: true,
                focus,
                ..Fx::default()
            }),
            window::Outcome::Cancel => {
                self.finish(&token, None);
                Some(Fx::default())
            }
            window::Outcome::Store => {
                let content_type = window.content_type.clone();
                (self.spawner)(&content_type);
                self.finish(&token, None);
                Some(Fx::default())
            }
            window::Outcome::Chose(app) => {
                window.begin_wait(&app, now);
                Some(Fx {
                    redraw: true,
                    ask_token: Some(app),
                    ..Fx::default()
                })
            }
        }
    }

    /// The search field of window `id` holds `text`.
    pub fn typed(&mut self, id: WindowId, text: &str) {
        if let Some(window) = self.get_mut(id) {
            window.set_query(text);
        }
    }

    /// The toolkit answered the token request for window `id`; without one
    /// the answer goes at once, with the caller's token.
    pub fn token_requested(&mut self, id: WindowId, request: Option<u64>) {
        let Some(window) = self.get_mut(id) else {
            return;
        };
        let token = window.token.clone();
        let waited = window.waiting_for().map(str::to_owned);
        if !window.token_requested(request) {
            if let Some(app) = waited {
                self.finish(
                    &token,
                    Some(Choice {
                        id: app,
                        activation_token: None,
                    }),
                );
            }
        }
    }

    /// The compositor's token for toolkit request `request` of window `id`.
    pub fn launch_token(&mut self, id: WindowId, request: u64, token: Option<String>) {
        let Some(window) = self.get_mut(id) else {
            return;
        };
        let name = window.token.clone();
        if let Some(choice) = window.take_token(request, token) {
            self.finish(&name, Some(choice));
        }
    }

    /// The frame of window `id`: the wait may run out. True while another
    /// frame is due.
    pub fn tick(&mut self, id: WindowId, now: Instant, reduced_motion: bool) -> bool {
        let Some(window) = self.get_mut(id) else {
            return false;
        };
        window.set_reduced_motion(reduced_motion);
        let name = window.token.clone();
        if let Some(choice) = window.wait_over(now) {
            self.finish(&name, Some(choice));
            return false;
        }
        window.tick(now)
    }
}

fn job_of(window: &ChooserWindow, choices: Vec<String>) -> Job {
    Job {
        token: window.token.clone(),
        generation: window.generation,
        choices,
        last_choice: window.last_choice.clone(),
        content_type: window.content_type.clone(),
        app_id: window.app_id.clone(),
        first: false,
    }
}
