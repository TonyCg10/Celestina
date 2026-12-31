//! The pairing agent: an `org.bluez.Agent1` object the shell exports and
//! registers as BlueZ's default agent, so the codes a pairing needs are asked
//! in its Bluetooth sheet. Each BlueZ call becomes an `AgentRequest` sent to the
//! shell; the call waits for the shell's `AgentAnswer` (BlueZ itself gives
//! up after about a minute and calls `Cancel`). A request that waits goes out
//! with a number and its answer must give it back, so a late answer never
//! reaches the request after it; what waits for none goes out as 0. A code
//! goes straight back to BlueZ in the reply; nothing keeps it.

use std::future::Future;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

use zbus::blocking::Connection;
use zbus::proxy::CacheProperties;
use zbus::zvariant::{ObjectPath, OwnedObjectPath};
use zbus::{interface, DBusError};

use super::slot::{self, claim, deliver_to, Answer, Shared};
use super::{
    is_pairing, map_error, proxy, AGENT_MANAGER_PATH, BLUEZ, IFACE_AGENT_MANAGER, IFACE_DEVICE,
};
use crate::agent::{AgentAnswer, AgentRequest};
use crate::error::BluetoothError;

/// Where the agent object lives on Cuprita's connection.
pub const AGENT_PATH: &str = "/org/celestina/cuprita/agent";
/// Cuprita can show a passkey and take one typed: every pairing method works.
const CAPABILITY: &str = "KeyboardDisplay";

/// The replies BlueZ understands from an agent.
#[derive(Debug, DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
    Canceled(String),
}

fn rejected() -> AgentError {
    AgentError::Rejected("the person refused".to_owned())
}

fn canceled() -> AgentError {
    AgentError::Canceled("the request was cancelled".to_owned())
}

struct AgentObject {
    requests: Sender<(u64, AgentRequest)>,
    slot: Shared<AgentAnswer>,
}

impl AgentObject {
    /// Sends `device`'s `request` to the window and waits for its answer;
    /// refused at once while another request waits.
    /// `heard` is [`Self::heard`] from before the call's first wait: a BlueZ
    /// withdrawal since then was of this call, which is not shown.
    async fn ask(
        &self,
        device: &str,
        request: AgentRequest,
        heard: u64,
    ) -> Result<AgentAnswer, AgentError> {
        let Some(number) = claim(&self.slot, device) else {
            return Err(rejected());
        };
        // From here the future frees the slot however the call ends.
        let answer = Answer(Arc::clone(&self.slot));
        {
            // Locked across the send: a cancel stops the request or follows it.
            let slot = slot::lock(&self.slot);
            if slot.answer.is_some() || slot.withdrawn != heard {
                return Err(canceled());
            }
            if self.requests.send((number, request)).is_err() {
                // No window to ask: refuse rather than pair blind.
                return Err(rejected());
            }
        }
        Ok(answer.await)
    }

    /// An authorization BlueZ asks: yes without asking when the device is
    /// paired or being paired from here, else the person decides. Only an
    /// explicit yes allows; no window, a refusal or a cancel all refuse.
    async fn decide(
        &self,
        authorised: impl Future<Output = bool>,
        device: &str,
        request: AgentRequest,
    ) -> Result<(), AgentError> {
        let heard = self.heard();
        if authorised.await {
            return Ok(());
        }
        match self.ask(device, request, heard).await? {
            AgentAnswer::Confirmed => Ok(()),
            _ => Err(rejected()),
        }
    }

    /// How many withdrawals BlueZ has made so far.
    fn heard(&self) -> u64 {
        slot::lock(&self.slot).withdrawn
    }

    /// Closes whatever is shown. The window hears it before the cancelled call
    /// resumes, so it never closes the dialog of a later request.
    fn withdraw(&self) {
        slot::cancel_waiting_telling(&self.slot, None, AgentAnswer::Cancelled, |_| {
            self.say(AgentRequest::Cancel);
        });
    }

    fn say(&self, request: AgentRequest) {
        // No window: nothing to show the passkey on; BlueZ goes on anyway.
        let _ = self.requests.send((0, request));
    }
}

/// `…/dev_AA_BB_CC_DD_EE_FF` as `AA:BB:CC:DD:EE:FF`.
fn address_of(path: &str) -> String {
    path.rsplit_once("/dev_")
        .map_or(path, |(_, tail)| tail)
        .replace('_', ":")
}

