//! The vault menu's model, driven through the window's `Control`: list, filters, reveal, form, trash and fill rules.

use std::time::{Duration, Instant};

use berilo_engine::ViewId;
use berilo_settings::{Choice, VaultConfirm, VaultMatch};
use zeroize::Zeroizing;

use super::*;
use crate::{
    control::{Control, Done, Job, Out, OwnNotice, Texts},
    fill::{Seen, Target},
    items::{CustomMeta, Entry, Field, ItemAnswer, ItemJob, ItemKind, ItemValue, Meta, OwnKind},
    rbw::Failure,
    rules::FillRules,
};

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

const BANK: &str = "0b5f7c4e-1a2b-4c3d-8e9f-001122334455";
const MAIL: &str = "1b5f7c4e-1a2b-4c3d-8e9f-001122334455";
const WIFI: &str = "2b5f7c4e-1a2b-4c3d-8e9f-001122334455";
const OLD: &str = "3b5f7c4e-1a2b-4c3d-8e9f-001122334455";

fn target(url: &str) -> Target {
    Target {
        frame_id: "f".into(),
        frame_url: url.into(),
        top_url: url.into(),
        commits: 1,
        cert_exception: false,
        devtools: false,
    }
}

fn entry(id: &str, kind: ItemKind, name: &str, uri: &str) -> Entry {
    Entry {
        id: id.into(),
        kind,
        name: name.into(),
        user: (kind == ItemKind::Login).then(|| "toni".to_owned()),
        uris: (!uri.is_empty())
            .then(|| uri.to_owned())
            .into_iter()
            .collect(),
        folder: None,
        favorite: false,
        deleted: None,
    }
}

fn entries() -> Vec<Entry> {
    let mut mail = entry(MAIL, ItemKind::Login, "Correo", "https://correo.example");
    mail.favorite = true;
    mail.folder = Some("Casa".into());
    let mut wifi = entry(WIFI, ItemKind::Note, "Wifi", "");
    wifi.folder = Some("Casa".into());
    let mut old = entry(OLD, ItemKind::Login, "Antigua", "https://banco.example");
    old.deleted = Some("2026-12-03T10:00:00Z".into());
    vec![
        entry(BANK, ItemKind::Login, "Banco", "https://banco.example"),
        mail,
        wifi,
        old,
    ]
}

struct T {
    c: Control,
    now: Instant,
}

impl T {
    fn open_at(url: &str) -> Self {
        let mut t = Self {
            c: Control::new(&TEXTS),
            now: Instant::now(),
        };
        t.c.status = Status::Open;
        let outs = t.c.toggle(Some((ViewId(1), Some(target(url)))));
        assert!(matches!(
            outs.as_slice(),
            [Out::Run(Job::Items(ItemJob::Suite))]
        ));
        let outs = t.answer(ItemJob::Suite, Ok(ItemAnswer::Suite(true)));
        assert!(matches!(
            outs.as_slice(),
            [
                Out::Run(Job::Items(ItemJob::List)),
                Out::Run(Job::Items(ItemJob::Folders))
            ]
        ));
        t.answer(ItemJob::List, Ok(ItemAnswer::List(entries())));
        t.answer(
            ItemJob::Folders,
            Ok(ItemAnswer::Folders(vec!["Casa".into()])),
        );
        t
    }

    fn open() -> Self {
        Self::open_at("https://banco.example/login")
    }

    fn done(&mut self, done: Done) -> Vec<Out> {
        self.c.done(done, |_| None, self.now)
    }

    fn answer(&mut self, job: ItemJob, result: Result<ItemAnswer, Failure>) -> Vec<Out> {
        self.done(Done::Items(job, result))
    }

    fn click(&mut self, click: MenuClick) -> Vec<Out> {
        self.c.menu_click(click, |_| None, self.now)
    }

    fn shown(&self) -> MenuShown {
        match self.c.menu_shown(self.now) {
            Some(shown) => shown,
            None => unreachable!("no menu"),
        }
    }

    fn list(&self) -> ListShown {
        match self.shown().page {
            Page::List(list) => list,
            other => unreachable!("not the list: {other:?}"),
        }
    }

    fn detail(&self) -> DetailShown {
        match self.shown().page {
            Page::Detail(detail) => detail,
            other => unreachable!("not a detail: {other:?}"),
        }
    }

    fn form(&self) -> FormShown {
        match self.shown().page {
            Page::Form(form) => form,
            other => unreachable!("not a form: {other:?}"),
        }
    }

    fn meta(&mut self, id: &str, fields: &[&str]) -> Vec<Out> {
        let meta = Meta {
            revision: "r1".into(),
            fields: fields.iter().map(|f| (*f).to_owned()).collect(),
            custom: Vec::new(),
            history: 1,
            edited: "2026-12-03T10:00:00Z".into(),
        };
        self.answer(ItemJob::Meta(id.into()), Ok(ItemAnswer::Meta(meta)))
    }

    fn value(&mut self, id: &str, field: Field, text: &str) -> Vec<Out> {
        let value = ItemValue::new(Zeroizing::new(text.as_bytes().to_vec()));
        self.answer(ItemJob::Get(id.into(), field), value.map(ItemAnswer::Value))
    }

    /// The bank's detail, with its password on show.
    fn revealed() -> Self {
        let mut t = Self::open();
        t.click(MenuClick::Open(BANK.into()));
        t.meta(BANK, &["name", "username", "password", "uris"]);
        let outs = t.click(MenuClick::Reveal(Slot::Field(Field::Password)));
        assert!(matches!(
            outs.as_slice(),
            [Out::Run(Job::Items(ItemJob::Get(_, Field::Password)))]
        ));
        let outs = t.value(BANK, Field::Password, "s3cr3t");
        assert!(matches!(outs.as_slice(), [Out::Wake(d)] if *d == REVEAL_FOR));
        assert_eq!(t.password().as_deref(), Some("s3cr3t"));
        t
    }

    fn password(&self) -> Option<String> {
        self.detail()
            .fields
            .iter()
            .find(|f| f.slot == Slot::Field(Field::Password))
            .and_then(|f| f.value.as_ref().map(|v| v.as_str().to_owned()))
    }

