//! The phone's SMS as the app reads it: one snapshot of the conversation
//! list and the open thread.

use crate::devices::{self, Conversation, Message};

/// What the messages page shows; equal snapshots change nothing on screen.
#[derive(Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub conversations: Vec<Conversation>,
    pub thread: Option<(u64, Vec<Message>)>,
}

/// Reads the conversations and, when `open_thread` is set, that thread; a
/// thread that fails to read shows empty. Blocks: run it off the GUI thread.
pub fn read_snapshot(device: &str, open_thread: Option<u64>) -> Result<Snapshot, String> {
    let conversations = devices::sms_conversations(device);
    let thread = open_thread.map(|t| (t, devices::sms_thread(device, t).unwrap_or_default()));
    conversations.map(|conversations| Snapshot {
        conversations,
        thread,
    })
}
