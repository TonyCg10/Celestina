//! How a section runs a blocking call: on a thread of its own, publishing the
//! result through the window's [`Sender`] as a [`Message`] (the base's one
//! loop with workers). Every section of the later units goes through here.

use std::{
    cell::OnceCell,
    io,
    rc::Rc,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
};

use celestina_app::Sender;

use crate::app::Message;

/// Runs `work` on a new thread and sends `wrap(result)` through `sender`.
/// The window being gone is not an error: nobody is left to tell.
///
/// # Errors
///
/// The operating system refused the thread.
pub fn spawn_worker<T: Send + 'static>(
    sender: &Sender<Message>,
    work: impl FnOnce() -> T + Send + 'static,
    wrap: fn(T) -> Message,
) -> io::Result<()> {
    let sender = sender.clone();
    run_worker(work, wrap, move |message| {
        // A loop that is gone has nobody to tell.
        let _ = sender.send(message);
    })
    .map(|_| ())
}

/// [`spawn_worker`] over any way of posting; the handle is the thread's.
///
/// # Errors
///
/// The operating system refused the thread.
pub fn run_worker<T, M>(
    work: impl FnOnce() -> T + Send + 'static,
    wrap: impl FnOnce(T) -> M + Send + 'static,
    post: impl FnOnce(M) + Send + 'static,
) -> io::Result<thread::JoinHandle<()>>
where
    T: Send + 'static,
{
    thread::Builder::new()
        .name("cuprita-worker".to_owned())
        .spawn(move || post(wrap(work())))
}

/// How many workers run at once, the sections' together. A section that
/// asks for more is told no (`Ok(false)`) instead of piling threads up behind
/// a backend that does not answer.
pub const MAX_RUNNING: usize = 8;

/// The count of running workers and its bound.
#[derive(Clone, Debug)]
pub struct Gate {
    running: Arc<AtomicUsize>,
    bound: usize,
}

/// A place among the running workers; dropping it, as the thread ends or
/// unwinds, frees the place.
#[derive(Debug)]
pub struct Permit {
    running: Arc<AtomicUsize>,
}

impl Gate {
    pub fn new(bound: usize) -> Gate {
        Gate {
            running: Arc::new(AtomicUsize::new(0)),
            bound,
        }
    }

    /// A place, or `None` when `bound` workers already run.
    pub fn enter(&self) -> Option<Permit> {
        let entered = self
            .running
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |now| {
                (now < self.bound).then_some(now + 1)
            });
        entered.ok().map(|_| Permit {
            running: Arc::clone(&self.running),
        })
    }

    /// How many workers run now.
    pub fn running(&self) -> usize {
        self.running.load(Ordering::Acquire)
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.running.fetch_sub(1, Ordering::AcqRel);
    }
}

/// How a worker tells the window something: from its own thread.
pub type Post = Box<dyn Fn(Message) + Send>;

/// How a worker tells the window something and learns whether the loop is
/// still there (`false` once it is gone).
pub type Delivery = Box<dyn Fn(Message) -> bool + Send>;

/// Makes a [`Delivery`] for each worker.
type DeliveryFactory = Rc<dyn Fn() -> Delivery>;

/// What starting a worker came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// The worker runs.
    Running,
    /// The loop does not run yet: there is nowhere to send results.
    NoLoop,
    /// [`MAX_RUNNING`] workers already run.
    Full,
}

/// What a section holds to start workers: the way to post into the window's
/// loop, which only exists once the loop runs (`run`'s setup hands it over
/// through [`Workers::connect`]), and the bound on running workers.
///
/// A result that must not overwrite a newer one carries a generation of the
/// section's own (a counter the section bumps when it starts a worker or sends
/// a command, echoed in the worker's message); the section drops what is not
/// current. A worker that panics publishes nothing and frees its place.
#[derive(Clone)]
pub struct Workers {
    posts: Rc<OnceCell<DeliveryFactory>>,
    gate: Gate,
}

impl std::fmt::Debug for Workers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workers")
            .field("connected", &self.posts.get().is_some())
            .field("gate", &self.gate)
            .finish()
    }
}

impl Default for Workers {
    fn default() -> Workers {
        Workers {
            posts: Rc::default(),
            gate: Gate::new(MAX_RUNNING),
        }
    }
}

impl Workers {
    pub fn new() -> Workers {
        Workers::default()
    }

    /// Called once by the setup of `run`.
    pub fn connect(&self, sender: Sender<Message>) {
        self.connect_checked_with(move || {
            let sender = sender.clone();
            Box::new(move |message| sender.send(message).is_ok())
        });
    }

    /// [`Workers::connect`] over any way of posting (the tests').
    pub fn connect_with(&self, factory: impl Fn() -> Post + 'static) {
        self.connect_checked_with(move || {
            let post = factory();
            Box::new(move |message| {
                post(message);
                true
            })
        });
    }

    /// [`Workers::connect_with`] over a way of posting that says whether the
    /// loop took the message.
    pub fn connect_checked_with(&self, factory: impl Fn() -> Delivery + 'static) {
        // Set once, here: it cannot be set already.
        let _ = self.posts.set(Rc::new(factory));
    }

    /// How many workers run now.
    pub fn running(&self) -> usize {
        self.gate.running()
    }

    /// Starts `work` as [`spawn_worker`] does.
    ///
    /// # Errors
    ///
    /// The operating system refused the thread.
    pub fn spawn<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        wrap: fn(T) -> Message,
    ) -> io::Result<Start> {
        self.serve(move |post| post(wrap(work())))
    }

    /// Starts `body` on a thread of its own with a way to post: a worker that
    /// lives as long as its section wants (a backend's command loop).
    ///
    /// # Errors
    ///
    /// The operating system refused the thread.
    pub fn serve(&self, body: impl FnOnce(Post) + Send + 'static) -> io::Result<Start> {
        self.serve_checked(move |delivery| {
            body(Box::new(move |message| {
                // A loop that is gone has nobody to tell.
                let _ = delivery(message);
            }));
        })
    }

    /// [`Workers::serve`] with a way to post that says whether the loop is
    /// still there: a worker that asks the person something must not wait
    /// for an answer nobody can give.
    ///
    /// # Errors
    ///
    /// The operating system refused the thread.
    pub fn serve_checked(&self, body: impl FnOnce(Delivery) + Send + 'static) -> io::Result<Start> {
        let Some(factory) = self.posts.get() else {
            return Ok(Start::NoLoop);
        };
        let Some(permit) = self.gate.enter() else {
            return Ok(Start::Full);
        };
        let post = factory();
        thread::Builder::new()
            .name("cuprita-worker".to_owned())
            .spawn(move || {
                // Held until the thread ends or unwinds.
                let _permit = permit;
                body(post);
            })
            .map(|_| Start::Running)
    }
}
