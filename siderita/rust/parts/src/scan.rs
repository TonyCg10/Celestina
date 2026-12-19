//! Where folder scans run: one `siderita_core` scan worker per tab, posting
//! each answer to the window's loop as a message, and the 500 ms timer of the
//! loading notice. Tests run scans inline instead and pump their answers.

use std::{
    collections::{hash_map::Entry, HashMap, VecDeque},
    thread,
};

use celestina_app::worker::{run_worker, Posts};
use siderita_core::{scan_directory, ScanExecutor, ScanRequest, ScanResult};

use crate::{
    folder::{TabId, LOADING_NOTICE_AFTER},
    message::Message,
};

/// The workers could not take a scan (the loop is not running yet, or the
/// system refused a thread).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanUnavailable;

#[derive(Debug)]
pub enum Scans {
    /// The window's loop: one executor per tab, made on its first scan.
    Workers {
        posts: Posts<Message>,
        executors: HashMap<TabId, ScanExecutor>,
    },
    /// Tests: the scan runs on submit and its answer waits to be pumped.
    Inline { done: VecDeque<(TabId, ScanResult)> },
}

impl Scans {
    pub fn workers(posts: Posts<Message>) -> Scans {
        Scans::Workers {
            posts,
            executors: HashMap::new(),
        }
    }

    pub fn inline() -> Scans {
        Scans::Inline {
            done: VecDeque::new(),
        }
    }

    /// Hands `request` to `tab`'s worker.
    pub fn submit(&mut self, tab: TabId, request: ScanRequest) -> Result<(), ScanUnavailable> {
        match self {
            Scans::Inline { done } => {
                done.push_back((tab, scan_directory(&request)));
                Ok(())
            }
            Scans::Workers { posts, executors } => {
                if let Entry::Vacant(slot) = executors.entry(tab) {
                    let delivery = posts.delivery().ok_or(ScanUnavailable)?;
                    let executor = ScanExecutor::new(move |result| {
                        // A loop that is gone has nobody to tell.
                        let _ = delivery(Message::Scanned(tab, Box::new(result)));
                    })
                    .map_err(|error| {
                        eprintln!("siderita-rust: {error}");
                        ScanUnavailable
                    })?;
                    slot.insert(executor);
                }
                executors
                    .get(&tab)
                    .ok_or(ScanUnavailable)?
                    .submit(request)
                    .map_err(|_| ScanUnavailable)
            }
        }
    }

    /// Asks the loop to check `tab`'s loading notice once its delay passed.
    pub fn remind(&self, tab: TabId) {
        let Scans::Workers { posts, .. } = self else {
            return;
        };
        let Some(delivery) = posts.delivery() else {
            return;
        };
        let started = run_worker(
            "siderita-reading",
            || thread::sleep(LOADING_NOTICE_AFTER),
            move |()| Message::Reading(tab),
            move |message| {
                let _ = delivery(message);
            },
        );
        if let Err(error) = started {
            eprintln!("siderita-rust: no loading timer: {error}");
        }
    }

    /// `tab` closed: its worker stops.
    pub fn close(&mut self, tab: TabId) {
        if let Scans::Workers { executors, .. } = self {
            executors.remove(&tab);
        }
    }

    /// The next inline answer (tests).
    pub fn take_inline(&mut self) -> Option<(TabId, ScanResult)> {
        match self {
            Scans::Inline { done } => done.pop_front(),
            Scans::Workers { .. } => None,
        }
    }
}
