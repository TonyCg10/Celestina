//! The one Bluetooth ask the agents wait on, as the app sees it, and what a
//! locked session does with it: every new ask is answered no and recorded,
//! the open one is answered no at lock time, and unlock turns the records
//! into notices (BT-1; lock refusals).
//!
//! One ask is open at a time, shown or parked by the Island: while an agent
//! waits on it, the other agent's ask is refused, so a file sent during a
//! pairing neither cancels nor hides it.
//! [`Asks`] decides; the app carries out the [`Reply`] it returns.

use celestina_shell::bluetooth_files::{LockNotice, LockRecords, Refused};
use celestina_shell::connectivity::BtAddress;
use celestina_shell::notifications::{Incoming, NoticeSource, Origin, ShellOrigin, Urgency};

use super::pairing::{AskAgent, PairingAnswer, PairingAsk};
use crate::copy;

/// What to tell the agent that waits.
#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    /// The pairing agent's answer to the request numbered `request` of
    /// `device`.
    Pairing {
        device: BtAddress,
        request: u64,
        answer: PairingAnswer,
    },
    /// Refuse the incoming file numbered `push` of `device`.
    Push { device: BtAddress, push: u64 },
    /// Stop the pairing of `device` that displays a passkey and waits for
    /// no answer.
    CancelPair(BtAddress),
}

/// The ask in force and the refusals of a locked session.
#[derive(Debug, Default)]
pub struct Asks {
    /// The ask an agent waits on, from its arrival until it is answered,
    /// withdrawn or refused.
    open: Option<PairingAsk>,
    locked: bool,
    records: LockRecords,
    /// Tells two notices of the shell's apart.
    next_slot: u64,
}

impl Asks {
    /// An ask arrives (or its service withdraws the open one). `Some` is the
    /// reply to send at once, and the ask is not shown: the session is locked
    /// (the refusal is recorded), or the other agent's ask is open.
    /// `alias_of` names a device for the record.
    pub fn arrive(
        &mut self,
        ask: &PairingAsk,
        alias_of: impl Fn(&BtAddress) -> String,
    ) -> Option<Reply> {
        let open_agent = self.open.as_ref().map(PairingAsk::agent);
        if let PairingAsk::Withdrawn(agent) = ask {
            if open_agent == Some(*agent) {
                self.open = None;
            }
            return None;
        }
        if self.locked {
            return self.refuse(ask, &alias_of);
        }
        if open_agent.is_some_and(|agent| agent != ask.agent()) {
            return refusal_of(ask);
        }
        if !matches!(ask, PairingAsk::Passkey { .. }) {
            self.open = Some(ask.clone());
        } else if self.open.as_ref().and_then(PairingAsk::device) == ask.device() {
            // A displayed passkey waits for no answer: nothing to answer
            // later. Another device's question still waits for its own.
            self.open = None;
        }
        None
    }

    /// The number of the pairing request of `device` that is open: what an
    /// answer for it names.
    #[must_use]
    pub fn pairing_request(&self, device: &BtAddress) -> Option<u64> {
        let open = self.open.as_ref()?;
        open.request().filter(|_| open.device() == Some(device))
    }

    /// The person answered, or the Island gave up, `agent`'s ask of `device`.
    pub fn answered(&mut self, agent: AskAgent, device: &BtAddress) {
        if self
            .open
            .as_ref()
            .is_some_and(|open| open.agent() == agent && open.device() == Some(device))
        {
            self.open = None;
        }
    }

    /// The session locked: the open ask, shown or parked, is refused.
    /// Repeating it changes nothing.
    pub fn lock(&mut self, alias_of: impl Fn(&BtAddress) -> String) -> Option<Reply> {
        if std::mem::replace(&mut self.locked, true) {
            return None;
        }
        let open = self.open.take()?;
        self.refuse(&open, &alias_of)
    }

    /// The session unlocked: one notice per refusal, five at most and then
    /// one for the rest.
    pub fn session_open(&mut self) -> Vec<Incoming> {
        self.locked = false;
        self.records
            .drain()
            .into_iter()
            .map(|notice| self.notice(&notice))
            .collect()
    }

    fn refuse(
        &mut self,
        ask: &PairingAsk,
        alias_of: &impl Fn(&BtAddress) -> String,
    ) -> Option<Reply> {
        let reply = refusal_of(ask)?;
        let (alias, what) = match ask {
            PairingAsk::Push(push) => (push.alias.clone(), Refused::File(push.name.clone())),
            PairingAsk::Service { device, .. } => (alias_of(device), Refused::Service),
            _ => (alias_of(ask.device()?), Refused::Pairing),
        };
        self.records.push(&alias, what);
        Some(reply)
    }

