//! Wireless-debugging pairing by QR (`Mirror1.PairQr`): the daemon names a
//! pairing service and a password, the phone scans them from Android's
//! "pair device with QR code" screen and advertises that name, and the
//! daemon pairs with it and connects.

use std::time::{Duration, Instant};

use magnetita_core::mirror::MirrorEndpoint;
use rand_core::{OsRng, RngCore};

use crate::mirror_discovery::Advertisement;

/// How long a QR stays good, like Magnetita's own pairing window.
pub(crate) const QR_LIFETIME: Duration = Duration::from_secs(120);
const NAME_CHARS: usize = 8;
const PASSWORD_CHARS: usize = 10;
const ALNUM: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
/// `adb pair` runs this often per QR: the pairing service may advertise
/// before it accepts, and one slow answer must not spend the whole QR.
const PAIR_ATTEMPTS: u32 = 3;

/// Where a pairing stands, as `Mirror1.PairState` names it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum PairState {
    #[default]
    Idle,
    /// A QR is shown; nothing advertises its name yet.
    Waiting,
    /// The phone advertises the QR's name.
    Found,
    /// `adb pair` runs, with the QR's password or the typed code.
    Pairing,
    Done,
    /// Language-neutral reason: `expired`, `pair-rejected`,
    /// `no-pairing-screen`, `no-connect` (paired, the phone not reached).
    Failed(&'static str),
}

impl PairState {
    pub(crate) fn label(&self) -> String {
        match self {
            PairState::Idle => "idle".into(),
            PairState::Waiting => "waiting".into(),
            PairState::Found => "found".into(),
            PairState::Pairing => "pairing".into(),
            PairState::Done => "done".into(),
            PairState::Failed(reason) => format!("failed:{reason}"),
        }
    }
}

/// One QR's service name and password, random per dialog.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct QrPairing {
    name: String,
    password: String,
    deadline: Instant,
    /// `adb pair` runs that failed.
    refused: u32,
}

impl std::fmt::Debug for QrPairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QrPairing")
            .field("name", &self.name)
            .field("password", &"<redacted>")
            .field("deadline", &self.deadline)
            .field("refused", &self.refused)
            .finish()
    }
}

impl QrPairing {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            name: format!("studio-{}", random_alnum(NAME_CHARS)),
            password: random_alnum(PASSWORD_CHARS),
            deadline: now + QR_LIFETIME,
            refused: 0,
        }
    }

    /// The text Android's QR pairing screen reads.
    pub(crate) fn qr_text(&self) -> String {
        format!("WIFI:T:ADB;S:{};P:{};;", self.name, self.password)
    }

    /// One look for the phone: expired, still waiting, or paired (and the
    /// endpoint reached, when a connect answered). A refused `adb pair` is
    /// tried again at the next look, [`PAIR_ATTEMPTS`] times in all. Blocks
    /// on `tools`: run on the mirror worker.
    pub(crate) fn poll(&mut self, now: Instant, tools: &mut impl PairTools) -> Poll {
        if now >= self.deadline {
            return Poll::Failed("expired");
        }
        let ads: Vec<Advertisement> = tools
            .pairing_ads()
            .into_iter()
            .filter(|ad| ad.name == self.name)
            .collect();
        let Some(found) = ads.first() else {
            return Poll::Waiting;
        };
        // The name is public once the phone advertises it: a second IPv4
        // host with it is someone else's, and neither is trusted. One phone
        // publishes on IPv4 and on its IPv6 addresses (several, with privacy
        // addresses), so IPv6 answers are not compared.
        let mut v4 = ads
            .iter()
            .map(|ad| ad.endpoint.host)
            .filter(|host| host.is_ipv4());
        if let Some(first) = v4.next() {
            if v4.any(|host| host != first) {
                return Poll::Failed("pair-rejected");
            }
        }
        let found = found.endpoint;
        tools.report(PairState::Found);
        tools.report(PairState::Pairing);
        if !tools.pair(found, &self.password) {
            self.refused += 1;
            if self.refused >= PAIR_ATTEMPTS {
                return Poll::Failed("pair-rejected");
            }
            tools.report(PairState::Waiting);
            return Poll::Waiting;
        }
        // The connect service has its own name and port; the same host is the
        // same phone.
        let reached = tools
            .connect_ads()
            .into_iter()
            .filter(|ad| ad.endpoint.host == found.host)
            .find_map(|ad| tools.connect(ad.endpoint));
        Poll::Paired(reached)
    }
}

