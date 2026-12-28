//! Running downloads as live notices on the shell's Island, and the Cancel
//! pressed on one.

use berilo_engine::{DownloadId, EngineEvent};
use celestina_app::Sender;

use crate::{
    copy,
    downloads::live::{self, LiveNotice, Notice, Words},
    guard::Task,
};

use super::{Browser, Host, Message};

const WORDS: Words = Words {
    nameless: copy::DL_LIVE_NAMELESS,
    unknown_size: copy::DL_LIVE_UNKNOWN_SIZE,
    cancel: copy::DL_CANCEL,
    progress: copy::dl_live_progress,
};

/// The bus client, whose presses come back to the window's loop.
fn client(sender: Sender<Message>) -> LiveNotice {
    let pressed = move |tag: u64, key: &str| {
        if let (live::CANCEL, Ok(id)) = (key, u32::try_from(tag)) {
            // A loop that is gone has nothing left to cancel.
            let _ = sender.send(Message::LiveCancel(DownloadId(id)));
        }
    };
    LiveNotice::spawn(copy::APP_NAME, crate::APP_ID, Box::new(pressed))
}

impl<E: Host> Browser<E> {
    /// Says what `events` did to the downloads of the window handled now.
    pub(super) fn publish_downloads(&mut self, events: &[EngineEvent]) {
        let Some(sender) = &self.sender else { return };
        for event in events {
            if let EngineEvent::Closed { view } = event {
                let tags = self.live_shown.closed(*view);
                if let Some(client) = &self.live {
                    tags.into_iter().for_each(|tag| client.end(tag));
                }
                continue;
            }
            let EngineEvent::Download {
                view, id, state, ..
            } = event
            else {
                continue;
            };
            let tag = u64::from(id.0);
            match live::notice(*id, state, &self.guard.downloads.rows, &WORDS) {
                Notice::Show(face) => {
                    self.live_shown.show(tag, *view);
                    self.live
                        .get_or_insert_with(|| client(sender.clone()))
                        .show(tag, face);
                }
                Notice::End => {
                    self.live_shown.end(tag);
                    if let Some(client) = &self.live {
                        client.end(tag);
                    }
                }
                Notice::Keep => {}
            }
        }
    }

    /// The same way as the list's Cancel button; the engine holds the
    /// downloads of every window.
    pub(super) fn cancel_from_notice(&mut self, id: DownloadId) {
        let _no_effects = self.run_tasks(vec![Task::CancelDownload(id)]);
    }
}
