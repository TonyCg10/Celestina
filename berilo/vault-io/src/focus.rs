//! The vault list under a focused field (BER-22, threat model 7.5–7.7): what it reads, shows and does on a key or a click. Pure: the window's `Control` runs the jobs. A report only opens it; only a click or a key on the armed list fills.

use std::time::{Duration, Instant};

use url::Url;
use zeroize::Zeroize;

use berilo_engine::{bridge::FieldKind, ViewId};
use berilo_prompts::ARM_AFTER;
use berilo_settings::VaultConfirm;

use super::{
    control::{filling, Control, Job, Out},
    fill::{self, Target},
    items::ItemKind,
    matching::{self, Key},
    menu::{icons, RowShown, Status, Text},
    rbw::{Failure, Item},
    secret::Secret,
};

/// How many accounts of the site have their one-time code read.
pub const CODES_MAX: usize = 3;

/// A focused field the guard let through, with the frame that reported it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldRequest {
    pub view: ViewId,
    pub kind: FieldKind,
    /// Said by `autocomplete` or a password field, not guessed by name.
    pub sure: bool,
    pub target: Target,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusKey {
    Up,
    Down,
    Enter,
    Escape,
    /// Any other key that types or edits.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusClick {
    /// An account or code row; the first-fill line is row 0.
    Row(usize),
    Unlock,
    Search,
}

/// What the worker reads for the list, without ever showing a dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocusAsk {
    List,
    /// The one-time codes of these items, [`CODES_MAX`] at most.
    Codes(Vec<String>),
}

pub enum FocusAnswer {
    List(Found),
    /// The items asked for that have a one-time code, in the order asked.
    Codes(Vec<CodeRead>),
}

pub struct CodeRead {
    pub item: String,
    /// `None`: it could not be read without asking the person.
    pub code: Option<Secret>,
    pub until: Instant,
}

/// Every login of the vault as read, wiped on drop.
pub struct Found(Vec<Item>);

impl Found {
    pub fn new(items: Vec<Item>) -> Self {
        Self(items)
    }

    /// Whether a login of `site` has this user name, case ignored. Without a
    /// name to go by, any login of the site counts: a page that sets a new
    /// password looks like one that makes an account.
    pub(crate) fn has(self, site: &Key, user: &str) -> bool {
        fn folded(name: &str) -> impl Iterator<Item = char> + '_ {
            name.trim().chars().flat_map(char::to_lowercase)
        }
        self.0.iter().any(|i| {
            matching::offered(&i.uris, site)
                && (user.is_empty() || folded(&i.user).eq(folded(user)))
        })
    }

    /// The site's rows by name; everything else is wiped here.
    fn of_site(mut self, site: &Key, with_user: bool) -> Vec<RowShown> {
        let mut rows: Vec<RowShown> = self
            .0
            .iter_mut()
            .filter(|i| matching::offered(&i.uris, site) && !(with_user && i.user.is_empty()))
            .map(|i| RowShown {
                id: std::mem::take(&mut i.id),
                kind: ItemKind::Login,
                name: Text::from(std::mem::take(&mut i.name)),
                user: (!i.user.is_empty()).then(|| Text::from(std::mem::take(&mut i.user))),
                fillable: true,
                deleted: None,
                icon: i.uris.iter().find_map(|uri| icons::eligible(uri)),
            })
            .collect();
        // Compared in place: a cached key would be one more copy to wipe.
        fn folded(row: &RowShown) -> impl Iterator<Item = char> + '_ {
            row.name.as_str().chars().flat_map(char::to_lowercase)
        }
        rows.sort_by(|a, b| folded(a).cmp(folded(b)));
        rows
    }
}