/// What one [`QrPairing::poll`] came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Poll {
    Waiting,
    Paired(Option<MirrorEndpoint>),
    Failed(&'static str),
}

/// What the QR flow needs from the LAN and adb: the mirror worker's own,
/// or a test's fake.
pub(crate) trait PairTools {
    fn pairing_ads(&mut self) -> Vec<Advertisement>;
    fn connect_ads(&mut self) -> Vec<Advertisement>;
    /// `adb pair <endpoint> <secret>`; true when the phone accepted.
    fn pair(&mut self, endpoint: MirrorEndpoint, secret: &str) -> bool;
    /// `adb connect`; the endpoint that answered.
    fn connect(&mut self, endpoint: MirrorEndpoint) -> Option<MirrorEndpoint>;
    /// The flow moved on: publish it before the next blocking step.
    fn report(&mut self, state: PairState);
}

fn random_alnum(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    OsRng.fill_bytes(&mut bytes);
    // 256 is not a multiple of 62: the bias is a few percent on a secret that
    // lives two minutes on the LAN, and adb's own QR does the same.
    bytes
        .iter()
        .map(|b| char::from(ALNUM[usize::from(*b) % ALNUM.len()]))
        .collect()
}

#[cfg(test)]
mod tests {
    use magnetita_core::mirror::AdbService;

    use super::*;
    use crate::mirror_discovery::parse_browse;

    /// avahi-browse's parsable lines for the phone at 10.0.0.92.
    fn browse(service: AdbService, name: &str, port: u16) -> String {
        format!(
            "=;wlan0;IPv4;{name};{};local;Galaxy.local;10.0.0.92;{port};\n",
            service.service_type()
        )
    }

    #[derive(Default)]
    struct Fake {
        pairing: String,
        connect: String,
        accepts: Option<String>,
        paired_with: Vec<(MirrorEndpoint, String)>,
        connected: Vec<MirrorEndpoint>,
        states: Vec<PairState>,
    }

    impl PairTools for Fake {
        fn pairing_ads(&mut self) -> Vec<Advertisement> {
            parse_browse(&self.pairing, AdbService::Pairing)
        }
        fn connect_ads(&mut self) -> Vec<Advertisement> {
            parse_browse(&self.connect, AdbService::Connect)
        }
        fn pair(&mut self, endpoint: MirrorEndpoint, secret: &str) -> bool {
            self.paired_with.push((endpoint, secret.to_owned()));
            self.accepts.as_deref() == Some(secret)
        }
        fn connect(&mut self, endpoint: MirrorEndpoint) -> Option<MirrorEndpoint> {
            self.connected.push(endpoint);
            Some(endpoint)
        }
        fn report(&mut self, state: PairState) {
            self.states.push(state);
        }
    }

    #[test]
    fn the_qr_names_a_random_service_and_password() {
        let now = Instant::now();
        let a = QrPairing::new(now);
        let b = QrPairing::new(now);
        assert_ne!(a, b, "a second dialog makes a new name and password");
        assert!(a.name.starts_with("studio-") && a.name.len() == 7 + NAME_CHARS);
        assert_eq!(a.password.len(), PASSWORD_CHARS);
        assert!(a.password.bytes().all(|c| c.is_ascii_alphanumeric()));
        assert_eq!(
            a.qr_text(),
            format!("WIFI:T:ADB;S:{};P:{};;", a.name, a.password)
        );
    }

    #[test]
    fn the_phone_advertising_the_name_is_paired_and_connected() {
        let now = Instant::now();
        let mut qr = QrPairing::new(now);
        let mut fake = Fake {
            pairing: browse(AdbService::Pairing, &qr.name, 37_000),
            connect: browse(AdbService::Connect, "adb-R5CX-abc", 41_000),
            accepts: Some(qr.password.clone()),
            ..Fake::default()
        };
        let Poll::Paired(Some(reached)) = qr.poll(now, &mut fake) else {
            panic!("not paired");
        };
        assert_eq!(reached.port, 41_000);
        assert_eq!(fake.paired_with[0].0.port, 37_000);
        assert_eq!(fake.states, vec![PairState::Found, PairState::Pairing]);
    }

