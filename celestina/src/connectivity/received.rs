//! The notices of a Bluetooth file that arrived or did not (BT-1): the
//! received file with its open and show-in-folder actions, and the failure
//! when the sender stopped it. Pure: [`Received`] builds the notices and
//! remembers what each of its actions opens; the app posts and opens.

use std::path::{Path, PathBuf};

use celestina_shell::notifications::{
    IconRole, Incoming, NoticeSource, Origin, ShellOrigin, Urgency,
};

use super::TransferEnd;
use crate::copy;

/// The action keys of the received-file notice.
const KEY_OPEN: &str = "open";
const KEY_FOLDER: &str = "folder";
/// How many received files' notices keep their target: the oldest forgets.
const KEPT: usize = 8;
/// Where this producer's slots start, clear of the lock notices' (the
/// agents' own counter starts at 1).
const FIRST_SLOT: u64 = 1 << 32;

/// What a received-file notice's action asks the app to open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    /// The file or the folder, handed to the desktop's opener.
    pub target: PathBuf,
    /// The notice to close once opened.
    pub origin: ShellOrigin,
}

/// The files whose notice is still up, with the slot of each.
#[derive(Debug)]
pub struct Received {
    next_slot: u64,
    kept: Vec<(u64, PathBuf)>,
}

impl Default for Received {
    fn default() -> Self {
        Self {
            next_slot: FIRST_SLOT,
            kept: Vec::new(),
        }
    }
}

fn origin(slot: u64) -> Origin {
    Origin::Shell(ShellOrigin {
        source: NoticeSource::Bluetooth,
        slot,
    })
}

impl Received {
    /// The notice of the file that arrived at `path` under `name`.
    pub fn done(&mut self, name: &str, size: u64, path: &Path) -> Incoming {
        self.next_slot += 1;
        let slot = self.next_slot;
        if self.kept.len() == KEPT {
            self.kept.remove(0);
        }
        self.kept.push((slot, path.to_path_buf()));
        Incoming {
            app_name: copy::BT_NOTICE_APP.to_owned(),
            summary: copy::BT_RECEIVED_TITLE.to_owned(),
            body: copy::bt_received_body(name, size),
            actions: vec![
                KEY_OPEN.to_owned(),
                copy::BT_OPEN_FILE.to_owned(),
                KEY_FOLDER.to_owned(),
                copy::BT_SHOW_IN_FOLDER.to_owned(),
            ],
            urgency: Urgency::Normal,
            expire_timeout: 0,
            origin: origin(slot),
            ..Incoming::default()
        }
    }

    /// The notice of the file that did not arrive. `None` after the
    /// person's own cancel: they know.
    pub fn failed(&mut self, name: &str, alias: &str, end: TransferEnd) -> Option<Incoming> {
        let body = match end {
            TransferEnd::Person => return None,
            TransferEnd::Sender => copy::bt_not_received_body(alias),
            TransferEnd::Broken => copy::bt_not_received_body(""),
            TransferEnd::NotSaved => copy::BT_NOT_SAVED.to_owned(),
        };
        self.next_slot += 1;
        Some(Incoming {
            app_name: copy::BT_NOTICE_APP.to_owned(),
            summary: copy::bt_not_received_title(name),
            body,
            urgency: Urgency::Normal,
            expire_timeout: -1,
            origin: origin(self.next_slot),
            icon_role: Some(IconRole::Warning),
            ..Incoming::default()
        })
    }

    /// What the action `key` of the notice in `slot` opens: the file, or the
    /// folder it is in. `None` for a slot not kept or a key not offered.
    #[must_use]
    pub fn invoked(&self, slot: u64, key: &str) -> Option<Open> {
        let (_, path) = self.kept.iter().find(|(held, _)| *held == slot)?;
        let target = match key {
            KEY_OPEN => path.clone(),
            KEY_FOLDER => path.parent()?.to_path_buf(),
            _ => return None,
        };
        Some(Open {
            target,
            origin: ShellOrigin {
                source: NoticeSource::Bluetooth,
                slot,
            },
        })
    }

    /// The notice in `slot` ended: its file is forgotten.
    pub fn closed(&mut self, slot: u64) {
        self.kept.retain(|(held, _)| *held != slot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot_of(notice: &Incoming) -> u64 {
        match notice.origin {
            Origin::Shell(origin) => origin.slot,
            Origin::Bus => 0,
        }
    }

    #[test]
    fn done_notice_has_open_and_show_in_folder() {
        let mut received = Received::default();
        let path = Path::new("/home/a/Descargas/foto.jpg");
        let notice = received.done("foto.jpg", 3_200_000, path);
        assert_eq!(notice.summary, copy::BT_RECEIVED_TITLE);
        assert_eq!(notice.body, copy::bt_received_body("foto.jpg", 3_200_000));
        assert_eq!(
            notice.actions,
            [
                "open",
                copy::BT_OPEN_FILE,
                "folder",
                copy::BT_SHOW_IN_FOLDER
            ]
        );
        let slot = slot_of(&notice);
        let open = received.invoked(slot, "open").expect("the file");
        assert_eq!(open.target, path);
        let folder = received.invoked(slot, "folder").expect("the folder");
        assert_eq!(folder.target, Path::new("/home/a/Descargas"));
        assert_eq!(received.invoked(slot, "other"), None);
        received.closed(slot);
        assert_eq!(received.invoked(slot, "open"), None, "forgotten");
    }

    #[test]
    fn the_oldest_target_is_forgotten_past_the_cap() {
        let mut received = Received::default();
        let slots: Vec<u64> = (0..=KEPT)
            .map(|i| slot_of(&received.done("f", 1, Path::new(&format!("/d/{i}")))))
            .collect();
        assert_eq!(received.invoked(slots[0], "open"), None);
        assert!(received.invoked(slots[KEPT], "open").is_some());
    }

    #[test]
    fn a_failure_says_who_ended_it_and_a_cancel_says_nothing() {
        let mut received = Received::default();
        assert!(received
            .failed("foto.jpg", "Pixel 8", TransferEnd::Person)
            .is_none());
        let notice = received
            .failed("foto.jpg", "Pixel 8", TransferEnd::Sender)
            .expect("notice");
        assert_eq!(notice.summary, copy::bt_not_received_title("foto.jpg"));
        assert_eq!(notice.body, copy::bt_not_received_body("Pixel 8"));
        assert_eq!(notice.icon_role, Some(IconRole::Warning));
        let notice = received
            .failed("foto.jpg", "", TransferEnd::Sender)
            .expect("notice");
        assert_eq!(notice.body, copy::bt_not_received_body(""));
        // What the sender did not do is not laid on it.
        for (end, body) in [
            (TransferEnd::Broken, copy::bt_not_received_body("")),
            (TransferEnd::NotSaved, copy::BT_NOT_SAVED.to_owned()),
        ] {
            let notice = received.failed("foto.jpg", "Pixel 8", end);
            assert_eq!(notice.expect("notice").body, body);
        }
    }
}