    /// The bank's edit form, loaded, with nothing changed.
    fn editing() -> Self {
        let mut t = Self::open();
        t.click(MenuClick::Open(BANK.into()));
        t.meta(BANK, &["name", "username", "password", "uris"]);
        let outs = t.click(MenuClick::Edit);
        assert!(matches!(
            outs.as_slice(),
            [Out::Run(Job::Items(ItemJob::Get(_, Field::Password)))]
        ));
        assert!(t.form().loading);
        t.value(BANK, Field::Password, "old-secret");
        assert!(!t.form().loading && !t.form().dirty);
        t
    }

    fn type_in(&mut self, field: FormField, text: &str) {
        self.click(MenuClick::Input(field, Text::new(text)));
    }

    fn save(&mut self) -> ItemJob {
        let outs = self.click(MenuClick::Save);
        match outs.into_iter().next() {
            Some(Out::Run(Job::Items(job @ ItemJob::Save(_)))) => job,
            _ => unreachable!("no save"),
        }
    }
}

fn body(job: &ItemJob) -> serde_json::Value {
    match job {
        ItemJob::Save(body) => serde_json::from_slice(body.as_bytes()).unwrap_or_default(),
        _ => unreachable!("not a save"),
    }
}

fn names(rows: &[RowShown]) -> Vec<&str> {
    rows.iter().map(|r| r.name.as_str()).collect()
}

#[test]
fn suggestions_then_favorites_then_all() {
    let t = T::open();
    let list = t.list();
    assert_eq!(names(&list.suggestions), ["Banco"]);
    assert_eq!(names(&list.favorites), ["Correo"]);
    assert_eq!(names(&list.all), ["Banco", "Correo", "Wifi"], "no trash");
    assert!(list.suggestions[0].fillable && !list.all[1].fillable);
    assert_eq!(t.shown().screen, Screen::List);
}

#[test]
fn filters_and_search_combine() {
    let mut t = T::open();
    t.click(MenuClick::Folder(Some(Some("Casa".into()))));
    assert_eq!(names(&t.list().all), ["Correo", "Wifi"]);
    assert!(t.list().suggestions.is_empty());
    t.click(MenuClick::Kind(Some(ItemKind::Note)));
    assert_eq!(names(&t.list().all), ["Wifi"]);
    assert!(t.list().favorites.is_empty());
    t.click(MenuClick::Search("corr".into()));
    assert!(t.list().all.is_empty());
    t.click(MenuClick::Kind(None));
    assert_eq!(names(&t.list().all), ["Correo"]);
    t.click(MenuClick::Folder(Some(None)));
    assert!(t.list().all.is_empty(), "no folder");
    t.click(MenuClick::Folder(None));
    t.click(MenuClick::Search("BANCO.example".into()));
    assert_eq!(names(&t.list().all), ["Banco"], "by address, case ignored");
}

#[test]
fn detail_reads_no_secret_until_asked() {
    let mut t = T::open();
    let outs = t.click(MenuClick::Open(BANK.into()));
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::Meta(_)))]
    ));
    assert!(t.shown().busy);
    assert!(t.meta(BANK, &["name", "username", "password"]).is_empty());
    assert_eq!(t.password(), None);
    let user = t.detail().fields[0].value.clone();
    assert_eq!(user.as_ref().map(Text::as_str), Some("toni"));
}

#[test]
fn plain_fields_of_a_card_are_read_one_at_a_time() {
    let mut t = T::open();
    let mut list = entries();
    list.push(entry(OLD, ItemKind::Card, "Visa", ""));
    list.retain(|e| e.deleted.is_none());
    t.answer(ItemJob::List, Ok(ItemAnswer::List(list)));
    t.click(MenuClick::Open(OLD.into()));
    let outs = t.meta(OLD, &["name", "cardholder_name", "number", "exp_month"]);
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::Get(_, Field::CardholderName)))]
    ));
    let outs = t.value(OLD, Field::CardholderName, "Toni");
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::Get(_, Field::ExpMonth)))]
    ));
    assert!(t.value(OLD, Field::ExpMonth, "8").is_empty(), "not number");
}

#[test]
fn reveal_hides_after_30s_on_close_and_on_lock() {
    let mut t = T::revealed();
    assert_eq!(t.c.next_deadline(), Some(t.now + REVEAL_FOR));
    t.now += Duration::from_secs(29);
    t.c.tick(t.now);
    assert!(t.password().is_some());
    t.now += Duration::from_secs(1);
    assert_eq!(t.password(), None, "even before the tick");
    t.c.tick(t.now);
    assert_eq!(t.c.next_deadline(), None);

    let mut t = T::revealed();
    assert_eq!(t.c.close(), CloseAnswer::Closed);
    assert!(t.c.menu_shown(t.now).is_none());
    assert_eq!(t.c.next_deadline(), None);

    let mut t = T::revealed();
    t.done(Done::Locked(true));
    assert_eq!(t.shown().screen, Screen::Locked);
    assert!(matches!(t.shown().page, Page::Locked));
    assert_eq!(t.c.next_deadline(), None);
}

#[test]
fn reveal_refused_while_sharing() {
    let mut t = T::revealed();
    t.c.set_sharing(true);
    assert_eq!(t.password(), None, "what was on show is hidden");
    let outs = t.click(MenuClick::Reveal(Slot::Field(Field::Password)));
    assert!(outs.is_empty(), "nothing is read");
    assert_eq!(t.shown().notice, Some(TEXTS.sharing));
    // Asked before the share began: the answer is not shown.
    t.c.set_sharing(false);
    t.click(MenuClick::Reveal(Slot::Field(Field::Password)));
    t.c.set_sharing(true);
    assert!(t.value(BANK, Field::Password, "s3cr3t").is_empty());
    assert_eq!(t.password(), None);
}

#[test]
fn a_late_value_of_a_screen_left_is_dropped() {
    let mut t = T::open();
    t.click(MenuClick::Open(BANK.into()));
    t.meta(BANK, &["password"]);
    t.click(MenuClick::Reveal(Slot::Field(Field::Password)));
    t.click(MenuClick::Back);
    assert!(t.value(BANK, Field::Password, "s3cr3t").is_empty());
    assert_eq!(t.shown().screen, Screen::List);
}

#[test]
fn copy_reads_the_value_and_starts_the_clear_timer() {
    let mut t = T::open();
    let outs = t.click(MenuClick::Copy(BANK.into()));
    assert!(matches!(outs.as_slice(), [Out::Run(Job::Copy { .. })]));
    let outs = t.click(MenuClick::CopyUser(BANK.into()));
    assert!(matches!(outs.as_slice(), [Out::Copy(s)] if s.as_str() == Some("toni")));
    assert_eq!(t.shown().notice, Some(TEXTS.copied));
    assert!(t.c.next_deadline().is_some());
    let outs = t.click(MenuClick::Copy(WIFI.into()));
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::Get(_, Field::Notes)))]
    ));
    let outs = t.value(WIFI, Field::Notes, "red");
    assert!(matches!(outs.as_slice(), [Out::Copy(_)]));
}