    #[test]
    fn another_studio_name_is_not_ours() {
        let now = Instant::now();
        let mut qr = QrPairing::new(now);
        let mut fake = Fake {
            pairing: browse(AdbService::Pairing, "studio-someone", 37_000),
            ..Fake::default()
        };
        assert_eq!(qr.poll(now, &mut fake), Poll::Waiting);
        assert!(fake.paired_with.is_empty());
    }

    #[test]
    fn an_expired_qr_cannot_pair() {
        let now = Instant::now();
        let mut qr = QrPairing::new(now);
        let mut fake = Fake {
            pairing: browse(AdbService::Pairing, &qr.name, 37_000),
            accepts: Some(qr.password.clone()),
            ..Fake::default()
        };
        assert_eq!(
            qr.poll(now + QR_LIFETIME, &mut fake),
            Poll::Failed("expired")
        );
        assert!(fake.paired_with.is_empty());
    }

    #[test]
    fn a_refusal_is_tried_again_and_a_missing_connect_still_pairs() {
        let now = Instant::now();
        let mut qr = QrPairing::new(now);
        let mut fake = Fake {
            pairing: browse(AdbService::Pairing, &qr.name, 37_000),
            ..Fake::default()
        };
        assert_eq!(qr.poll(now, &mut fake), Poll::Waiting);
        fake.accepts = Some(qr.password.clone());
        assert_eq!(qr.poll(now, &mut fake), Poll::Paired(None));
        assert!(fake.connected.is_empty());
    }

    #[test]
    fn three_refusals_spend_the_qr() {
        let now = Instant::now();
        let mut qr = QrPairing::new(now);
        let mut fake = Fake {
            pairing: browse(AdbService::Pairing, &qr.name, 37_000),
            ..Fake::default()
        };
        assert_eq!(qr.poll(now, &mut fake), Poll::Waiting);
        assert_eq!(qr.poll(now, &mut fake), Poll::Waiting);
        assert_eq!(qr.poll(now, &mut fake), Poll::Failed("pair-rejected"));
    }

    #[test]
    fn the_name_on_two_hosts_is_trusted_on_neither() {
        let now = Instant::now();
        let mut qr = QrPairing::new(now);
        let mut fake = Fake {
            pairing: browse(AdbService::Pairing, &qr.name, 37_000)
                + &format!(
                    "=;wlan0;IPv4;{};{};local;Other.local;10.0.0.66;37000;\n",
                    qr.name,
                    AdbService::Pairing.service_type()
                ),
            accepts: Some(qr.password.clone()),
            ..Fake::default()
        };
        assert_eq!(qr.poll(now, &mut fake), Poll::Failed("pair-rejected"));
        assert!(fake.paired_with.is_empty());
    }

    #[test]
    fn one_phone_on_ipv4_and_ipv6_pairs() {
        let now = Instant::now();
        let mut qr = QrPairing::new(now);
        let mut fake = Fake {
            pairing: browse(AdbService::Pairing, &qr.name, 37_000)
                + &format!(
                    "=;wlan0;IPv6;{};{};local;Galaxy.local;2601:403:c000:1a::5;37000;\n",
                    qr.name,
                    AdbService::Pairing.service_type()
                ),
            accepts: Some(qr.password.clone()),
            ..Fake::default()
        };
        assert_eq!(qr.poll(now, &mut fake), Poll::Paired(None));
    }

    #[test]
    fn the_debug_form_hides_the_password() {
        let qr = QrPairing::new(Instant::now());
        let shown = format!("{qr:?}");
        assert!(!shown.contains(&qr.password), "{shown}");
    }

    #[test]
    fn every_state_has_a_contract_name() {
        let labels: Vec<String> = [
            PairState::Idle,
            PairState::Waiting,
            PairState::Found,
            PairState::Pairing,
            PairState::Done,
            PairState::Failed("expired"),
        ]
        .iter()
        .map(PairState::label)
        .collect();
        assert_eq!(
            labels,
            [
                "idle",
                "waiting",
                "found",
                "pairing",
                "done",
                "failed:expired"
            ]
        );
    }
}