impl Drop for Found {
    fn drop(&mut self) {
        for item in &mut self.0 {
            item.id.zeroize();
            item.name.zeroize();
            item.user.zeroize();
            item.uris.iter_mut().for_each(Zeroize::zeroize);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CodeRow {
    pub name: Text,
    /// `None`: not read, or its time is over. The click asks for a new one.
    pub code: Option<Text>,
    /// Seconds the code still counts.
    pub left: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FocusPage {
    /// Nothing is drawn.
    Loading,
    Accounts(Vec<RowShown>),
    /// The first-fill line.
    Confirm(Text),
    Locked {
        /// The unlock asks for the own password.
        own: bool,
    },
    Empty,
    Codes(Vec<CodeRow>),
    Sharing,
}

/// What the list draws.
#[derive(Clone, Debug, PartialEq)]
pub struct FocusShown {
    pub host: String,
    /// Among the page's rows; the search row comes after the accounts.
    pub selected: Option<usize>,
    pub page: FocusPage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Waits for the vault's state.
    Status,
    Locked,
    Reading,
    ReadingCodes,
    Accounts,
    Codes,
    /// The first-fill line of this row.
    Confirm(usize),
    Empty,
    Sharing,
}

pub struct FocusList {
    token: u32,
    view: ViewId,
    kind: FieldKind,
    sure: bool,
    target: Target,
    host: String,
    stage: Stage,
    rows: Vec<RowShown>,
    /// One per row, in a code field.
    codes: Vec<Option<(Text, Instant)>>,
    line: Text,
    selected: Option<usize>,
    /// When what is on show last appeared, moved or changed.
    since: Instant,
    own: bool,
    unlocking: bool,
    /// The choice was made; its password or code is on its way.
    filling: bool,
}

impl std::fmt::Debug for FocusList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FocusList")
    }
}

impl Drop for FocusList {
    fn drop(&mut self) {
        self.forget();
    }
}

impl FocusList {
    fn new(token: u32, req: FieldRequest, host: String, now: Instant) -> Self {
        Self {
            token,
            view: req.view,
            kind: req.kind,
            sure: req.sure,
            target: req.target,
            host,
            stage: Stage::Status,
            rows: Vec::new(),
            codes: Vec::new(),
            line: Text::default(),
            selected: None,
            since: now,
            own: false,
            unlocking: false,
            filling: false,
        }
    }

    /// The view whose field it hangs under.
    pub fn view(&self) -> ViewId {
        self.view
    }

    /// The frame that reported the field.
    pub fn frame_id(&self) -> &str {
        &self.target.frame_id
    }

    /// Drops what came from the vault; names and codes wipe themselves.
    fn forget(&mut self) {
        for row in &mut self.rows {
            row.id.zeroize();
            row.icon.zeroize();
        }
        self.rows.clear();
        self.codes.clear();
        self.line = Text::default();
        self.selected = None;
    }

    /// Puts `stage` on show, unarmed.
    fn show(&mut self, stage: Stage, now: Instant) {
        self.stage = stage;
        self.selected = None;
        self.since = now;
    }

    fn armed(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) >= ARM_AFTER
    }

    fn visible(&self) -> bool {
        !matches!(
            self.stage,
            Stage::Status | Stage::Reading | Stage::ReadingCodes
        )
    }

    fn choices(&self) -> usize {
        match self.stage {
            Stage::Accounts => self.rows.len() + 1,
            Stage::Codes => self.rows.len(),
            Stage::Locked | Stage::Confirm(_) | Stage::Empty => 1,
            _ => 0,
        }
    }

    /// The click the choice `at` stands for.
    fn choice(&self, at: usize) -> FocusClick {
        match self.stage {
            Stage::Locked => FocusClick::Unlock,
            Stage::Empty => FocusClick::Search,
            Stage::Accounts if at == self.rows.len() => FocusClick::Search,
            _ => FocusClick::Row(at),
        }
    }

    /// Moves the selection round; `false` when there is nothing to select.
    fn step(&mut self, down: bool) -> bool {
        let count = self.choices();
        if count == 0 {
            return false;
        }
        if !self.filling {
            self.selected = Some(match (self.selected, down) {
                (None, true) => 0,
                (None, false) => count - 1,
                (Some(at), true) => (at + 1) % count,
                (Some(at), false) => (at + count - 1) % count,
            });
        }
        true
    }

    /// Wipes the codes whose time is over.
    pub(crate) fn expire(&mut self, now: Instant) {
        for code in &mut self.codes {
            code.take_if(|(_, until)| *until <= now);
        }
    }

    /// When the next code is over.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.codes.iter().flatten().map(|(_, until)| *until).min()
    }