#[test]
fn a_save_sends_only_what_changed() {
    let mut t = T::editing();
    t.type_in(FormField::Field(Field::Password), "new-secret");
    assert!(t.form().dirty);
    let job = t.save();
    assert_eq!(
        body(&job),
        serde_json::json!({"id": BANK, "type": "Login", "revision": "r1",
            "changes": {"password": "new-secret"}})
    );
    assert!(t.form().saving);
    assert!(t.click(MenuClick::Save).is_empty(), "one save at a time");
    let outs = t.answer(
        job,
        Ok(ItemAnswer::Saved {
            id: BANK.into(),
            synced: false,
        }),
    );
    assert!(matches!(
        outs.as_slice(),
        [
            Out::Run(Job::Items(ItemJob::Sync)),
            Out::Run(Job::Items(ItemJob::List)),
            Out::Run(Job::Items(ItemJob::Folders)),
            Out::Run(Job::Items(ItemJob::Meta(_)))
        ]
    ));
    assert_eq!(t.shown().screen, Screen::Detail);
}

#[test]
fn a_new_item_carries_its_fields_and_needs_a_name() {
    let mut t = T::open();
    t.click(MenuClick::New);
    assert!(!t.form().dirty);
    assert!(t.click(MenuClick::Save).is_empty());
    assert_eq!(t.shown().notice, Some(TEXTS.needs_name));
    t.click(MenuClick::Type(ItemKind::Card));
    t.type_in(FormField::Field(Field::Name), "Visa");
    t.type_in(FormField::Field(Field::Number), "4242");
    t.type_in(FormField::Folder, "Nueva");
    t.click(MenuClick::ToggleFavorite);
    t.click(MenuClick::AddCustom(true));
    t.type_in(FormField::CustomName(0), "pin");
    t.type_in(FormField::CustomValue(0), "1234");
    let job = t.save();
    assert_eq!(
        body(&job),
        serde_json::json!({"id": null, "type": "Card", "revision": null, "changes": {
            "name": "Visa", "favorite": true, "folder": "Nueva",
            "card": {"number": "4242"},
            "custom": [{"name": "pin", "value": "1234", "hidden": true}]}})
    );
    assert!(!format!("{job:?} {:?}", t.form()).contains("1234"));
}

#[test]
fn custom_fields_keep_their_place_and_send_what_changed() {
    let mut t = T::open();
    t.click(MenuClick::Open(BANK.into()));
    let meta = Meta {
        revision: "r1".into(),
        fields: Vec::new(),
        custom: ["a", "b"]
            .map(|name| CustomMeta {
                name: name.into(),
                hidden: true,
            })
            .into(),
        history: 0,
        edited: String::new(),
    };
    t.answer(ItemJob::Meta(BANK.into()), Ok(ItemAnswer::Meta(meta)));
    t.click(MenuClick::Edit);
    t.value(BANK, Field::Custom(0), "one");
    // A linked field has no value to read: it is left as it is.
    t.answer(
        ItemJob::Get(BANK.into(), Field::Custom(1)),
        Err(Failure::Other),
    );
    t.type_in(FormField::CustomName(1), "B");
    assert_eq!(
        body(&t.save())["changes"],
        serde_json::json!({"custom": [{"from": 0}, {"from": 1, "name": "B"}]})
    );
}

#[test]
fn a_cancelled_read_ends_the_edit() {
    let mut t = T::open();
    t.click(MenuClick::Open(BANK.into()));
    t.meta(BANK, &["password"]);
    t.click(MenuClick::Edit);
    t.answer(
        ItemJob::Get(BANK.into(), Field::Password),
        Err(Failure::Cancelled),
    );
    assert_eq!(t.shown().screen, Screen::Detail);
}

#[test]
fn dirty_form_asks_before_close() {
    let mut t = T::editing();
    t.type_in(FormField::Field(Field::Username), "ana");
    assert_eq!(t.c.close(), CloseAnswer::AskSave);
    assert!(matches!(t.shown().ask, Some(Ask::Save(_))));
    t.click(MenuClick::KeepEditing);
    assert!(t.shown().ask.is_none() && t.form().dirty);
    t.click(MenuClick::Back);
    assert!(matches!(t.shown().ask, Some(Ask::Save(_))));
    t.click(MenuClick::Discard);
    assert_eq!(t.shown().screen, Screen::Detail);

    // Saving from the question closes once the server has it.
    let mut t = T::editing();
    t.type_in(FormField::Field(Field::Username), "ana");
    t.c.close();
    let job = t.save();
    t.answer(
        job,
        Ok(ItemAnswer::Saved {
            id: BANK.into(),
            synced: true,
        }),
    );
    assert!(!t.c.is_open());

    let mut t = T::editing();
    assert_eq!(t.c.close(), CloseAnswer::Closed, "nothing changed");
}

#[test]
fn lock_wipes_the_form() {
    let mut t = T::editing();
    t.type_in(FormField::Field(Field::Password), "new-secret");
    t.done(Done::Locked(true));
    assert_eq!(t.shown().screen, Screen::Locked);
    assert_eq!(t.shown().notice, Some(TEXTS.locked_dropped));
    assert_eq!(t.c.close(), CloseAnswer::Closed);

    // A worker's `"locked"` does the same.
    let mut t = T::editing();
    t.type_in(FormField::Field(Field::Password), "new-secret");
    let job = t.save();
    t.answer(job, Err(Failure::Locked));
    assert_eq!(t.shown().screen, Screen::Locked);
    assert_eq!(t.shown().notice, Some(TEXTS.locked_dropped));
}

#[test]
fn stale_save_keeps_the_form() {
    let mut t = T::editing();
    t.type_in(FormField::Field(Field::Password), "new-secret");
    let job = t.save();
    assert!(t.answer(job, Err(Failure::Changed)).is_empty());
    let form = t.form();
    assert!(form.dirty && !form.saving);
    assert_eq!(form.error, Some((TEXTS.not_saved, TEXTS.changed_elsewhere)));
}

