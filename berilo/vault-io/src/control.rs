//! The window's vault: what a click or a worker's answer does next. Pure:
//! the window runs the [`Job`]s on a worker and does the [`Out`]s. A fill
//! re-reads the frame when the password arrives and drops it on any change.

use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use berilo_engine::ViewId;

use super::{
    fill::{self, Seen, Target},
    focus::{FocusAnswer, FocusAsk, FocusList},
    items::{ItemAnswer, ItemJob, OwnKind},
    lock::Signal,
    menu::{
        icons::{self, Icons},
        CloseAnswer, Menu, MenuClick, MenuShown, Off, Pick, Status,
    },
    rbw::{Failure, Item},
    rules::{Rules, Terms},
    save_offer::{Never, Offer},
    secret::Secret,
};

/// How long a copied password or code stays on the clipboard by default (D5).
pub const COPY_FOR: Duration = Duration::from_secs(30);
/// How soon an agent found open past its time is asked again.
const RECHECK: Duration = Duration::from_secs(60);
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
        /// The token of the focus list that asked; `None`: the menu.
        list: Option<u32>,
    },
    /// A one-time code to fill, under the same checks as a password.
    Code {
        view: ViewId,
        item: String,
        target: Target,
        list: Option<u32>,
    },
    /// What the focus list shows; never a dialog.
    Focus {
        token: u32,
        ask: FocusAsk,
    },
    Copy {
        item: String,
    },
    Lock,
    SaveSeen(Seen),
    /// The hosts whose sign-ups bring up no offer.
    SaveNever(Never),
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
    /// The vault menu's item and own-password calls.
    Items(ItemJob),
}

/// A worker's answer.
pub enum Done {
    Status(Status),
    Unlocked(Result<bool, Failure>),
    Listed(Result<Vec<Item>, Failure>),
    Code {
        view: ViewId,
        item: String,
        target: Target,
        list: Option<u32>,
        result: Result<Secret, Failure>,
    },
    Password {
        view: ViewId,
        item: String,
        target: Target,
        list: Option<u32>,
        result: Result<Secret, Failure>,
    },
    Focus {
        token: u32,
        result: Result<FocusAnswer, Failure>,
    },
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
    /// The job as it was asked, and what came of it.
    Items(ItemJob, Result<ItemAnswer, Failure>),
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
    /// Fetch `host`'s icon at `url` and say its id to [`Icons::sent`].
    Icon {
        host: String,
        url: String,
    },
    /// Call [`Control::tick`] after this long: a shown value hides then.
    Wake(Duration),
}

pub struct Control {
    pub status: Status,
    pub(crate) menu: Option<Menu>,
    /// The list under a focused field; never beside the menu.
    pub focus: Option<FocusList>,
    pub(crate) focus_token: u32,
    pub(crate) seen: Seen,
    offline: bool,
    copied_at: Option<Instant>,
    pub(crate) today: String,
    account: Account,
    pub(crate) texts: &'static Texts,
    pub(crate) rules: Rules,
    copied_text: &'static str,
    /// The worker runs, so the rules may reach it.
    started: bool,
    /// What `rbw suite` said; `None` until asked.
    pub(crate) managed: Option<bool>,
    own: OwnKind,
    own_notice: Option<OwnNotice>,
    /// The deletion the setting asked for runs.
    dropping: bool,
    pub(crate) sharing: bool,
    master_on_start: bool,
    /// A lock was asked for and its answer has not come: nothing asked
    /// before it opens or shows anything.
    locking: bool,
    /// When the agent's own lock is due, by the last answer that used it.
    idle_at: Option<Instant>,
    /// It passed, and the vault was asked whether it is still open.
    checking: bool,
    /// The sites' icons, while the vault is open.
    pub icons: Icons,
    /// The new accounts that may be saved, one per view at most.
    pub(crate) offers: Vec<Offer>,
    /// When the wake that waits for the first of them comes.
    pub(crate) offer_wake: Option<Instant>,
    pub(crate) never: Never,
}

/// The menu's copy, given by the window.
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
    pub first_code: fn(&str, &str) -> String,
    pub first_user: fn(&str, &str) -> String,
    pub own_gone: &'static str,
    pub update_needed: &'static str,
    pub changed_elsewhere: &'static str,
    pub not_saved: &'static str,
    pub save_unreachable: &'static str,
    pub save_refused: &'static str,
    pub offline: &'static str,
    pub locked_dropped: &'static str,
    pub sharing: &'static str,
    pub needs_name: &'static str,
    pub too_long: &'static str,
    /// Title and line of a creation nobody confirmed.
    pub unconfirmed: &'static str,
    pub check_list: &'static str,
}

/// What the own password's row in the settings has to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnNotice {
    /// The master is asked at start, so the one on disk was deleted.
    Dropped,
    NotSet(Failure),
    NotRemoved,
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

impl Control {
    pub fn new(texts: &'static Texts) -> Self {
        Self {
            status: Status::Unknown,
            menu: None,
            focus: None,
            focus_token: 0,
            seen: Seen::default(),
            offline: false,
            copied_at: None,
            today: String::new(),
            account: Account::default(),
            texts,
            rules: Rules::default(),
            copied_text: texts.copied,
            started: false,
            managed: None,
            own: OwnKind::None,
            own_notice: None,
            dropping: false,
            sharing: false,
            master_on_start: false,
            locking: false,
            idle_at: None,
            checking: false,
            icons: Icons::default(),
            offers: Vec::new(),
            offer_wake: None,
            never: Never::default(),
        }
    }