    fn code_row(&self, at: usize, now: Instant) -> CodeRow {
        let live = self
            .codes
            .get(at)
            .and_then(Option::as_ref)
            .filter(|(_, until)| *until > now);
        CodeRow {
            name: self.rows[at].name.clone(),
            code: live.map(|(code, _)| code.clone()),
            left: live.map_or(0, |(_, until)| {
                (*until - now + Duration::from_millis(999)).as_secs()
            }),
        }
    }

    pub fn shown(&self, now: Instant) -> FocusShown {
        FocusShown {
            host: self.host.clone(),
            selected: self.selected,
            page: match self.stage {
                Stage::Status | Stage::Reading | Stage::ReadingCodes => FocusPage::Loading,
                Stage::Locked => FocusPage::Locked { own: self.own },
                Stage::Accounts => FocusPage::Accounts(self.rows.clone()),
                Stage::Codes => FocusPage::Codes(
                    (0..self.rows.len())
                        .map(|at| self.code_row(at, now))
                        .collect(),
                ),
                Stage::Confirm(_) => FocusPage::Confirm(self.line.clone()),
                Stage::Empty => FocusPage::Empty,
                Stage::Sharing => FocusPage::Sharing,
            },
        }
    }
}

impl Control {
    /// A field got the focus after real input: its list replaces the last
    /// one. Nothing is sent to the page, now or for any answer to come.
    pub fn field(&mut self, req: FieldRequest, now: Instant) -> Vec<Out> {
        self.close_focus();
        if self.menu.is_some()
            || matches!(self.status, Status::Off(_) | Status::Unlocking)
            || fill::check(&req.target).is_err()
        {
            return Vec::new();
        }
        let url = Url::parse(&req.target.frame_url).ok();
        let Some(host) = url.as_ref().and_then(Url::host_str) else {
            return Vec::new();
        };
        let target = req.target.clone();
        self.focus_token = self.focus_token.wrapping_add(1);
        self.focus = Some(FocusList::new(self.focus_token, req, host.to_owned(), now));
        if self.status == Status::Unknown {
            return vec![Out::Run(Job::Status)];
        }
        self.focus_follow(&|_| Some(target.clone()), now)
    }

    /// The list goes, and all it read from the vault is wiped.
    pub fn close_focus(&mut self) {
        self.focus = None;
    }

    /// The card moved: its rows are not where the person aimed.
    pub fn focus_moved(&mut self, now: Instant) {
        if let Some(list) = &mut self.focus {
            list.since = now;
        }
    }

    /// The person's own choice on the list runs, perhaps behind the
    /// pinentry's dialog: losing the keyboard to it must not close the list.
    pub fn focus_waits(&self) -> bool {
        self.focus
            .as_ref()
            .is_some_and(|list| list.filling || self.status == Status::Unlocking)
    }

    /// A key with the list up; `true`: it was the list's, the page must not
    /// see it.
    pub fn focus_key(
        &mut self,
        key: FocusKey,
        now_target: Option<Target>,
        now: Instant,
    ) -> (bool, Vec<Out>) {
        let Some(list) = &mut self.focus else {
            return (false, Vec::new());
        };
        let visible = list.visible();
        match key {
            FocusKey::Other | FocusKey::Escape => {
                self.close_focus();
                (visible && key == FocusKey::Escape, Vec::new())
            }
            FocusKey::Up | FocusKey::Down => (list.step(key == FocusKey::Down), Vec::new()),
            FocusKey::Enter => match list.selected.map(|at| list.choice(at)) {
                Some(click) => (true, self.focus_click(click, now_target, now)),
                None => (false, Vec::new()),
            },
        }
    }

    /// A native click on the list, or Enter on its selection. Before the
    /// list is armed it does nothing.
    pub fn focus_click(
        &mut self,
        click: FocusClick,
        now_target: Option<Target>,
        now: Instant,
    ) -> Vec<Out> {
        let Some(list) = &mut self.focus else {
            return Vec::new();
        };
        let offered = (0..list.choices()).any(|at| list.choice(at) == click);
        if !offered || list.filling || !list.armed(now) {
            return Vec::new();
        }
        if fill::recheck(&list.target, now_target.as_ref()).is_err() {
            self.close_focus();
            return Vec::new();
        }
        match click {
            FocusClick::Row(at) => self.focus_pick(at, now),
            FocusClick::Unlock => {
                list.unlocking = true;
                self.unlock()
            }
            FocusClick::Search => {
                let view = list.view;
                // Only a login form is something the menu's fill can meet.
                let target = now_target.filter(|_| list.kind == FieldKind::Login);
                self.toggle(Some((view, target)))
            }
        }
    }

