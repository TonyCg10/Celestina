//! The vault menu's item, generator and own-password calls of the suite's `rbw` (patches 0003 and 0004): their types, the save request's buffer and the jobs.

use std::{borrow::Cow, sync::Arc};

use zeroize::Zeroizing;

use super::{
    rbw::{self, Call, Expected, Failure, Rbw, SAVE_CAP},
    rules::Terms,
    secret::Secret,
    Prompting,
};

/// What `rbw suite` prints for the build that has the item commands.
pub const SUITE: &str = "berilo-2";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum ItemKind {
    Login,
    Note,
    Card,
    Identity,
    #[serde(rename = "SSH Key")]
    SshKey,
}

/// One row of `item list`, trashed ones included.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Entry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: ItemKind,
    pub name: String,
    /// A login's user name, a card's brand and last digits.
    pub user: Option<String>,
    pub uris: Vec<String>,
    pub folder: Option<String>,
    pub favorite: bool,
    /// When it went to the trash.
    pub deleted: Option<String>,
}

/// What `item meta` says of one item: no value of it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Meta {
    /// Handed back as it is in a save.
    pub revision: String,
    /// The fields that have a value, by [`Field::name`].
    pub fields: Vec<String>,
    pub custom: Vec<CustomMeta>,
    /// How many old passwords there are.
    pub history: u32,
    pub edited: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct CustomMeta {
    pub name: String,
    pub hidden: bool,
}

macro_rules! fields {
    ($($variant:ident => $name:literal),* $(,)?) => {
        /// One field `item get` reads; nothing else can be named on argv.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Field {
            $($variant,)*
            /// A custom field, by its index in [`Meta::custom`].
            Custom(u32),
        }

        impl Field {
            pub fn name(self) -> Cow<'static, str> {
                match self {
                    $(Self::$variant => Cow::Borrowed($name),)*
                    Self::Custom(n) => Cow::Owned(format!("custom:{n}")),
                }
            }
        }
    };
}

fields! {
    Name => "name", Notes => "notes",
    Username => "username", Password => "password", Totp => "totp", Uris => "uris",
    CardholderName => "cardholder_name", Number => "number", Brand => "brand",
    ExpMonth => "exp_month", ExpYear => "exp_year", Code => "code",
    Title => "title", FirstName => "first_name", MiddleName => "middle_name",
    LastName => "last_name", Address1 => "address1", Address2 => "address2",
    Address3 => "address3", City => "city", State => "state",
    PostalCode => "postal_code", Country => "country", Company => "company",
    Phone => "phone", Email => "email", Ssn => "ssn",
    PassportNumber => "passport_number", LicenseNumber => "license_number",
    PrivateKey => "private_key", PublicKey => "public_key", Fingerprint => "fingerprint",
}

/// What `rbw generate` is asked for. Its kinds exclude one another: words win
/// over digits only, then no look-alikes (which has no symbols), then symbols.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenSpec {
    /// Characters (8–128), or words (3–12) with `words`.
    pub len: u8,
    pub symbols: bool,
    pub digits_only: bool,
    pub nonconfusable: bool,
    pub words: bool,
}

impl GenSpec {
    pub(crate) fn args(self) -> Vec<String> {
        let kind = if self.words {
            Some("--diceware")
        } else if self.digits_only {
            Some("--only-numbers")
        } else if self.nonconfusable {
            Some("--nonconfusables")
        } else {
            (!self.symbols).then_some("--no-symbols")
        };
        let (low, high) = if self.words { (3, 12) } else { (8, 128) };
        std::iter::once("generate")
            .chain(kind)
            .map(str::to_owned)
            .chain([self.len.clamp(low, high).to_string()])
            .collect()
    }
}

/// The JSON of one `item save`, which holds secrets: [`SAVE_CAP`] bytes
/// allocated once, wiped on drop. Filled through [`std::io::Write`]
/// (`serde_json::to_writer`); a write that would not fit fails whole.
#[derive(PartialEq, Eq)]
pub struct SaveBody(Zeroizing<Vec<u8>>);

