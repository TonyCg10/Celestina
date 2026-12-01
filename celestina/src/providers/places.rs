//! The place search worker (CEL-I-023): the weather's other request, made
//! only when the person pressed Enter on the Island's place field.
//!
//! `celestina_shell::places` owns every rule: what a request may carry and
//! what an answer must look like to be believed. This module only performs
//! the request, through the weather worker's `curl` fetcher (the same
//! options, the same limits), one at a time on a thread of its own, so a
//! slow answer never holds the weather up.
//!
//! The worker asks nothing until the Island hands it a search. Of a burst of
//! searches only the last is asked: the person already moved on from the
//! others.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::time::Duration;

use celestina_shell::places::{read, search_url, Place, MAX_RESPONSE_BYTES};
use celestina_wayland::Sender;

use super::weather::{CurlFetch, Fetch, Refused};
use super::Worker;
use crate::message::Message;

/// How often the worker looks at its queue and the shutdown flag.
const POLL: Duration = Duration::from_millis(100);
/// Searches that may wait for the worker.
const QUEUE: usize = 4;

/// What became of one search.
#[derive(Clone, PartialEq, Eq)]
pub struct Answer {
    /// The id the search was asked with; the Island drops an answer that is
    /// not for its latest.
    pub id: u64,
    /// The places found (none is a search that found nothing); `None` when
    /// the request failed or the answer was not a list of places.
    pub places: Option<Vec<Place>>,
}

impl std::fmt::Debug for Answer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // What was found stays out of logs: a chosen place is where the
        // person is.
        formatter
            .debug_struct("Answer")
            .field("id", &self.id)
            .field("places", &self.places.as_ref().map(Vec::len))
            .finish()
    }
}

struct Search {
    id: u64,
    typed: String,
}

/// The loop's handle on the worker: the bounded queue of searches.
#[derive(Clone)]
pub struct PlacesProvider {
    searches: SyncSender<Search>,
}

impl std::fmt::Debug for PlacesProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // What was typed stays out of logs.
        formatter
            .debug_struct("PlacesProvider")
            .finish_non_exhaustive()
    }
}

impl PlacesProvider {
    /// Asks the worker to search for `typed`, answering with `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::Busy`] when [`QUEUE`] searches already wait,
    /// [`Refused::Gone`] when the worker has stopped.
    pub fn search(&self, id: u64, typed: String) -> Result<(), Refused> {
        match self.searches.try_send(Search { id, typed }) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(Refused::Busy),
            Err(TrySendError::Disconnected(_)) => Err(Refused::Gone),
        }
    }
}

/// Starts the worker with the real fetcher, publishing into `sender`.
///
/// # Errors
///
/// The failure to start the thread.
pub fn spawn(
    sender: Sender<Message>,
    shutdown: &Arc<AtomicBool>,
) -> io::Result<(PlacesProvider, Worker)> {
    spawn_with(
        CurlFetch::new(shutdown).with_max_bytes(MAX_RESPONSE_BYTES),
        shutdown,
        move |answer| sender.send(Message::Places(answer)).is_ok(),
    )
}

/// [`spawn`] with its fetcher and sink given; `publish` returns whether the
/// answer was accepted (false ends the worker).
///
/// # Errors
///
/// The failure to start the thread.
pub fn spawn_with(
    fetch: impl Fetch + 'static,
    shutdown: &Arc<AtomicBool>,
    publish: impl FnMut(Answer) -> bool + Send + 'static,
) -> io::Result<(PlacesProvider, Worker)> {
    let (searches, queue) = mpsc::sync_channel(QUEUE);
    let flag = Arc::clone(shutdown);
    let worker = Worker::spawn("places", shutdown, move || {
        run(fetch, &queue, &flag, publish);
    })?;
    Ok((PlacesProvider { searches }, worker))
}