    /// A row, or the first-fill line, was chosen: the line, or the fill.
    fn focus_pick(&mut self, at: usize, now: Instant) -> Vec<Out> {
        let Some(list) = &mut self.focus else {
            return Vec::new();
        };
        let (at, confirmed) = match list.stage {
            Stage::Confirm(row) => (row, true),
            _ => (at, false),
        };
        let Some(row) = list.rows.get(at) else {
            return Vec::new();
        };
        let seen = self.seen.contains(&row.id, &list.host);
        let known = match self.rules.fill.confirm {
            VaultConfirm::First => seen,
            VaultConfirm::Always => false,
            VaultConfirm::Never => true,
        };
        if !known && !confirmed {
            let line = match list.kind {
                FieldKind::Login => self.texts.first_fill,
                FieldKind::User => self.texts.first_user,
                FieldKind::Code => self.texts.first_code,
            };
            list.line = Text::from(line(row.name.as_str(), &list.host));
            list.show(Stage::Confirm(at), now);
            // The line is one more click or Enter, whichever way it was asked.
            list.selected = Some(0);
            return Vec::new();
        }
        if list.kind == FieldKind::User {
            let out = Out::Send {
                view: list.view,
                frame: list.target.frame_id.clone(),
                kind: "fill-user",
                payload: fill::user_payload(row.user.as_ref().map_or("", Text::as_str)),
            };
            self.close_focus();
            return vec![out];
        }
        let mut outs = Vec::new();
        if confirmed || !seen {
            self.seen.record(&row.id, &list.host, &self.today);
            outs.push(Out::Run(Job::SaveSeen(self.seen.clone())));
        }
        outs.push(Out::Run(filling(
            list.kind == FieldKind::Code,
            list.view,
            row.id.clone(),
            list.target.clone(),
            Some(list.token),
        )));
        list.filling = true;
        outs
    }

    /// The password or code the list asked for. One of a list that closed is
    /// dropped; the frame is read once more before anything is sent.
    pub(crate) fn focus_filled(
        &mut self,
        token: u32,
        item: &str,
        code: bool,
        result: Result<Secret, Failure>,
        now_target: &impl Fn(ViewId) -> Option<Target>,
    ) -> Vec<Out> {
        let asked = |list: &mut FocusList| {
            list.token == token && list.filling && (list.kind == FieldKind::Code) == code
        };
        let Some(list) = self.focus.take_if(asked) else {
            return Vec::new();
        };
        let Some(row) = list.rows.iter().find(|row| row.id == item) else {
            return Vec::new();
        };
        if fill::recheck(&list.target, now_target(list.view).as_ref()).is_err() {
            return Vec::new();
        }
        let Ok(secret) = result else {
            return Vec::new();
        };
        let Some(value) = secret.as_str() else {
            return Vec::new();
        };
        let user = row.user.as_ref().map_or("", Text::as_str);
        let (kind, payload) = if code {
            ("fill-code", fill::code_payload(value))
        } else {
            ("fill", fill::login_payload(user, value))
        };
        vec![Out::Send {
            view: list.view,
            frame: list.target.frame_id.clone(),
            kind,
            payload,
        }]
    }

    /// The vault's state changed: only a list that waits for it stays.
    pub(crate) fn focus_status(&mut self) {
        let stays = |list: &FocusList| match (self.status, list.stage) {
            (Status::Off(_), _) => false,
            (Status::Open, _) => true,
            (_, stage) => matches!(stage, Stage::Status | Stage::Locked | Stage::Sharing),
        };
        if self.focus.as_ref().is_some_and(|list| !stays(list)) {
            self.close_focus();
        }
    }

