//! The offer to save the account of a sign-up (BER-24, threat model 7.6): what waits for the form to go, when the card shows, what its buttons do and the hosts never asked about.
//! Pure: the window's `Control` runs the jobs. A page event only brings the card up; only a native click on it saves. The password is never part of what is shown.

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use url::Url;

use berilo_engine::ViewId;
use berilo_prompts::ARM_AFTER;
use celestina_tokens::motion::NOTICE_DURATION_MS;

use super::{
    control::{Control, Job, Out},
    focus::{FocusAnswer, FocusAsk},
    items::{ItemAnswer, ItemJob, SaveBody},
    lock::{self, Signal},
    matching,
    menu::{new_login, Status, Text},
    rbw::Failure,
    secret::Secret,
};

/// How long a sign-up waits for its form to go, and the vault for its state.
const WAITS_FOR: Duration = Duration::from_secs(30);
/// How long the card, and the password behind it, stay without an answer.
const SHOWN_FOR: Duration = Duration::from_secs(120);
/// How long the card says how the save ended: a notice's life.
pub const SAID_FOR: Duration = Duration::from_millis(NOTICE_DURATION_MS as u64);
/// Sign-ups of several frames of one view are taken this far apart.
const APART: Duration = Duration::from_secs(1);

pub const NEVER_FILE: &str = "boveda/sin-ofrecer.toml";
const NEVER_MAX: usize = 500;
const NEVER_MAX_BYTES: u64 = 256 << 10;

/// The hosts the person answered never to be asked about, the oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Never {
    #[serde(default)]
    sitios: Vec<String>,
}

impl Never {
    pub fn contains(&self, host: &str) -> bool {
        self.sitios.iter().any(|h| h == host)
    }

    pub fn len(&self) -> usize {
        self.sitios.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sitios.is_empty()
    }

    /// Adds `host`; the oldest go past the cap.
    fn add(&mut self, host: &str) {
        if !self.contains(host) {
            self.sitios.push(host.to_owned());
        }
        let over = self.sitios.len().saturating_sub(NEVER_MAX);
        self.sitios.drain(..over);
    }

    /// Blocks: call from a worker. A missing file is an empty list.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        let meta = match std::fs::metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        if meta.len() > NEVER_MAX_BYTES {
            return Err(std::io::Error::other("never list over its cap"));
        }
        let text = std::fs::read_to_string(path)?;
        let mut never: Self = toml::from_str(&text).map_err(std::io::Error::other)?;
        never.sitios.truncate(NEVER_MAX);
        Ok(never)
    }

    /// Blocks. Temp file and rename, mode 0600.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        berilo_core::store::write_private(path, text.as_bytes())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferClick {
    /// Also `"Reintentar"`.
    Save,
    NotNow,
    NeverHere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferPage {
    Ask,
    /// The answer was yes: it unlocks, checks or writes.
    Busy,
    Failed,
    Saved,
    /// The vault already had it; nothing was written.
    Known,
}

/// What the card draws; that there is a password is all it says of it.
#[derive(Clone, Debug, PartialEq)]
pub struct OfferShown {
    pub view: ViewId,
    /// The sign-up's host, and the name the item gets.
    pub host: String,
    pub name: String,
    /// As the page sent it: untrusted.
    pub user: Text,
    pub page: OfferPage,
}

enum Stage {
    /// The form is still there.
    Form,
    /// The form went; the vault's state, or what its `rbw` can do, is not known.
    Vault,
    /// Reads the vault to know whether it has the account; the call's token.
    Reading(u32),
    Asking,
    Unlocking,
    /// The person said yes: read once more before writing.
    Checking(u32),
    Saving(Arc<SaveBody>),
    Failed,
    Saved,
    Known,
}

pub(crate) struct Offer {
    view: ViewId,
    frame: String,
    /// `https://a.example`, with a port that is not the default.
    origin: String,
    host: String,
    user: Text,
    /// `None` once saved or known.
    password: Option<Secret>,
    stage: Stage,
    made: Instant,
    /// When it goes, and what it holds is wiped.
    until: Instant,
    /// When the card last appeared, moved or changed.
    since: Instant,
}

impl std::fmt::Debug for Offer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Offer")
    }
}

