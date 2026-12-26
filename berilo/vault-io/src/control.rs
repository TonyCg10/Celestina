//! The window's vault: what a click or a worker's answer does next. Pure:
//! the window runs the [`Job`]s on a worker and does the [`Out`]s. A fill
//! re-reads the frame when the password arrives and drops it on any change.

use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use berilo_engine::ViewId;

use super::{
    fill::{self, Refusal, Seen, Target},
    lock::Signal,
    panel::{Off, Panel, Pick, Status},
    rbw::{Failure, Item},
    rules::{Rules, Terms},
    secret::Secret,
    shown::{Body, PanelShown, VaultClick},
};

/// How long a copied password or code stays on the clipboard by default (D5).
pub const COPY_FOR: Duration = Duration::from_secs(30);
/// The type that marks a copy as a secret for clipboard managers (D5).
pub const SECRET_HINT: &str = "x-kde-passwordManagerHint";

/// Work for the vault's worker; only these reach `rbw`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    Status,
    /// From the native unlock button only.
    Unlock,
    List,
    Password {
        view: ViewId,
        item: String,
        target: Target,
    },
    Code {
        item: String,
    },
    Copy {
        item: String,
    },
    Lock,
    SaveSeen(Seen),
    /// What the settings say now; an account of another server stays locked.
    Rules(Terms),
    /// Settings: save the account, configure `rbw`, then log in.
    Connect {
        email: String,
        lock_minutes: u32,
    },
    /// Settings: lock, purge the local copy, forget the account.
    Disconnect,
    /// Settings: the agent's lock time, or the configuration written again.
    Configure {
        lock_minutes: u32,
    },
}

/// A worker's answer.
pub enum Done {
    Status(Status),
    Unlocked(Result<bool, Failure>),
    Listed(Result<Vec<Item>, Failure>),
    Password {
        view: ViewId,
        item: String,
        target: Target,
        result: Result<Secret, Failure>,
    },
    Code(Result<Secret, Failure>),
    Copy(Result<Secret, Failure>),
    /// `false`: no way of 7.4 locked the vault.
    Locked(bool),
    /// After a settings job: the account (if any) and the vault's state.
    Account {
        email: Option<String>,
        lock_minutes: u32,
        status: Status,
        failure: Option<Failure>,
    },
}

impl std::fmt::Debug for Done {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the secret.
        f.write_str("vault::Done")
    }
}

/// What the window does.
pub enum Out {
    Run(Job),
    /// `fill` to this frame; the payload holds the password and is wiped
    /// when dropped.
    Send {
        view: ViewId,
        frame: String,
        kind: &'static str,
        payload: Zeroizing<String>,
    },
    /// Offer to the clipboard with the password-manager hint.
    Copy(Secret),
    /// Clear the clipboard if Berilo still owns it.
    ClearCopy,
}

pub struct Control {
    pub status: Status,
    panel: Option<Panel>,
    seen: Seen,
    offline: bool,
    busy: bool,
    notice: Option<&'static str>,
    copied_at: Option<Instant>,
    today: String,
    account: Account,
    texts: &'static Texts,
    rules: Rules,
    copied_text: &'static str,
    /// The worker runs, so the rules may reach it.
    started: bool,
}

/// The panel's copy, given by the window.
pub struct Texts {
    pub changed: &'static str,
    pub no_answer: &'static str,
    pub copied: &'static str,
    pub wrong: &'static str,
    pub not_secure: &'static str,
    pub exception: &'static str,
    pub no_form: &'static str,
    pub off_missing: &'static str,
    pub off_version: &'static str,
    pub off_setup: &'static str,
    pub off_config: &'static str,
    /// Frame site, top site.
    pub cross_site: fn(&str, &str) -> String,
    /// Item name, its site, this host.
    pub other_site: fn(&str, &str, &str) -> String,
    /// Item name, this host.
    pub first_fill: fn(&str, &str) -> String,
}

/// What the settings page shows of the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub email: Option<String>,
    pub lock_minutes: u32,
    /// A settings job is running.
    pub working: bool,
    pub failure: Option<Failure>,
}

impl Default for Account {
    fn default() -> Self {
        Self {
            email: None,
            lock_minutes: super::worker::LOCK_MINUTES_DEFAULT,
            working: false,
            failure: None,
        }
    }
}

fn refusal_text(t: &Texts, r: &Refusal) -> String {
    match r {
        Refusal::NotSecure => t.not_secure.to_owned(),
        Refusal::CrossSite { frame, top } => (t.cross_site)(frame, top),
        Refusal::CertException => t.exception.to_owned(),
        Refusal::DevTools | Refusal::Changed => t.changed.to_owned(),
    }
}