/// Whether BlueZ may go ahead without asking: the device is paired already,
/// or it is the one the person is pairing from Cuprita right now.
async fn authorised(connection: &zbus::Connection, device: &ObjectPath<'_>) -> bool {
    if is_pairing(device.as_str()) {
        return true;
    }
    let paired = async {
        zbus::proxy::Builder::<zbus::Proxy<'_>>::new(connection)
            .destination(BLUEZ)?
            .path(device.clone())?
            .interface(IFACE_DEVICE)?
            .cache_properties(CacheProperties::No)
            .build()
            .await?
            .get_property::<bool>("Paired")
            .await
    };
    paired.await.unwrap_or(false)
}

/// A service UUID as the dialog gets it: at most 36 ASCII graphic characters
/// (a UUID is 36 long), whatever BlueZ sent.
fn bounded_uuid(uuid: &str) -> String {
    uuid.chars()
        .filter(char::is_ascii_graphic)
        .take(36)
        .collect()
}

fn passkey_of(pin: &str) -> Option<u32> {
    pin.parse::<u32>().ok().filter(|key| *key <= 999_999)
}

#[interface(name = "org.bluez.Agent1")]
impl AgentObject {
    /// BlueZ unregistered the agent (it is shutting down): whatever was
    /// shown is withdrawn.
    async fn release(&self) {
        self.withdraw();
    }

    async fn request_pin_code(&self, device: OwnedObjectPath) -> Result<String, AgentError> {
        let path = device.to_string();
        let device = address_of(&path);
        match self
            .ask(&path, AgentRequest::Pin { device }, self.heard())
            .await?
        {
            AgentAnswer::Pin(pin) => Ok(pin),
            AgentAnswer::Rejected => Err(rejected()),
            _ => Err(canceled()),
        }
    }

    /// A legacy device shows a PIN of its own to type on it.
    async fn display_pin_code(&self, device: OwnedObjectPath, pincode: String) {
        let device = address_of(&device);
        let passkey = passkey_of(&pincode).unwrap_or(0);
        self.say(AgentRequest::DisplayPasskey { device, passkey });
    }

    async fn request_passkey(&self, device: OwnedObjectPath) -> Result<u32, AgentError> {
        let path = device.to_string();
        let device = address_of(&path);
        match self
            .ask(&path, AgentRequest::Pin { device }, self.heard())
            .await?
        {
            AgentAnswer::Pin(pin) => passkey_of(&pin).ok_or_else(rejected),
            AgentAnswer::Rejected => Err(rejected()),
            _ => Err(canceled()),
        }
    }

    /// The passkey to type on the device. BlueZ calls this again as keys are
    /// typed; the window keeps showing the first.
    async fn display_passkey(&self, device: OwnedObjectPath, passkey: u32, _entered: u16) {
        let device = address_of(&device);
        self.say(AgentRequest::DisplayPasskey { device, passkey });
    }

    async fn request_confirmation(
        &self,
        device: OwnedObjectPath,
        passkey: u32,
    ) -> Result<(), AgentError> {
        let path = device.to_string();
        let device = address_of(&path);
        match self
            .ask(
                &path,
                AgentRequest::Confirm { device, passkey },
                self.heard(),
            )
            .await?
        {
            AgentAnswer::Confirmed => Ok(()),
            AgentAnswer::Rejected => Err(rejected()),
            _ => Err(canceled()),
        }
    }