impl Offer {
    fn page(&self) -> Option<OfferPage> {
        Some(match self.stage {
            Stage::Form | Stage::Vault | Stage::Reading(_) => return None,
            Stage::Asking => OfferPage::Ask,
            Stage::Unlocking | Stage::Checking(_) | Stage::Saving(_) => OfferPage::Busy,
            Stage::Failed => OfferPage::Failed,
            Stage::Saved => OfferPage::Saved,
            Stage::Known => OfferPage::Known,
        })
    }

    fn show(&mut self, stage: Stage, now: Instant) {
        self.stage = stage;
        self.since = now;
        self.until = now + SHOWN_FOR;
    }

    /// Nothing is left to save: the password is wiped, and the card says so.
    fn settled(&mut self, stage: Stage, now: Instant) {
        self.password = None;
        self.stage = stage;
        self.until = now + SAID_FOR;
    }

    fn name(&self) -> &str {
        self.host.strip_prefix("www.").unwrap_or(&self.host)
    }

    fn body(&self) -> Option<SaveBody> {
        let password = self.password.as_ref()?.as_str()?;
        new_login(self.name(), &self.user, password, &self.origin)
    }
}

fn host_of(origin: &str) -> Option<String> {
    Url::parse(origin).ok()?.host_str().map(str::to_owned)
}

/// Text one input of a page can hold. A line break or a NUL never comes from
/// an honest one, and would not come back whole from `rbw`'s output.
fn one_line(text: &str) -> bool {
    !text.contains(['\0', '\n', '\r'])
}

impl Control {
    /// Whether a sign-up at `origin` could be offered at all. When not, the
    /// window does not even copy what the page sent.
    pub fn wants_signup(&self, origin: &str) -> bool {
        self.rules.offer_save
            && !matches!(self.status, Status::Off(_))
            && self.managed != Some(false)
            && host_of(origin).is_some_and(|host| !self.never.contains(&host))
    }

    /// The person sent a sign-up form at `origin`; the card waits for the
    /// form to go. Nothing is asked of the vault, nor said to the page.
    pub fn signup(
        &mut self,
        view: ViewId,
        frame: &str,
        origin: &str,
        user: Text,
        password: Secret,
        now: Instant,
    ) -> Vec<Out> {
        let Some(host) = host_of(origin).filter(|_| self.wants_signup(origin)) else {
            return Vec::new();
        };
        let fits = one_line(user.as_str())
            && password
                .as_str()
                .is_some_and(|p| !p.is_empty() && one_line(p));
        if !fits {
            return Vec::new();
        }
        let last = self.offers.iter().position(|o| o.view == view);
        if let Some(at) = last {
            let last = &self.offers[at];
            // What the person said yes to is not changed under it.
            let answered = last.page() == Some(OfferPage::Busy);
            let flood = last.frame != frame && now.saturating_duration_since(last.made) < APART;
            if answered || flood {
                return Vec::new();
            }
            self.offers.remove(at);
        }
        self.offers.push(Offer {
            view,
            frame: frame.to_owned(),
            origin: origin.to_owned(),
            host,
            user: Text::new(user.as_str().trim()),
            password: Some(password),
            stage: Stage::Form,
            made: now,
            until: now + WAITS_FOR,
            since: now,
        });
        self.offers_wake(now)
    }

    /// The form of that frame's sign-up is gone: the account was made, as far
    /// as anyone can tell.
    pub fn signup_gone(&mut self, view: ViewId, frame: &str, now: Instant) -> Vec<Out> {
        self.offers.retain(|o| now < o.until);
        let Some(offer) = self
            .offers
            .iter_mut()
            .find(|o| o.view == view && o.frame == frame && matches!(o.stage, Stage::Form))
        else {
            return Vec::new();
        };
        offer.stage = Stage::Vault;
        offer.until = now + WAITS_FOR;
        let mut outs = Vec::new();
        if self.status == Status::Unknown {
            outs.push(Out::Run(Job::Status));
        }
        if self.managed.is_none() {
            outs.push(Out::Run(Job::Items(ItemJob::Suite)));
        }
        outs.extend(self.offers_follow(now));
        outs
    }

