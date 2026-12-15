//! How an application runs a blocking call: on a thread of its own,
//! publishing the result through the window's [`Sender`] as the
//! application's message (the base's one loop with workers). The thread's
//! name is the application's.

use std::{io, thread};

use crate::Sender;

/// Runs `work` on a new thread named `name` and sends `wrap(result)` through
/// `sender`. The window being gone is not an error: nobody is left to tell.
///
/// # Errors
///
/// The operating system refused the thread.
pub fn spawn_worker<T, M>(
    name: &str,
    sender: &Sender<M>,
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