#[test]
fn server_refusal_keeps_the_form() {
    for (failure, line) in [
        (Failure::Refused, TEXTS.save_refused),
        (Failure::Timeout, TEXTS.save_unreachable),
        (Failure::Offline, TEXTS.save_unreachable),
    ] {
        let mut t = T::editing();
        t.type_in(FormField::Field(Field::Username), "ana");
        let job = t.save();
        t.answer(job, Err(failure));
        assert!(t.form().dirty);
        assert_eq!(t.form().error, Some((TEXTS.not_saved, line)));
        assert!(t.shown().writable, "\"Reintentar\" stays");
        t.save();
    }
}

/// The server may have it: a second blind save would write it twice.
#[test]
fn a_creation_that_times_out_sends_to_the_list_first() {
    let mut t = T::open();
    t.click(MenuClick::New);
    t.type_in(FormField::Field(Field::Name), "Wifi");
    let job = t.save();
    let outs = t.answer(job, Err(Failure::Timeout));
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::Sync))]
    ));
    let form = t.form();
    assert_eq!(form.error, Some((TEXTS.unconfirmed, TEXTS.check_list)));
    assert!(form.unconfirmed && form.dirty && !form.saving);
    let job = t.save();
    assert!(!t.form().unconfirmed);
    t.answer(job, Err(Failure::Refused));
    let form = t.form();
    assert_eq!(form.error, Some((TEXTS.not_saved, TEXTS.save_refused)));
    assert!(!form.unconfirmed);
}

#[test]
fn a_save_on_its_way_is_not_left() {
    let mut t = T::editing();
    t.type_in(FormField::Field(Field::Username), "ana");
    let job = t.save();
    assert!(t.click(MenuClick::Back).is_empty());
    assert_eq!(t.c.close(), CloseAnswer::AskSave);
    t.click(MenuClick::Discard);
    assert!(t.form().saving);
    let saved = ItemAnswer::Saved {
        id: BANK.into(),
        synced: true,
    };
    t.answer(job, Ok(saved));
    assert!(!t.c.is_open());
}

#[test]
fn offline_disables_writes() {
    let mut t = T::editing();
    t.type_in(FormField::Field(Field::Username), "ana");
    assert!(t.answer(ItemJob::Sync, Err(Failure::Offline)).is_empty());
    assert!(t.shown().offline && !t.shown().writable);
    assert!(t.click(MenuClick::Save).is_empty());
    assert!(t.form().dirty);
    t.click(MenuClick::Back);
    t.click(MenuClick::Discard);
    for click in [
        MenuClick::Edit,
        MenuClick::Trash,
        MenuClick::ToggleFavorite,
        MenuClick::ConfirmTrash,
    ] {
        assert!(t.click(click).is_empty());
    }
    assert!(t.shown().ask.is_none());
    t.click(MenuClick::Back);
    assert!(t.click(MenuClick::New).is_empty());
    assert_eq!(t.shown().screen, Screen::List);
    assert!(t.click(MenuClick::Restore(OLD.into())).is_empty());
    let outs = t.click(MenuClick::Sync);
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::Sync))]
    ));
    t.answer(ItemJob::Sync, Ok(ItemAnswer::Done));
    assert!(t.shown().writable);
}

#[test]
fn trash_needs_the_confirmation() {
    let mut t = T::open();
    t.click(MenuClick::Open(BANK.into()));
    assert!(t.click(MenuClick::ConfirmTrash).is_empty());
    assert!(t.click(MenuClick::Trash).is_empty(), "only asks");
    assert!(matches!(t.shown().ask, Some(Ask::Trash(name)) if name.as_str() == "Banco"));
    t.click(MenuClick::KeepEditing);
    assert!(t.click(MenuClick::ConfirmTrash).is_empty());
    t.click(MenuClick::Trash);
    let outs = t.click(MenuClick::ConfirmTrash);
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::Trash(_)))]
    ));
    t.answer(
        ItemJob::Trash(BANK.into()),
        Ok(ItemAnswer::Moved { synced: true }),
    );
    assert_eq!(t.shown().screen, Screen::List);
    t.click(MenuClick::Tab(Tab::Trash));
    let Page::Trash(trash) = t.shown().page else {
        unreachable!("no trash")
    };
    assert_eq!(names(&trash.rows), ["Antigua"]);
    let outs = t.click(MenuClick::Restore(OLD.into()));
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::Restore(_)))]
    ));
}

#[test]
fn the_generator_makes_one_and_fills_the_form() {
    let mut t = T::open();
    let outs = t.click(MenuClick::Tab(Tab::Generator));
    let Some(Out::Run(Job::Items(job))) = outs.into_iter().next() else {
        unreachable!("no generate")
    };
    let secret = |s: &str| {
        let mut out = crate::secret::Secret::new();
        out.push(s.as_bytes());
        ItemAnswer::Generated(out)
    };
    t.answer(job, Ok(secret("abc123!")));
    let outs = t.click(MenuClick::CopyGenerated);
    assert!(matches!(outs.as_slice(), [Out::Copy(_)]));
    let outs = t.click(MenuClick::GenMode(GenMode::Phrase));
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::Generate(spec)))] if spec.words && spec.len <= 12
    ));
    t.click(MenuClick::Tab(Tab::Vault));
    t.click(MenuClick::New);
    let outs = t.click(MenuClick::Generate);
    let Some(Out::Run(Job::Items(job))) = outs.into_iter().next() else {
        unreachable!("no generate")
    };
    let outs = t.answer(job, Ok(secret("zzz")));
    assert!(matches!(outs.as_slice(), [Out::Wake(_)]));
    let form = t.form();
    let password = form
        .fields
        .iter()
        .find(|f| f.field == FormField::Field(Field::Password));
    assert!(password.is_some_and(|f| f.value.as_str() == "zzz" && !f.masked));
}

fn generated(text: &str) -> ItemAnswer {
    let mut out = crate::secret::Secret::new();
    out.push(text.as_bytes());
    ItemAnswer::Generated(out)
}

fn job_of(outs: Vec<Out>) -> ItemJob {
    match outs.into_iter().next() {
        Some(Out::Run(Job::Items(job))) => job,
        _ => unreachable!("no job"),
    }
}

fn gen_of(t: &T) -> GenShown {
    match t.shown().page {
        Page::Generator(gen) => gen,
        other => unreachable!("not the generator: {other:?}"),
    }
}