    /// A native click on the card of `view`. Before the card is armed it does
    /// nothing.
    pub fn offer_click(&mut self, view: ViewId, click: OfferClick, now: Instant) -> Vec<Out> {
        self.offers.retain(|o| now < o.until);
        let Some(at) = self.offers.iter().position(|o| o.view == view) else {
            return Vec::new();
        };
        let offer = &mut self.offers[at];
        let asks = matches!(offer.stage, Stage::Asking | Stage::Failed);
        let armed = now.saturating_duration_since(offer.since) >= ARM_AFTER;
        if !asks || !armed || self.sharing {
            return Vec::new();
        }
        match click {
            OfferClick::NotNow => {
                self.offers.remove(at);
                Vec::new()
            }
            OfferClick::NeverHere => {
                let host = self.offers.remove(at).host;
                self.never.add(&host);
                self.offers
                    .retain(|o| o.host != host || o.page() == Some(OfferPage::Busy));
                vec![Out::Run(Job::SaveNever(self.never.clone()))]
            }
            OfferClick::Save => {
                offer.show(Stage::Unlocking, now);
                let mut outs = if self.status == Status::Unknown {
                    vec![Out::Run(Job::Status)]
                } else {
                    self.unlock()
                };
                outs.extend(self.offers_follow(now));
                outs
            }
        }
    }

    /// The card of `view`, but for a shared screen.
    pub fn offer_shown(&self, view: ViewId) -> Option<OfferShown> {
        let offer = self.offers.iter().find(|o| o.view == view)?;
        let page = offer.page().filter(|_| !self.sharing)?;
        Some(OfferShown {
            view,
            host: offer.host.clone(),
            name: offer.name().to_owned(),
            user: offer.user.clone(),
            page,
        })
    }

    /// The card of `view` appeared or moved: its buttons are not where the
    /// person aimed.
    pub fn offer_moved(&mut self, view: ViewId, now: Instant) {
        if let Some(offer) = self.offers.iter_mut().find(|o| o.view == view) {
            offer.since = now;
        }
    }