impl Control {
    pub fn new(texts: &'static Texts) -> Self {
        Self {
            status: Status::Unknown,
            panel: None,
            seen: Seen::default(),
            offline: false,
            busy: false,
            notice: None,
            copied_at: None,
            today: String::new(),
            account: Account::default(),
            texts,
            rules: Rules::default(),
            copied_text: texts.copied,
            started: false,
        }
    }

    /// The worker runs: a vault left open by a crash is locked, then the
    /// worker learns the rules and answers with the vault's state.
    pub fn start(&mut self) -> Vec<Out> {
        self.started = true;
        vec![
            Out::Run(Job::Lock),
            Out::Run(Job::Rules(self.rules.terms.clone())),
        ]
    }

    /// The person's settings, at start and by whatever way they change;
    /// `copied` says how long a copy stays. Another server than the
    /// account's locks the vault and moves nothing: only
    /// [`Self::disconnect`] does.
    pub fn set_rules(&mut self, rules: Rules, copied: &'static str) -> Vec<Out> {
        self.copied_text = copied;
        if let Some(panel) = self.panel.as_mut() {
            panel.set_rules(rules.fill);
        }
        let before = std::mem::replace(&mut self.rules, rules).terms;
        if !self.started || before == self.rules.terms {
            return Vec::new();
        }
        if before.server != self.rules.terms.server && self.account.email.is_some() {
            if !matches!(self.status, Status::Off(Off::Missing | Off::Version)) {
                self.status = Status::Off(Off::Server);
            }
            self.empty_panel();
        }
        self.account.working = true;
        vec![Out::Run(Job::Rules(self.rules.terms.clone()))]
    }

    fn empty_panel(&mut self) {
        if let Some(panel) = self.panel.as_mut() {
            panel.set_items(Vec::new());
            panel.code = None;
        }
    }

    /// logind said the session locks or the machine sleeps.
    pub fn signalled(&mut self, signal: &Signal) -> Vec<Out> {
        if super::lock::locks_by(signal, self.rules.on_sleep, self.rules.on_session) {
            self.lock_now()
        } else {
            Vec::new()
        }
    }

    /// How long a copied secret stays; `None` leaves it.
    pub fn clear_after(&self) -> Option<Duration> {
        self.rules.clear_after
    }

    /// The settings page's view of the vault.
    pub fn account(&self) -> &Account {
        &self.account
    }

    /// Settings asked to connect `email`; an address `rbw` must not get is
    /// refused here.
    pub fn connect(&mut self, email: &str) -> Vec<Out> {
        if self.account.working || !super::worker::valid_email(email) {
            self.account.failure = Some(Failure::BadData);
            return Vec::new();
        }
        self.account.working = true;
        self.account.failure = None;
        vec![Out::Run(Job::Connect {
            email: email.trim().to_owned(),
            lock_minutes: self.rules.terms.lock_minutes,
        })]
    }

    pub fn disconnect(&mut self) -> Vec<Out> {
        if self.account.working {
            return Vec::new();
        }
        self.account.working = true;
        self.panel = None;
        vec![Out::ClearCopy, Out::Run(Job::Disconnect)]
    }

    /// A new lock time (minutes, 1–60), or `None` to write the same
    /// configuration again ("Restablecer").
    pub fn configure(&mut self, lock_minutes: Option<u32>) -> Vec<Out> {
        if self.account.working || self.account.email.is_none() {
            return Vec::new();
        }
        self.account.working = true;
        let lock_minutes = lock_minutes
            .unwrap_or(self.rules.terms.lock_minutes)
            .clamp(1, 60);
        vec![Out::Run(Job::Configure { lock_minutes })]
    }

    /// The record of first fills, once read; and today's date for new ones.
    pub fn set_seen(&mut self, seen: Seen, today: String) {
        self.seen = seen;
        self.today = today;
    }

    pub fn is_open(&self) -> bool {
        self.panel.is_some()
    }

    /// The view the open panel is for.
    pub fn panel_view(&self) -> Option<ViewId> {
        self.panel.as_ref().map(|p| p.view)
    }

    /// The window is dimmed while an unlock waits on the pinentry.
    pub fn dim(&self) -> bool {
        self.status == Status::Unlocking
    }