#[test]
fn the_generator_waits_for_the_slider() {
    let mut t = T::open();
    t.click(MenuClick::Tab(Tab::Generator));
    let first = t.click(MenuClick::GenLength(30));
    assert!(matches!(first.as_slice(), [Out::Wake(_)]));
    t.now += Duration::from_millis(100);
    let more = t.click(MenuClick::GenLength(31));
    assert!(more.is_empty(), "one wake at a time");
    t.now += Duration::from_millis(100);
    let left = Duration::from_millis(50);
    let still = t.c.tick(t.now);
    assert!(matches!(still.as_slice(), [Out::Wake(rest)] if *rest == left));
    t.now += Duration::from_millis(100);
    let job = job_of(t.c.tick(t.now));
    assert!(matches!(job, ItemJob::Generate(spec) if spec.len == 31));
    assert!(t.c.tick(t.now).is_empty(), "once");
}

#[test]
fn a_length_left_before_it_rests_is_asked_for_on_the_way_back() {
    let mut t = T::open();
    let job = job_of(t.click(MenuClick::Tab(Tab::Generator)));
    t.answer(job, Ok(generated("vieja")));
    t.click(MenuClick::GenLength(30));
    t.click(MenuClick::Tab(Tab::Vault));
    let job = job_of(t.click(MenuClick::Tab(Tab::Generator)));
    assert!(matches!(job, ItemJob::Generate(spec) if spec.len == 30));
    assert_eq!(gen_of(&t).output, None);
}

#[test]
fn the_generator_makes_user_names() {
    let mut t = T::open();
    t.click(MenuClick::Tab(Tab::Generator));
    let job = job_of(t.click(MenuClick::GenMode(GenMode::UserWords)));
    assert!(matches!(job, ItemJob::Generate(spec) if spec.words && spec.len == 3));
    t.answer(job, Ok(generated("copper lynx barn")));
    let user = gen_of(&t).output.unwrap_or_default();
    let digits = user.as_str().strip_prefix("copperlynx").unwrap_or_default();
    assert!(digits.len() == 2 && digits.bytes().all(|b| b.is_ascii_digit()));

    let job = job_of(t.click(MenuClick::GenMode(GenMode::UserPlus)));
    assert!(
        matches!(job, ItemJob::Generate(spec) if !spec.words && !spec.symbols && spec.len == 8)
    );
    t.answer(job, Ok(generated("K7MW2QXY")));
    // Every login of the list is "toni", which is no mail.
    assert_eq!(gen_of(&t).output, None);
    assert!(t
        .click(MenuClick::GenMail("ana@example.org".into()))
        .is_empty());
    let output = gen_of(&t).output.unwrap_or_default();
    assert_eq!(output.as_str(), "ana+k7mw2q@example.org");
    t.c.set_sharing(true);
    let hidden = gen_of(&t);
    assert_eq!((hidden.output, hidden.mail.as_str()), (None, ""));
}

#[test]
fn the_mail_starts_with_the_most_used_one() {
    let mut t = T::open();
    let mut listed = entries();
    for (entry, user) in
        listed
            .iter_mut()
            .zip(["b@example.org", "a@example.org", "a@example.org", "toni"])
    {
        entry.user = Some(user.into());
    }
    t.answer(ItemJob::List, Ok(ItemAnswer::List(listed)));
    t.click(MenuClick::Tab(Tab::Generator));
    t.click(MenuClick::GenMode(GenMode::UserPlus));
    assert_eq!(gen_of(&t).mail.as_str(), "a@example.org");
}

#[test]
fn the_forms_wands_fill_the_user_and_the_password() {
    let mut t = T::open();
    t.click(MenuClick::Tab(Tab::Generator));
    t.click(MenuClick::GenMode(GenMode::UserPlus));
    t.click(MenuClick::Tab(Tab::Vault));
    t.click(MenuClick::New);
    let user = job_of(t.click(MenuClick::GenerateUser));
    assert!(matches!(user, ItemJob::Generate(spec) if spec.words && spec.len == 3));
    let password = job_of(t.click(MenuClick::Generate));
    assert!(matches!(password, ItemJob::Generate(spec) if !spec.words && spec.len == 16));
    t.answer(user, Ok(generated("copper lynx barn")));
    t.answer(password, Ok(generated("zzz")));
    let form = t.form();
    let value = |field| {
        let found = form
            .fields
            .iter()
            .find(|f| f.field == FormField::Field(field));
        found
            .map(|f| f.value.as_str().to_owned())
            .unwrap_or_default()
    };
    assert!(value(Field::Username).starts_with("copperlynx"));
    assert_eq!(value(Field::Password), "zzz");
}

#[test]
fn old_rbw_keeps_todays_behaviour() {
    let mut t = T {
        c: Control::new(&TEXTS),
        now: Instant::now(),
    };
    t.c.status = Status::Open;
    t.c.toggle(Some((ViewId(1), Some(target("https://banco.example/")))));
    let outs = t.answer(ItemJob::Suite, Ok(ItemAnswer::Suite(false)));
    assert!(matches!(outs.as_slice(), [Out::Run(Job::List)]));
    t.done(Done::Listed(Ok(vec![crate::rbw::Item {
        id: BANK.into(),
        name: "Banco".into(),
        user: "toni".into(),
        uris: vec!["https://banco.example".into()],
    }])));
    assert_eq!(names(&t.list().all), ["Banco"]);
    let shown = t.shown();
    assert!(!shown.managed && !shown.writable);
    assert_eq!(shown.notice, Some(TEXTS.update_needed));
    assert!(t.click(MenuClick::New).is_empty());
    assert!(t.click(MenuClick::Tab(Tab::Generator)).is_empty());
    let outs = t.click(MenuClick::Open(BANK.into()));
    assert!(outs.is_empty(), "no item call");
}

fn locked_with(own: OwnKind) -> (T, Vec<Out>) {
    let mut t = T {
        c: Control::new(&TEXTS),
        now: Instant::now(),
    };
    t.c.status = Status::Locked;
    t.c.toggle(Some((ViewId(1), None)));
    t.answer(ItemJob::Suite, Ok(ItemAnswer::Suite(true)));
    t.answer(ItemJob::OwnStatus, Ok(ItemAnswer::OwnStatus(own)));
    let outs = t.click(MenuClick::Unlock);
    (t, outs)
}

