//! The save offer's rules: when the card shows, what a click writes, and that the password is gone on every way out.

use berilo_settings::VaultMatch;

use super::*;
use crate::{
    control::{
        tests::{item, rules, secret, TEXTS},
        Done,
    },
    focus::Found,
    items::OwnKind,
    menu::Off,
    rbw::Item,
};

const V: ViewId = ViewId(1);
const W: ViewId = ViewId(2);
const SITE: &str = "https://www.tienda.example";
const PASSWORD: &str = "cl4ve \"rara\"\\";

struct T {
    c: Control,
    now: Instant,
}

fn after(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn account(user: &str, uri: &str) -> Item {
    Item {
        user: user.into(),
        uris: vec![uri.into()],
        ..item()
    }
}

/// The token of the read among `outs`.
fn read(outs: &[Out]) -> Option<u32> {
    outs.iter().find_map(|out| match out {
        Out::Run(Job::Focus { token, .. }) => Some(*token),
        _ => None,
    })
}

/// The save among `outs`, and its request.
fn save(outs: &[Out]) -> Option<(ItemJob, serde_json::Value)> {
    outs.iter().find_map(|out| match out {
        Out::Run(Job::Items(job @ ItemJob::Save(body))) => {
            let request = serde_json::from_slice(body.as_bytes()).unwrap_or_default();
            Some((job.clone(), request))
        }
        _ => None,
    })
}

impl T {
    fn new(status: Status) -> Self {
        let mut c = Control::new(&TEXTS);
        c.status = status;
        c.managed = Some(true);
        Self {
            c,
            now: Instant::now(),
        }
    }

    fn signs(&mut self, view: ViewId, origin: &str, user: &str) {
        let (user, password) = (Text::new(user), secret(PASSWORD));
        self.c.signup(view, "f", origin, user, password, self.now);
    }

    fn gone(&mut self, view: ViewId) -> Vec<Out> {
        self.c.signup_gone(view, "f", self.now)
    }

    fn listed(&mut self, outs: &[Out], items: Vec<Item>) -> Vec<Out> {
        let Some(token) = read(outs) else {
            unreachable!("the vault was not read");
        };
        let result = Ok(FocusAnswer::List(Found::new(items)));
        self.done(Done::Focus { token, result })
    }

    fn done(&mut self, done: Done) -> Vec<Out> {
        self.c.done(done, |_| None, self.now)
    }

    /// The card on show and armed, on an open vault without the account.
    fn asking() -> Self {
        let mut t = Self::new(Status::Open);
        t.signs(V, SITE, "ana");
        let outs = t.gone(V);
        t.listed(&outs, Vec::new());
        assert_eq!(t.page(V), Some(OfferPage::Ask));
        t.now += ARM_AFTER;
        t
    }

    fn click(&mut self, click: OfferClick) -> Vec<Out> {
        self.c.offer_click(V, click, self.now)
    }

    fn page(&self, view: ViewId) -> Option<OfferPage> {
        self.c.offer_shown(view).map(|shown| shown.page)
    }

    fn holds_password(&self) -> bool {
        self.c.offers.iter().any(|o| o.password.is_some())
    }

    /// Up to the save on its way, from the armed card.
    fn saving(&mut self) -> (ItemJob, serde_json::Value) {
        let outs = self.click(OfferClick::Save);
        let outs = self.listed(&outs, Vec::new());
        match save(&outs) {
            Some(save) => save,
            None => unreachable!("nothing was saved"),
        }
    }

    fn saved(&mut self, job: ItemJob, result: Result<ItemAnswer, Failure>) -> Vec<Out> {
        self.done(Done::Items(job, result))
    }
}

fn written(synced: bool) -> Result<ItemAnswer, Failure> {
    Ok(ItemAnswer::Saved {
        id: crate::control::tests::ID.into(),
        synced,
    })
}

#[test]
fn a_failed_signup_shows_nothing() {
    let mut t = T::new(Status::Open);
    t.signs(V, SITE, "ana");
    assert_eq!(t.page(V), None);
    t.now += WAITS_FOR - after(1);
    t.c.tick(t.now);
    assert!(t.holds_password(), "the form may still go");
    t.now += after(1);
    t.c.tick(t.now);
    assert!(!t.holds_password(), "wiped at 30 s");
    assert!(t.gone(V).is_empty(), "too late");
    assert_eq!(t.page(V), None);
}

/// Also when no wake came in time.
#[test]
fn a_form_that_goes_late_shows_nothing() {
    let mut t = T::new(Status::Locked);
    t.signs(V, SITE, "ana");
    t.now += WAITS_FOR;
    t.gone(V);
    assert_eq!(t.page(V), None);
    assert!(!t.holds_password());
}

#[test]
fn the_card_waits_for_the_form_to_go() {
    let mut t = T::new(Status::Open);
    t.signs(V, SITE, "ana");
    assert_eq!(t.c.signup_gone(V, "other", t.now).len(), 0);
    assert_eq!(t.gone(W).len(), 0);
    let outs = t.gone(V);
    assert_eq!(t.page(V), None, "the vault is read first");
    assert!(save(&t.listed(&outs, vec![item()])).is_none());
    let shown = t.c.offer_shown(V);
    let shown = shown.as_ref().map(|s| (s.host.as_str(), s.name.as_str()));
    assert_eq!(shown, Some(("www.tienda.example", "tienda.example")));
    assert_eq!(t.page(W), None);
}

#[test]
fn a_later_signup_replaces_the_earlier() {
    let mut t = T::asking();
    t.signs(V, SITE, "eva");
    assert_eq!(t.page(V), None);
    assert_eq!(t.c.offers.len(), 1);
    let outs = t.gone(V);
    t.listed(&outs, Vec::new());
    let user = t.c.offer_shown(V).map(|s| s.user);
    assert_eq!(user, Some(Text::new("eva")));
    assert!(t.click(OfferClick::Save).is_empty(), "not armed again");
}

#[test]
fn a_click_counts_half_a_second_after_the_card_appears() {
    let mut t = T::asking();
    t.now -= after(1);
    for click in [OfferClick::Save, OfferClick::NotNow, OfferClick::NeverHere] {
        assert!(t.click(click).is_empty());
        assert_eq!(t.page(V), Some(OfferPage::Ask), "{click:?}");
    }
    t.now += after(1);
    t.c.offer_moved(V, t.now);
    assert!(t.click(OfferClick::Save).is_empty(), "it moved");
    t.now += ARM_AFTER;
    assert!(read(&t.click(OfferClick::Save)).is_some());
}

#[test]
fn a_save_writes_the_name_the_user_the_password_and_the_origin() {
    let mut t = T::asking();
    let (job, request) = t.saving();
    assert_eq!(t.page(V), Some(OfferPage::Busy));
    assert_eq!(
        request,
        serde_json::json!({
            "id": null, "type": "Login", "revision": null,
            "changes": {
                "name": "tienda.example", "username": "ana", "password": PASSWORD,
                "uris": [SITE],
            },
        })
    );
    assert!(!format!("{job:?}").contains("cl4ve"));
    let outs = t.saved(job, written(true));
    assert!(matches!(outs.as_slice(), [Out::Wake(at)] if *at == SAID_FOR));
    assert_eq!(t.page(V), Some(OfferPage::Saved));
    assert!(!t.holds_password());
    assert!(t.click(OfferClick::Save).is_empty());
    t.now += SAID_FOR;
    t.c.tick(t.now);
    assert!(t.c.offers.is_empty());
}

#[test]
fn a_local_origin_is_saved_as_it_is_and_an_empty_user_is_left_out() {
    let mut t = T::new(Status::Open);
    t.signs(V, "http://localhost:8080", " ");
    let outs = t.gone(V);
    t.listed(&outs, vec![item()]);
    t.now += ARM_AFTER;
    let (_, request) = t.saving();
    let changes = &request["changes"];
    assert_eq!(
        changes["uris"],
        serde_json::json!(["http://localhost:8080"])
    );
    assert!(changes.get("username").is_none());
}

#[test]
fn a_write_the_local_copy_lacks_syncs() {
    let mut t = T::asking();
    let (job, _) = t.saving();
    assert!(matches!(
        t.saved(job, written(false)).as_slice(),
        [Out::Run(Job::Items(ItemJob::Sync)), ..]
    ));
}

#[test]
fn not_now_wipes_the_password() {
    let mut t = T::asking();
    assert!(t.click(OfferClick::NotNow).is_empty());
    assert!(t.c.offers.is_empty());
    assert!(t.c.never().is_empty());
}

#[test]
fn a_known_account_is_not_offered() {
    let known = |user: &str, item: Item| {
        let mut t = T::new(Status::Open);
        t.signs(V, SITE, user);
        let outs = t.gone(V);
        t.listed(&outs, vec![item]);
        assert_eq!(t.page(V).is_none(), !t.holds_password());
        t.page(V).is_none()
    };
    assert!(known("ana@Mail.example", account("ANA@mail.example", SITE)));
    assert!(known("ana", account("ana", "https://tienda.example")));
    assert!(!known("ana", account("eva", SITE)));
    assert!(!known("ana", account("ana", "https://otra.example")));
    // A page that sets a new password names nobody.
    assert!(known("", account("ana", SITE)));
    assert!(!known("", account("ana", "https://otra.example")));
}

#[test]
fn the_same_site_is_what_a_fill_calls_so() {
    let mut t = T::new(Status::Open);
    t.c.set_rules(rules(|s| s.vault_match = VaultMatch::Host), "x");
    t.signs(V, SITE, "ana");
    let outs = t.gone(V);
    t.listed(&outs, vec![account("ana", "https://tienda.example")]);
    assert_eq!(t.page(V), Some(OfferPage::Ask), "another host");
}

fn locked() -> T {
    let mut t = T::new(Status::Locked);
    t.signs(V, SITE, "ana");
    let outs = t.gone(V);
    assert!(read(&outs).is_none(), "a locked vault is not read");
    assert_eq!(t.page(V), Some(OfferPage::Ask));
    t.now += ARM_AFTER;
    t
}

#[test]
fn a_locked_vault_saves_after_unlock() {
    let mut t = locked();
    let outs = t.click(OfferClick::Save);
    assert!(matches!(outs.first(), Some(Out::Run(Job::Unlock))));
    assert_eq!(t.page(V), Some(OfferPage::Busy));
    t.now += after(60_000);
    let outs = t.done(Done::Unlocked(Ok(true)));
    let outs = t.listed(&outs, vec![item()]);
    assert!(save(&outs).is_some(), "without another click");
}

#[test]
fn the_unlock_is_by_the_own_password_where_there_is_one() {
    let mut t = locked();
    let own = Ok(ItemAnswer::OwnStatus(OwnKind::Disk));
    t.done(Done::Items(ItemJob::OwnStatus, own));
    assert!(matches!(
        t.click(OfferClick::Save).first(),
        Some(Out::Run(Job::Items(ItemJob::UnlockOwn)))
    ));
}

#[test]
fn an_unlock_given_up_brings_the_card_back() {
    let mut t = locked();
    t.click(OfferClick::Save);
    t.done(Done::Unlocked(Err(Failure::Cancelled)));
    assert_eq!(t.page(V), Some(OfferPage::Ask));
    assert!(t.holds_password());
    assert!(t.click(OfferClick::Save).is_empty(), "it arms again");
}

#[test]
fn after_an_unlock_a_known_account_is_not_written() {
    for user in ["Ana", ""] {
        let mut t = T::new(Status::Locked);
        t.signs(V, SITE, user);
        t.gone(V);
        t.now += ARM_AFTER;
        t.click(OfferClick::Save);
        let outs = t.done(Done::Unlocked(Ok(true)));
        let outs = t.listed(&outs, vec![account("ana", SITE)]);
        assert!(save(&outs).is_none());
        assert_eq!(t.page(V), Some(OfferPage::Known));
        assert!(!t.holds_password());
    }
}

#[test]
fn a_save_that_fails_may_be_tried_again() {
    let mut t = T::asking();
    let (job, _) = t.saving();
    t.saved(job, Err(Failure::Offline));
    assert_eq!(t.page(V), Some(OfferPage::Failed));
    assert!(t.click(OfferClick::Save).is_empty(), "it arms again");
    t.now += ARM_AFTER;
    let (job, request) = t.saving();
    assert_eq!(request["changes"]["password"], PASSWORD);

    // It may be on the server: synced, then read before writing again.
    let outs = t.saved(job, Err(Failure::Timeout));
    assert!(matches!(
        outs.first(),
        Some(Out::Run(Job::Items(ItemJob::Sync)))
    ));
    t.now += ARM_AFTER;
    let outs = t.click(OfferClick::Save);
    let outs = t.listed(&outs, vec![account("ana", SITE)]);
    assert!(save(&outs).is_none());
    assert_eq!(t.page(V), Some(OfferPage::Known));
}

#[test]
fn a_lock_during_the_save_still_says_how_it_ended() {
    for (result, page) in [
        (written(true), OfferPage::Saved),
        (Err(Failure::Offline), OfferPage::Failed),
    ] {
        let mut t = T::asking();
        let (job, _) = t.saving();
        t.c.lock_now();
        t.saved(job, result);
        assert_eq!(t.page(V), Some(page));
        assert_eq!(t.c.status, Status::Locked);
    }
}

#[test]
fn an_agent_that_locked_by_itself_is_unlocked_on_the_next_try() {
    let mut t = T::asking();
    let (job, _) = t.saving();
    t.saved(job, Err(Failure::Locked));
    assert_eq!(t.page(V), Some(OfferPage::Failed));
    t.now += ARM_AFTER;
    let outs = t.click(OfferClick::Save);
    assert!(matches!(outs.first(), Some(Out::Run(Job::Unlock))));
}

#[test]
fn an_offer_dies_after_two_minutes() {
    let mut t = T::asking();
    t.now += SHOWN_FOR - ARM_AFTER - after(1);
    t.c.tick(t.now);
    assert_eq!(t.page(V), Some(OfferPage::Ask));
    t.now += after(1);
    assert!(t.click(OfferClick::Save).is_empty());
    assert!(t.c.offers.is_empty());
}

/// Each offer is wiped by a wake of its own time, and a page that signs up
/// again and again starts one wake, not one each.
#[test]
fn one_wake_waits_for_the_first_offer_to_go() {
    let mut t = T::new(Status::Open);
    let mut wakes = Vec::new();
    for _ in 0..5 {
        let (user, password) = (Text::new("ana"), secret(PASSWORD));
        wakes.extend(t.c.signup(V, "f", SITE, user, password, t.now));
        t.now += after(1000);
    }
    assert!(matches!(wakes.as_slice(), [Out::Wake(at)] if *at == WAITS_FOR));
    t.now += WAITS_FOR - after(5000);
    let next = t.c.tick(t.now);
    assert!(matches!(next.as_slice(), [Out::Wake(at)] if *at == after(4000)));
    t.now += after(4000);
    assert!(t.c.tick(t.now).is_empty());
    assert!(t.c.offers.is_empty());
}

#[test]
fn never_here_is_kept() {
    let mut t = T::asking();
    t.signs(W, SITE, "eva");
    let outs = t.click(OfferClick::NeverHere);
    let [Out::Run(Job::SaveNever(never))] = outs.as_slice() else {
        unreachable!("the list was not written");
    };
    assert!(never.contains("www.tienda.example"));
    assert!(t.c.offers.is_empty(), "nor in another tab");
    t.signs(V, SITE, "ana");
    assert!(t.c.offers.is_empty());
    t.signs(V, "https://otra.example", "ana");
    assert_eq!(t.c.offers.len(), 1);

    let dir = std::env::temp_dir().join(format!("berilo-never-{}", std::process::id()));
    let path = dir.join(NEVER_FILE);
    assert!(never.save(&path).is_ok());
    let mut other = Control::new(&TEXTS);
    other.never.add("antes.example");
    other.set_never(Never::load(&path).unwrap_or_default());
    assert!(other.never().contains("www.tienda.example"));
    assert_eq!(
        other.never().len(),
        2,
        "one answered before the file was read"
    );
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&path).map(|m| m.permissions().mode() & 0o777);
    assert_eq!(mode.ok(), Some(0o600));
    let _ = std::fs::remove_dir_all(&dir);

    assert!(matches!(
        t.c.forget_never().as_slice(),
        [Out::Run(Job::SaveNever(never))] if never.is_empty()
    ));
    assert!(t.c.never().is_empty());
}