    /// The panel opened on `view` (its fill target, if a login form was
    /// reported) or closed.
    pub fn toggle(&mut self, open: Option<(ViewId, Option<Target>)>) -> Vec<Out> {
        let Some((view, target)) = open else {
            self.close();
            return Vec::new();
        };
        if self.panel.as_ref().is_some_and(|p| p.view == view) {
            self.close();
            return Vec::new();
        }
        let mut panel = Panel::new(view, target);
        panel.set_rules(self.rules.fill);
        self.panel = Some(panel);
        self.notice = None;
        match self.status {
            Status::Open => {
                self.busy = true;
                vec![Out::Run(Job::List)]
            }
            Status::Unknown => vec![Out::Run(Job::Status)],
            _ => Vec::new(),
        }
    }

    /// The panel closes: item names and the shown code are dropped with it.
    pub fn close(&mut self) {
        self.panel = None;
        self.busy = false;
    }

    /// A native click in the panel. `now_target` reads the view's frame as
    /// it is now.
    pub fn click(
        &mut self,
        click: VaultClick,
        now_target: impl Fn(ViewId) -> Option<Target>,
    ) -> Vec<Out> {
        self.notice = None;
        match click {
            VaultClick::Toggle => Vec::new(),
            VaultClick::Unlock if self.status == Status::Locked => {
                self.status = Status::Unlocking;
                vec![Out::Run(Job::Unlock)]
            }
            VaultClick::Unlock => Vec::new(),
            VaultClick::Lock => vec![Out::Run(Job::Lock)],
            VaultClick::Row(at) => {
                let Some(panel) = self.panel.as_mut() else {
                    return Vec::new();
                };
                let view = panel.view;
                match panel.choose(at, &self.seen) {
                    Some(Pick::Fill { item, target }) => {
                        let mut outs = Vec::new();
                        let host = panel.host().unwrap_or_default();
                        // Filled without the line: kept as a confirmed one.
                        if !self.seen.contains(&item, &host) {
                            self.seen.record(&item, &host, &self.today);
                            outs.push(Out::Run(Job::SaveSeen(self.seen.clone())));
                        }
                        outs.push(Out::Run(Job::Password { view, item, target }));
                        outs
                    }
                    _ => Vec::new(),
                }
            }
            VaultClick::Confirm => {
                let Some(panel) = self.panel.as_mut() else {
                    return Vec::new();
                };
                let confirm = panel.confirm.clone();
                let view = panel.view;
                match panel.confirmed() {
                    Some(Pick::Fill { item, target }) => {
                        if let (Some(c), Ok(url)) = (confirm, url::Url::parse(&target.frame_url)) {
                            if let Some(host) = url.host_str() {
                                self.seen.record(&c.item, host, &self.today);
                            }
                        }
                        vec![
                            Out::Run(Job::SaveSeen(self.seen.clone())),
                            Out::Run(Job::Password { view, item, target }),
                        ]
                    }
                    _ => Vec::new(),
                }
            }
            VaultClick::Copy(at) | VaultClick::Code(at) => {
                let Some(id) = self
                    .panel
                    .as_ref()
                    .and_then(|p| p.rows().get(at).map(|i| i.id.clone()))
                else {
                    return Vec::new();
                };
                if matches!(click, VaultClick::Copy(_)) {
                    vec![Out::Run(Job::Copy { item: id })]
                } else {
                    vec![Out::Run(Job::Code { item: id })]
                }
            }
            VaultClick::FillCode => {
                let Some(panel) = self.panel.as_ref() else {
                    return Vec::new();
                };
                let (Some(code), Some(target)) = (panel.code.clone(), panel.target.clone()) else {
                    return Vec::new();
                };
                let view = panel.view;
                if fill::recheck(&target, now_target(view).as_ref()).is_err() {
                    self.notice = Some(self.texts.changed);
                    return Vec::new();
                }
                let payload = Zeroizing::new(serde_json::json!({ "code": code }).to_string());
                vec![Out::Send {
                    view,
                    frame: target.frame_id,
                    kind: "fill-code",
                    payload,
                }]
            }
        }
    }