    /// The worker runs: a vault left open by a crash is locked, then the
    /// worker learns the rules and answers with the vault's state. With the
    /// master asked at start, an own password on disk is looked for.
    pub fn start(&mut self) -> Vec<Out> {
        self.started = true;
        let mut outs = vec![
            Out::Run(Job::Lock),
            Out::Run(Job::Rules(self.rules.terms.clone())),
        ];
        if self.master_on_start {
            outs.extend(self.ask_own());
        }
        outs
    }

    /// The person's settings, at start and by whatever way they change;
    /// `copied` says how long a copy stays. Another server than the
    /// account's locks the vault and moves nothing: only
    /// [`Self::disconnect`] does.
    pub fn set_rules(&mut self, rules: Rules, copied: &'static str) -> Vec<Out> {
        self.copied_text = copied;
        if let Some(menu) = self.menu.as_mut() {
            menu.set_rules(rules.fill);
        }
        if rules.fill != self.rules.fill {
            self.close_focus();
        }
        let before = std::mem::replace(&mut self.rules, rules).terms;
        if !self.rules.offer_save {
            self.offers.clear();
        }
        if !self.rules.icons || before.server != self.rules.terms.server {
            self.icons.clear();
        }
        if !self.started || before == self.rules.terms {
            return Vec::new();
        }
        if before.server != self.rules.terms.server && self.account.email.is_some() {
            if !matches!(self.status, Status::Off(Off::Missing | Off::Version)) {
                self.set_status(Status::Off(Off::Server));
            }
            if let Some(menu) = self.menu.as_mut() {
                menu.wipe();
            }
        }
        self.account.working = true;
        vec![Out::Run(Job::Rules(self.rules.terms.clone()))]
    }

    pub(crate) fn set_status(&mut self, status: Status) {
        self.status = status;
        self.focus_status();
        if matches!(status, Status::Off(_)) {
            self.offers.clear();
        }
        if status != Status::Open {
            self.icons.clear();
            self.idle_at = None;
            self.checking = false;
        }
        if let Some(menu) = self.menu.as_mut() {
            menu.set_status(status);
        }
    }

    fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
        if let Some(menu) = self.menu.as_mut() {
            menu.set_offline(offline);
        }
    }

    fn notify(&mut self, line: &'static str) {
        if let Some(menu) = self.menu.as_mut() {
            menu.notice = Some(line);
        }
    }

    /// logind said the session locks or the machine sleeps.
    pub fn signalled(&mut self, signal: &Signal) -> Vec<Out> {
        self.offers_signalled(signal);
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
        self.menu = None;
        self.close_focus();
        self.offers.clear();
        self.icons.clear();
        self.own = OwnKind::None;
        self.own_notice = None;
        self.dropping = false;
        vec![Out::ClearCopy, Out::Run(Job::Disconnect)]
    }

    /// A new lock time (minutes, 1–60), or `None` to write the same
    /// configuration again (`"Restablecer"`).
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
        self.menu.is_some()
    }

    /// The view the open menu is for.
    pub fn panel_view(&self) -> Option<ViewId> {
        self.menu.as_ref().map(|m| m.view)
    }

    /// The window is dimmed while an unlock waits on the pinentry.
    pub fn dim(&self) -> bool {
        self.status == Status::Unlocking
    }

    /// The setting `"Pedir la maestra al abrir Berilo"`. It promises that no
    /// key is left on disk: turned on, an own password there is deleted.
    pub fn set_master_on_start(&mut self, on: bool) -> Vec<Out> {
        let before = std::mem::replace(&mut self.master_on_start, on);
        if on && !before && self.started {
            self.ask_own()
        } else {
            Vec::new()
        }
    }

    /// Whether the screen is shared: nothing of the vault is shown then.
    /// `true` when that changed.
    pub fn set_sharing(&mut self, sharing: bool) -> bool {
        let changed = std::mem::replace(&mut self.sharing, sharing) != sharing;
        if changed {
            self.close_focus();
        }
        if let Some(menu) = self.menu.as_mut() {
            menu.set_sharing(sharing);
        }
        changed
    }

    /// The account's own password, as last asked.
    pub fn own(&self) -> OwnKind {
        self.own
    }

    pub fn own_notice(&self) -> Option<OwnNotice> {
        self.own_notice
    }

    /// Whether this `rbw` manages the vault, so an own password exists at all.
    pub fn managed(&self) -> bool {
        self.managed == Some(true)
    }

    /// The settings page shows the own password: asks what there is, once an
    /// account is there to have one.
    pub fn ask_own_for_settings(&mut self) -> Vec<Out> {
        if self.account.email.is_none() {
            return Vec::new();
        }
        self.ask_own()
    }

    /// Settings: create or change the own password, in the pinentry. Kept in
    /// the agent's memory only when the master is asked at start.
    pub fn own_set(&mut self) -> Vec<Out> {
        self.own_change(ItemJob::OwnSet {
            memory: self.master_on_start,
        })
    }

    pub fn own_remove(&mut self) -> Vec<Out> {
        self.own_change(ItemJob::OwnRemove)
    }

    fn own_change(&mut self, job: ItemJob) -> Vec<Out> {
        if self.account.working {
            return Vec::new();
        }
        self.account.working = true;
        self.account.failure = None;
        self.own_notice = None;
        vec![Out::Run(Job::Items(job))]
    }

    /// Asks what [`Self::own`] says, for the settings or a locked menu.
    pub fn ask_own(&mut self) -> Vec<Out> {
        match self.managed {
            None => vec![Out::Run(Job::Items(ItemJob::Suite))],
            Some(true) => vec![Out::Run(Job::Items(ItemJob::OwnStatus))],
            Some(false) => Vec::new(),
        }
    }

    /// The menu opened on `view` (its fill target, if a login form was
    /// reported) or closed. A changed form stays open and asks.
    pub fn toggle(&mut self, open: Option<(ViewId, Option<Target>)>) -> Vec<Out> {
        self.close_focus();
        let Some((view, target)) = open else {
            self.close();
            return Vec::new();
        };
        let same = self.panel_view() == Some(view);
        if (self.is_open() && self.close() == CloseAnswer::AskSave) || same {
            return Vec::new();
        }
        let mut menu = Menu::new(self.texts, view, target);
        menu.set_rules(self.rules.fill);
        menu.set_managed(self.managed);
        menu.set_offline(self.offline);
        menu.set_sharing(self.sharing);
        menu.set_status(self.status);
        self.menu = Some(menu);
        match self.status {
            Status::Open => self.load(),
            Status::Unknown => vec![Out::Run(Job::Status)],
            Status::Locked => self.ask_own(),
            _ => Vec::new(),
        }
    }

    fn load(&mut self) -> Vec<Out> {
        self.menu.as_mut().map(Menu::reload).unwrap_or_default()
    }

    /// The menu closes: everything read from the vault is wiped with it.
    pub fn close(&mut self) -> CloseAnswer {
        let answer = self.menu.as_mut().map_or(CloseAnswer::Closed, Menu::close);
        if answer == CloseAnswer::Closed {
            self.menu = None;
        }
        answer
    }

    /// The rows on screen name these hosts: asks for the icons not asked for
    /// yet, unless the setting is off or the vault is not open.
    pub fn icons_wanted(&mut self, hosts: &[String]) -> Vec<Out> {
        if !self.is_open() || !self.rules.icons || self.status != Status::Open {
            return Vec::new();
        }
        let server = self.rules.terms.server.as_deref();
        hosts
            .iter()
            .filter(|host| self.icons.ask(host))
            .map(|host| Out::Icon {
                host: host.clone(),
                url: icons::url(server, host),
            })
            .collect()
    }

    /// The menu goes whatever its form holds: its view is gone.
    pub fn drop_menu(&mut self) {
        self.menu = None;
    }

    /// What the menu draws, if it is open.
    pub fn menu_shown(&self, now: Instant) -> Option<MenuShown> {
        self.menu.as_ref().map(|m| m.shown(now))
    }

    /// A native click in the menu. `now_target` reads the view's frame as it
    /// is now.
    pub fn menu_click(
        &mut self,
        click: MenuClick,
        _now_target: impl Fn(ViewId) -> Option<Target>,
        now: Instant,
    ) -> Vec<Out> {
        let Some(menu) = self.menu.as_mut() else {
            return Vec::new();
        };
        menu.notice = None;
        match click {
            MenuClick::Unlock => self.unlock(),
            MenuClick::Lock => self.lock_now(),
            MenuClick::Fill(id) => self.fill(&id, false),
            MenuClick::FillCode(id) => self.fill(&id, true),
            MenuClick::Confirm => self.fill_confirmed(),
            click => {
                let outs = menu.click(click, now);
                self.settle_menu(outs, now)
            }
        }
    }

    /// A native click asked to unlock: the own password's dialog, or the
    /// master password's.
    pub(crate) fn unlock(&mut self) -> Vec<Out> {
        if self.status != Status::Locked {
            return Vec::new();
        }
        self.set_status(Status::Unlocking);
        vec![Out::Run(if self.unlocks_own() {
            Job::Items(ItemJob::UnlockOwn)
        } else {
            Job::Unlock
        })]
    }

    /// Whether an unlock asks for the own password.
    pub(crate) fn unlocks_own(&self) -> bool {
        let own = match self.own {
            OwnKind::None => false,
            // On its way out.
            OwnKind::Disk => !self.master_on_start,
            OwnKind::Memory => true,
        };
        self.managed == Some(true) && own
    }

    /// What follows the menu's own answer: the clear timer of a copy, and the
    /// close it was waiting for.
    fn settle_menu(&mut self, outs: Vec<Out>, now: Instant) -> Vec<Out> {
        if outs.iter().any(|o| matches!(o, Out::Copy(_))) {
            self.copied_at = Some(now);
            self.notify(self.copied_text);
        }
        if self.menu.as_ref().is_some_and(|m| m.closing) {
            self.menu = None;
        }
        outs
    }

    /// A fill of the password, or with `code` of the one-time code: offered
    /// for the frame's own logins only.
    fn fill(&mut self, id: &str, code: bool) -> Vec<Out> {
        let Some(menu) = self.menu.as_mut() else {
            return Vec::new();
        };
        if code && !menu.suggested().iter().any(|e| e.id == id) {
            return Vec::new();
        }
        let view = menu.view;
        let (item, target) = match menu.choose(id, &self.seen) {
            Some(Pick::Fill { item, target }) => (item, target),
            // The line is drawn first; it says what will be sent.
            Some(Pick::Confirm(_)) => {
                menu.confirm_code(code);
                return Vec::new();
            }
            None => return Vec::new(),
        };
        let mut outs = Vec::new();
        let host = menu.host().unwrap_or_default();
        // Filled without the line: kept as a confirmed one.
        if !self.seen.contains(&item, &host) {
            self.seen.record(&item, &host, &self.today);
            outs.push(Out::Run(Job::SaveSeen(self.seen.clone())));
        }
        outs.push(Out::Run(filling(code, view, item, target, None)));
        outs
    }

    fn fill_confirmed(&mut self) -> Vec<Out> {
        let Some(menu) = self.menu.as_mut() else {
            return Vec::new();
        };
        let view = menu.view;
        let line = menu.confirm().map(|c| (c.host.clone(), c.code));
        let Some(Pick::Fill { item, target }) = menu.confirmed() else {
            return Vec::new();
        };
        let (host, code) = line.unwrap_or_default();
        if !host.is_empty() {
            self.seen.record(&item, &host, &self.today);
        }
        vec![
            Out::Run(Job::SaveSeen(self.seen.clone())),
            Out::Run(filling(code, view, item, target, None)),
        ]
    }

    /// A worker answered. `now_target` reads the view's frame as it is now.
    pub fn done(
        &mut self,
        done: Done,
        now_target: impl Fn(ViewId) -> Option<Target>,
        now: Instant,
    ) -> Vec<Out> {
        let mut outs = self.answered(done, &now_target, now);
        outs.extend(self.focus_follow(&now_target, now));
        outs.extend(self.offers_follow(now));
        outs
    }

    fn answered(
        &mut self,
        done: Done,
        now_target: &impl Fn(ViewId) -> Option<Target>,
        now: Instant,
    ) -> Vec<Out> {
        if matches!(done, Done::Locked(_)) {
            self.locking = false;
        }
        // What was asked before the server changed no longer counts.
        if self.status == Status::Off(Off::Server) && !matches!(done, Done::Account { .. }) {
            return Vec::new();
        }
        if self.locking && opens(&done) {
            if let Done::Items(job, result) = &done {
                // The card that waits for it must still say how it ended.
                let _ = self.offer_saved(job, result, now);
            }
            return Vec::new();
        }
        if uses_agent(&done) {
            self.idle_at = Some(self.idle_from(now));
        }
        match done {
            Done::Status(status) => self.have_status(status, now),
            Done::Unlocked(result) => match result {
                Ok(synced) => self.unlocked(synced),
                Err(failure) => {
                    self.unlock_failed(failure);
                    Vec::new()
                }
            },
            Done::Listed(result) => {
                if matches!(result, Err(Failure::Locked)) {
                    self.set_status(Status::Locked);
                } else if let Some(menu) = self.menu.as_mut() {
                    return menu.done(Done::Listed(result), now);
                }
                Vec::new()
            }
            Done::Focus { token, result } if self.offer_reads(token) => {
                self.offer_listed(token, result, now)
            }
            Done::Focus { token, result } => self.focus_answer(token, result, now_target, now),
            Done::Password {
                list: Some(token),
                item,
                result,
                ..
            } => self.focus_filled(token, &item, false, result, now_target),
            Done::Code {
                list: Some(token),
                item,
                result,
                ..
            } => self.focus_filled(token, &item, true, result, now_target),
            Done::Password {
                view,
                item,
                target,
                result,
                ..
            } => {
                let Ok(secret) = result else {
                    self.notify(self.texts.no_answer);
                    return Vec::new();
                };
                if fill::recheck(&target, now_target(view).as_ref()).is_err() {
                    self.notify(self.texts.changed);
                    return Vec::new();
                }
                let user = self
                    .menu
                    .as_ref()
                    .and_then(|m| m.entry(&item))
                    .and_then(|e| e.user.as_deref());
                let Some(password) = secret.as_str() else {
                    return Vec::new();
                };
                let payload = fill::login_payload(user.unwrap_or_default(), password);
                self.menu = None;
                vec![Out::Send {
                    view,
                    frame: target.frame_id,
                    kind: "fill",
                    payload,
                }]
            }
            Done::Code {
                view,
                target,
                result,
                ..
            } => {
                let Ok(secret) = result else {
                    self.notify(self.texts.no_answer);
                    return Vec::new();
                };
                if fill::recheck(&target, now_target(view).as_ref()).is_err() {
                    self.notify(self.texts.changed);
                    return Vec::new();
                }
                let Some(code) = secret.as_str() else {
                    return Vec::new();
                };
                let payload = fill::code_payload(code);
                self.menu = None;
                vec![Out::Send {
                    view,
                    frame: target.frame_id,
                    kind: "fill-code",
                    payload,
                }]
            }
            Done::Copy(result) => match result {
                Ok(secret) => {
                    self.copied_at = Some(now);
                    self.notify(self.copied_text);
                    vec![Out::Copy(secret)]
                }
                Err(_) => {
                    self.notify(self.texts.no_answer);
                    Vec::new()
                }
            },
            Done::Account {
                email,
                lock_minutes,
                status,
                failure,
            } => {
                if email.is_none() {
                    self.own = OwnKind::None;
                }
                self.account = Account {
                    email,
                    lock_minutes,
                    working: false,
                    failure,
                };
                self.have_status(status, now)
            }
            Done::Items(job, result) => self.item_done(job, result, now),
            // The person already unlocks again, behind this lock.
            Done::Locked(true) if self.status == Status::Unlocking => Vec::new(),
            Done::Locked(true) => {
                self.set_status(Status::Locked);
                if self.is_open() {
                    self.ask_own()
                } else {
                    Vec::new()
                }
            }
            Done::Locked(false) => {
                // Still open, as far as anyone knows: say so and ask the
                // vault again.
                if let Some(menu) = self.menu.as_mut() {
                    menu.wipe();
                }
                self.close_focus();
                self.notify(self.texts.no_answer);
                vec![Out::Run(Job::Status)]
            }
        }
    }

    /// When the agent locks by itself if it is not used after `now`.
    fn idle_from(&self, now: Instant) -> Instant {
        now + Duration::from_secs(u64::from(self.rules.terms.lock_minutes) * 60)
    }

    fn have_status(&mut self, status: Status, now: Instant) -> Vec<Out> {
        let status = match status {
            Status::Open if self.locking => Status::Locked,
            status => status,
        };
        if std::mem::take(&mut self.checking) && [self.status, status] == [Status::Open; 2] {
            // Nothing is read again: it would keep the agent open for good.
            self.idle_at = Some(now + RECHECK);
            return Vec::new();
        }
        self.set_status(status);
        match status {
            Status::Open => {
                // The question itself does not put the agent's lock off.
                let due = self.idle_from(now);
                self.idle_at = Some(self.idle_at.map_or(due, |at| at.min(due)));
                self.load()
            }
            Status::Locked if self.is_open() => self.ask_own(),
            _ => Vec::new(),
        }
    }

    fn unlocked(&mut self, synced: bool) -> Vec<Out> {
        self.set_status(Status::Open);
        self.set_offline(!synced);
        self.load()
    }

    fn unlock_failed(&mut self, failure: Failure) {
        let (status, line) = match failure {
            Failure::BadData => (Status::Off(Off::Config), None),
            Failure::Timeout => (Status::Locked, Some(self.texts.no_answer)),
            _ => (Status::Locked, Some(self.texts.wrong)),
        };
        self.set_status(status);
        if let Some(line) = line {
            self.notify(line);
        }
    }

    fn item_done(
        &mut self,
        job: ItemJob,
        result: Result<ItemAnswer, Failure>,
        now: Instant,
    ) -> Vec<Out> {
        if let Some(outs) = self.offer_saved(&job, &result, now) {
            return outs;
        }
        match (&job, result) {
            (ItemJob::Suite, Ok(ItemAnswer::Suite(managed))) => {
                self.managed = Some(managed);
                let Some(menu) = self.menu.as_mut() else {
                    // Asked by the settings page.
                    return self.ask_own();
                };
                menu.set_managed(Some(managed));
                let mut outs = match self.status {
                    Status::Open => self.load(),
                    Status::Locked => return self.ask_own(),
                    _ => Vec::new(),
                };
                if self.master_on_start {
                    outs.extend(self.ask_own());
                }
                outs
            }
            // Not kept: asked again next time, and listed as before meanwhile.
            (ItemJob::Suite, _) => {
                self.notify(self.texts.no_answer);
                if self.is_open() && self.status == Status::Open {
                    vec![Out::Run(Job::List)]
                } else {
                    Vec::new()
                }
            }
            (ItemJob::OwnStatus, result) => {
                self.own = match result {
                    Ok(ItemAnswer::OwnStatus(kind)) => kind,
                    _ => OwnKind::None,
                };
                if self.own != OwnKind::Disk || !self.master_on_start || self.dropping {
                    return Vec::new();
                }
                self.dropping = true;
                self.account.working = true;
                vec![Out::Run(Job::Items(ItemJob::OwnRemove))]
            }
            (ItemJob::OwnSet { .. } | ItemJob::OwnRemove, result) => {
                self.account.working = false;
                self.account.failure = result.err();
                let removed = matches!(job, ItemJob::OwnRemove);
                let dropped = removed && std::mem::take(&mut self.dropping);
                self.own_notice = match self.account.failure {
                    None => dropped.then_some(OwnNotice::Dropped),
                    Some(_) if removed => Some(OwnNotice::NotRemoved),
                    // Told by the row itself, or the person's own doing.
                    Some(Failure::Cancelled | Failure::Locked) => None,
                    Some(failure) => Some(OwnNotice::NotSet(failure)),
                };
                if dropped && self.account.failure.is_some() {
                    // Asked for again with the next question, not in a loop.
                    return Vec::new();
                }
                if self.account.failure == Some(Failure::Locked) {
                    self.set_status(Status::Locked);
                }
                vec![Out::Run(Job::Items(ItemJob::OwnStatus))]
            }
            (ItemJob::UnlockOwn, result) => {
                if self.status != Status::Unlocking {
                    return Vec::new();
                }
                match result {
                    Ok(ItemAnswer::Unlocked { synced }) => self.unlocked(synced),
                    // The master password's dialog follows.
                    Err(failure @ (Failure::UseMaster | Failure::OwnGone | Failure::NoOwn)) => {
                        if failure != Failure::UseMaster {
                            self.own = OwnKind::None;
                        }
                        if failure == Failure::OwnGone {
                            self.notify(self.texts.own_gone);
                        }
                        vec![Out::Run(Job::Unlock)]
                    }
                    Err(Failure::Cancelled) => {
                        self.set_status(Status::Locked);
                        Vec::new()
                    }
                    Err(failure) => {
                        self.unlock_failed(failure);
                        Vec::new()
                    }
                    Ok(_) => Vec::new(),
                }
            }
            (_, result) => {
                match (&job, &result) {
                    (_, Err(Failure::Locked | Failure::NotLoggedIn)) => {
                        self.set_status(Status::Locked);
                        return Vec::new();
                    }
                    // A save keeps its `"Reintentar"`: it does not turn writes off.
                    (
                        ItemJob::Sync | ItemJob::Trash(_) | ItemJob::Restore(_),
                        Err(Failure::Offline),
                    ) => {
                        self.set_offline(true);
                    }
                    (ItemJob::Sync, Ok(_)) | (_, Ok(ItemAnswer::Saved { synced: true, .. })) => {
                        self.set_offline(false)
                    }
                    _ => {}
                }
                let Some(menu) = self.menu.as_mut() else {
                    return Vec::new();
                };
                let outs = menu.done(Done::Items(job, result), now);
                self.settle_menu(outs, now)
            }
        }
    }

    /// An item was written outside the menu: an open menu lists it, and the
    /// local copy gets it if it did not.
    pub(crate) fn written(&mut self, synced: bool) -> Vec<Out> {
        if synced {
            self.set_offline(false);
        }
        match self.menu.as_mut() {
            Some(menu) => menu.refresh(synced),
            None if synced => Vec::new(),
            None => vec![Out::Run(Job::Items(ItemJob::Sync))],
        }
    }

    /// The person, the session or the machine's sleep locks. The menu is
    /// wiped now: the worker may be waiting on a dialog for minutes.
    pub fn lock_now(&mut self) -> Vec<Out> {
        self.close_focus();
        match self.status {
            Status::Off(Off::Server) => {}
            Status::Off(_) => return Vec::new(),
            _ => {
                self.locking = true;
                self.set_status(Status::Locked);
            }
        }
        vec![Out::Run(Job::Lock)]
    }

    /// When [`Self::tick`] asks whether the agent locked by itself.
    pub fn idle_deadline(&self) -> Option<Instant> {
        let waits = self.status == Status::Open && !self.checking;
        self.idle_at.filter(|_| waits)
    }

    /// The copy's, a shown value's or the agent's time ran out.
    pub fn tick(&mut self, now: Instant) -> Vec<Out> {
        let mut outs = match self.menu.as_mut() {
            Some(menu) => menu.tick(now),
            None => Vec::new(),
        };
        if let Some(list) = self.focus.as_mut() {
            list.expire(now);
        }
        if self.copy_deadline().is_some_and(|at| now >= at) {
            self.copied_at = None;
            outs.push(Out::ClearCopy);
        }
        outs.extend(self.offers_tick(now));
        if self.idle_deadline().is_some_and(|at| now >= at) {
            self.checking = true;
            outs.push(Out::Run(Job::Status));
        }
        outs
    }

    fn copy_deadline(&self) -> Option<Instant> {
        Some(self.copied_at? + self.rules.clear_after?)
    }

    /// When [`Self::tick`] is next due for a copy or a shown value, for the
    /// window's timer.
    pub fn next_deadline(&self) -> Option<Instant> {
        let shown = self.menu.as_ref().and_then(Menu::next_deadline);
        let code = self.focus.as_ref().and_then(FocusList::next_deadline);
        self.copy_deadline()
            .into_iter()
            .chain(shown)
            .chain(code)
            .min()
    }
}