    /// Takes a list that waits for the vault's state to where it is now.
    pub(crate) fn focus_follow(
        &mut self,
        now_target: &impl Fn(ViewId) -> Option<Target>,
        now: Instant,
    ) -> Vec<Out> {
        let own = self.unlocks_own();
        let Some(list) = &mut self.focus else {
            return Vec::new();
        };
        if !matches!(list.stage, Stage::Status | Stage::Locked) {
            return Vec::new();
        }
        match self.status {
            Status::Unknown | Status::Unlocking => Vec::new(),
            Status::Off(_) => {
                self.close_focus();
                Vec::new()
            }
            // Without a name read, a guess cannot be told from a newsletter.
            Status::Locked if !list.sure => {
                self.close_focus();
                Vec::new()
            }
            Status::Locked if self.sharing => {
                list.show(Stage::Sharing, now);
                Vec::new()
            }
            Status::Locked => {
                let first = list.stage == Stage::Status;
                if first || list.own != own || std::mem::take(&mut list.unlocking) {
                    list.own = own;
                    list.show(Stage::Locked, now);
                }
                if first {
                    self.ask_own()
                } else {
                    Vec::new()
                }
            }
            Status::Open => {
                let moved = fill::recheck(&list.target, now_target(list.view).as_ref()).is_err();
                if moved || (self.sharing && !list.sure) {
                    self.close_focus();
                    return Vec::new();
                }
                if self.sharing {
                    list.show(Stage::Sharing, now);
                    return Vec::new();
                }
                list.show(Stage::Reading, now);
                self.focus_ask(FocusAsk::List)
            }
        }
    }

    /// Each read has a token of its own: only its answer is taken.
    fn focus_ask(&mut self, ask: FocusAsk) -> Vec<Out> {
        self.focus_token = self.focus_token.wrapping_add(1);
        let token = self.focus_token;
        if let Some(list) = &mut self.focus {
            list.token = token;
        }
        vec![Out::Run(Job::Focus { token, ask })]
    }

    pub(crate) fn focus_answer(
        &mut self,
        token: u32,
        result: Result<FocusAnswer, Failure>,
        now_target: &impl Fn(ViewId) -> Option<Target>,
        now: Instant,
    ) -> Vec<Out> {
        let Some(list) = self.focus.as_mut().filter(|list| list.token == token) else {
            return Vec::new();
        };
        if !matches!(list.stage, Stage::Reading | Stage::ReadingCodes) {
            return Vec::new();
        }
        if fill::recheck(&list.target, now_target(list.view).as_ref()).is_err() {
            self.close_focus();
            return Vec::new();
        }
        match result {
            Err(Failure::Locked | Failure::NotLoggedIn) => {
                // The agent locked by itself: `focus_follow` offers to unlock.
                list.forget();
                list.stage = Stage::Status;
                self.set_status(Status::Locked);
                Vec::new()
            }
            Ok(FocusAnswer::List(found)) if list.stage == Stage::Reading => {
                let site = Url::parse(&list.target.frame_url)
                    .ok()
                    .and_then(|url| matching::key_by(&url, self.rules.fill.matching));
                if let Some(site) = site {
                    list.rows = found.of_site(&site, list.kind == FieldKind::User);
                }
                if list.rows.is_empty() {
                    self.focus_empty(now);
                } else if list.kind == FieldKind::Code {
                    list.stage = Stage::ReadingCodes;
                    let ids = list.rows.iter().take(CODES_MAX);
                    let ids = ids.map(|row| row.id.clone()).collect();
                    return self.focus_ask(FocusAsk::Codes(ids));
                } else {
                    list.show(Stage::Accounts, now);
                }
                Vec::new()
            }
            Ok(FocusAnswer::Codes(read)) if list.stage == Stage::ReadingCodes => {
                let mut rows = std::mem::take(&mut list.rows);
                for code in read {
                    let Some(at) = rows.iter().position(|row| row.id == code.item) else {
                        continue;
                    };
                    list.rows.push(rows.swap_remove(at));
                    let digits = code.code.as_ref().and_then(Secret::as_str);
                    list.codes.push(digits.map(|d| (Text::new(d), code.until)));
                }
                // The site has accounts, none with a code: nothing to say.
                if list.rows.is_empty() {
                    self.close_focus();
                } else {
                    list.show(Stage::Codes, now);
                }
                Vec::new()
            }
            _ => {
                self.close_focus();
                Vec::new()
            }
        }
    }

    /// No account for the site: said only where a login is certain.
    fn focus_empty(&mut self, now: Instant) {
        match &mut self.focus {
            Some(list) if list.sure => list.show(Stage::Empty, now),
            _ => self.close_focus(),
        }
    }
}

#[cfg(test)]
mod tests;