    /// A worker answered. `now_target` reads the view's frame as it is now.
    pub fn done(
        &mut self,
        done: Done,
        now_target: impl Fn(ViewId) -> Option<Target>,
        now: Instant,
    ) -> Vec<Out> {
        self.busy = false;
        // What was asked before the server changed no longer counts.
        if self.status == Status::Off(Off::Server) && !matches!(done, Done::Account { .. }) {
            return Vec::new();
        }
        match done {
            Done::Status(status) => {
                self.status = status;
                if status == Status::Open && self.panel.is_some() {
                    self.busy = true;
                    return vec![Out::Run(Job::List)];
                }
                Vec::new()
            }
            Done::Unlocked(result) => {
                match result {
                    Ok(synced) => {
                        self.status = Status::Open;
                        self.offline = !synced;
                        if self.panel.is_some() {
                            self.busy = true;
                            return vec![Out::Run(Job::List)];
                        }
                    }
                    Err(Failure::BadData) => self.status = Status::Off(Off::Config),
                    Err(Failure::Timeout) => {
                        self.status = Status::Locked;
                        self.notice = Some(self.texts.no_answer);
                    }
                    Err(_) => {
                        self.status = Status::Locked;
                        self.notice = Some(self.texts.wrong);
                    }
                }
                Vec::new()
            }
            Done::Listed(result) => {
                match result {
                    Ok(items) => {
                        if let Some(panel) = self.panel.as_mut() {
                            panel.set_items(items);
                        }
                    }
                    Err(Failure::Locked) => self.status = Status::Locked,
                    Err(_) => self.notice = Some(self.texts.no_answer),
                }
                Vec::new()
            }
            Done::Password {
                view,
                item,
                target,
                result,
            } => {
                let Ok(secret) = result else {
                    self.notice = Some(self.texts.no_answer);
                    return Vec::new();
                };
                if fill::recheck(&target, now_target(view).as_ref()).is_err() {
                    self.notice = Some(self.texts.changed);
                    return Vec::new();
                }
                let user = self.panel.as_ref().and_then(|p| {
                    p.rows()
                        .into_iter()
                        .find(|i| i.id == item)
                        .map(|i| i.user.clone())
                });
                let Some(password) = secret.as_str() else {
                    return Vec::new();
                };
                let payload = Zeroizing::new(
                    serde_json::json!({ "user": user.unwrap_or_default(), "password": password })
                        .to_string(),
                );
                self.close();
                vec![Out::Send {
                    view,
                    frame: target.frame_id,
                    kind: "fill",
                    payload,
                }]
            }
            Done::Code(result) => {
                match result {
                    Ok(code) => {
                        if let Some(panel) = self.panel.as_mut() {
                            panel.code = code.as_str().map(str::to_owned);
                        }
                    }
                    Err(_) => self.notice = Some(self.texts.no_answer),
                }
                Vec::new()
            }
            Done::Copy(result) => match result {
                Ok(secret) => {
                    self.copied_at = Some(now);
                    self.notice = Some(self.copied_text);
                    vec![Out::Copy(secret)]
                }
                Err(_) => {
                    self.notice = Some(self.texts.no_answer);
                    Vec::new()
                }
            },
            Done::Account {
                email,
                lock_minutes,
                status,
                failure,
            } => {
                self.account = Account {
                    email,
                    lock_minutes,
                    working: false,
                    failure,
                };
                self.status = status;
                if status == Status::Open && self.panel.is_some() {
                    self.busy = true;
                    return vec![Out::Run(Job::List)];
                }
                self.empty_panel();
                Vec::new()
            }
            Done::Locked(locked) => {
                self.empty_panel();
                if locked {
                    self.status = Status::Locked;
                    return Vec::new();
                }
                // Still open, as far as anyone knows: say so and ask the
                // vault again.
                self.notice = Some(self.texts.no_answer);
                vec![Out::Run(Job::Status)]
            }
        }
    }

    /// The session locked, the machine sleeps, or Berilo starts or ends.
    pub fn lock_now(&mut self) -> Vec<Out> {
        if matches!(self.status, Status::Off(off) if off != Off::Server) {
            return Vec::new();
        }
        vec![Out::Run(Job::Lock)]
    }

    /// The copy's time ran out.
    pub fn tick(&mut self, now: Instant) -> Vec<Out> {
        match self.next_deadline() {
            Some(at) if now >= at => {
                self.copied_at = None;
                vec![Out::ClearCopy]
            }
            _ => Vec::new(),
        }
    }

    /// When the next copy clear is due, for the window's timer.
    pub fn next_deadline(&self) -> Option<Instant> {
        Some(self.copied_at? + self.rules.clear_after?)
    }