#[test]
fn own_password_unlocks_when_set() {
    for own in [OwnKind::Disk, OwnKind::Memory] {
        let (mut t, outs) = locked_with(own);
        assert!(matches!(
            outs.as_slice(),
            [Out::Run(Job::Items(ItemJob::UnlockOwn))]
        ));
        assert!(t.c.dim());
        let outs = t.answer(
            ItemJob::UnlockOwn,
            Ok(ItemAnswer::Unlocked { synced: true }),
        );
        assert!(!t.c.dim() && t.c.status == Status::Open);
        assert!(matches!(
            outs.first(),
            Some(Out::Run(Job::Items(ItemJob::List)))
        ));
    }
    let (_, outs) = locked_with(OwnKind::None);
    assert!(matches!(outs.as_slice(), [Out::Run(Job::Unlock)]));
}

#[test]
fn the_master_password_follows_the_own_one() {
    for (failure, line) in [
        (Failure::UseMaster, None),
        (Failure::NoOwn, None),
        (Failure::OwnGone, Some(TEXTS.own_gone)),
    ] {
        let (mut t, _) = locked_with(OwnKind::Disk);
        let outs = t.answer(ItemJob::UnlockOwn, Err(failure));
        assert!(matches!(outs.as_slice(), [Out::Run(Job::Unlock)]));
        assert!(t.c.dim());
        assert_eq!(t.shown().notice, line);
    }
    let (mut t, _) = locked_with(OwnKind::Disk);
    assert!(t
        .answer(ItemJob::UnlockOwn, Err(Failure::Cancelled))
        .is_empty());
    assert!(t.c.status == Status::Locked && t.shown().notice.is_none());
}

#[test]
fn asking_the_master_at_start_keeps_the_own_password_in_memory() {
    let mut c = Control::new(&TEXTS);
    assert!(matches!(
        c.own_set().as_slice(),
        [Out::Run(Job::Items(ItemJob::OwnSet { memory: false }))]
    ));
    let mut c = Control::new(&TEXTS);
    c.set_master_on_start(true);
    assert!(matches!(
        c.own_set().as_slice(),
        [Out::Run(Job::Items(ItemJob::OwnSet { memory: true }))]
    ));
}

fn runs(outs: &[Out]) -> Vec<&Job> {
    outs.iter()
        .filter_map(|o| match o {
            Out::Run(job) => Some(job),
            _ => None,
        })
        .collect()
}

/// The setting promises that no key is left on disk.
#[test]
fn asking_the_master_at_start_deletes_the_own_password_on_disk() {
    let suite = || Done::Items(ItemJob::Suite, Ok(ItemAnswer::Suite(true)));
    let own = |kind| Done::Items(ItemJob::OwnStatus, Ok(ItemAnswer::OwnStatus(kind)));
    let removed = |result| Done::Items(ItemJob::OwnRemove, result);
    let asked = |outs: &[Out]| matches!(runs(outs)[..], [Job::Items(ItemJob::OwnStatus)]);
    let removes = |outs: &[Out]| matches!(runs(outs)[..], [Job::Items(ItemJob::OwnRemove)]);
    let fresh = || T {
        c: Control::new(&TEXTS),
        now: Instant::now(),
    };

    // Turned on while Berilo runs.
    let mut t = fresh();
    t.c.start();
    let outs = t.c.set_master_on_start(true);
    assert!(matches!(runs(&outs)[..], [Job::Items(ItemJob::Suite)]));
    assert!(asked(&t.done(suite())));
    assert!(removes(&t.done(own(OwnKind::Disk))));
    assert_eq!(t.c.own_notice(), None, "not said before it is so");
    assert!(asked(&t.done(removed(Ok(ItemAnswer::Done)))));
    assert!(t.done(own(OwnKind::None)).is_empty());
    assert_eq!(t.c.own_notice(), Some(OwnNotice::Dropped));
    assert!(!t.c.account().working);
    assert!(t.c.set_master_on_start(true).is_empty(), "no change");
    // Creating it again ends the line.
    t.c.own_set();
    assert_eq!(t.c.own_notice(), None);

    // On when Berilo starts, found on disk, and not deleted at first.
    let mut t = fresh();
    assert!(t.c.set_master_on_start(true).is_empty(), "no worker yet");
    let outs = t.c.start();
    assert!(matches!(
        runs(&outs)[..],
        [Job::Lock, Job::Rules(_), Job::Items(ItemJob::Suite)]
    ));
    t.done(suite());
    assert!(removes(&t.done(own(OwnKind::Disk))));
    let outs = t.done(removed(Err(Failure::Timeout)));
    assert!(outs.is_empty(), "no loop");
    assert_eq!(t.c.own_notice(), Some(OwnNotice::NotRemoved));
    // Meanwhile it opens nothing.
    t.c.status = Status::Locked;
    t.c.toggle(Some((ViewId(1), None)));
    let outs = t.click(MenuClick::Unlock);
    assert!(matches!(runs(&outs)[..], [Job::Unlock]));
    assert!(removes(&t.done(own(OwnKind::Disk))), "tried again");

    // One in memory stays, and so does one on disk with the setting off.
    let mut t = fresh();
    t.c.start();
    t.c.set_master_on_start(true);
    assert!(t.done(own(OwnKind::Memory)).is_empty());
    t.c.set_master_on_start(false);
    assert!(t.done(own(OwnKind::Disk)).is_empty());
}

#[test]
fn a_failed_own_password_is_told_and_a_cancelled_one_is_not() {
    for (failure, notice) in [
        (
            Failure::OwnTooShort,
            Some(OwnNotice::NotSet(Failure::OwnTooShort)),
        ),
        (Failure::Other, Some(OwnNotice::NotSet(Failure::Other))),
        (Failure::Cancelled, None),
    ] {
        let mut t = T::open();
        t.c.own_set();
        t.answer(ItemJob::OwnSet { memory: false }, Err(failure));
        assert_eq!(t.c.own_notice(), notice);
        t.c.own_set();
        assert_eq!(t.c.own_notice(), None, "gone with the next try");
        t.answer(ItemJob::OwnSet { memory: false }, Ok(ItemAnswer::Done));
        assert_eq!(t.c.own_notice(), None);
    }
}

