//! The vault menu's model (BER-19, threat model 7.3–7.7): its screens, what a click or an answer does, and what it draws. Pure: the window's `Control` runs the jobs.

mod detail;
mod form;
mod generator;
pub mod icons;
mod list;
#[cfg(test)]
mod tests;
mod trash;

use std::time::{Duration, Instant};

use zeroize::{Zeroize, Zeroizing};

use berilo_engine::ViewId;

pub(crate) use detail::unix_now;
pub use detail::{totp_left, DetailShown, FieldShown, Slot};
pub(crate) use form::new_login;
pub use form::{CustomShown, FormField, FormFieldShown, FormShown};
pub use generator::{plus_address, GenMode, GenOption, GenShown};
pub use list::{Confirm, ListShown, Pick, RowShown};
pub use trash::TrashShown;

use super::{
    control::{Done, Job, Out, Texts},
    fill::{self, Refusal, Target},
    items::{Entry, Field, ItemAnswer, ItemJob, ItemKind},
    rbw::{Failure, Item},
    rules::FillRules,
    secret::Secret,
};

/// How long a value stays on show after `"Mostrar"`.
pub const REVEAL_FOR: Duration = Duration::from_secs(30);

/// The vault as the menu sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Not checked yet this run.
    Unknown,
    /// No suite `rbw`, another version, or not set up: the browser works on.
    Off(Off),
    Locked,
    /// An unlock runs; the window is dimmed (7.3).
    Unlocking,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    Missing,
    Version,
    NotSetUp,
    /// `config show` differs from what Berilo wrote (7.2).
    Config,
    /// The settings name another server than the account's: locked until the
    /// person disconnects it.
    Server,
}

/// Text that comes from the vault or goes into it: wiped on drop, and `Debug`
/// prints none of it.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Text(Zeroizing<String>);