    /// What the panel draws, if it is open.
    pub fn shown(&self) -> Option<PanelShown> {
        let panel = self.panel.as_ref()?;
        let body = match self.status {
            Status::Off(Off::Missing) => Body::Off(self.texts.off_missing),
            Status::Off(Off::Version) => Body::Off(self.texts.off_version),
            // Both are put right in the settings.
            Status::Off(Off::NotSetUp | Off::Server) => Body::Off(self.texts.off_setup),
            Status::Off(Off::Config) => Body::Off(self.texts.off_config),
            Status::Locked => Body::Locked,
            Status::Unknown | Status::Unlocking => Body::Busy,
            Status::Open if self.busy => Body::Busy,
            Status::Open => Body::List,
        };
        let open = body == Body::List;
        let refusal = match (&panel.target, &panel.refusal) {
            (None, _) => Some(self.texts.no_form.to_owned()),
            (_, Some(r)) => Some(refusal_text(self.texts, r)),
            _ => None,
        };
        Some(PanelShown {
            site: panel.host().unwrap_or_default(),
            body,
            rows: if open {
                panel
                    .rows()
                    .iter()
                    .map(|i| (i.name.clone(), i.user.clone()))
                    .collect()
            } else {
                Vec::new()
            },
            fillable: panel.can_fill(),
            refusal,
            confirm: panel.confirm.as_ref().map(|c| match &c.other {
                Some(site) => (self.texts.other_site)(&c.name, site, &c.host),
                None => (self.texts.first_fill)(&c.name, &c.host),
            }),
            offline: open && self.offline,
            notice: self.notice,
            code: if open { panel.code.clone() } else { None },
        })
    }
}

#[cfg(test)]
mod tests {
    use berilo_settings::{
        Settings, VaultClipboard, VaultConfirm, VaultLock, VaultServer, VaultSync,
    };

    use super::*;

    const TEXTS: Texts = Texts {
        changed: "changed",
        no_answer: "no answer",
        copied: "copied",
        wrong: "wrong",
        not_secure: "not secure",
        exception: "exception",
        no_form: "no form",
        off_missing: "missing",
        off_version: "version",
        off_setup: "setup",
        off_config: "config",
        cross_site: |frame, top| format!("{frame} in {top}"),
        other_site: |name, site, host| format!("{name} of {site} on {host}"),
        first_fill: |name, host| format!("{name} on {host}"),
    };

    const ID: &str = "0b5f7c4e-1a2b-4c3d-8e9f-001122334455";

    fn target() -> Target {
        Target {
            frame_id: "f".into(),
            frame_url: "https://banco.example/login".into(),
            top_url: "https://banco.example/login".into(),
            commits: 1,
            cert_exception: false,
            devtools: false,
        }
    }

    fn item() -> Item {
        Item {
            id: ID.into(),
            name: "Banco".into(),
            user: "toni".into(),
            uris: vec!["https://banco.example".into()],
        }
    }

    fn secret(s: &str) -> Secret {
        let mut out = Secret::new();
        out.push(s.as_bytes());
        out
    }

    fn open_list(c: &mut Control) {
        c.status = Status::Open;
        c.toggle(Some((ViewId(1), Some(target()))));
        c.done(
            Done::Listed(Ok(vec![item()])),
            |_| Some(target()),
            Instant::now(),
        );
    }

    #[test]
    fn locked_vault_offers_unlock_only() {
        let mut c = Control::new(&TEXTS);
        c.status = Status::Locked;
        assert!(
            c.toggle(Some((ViewId(1), Some(target())))).is_empty(),
            "nothing runs for a locked vault"
        );
        let shown = c.shown();
        assert_eq!(shown.as_ref().map(|s| &s.body), Some(&Body::Locked));
        assert!(shown.is_some_and(|s| s.rows.is_empty()));
        assert!(matches!(
            c.click(VaultClick::Unlock, |_| None).as_slice(),
            [Out::Run(Job::Unlock)]
        ));
        assert!(c.dim(), "the window dims while the pinentry is up");
    }

    #[test]
    fn fill_aborts_if_frame_navigated() -> Result<(), Box<dyn std::error::Error>> {
        let mut c = Control::new(&TEXTS);
        open_list(&mut c);
        c.seen.record(ID, "banco.example", "x");
        let outs = c.click(VaultClick::Row(0), |_| Some(target()));
        let Some(Out::Run(Job::Password { view, item, target })) = outs.into_iter().next() else {
            return Err("expected a password job".into());
        };
        let mut moved = target.clone();
        moved.commits += 1;
        let outs = c.done(
            Done::Password {
                view,
                item,
                target,
                result: Ok(secret("s3cr3t")),
            },
            |_| Some(moved.clone()),
            Instant::now(),
        );
        assert!(outs.is_empty(), "no fill after a navigation");
        assert_eq!(c.notice, Some(TEXTS.changed));
        Ok(())
    }