/// The agent locks by itself and tells nobody: the menu asks when it is due.
#[test]
fn the_agents_own_lock_is_asked_for_when_it_is_due() {
    let quarter = Duration::from_secs(15 * 60);
    let mut t = T::editing();
    let start = t.now;
    t.type_in(FormField::Field(Field::Password), "new-secret");
    assert_eq!(t.c.idle_deadline(), Some(start + quarter));
    // A call that uses the keys puts it off; the generator does not.
    t.now += Duration::from_secs(60);
    t.answer(ItemJob::Folders, Ok(ItemAnswer::Folders(Vec::new())));
    let due = start + quarter + Duration::from_secs(60);
    assert_eq!(t.c.idle_deadline(), Some(due));
    t.now += Duration::from_secs(60);
    t.done(Done::Items(ItemJob::Suite, Ok(ItemAnswer::Suite(true))));
    assert_eq!(t.c.idle_deadline(), Some(due));

    t.now = due;
    assert!(t.c.tick(due - Duration::from_secs(1)).is_empty());
    assert!(matches!(runs(&t.c.tick(due))[..], [Job::Status]));
    assert!(t.c.tick(due).is_empty(), "once");
    // Still open: asked again soon, and nothing read that would keep it so.
    let open = |status| Done::Account {
        email: Some("a@b.es".into()),
        lock_minutes: 15,
        status,
        failure: None,
    };
    assert!(t.done(open(Status::Open)).is_empty());
    assert_eq!(t.shown().screen, Screen::Form);
    let again = due + Duration::from_secs(60);
    assert_eq!(t.c.idle_deadline(), Some(again));
    t.now = again;
    t.c.tick(again);
    t.done(open(Status::Locked));
    assert_eq!(t.shown().screen, Screen::Locked);
    assert_eq!(t.shown().notice, Some(TEXTS.locked_dropped));
    assert_eq!(t.c.idle_deadline(), None);
}

// The fill rules of 7.5, as the panel had them.

const AT: &str = "https://banco.example/login";

fn ruled(url: &str, confirm: VaultConfirm, matching: VaultMatch) -> Menu {
    let mut menu = Menu::new(&TEXTS, ViewId(1), Some(target(url)));
    menu.set_rules(FillRules { confirm, matching });
    menu.set_items(vec![entry(
        BANK,
        ItemKind::Login,
        "Banco",
        "https://banco.example",
    )]);
    menu
}

fn plain(url: &str) -> Menu {
    ruled(url, VaultConfirm::First, VaultMatch::default())
}

#[test]
fn fill_rules_unchanged() {
    // The first fill needs the line, then fills.
    let mut menu = plain(AT);
    let mut seen = Seen::default();
    assert!(matches!(
        menu.choose(BANK, &seen),
        Some(Pick::Confirm(Confirm { other: None, .. }))
    ));
    assert!(matches!(menu.confirmed(), Some(Pick::Fill { .. })));
    seen.record(BANK, "banco.example", "2026-12-20");
    assert!(matches!(menu.choose(BANK, &seen), Some(Pick::Fill { .. })));
    // A fill needs the click: no line, nothing to confirm.
    assert_eq!(plain(AT).confirmed(), None);
    // A search hit of another site names both.
    let mut menu = plain("https://otro.example/");
    seen.record(BANK, "otro.example", "2026-12-20");
    assert!(matches!(
        menu.choose(BANK, &seen),
        Some(Pick::Confirm(c)) if c.other.as_deref() == Some("banco.example")
    ));
}

#[test]
fn always_asks_at_every_fill_and_never_at_none_of_a_match() {
    let mut seen = Seen::default();
    let mut never = ruled(AT, VaultConfirm::Never, VaultMatch::Domain);
    assert!(matches!(never.choose(BANK, &seen), Some(Pick::Fill { .. })));
    seen.record(BANK, "banco.example", "2026-12-26");
    let mut always = ruled(AT, VaultConfirm::Always, VaultMatch::Domain);
    for _ in 0..2 {
        assert!(matches!(
            always.choose(BANK, &seen),
            Some(Pick::Confirm(Confirm { other: None, .. }))
        ));
        assert!(matches!(always.confirmed(), Some(Pick::Fill { .. })));
    }
}

#[test]
fn an_item_of_another_site_asks_under_every_rule() {
    let mut seen = Seen::default();
    let mut asks = |url: &str, confirm, matching| {
        let mut menu = ruled(url, confirm, matching);
        let host = menu.host().unwrap_or_default();
        seen.record(BANK, &host, "2026-12-26");
        assert!(menu.suggested().is_empty(), "{url}: not offered");
        let pick = menu.choose(BANK, &seen);
        assert!(
            matches!(&pick, Some(Pick::Confirm(c)) if c.other.as_deref() == Some("banco.example")),
            "{url} {confirm:?} {matching:?}: {pick:?}"
        );
    };
    for &confirm in VaultConfirm::ALL {
        for &matching in VaultMatch::ALL {
            asks("https://otro.example/", confirm, matching);
        }
        // Another host of the same domain is another site to this rule.
        asks("https://www.banco.example/", confirm, VaultMatch::Host);
    }
}

/// Whatever the settings say (threat model 11, `"Fixed"`).
#[test]
fn no_rule_fills_over_http_across_sites_or_past_a_certificate() {
    let good = target("https://banco.example/");
    let bad = [
        target("http://banco.example/"),
        Target {
            top_url: "https://otro.example/".into(),
            ..good.clone()
        },
        Target {
            cert_exception: true,
            ..good.clone()
        },
        Target {
            devtools: true,
            ..good
        },
    ];
    let mut seen = Seen::default();
    seen.record(BANK, "banco.example", "2026-12-26");
    for target in bad {
        for &confirm in VaultConfirm::ALL {
            for &matching in VaultMatch::ALL {
                let mut menu = ruled(AT, confirm, matching);
                menu.target = Some(target.clone());
                menu.refusal = crate::fill::check(&target).err();
                assert!(!menu.can_fill() && menu.suggested().is_empty());
                assert_eq!(menu.choose(BANK, &seen), None, "{target:?}");
                assert_eq!(menu.confirmed(), None);
            }
        }
    }
}

#[test]
fn a_new_menu_holds_no_item_and_only_logins_fill() {
    let menu = Menu::new(&TEXTS, ViewId(1), Some(target(AT)));
    assert!(menu.suggested().is_empty());
    let mut menu = plain(AT);
    menu.set_items(vec![entry(WIFI, ItemKind::Note, "Wifi", "")]);
    assert_eq!(menu.choose(WIFI, &Seen::default()), None);
}