    /// A device asks to pair with no code at all.
    async fn request_authorization(
        &self,
        device: OwnedObjectPath,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<(), AgentError> {
        let path = device.to_string();
        let address = address_of(&path);
        let paired = authorised(connection, &device);
        self.decide(paired, &path, AgentRequest::Authorize { device: address })
            .await
    }

    /// A device asks to use one of its services.
    async fn authorize_service(
        &self,
        device: OwnedObjectPath,
        uuid: String,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<(), AgentError> {
        let path = device.to_string();
        let address = address_of(&path);
        let uuid = bounded_uuid(&uuid);
        let paired = authorised(connection, &device);
        let request = AgentRequest::Service {
            device: address,
            uuid,
        };
        self.decide(paired, &path, request).await
    }

    /// BlueZ withdrew its request: the waiting one, or a passkey shown with
    /// nothing waiting. Either way the dialog closes.
    async fn cancel(&self) {
        self.withdraw();
    }
}

/// Keeps the agent exported and registered. Dropping it unregisters the agent
/// (best effort) and closes its connection.
pub struct AgentHandle {
    connection: Connection,
}

impl Drop for AgentHandle {
    fn drop(&mut self) {
        let unregistered = proxy(&self.connection, AGENT_MANAGER_PATH, IFACE_AGENT_MANAGER)
            .and_then(|manager| {
                let path = ObjectPath::from_static_str_unchecked(AGENT_PATH);
                manager
                    .call::<_, _, ()>("UnregisterAgent", &(path,))
                    .map_err(map_error)
            });
        if let Err(error) = unregistered {
            eprintln!("Cuprita: the pairing agent could not be unregistered: {error}");
        }
    }
}

/// Exports the agent at `AGENT_PATH` on a connection of its own, registers it
/// with capability `KeyboardDisplay` and asks to be BlueZ's default agent:
/// a pairing started from Cuprita's own `Pair` call reaches the default
/// agent, since that call goes out on another connection. Each BlueZ request
/// is sent through `requests`; each answer read from `answers` replies to the
/// request waiting for it. Blocking: call it on a worker thread.
pub fn serve_agent(
    requests: Sender<(u64, AgentRequest)>,
    answers: Receiver<(u64, AgentAnswer)>,
) -> Result<AgentHandle, BluetoothError> {
    let slot = Shared::<AgentAnswer>::default();
    let object = AgentObject {
        requests,
        slot: Arc::clone(&slot),
    };
    let connection = zbus::blocking::connection::Builder::system()
        .and_then(|b| b.serve_at(AGENT_PATH, object))
        .and_then(|b| b.build())
        .map_err(map_error)?;
    // From here the handle owns the connection: a failed registration below
    // unregisters (harmlessly) and closes it.
    let handle = AgentHandle { connection };
    let manager = proxy(&handle.connection, AGENT_MANAGER_PATH, IFACE_AGENT_MANAGER)?;
    let path = ObjectPath::from_static_str_unchecked(AGENT_PATH);
    manager
        .call::<_, _, ()>("RegisterAgent", &(&path, CAPABILITY))
        .map_err(map_error)?;
    manager
        .call::<_, _, ()>("RequestDefaultAgent", &(&path,))
        .map_err(map_error)?;
    drop(manager);

    std::thread::Builder::new()
        .name("cuprita-bluez-agent".to_owned())
        .spawn(move || serve_answers(&slot, answers))
        .map_err(|e| BluetoothError::Failed(e.to_string()))?;
    Ok(handle)
}

/// Hands each of the window's answers to the request it names, until the
/// window drops its sender.
fn serve_answers(slot: &Shared<AgentAnswer>, answers: Receiver<(u64, AgentAnswer)>) {
    for (number, answer) in answers {
        deliver_to(slot, number, answer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bluez::slot::{deliver, lock, OnWake};
    use std::future::Future;

    #[test]
    fn a_cancel_or_release_is_told_before_the_call_is_woken() {
        for released in [false, true] {
            let (object, rx) = rig();
            let told = Arc::new(OnWake(std::sync::Mutex::new((rx, None))));
            let waker = std::task::Waker::from(Arc::clone(&told));
            let mut cx = std::task::Context::from_waker(&waker);
            let request = AgentRequest::Authorize {
                device: "Teclado".to_owned(),
            };
            let mut call = std::pin::pin!(object.ask("/org/bluez/hci0/dev_A", request.clone(), 0));
            assert!(call.as_mut().poll(&mut cx).is_pending());
            let shown = told.0.lock().expect("not poisoned").0.try_recv();
            assert_eq!(shown.map(|(_, request)| request), Ok(request));

            if released {
                zbus::block_on(object.release());
            } else {
                zbus::block_on(object.cancel());
            }
            let seen = told.0.lock().expect("not poisoned").1.clone();
            assert_eq!(
                seen,
                Some((0, AgentRequest::Cancel)),
                "released: {released}"
            );
        }
    }

    #[test]
    fn device_paths_read_as_addresses() {
        assert_eq!(
            address_of("/org/bluez/hci0/dev_AA_BB_CC_00_00_01"),
            "AA:BB:CC:00:00:01"
        );
    }

    #[test]
    fn typed_passkeys_are_six_digits_at_most() {
        assert_eq!(passkey_of("123456"), Some(123_456));
        assert_eq!(passkey_of("0"), Some(0));
        assert_eq!(passkey_of("1000000"), None);
        assert_eq!(passkey_of("12a4"), None);
    }

    #[test]
    fn an_answer_reaches_only_a_waiting_call() {
        let slot = Shared::<AgentAnswer>::default();
        // Nothing waits: dropped.
        deliver(&slot, AgentAnswer::Confirmed);
        assert!(lock(&slot).answer.is_none());
        assert!(claim(&slot, "/org/bluez/hci0/dev_A").is_some());
        deliver(&slot, AgentAnswer::Rejected);
        let answer = zbus::block_on(Answer(Arc::clone(&slot)));
        assert_eq!(answer, AgentAnswer::Rejected);
        assert!(lock(&slot).waiting.is_none());
    }

    #[test]
    fn an_answer_to_a_withdrawn_request_never_reaches_the_next() {
        let slot = Shared::<AgentAnswer>::default();
        let first = claim(&slot, "/org/bluez/hci0/dev_A").expect("free");
        assert!(cancel_waiting(&slot, None));
        zbus::block_on(Answer(Arc::clone(&slot)));
        let next = claim(&slot, "/org/bluez/hci0/dev_A").expect("free again");

        // The yes given to the first, arriving late.
        let (answers, incoming) = std::sync::mpsc::channel();
        answers.send((first, AgentAnswer::Confirmed)).expect("open");
        answers.send((0, AgentAnswer::Confirmed)).expect("open");
        drop(answers);
        serve_answers(&slot, incoming);
        assert!(lock(&slot).answer.is_none());

        let (answers, incoming) = std::sync::mpsc::channel();
        answers.send((next, AgentAnswer::Rejected)).expect("open");
        drop(answers);
        serve_answers(&slot, incoming);
        assert_eq!(lock(&slot).answer, Some(AgentAnswer::Rejected));
    }

    #[test]
    fn a_second_request_while_one_waits_is_refused() {
        let slot = Shared::<AgentAnswer>::default();
        assert!(claim(&slot, "/org/bluez/hci0/dev_A").is_some());
        assert!(claim(&slot, "/org/bluez/hci0/dev_B").is_none());
        // The waiting request is still device A's, and the answer reaches it.
        deliver(&slot, AgentAnswer::Confirmed);
        assert_eq!(
            lock(&slot).waiting.as_deref(),
            Some("/org/bluez/hci0/dev_A")
        );
        assert_eq!(
            zbus::block_on(Answer(Arc::clone(&slot))),
            AgentAnswer::Confirmed
        );
        // Free again once answered.
        assert!(claim(&slot, "/org/bluez/hci0/dev_B").is_some());
    }

    #[test]
    fn a_cancel_for_another_device_is_ignored() {
        let slot = Shared::<AgentAnswer>::default();
        assert!(claim(&slot, "/org/bluez/hci0/dev_A").is_some());
        assert!(!cancel_waiting(&slot, Some("/org/bluez/hci0/dev_B")));
        assert!(lock(&slot).answer.is_none());
        assert!(cancel_waiting(&slot, Some("/org/bluez/hci0/dev_A")));
        assert_eq!(
            zbus::block_on(Answer(Arc::clone(&slot))),
            AgentAnswer::Cancelled
        );
        // Nothing waits: nothing to cancel.
        assert!(!cancel_waiting(&slot, None));
    }

    #[test]
    fn an_abandoned_call_frees_the_slot() {
        let slot = Shared::<AgentAnswer>::default();
        assert!(claim(&slot, "/org/bluez/hci0/dev_A").is_some());
        drop(Answer(Arc::clone(&slot)));
        assert!(claim(&slot, "/org/bluez/hci0/dev_B").is_some());
    }

    fn cancel_waiting(slot: &Shared<AgentAnswer>, device: Option<&str>) -> bool {
        slot::cancel_waiting(slot, device, AgentAnswer::Cancelled)
    }

    #[test]
    fn a_withdrawal_during_the_paired_read_shows_nothing() {
        let (object, rx) = rig();
        let request = AgentRequest::Authorize {
            device: "Teclado".to_owned(),
        };
        // BlueZ gives up while `Paired` is being read.
        let read = async {
            object.cancel().await;
            false
        };
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        let call = std::pin::pin!(object.decide(read, "/org/bluez/hci0/dev_A", request.clone()));
        let reply = call.poll(&mut cx);
        assert!(matches!(
            reply,
            std::task::Poll::Ready(Err(AgentError::Canceled(_)))
        ));
        assert_eq!(rx.try_recv(), Ok((0, AgentRequest::Cancel)));
        assert!(rx.try_recv().is_err());
        assert!(lock(&object.slot).waiting.is_none());

        // The next request is asked as ever.
        let (shown, reply) = asked(
            &object,
            &rx,
            object.decide(async { false }, "/org/bluez/hci0/dev_A", request.clone()),
            AgentAnswer::Confirmed,
        );
        assert_eq!(shown, request);
        assert!(reply.is_ok());
    }

    fn rig() -> (AgentObject, std::sync::mpsc::Receiver<(u64, AgentRequest)>) {
        let (requests, asked) = std::sync::mpsc::channel();
        let object = AgentObject {
            requests,
            slot: Shared::default(),
        };
        (object, asked)
    }

    /// Runs `call` against the object while the "window" (this thread) takes
    /// the request it sends and answers it with `answer`.
    fn asked(
        object: &AgentObject,
        asked: &std::sync::mpsc::Receiver<(u64, AgentRequest)>,
        call: impl std::future::Future<Output = Result<(), AgentError>> + Send,
        answer: AgentAnswer,
    ) -> (AgentRequest, Result<(), AgentError>) {
        std::thread::scope(|scope| {
            let call = scope.spawn(|| zbus::block_on(call));
            let (number, request) = asked.recv().expect("the call asks the window");
            deliver_to(&object.slot, number, answer);
            (request, call.join().expect("the call does not panic"))
        })
    }

    #[test]
    fn unpaired_authorization_is_asked_and_confirmed_pairs() {
        let (object, rx) = rig();
        let request = AgentRequest::Authorize {
            device: "Teclado".to_owned(),
        };
        let (shown, reply) = asked(
            &object,
            &rx,
            object.decide(async { false }, "/org/bluez/hci0/dev_A", request.clone()),
            AgentAnswer::Confirmed,
        );
        assert_eq!(shown, request);
        assert!(reply.is_ok());
    }

    #[test]
    fn unpaired_service_is_asked_with_its_uuid() {
        let (object, rx) = rig();
        let request = AgentRequest::Service {
            device: "Teclado".to_owned(),
            uuid: bounded_uuid("0000110b-0000-1000-8000-00805f9b34fb"),
        };
        let (shown, reply) = asked(
            &object,
            &rx,
            object.decide(async { false }, "/org/bluez/hci0/dev_A", request.clone()),
            AgentAnswer::Confirmed,
        );
        assert_eq!(shown, request);
        assert!(reply.is_ok());
        assert_eq!(
            bounded_uuid(&format!("{}\n\u{7}\u{e9}", "a".repeat(40))),
            "a".repeat(36)
        );
    }

    #[test]
    fn paired_service_is_not_asked() {
        let (object, rx) = rig();
        let request = AgentRequest::Service {
            device: "Teclado".to_owned(),
            uuid: "1124".to_owned(),
        };
        let reply = zbus::block_on(object.decide(async { true }, "/org/bluez/hci0/dev_A", request));
        assert!(reply.is_ok());
        assert!(rx.try_recv().is_err());
        assert!(lock(&object.slot).waiting.is_none());
    }

    #[test]
    fn authorize_answer_other_than_yes_rejects() {
        for answer in [
            AgentAnswer::Rejected,
            AgentAnswer::Cancelled,
            AgentAnswer::Pin("0000".to_owned()),
        ] {
            let (object, rx) = rig();
            let request = AgentRequest::Authorize {
                device: "Teclado".to_owned(),
            };
            let (_, reply) = asked(
                &object,
                &rx,
                object.decide(async { false }, "/org/bluez/hci0/dev_A", request),
                answer,
            );
            assert!(matches!(reply, Err(AgentError::Rejected(_))));
        }
        // No window to ask: refused, never allowed blind.
        let (object, rx) = rig();
        drop(rx);
        let request = AgentRequest::Authorize {
            device: "Teclado".to_owned(),
        };
        let reply =
            zbus::block_on(object.decide(async { false }, "/org/bluez/hci0/dev_A", request));
        assert!(matches!(reply, Err(AgentError::Rejected(_))));
    }
}