    #[test]
    fn fill_sends_once_to_the_reported_frame() -> Result<(), Box<dyn std::error::Error>> {
        let mut c = Control::new(&TEXTS);
        open_list(&mut c);
        assert!(
            c.click(VaultClick::Row(0), |_| Some(target())).is_empty(),
            "first fill shows the line"
        );
        let outs = c.click(VaultClick::Confirm, |_| Some(target()));
        let job = outs.into_iter().find_map(|o| match o {
            Out::Run(Job::Password { view, item, target }) => Some((view, item, target)),
            _ => None,
        });
        let Some((view, item, target)) = job else {
            return Err("expected a password job".into());
        };
        let outs = c.done(
            Done::Password {
                view,
                item,
                target,
                result: Ok(secret("s3cr3t")),
            },
            |_| Some(super::tests::target()),
            Instant::now(),
        );
        match outs.as_slice() {
            [Out::Send {
                frame,
                kind: "fill",
                payload,
                ..
            }] => {
                assert_eq!(frame, "f");
                assert!(payload.contains("s3cr3t"));
            }
            _ => return Err("expected one fill".into()),
        }
        assert!(!c.is_open(), "the panel closes after a fill");
        Ok(())
    }

    #[test]
    fn copied_secret_cleared_after_30s() {
        let mut c = Control::new(&TEXTS);
        let t0 = Instant::now();
        let outs = c.done(Done::Copy(Ok(secret("s3cr3t"))), |_| None, t0);
        assert!(matches!(outs.as_slice(), [Out::Copy(_)]));
        assert!(c.tick(t0 + Duration::from_secs(29)).is_empty());
        assert!(matches!(c.tick(t0 + COPY_FOR).as_slice(), [Out::ClearCopy]));
        assert!(c.tick(t0 + COPY_FOR * 2).is_empty(), "once");
    }

    fn rules(change: impl FnOnce(&mut Settings)) -> Rules {
        let mut values = Settings::default();
        change(&mut values);
        Rules::from(&values)
    }

    #[test]
    fn a_copy_stays_as_long_as_the_setting_says() {
        let t0 = Instant::now();
        let after = |secs| t0 + Duration::from_secs(secs);
        for (choice, secs) in [(VaultClipboard::Sec10, 10), (VaultClipboard::Min2, 120)] {
            let mut c = Control::new(&TEXTS);
            c.set_rules(rules(|s| s.vault_clipboard = choice), "other");
            c.done(Done::Copy(Ok(secret("s3cr3t"))), |_| None, t0);
            assert_eq!(c.notice, Some("other"));
            assert_eq!(c.next_deadline(), Some(after(secs)));
            assert!(c.tick(after(secs - 1)).is_empty());
            assert!(matches!(c.tick(after(secs)).as_slice(), [Out::ClearCopy]));
        }
        let mut c = Control::new(&TEXTS);
        c.set_rules(rules(|s| s.vault_clipboard = VaultClipboard::Never), "x");
        c.done(Done::Copy(Ok(secret("s3cr3t"))), |_| None, t0);
        assert_eq!(c.next_deadline(), None);
        assert!(c.tick(after(100_000)).is_empty());
        // Back to a time: the copy still there goes by it.
        c.set_rules(Rules::default(), "x");
        assert!(matches!(c.tick(after(30)).as_slice(), [Out::ClearCopy]));
    }

    #[test]
    fn a_signal_locks_unless_its_setting_is_off_and_on_again_at_once() {
        let sleep = Signal::PrepareForSleep(true);
        let mut c = Control::new(&TEXTS);
        c.status = Status::Open;
        let locks = |c: &mut Control, signal| {
            matches!(c.signalled(signal).as_slice(), [Out::Run(Job::Lock)])
        };
        assert!(locks(&mut c, &sleep) && locks(&mut c, &Signal::Lock));
        c.set_rules(rules(|s| s.vault_on_sleep = false), "x");
        assert!(!locks(&mut c, &sleep) && locks(&mut c, &Signal::Lock));
        c.set_rules(rules(|s| s.vault_on_session = false), "x");
        assert!(locks(&mut c, &sleep) && !locks(&mut c, &Signal::LockedHint(true)));
        c.set_rules(
            rules(|s| (s.vault_on_sleep, s.vault_on_session) = (false, false)),
            "x",
        );
        assert!(!locks(&mut c, &sleep) && !locks(&mut c, &Signal::Lock));
        // The button and the start lock whatever the settings say.
        assert!(matches!(c.lock_now().as_slice(), [Out::Run(Job::Lock)]));
        assert!(matches!(c.start().first(), Some(Out::Run(Job::Lock))));
        c.set_rules(Rules::default(), "x");
        assert!(locks(&mut c, &sleep) && locks(&mut c, &Signal::Lock));
    }