/// Whether the answer would open, show, copy or fill something of the vault.
fn opens(done: &Done) -> bool {
    match done {
        Done::Status(_) | Done::Locked(_) | Done::Account { .. } => false,
        Done::Items(job, _) => !matches!(
            job,
            ItemJob::Suite | ItemJob::OwnStatus | ItemJob::OwnSet { .. } | ItemJob::OwnRemove
        ),
        _ => true,
    }
}

/// Whether the call used the vault's keys, which starts the agent's time to
/// lock again. A call left out only makes the question come early.
fn uses_agent(done: &Done) -> bool {
    match done {
        Done::Unlocked(result) => result.is_ok(),
        Done::Listed(result) => result.is_ok(),
        Done::Focus { result, .. } => result.is_ok(),
        Done::Password { result, .. } | Done::Code { result, .. } | Done::Copy(result) => {
            result.is_ok()
        }
        Done::Items(job, Ok(_)) => matches!(
            job,
            ItemJob::List
                | ItemJob::Meta(_)
                | ItemJob::Get(..)
                | ItemJob::History(..)
                | ItemJob::Save(_)
                | ItemJob::Folders
                | ItemJob::OwnSet { .. }
                | ItemJob::UnlockOwn
        ),
        _ => false,
    }
}

pub(crate) fn filling(
    code: bool,
    view: ViewId,
    item: String,
    target: Target,
    list: Option<u32>,
) -> Job {
    if code {
        Job::Code {
            view,
            item,
            target,
            list,
        }
    } else {
        Job::Password {
            view,
            item,
            target,
            list,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use berilo_settings::{
        Settings, VaultClipboard, VaultConfirm, VaultLock, VaultServer, VaultSync,
    };

    use super::*;
    use crate::menu::{ListShown, MenuClick, Page};

    pub(crate) const TEXTS: Texts = Texts {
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
        first_code: |name, host| format!("code of {name} on {host}"),
        first_user: |name, host| format!("user of {name} on {host}"),
        own_gone: "own gone",
        update_needed: "update",
        changed_elsewhere: "changed elsewhere",
        not_saved: "not saved",
        save_unreachable: "unreachable",
        save_refused: "refused",
        offline: "offline",
        locked_dropped: "dropped",
        sharing: "sharing",
        needs_name: "needs name",
        too_long: "too long",
        unconfirmed: "unconfirmed",
        check_list: "check the list",
    };

    /// The settings page asks with no menu open: `suite` leads on to the
    /// own password's status.
    #[test]
    fn the_settings_learn_the_own_password_without_a_menu() {
        let mut c = Control::new(&TEXTS);
        assert!(c.ask_own_for_settings().is_empty(), "no account yet");
        c.account.email = Some("a@b.example".into());
        let outs = c.ask_own_for_settings();
        assert!(matches!(
            outs.as_slice(),
            [Out::Run(Job::Items(ItemJob::Suite))]
        ));
        let outs = c.done(
            Done::Items(ItemJob::Suite, Ok(ItemAnswer::Suite(true))),
            |_| None,
            Instant::now(),
        );
        assert!(matches!(
            outs.as_slice(),
            [Out::Run(Job::Items(ItemJob::OwnStatus))]
        ));
    }

    /// The agent locked itself while the page showed the vault open.
    #[test]
    fn a_locked_agent_refuses_an_own_password_and_is_believed() {
        let mut c = Control::new(&TEXTS);
        c.status = Status::Open;
        c.done(
            Done::Items(ItemJob::OwnSet { memory: false }, Err(Failure::Locked)),
            |_| None,
            Instant::now(),
        );
        assert_eq!(c.status, Status::Locked);
    }

    /// The setting off: no request at all; on: one per host, while open.
    #[test]
    fn setting_off_asks_nothing() {
        let hosts = vec!["bank.example.com".to_owned()];
        let mut c = Control::new(&TEXTS);
        c.status = Status::Open;
        c.toggle(Some((ViewId(1), None)));
        c.set_rules(rules(|s| s.vault_icons = false), "x");
        assert!(c.icons_wanted(&hosts).is_empty());
        c.set_rules(rules(|_| {}), "x");
        let outs = c.icons_wanted(&hosts);
        assert!(matches!(
            outs.as_slice(),
            [Out::Icon { url, .. }]
                if url == "https://icons.bitwarden.net/bank.example.com/icon.png"
        ));
        assert!(c.icons_wanted(&hosts).is_empty(), "asked once");
        c.icons.sent("bank.example.com", berilo_engine::FetchId(7));
        assert!(c
            .icons
            .arrived(berilo_engine::FetchId(7), Some((vec![0; 4], (1, 1)))));
        assert_eq!(c.icons.ready().count(), 1);
        c.set_status(Status::Locked);
        assert_eq!(c.icons.ready().count(), 0, "dropped on lock");
        assert!(c.icons_wanted(&hosts).is_empty(), "locked asks nothing");
    }

    pub(crate) const ID: &str = "0b5f7c4e-1a2b-4c3d-8e9f-001122334455";

    pub(crate) fn target() -> Target {
        Target {
            frame_id: "f".into(),
            frame_url: "https://banco.example/login".into(),
            top_url: "https://banco.example/login".into(),
            commits: 1,
            cert_exception: false,
            devtools: false,
        }
    }

    pub(crate) fn item() -> Item {
        Item {
            id: ID.into(),
            name: "Banco".into(),
            user: "toni".into(),
            uris: vec!["https://banco.example".into()],
        }
    }

    pub(crate) fn secret(s: &str) -> Secret {
        let mut out = Secret::new();
        out.push(s.as_bytes());
        out
    }

    fn notice(c: &Control) -> Option<&'static str> {
        c.menu.as_ref().and_then(|m| m.notice)
    }

    fn click(
        c: &mut Control,
        click: MenuClick,
        now_target: impl Fn(ViewId) -> Option<Target>,
    ) -> Vec<Out> {
        c.menu_click(click, now_target, Instant::now())
    }

    fn fill() -> MenuClick {
        MenuClick::Fill(ID.into())
    }

    fn page(c: &Control) -> Option<Page> {
        c.menu_shown(Instant::now()).map(|s| s.page)
    }

    fn listed(c: &Control) -> Option<ListShown> {
        match page(c)? {
            Page::List(list) => Some(list),
            _ => None,
        }
    }

    /// Whether the menu draws no row.
    fn no_rows(c: &Control) -> bool {
        listed(c).is_none_or(|l| l.suggestions.is_empty() && l.all.is_empty())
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
            matches!(
                c.toggle(Some((ViewId(1), Some(target())))).as_slice(),
                [Out::Run(Job::Items(ItemJob::Suite))]
            ),
            "only a question that needs no agent"
        );
        assert_eq!(page(&c), Some(Page::Locked));
        assert!(matches!(
            click(&mut c, MenuClick::Unlock, |_| None).as_slice(),
            [Out::Run(Job::Unlock)]
        ));
        assert!(c.dim(), "the window dims while the pinentry is up");
    }

    #[test]
    fn fill_aborts_if_frame_navigated() -> Result<(), Box<dyn std::error::Error>> {
        let mut c = Control::new(&TEXTS);
        open_list(&mut c);
        c.seen.record(ID, "banco.example", "x");
        let outs = click(&mut c, fill(), |_| Some(target()));
        let Some(Out::Run(Job::Password {
            view, item, target, ..
        })) = outs.into_iter().next()
        else {
            return Err("expected a password job".into());
        };
        let mut moved = target.clone();
        moved.commits += 1;
        let outs = c.done(
            Done::Password {
                view,
                item,
                target,
                list: None,
                result: Ok(secret("s3cr3t")),
            },
            |_| Some(moved.clone()),
            Instant::now(),
        );
        assert!(outs.is_empty(), "no fill after a navigation");
        assert_eq!(notice(&c), Some(TEXTS.changed));
        Ok(())
    }

    #[test]
    fn fill_sends_once_to_the_reported_frame() -> Result<(), Box<dyn std::error::Error>> {
        let mut c = Control::new(&TEXTS);
        c.set_rules(rules(|s| s.vault_confirm = VaultConfirm::First), "x");
        open_list(&mut c);
        assert!(
            click(&mut c, fill(), |_| Some(target())).is_empty(),
            "first fill shows the line"
        );
        let outs = click(&mut c, MenuClick::Confirm, |_| Some(target()));
        let job = outs.into_iter().find_map(|o| match o {
            Out::Run(Job::Password {
                view, item, target, ..
            }) => Some((view, item, target)),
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
                list: None,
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

    pub(crate) fn rules(change: impl FnOnce(&mut Settings)) -> Rules {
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
            open_list(&mut c);
            c.done(Done::Copy(Ok(secret("s3cr3t"))), |_| None, t0);
            assert_eq!(notice(&c), Some("other"));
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
        assert!(matches!(
            opened.as_slice(),
            [Out::Run(Job::Items(ItemJob::Suite))]
        ));
        let listed = c.done(
            Done::Listed(Ok(vec![item()])),
            |_| Some(target()),
            Instant::now(),
        );
        assert!(listed.is_empty(), "nothing is read before the click");
        let outs = click(&mut c, fill(), |_| Some(target()));
        assert!(matches!(
            outs.as_slice(),
            [
                Out::Run(Job::SaveSeen(seen)),
                Out::Run(Job::Password { .. })
            ] if seen.contains(ID, "banco.example")
        ));
        let again = click(&mut c, fill(), |_| Some(target()));
        assert!(matches!(again.as_slice(), [Out::Run(Job::Password { .. })]));
    }

    #[test]
    fn always_asks_again_after_a_confirmed_fill() {
        let mut c = Control::new(&TEXTS);
        c.set_rules(rules(|s| s.vault_confirm = VaultConfirm::Always), "x");
        open_list(&mut c);
        c.seen.record(ID, "banco.example", "x");
        for _ in 0..2 {
            assert!(click(&mut c, fill(), |_| Some(target())).is_empty());
            assert!(listed(&c).is_some_and(|l| l.confirm.is_some()));
            let outs = click(&mut c, MenuClick::Confirm, |_| Some(target()));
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
        assert!(no_rows(&c));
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
                list: None,
                result: Ok(secret("s3cr3t")),
            },
        ] {
            assert!(c.done(late, |_| Some(target()), Instant::now()).is_empty());
            assert_eq!(c.status, Status::Off(Off::Server));
        }
        c.done(account(Status::Off(Off::Server)), |_| None, Instant::now());
        for asked in [MenuClick::Unlock, fill(), MenuClick::Copy(ID.into())] {
            assert!(click(&mut c, asked, |_| Some(target())).is_empty());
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
        let shown = page(&c).map(|p| format!("{p:?}")).unwrap_or_default();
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
        assert_eq!(page(&c), Some(Page::Locked));
    }

    #[test]
    fn failed_lock_is_reported() {
        let mut c = Control::new(&TEXTS);
        open_list(&mut c);
        let outs = c.done(Done::Locked(false), |_| None, Instant::now());
        assert!(matches!(outs.as_slice(), [Out::Run(Job::Status)]));
        assert_eq!(c.status, Status::Open, "not shown as locked");
        assert_eq!(notice(&c), Some(TEXTS.no_answer));
        assert!(no_rows(&c));
    }

    fn fill_code() -> MenuClick {
        MenuClick::FillCode(ID.into())
    }

    fn code_done(target: Target) -> Done {
        Done::Code {
            view: ViewId(1),
            item: ID.into(),
            target,
            list: None,
            result: Ok(secret("123456")),
        }
    }

    #[test]
    fn a_code_fill_asks_once_sends_once_and_closes() -> Result<(), Box<dyn std::error::Error>> {
        let mut c = Control::new(&TEXTS);
        c.set_rules(rules(|s| s.vault_confirm = VaultConfirm::First), "x");
        open_list(&mut c);
        assert!(click(&mut c, fill_code(), |_| Some(target())).is_empty());
        assert_eq!(
            listed(&c).and_then(|l| l.confirm),
            Some("code of Banco on banco.example".into())
        );
        let outs = click(&mut c, MenuClick::Confirm, |_| Some(target()));
        assert!(matches!(
            outs.as_slice(),
            [Out::Run(Job::SaveSeen(_)), Out::Run(Job::Code { .. })]
        ));
        let outs = c.done(code_done(target()), |_| Some(target()), Instant::now());
        match outs.as_slice() {
            [Out::Send {
                frame,
                kind: "fill-code",
                payload,
                ..
            }] => {
                assert_eq!(frame, "f");
                assert!(payload.contains("123456"));
            }
            _ => return Err("expected one code fill".into()),
        }
        assert!(!c.is_open(), "the menu closes after a fill");
        Ok(())
    }

    #[test]
    fn a_code_fill_is_refused_where_a_password_fill_is() {
        let plain = Target {
            frame_url: "http://banco.example/login".into(),
            top_url: "http://banco.example/login".into(),
            ..target()
        };
        let framed = Target {
            frame_url: "https://otro.example/login".into(),
            ..target()
        };
        let excepted = Target {
            cert_exception: true,
            ..target()
        };
        let devtools = Target {
            devtools: true,
            ..target()
        };
        for refused in [
            Some(plain),
            Some(framed),
            Some(excepted),
            Some(devtools),
            None,
        ] {
            let mut c = Control::new(&TEXTS);
            c.set_rules(rules(|s| s.vault_confirm = VaultConfirm::Never), "x");
            c.status = Status::Open;
            c.toggle(Some((ViewId(1), refused.clone())));
            c.done(Done::Listed(Ok(vec![item()])), |_| None, Instant::now());
            for asked in [fill(), fill_code(), MenuClick::Confirm] {
                assert!(
                    click(&mut c, asked, |_| refused.clone()).is_empty(),
                    "{refused:?}"
                );
            }
        }
        // Another site's item had no code to fill.
        let mut c = Control::new(&TEXTS);
        open_list(&mut c);
        c.done(
            Done::Listed(Ok(vec![Item {
                uris: vec!["https://otro.example".into()],
                ..item()
            }])),
            |_| Some(target()),
            Instant::now(),
        );
        assert!(click(&mut c, fill_code(), |_| Some(target())).is_empty());
        assert!(listed(&c).is_some_and(|l| l.confirm.is_none()));
    }

    #[test]
    fn a_code_fill_rechecks_the_frame_when_the_code_arrives() {
        let mut c = Control::new(&TEXTS);
        c.set_rules(rules(|s| s.vault_confirm = VaultConfirm::Never), "x");
        open_list(&mut c);
        // Filling shows nothing, so a shared screen does not stop it (6.4).
        c.set_sharing(true);
        let outs = click(&mut c, fill_code(), |_| Some(target()));
        assert!(matches!(outs.last(), Some(Out::Run(Job::Code { .. }))));
        let mut moved = target();
        moved.commits += 1;
        let outs = c.done(code_done(target()), |_| Some(moved.clone()), Instant::now());
        assert!(outs.is_empty(), "no code after a navigation");
        assert_eq!(notice(&c), Some(TEXTS.changed));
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
        assert!(c.menu_shown(Instant::now()).is_none());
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