#[test]
fn the_never_list_keeps_the_last_500() {
    let mut never = Never::default();
    for n in 0..=NEVER_MAX {
        never.add(&format!("h{n}.example"));
        never.add(&format!("h{n}.example"));
    }
    assert_eq!(never.len(), NEVER_MAX);
    assert!(!never.contains("h0.example") && never.contains("h500.example"));
}

#[test]
fn nothing_is_offered_where_it_could_not_be_saved() {
    let mut t = T::new(Status::Open);
    assert!(t.c.wants_signup(SITE));
    t.c.set_rules(rules(|s| s.vault_offer_save = false), "x");
    t.signs(V, SITE, "ana");
    assert!(t.c.offers.is_empty(), "the setting");
    assert!(!t.c.wants_signup(SITE));
    for off in [Off::Missing, Off::NotSetUp, Off::Server] {
        let mut t = T::new(Status::Off(off));
        t.signs(V, SITE, "ana");
        assert!(t.c.offers.is_empty(), "{off:?}");
    }
    let mut t = T::new(Status::Open);
    t.c.managed = Some(false);
    t.signs(V, SITE, "ana");
    t.gone(V);
    assert!(t.c.offers.is_empty(), "an rbw that writes no item");
}

#[test]
fn a_vault_not_known_yet_is_asked_for_first() {
    let mut t = T::new(Status::Unknown);
    t.c.managed = None;
    t.signs(V, SITE, "ana");
    let outs = t.gone(V);
    assert!(matches!(
        outs.as_slice(),
        [
            Out::Run(Job::Status),
            Out::Run(Job::Items(ItemJob::Suite)),
            ..
        ]
    ));
    t.done(Done::Status(Status::Locked));
    assert_eq!(t.page(V), None);
    t.done(Done::Items(ItemJob::Suite, Ok(ItemAnswer::Suite(true))));
    assert_eq!(t.page(V), Some(OfferPage::Ask));
}