    #[test]
    fn without_the_line_a_fill_still_needs_a_click_and_is_recorded() {
        let mut c = Control::new(&TEXTS);
        c.set_rules(rules(|s| s.vault_confirm = VaultConfirm::Never), "x");
        c.status = Status::Open;
        let opened = c.toggle(Some((ViewId(1), Some(target()))));
        assert!(matches!(opened.as_slice(), [Out::Run(Job::List)]));
        let listed = c.done(
            Done::Listed(Ok(vec![item()])),
            |_| Some(target()),
            Instant::now(),
        );
        assert!(listed.is_empty(), "nothing is read before the click");
        let outs = c.click(VaultClick::Row(0), |_| Some(target()));
        assert!(matches!(
            outs.as_slice(),
            [
                Out::Run(Job::SaveSeen(seen)),
                Out::Run(Job::Password { .. })
            ] if seen.contains(ID, "banco.example")
        ));
        let again = c.click(VaultClick::Row(0), |_| Some(target()));
        assert!(matches!(again.as_slice(), [Out::Run(Job::Password { .. })]));
    }

    #[test]
    fn always_asks_again_after_a_confirmed_fill() {
        let mut c = Control::new(&TEXTS);
        c.set_rules(rules(|s| s.vault_confirm = VaultConfirm::Always), "x");
        open_list(&mut c);
        c.seen.record(ID, "banco.example", "x");
        for _ in 0..2 {
            assert!(c.click(VaultClick::Row(0), |_| Some(target())).is_empty());
            assert!(c.shown().is_some_and(|s| s.confirm.is_some()));
            let outs = c.click(VaultClick::Confirm, |_| Some(target()));
            assert!(matches!(outs.last(), Some(Out::Run(Job::Password { .. }))));
        }
    }

    fn account(status: Status) -> Done {
        Done::Account {
            email: Some("a@b.es".into()),
            lock_minutes: 15,
            status,
            failure: None,
        }
    }

    fn own() -> Rules {
        rules(|s| {
            s.vault_server = VaultServer::Own;
            s.vault_url = "https://vault.example".into();
        })
    }

    #[test]
    fn another_server_locks_at_once_and_moves_nothing_by_itself() {
        let mut c = Control::new(&TEXTS);
        assert!(c.set_rules(Rules::default(), "x").is_empty());
        c.start();
        c.done(account(Status::Open), |_| None, Instant::now());
        open_list(&mut c);
        let outs = c.set_rules(own(), "x");
        assert!(
            matches!(outs.as_slice(), [Out::Run(Job::Rules(t))] if t.server.as_deref() == Some("https://vault.example")),
            "neither a purge nor a configuration"
        );
        assert_eq!(c.status, Status::Off(Off::Server));
        assert!(c.shown().is_some_and(|s| s.rows.is_empty()));
        // Answers to what was asked before bring nothing back.
        for late in [
            Done::Unlocked(Ok(true)),
            Done::Listed(Ok(vec![item()])),
            Done::Locked(true),
            Done::Copy(Ok(secret("s3cr3t"))),
            Done::Password {
                view: ViewId(1),
                item: ID.into(),
                target: target(),
                result: Ok(secret("s3cr3t")),
            },
        ] {
            assert!(c.done(late, |_| Some(target()), Instant::now()).is_empty());
            assert_eq!(c.status, Status::Off(Off::Server));
        }
        c.done(account(Status::Off(Off::Server)), |_| None, Instant::now());
        for click in [VaultClick::Unlock, VaultClick::Row(0), VaultClick::Copy(0)] {
            assert!(c.click(click, |_| Some(target())).is_empty());
        }
        assert!(matches!(
            &c.disconnect()[..],
            [Out::ClearCopy, Out::Run(Job::Disconnect)]
        ));
    }

