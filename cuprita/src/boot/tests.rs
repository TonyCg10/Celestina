//! The Arranque section on the in-memory backing: the page's handlers and the
//! worker's engine run in the test's thread (`Bench::pump` is its turn).
//!
//! language-contract: allow-non-english, the assertions quote the Spanish copy.

use std::sync::mpsc::{channel, Receiver};

use celestina_app_pieces::{cancel_key, confirm_key};
use celestina_ui::{Key, UiEvent};
use cuprita_core::boot::Snapshot;

use super::{
    delete_key, save_key, unpin_key, use_key, worker, worker::Command, worker::Memory, Ask, Link,
    Page, PREFIX,
};
use crate::{
    section::{Reaction, SectionMessage, SectionView},
    worker::Workers,
};

const OLD: &str = "niri.pre-popup-glass-20261227";
const BROKEN: &str = "niri.pre-u12-20261220";

struct Bench {
    page: Page,
    backing: Memory,
    commands: Receiver<Command>,
    ran: Vec<Command>,
    notices: Vec<String>,
}

impl Bench {
    fn new(snapshot: Snapshot) -> Bench {
        let (sender, commands) = channel();
        let mut bench = Bench {
            page: Page::linked_to(Link::new(sender), 1, Workers::new()),
            backing: Memory(snapshot),
            commands,
            ran: Vec::new(),
            notices: Vec::new(),
        };
        bench.page.shown();
        bench.pump();
        bench
    }

    fn pump(&mut self) {
        while let Ok(command) = self.commands.try_recv() {
            for msg in worker::run(&mut self.backing, 1, &command) {
                if let Some(notice) = self.page.message(SectionMessage::Boot(msg)) {
                    self.notices.push(notice.text);
                }
            }
            self.ran.push(command);
        }
    }

    fn click(&mut self, key: Key) -> Reaction {
        let reaction = self.page.event(UiEvent::Click(key));
        self.pump();
        reaction
    }

    /// The last read; an unread page answers as an empty machine would.
    fn snapshot(&self) -> Snapshot {
        assert!(self.page.state().snapshot.is_some(), "nothing was read");
        self.page
            .state()
            .snapshot
            .clone()
            .unwrap_or_else(worker::sample)
    }
}

#[test]
fn delete_asks_before_it_sends_anything() {
    let mut bench = Bench::new(worker::sample());
    bench.click(delete_key(OLD));
    assert!(matches!(bench.page.ask(), Some(Ask::Delete(name, _)) if name == OLD));
    assert!(bench.page.modal_open());
    assert_eq!(bench.ran, [Command::Refresh]);
    bench.click(cancel_key(PREFIX));
    assert_eq!(bench.ran, [Command::Refresh]);
    bench.click(delete_key(OLD));
    bench.click(confirm_key(PREFIX));
    assert!(matches!(bench.ran.last(), Some(Command::Delete(name, _)) if name == OLD));
    assert_eq!(bench.snapshot().old.len(), 1);
    assert_eq!(bench.notices, ["Copia borrada · 143 MiB libres"]);
}

#[test]
fn choosing_a_copy_pins_it_and_unpin_releases_it() {
    let mut bench = Bench::new(worker::sample());
    bench.click(use_key(OLD));
    bench.click(confirm_key(PREFIX));
    assert!(bench.snapshot().pinned);
    bench.click(unpin_key());
    assert!(!bench.snapshot().pinned);
}

#[test]
fn a_broken_copy_cannot_be_chosen() {
    let mut bench = Bench::new(worker::sample());
    assert_eq!(bench.click(use_key(BROKEN)), Reaction::No);
    assert_eq!(bench.page.ask(), None);
}

#[test]
fn saving_is_off_when_the_current_copy_is_the_backup() {
    let mut snapshot = worker::sample();
    snapshot.same = true;
    let mut bench = Bench::new(snapshot);
    assert_eq!(bench.click(save_key()), Reaction::No);
}

#[test]
fn a_refusal_shows_until_the_next_command() {
    let mut bench = Bench::new(worker::sample());
    bench.click(delete_key(OLD));
    bench.backing.0.old.retain(|copy| copy.name != OLD);
    bench.click(confirm_key(PREFIX));
    assert_eq!(
        bench.page.state().refused.as_deref(),
        Some("Esa copia ya no está")
    );
    bench.click(delete_key(BROKEN));
    bench.click(confirm_key(PREFIX));
    assert_eq!(bench.page.state().refused, None);
}

#[test]
fn a_dialog_about_a_copy_that_went_closes() {
    let mut bench = Bench::new(worker::sample());
    bench.click(delete_key(OLD));
    bench.backing.0.old.clear();
    bench.page.shown();
    bench.pump();
    assert_eq!(bench.page.ask(), None);
}

#[test]
fn a_lost_worker_shows_the_error_and_no_status_before_a_read_says_so() {
    let mut bench = Bench::new(worker::sample());
    assert_eq!(bench.page.status(), None);
    bench
        .page
        .message(SectionMessage::Boot(super::Msg::Lost { epoch: 1 }));
    assert!(bench.page.state().broken);
    assert!(bench.page.status().is_some());
}

#[test]
fn dates_and_names_read_as_the_preview_writes_them() {
    use crate::copy;
    assert_eq!(copy::boot_date("2026-12-27T18:03", false), "27 dic, 18:03");
    assert_eq!(copy::boot_name(OLD), "popup-glass");
    assert_eq!(copy::boot_date("", true), "fecha desconocida");
}

#[test]
fn a_copy_replaced_while_the_dialog_is_open_is_not_touched() {
    let mut bench = Bench::new(worker::sample());
    bench.click(delete_key(OLD));
    bench.backing.0.old[0].id.inode = 99;
    bench.click(confirm_key(PREFIX));
    assert_eq!(bench.snapshot().old.len(), 2);
    assert_eq!(
        bench.page.state().refused.as_deref(),
        Some("Esa copia cambió; revísala de nuevo")
    );
}