    fn notice(&mut self, notice: &LockNotice) -> Incoming {
        self.next_slot += 1;
        let body = match notice {
            LockNotice::Record(record) => copy::bt_locked_body(&record.alias, &record.what),
            LockNotice::More(n) => copy::bt_locked_more(*n),
        };
        Incoming {
            app_name: copy::BT_NOTICE_APP.to_owned(),
            summary: copy::BT_LOCKED_TITLE.to_owned(),
            body,
            urgency: Urgency::Normal,
            expire_timeout: -1,
            origin: Origin::Shell(ShellOrigin {
                source: NoticeSource::Bluetooth,
                slot: self.next_slot,
            }),
            ..Incoming::default()
        }
    }
}

/// The no each kind of ask takes; `None` for a withdrawal.
fn refusal_of(ask: &PairingAsk) -> Option<Reply> {
    let device = ask.device()?.clone();
    Some(match ask {
        PairingAsk::Push(push) => Reply::Push {
            device,
            push: push.push,
        },
        PairingAsk::Passkey { .. } => Reply::CancelPair(device),
        PairingAsk::Pin { .. } => Reply::Pairing {
            device,
            request: ask.request()?,
            answer: PairingAnswer::Cancel,
        },
        _ => Reply::Pairing {
            device,
            request: ask.request()?,
            answer: PairingAnswer::No,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectivity::pairing::PushAsk;
    use celestina_shell::bluetooth_files::{FileKind, ServiceName};

    fn address(raw: &str) -> BtAddress {
        BtAddress::parse(raw).expect("address")
    }

    fn alias(device: &BtAddress) -> String {
        format!("Device {}", &device.as_str()[15..])
    }

    fn push(name: &str) -> PairingAsk {
        PairingAsk::Push(PushAsk {
            push: 0,
            device: address("AA:BB:CC:00:00:02"),
            alias: "Phone".to_owned(),
            name: name.to_owned(),
            size: Some(10),
            kind: FileKind::Image,
        })
    }

    #[test]
    fn a_passkey_of_another_device_leaves_the_open_question_waiting() {
        let (phone, keyboard) = (address("AA:BB:CC:00:00:02"), address("AA:BB:CC:00:00:03"));
        let mut asks = Asks::default();
        asks.arrive(
            &PairingAsk::Pin {
                device: phone.clone(),
                request: 4,
            },
            alias,
        );
        let passkey = |device: &BtAddress| PairingAsk::Passkey {
            device: device.clone(),
            passkey: 1,
        };
        asks.arrive(&passkey(&keyboard), alias);
        assert_eq!(
            asks.lock(alias),
            Some(Reply::Pairing {
                device: phone.clone(),
                request: 4,
                answer: PairingAnswer::Cancel,
            })
        );
        // The same device's moves on from its question.
        let mut asks = Asks::default();
        asks.arrive(
            &PairingAsk::Pin {
                device: phone.clone(),
                request: 4,
            },
            alias,
        );
        asks.arrive(&passkey(&phone), alias);
        assert_eq!(asks.lock(alias), None);
    }

    #[test]
    fn an_answer_names_the_open_request_of_its_device() {
        let (phone, keyboard) = (address("AA:BB:CC:00:00:02"), address("AA:BB:CC:00:00:03"));
        let mut asks = Asks::default();
        assert_eq!(asks.pairing_request(&phone), None);
        asks.arrive(
            &PairingAsk::Pin {
                device: phone.clone(),
                request: 4,
            },
            alias,
        );
        assert_eq!(asks.pairing_request(&phone), Some(4));
        assert_eq!(asks.pairing_request(&keyboard), None);
        asks.arrive(&PairingAsk::Withdrawn(AskAgent::Pairing), alias);
        assert_eq!(asks.pairing_request(&phone), None);
        // A file's ask is no pairing request.
        asks.arrive(&push("foto.jpg"), alias);
        assert_eq!(asks.pairing_request(&phone), None);
    }

    #[test]
    fn lock_answers_open_and_parked_asks_no() {
        let mut asks = Asks::default();
        let phone = address("AA:BB:CC:00:00:02");
        // An ask the Island shows or parks is the open one.
        assert_eq!(
            asks.arrive(
                &PairingAsk::Authorize {
                    device: phone.clone(),
                    request: 4,
                },
                alias
            ),
            None
        );
        assert_eq!(
            asks.lock(alias),
            Some(Reply::Pairing {
                device: phone.clone(),
                request: 4,
                answer: PairingAnswer::No,
            })
        );
        // Locking again says nothing more; the answer was given once.
        assert_eq!(asks.lock(alias), None);

        let mut asks = Asks::default();
        asks.arrive(&push("foto.jpg"), alias);
        assert_eq!(
            asks.lock(alias),
            Some(Reply::Push {
                device: phone.clone(),
                push: 0
            })
        );

        // A question that was answered before the lock is not answered again.
        let mut asks = Asks::default();
        asks.arrive(
            &PairingAsk::Confirm {
                device: phone.clone(),
                passkey: 123_456,
                request: 4,
            },
            alias,
        );
        asks.answered(AskAgent::Pairing, &phone);
        assert_eq!(asks.lock(alias), None);
        // Nor one BlueZ withdrew.
        let mut asks = Asks::default();
        asks.arrive(
            &PairingAsk::Pin {
                device: phone.clone(),
                request: 4,
            },
            alias,
        );
        asks.arrive(&PairingAsk::Withdrawn(AskAgent::Pairing), alias);
        assert_eq!(asks.lock(alias), None);
        // A PIN is cancelled; a displayed passkey is the Island's to report.
        let mut asks = Asks::default();
        asks.arrive(
            &PairingAsk::Pin {
                device: phone.clone(),
                request: 4,
            },
            alias,
        );
        assert_eq!(
            asks.lock(alias),
            Some(Reply::Pairing {
                device: phone.clone(),
                request: 4,
                answer: PairingAnswer::Cancel,
            })
        );
        let mut asks = Asks::default();
        asks.arrive(
            &PairingAsk::Passkey {
                device: phone,
                passkey: 1,
            },
            alias,
        );
        assert_eq!(asks.lock(alias), None);
    }

    #[test]
    fn a_push_while_locked_is_rejected_and_recorded() {
        let mut asks = Asks::default();
        assert_eq!(asks.lock(alias), None);
        assert_eq!(
            asks.arrive(&push("foto.jpg"), alias),
            Some(Reply::Push {
                device: address("AA:BB:CC:00:00:02"),
                push: 0
            })
        );
        // Nothing is left open: unlocking asks nothing of the agents.
        let notices = asks.session_open();
        assert_eq!(notices.len(), 1);
        assert_eq!(
            notices[0].body,
            "Phone intent\u{f3} enviarte foto.jpg. Se rechaz\u{f3}."
        );
        // Pairing and service asks are refused and recorded too.
        let phone = address("AA:BB:CC:00:00:02");
        asks.lock(alias);
        let service = PairingAsk::Service {
            device: phone.clone(),
            service: ServiceName::Audio,
            uuid: "110d".to_owned(),
            request: 4,
        };
        assert!(matches!(
            asks.arrive(&service, alias),
            Some(Reply::Pairing {
                answer: PairingAnswer::No,
                ..
            })
        ));
        assert!(matches!(
            asks.arrive(
                &PairingAsk::Authorize {
                    device: phone.clone(),
                    request: 4,
                },
                alias
            ),
            Some(Reply::Pairing {
                answer: PairingAnswer::No,
                ..
            })
        ));
        let bodies: Vec<String> = asks.session_open().into_iter().map(|n| n.body).collect();
        assert_eq!(
            bodies,
            [
                "Device 02 pidi\u{f3} un servicio. Se rechaz\u{f3}.",
                "Device 02 pidi\u{f3} emparejarse. Se rechaz\u{f3}.",
            ]
        );
    }

    #[test]
    fn a_file_during_a_pairing_is_refused_and_leaves_it_open() {
        let mut asks = Asks::default();
        let phone = address("AA:BB:CC:00:00:02");
        asks.arrive(
            &PairingAsk::Authorize {
                device: phone.clone(),
                request: 4,
            },
            alias,
        );
        assert_eq!(
            asks.arrive(&push("foto.jpg"), alias),
            Some(Reply::Push {
                device: phone.clone(),
                push: 0
            })
        );
        // What the file's agent says next is not about the pairing.
        asks.answered(AskAgent::Files, &phone);
        asks.arrive(&PairingAsk::Withdrawn(AskAgent::Files), alias);
        assert!(matches!(asks.lock(alias), Some(Reply::Pairing { .. })));
        // Only what a locked session refused is told: the pairing.
        assert_eq!(asks.session_open().len(), 1);
    }

    #[test]
    fn unlock_posts_one_notice_per_record() {
        let mut asks = Asks::default();
        asks.lock(alias);
        for n in 0..7 {
            asks.arrive(&push(&format!("f{n}.jpg")), alias);
        }
        let notices = asks.session_open();
        assert_eq!(notices.len(), 6, "five records and one for the rest");
        assert!(notices
            .iter()
            .all(|n| n.summary == "Mientras estaba bloqueado"));
        assert_eq!(notices[5].body, "y 2 m\u{e1}s");
        // Each notice is its own: none replaces another.
        let mut slots: Vec<u64> = notices
            .iter()
            .filter_map(|n| match &n.origin {
                Origin::Shell(origin) => Some(origin.slot),
                _ => None,
            })
            .collect();
        slots.sort_unstable();
        slots.dedup();
        assert_eq!(slots.len(), 6);
        // Told once: unlocking again has nothing to say.
        assert!(asks.session_open().is_empty());
    }

    #[test]
    fn a_session_that_never_locked_says_nothing_at_unlock() {
        let mut asks = Asks::default();
        assert!(asks.session_open().is_empty());
    }
}