    #[test]
    fn the_times_of_the_settings_reach_the_worker_and_a_new_account() {
        let mut c = Control::new(&TEXTS);
        c.set_rules(rules(|s| s.vault_lock = VaultLock::Min5), "x");
        assert!(matches!(
            c.start().as_slice(),
            [
                Out::Run(Job::Lock),
                Out::Run(Job::Rules(Terms {
                    lock_minutes: 5,
                    ..
                }))
            ]
        ));
        assert!(matches!(
            &c.connect("a@b.es")[..],
            [Out::Run(Job::Connect {
                lock_minutes: 5,
                ..
            })]
        ));
        let sync = rules(|s| s.vault_sync = VaultSync::Hours6);
        assert!(matches!(
            c.set_rules(sync.clone(), "x").as_slice(),
            [Out::Run(Job::Rules(Terms {
                sync_secs: 21_600,
                ..
            }))]
        ));
        assert!(c.set_rules(sync, "x").is_empty(), "once");
    }

    #[test]
    fn item_uri_never_fetched() {
        // The panel draws names and users only: no icon, no URI, nothing a
        // fetch could be made from.
        let mut c = Control::new(&TEXTS);
        open_list(&mut c);
        let shown = c.shown().map(|s| format!("{s:?}")).unwrap_or_default();
        assert!(
            !shown.contains("https://banco.example"),
            "no item URI reaches the view"
        );
    }

    #[test]
    fn locking_drops_the_list() {
        let mut c = Control::new(&TEXTS);
        open_list(&mut c);
        c.done(Done::Locked(true), |_| None, Instant::now());
        assert_eq!(c.shown().map(|s| s.body), Some(Body::Locked));
    }

    #[test]
    fn failed_lock_is_reported() {
        let mut c = Control::new(&TEXTS);
        open_list(&mut c);
        let outs = c.done(Done::Locked(false), |_| None, Instant::now());
        assert!(matches!(outs.as_slice(), [Out::Run(Job::Status)]));
        assert_eq!(c.status, Status::Open, "not shown as locked");
        assert_eq!(c.notice, Some(TEXTS.no_answer));
        assert!(c.shown().is_some_and(|s| s.rows.is_empty()));
    }

    #[test]
    fn code_fill_rechecks_the_frame_now() -> Result<(), Box<dyn std::error::Error>> {
        let mut c = Control::new(&TEXTS);
        open_list(&mut c);
        c.done(Done::Code(Ok(secret("123456"))), |_| None, Instant::now());
        let mut moved = target();
        moved.commits += 1;
        assert!(
            c.click(VaultClick::FillCode, |_| Some(moved.clone()))
                .is_empty(),
            "no code after a navigation"
        );
        assert_eq!(c.notice, Some(TEXTS.changed));
        assert!(c.click(VaultClick::FillCode, |_| None).is_empty());
        let outs = c.click(VaultClick::FillCode, |_| Some(target()));
        match outs.as_slice() {
            [Out::Send {
                kind: "fill-code",
                payload,
                ..
            }] => assert!(payload.contains("123456")),
            _ => return Err("expected one code fill".into()),
        }
        Ok(())
    }

    #[test]
    fn connect_refuses_a_bad_address() {
        let mut c = Control::new(&TEXTS);
        for bad in ["", "ana", "a@b@c", "a b@c.es", "ana@\nx", "@c.es"] {
            assert!(c.connect(bad).is_empty(), "{bad:?}");
        }
        let outs = c.connect(" ana@ejemplo.es ");
        assert!(
            matches!(&outs[..], [Out::Run(Job::Connect { email, lock_minutes: 15 })] if email == "ana@ejemplo.es")
        );
        assert!(
            c.connect("ana@ejemplo.es").is_empty(),
            "one settings job at a time"
        );
    }

    #[test]
    fn disconnect_drops_the_list_and_the_copy() {
        let mut c = Control::new(&TEXTS);
        open_list(&mut c);
        assert!(matches!(
            &c.disconnect()[..],
            [Out::ClearCopy, Out::Run(Job::Disconnect)]
        ));
        let done = Done::Account {
            email: None,
            lock_minutes: 15,
            status: Status::Off(Off::NotSetUp),
            failure: None,
        };
        assert!(c.done(done, |_| None, Instant::now()).is_empty());
        assert!(c.shown().is_none());
        assert_eq!(c.account().email, None);
        assert!(!c.account().working);
    }

    #[test]
    fn lock_time_needs_an_account_and_stays_in_range() {
        let mut c = Control::new(&TEXTS);
        assert!(c.configure(Some(30)).is_empty());
        let done = Done::Account {
            email: Some("a@b.es".into()),
            lock_minutes: 15,
            status: Status::Locked,
            failure: None,
        };
        c.done(done, |_| None, Instant::now());
        assert!(matches!(
            &c.configure(Some(500))[..],
            [Out::Run(Job::Configure { lock_minutes: 60 })]
        ));
    }
}