fn run(
    mut fetch: impl Fetch,
    queue: &Receiver<Search>,
    shutdown: &AtomicBool,
    mut publish: impl FnMut(Answer) -> bool,
) {
    loop {
        if shutdown.load(Ordering::Acquire) {
            return;
        }
        match queue.recv_timeout(POLL) {
            Ok(first) => {
                // Only the last of a burst is asked; the ones it passed over
                // fail at once, so whoever asked is never left waiting.
                let mut passed = Vec::new();
                let mut last = first;
                for next in queue.try_iter().take(QUEUE) {
                    passed.push(std::mem::replace(&mut last, next).id);
                }
                for id in passed {
                    if !publish(Answer { id, places: None }) {
                        return;
                    }
                }
                if !publish(answer(&mut fetch, last)) {
                    tracing::debug!("places: the loop is gone; the worker stops");
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// One search: nothing typed finds nothing without asking; otherwise one
/// request, whose failure and unreadable answer are the same thing.
fn answer(fetch: &mut impl Fetch, search: Search) -> Answer {
    let places = match search_url(&search.typed) {
        None => Some(Vec::new()),
        Some(url) => fetch.get(&url).as_deref().and_then(read),
    };
    Answer {
        id: search.id,
        places,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::atomic::AtomicUsize;

    const WAIT: Duration = Duration::from_secs(5);

    /// Answers from a script, recording every URL asked for.
    struct Scripted {
        answers: VecDeque<Option<Vec<u8>>>,
        asked: Arc<std::sync::Mutex<Vec<String>>>,
    }

    impl Fetch for Scripted {
        fn get(&mut self, url: &str) -> Option<Vec<u8>> {
            self.asked.lock().expect("the log").push(url.to_owned());
            self.answers.pop_front().flatten()
        }
    }

    fn scripted(
        answers: impl IntoIterator<Item = Option<Vec<u8>>>,
    ) -> (Scripted, Arc<std::sync::Mutex<Vec<String>>>) {
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let fetch = Scripted {
            answers: answers.into_iter().collect(),
            asked: Arc::clone(&asked),
        };
        (fetch, asked)
    }

    const MADRID: &[u8] = br#"{"results":[{"name":"Madrid","latitude":40.4165,"longitude":-3.70256,"country":"Spain"}]}"#;

    #[test]
    fn a_search_asks_once_for_what_was_typed_and_answers_with_its_id() {
        let (mut fetch, asked) = scripted([Some(MADRID.to_vec())]);
        let got = answer(
            &mut fetch,
            Search {
                id: 7,
                typed: "Madrid".to_owned(),
            },
        );
        assert_eq!(got.id, 7);
        let places = got.places.expect("places");
        assert_eq!(places.len(), 1);
        assert_eq!(places[0].location.label, "Madrid");
        assert_eq!(
            *asked.lock().expect("the log"),
            vec![search_url("Madrid").expect("a url")]
        );
    }

    #[test]
    fn nothing_typed_asks_nothing_and_finds_nothing() {
        let (mut fetch, asked) = scripted([]);
        let got = answer(
            &mut fetch,
            Search {
                id: 1,
                typed: "  \u{7} ".to_owned(),
            },
        );
        assert_eq!(got.places, Some(Vec::new()));
        assert!(asked.lock().expect("the log").is_empty());
    }

    #[test]
    fn a_failed_request_and_a_hostile_answer_are_the_same_failure() {
        for reply in [
            None,
            Some(b"<html>captive portal</html>".to_vec()),
            Some(vec![b' '; MAX_RESPONSE_BYTES + 1]),
        ] {
            let (mut fetch, _) = scripted([reply]);
            let got = answer(
                &mut fetch,
                Search {
                    id: 2,
                    typed: "Madrid".to_owned(),
                },
            );
            assert_eq!(got.places, None);
        }
        // A search that found nothing is not a failure.
        let (mut fetch, _) = scripted([Some(br#"{"generationtime_ms":0.1}"#.to_vec())]);
        let got = answer(
            &mut fetch,
            Search {
                id: 3,
                typed: "Zzzq".to_owned(),
            },
        );
        assert_eq!(got.places, Some(Vec::new()));
    }

    #[test]
    fn the_running_worker_answers_and_asks_nothing_before_it_is_asked() {
        let (published, received) = mpsc::channel();
        let shutdown = Arc::new(AtomicBool::new(false));
        let (fetch, asked) = scripted([Some(MADRID.to_vec())]);
        let (provider, worker) = spawn_with(fetch, &shutdown, move |answer| {
            published.send(answer).is_ok()
        })
        .expect("the worker starts");

        // Idle: no request, however long it waits.
        assert!(received.recv_timeout(Duration::from_millis(350)).is_err());
        assert!(asked.lock().expect("the log").is_empty());

        provider.search(9, "Madrid".to_owned()).expect("queued");
        let got = received.recv_timeout(WAIT).expect("an answer");
        assert_eq!(got.id, 9);
        assert_eq!(got.places.map(|places| places.len()), Some(1));
        worker.join();
    }

    #[test]
    fn of_a_burst_only_the_last_search_is_asked() {
        // The worker is held on its first search while three more queue up.
        struct Gated {
            calls: Arc<AtomicUsize>,
            gate: Receiver<()>,
            urls: Arc<std::sync::Mutex<Vec<String>>>,
        }
        impl Fetch for Gated {
            fn get(&mut self, url: &str) -> Option<Vec<u8>> {
                self.urls.lock().expect("the log").push(url.to_owned());
                if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    self.gate.recv_timeout(WAIT).ok()?;
                }
                Some(MADRID.to_vec())
            }
        }
        let (open, gate) = mpsc::channel();
        let (published, received) = mpsc::channel();
        let shutdown = Arc::new(AtomicBool::new(false));
        let urls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let calls = Arc::new(AtomicUsize::new(0));
        let (provider, worker) = spawn_with(
            Gated {
                calls: Arc::clone(&calls),
                gate,
                urls: Arc::clone(&urls),
            },
            &shutdown,
            move |answer| published.send(answer).is_ok(),
        )
        .expect("the worker starts");

        provider.search(1, "a".to_owned()).expect("queued");
        while calls.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        for (id, typed) in [(2, "b"), (3, "c"), (4, "d")] {
            provider.search(id, typed.to_owned()).expect("queued");
        }
        open.send(()).expect("the first request waits");
        assert_eq!(received.recv_timeout(WAIT).expect("the first").id, 1);
        // The two passed over fail at once; only the last is answered.
        for id in [2, 3] {
            let passed = received.recv_timeout(WAIT).expect("a failure");
            assert_eq!((passed.id, passed.places), (id, None));
        }
        let last = received.recv_timeout(WAIT).expect("the last");
        assert_eq!(last.id, 4);
        assert!(last.places.is_some());
        assert_eq!(calls.load(Ordering::SeqCst), 2, "b and c were never asked");
        worker.join();
    }

    #[test]
    fn a_full_queue_is_busy_and_a_dropped_one_is_gone() {
        let (searches, queue) = mpsc::sync_channel(1);
        let provider = PlacesProvider { searches };
        assert_eq!(provider.search(1, "a".to_owned()), Ok(()));
        assert_eq!(provider.search(2, "b".to_owned()), Err(Refused::Busy));
        drop(queue);
        assert_eq!(provider.search(3, "c".to_owned()), Err(Refused::Gone));
    }
}