#[test]
fn the_detail_shows_the_current_code_until_its_period_ends() {
    let mut t = T::open();
    t.click(MenuClick::Open(BANK.into()));
    let outs = t.meta(BANK, &["name", "username", "password", "totp"]);
    assert!(matches!(
        outs.as_slice(),
        [Out::Run(Job::Items(ItemJob::Get(_, Field::Totp)))]
    ));
    assert!(t.detail().code_fill, "a login of the frame with a code");
    let outs = t.value(BANK, Field::Totp, "482913");
    let [Out::Wake(lasts)] = outs.as_slice() else {
        unreachable!("no wake");
    };
    let lasts = *lasts;
    assert!(lasts > Duration::ZERO && lasts <= REVEAL_FOR);
    let code = |t: &T| {
        let detail = t.detail();
        let slot = Slot::Field(Field::Totp);
        let field = detail.fields.into_iter().find(|f| f.slot == slot);
        (
            field.and_then(|f| f.value),
            detail.totp_left.filter(|l| *l <= 30),
        )
    };
    let (value, left) = code(&t);
    assert_eq!(value.as_ref().map(Text::as_str), Some("482913"));
    assert!(left.is_some());
    t.now += lasts;
    assert_eq!(code(&t).0, None);
    assert_eq!(t.detail().totp_left, None);
}

#[test]
fn the_form_never_starts_from_the_code_and_keeps_the_seed() {
    let mut t = T::open();
    t.click(MenuClick::Open(BANK.into()));
    t.meta(BANK, &["name", "username", "totp"]);
    t.value(BANK, Field::Totp, "482913");
    let outs = t.click(MenuClick::Edit);
    assert!(outs.is_empty(), "nothing of the code is read for the form");
    let form = t.form();
    let totp = form
        .fields
        .iter()
        .find(|f| f.field == FormField::Field(Field::Totp));
    assert!(totp.is_some_and(|f| f.value.is_empty()));
    assert!(!form.dirty);
    t.type_in(FormField::Field(Field::Name), "Banco 2");
    assert!(body(&t.save())["changes"].get("totp").is_none());
}

#[test]
fn a_code_counts_down_to_the_next_period() {
    assert_eq!(totp_left(0), 30);
    assert_eq!(totp_left(29), 1);
    assert_eq!(totp_left(61), 29);
}

#[test]
fn a_share_masks_the_notes_of_the_form_and_keeps_the_edit() {
    let mut t = T::open();
    t.click(MenuClick::Open(BANK.into()));
    t.meta(BANK, &["name", "username", "notes"]);
    t.click(MenuClick::Edit);
    t.value(BANK, Field::Notes, "door 4821");
    let notes = FormField::Field(Field::Notes);
    let masked = |t: &T| {
        let form = t.form();
        let found = form.fields.iter().find(|f| f.field == notes);
        found.is_some_and(|f| f.masked)
    };
    assert!(!masked(&t));
    t.type_in(notes, "door 1111");
    t.type_in(FormField::Field(Field::Username), "ana");
    t.c.set_sharing(true);
    assert!(masked(&t));
    t.click(MenuClick::RevealField(notes));
    assert!(masked(&t));
    assert_eq!(t.shown().notice, Some(TEXTS.sharing));
    // The emptied editor is no edit.
    t.type_in(notes, "");
    let changes = body(&t.save())["changes"].clone();
    assert_eq!(
        changes,
        serde_json::json!({ "username": "ana", "notes": "door 1111" })
    );
    t.c.set_sharing(false);
    assert!(!masked(&t));

    // The form opened while shared starts masked.
    let mut t = T::open();
    t.c.set_sharing(true);
    t.click(MenuClick::New);
    assert!(masked(&t));
}

#[test]
fn the_page_address_is_added_beside_those_there() {
    let mut t = T::editing();
    let uris = |t: &T| {
        let form = t.form();
        let texts = form.uris.iter().map(|u| u.as_str().to_owned());
        texts.collect::<Vec<_>>()
    };
    // Already there.
    t.click(MenuClick::TakeFromPage);
    assert_eq!(uris(&t), ["https://banco.example"]);
    t.type_in(FormField::Uri(0), "https://otro.example");
    t.click(MenuClick::TakeFromPage);
    assert_eq!(uris(&t), ["https://otro.example", "https://banco.example"]);

    let mut t = T::open();
    t.click(MenuClick::New);
    t.click(MenuClick::TakeFromPage);
    assert_eq!(uris(&t), ["https://banco.example"], "the empty one first");
}

/// A signal or the button wipes the menu before the worker gets to the lock.
#[test]
fn a_lock_asked_for_wipes_at_once_and_what_was_on_its_way_brings_nothing_back() {
    let signal = |t: &mut T| t.c.signalled(&crate::lock::Signal::Lock);
    let button = |t: &mut T| t.click(MenuClick::Lock);
    for lock in [signal as fn(&mut T) -> Vec<Out>, button] {
        let mut t = T::editing();
        t.type_in(FormField::Field(Field::Password), "new-secret");
        assert!(matches!(lock(&mut t).as_slice(), [Out::Run(Job::Lock)]));
        assert_eq!(t.shown().screen, Screen::Locked);
        assert_eq!(t.shown().notice, Some(TEXTS.locked_dropped));
        t.answer(ItemJob::List, Ok(ItemAnswer::List(entries())));
        t.done(Done::Unlocked(Ok(true)));
        t.done(Done::Status(Status::Open));
        assert_eq!(t.shown().screen, Screen::Locked);
        t.done(Done::Locked(true));
        assert_eq!(t.shown().screen, Screen::Locked);

        // An unlock asked for behind the lock is not undone by its answer.
        let mut t = T::editing();
        lock(&mut t);
        assert_eq!(t.click(MenuClick::Unlock).len(), 1);
        t.done(Done::Locked(true));
        assert!(t.c.dim());
        t.done(Done::Unlocked(Ok(true)));
        assert_eq!(t.shown().screen, Screen::List);
    }
    // Neither a copy nor an earlier unlock's yes gets past a lock on its way.
    let mut t = T::open();
    t.click(MenuClick::Lock);
    let mut secret = crate::secret::Secret::new();
    secret.push(b"s3cr3t");
    assert!(t.done(Done::Copy(Ok(secret))).is_empty());
    t.click(MenuClick::Unlock);
    assert!(t.done(Done::Unlocked(Ok(true))).is_empty());
    assert!(t.c.dim(), "still waits for its own unlock");
    // One that failed asks what the vault is, and shows it.
    let mut t = T::open();
    t.click(MenuClick::Lock);
    let outs = t.done(Done::Locked(false));
    assert!(matches!(outs.as_slice(), [Out::Run(Job::Status)]));
    assert!(!t.done(Done::Status(Status::Open)).is_empty(), "read again");
    assert_eq!(t.shown().screen, Screen::List);
}