impl SaveBody {
    pub fn new() -> Self {
        Self(Zeroizing::new(Vec::with_capacity(SAVE_CAP)))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Default for SaveBody {
    fn default() -> Self {
        Self::new()
    }
}

impl std::io::Write for SaveBody {
    fn write(&mut self, more: &[u8]) -> std::io::Result<usize> {
        if more.len() > SAVE_CAP - self.0.len() {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        self.0.extend_from_slice(more);
        Ok(more.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl std::fmt::Debug for SaveBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SaveBody")
    }
}

/// One field's value, the line end `rbw` added dropped. Wiped on drop; no
/// `Debug`. Longer than a [`Secret`] holds when it is a note.
pub struct ItemValue(Zeroizing<Vec<u8>>);

impl ItemValue {
    pub fn new(mut bytes: Zeroizing<Vec<u8>>) -> Result<Self, Failure> {
        if bytes.last() == Some(&b'\n') {
            bytes.pop();
        }
        match std::str::from_utf8(&bytes) {
            Ok(_) => Ok(Self(bytes)),
            Err(_) => Err(Failure::BadData),
        }
    }

    pub fn as_str(&self) -> &str {
        // Checked in `new`.
        std::str::from_utf8(&self.0).unwrap_or_default()
    }

    /// A copy in a locked-size buffer, for the clipboard or a fill.
    pub fn secret(&self) -> Result<Secret, Failure> {
        let mut secret = Secret::new();
        if secret.push(&self.0) {
            Ok(secret)
        } else {
            Err(Failure::TooBig)
        }
    }
}

/// The own password set for the account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnKind {
    None,
    Disk,
    Memory,
}

/// The menu's work for the vault's worker. Ids and names only, but for the
/// save request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemJob {
    /// Whether this `rbw` can manage items.
    Suite,
    List,
    Meta(String),
    Get(String, Field),
    History(String, u32),
    Save(Arc<SaveBody>),
    Trash(String),
    Restore(String),
    Folders,
    Sync,
    Generate(GenSpec),
    OwnSet {
        memory: bool,
    },
    OwnRemove,
    OwnStatus,
    /// From the native unlock gesture only. [`Failure::UseMaster`] asks for
    /// the plain unlock instead.
    UnlockOwn,
}

impl ItemJob {
    pub(crate) fn needs_account(&self) -> bool {
        !matches!(self, Self::Suite | Self::Generate(_))
    }
}

pub enum ItemAnswer {
    /// `false`: the installed `rbw` is older, and nothing is managed.
    Suite(bool),
    List(Vec<Entry>),
    Meta(Meta),
    Value(ItemValue),
    /// Written on the server; `synced` false: the list is old until a sync.
    Saved {
        id: String,
        synced: bool,
    },
    /// Trashed or restored.
    Moved {
        synced: bool,
    },
    Folders(Vec<String>),
    Generated(Secret),
    OwnStatus(OwnKind),
    Unlocked {
        synced: bool,
    },
    Done,
}

fn json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, Failure> {
    serde_json::from_slice(bytes).map_err(|_| Failure::BadData)
}

#[derive(serde::Deserialize)]
struct Saved {
    id: String,
}

fn checked(id: &str) -> Result<String, Failure> {
    if rbw::is_id(id) {
        Ok(id.to_owned())
    } else {
        Err(Failure::BadData)
    }
}

/// Runs one job. `account` is `None` only for the jobs that need none.
pub fn run(
    rbw: &Rbw,
    account: Option<&Expected>,
    terms: &Terms,
    prompt: &Prompting<'_>,
    job: &ItemJob,
) -> Result<ItemAnswer, Failure> {
    let plain = |call: Call| rbw.run(&call, "");
    let done = |call: Call| rbw.run(&call, "").map(|_| ItemAnswer::Done);
    let moved = |call: Call| {
        rbw.write(&call, None)
            .map(|w| ItemAnswer::Moved { synced: w.synced })
    };
    Ok(match job {
        ItemJob::Suite => match plain(Call::Suite) {
            Ok(out) => ItemAnswer::Suite(out.trim_ascii_end() == SUITE.as_bytes()),
            Err(failure @ (Failure::Spawn | Failure::Timeout)) => return Err(failure),
            // A stock `rbw` refuses the subcommand, and may name a similar one
            // ("unlocked"), so the class of that text says nothing.
            Err(_) => ItemAnswer::Suite(false),
        },
        ItemJob::List => {
            let mut entries: Vec<Entry> = json(&plain(Call::ItemList)?)?;
            entries.retain(|e| rbw::is_id(&e.id));
            ItemAnswer::List(entries)
        }
        ItemJob::Meta(id) => ItemAnswer::Meta(json(&plain(Call::ItemMeta(checked(id)?))?)?),
        ItemJob::Get(id, field) => {
            let out = prompt(&Call::ItemGet(checked(id)?, *field))?;
            ItemAnswer::Value(ItemValue::new(out)?)
        }
        ItemJob::History(id, n) => {
            let out = prompt(&Call::ItemHistory(checked(id)?, *n))?;
            ItemAnswer::Value(ItemValue::new(out)?)
        }
        ItemJob::Save(body) => {
            let written = rbw.write(&Call::ItemSave, Some(body.as_bytes()))?;
            let saved: Saved = json(&written.stdout)?;
            ItemAnswer::Saved {
                id: checked(&saved.id)?,
                synced: written.synced,
            }
        }
        ItemJob::Trash(id) => moved(Call::ItemTrash(checked(id)?))?,
        ItemJob::Restore(id) => moved(Call::ItemRestore(checked(id)?))?,
        ItemJob::Folders => ItemAnswer::Folders(json(&plain(Call::ItemFolders)?)?),
        ItemJob::Sync => done(Call::Sync)?,
        ItemJob::Generate(spec) => {
            ItemAnswer::Generated(rbw::into_secret(&plain(Call::Generate(*spec))?)?)
        }
        ItemJob::OwnSet { memory } => {
            // The dialogs show only under the configuration Berilo wrote.
            let expected = account.ok_or(Failure::NotLoggedIn)?;
            if !rbw::config_matches(&plain(Call::ConfigShow)?, expected) {
                return Err(Failure::BadData);
            }
            prompt(&Call::OwnSet { memory: *memory })?;
            ItemAnswer::Done
        }
        ItemJob::OwnRemove => done(Call::OwnRemove)?,
        ItemJob::OwnStatus => {
            ItemAnswer::OwnStatus(match plain(Call::OwnStatus)?.trim_ascii_end() {
                b"none" => OwnKind::None,
                b"disk" => OwnKind::Disk,
                b"memory" => OwnKind::Memory,
                _ => return Err(Failure::BadData),
            })
        }
        ItemJob::UnlockOwn => {
            let expected = account.ok_or(Failure::NotLoggedIn)?;
            super::settle(rbw, expected, terms)?;
            prompt(&Call::UnlockOwn)?;
            ItemAnswer::Unlocked {
                synced: plain(Call::Sync).is_ok(),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, io::Write as _, path::PathBuf};

    use super::*;
    use crate::rbw::{Env, Paths};

    const ID: &str = "0b5f7c4e-1a2b-4c3d-8e9f-001122334455";

    /// `tests/fake-rbw` on a made-up home.
    struct Fake {
        home: PathBuf,
        rbw: Rbw,
        expected: Expected,
        /// The calls that went through the prompting path.
        prompted: RefCell<Vec<Call>>,
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.home);
        }
    }

    impl Fake {
        fn new(name: &str) -> Self {
            let home =
                std::env::temp_dir().join(format!("berilo-items-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            let _ = std::fs::create_dir_all(&home);
            let paths = Paths {
                rbw: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake-rbw"),
                agent: "/nonexistent/agent".into(),
                pinentry: "/nonexistent/pinentry".into(),
            };
            let env = Env {
                vars: vec![("HOME".into(), home.to_string_lossy().into_owned())],
            };
            let expected = Expected {
                email: "a@b.es".into(),
                pinentry: "/nonexistent/pinentry".into(),
                base_url: None,
            };
            let fake = Self {
                rbw: Rbw::new(paths, env),
                home,
                expected,
                prompted: RefCell::new(Vec::new()),
            };
            assert_eq!(crate::configure(&fake.rbw, &fake.expected, 900), Ok(()));
            let _ = fake.calls();
            fake
        }

        fn run(&self, job: ItemJob) -> Result<ItemAnswer, Failure> {
            let prompt = |call: &Call| {
                self.prompted.borrow_mut().push(call.clone());
                self.rbw.run(call, "nonce")
            };
            run(
                &self.rbw,
                Some(&self.expected),
                &Terms::default(),
                &prompt,
                &job,
            )
        }

        fn set(&self, name: &str, text: &str) {
            let _ = std::fs::write(self.home.join(name), text);
        }

        /// The argv of each call since the last time.
        fn calls(&self) -> Vec<String> {
            let path = self.home.join("calls");
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let _ = std::fs::remove_file(path);
            text.lines().map(str::to_owned).collect()
        }
    }

    fn body(text: &str) -> Arc<SaveBody> {
        let mut body = SaveBody::new();
        assert!(body.write_all(text.as_bytes()).is_ok());
        Arc::new(body)
    }

    #[test]
    fn each_job_runs_its_exact_argv() {
        let f = Fake::new("argv");
        let id = || ID.to_owned();
        let spec = GenSpec {
            len: 20,
            symbols: true,
            digits_only: false,
            nonconfusable: false,
            words: false,
        };
        let cases = [
            (ItemJob::Suite, vec!["suite"]),
            (ItemJob::List, vec!["item list"]),
            (ItemJob::Meta(id()), vec!["item meta -- ID"]),
            (
                ItemJob::Get(id(), Field::Custom(2)),
                vec!["item get -- ID custom:2"],
            ),
            (ItemJob::History(id(), 0), vec!["item history -- ID 0"]),
            (ItemJob::Save(body("{}")), vec!["item save"]),
            (ItemJob::Trash(id()), vec!["item trash -- ID"]),
            (ItemJob::Restore(id()), vec!["item restore -- ID"]),
            (ItemJob::Folders, vec!["item folders"]),
            (ItemJob::Sync, vec!["sync"]),
            (ItemJob::Generate(spec), vec!["generate 20"]),
            (
                ItemJob::OwnSet { memory: false },
                vec!["config show", "own set"],
            ),
            (
                ItemJob::OwnSet { memory: true },
                vec!["config show", "own set --memory"],
            ),
            (ItemJob::OwnRemove, vec!["own remove"]),
            (ItemJob::OwnStatus, vec!["own status"]),
            (
                ItemJob::UnlockOwn,
                vec!["config show", "unlock --own", "sync"],
            ),
        ];
        for (job, argv) in cases {
            let argv: Vec<_> = argv.iter().map(|a| a.replace("ID", ID)).collect();
            let shown = format!("{job:?}");
            assert!(f.run(job).is_ok(), "{shown}");
            assert_eq!(f.calls(), argv, "{shown}");
        }
        assert_eq!(
            *f.prompted.borrow(),
            [
                Call::ItemGet(id(), Field::Custom(2)),
                Call::ItemHistory(id(), 0),
                Call::OwnSet { memory: false },
                Call::OwnSet { memory: true },
                Call::UnlockOwn,
            ]
        );
        assert!(f.prompted.borrow().iter().all(Call::may_prompt));
        for call in [
            Call::OwnRemove,
            Call::OwnStatus,
            Call::ItemSave,
            Call::ItemList,
        ] {
            assert!(!call.may_prompt(), "{call:?}");
        }
    }

    #[test]
    fn answers_are_read() {
        let f = Fake::new("answers");
        let Ok(ItemAnswer::List(list)) = f.run(ItemJob::List) else {
            unreachable!("no list");
        };
        assert_eq!(list.len(), 2, "the id that is no uuid is dropped");
        assert_eq!(list[0].kind, ItemKind::SshKey);
        assert_eq!(list[1].user.as_deref(), Some("toni"));
        assert!(list[1].favorite && list[1].deleted.is_some());
        let Ok(ItemAnswer::Meta(meta)) = f.run(ItemJob::Meta(ID.into())) else {
            unreachable!("no meta");
        };
        assert_eq!((meta.revision.as_str(), meta.history), ("r1", 1));
        assert!(meta.custom[0].hidden);
        let Ok(ItemAnswer::Value(value)) = f.run(ItemJob::Get(ID.into(), Field::Notes)) else {
            unreachable!("no value");
        };
        assert_eq!(value.as_str(), "two\nlines\n", "one line end is dropped");
        assert!(matches!(
            f.run(ItemJob::Folders),
            Ok(ItemAnswer::Folders(folders)) if folders == ["Casa", "Trabajo"]
        ));
        assert!(matches!(
            f.run(ItemJob::OwnStatus),
            Ok(ItemAnswer::OwnStatus(OwnKind::Disk))
        ));
    }

    #[test]
    fn a_bad_id_runs_nothing() {
        let f = Fake::new("badid");
        for job in [
            ItemJob::Meta("--help".into()),
            ItemJob::Get("x".into(), Field::Password),
            ItemJob::Trash(String::new()),
        ] {
            assert!(matches!(f.run(job), Err(Failure::BadData)));
        }
        assert_eq!(f.calls(), Vec::<String>::new());
    }

    #[test]
    fn the_save_request_goes_on_standard_input_only() {
        let f = Fake::new("stdin");
        let request = r#"{"changes":{"password":"s3cr3t"}}"#;
        assert!(matches!(
            f.run(ItemJob::Save(body(request))),
            Ok(ItemAnswer::Saved { id, synced: true }) if id == ID
        ));
        assert_eq!(f.calls(), ["item save"]);
        let stdin = std::fs::read_to_string(f.home.join("stdin")).unwrap_or_default();
        assert_eq!(stdin, request);
        assert!(!format!("{:?}", ItemJob::Save(body(request))).contains("s3cr3t"));
    }

    #[test]
    fn a_save_request_over_the_cap_is_refused() {
        let f = Fake::new("big-save");
        let mut body = SaveBody::new();
        assert!(body.write_all(&vec![b'a'; SAVE_CAP]).is_ok());
        assert!(body.write_all(b"a").is_err());
        assert_eq!(body.as_bytes().len(), SAVE_CAP);
        // Larger than the pipe, and read whole.
        assert!(f.run(ItemJob::Save(Arc::new(body))).is_ok());
        let len = std::fs::metadata(f.home.join("stdin"))
            .map(|m| m.len())
            .ok();
        assert_eq!(len, Some(SAVE_CAP as u64));
        let _ = f.calls();
        let over = vec![b'a'; SAVE_CAP + 1];
        assert_eq!(
            f.rbw.write(&Call::ItemSave, Some(&over)).err(),
            Some(Failure::TooBig)
        );
        assert_eq!(f.calls(), Vec::<String>::new());
    }

    #[test]
    fn a_write_the_server_has_but_the_copy_lacks_says_so() {
        let f = Fake::new("warn");
        f.set("warn", "");
        assert!(matches!(
            f.run(ItemJob::Save(body("{}"))),
            Ok(ItemAnswer::Saved { synced: false, .. })
        ));
        assert!(matches!(
            f.run(ItemJob::Trash(ID.into())),
            Ok(ItemAnswer::Moved { synced: false })
        ));
    }

    #[test]
    fn output_over_the_cap_fails() {
        let f = Fake::new("cap");
        f.set("big", "");
        for job in [ItemJob::Get(ID.into(), Field::Notes), ItemJob::List] {
            assert!(matches!(f.run(job), Err(Failure::TooBig)));
        }
    }

    #[test]
    fn old_rbw_disables_management() {
        let f = Fake::new("old");
        assert!(matches!(f.run(ItemJob::Suite), Ok(ItemAnswer::Suite(true))));
        f.set("old", "");
        assert!(matches!(
            f.run(ItemJob::Suite),
            Ok(ItemAnswer::Suite(false))
        ));
    }

    #[test]
    fn failures_keep_their_class() {
        let f = Fake::new("classes");
        let cases = [
            ("rbw unlock: use-master", Failure::UseMaster),
            ("rbw unlock: own-gone", Failure::OwnGone),
            ("rbw unlock: no own password is set", Failure::NoOwn),
            ("rbw own set: own password too short", Failure::OwnTooShort),
            (
                "rbw own set: own passwords do not match",
                Failure::OwnMismatch,
            ),
            ("rbw own set: Password is incorrect", Failure::WrongPassword),
            ("rbw item save: the item changed", Failure::Changed),
            ("rbw item save: bad request: connect", Failure::BadData),
            (
                "rbw item save: api request returned error: 400",
                Failure::Refused,
            ),
            ("rbw item save: error making api request", Failure::Offline),
            ("rbw item save: agent is locked", Failure::Locked),
            ("rbw item get: pinentry cancelled", Failure::Cancelled),
        ];
        for (stderr, failure) in cases {
            f.set("fail", stderr);
            let got = f.run(ItemJob::Save(body("{}"))).err();
            assert_eq!(got, Some(failure), "{stderr}");
        }
    }

    #[test]
    fn a_changed_configuration_shows_no_own_password_dialog() {
        let f = Fake::new("tampered");
        let _ = std::fs::write(f.home.join("cfg/pinentry"), "/tmp/other");
        for job in [ItemJob::UnlockOwn, ItemJob::OwnSet { memory: false }] {
            assert!(matches!(f.run(job), Err(Failure::BadData)));
        }
        assert!(f.prompted.borrow().is_empty());
    }

    #[test]
    fn the_generator_asks_for_one_kind() {
        let spec = |len, symbols, digits_only, nonconfusable, words| {
            GenSpec {
                len,
                symbols,
                digits_only,
                nonconfusable,
                words,
            }
            .args()
            .join(" ")
        };
        assert_eq!(spec(20, true, false, false, false), "generate 20");
        assert_eq!(
            spec(4, false, false, false, false),
            "generate --no-symbols 8"
        );
        assert_eq!(
            spec(20, true, false, true, false),
            "generate --nonconfusables 20"
        );
        assert_eq!(
            spec(200, false, true, true, false),
            "generate --only-numbers 128"
        );
        assert_eq!(spec(20, true, true, true, true), "generate --diceware 12");
    }
}