impl Text {
    pub fn new(text: &str) -> Self {
        Self(Zeroizing::new(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// A copy for the clipboard; `None` past what a [`Secret`] holds.
    fn secret(&self) -> Option<Secret> {
        let mut secret = Secret::new();
        secret.push(self.0.as_bytes()).then_some(secret)
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

/// Takes the string as it is: no copy is left behind.
impl From<String> for Text {
    fn from(text: String) -> Self {
        Self(Zeroizing::new(text))
    }
}

impl std::fmt::Debug for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Text")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Off,
    Locked,
    List,
    Detail,
    Form,
    Generator,
    Trash,
}

/// The bottom tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Vault,
    Generator,
    Trash,
}

/// What a native click, key or edit in the menu asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuClick {
    /// `Control`'s: the own password's dialog, or the master password's.
    Unlock,
    /// `Control`'s.
    Lock,
    /// `Control`'s: fill the login `id` into the page.
    Fill(String),
    /// Fill the one-time code of a login of the frame.
    FillCode(String),
    /// `Control`'s: the confirmation line.
    Confirm,
    CancelConfirm,
    Sync,
    Tab(Tab),
    Back,
    /// Of the list or of the trash, whichever is on show.
    Search(Text),
    /// The type filter; `None`: every type.
    Kind(Option<ItemKind>),
    /// The folder filter; `None`: every folder, `Some(None)`: those in none.
    Folder(Option<Option<String>>),
    Open(String),
    /// The item's main value: password, card number, note.
    Copy(String),
    CopyUser(String),
    Reveal(Slot),
    Hide(Slot),
    CopyValue(Slot),
    CopyUri(usize),
    /// The detail's star, or the form's.
    ToggleFavorite,
    Edit,
    New,
    /// Asks; [`MenuClick::ConfirmTrash`] does it.
    Trash,
    ConfirmTrash,
    Restore(String),
    /// The type of a new item.
    Type(ItemKind),
    Input(FormField, Text),
    AddUri,
    RemoveUri(usize),
    /// The take-from-page button: the frame's address beside those there.
    TakeFromPage,
    /// A new custom field; `true`: hidden.
    AddCustom(bool),
    RemoveCustom(usize),
    ToggleHidden(usize),
    RevealField(FormField),
    HideField(FormField),
    /// A new password into the form.
    Generate,
    /// A new user name into the form.
    GenerateUser,
    /// Also `"Reintentar"`, and `"Guardar"` of the question.
    Save,
    /// `"Descartar"` of the question.
    Discard,
    /// `"Cancelar"` of either question.
    KeepEditing,
    GenMode(GenMode),
    Gen(GenOption),
    /// The address the plus mode tags, as typed.
    GenMail(Text),
    GenLength(u8),
    Regenerate,
    CopyGenerated,
}

/// A question over the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The save-changes question, with the item's name.
    Save(Text),
    /// The trash confirmation with the item's name.
    Trash(Text),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseAnswer {
    Closed,
    /// The form has changes: the menu stays and asks.
    AskSave,
}

#[derive(Debug, PartialEq)]
pub enum Page {
    Off(&'static str),
    Locked,
    List(ListShown),
    Detail(DetailShown),
    Form(FormShown),
    Generator(GenShown),
    Trash(TrashShown),
}

/// What the menu draws.
#[derive(Debug, PartialEq)]
pub struct MenuShown {
    pub screen: Screen,
    pub page: Page,
    /// The frame's host.
    pub site: String,
    /// A read, an unlock or a write runs.
    pub busy: bool,
    pub offline: bool,
    /// The installed `rbw` manages items.
    pub managed: bool,
    /// Create, edit, trash and restore may be asked.
    pub writable: bool,
    pub notice: Option<&'static str>,
    pub ask: Option<Ask>,
}

/// Where to go once a changed form is saved or discarded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leave {
    Back,
    Tab(Tab),
    Close,
}

enum Place {
    List,
    Detail(detail::Detail),
    Form(Box<form::Form>),
    Generator,
    Trash,
}

/// What an answer the menu waits for is for. One not waited for is dropped.
#[derive(Clone, Copy, PartialEq)]
enum Want {
    Meta,
    Show(Slot),
    Copy,
    /// A field the detail shows unmasked.
    Plain(Field),
    /// The one-time code the detail shows on opening.
    Code,
    /// A field the form starts from.
    Load(Field),
    /// The list row's copy.
    RowCopy,
    Save,
    Star,
    Move,
    Output,
    FormPassword,
    FormUser,
}

pub struct Menu {
    texts: &'static Texts,
    pub view: ViewId,
    /// The frame that reported the login form; `None`: nothing to fill.
    pub target: Option<Target>,
    pub refusal: Option<Refusal>,
    rules: FillRules,
    status: Status,
    /// `None` until `rbw suite` answered.
    managed: Option<bool>,
    offline: bool,
    sharing: bool,
    loading: bool,
    items: Vec<Entry>,
    folders: Vec<String>,
    place: Place,
    query: String,
    trash_query: String,
    kind: Option<ItemKind>,
    folder: Option<Option<String>>,
    confirm: Option<Confirm>,
    ask: Option<Ask>,
    leave: Leave,
    generator: generator::Generator,
    pending: Vec<(ItemJob, Want)>,
    pub notice: Option<&'static str>,
    /// The person closed a changed form and its save went through.
    pub(crate) closing: bool,
}

fn run(job: ItemJob) -> Out {
    Out::Run(Job::Items(job))
}

impl Menu {
    pub fn new(texts: &'static Texts, view: ViewId, target: Option<Target>) -> Self {
        let refusal = target.as_ref().and_then(|t| fill::check(t).err());
        Self {
            texts,
            view,
            target,
            refusal,
            rules: FillRules::default(),
            status: Status::Open,
            managed: None,
            offline: false,
            sharing: false,
            loading: false,
            items: Vec::new(),
            folders: Vec::new(),
            place: Place::List,
            query: String::new(),
            trash_query: String::new(),
            kind: None,
            folder: None,
            confirm: None,
            ask: None,
            leave: Leave::Back,
            generator: generator::Generator::default(),
            pending: Vec::new(),
            notice: None,
            closing: false,
        }
    }

    pub fn screen(&self) -> Screen {
        match (self.status, &self.place) {
            (Status::Off(_), _) => Screen::Off,
            (Status::Unknown | Status::Locked | Status::Unlocking, _) => Screen::Locked,
            (_, Place::List) => Screen::List,
            (_, Place::Detail(_)) => Screen::Detail,
            (_, Place::Form(_)) => Screen::Form,
            (_, Place::Generator) => Screen::Generator,
            (_, Place::Trash) => Screen::Trash,
        }
    }

    /// Anything but open drops what came from the vault.
    pub fn set_status(&mut self, status: Status) {
        self.status = status;
        if status != Status::Open {
            self.wipe();
        }
    }

    pub fn set_managed(&mut self, managed: Option<bool>) {
        self.managed = managed;
        if managed == Some(false) {
            self.notice = Some(self.texts.update_needed);
        }
    }

    pub fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
    }

    /// While the screen is shared nothing is shown, and what was is hidden.
    pub fn set_sharing(&mut self, sharing: bool) {
        self.sharing = sharing;
        if sharing {
            match &mut self.place {
                Place::Detail(detail) => detail.hide_all(),
                Place::Form(form) => form.hide_all(),
                _ => {}
            }
        }
    }

    /// Drops everything read from the vault or typed for it; a changed form
    /// is told of.
    pub(crate) fn wipe(&mut self) {
        if matches!(&self.place, Place::Form(form) if form.dirty()) {
            self.notice = Some(self.texts.locked_dropped);
        }
        self.place = Place::List;
        self.drop_items();
        self.folders.iter_mut().for_each(Zeroize::zeroize);
        self.folders.clear();
        self.query.zeroize();
        self.trash_query.zeroize();
        self.folder = None;
        self.kind = None;
        self.confirm = None;
        self.ask = None;
        self.leave = Leave::Back;
        self.generator.wipe();
        self.pending.clear();
        self.loading = false;
        self.closing = false;
    }

    pub fn close(&mut self) -> CloseAnswer {
        let Place::Form(form) = &self.place else {
            return CloseAnswer::Closed;
        };
        if !form.dirty() {
            return CloseAnswer::Closed;
        }
        self.ask = Some(Ask::Save(form.name()));
        self.leave = Leave::Close;
        CloseAnswer::AskSave
    }

    pub fn writable(&self) -> bool {
        self.managed == Some(true) && !self.offline && self.status == Status::Open
    }

    /// `false`, with the reason as the notice, when nothing may be written.
    fn may_write(&mut self) -> bool {
        if self.offline {
            self.notice = Some(self.texts.offline);
        } else if self.managed == Some(false) {
            self.notice = Some(self.texts.update_needed);
        }
        self.writable()
    }

    /// A call whose answer the menu waits for.
    fn ask_rbw(&mut self, job: ItemJob, want: Want) -> Out {
        self.pending.push((job.clone(), want));
        run(job)
    }

    /// The list, and the folders with a `rbw` that has them.
    pub(crate) fn reload(&mut self) -> Vec<Out> {
        self.loading = true;
        match self.managed {
            None => vec![run(ItemJob::Suite)],
            Some(true) => vec![run(ItemJob::List), run(ItemJob::Folders)],
            Some(false) => vec![Out::Run(Job::List)],
        }
    }

    /// After a write: a sync first when the local copy did not get it.
    pub(crate) fn refresh(&mut self, synced: bool) -> Vec<Out> {
        let mut outs = Vec::new();
        if !synced {
            outs.push(run(ItemJob::Sync));
        }
        outs.extend(self.reload());
        outs
    }

    /// Puts `value` on the clipboard.
    fn copy(&mut self, value: &Text) -> Vec<Out> {
        match value.secret() {
            Some(secret) => vec![Out::Copy(secret)],
            None => {
                self.notice = Some(self.texts.too_long);
                Vec::new()
            }
        }
    }

    /// A screen change forgets what the last one waited for.
    fn go(&mut self, place: Place) {
        self.place = place;
        self.pending.clear();
        self.confirm = None;
        self.ask = None;
    }

    fn do_leave(&mut self, to: Leave) -> Vec<Out> {
        self.leave = Leave::Back;
        match to {
            Leave::Close => {
                self.go(Place::List);
                self.closing = true;
                Vec::new()
            }
            Leave::Tab(tab) => self.tab(tab),
            Leave::Back => match &self.place {
                Place::Form(form) => match form.id.clone() {
                    Some(id) => self.open(&id),
                    None => {
                        self.go(Place::List);
                        Vec::new()
                    }
                },
                _ => {
                    self.go(Place::List);
                    Vec::new()
                }
            },
        }
    }

    /// Leaves the screen, asking first over a changed form.
    fn leave(&mut self, to: Leave) -> Vec<Out> {
        if let Place::Form(form) = &self.place {
            // A save on its way cannot be called back: stay for its answer.
            if form.saving {
                return Vec::new();
            }
            if form.dirty() {
                self.ask = Some(Ask::Save(form.name()));
                self.leave = to;
                return Vec::new();
            }
        }
        self.do_leave(to)
    }

    fn tab(&mut self, tab: Tab) -> Vec<Out> {
        match tab {
            Tab::Vault => {
                self.go(Place::List);
                Vec::new()
            }
            Tab::Trash if self.managed == Some(true) => {
                self.go(Place::Trash);
                Vec::new()
            }
            Tab::Generator if self.managed == Some(true) => {
                self.go(Place::Generator);
                // A length left before it rested asks for its own value.
                if self.generator.made.is_none() || self.generator.due.is_some() {
                    return self.regenerate();
                }
                Vec::new()
            }
            _ => {
                self.notice = Some(self.texts.update_needed);
                Vec::new()
            }
        }
    }

    /// A click. `Unlock`, `Lock`, `Fill` and `Confirm` are `Control`'s.
    pub fn click(&mut self, click: MenuClick, now: Instant) -> Vec<Out> {
        self.notice = None;
        if self.status != Status::Open {
            return Vec::new();
        }
        match click {
            MenuClick::Unlock
            | MenuClick::Lock
            | MenuClick::Fill(_)
            | MenuClick::FillCode(_)
            | MenuClick::Confirm => Vec::new(),
            MenuClick::CancelConfirm => {
                self.confirm = None;
                Vec::new()
            }
            MenuClick::Sync => vec![run(ItemJob::Sync)],
            MenuClick::Tab(tab) => self.leave(Leave::Tab(tab)),
            MenuClick::Back => self.leave(Leave::Back),
            MenuClick::Search(text) => {
                let query = match self.place {
                    Place::Trash => &mut self.trash_query,
                    _ => &mut self.query,
                };
                query.zeroize();
                query.push_str(text.as_str());
                self.confirm = None;
                Vec::new()
            }
            MenuClick::Kind(kind) => {
                self.kind = kind;
                Vec::new()
            }
            MenuClick::Folder(folder) => {
                self.folder = folder;
                Vec::new()
            }
            MenuClick::Open(id) => {
                if self.managed != Some(true) {
                    self.notice = Some(self.texts.update_needed);
                    return Vec::new();
                }
                self.open(&id)
            }
            MenuClick::Copy(id) => self.copy_row(&id),
            MenuClick::CopyUser(id) => match self.entry(&id).and_then(|e| e.user.as_deref()) {
                Some(user) => {
                    let user = Text::new(user);
                    self.copy(&user)
                }
                None => Vec::new(),
            },
            MenuClick::Reveal(slot) => self.reveal(slot),
            MenuClick::Hide(slot) => {
                if let Place::Detail(detail) = &mut self.place {
                    detail.hide(slot);
                }
                Vec::new()
            }
            MenuClick::CopyValue(slot) => self.copy_value(slot),
            MenuClick::CopyUri(at) => self.copy_uri(at),
            MenuClick::ToggleFavorite => self.toggle_favorite(),
            MenuClick::Edit => self.edit(),
            MenuClick::New => self.create(),
            MenuClick::Trash => {
                if self.may_write() {
                    self.ask_trash();
                }
                Vec::new()
            }
            MenuClick::ConfirmTrash => self.trash_confirmed(),
            MenuClick::Restore(id) => self.restore(id),
            MenuClick::Save => self.save(),
            MenuClick::Discard => match (&self.ask, &self.place) {
                (Some(Ask::Save(_)), Place::Form(form)) if !form.saving => {
                    self.ask = None;
                    self.do_leave(self.leave)
                }
                _ => Vec::new(),
            },
            MenuClick::KeepEditing => {
                self.ask = None;
                self.leave = Leave::Back;
                Vec::new()
            }
            MenuClick::Generate => self.form_generate(),
            MenuClick::GenerateUser => self.form_generate_user(),
            MenuClick::GenMode(mode) => {
                self.generator.set_mode(mode);
                self.regenerate()
            }
            MenuClick::Gen(option) => {
                self.generator.toggle(option);
                self.regenerate()
            }
            MenuClick::GenLength(len) => self.set_length(len, now),
            MenuClick::GenMail(mail) => {
                self.generator.set_mail(mail);
                Vec::new()
            }
            MenuClick::Regenerate => self.regenerate(),
            MenuClick::CopyGenerated => self.copy_generated(),
            other => self.form_click(other, now),
        }
    }

    /// The worker's list or item answer; anything else is `Control`'s.
    pub fn done(&mut self, done: Done, now: Instant) -> Vec<Out> {
        match done {
            Done::Listed(Ok(items)) => {
                self.loading = false;
                self.set_items(items.into_iter().map(entry_of).collect());
                Vec::new()
            }
            Done::Listed(Err(_)) => {
                self.loading = false;
                self.notice = Some(self.texts.no_answer);
                Vec::new()
            }
            Done::Items(job, result) => self.item_done(job, result, now),
            _ => Vec::new(),
        }
    }

    fn item_done(
        &mut self,
        job: ItemJob,
        result: Result<ItemAnswer, Failure>,
        now: Instant,
    ) -> Vec<Out> {
        match (&job, result) {
            (ItemJob::List, Ok(ItemAnswer::List(items))) => {
                self.loading = false;
                self.set_items(items);
                Vec::new()
            }
            (ItemJob::Folders, Ok(ItemAnswer::Folders(folders))) => {
                self.folders = folders;
                Vec::new()
            }
            (ItemJob::Sync, Ok(_)) => self.reload(),
            (ItemJob::List | ItemJob::Sync, Err(_)) => {
                self.loading = false;
                self.notice = Some(if self.offline {
                    self.texts.offline
                } else {
                    self.texts.no_answer
                });
                Vec::new()
            }
            (_, result) => {
                let Some(at) = self.pending.iter().position(|(j, _)| *j == job) else {
                    return Vec::new();
                };
                let want = self.pending.remove(at).1;
                match result {
                    Ok(answer) => self.answered(want, answer, now),
                    Err(failure) => self.failed(want, failure),
                }
            }
        }
    }

    fn answered(&mut self, want: Want, answer: ItemAnswer, now: Instant) -> Vec<Out> {
        match (want, answer) {
            (Want::Meta, ItemAnswer::Meta(meta)) => self.have_meta(meta),
            (Want::Show(slot), ItemAnswer::Value(value)) => {
                self.show(slot, Text::new(value.as_str()), now)
            }
            (Want::Copy | Want::RowCopy, ItemAnswer::Value(value)) => {
                self.copy(&Text::new(value.as_str()))
            }
            (Want::Plain(field), ItemAnswer::Value(value)) => {
                self.have_plain(field, Some(Text::new(value.as_str())))
            }
            (Want::Code, ItemAnswer::Value(value)) => {
                self.have_code(Text::new(value.as_str()), now)
            }
            (Want::Load(field), ItemAnswer::Value(value)) => {
                self.loaded(field, Some(Text::new(value.as_str())))
            }
            (Want::Save, ItemAnswer::Saved { id, synced }) => {
                let to = std::mem::replace(&mut self.leave, Leave::Back);
                let mut outs = self.refresh(synced);
                match to {
                    Leave::Back => outs.extend(self.open(&id)),
                    other => {
                        self.go(Place::List);
                        outs.extend(self.do_leave(other));
                    }
                }
                outs
            }
            (Want::Star, ItemAnswer::Saved { id, synced }) => {
                let mut outs = self.refresh(synced);
                // Its revision moved: read it again, if still on show.
                if matches!(&self.place, Place::Detail(d) if d.id == id) {
                    outs.extend(self.open(&id));
                }
                outs
            }
            (Want::Move, ItemAnswer::Moved { synced }) => {
                if matches!(self.place, Place::Detail(_)) {
                    self.go(Place::List);
                }
                self.refresh(synced)
            }
            (Want::Output, ItemAnswer::Generated(secret)) => {
                if !secret.as_str().is_some_and(|s| self.generator.take(s)) {
                    self.notice = Some(self.texts.no_answer);
                }
                Vec::new()
            }
            (Want::FormPassword, ItemAnswer::Generated(secret)) => {
                self.form_password(secret.as_str().map(Text::new), now)
            }
            (Want::FormUser, ItemAnswer::Generated(secret)) => {
                let user = secret.as_str().and_then(|s| self.generator.user_name(s));
                self.form_user(user);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn failed(&mut self, want: Want, failure: Failure) -> Vec<Out> {
        // The person said no to the reprompt: nothing more to tell.
        let line = (failure != Failure::Cancelled).then_some(self.texts.no_answer);
        match want {
            Want::Save => self.save_failed(failure),
            Want::Star | Want::Move => {
                self.notice = match failure {
                    Failure::Refused => Some(self.texts.save_refused),
                    Failure::Changed => Some(self.texts.changed_elsewhere),
                    Failure::Offline => Some(self.texts.offline),
                    _ => line,
                };
                Vec::new()
            }
            // A linked custom field has no value: it stays as it is.
            Want::Load(field @ Field::Custom(_)) if failure == Failure::Other => {
                self.loaded(field, None)
            }
            Want::Plain(field @ Field::Custom(_)) if failure == Failure::Other => {
                self.have_plain(field, None)
            }
            Want::Load(_) => {
                self.notice = line;
                match &self.place {
                    Place::Form(form) => match form.id.clone() {
                        Some(id) => self.open(&id),
                        None => Vec::new(),
                    },
                    _ => Vec::new(),
                }
            }
            _ => {
                self.notice = line;
                Vec::new()
            }
        }
    }

    /// Hides what has been on show for [`REVEAL_FOR`], and asks for what
    /// the slider left.
    pub fn tick(&mut self, now: Instant) -> Vec<Out> {
        match &mut self.place {
            Place::Detail(detail) => detail.expire(now),
            Place::Form(form) => form.expire(now),
            _ => {}
        }
        self.settle_length(now)
    }

    /// When the next shown value hides or the slider's is asked for.
    pub fn next_deadline(&self) -> Option<Instant> {
        let shown = match &self.place {
            Place::Detail(detail) => detail.first_shown(),
            Place::Form(form) => form.first_shown(),
            _ => None,
        };
        let hides = shown.map(|at| at + REVEAL_FOR);
        hides.into_iter().chain(self.generator.due).min()
    }

    pub fn shown(&self, now: Instant) -> MenuShown {
        let t = self.texts;
        let screen = self.screen();
        let page = match screen {
            Screen::Off => Page::Off(match self.status {
                Status::Off(Off::Missing) => t.off_missing,
                Status::Off(Off::Version) => t.off_version,
                Status::Off(Off::Config) => t.off_config,
                // Both are put right in the settings.
                _ => t.off_setup,
            }),
            Screen::Locked => Page::Locked,
            _ => match &self.place {
                Place::List => Page::List(self.list_shown()),
                Place::Detail(detail) => Page::Detail(self.detail_shown(detail, now)),
                Place::Form(form) => Page::Form(self.form_shown(form, now)),
                Place::Generator => {
                    let shown = self.generator.shown(self.sharing, self.usual_mail());
                    Page::Generator(shown)
                }
                Place::Trash => Page::Trash(self.trash_shown()),
            },
        };
        let busy = match &self.place {
            _ if matches!(self.status, Status::Unknown | Status::Unlocking) => true,
            _ if screen == Screen::Off || screen == Screen::Locked => false,
            Place::Detail(detail) => {
                detail.meta.is_none() && self.pending.iter().any(|(_, w)| matches!(w, Want::Meta))
            }
            Place::Form(form) => form.loading() || form.saving,
            _ => self.loading,
        };
        MenuShown {
            screen,
            page,
            site: self.host().unwrap_or_default(),
            busy,
            offline: self.offline,
            managed: self.managed == Some(true),
            writable: self.writable(),
            notice: self.notice,
            ask: self.ask.clone(),
        }
    }
}

/// Whether what was shown at `at` may still be.
fn fresh(at: Instant, now: Instant) -> bool {
    now.saturating_duration_since(at) < REVEAL_FOR
}

/// A row of a `rbw` without the item commands: logins only.
fn entry_of(item: Item) -> Entry {
    Entry {
        id: item.id,
        kind: ItemKind::Login,
        name: item.name,
        user: Some(item.user),
        uris: item.uris,
        folder: None,
        favorite: false,
        deleted: None,
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        self.wipe();
    }
}