#[test]
fn text_no_input_can_hold_is_not_offered() {
    for (user, password) in [
        ("ana\nuris", "clave"),
        ("ana\0", "clave"),
        ("ana", "cla\nve"),
        ("ana", "clave\r"),
        ("ana", "\0"),
        ("ana", ""),
    ] {
        let mut t = T::new(Status::Open);
        t.c.signup(V, "f", SITE, Text::new(user), secret(password), t.now);
        assert!(t.c.offers.is_empty(), "{user:?} {password:?}");
    }
}

#[test]
fn a_shared_screen_hides_the_card_and_keeps_the_offer() {
    let mut t = T::asking();
    t.c.set_sharing(true);
    assert_eq!(t.page(V), None);
    assert!(t.click(OfferClick::Save).is_empty());
    t.c.set_sharing(false);
    assert_eq!(t.page(V), Some(OfferPage::Ask));
}

/// Every end but the person's answer, from the card on show and from the
/// form still there.
#[test]
fn the_password_outlives_no_way_out() {
    type Way = (&'static str, fn(&mut Control));
    let ways: [Way; 7] = [
        ("its view", |c| c.retain_offers(|view| view != V)),
        ("disconnect", |c| drop(c.disconnect())),
        ("the setting", |c| {
            drop(c.set_rules(rules(|s| s.vault_offer_save = false), "x"));
        }),
        ("the vault off", |c| c.set_status(Status::Off(Off::Config))),
        ("the session", |c| drop(c.signalled(&Signal::Lock))),
        ("sleep", |c| {
            drop(c.signalled(&Signal::PrepareForSleep(true)))
        }),
        ("sleep, which does not lock", |c| {
            drop(c.set_rules(rules(|s| s.vault_on_sleep = false), "x"));
            drop(c.signalled(&Signal::PrepareForSleep(true)));
        }),
    ];
    for (name, way) in ways {
        let mut form = T::new(Status::Open);
        form.signs(V, SITE, "ana");
        for mut t in [form, T::asking()] {
            way(&mut t.c);
            assert!(t.c.offers.is_empty(), "{name}");
        }
    }
}

/// What the person said yes to is what is written, whatever the page sends
/// meanwhile; and frames in turns do not make the vault be read each time.
#[test]
fn a_page_cannot_change_an_answered_offer_nor_flood() {
    let mut t = T::asking();
    let outs = t.click(OfferClick::Save);
    t.now += after(5000);
    t.signs(V, "https://otra.example", "eva");
    let outs = t.listed(&outs, Vec::new());
    let user = save(&outs).map(|(_, request)| request["changes"]["username"].clone());
    assert_eq!(user, Some("ana".into()));

    let mut t = T::new(Status::Open);
    t.signs(V, SITE, "ana");
    let (user, password) = (Text::new("eva"), secret(PASSWORD));
    t.c.signup(V, "g", SITE, user, password, t.now + after(999));
    assert_eq!(t.c.offers[0].frame, "f");
}

#[test]
fn a_late_read_of_a_replaced_offer_is_dropped() {
    let mut t = T::new(Status::Open);
    t.signs(V, SITE, "ana");
    let old = t.gone(V);
    t.signs(V, SITE, "eva");
    t.listed(&old, Vec::new());
    assert_eq!(t.page(V), None);
}

#[test]
fn nothing_shown_or_printed_names_the_password() {
    let mut t = T::asking();
    let shown = format!("{:?}{:?}", t.c.offer_shown(V), t.c.offers);
    assert!(
        !shown.contains("cl4ve") && !shown.contains("ana"),
        "{shown}"
    );
    let (job, _) = t.saving();
    t.saved(job, Err(Failure::Offline));
    let shown = format!("{:?}{:?}", t.c.offer_shown(V), t.c.offers);
    assert!(!shown.contains("cl4ve"), "{shown}");
}