    pub fn offer_views(&self) -> impl Iterator<Item = ViewId> + '_ {
        self.offers.iter().map(|o| o.view)
    }

    /// Wipes the offers of the views `there` no longer knows.
    pub fn retain_offers(&mut self, there: impl Fn(ViewId) -> bool) {
        self.offers.retain(|o| there(o.view));
    }

    /// The machine sleeps or the session locks: what a page sent does not
    /// outlive it, whatever locks the vault.
    pub(crate) fn offers_signalled(&mut self, signal: &Signal) {
        if lock::locks(signal) {
            self.offers.clear();
        }
    }

    /// The hosts never asked about, as read at start; one answered meanwhile
    /// stays.
    pub fn set_never(&mut self, mut never: Never) {
        for host in &self.never.sitios {
            never.add(host);
        }
        self.never = never;
    }

    pub fn never(&self) -> &Never {
        &self.never
    }

    /// Settings: ask about every site again.
    pub fn forget_never(&mut self) -> Vec<Out> {
        self.never = Never::default();
        vec![Out::Run(Job::SaveNever(Never::default()))]
    }

    /// Wipes the offers whose time is over.
    pub(crate) fn offers_tick(&mut self, now: Instant) -> Vec<Out> {
        self.offers.retain(|o| now < o.until);
        self.offer_wake.take_if(|at| *at <= now);
        self.offers_wake(now)
    }

    /// One wake at a time waits for the first offer to go: a page that signs
    /// up over and over starts no more of them.
    fn offers_wake(&mut self, now: Instant) -> Vec<Out> {
        let Some(first) = self.offers.iter().map(|o| o.until).min() else {
            return Vec::new();
        };
        if self.offer_wake.is_some_and(|at| at <= first) {
            return Vec::new();
        }
        self.offer_wake = Some(first);
        vec![Out::Wake(first.saturating_duration_since(now))]
    }

    /// Takes each offer that waits for the vault to where the vault is now.
    pub(crate) fn offers_follow(&mut self, now: Instant) -> Vec<Out> {
        let mut outs = Vec::new();
        if self.managed == Some(false) {
            // This `rbw` cannot write an item.
            self.offers.clear();
        }
        for at in 0..self.offers.len() {
            let ready = self.managed();
            let offer = &mut self.offers[at];
            match (&offer.stage, self.status) {
                (Stage::Vault, Status::Open) if ready => {
                    let token = self.next_token(&mut outs);
                    self.offers[at].stage = Stage::Reading(token);
                }
                (Stage::Vault, Status::Locked) if ready => {
                    offer.show(Stage::Asking, now);
                    // The unlock is by the own password where there is one.
                    outs.extend(self.ask_own());
                }
                (Stage::Reading(_), Status::Locked) => {
                    offer.show(Stage::Asking, now);
                    outs.extend(self.ask_own());
                }
                (Stage::Unlocking, Status::Open) => {
                    let token = self.next_token(&mut outs);
                    self.offers[at].show(Stage::Checking(token), now);
                }
                // The unlock was given up, or the vault locked meanwhile.
                (Stage::Unlocking | Stage::Checking(_), Status::Locked) => {
                    offer.show(Stage::Asking, now);
                }
                _ => {}
            }
        }
        outs.extend(self.offers_wake(now));
        outs
    }

    /// Asks for the logins under a token of its own.
    fn next_token(&mut self, outs: &mut Vec<Out>) -> u32 {
        self.focus_token = self.focus_token.wrapping_add(1);
        let token = self.focus_token;
        let ask = FocusAsk::List;
        outs.push(Out::Run(Job::Focus { token, ask }));
        token
    }

    /// Whether the read `token` was for an offer.
    pub(crate) fn offer_reads(&self, token: u32) -> bool {
        self.offers
            .iter()
            .any(|o| matches!(o.stage, Stage::Reading(t) | Stage::Checking(t) if t == token))
    }

    /// The logins an offer asked for: whether the account is among them.
    pub(crate) fn offer_listed(
        &mut self,
        token: u32,
        result: Result<FocusAnswer, Failure>,
        now: Instant,
    ) -> Vec<Out> {
        let matching = self.rules.fill.matching;
        let Some(at) = self
            .offers
            .iter()
            .position(|o| matches!(o.stage, Stage::Reading(t) | Stage::Checking(t) if t == token))
        else {
            return Vec::new();
        };
        let offer = &mut self.offers[at];
        let asked = matches!(offer.stage, Stage::Reading(_));
        let known = match result {
            Ok(FocusAnswer::List(found)) => Url::parse(&offer.origin)
                .ok()
                .and_then(|url| matching::key_by(&url, matching))
                .map(|site| found.has(&site, offer.user.as_str())),
            Err(Failure::Locked | Failure::NotLoggedIn) => {
                // The agent locked by itself: `offers_follow` goes on.
                self.set_status(Status::Locked);
                return Vec::new();
            }
            _ => None,
        };
        match (asked, known) {
            (true, Some(true)) => {
                self.offers.remove(at);
            }
            // Unread: `"Guardar"` reads again before it writes.
            (true, _) => offer.show(Stage::Asking, now),
            (false, Some(true)) => offer.settled(Stage::Known, now),
            (false, Some(false)) => match offer.body() {
                Some(body) => {
                    let body = Arc::new(body);
                    offer.show(Stage::Saving(Arc::clone(&body)), now);
                    return vec![Out::Run(Job::Items(ItemJob::Save(body)))];
                }
                None => offer.show(Stage::Failed, now),
            },
            (false, None) => offer.show(Stage::Failed, now),
        }
        Vec::new()
    }

    /// The answer to a save, when it was an offer's; else it is the menu's.
    pub(crate) fn offer_saved(
        &mut self,
        job: &ItemJob,
        result: &Result<ItemAnswer, Failure>,
        now: Instant,
    ) -> Option<Vec<Out>> {
        let ItemJob::Save(body) = job else {
            return None;
        };
        let offer = self
            .offers
            .iter_mut()
            .find(|o| matches!(&o.stage, Stage::Saving(sent) if Arc::ptr_eq(sent, body)))?;
        Some(match result {
            Ok(ItemAnswer::Saved { synced, .. }) => {
                offer.settled(Stage::Saved, now);
                self.written(*synced)
            }
            // It may be on the server: the sync lets the read before the
            // next try find it.
            Err(Failure::Timeout) => {
                offer.show(Stage::Failed, now);
                vec![Out::Run(Job::Items(ItemJob::Sync))]
            }
            _ => {
                offer.show(Stage::Failed, now);
                if matches!(result, Err(Failure::Locked | Failure::NotLoggedIn)) {
                    self.set_status(Status::Locked);
                }
                Vec::new()
            }
        })
    }
}

#[cfg(test)]
mod tests;
