//! How an application runs a blocking call: on a thread of its own,
//! publishing the result through the window's `Sender` as the
//! application's message (the base's one loop with workers). The thread's
//! name is the application's. Host-free: `celestina-app` implements
//! [`Poster`] for its `Sender`.

use std::{cell::OnceCell, io, rc::Rc, thread};

/// Where a worker's message goes: a window's `Sender`.
pub trait Poster<M>: Clone + Send + 'static {
    /// Whether the loop took the message (`false` once it is gone).
    fn post(&self, message: M) -> bool;
}

/// Runs `work` on a new thread named `name` and sends `wrap(result)` through
/// `sender`. The window being gone is not an error: nobody is left to tell.
///
/// # Errors
///
/// The operating system refused the thread.
pub fn spawn_worker<T, M>(
    name: &str,
    sender: &impl Poster<M>,
    work: impl FnOnce() -> T + Send + 'static,
    wrap: fn(T) -> M,
) -> io::Result<()>
where
    T: Send + 'static,
    M: Send + 'static,
{
    let sender = sender.clone();
    run_worker(name, work, wrap, move |message| {
        // A loop that is gone has nobody to tell.
        let _ = sender.post(message);
    })
    .map(|_| ())
}

/// [`spawn_worker`] over any way of posting; the handle is the thread's.
///
/// # Errors
///
/// The operating system refused the thread.
pub fn run_worker<T, M>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
    wrap: impl FnOnce(T) -> M + Send + 'static,
    post: impl FnOnce(M) + Send + 'static,
) -> io::Result<thread::JoinHandle<()>>
where
    T: Send + 'static,
{
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || post(wrap(work())))
}

/// How a worker tells the window something and learns whether the loop is
/// still there (`false` once it is gone).
pub type Delivery<M> = Box<dyn Fn(M) -> bool + Send>;

/// Makes a [`Delivery`] for each worker.
type DeliveryFactory<M> = Rc<dyn Fn() -> Delivery<M>>;

/// The way into the window's loop that an application's workers share: it
/// only exists once the loop runs (`run`'s setup hands the `Sender` over
/// through [`Posts::connect`]), so a clone made before then connects with
/// the original. The tests connect any other way of posting.
pub struct Posts<M> {
    factory: Rc<OnceCell<DeliveryFactory<M>>>,
}

impl<M> Clone for Posts<M> {
    fn clone(&self) -> Self {
        Posts {
            factory: Rc::clone(&self.factory),
        }
    }
}

impl<M> Default for Posts<M> {
    fn default() -> Self {
        Posts {
            factory: Rc::default(),
        }
    }
}

impl<M> std::fmt::Debug for Posts<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Posts")
            .field("connected", &self.factory.get().is_some())
            .finish()
    }
}

impl<M: Send + 'static> Posts<M> {
    pub fn new() -> Posts<M> {
        Posts::default()
    }

    /// Called once by the setup of `run`.
    pub fn connect(&self, sender: impl Poster<M>) {
        self.connect_with(move || {
            let sender = sender.clone();
            Box::new(move |message| sender.post(message))
        });
    }

    /// [`Posts::connect`] over any way of posting that says whether the loop
    /// took the message.
    pub fn connect_with(&self, factory: impl Fn() -> Delivery<M> + 'static) {
        // Set once, here: it cannot be set already.
        let _ = self.factory.set(Rc::new(factory));
    }

    /// Whether the loop runs, so there is somewhere to send results.
    pub fn connected(&self) -> bool {
        self.factory.get().is_some()
    }

    /// A way to post for one worker, or `None` before the loop runs.
    pub fn delivery(&self) -> Option<Delivery<M>> {
        self.factory.get().map(|factory| factory())
    }
}

/// Runs `body` on a new thread named `name` with `delivery`; `hold` lives
/// until the thread ends or unwinds (a place among the running workers).
///
/// # Errors
///
/// The operating system refused the thread.
pub fn spawn_holding<M, H>(
    name: &str,
    hold: H,
    delivery: Delivery<M>,
    body: impl FnOnce(Delivery<M>) + Send + 'static,
) -> io::Result<()>
where
    M: 'static,
    H: Send + 'static,
{
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let _hold = hold;
            body(delivery);
        })
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use super::*;

    #[test]
    fn a_worker_s_result_is_posted_wrapped() {
        let (tx, rx) = mpsc::channel();
        let handle = run_worker(
            "demo-worker",
            || 20 + 22,
            |value: i32| value * 2,
            move |message| {
                let _ = tx.send(message);
            },
        );
        assert!(handle.is_ok());
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(84));
    }

    #[test]
    fn the_thread_carries_the_name_it_was_given() {
        let (tx, rx) = mpsc::channel();
        let handle = run_worker(
            "demo-worker",
            || thread::current().name().map(str::to_owned),
            |name| name,
            move |name| {
                let _ = tx.send(name);
            },
        );
        assert!(handle.is_ok());
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)),
            Ok(Some("demo-worker".to_owned()))
        );
    }
}
