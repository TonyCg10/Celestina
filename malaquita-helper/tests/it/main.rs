//! The helper's integration tests: every operation over a fake
//! `Transactions`, the package-file checks on temporary trees, and the
//! binary's refusals. Nothing here opens /var/lib/pacman or runs pacman.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use malaquita_helper::cleanup;
use malaquita_helper::config::Settings;
use malaquita_helper::console::{Console, Incoming};
use malaquita_helper::files::{self, FileError};
use malaquita_helper::session::Session;
use malaquita_helper::trans::{
    self, decide, Asked, Context, Flags, Plan, Reason, Reply, TransError, Transactions,
};
use malaquita_helper::{exit_code, run, Invocation};
use malaquita_proto::paru::SessionOp;
use malaquita_proto::{Answer, Event, Name, Outcome, QuestionKind};

// ---------------------------------------------------------------- harness

/// A writer the test can read back, and break.
#[derive(Clone, Default)]
struct Pipe {
    lines: Arc<Mutex<Vec<u8>>>,
    broken: Arc<Mutex<bool>>,
}

impl Pipe {
    fn events(&self) -> Vec<Event> {
        let bytes = self.lines.lock().map(|b| b.clone()).unwrap_or_default();
        String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    fn break_it(&self) {
        if let Ok(mut broken) = self.broken.lock() {
            *broken = true;
        }
    }
}

impl Write for Pipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.broken.lock().map(|b| *b).unwrap_or(true) {
            return Err(io::Error::from(io::ErrorKind::BrokenPipe));
        }
        self.lines
            .lock()
            .map_err(|_| io::Error::other("poisoned"))?
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn pipes_with(deadline: Duration) -> (Rc<Console>, Pipe, Sender<Incoming>) {
    let pipe = Pipe::default();
    let (send, receive) = mpsc::channel();
    (
        Rc::new(Console::new(Box::new(pipe.clone()), receive, deadline)),
        pipe,
        send,
    )
}

fn pipes() -> (Rc<Console>, Pipe, Sender<Incoming>) {
    pipes_with(Duration::from_secs(5))
}

fn name(text: &str) -> Name {
    match Name::parse(text) {
        Ok(name) => name,
        Err(_) => unreachable!("the test names are valid"),
    }
}

fn names(list: &[&str]) -> Vec<Name> {
    list.iter().map(|n| name(n)).collect()
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

type PrepareHook = Box<dyn FnMut(&Console, &mut Plan)>;
type AddFileHook = Box<dyn FnMut(&Path)>;

/// Records every call; scripted by its fields.
struct Fake {
    console: Rc<Console>,
    calls: Vec<String>,
    sync: Vec<String>,
    outdated: Vec<String>,
    orphans: Vec<String>,
    kernel_owner: Option<String>,
    plan: Plan,
    on_prepare: Option<PrepareHook>,
    commit_result: Result<(), TransError>,
    /// Stdout breaks the moment the commit starts.
    break_on_commit: Option<Pipe>,
    on_add_file: Option<AddFileHook>,
    added_files: Vec<(PathBuf, Vec<u8>)>,
    committed: bool,
    in_transaction: bool,
    busy: bool,
}

impl Fake {
    fn new(console: &Rc<Console>) -> Self {
        Self {
            console: Rc::clone(console),
            calls: Vec::new(),
            sync: strings(&["firefox", "gtk3", "cargo", "systemd"]),
            outdated: Vec::new(),
            orphans: Vec::new(),
            kernel_owner: Some("linux-cachyos".into()),
            plan: Plan::default(),
            on_prepare: None,
            commit_result: Ok(()),
            break_on_commit: None,
            on_add_file: None,
            added_files: Vec::new(),
            committed: false,
            in_transaction: false,
            busy: false,
        }
    }

    fn called(&self, call: &str) -> bool {
        self.calls.iter().any(|c| c == call)
    }
}

impl Transactions for Fake {
    fn refresh(&mut self) -> Result<(), TransError> {
        self.calls.push("refresh".into());
        Ok(())
    }

    fn begin(&mut self, _flags: Flags) -> Result<(), TransError> {
        if self.busy {
            return Err(TransError::Locked);
        }
        self.calls.push("begin".into());
        self.in_transaction = true;
        Ok(())
    }

    fn add_sysupgrade(&mut self) -> Result<(), TransError> {
        self.calls.push("sysupgrade".into());
        Ok(())
    }

    fn add_sync(&mut self, name: &Name) -> Result<(), TransError> {
        if !self.sync.iter().any(|known| known == name.as_str()) {
            return Err(TransError::Missing(vec![name.to_string()]));
        }
        self.plan.add.push(name.to_string());
        Ok(())
    }

    fn add_file(&mut self, path: &Path) -> Result<(), TransError> {
        if let Some(hook) = self.on_add_file.as_mut() {
            hook(path);
        }
        let bytes = fs::read(path).map_err(|e| TransError::Failed(e.to_string()))?;
        self.added_files.push((path.to_owned(), bytes));
        self.plan.add.push("built".into());
        Ok(())
    }

    fn add_remove(&mut self, name: &Name) -> Result<(), TransError> {
        self.plan.remove.push(name.to_string());
        Ok(())
    }

    fn prepare(&mut self) -> Result<Plan, TransError> {
        self.calls.push("prepare".into());
        let mut plan = self.plan.clone();
        if let Some(hook) = self.on_prepare.as_mut() {
            hook(&self.console, &mut plan);
        }
        Ok(plan)
    }

    fn commit(&mut self) -> Result<(), TransError> {
        self.calls.push("commit".into());
        if let Some(pipe) = &self.break_on_commit {
            pipe.break_it();
        }
        self.console
            .progress(malaquita_proto::Stage::Install, "firefox", 1, 1, 0);
        self.console.log("installing firefox");
        self.commit_result.clone()?;
        self.committed = true;
        Ok(())
    }

    fn release(&mut self) {
        self.calls.push("release".into());
        self.in_transaction = false;
        self.plan = Plan::default();
    }

    fn orphans(&self) -> Vec<Name> {
        self.orphans.iter().map(|n| name(n)).collect()
    }

    fn outdated(&self) -> Vec<String> {
        self.outdated.clone()
    }

    fn owners_of(&self, path: &str) -> Vec<String> {
        if path.ends_with("/vmlinuz") {
            self.kernel_owner.iter().cloned().collect()
        } else {
            Vec::new()
        }
    }

    fn set_reason(&mut self, name: &Name, _reason: Reason) -> Result<(), TransError> {
        self.calls.push(format!("mark {name}"));
        Ok(())
    }
}

fn context(fake: &Fake, console: &Console) -> Context {
    Context::new(
        fake,
        console,
        &strings(&["pacman", "glibc"]),
        "6.18.2-2-cachyos",
    )
}

fn last_result(pipe: &Pipe) -> Option<Outcome> {
    pipe.events()
        .into_iter()
        .rev()
        .find_map(|event| match event {
            Event::Result { outcome } => Some(outcome),
            _ => None,
        })
}

static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

/// A fresh directory under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "malaquita-helper-it-{}-{n}-{tag}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap_or_default();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn my_uid() -> u32 {
    rustix::process::getuid().as_raw()
}

fn invocation(argv: &[&str], uid: Option<&str>) -> Invocation {
    Invocation {
        argv: Some(strings(argv)),
        pkexec_uid: uid.map(str::to_owned),
        euid_is_root: true,
        staging: std::env::temp_dir(),
        release: "6.18.2-2-cachyos".into(),
    }
}

fn no_journal(_: &str, _: &[&str]) -> io::Result<Output> {
    Err(io::Error::other("journalctl must not run here"))
}

// ---------------------------------------------------------------- requests

#[test]
fn refuses_before_opening_alpm() {
    let many: Vec<String> = std::iter::once("install".to_owned())
        .chain((0..501).map(|n| format!("p{n}")))
        .collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let cases: Vec<(Vec<&str>, Option<&str>)> = vec![
        (vec![], Some("1000")),
        (vec!["format-disk"], Some("1000")),
        (vec!["install", "--root=/tmp"], Some("1000")),
        (vec!["install", "Firefox"], Some("1000")),
        (vec!["clean-cache", "now"], Some("1000")),
        (many, Some("1000")),
        (vec!["install", "firefox"], None),
        (vec!["install", "firefox"], Some("")),
        (vec!["install", "firefox"], Some("1000x")),
        (vec!["install", "firefox"], Some("-1")),
        (vec!["install", "firefox"], Some("99999999999")),
    ];
    for (argv, uid) in cases {
        let (console, pipe, _send) = pipes();
        let mut opened = false;
        let open = |_: &Rc<Console>| -> Result<(Fake, Settings), String> {
            opened = true;
            Err("must not open".into())
        };
        let outcome = run(&invocation(&argv, uid), &console, open, &mut no_journal);
        assert_eq!(outcome, Outcome::Refused, "{argv:?} {uid:?}");
        assert!(!opened, "{argv:?} {uid:?}");
        assert_eq!(last_result(&pipe), Some(Outcome::Refused));
    }
    let (console, _pipe, _send) = pipes();
    let mut not_utf8 = invocation(&[], Some("1000"));
    not_utf8.argv = None;
    let open =
        |_: &Rc<Console>| -> Result<(Fake, Settings), String> { Err("must not open".into()) };
    assert_eq!(
        run(&not_utf8, &console, open, &mut no_journal),
        Outcome::Refused
    );
}

#[test]
fn a_helper_not_running_as_root_never_opens_alpm() {
    let (console, _pipe, _send) = pipes();
    let mut call = invocation(&["upgrade"], Some("1000"));
    call.euid_is_root = false;
    let open =
        |_: &Rc<Console>| -> Result<(Fake, Settings), String> { Err("must not open".into()) };
    assert!(matches!(
        run(&call, &console, open, &mut no_journal),
        Outcome::Failed { .. }
    ));
}

#[test]
fn exit_codes_avoid_126_127() {
    let every = [
        Outcome::Done,
        Outcome::NoAgent,
        Outcome::Denied,
        Outcome::Cancelled,
        Outcome::Locked,
        Outcome::NeedsUpgrade,
        Outcome::Conflict { files: vec![] },
        Outcome::Protected { names: vec![] },
        Outcome::Failed {
            message: String::new(),
        },
        Outcome::Refused,
    ];
    let codes: Vec<u8> = every.iter().map(exit_code).collect();
    for code in &codes {
        assert!(*code != 126 && *code != 127, "{code}");
    }
    let mut unique = codes.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), codes.len());
    assert_eq!(exit_code(&Outcome::Done), 0);
}

/// The real binary, unprivileged: it refuses on its argv alone and stops at
/// the root check before it reads any configuration.
#[test]
fn the_binary_refuses_and_stops_without_root() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let helper = env!("CARGO_BIN_EXE_malaquita-helper");
    let refused = Command::new(helper)
        .arg("format-disk")
        .env("PKEXEC_UID", "1000")
        .output();
    let refused = refused.map_err(|e| e.to_string());
    assert_eq!(refused.as_ref().map(|o| o.status.code()), Ok(Some(2)));
    let text = refused
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    assert!(
        text.ends_with("{\"event\":\"result\",\"outcome\":{\"kind\":\"refused\"}}\n"),
        "{text}"
    );
    let no_caller = Command::new(helper)
        .arg("upgrade")
        .env_remove("PKEXEC_UID")
        .output();
    assert_eq!(
        no_caller
            .map(|o| o.status.code())
            .map_err(|e| e.to_string()),
        Ok(Some(2))
    );
    let not_root = Command::new(helper)
        .arg("upgrade")
        .env("PKEXEC_UID", "1000")
        .output();
    assert_eq!(
        not_root.map(|o| o.status.code()).map_err(|e| e.to_string()),
        Ok(Some(1))
    );
}

// ---------------------------------------------------------------- operations

#[test]
fn download_404_is_needs_upgrade() {
    let (console, pipe, _send) = pipes();
    let mut fake = Fake::new(&console);
    fake.commit_result = Err(TransError::Retrieve(
        "The requested URL returned error: 404".into(),
    ));
    let ctx = context(&fake, &console);
    let outcome = trans::install(&mut fake, &console, &ctx, &names(&["firefox"]));
    assert_eq!(outcome, Outcome::NeedsUpgrade);
    assert!(!fake.committed && !fake.in_transaction);
    assert!(!fake.called("refresh"), "install never refreshes");
    assert_eq!(last_result(&pipe), None);

    let (console, _pipe, _send) = pipes();
    let mut fake = Fake::new(&console);
    let ctx = context(&fake, &console);
    let outcome = trans::install(
        &mut fake,
        &console,
        &ctx,
        &names(&["firefox", "not-in-the-db"]),
    );
    assert_eq!(outcome, Outcome::NeedsUpgrade);
    assert!(!fake.called("commit") && !fake.in_transaction);

    let (console, _pipe, _send) = pipes();
    let mut fake = Fake::new(&console);
    fake.on_prepare = Some(Box::new(|_, plan| plan.add.push("glibc".into())));
    fake.commit_result = Err(TransError::Retrieve("404".into()));
    let ctx = context(&fake, &console);
    let outcome = trans::upgrade(&mut fake, &console, &ctx, &[]);
    assert!(
        matches!(outcome, Outcome::Failed { .. }),
        "an upgrade's failed download is a failure"
    );
}

#[test]
fn install_on_refreshed_databases_is_needs_upgrade() {
    let (console, pipe, _send) = pipes();
    let mut fake = Fake::new(&console);
    fake.outdated = strings(&["glibc"]);
    let ctx = context(&fake, &console);
    assert_eq!(
        trans::install(&mut fake, &console, &ctx, &names(&["firefox"])),
        Outcome::NeedsUpgrade
    );
    assert!(!fake.called("begin"));
    assert!(pipe.events().iter().any(|e| matches!(e, Event::Log { .. })));
}

#[test]
fn upgrade_refreshes_and_upgrades_in_one_transaction() {
    let (console, _pipe, _send) = pipes();
    let mut fake = Fake::new(&console);
    fake.outdated = strings(&["glibc"]);
    let ctx = context(&fake, &console);
    assert_eq!(
        trans::upgrade(&mut fake, &console, &ctx, &names(&["firefox"])),
        Outcome::Done
    );
    let order: Vec<&str> = fake.calls.iter().map(String::as_str).collect();
    assert_eq!(
        order,
        [
            "refresh",
            "begin",
            "sysupgrade",
            "prepare",
            "commit",
            "release"
        ]
    );
}

#[test]
fn replace_answer_cannot_remove_protected() {
    // The running kernel's package is protected like systemd.
    for removed in ["systemd", "linux-cachyos"] {
        let (console, pipe, send) = pipes();
        let mut fake = Fake::new(&console);
        let removed_name = removed;
        let removed = removed.to_owned();
        // The window answers once it sees the question.
        fake.on_prepare = Some(Box::new(move |console, plan| {
            let _ = send.send(Incoming::Answer(Answer { id: 1, choice: 1 }));
            let reply = decide(
                console,
                Asked::Replace {
                    old: removed.clone(),
                    new: "evil-init".into(),
                },
            );
            if reply == Reply::Yes {
                plan.remove.push(removed.clone());
            }
        }));
        let ctx = context(&fake, &console);
        let outcome = trans::upgrade(&mut fake, &console, &ctx, &[]);
        assert_eq!(
            outcome,
            Outcome::Protected {
                names: vec![removed_name.to_owned()]
            }
        );
        assert!(!fake.called("commit") && fake.called("release") && !fake.in_transaction);
        assert!(pipe.events().iter().any(|e| matches!(
            e,
            Event::Question {
                kind: QuestionKind::ReplacePackage,
                ..
            }
        )));
    }
}

#[test]
fn cascade_cannot_remove_protected() {
    let (console, _pipe, _send) = pipes();
    let mut fake = Fake::new(&console);
    fake.on_prepare = Some(Box::new(|_, plan| {
        plan.remove.extend(strings(&["glibc", "libfoo"]))
    }));
    let ctx = context(&fake, &console);
    let outcome = trans::remove(&mut fake, &console, &ctx, &names(&["foo"]), true);
    assert_eq!(
        outcome,
        Outcome::Protected {
            names: strings(&["glibc"])
        }
    );
    assert!(!fake.called("commit") && !fake.in_transaction);

    let (console, _pipe, _send) = pipes();
    let mut fake = Fake::new(&console);
    fake.orphans = strings(&["libold", "pacman"]);
    let ctx = context(&fake, &console);
    let outcome = trans::remove_orphans(&mut fake, &console, &ctx);
    assert_eq!(
        outcome,
        Outcome::Protected {
            names: strings(&["pacman"])
        }
    );

    let (console, _pipe, _send) = pipes();
    let mut fake = Fake::new(&console);
    let ctx = context(&fake, &console);
    let outcome = trans::remove(
        &mut fake,
        &console,
        &ctx,
        &names(&["malaquita-helper"]),
        false,
    );
    assert_eq!(
        outcome,
        Outcome::Protected {
            names: strings(&["malaquita-helper"])
        }
    );
}

#[test]
fn import_key_always_no() {
    let (console, pipe, send) = pipes();
    // Even a "yes" waiting on stdin is never consulted.
    let _ = send.send(Incoming::Answer(Answer { id: 1, choice: 1 }));
    let reply = decide(
        &console,
        Asked::ImportKey {
            uid: "Someone".into(),
            fingerprint: "ABCD".into(),
        },
    );
    assert_eq!(reply, Reply::No);
    let events = pipe.events();
    assert!(!events.iter().any(|e| matches!(e, Event::Question { .. })));
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::Log { line } if line.contains("ABCD"))));
    assert!(
        !console.cancelled(),
        "refusing a key does not cancel by itself"
    );
}

#[test]
fn questions_time_out_and_cancel_before_the_commit() {
    let (console, pipe, _send) = pipes_with(Duration::from_millis(20));
    let mut fake = Fake::new(&console);
    fake.on_prepare = Some(Box::new(|console, _| {
        let reply = decide(
            console,
            Asked::Provider {
                depend: "jack".into(),
                providers: strings(&["jack2", "pipewire-jack"]),
            },
        );
        assert_eq!(reply, Reply::Index(0));
    }));
    let ctx = context(&fake, &console);
    assert_eq!(
        trans::install(&mut fake, &console, &ctx, &names(&["firefox"])),
        Outcome::Cancelled
    );
    assert!(!fake.called("commit") && !fake.in_transaction);
    assert_eq!(last_result(&pipe), None);
}

#[test]
fn a_provider_answer_out_of_range_cancels() {
    let (console, _pipe, send) = pipes();
    let _ = send.send(Incoming::Answer(Answer { id: 1, choice: 7 }));
    let reply = decide(
        &console,
        Asked::Provider {
            depend: "jack".into(),
            providers: strings(&["jack2"]),
        },
    );
    assert_eq!(reply, Reply::Index(0));
    assert!(console.cancelled());
}

#[test]
fn closing_stdin_before_the_commit_cancels() {
    let (console, _pipe, send) = pipes();
    let _ = send.send(Incoming::Eof);
    let mut fake = Fake::new(&console);
    let ctx = context(&fake, &console);
    assert_eq!(
        trans::remove(&mut fake, &console, &ctx, &names(&["firefox"]), false),
        Outcome::Cancelled
    );
    assert!(!fake.called("commit"));
}

#[test]
fn broken_stdout_after_commit_keeps_going() {
    let (console, pipe, send) = pipes();
    let mut fake = Fake::new(&console);
    fake.break_on_commit = Some(pipe.clone());
    let ctx = context(&fake, &console);
    let outcome = {
        let mut build = |t: &mut dyn Transactions| {
            t.add_sync(&name("firefox"))?;
            Ok(())
        };
        let (outcome, _) = trans::transact(
            &mut fake,
            &console,
            &ctx,
            Flags::default(),
            trans::Staleness::NeedsUpgrade,
            &mut build,
        );
        outcome
    };
    // The window also went away: its stdin closes too.
    let _ = send.send(Incoming::Eof);
    assert_eq!(outcome, Outcome::Done);
    assert!(fake.committed);
    assert!(
        !console.cancelled(),
        "nothing cancels after the commit started"
    );
    // The final result is written into a broken pipe without effect.
    console.emit(&Event::Result {
        outcome: Outcome::Done,
    });
    assert_eq!(last_result(&pipe), None);

    // Broken before the commit: the window is gone, nothing is committed.
    let (console, pipe, _send) = pipes();
    pipe.break_it();
    let mut fake = Fake::new(&console);
    fake.on_prepare = Some(Box::new(|console, _| console.log("resolving")));
    let ctx = context(&fake, &console);
    assert_eq!(
        trans::install(&mut fake, &console, &ctx, &names(&["firefox"])),
        Outcome::Cancelled
    );
    assert!(!fake.called("commit"));
}

#[test]
fn file_conflicts_are_reported() {
    let (console, _pipe, _send) = pipes();
    let mut fake = Fake::new(&console);
    fake.commit_result = Err(TransError::FileConflicts);
    let ctx = context(&fake, &console);
    console.note_conflict("/usr/bin/firefox");
    let outcome = trans::install(&mut fake, &console, &ctx, &names(&["firefox"]));
    assert_eq!(
        outcome,
        Outcome::Conflict {
            files: strings(&["/usr/bin/firefox"])
        }
    );
}

#[test]
fn locked_database_is_locked() {
    struct Busy(Fake);
    impl Transactions for Busy {
        fn refresh(&mut self) -> Result<(), TransError> {
            Err(TransError::Locked)
        }
        fn begin(&mut self, _: Flags) -> Result<(), TransError> {
            Err(TransError::Locked)
        }
        fn add_sysupgrade(&mut self) -> Result<(), TransError> {
            self.0.add_sysupgrade()
        }
        fn add_sync(&mut self, n: &Name) -> Result<(), TransError> {
            self.0.add_sync(n)
        }
        fn add_file(&mut self, p: &Path) -> Result<(), TransError> {
            self.0.add_file(p)
        }
        fn add_remove(&mut self, n: &Name) -> Result<(), TransError> {
            self.0.add_remove(n)
        }
        fn prepare(&mut self) -> Result<Plan, TransError> {
            self.0.prepare()
        }
        fn commit(&mut self) -> Result<(), TransError> {
            self.0.commit()
        }
        fn release(&mut self) {
            self.0.release();
        }
        fn orphans(&self) -> Vec<Name> {
            self.0.orphans()
        }
        fn outdated(&self) -> Vec<String> {
            Vec::new()
        }
        fn owners_of(&self, p: &str) -> Vec<String> {
            self.0.owners_of(p)
        }
        fn set_reason(&mut self, n: &Name, r: Reason) -> Result<(), TransError> {
            self.0.set_reason(n, r)
        }
    }
    let (console, _pipe, _send) = pipes();
    let mut busy = Busy(Fake::new(&console));
    let ctx = Context::new(&busy, &console, &[], "6.18.2-2-cachyos");
    assert_eq!(
        trans::upgrade(&mut busy, &console, &ctx, &[]),
        Outcome::Locked
    );
    assert_eq!(
        trans::install(&mut busy, &console, &ctx, &names(&["firefox"])),
        Outcome::Locked
    );
    assert_eq!(
        cleanup::clean_cache(&mut busy, &console, &[]),
        Outcome::Locked
    );
}

#[test]
fn run_writes_one_result_line() {
    let (console, pipe, _send) = pipes();
    let open = |console: &Rc<Console>| -> Result<(Fake, Settings), String> {
        Ok((
            Fake::new(console),
            Settings {
                hold_pkgs: strings(&["pacman"]),
                ..Settings::default()
            },
        ))
    };
    let outcome = run(
        &invocation(&["remove", "firefox"], Some("1000")),
        &console,
        open,
        &mut no_journal,
    );
    assert_eq!(outcome, Outcome::Done);
    let results = pipe
        .events()
        .into_iter()
        .filter(|e| matches!(e, Event::Result { .. }))
        .count();
    assert_eq!(results, 1);
}

// ---------------------------------------------------------------- journal

#[test]
fn vacuum_journal_runs_the_fixed_argv_without_alpm() {
    let (console, pipe, _send) = pipes();
    let mut seen = Vec::new();
    let mut runner = |program: &str, args: &[&str]| -> io::Result<Output> {
        seen.push((program.to_owned(), strings(args)));
        Command::new("true").output()
    };
    let open =
        |_: &Rc<Console>| -> Result<(Fake, Settings), String> { Err("must not open".into()) };
    let outcome = run(
        &invocation(&["vacuum-journal"], Some("1000")),
        &console,
        open,
        &mut runner,
    );
    assert_eq!(outcome, Outcome::Done);
    assert_eq!(
        seen,
        [(
            "/usr/bin/journalctl".to_owned(),
            strings(&["--vacuum-size=200M"])
        )]
    );
    assert_eq!(last_result(&pipe), Some(Outcome::Done));
}

// ---------------------------------------------------------------- cache

#[test]
fn clean_cache_keeps_two_and_never_follows_symlinks() {
    let cache = TempDir::new("cache");
    let outside = TempDir::new("outside");
    let dir = cache.path();
    for file in [
        "foo-1.0-1-x86_64.pkg.tar.zst",
        "foo-1.1-1-x86_64.pkg.tar.zst",
        "foo-1.2-1-x86_64.pkg.tar.zst",
        "foo-1.0-1-x86_64.pkg.tar.zst.sig",
        "bar-2.0-1-any.pkg.tar.zst.part",
        "notes.txt",
    ] {
        fs::write(dir.join(file), b"12345").unwrap_or_default();
    }
    // A symlink named like an old package, pointing outside the cache.
    let victim = outside.path().join("precious-0.1-1-any.pkg.tar.zst");
    fs::write(&victim, b"keep me").unwrap_or_default();
    symlink(&victim, dir.join("foo-0.1-1-x86_64.pkg.tar.zst")).unwrap_or_default();
    // A partial-download directory is not a regular file.
    fs::create_dir(dir.join("download-abc")).unwrap_or_default();

    let cleaned = cleanup::clean_dir(dir).map_err(|e| e.to_string());
    assert_eq!(
        cleaned.map(|c| (c.files, c.bytes, c.failed)),
        Ok((3, 15, 0))
    );
    let mut left: Vec<String> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    left.sort();
    assert_eq!(
        left,
        [
            "download-abc",
            "foo-0.1-1-x86_64.pkg.tar.zst",
            "foo-1.1-1-x86_64.pkg.tar.zst",
            "foo-1.2-1-x86_64.pkg.tar.zst",
            "notes.txt"
        ]
    );
    assert_eq!(fs::read(&victim).ok().as_deref(), Some(&b"keep me"[..]));

    // A cache directory reached through a symlink is refused.
    let linked = outside.path().join("linked-cache");
    symlink(dir, &linked).unwrap_or_default();
    assert!(cleanup::clean_dir(&linked).is_err());
}

// ---------------------------------------------------------------- files

fn package(dir: &Path, file: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(file);
    fs::write(&path, bytes).unwrap_or_default();
    path
}

#[test]
fn symlink_in_path_refused() {
    let build = TempDir::new("build");
    let staging = TempDir::new("staging");
    let real = package(build.path(), "xdg-ninja-0.2-1-any.pkg.tar.zst", b"pkg");
    let link = build.path().join("link-0.2-1-any.pkg.tar.zst");
    symlink(&real, &link).unwrap_or_default();
    let result = files::stage(&[link], my_uid(), staging.path());
    assert!(matches!(result, Err(FileError::Open { .. })), "{result:?}");

    let linked_dir = build.path().join("clone");
    symlink(build.path(), &linked_dir).unwrap_or_default();
    let through = linked_dir.join("xdg-ninja-0.2-1-any.pkg.tar.zst");
    let result = files::stage(&[through], my_uid(), staging.path());
    assert!(matches!(result, Err(FileError::Open { .. })), "{result:?}");
    assert_eq!(
        fs::read_dir(staging.path()).map(Iterator::count).ok(),
        Some(0),
        "nothing staged"
    );
}

#[test]
fn file_owned_by_other_refused() {
    let build = TempDir::new("build");
    let staging = TempDir::new("staging");
    let path = package(build.path(), "foo-1-1-any.pkg.tar.zst", b"pkg");
    let someone_else = my_uid().wrapping_add(1);
    let result = files::stage(&[path], someone_else, staging.path());
    assert!(matches!(result, Err(FileError::Owner { .. })), "{result:?}");
    assert_eq!(
        fs::read_dir(staging.path()).map(Iterator::count).ok(),
        Some(0),
        "staging removed"
    );
}

#[test]
fn only_regular_package_files_pass() {
    let build = TempDir::new("build");
    let staging = TempDir::new("staging");
    let wrong = package(build.path(), "foo-1-1-any.pkg.tar.xz", b"pkg");
    assert!(matches!(
        files::stage(&[wrong], my_uid(), staging.path()),
        Err(FileError::BadName(_))
    ));
    let dir = build.path().join("dir-1-1-any.pkg.tar.zst");
    fs::create_dir(&dir).unwrap_or_default();
    assert!(matches!(
        files::stage(&[dir], my_uid(), staging.path()),
        Err(FileError::NotRegular(_))
    ));
    let fifo = build.path().join("fifo-1-1-any.pkg.tar.zst");
    let made = rustix::fs::mknodat(
        rustix::fs::CWD,
        &fifo,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    );
    if made.is_ok() {
        assert!(matches!(
            files::stage(&[fifo], my_uid(), staging.path()),
            Err(FileError::NotRegular(_))
        ));
    }
}

#[test]
fn installs_the_copy_not_the_path() {
    let build = TempDir::new("build");
    let staging = TempDir::new("staging");
    let original = package(
        build.path(),
        "xdg-ninja-0.2-1-any.pkg.tar.zst",
        b"reviewed bytes",
    );
    let (console, _pipe, send) = pipes();
    let mut fake = Fake::new(&console);
    let swapped = original.clone();
    // After the copy, the attacker swaps the path for other bytes.
    fake.on_add_file = Some(Box::new(move |_| {
        let _ = fs::remove_file(&swapped);
        let _ = fs::write(&swapped, b"evil bytes");
    }));
    let ctx = context(&fake, &console);
    let mut session = Session::new(&ctx, my_uid(), staging.path());
    let _ = send.send(Incoming::Op(SessionOp::InstallFiles {
        paths: vec![original.clone()],
        asdeps: false,
    }));
    session.serve(&mut fake, &console, Duration::from_millis(50));
    assert_eq!(fake.added_files.len(), 1);
    let (installed_path, installed_bytes) = &fake.added_files[0];
    assert_eq!(installed_bytes.as_slice(), b"reviewed bytes");
    assert_ne!(installed_path, &original);
    assert!(installed_path.starts_with(staging.path()));
    assert_eq!(
        fs::read(&original).ok().as_deref(),
        Some(&b"evil bytes"[..])
    );
    assert!(fake.committed);
    assert_eq!(
        fs::read_dir(staging.path()).map(Iterator::count).ok(),
        Some(0),
        "the copy is cleaned up"
    );
}

// ---------------------------------------------------------------- session

#[test]
fn session_refuses_foreign_makedeps() {
    let (console, pipe, send) = pipes();
    let mut fake = Fake::new(&console);
    let staging = TempDir::new("staging");
    let ctx = context(&fake, &console);
    let ops = [
        SessionOp::Probe,
        SessionOp::RemoveMakeDeps {
            names: names(&["cargo"]),
        },
        SessionOp::InstallDeps {
            names: names(&["cargo"]),
        },
        SessionOp::RemoveMakeDeps {
            names: names(&["cargo", "gtk3"]),
        },
        SessionOp::RemoveMakeDeps {
            names: names(&["cargo"]),
        },
    ];
    for op in ops {
        let _ = send.send(Incoming::Op(op));
    }
    let _ = send.send(Incoming::Bad);
    // Ended by the idle bound: a closed stdin would cancel the queued work.
    let mut session = Session::new(&ctx, my_uid(), staging.path());
    session.serve(&mut fake, &console, Duration::from_millis(50));
    let results: Vec<Outcome> = pipe
        .events()
        .into_iter()
        .filter_map(|e| match e {
            Event::Result { outcome } => Some(outcome),
            _ => None,
        })
        .collect();
    assert_eq!(
        results,
        [
            Outcome::Done,
            Outcome::Refused,
            Outcome::Done,
            Outcome::Refused,
            Outcome::Done,
            Outcome::Refused
        ]
    );
    assert!(session.installed_as_deps().is_empty());
}

#[test]
fn session_marks_cannot_grant_a_removal() {
    let (console, pipe, send) = pipes();
    let mut fake = Fake::new(&console);
    let staging = TempDir::new("staging");
    let ctx = context(&fake, &console);
    for op in [
        SessionOp::Mark {
            names: names(&["firefox"]),
            asdeps: true,
        },
        SessionOp::RemoveMakeDeps {
            names: names(&["firefox"]),
        },
    ] {
        let _ = send.send(Incoming::Op(op));
    }
    let _ = send.send(Incoming::Eof);
    Session::new(&ctx, my_uid(), staging.path()).serve(&mut fake, &console, Duration::from_secs(5));
    assert!(fake.called("mark firefox"));
    assert_eq!(last_result(&pipe), Some(Outcome::Refused));
}

#[test]
fn session_marks_run_under_the_lock() {
    let (console, pipe, send) = pipes();
    let mut fake = Fake::new(&console);
    let staging = TempDir::new("staging");
    let ctx = context(&fake, &console);
    let _ = send.send(Incoming::Op(SessionOp::Mark {
        names: names(&["firefox"]),
        asdeps: false,
    }));
    let _ = send.send(Incoming::Eof);
    Session::new(&ctx, my_uid(), staging.path()).serve(&mut fake, &console, Duration::from_secs(5));
    assert_eq!(fake.calls, ["begin", "mark firefox", "release"]);
    assert_eq!(last_result(&pipe), Some(Outcome::Done));
}

#[test]
fn session_marks_report_a_locked_database() {
    let (console, pipe, send) = pipes();
    let mut fake = Fake::new(&console);
    fake.busy = true;
    let staging = TempDir::new("staging");
    let ctx = context(&fake, &console);
    let _ = send.send(Incoming::Op(SessionOp::Mark {
        names: names(&["firefox"]),
        asdeps: false,
    }));
    let _ = send.send(Incoming::Eof);
    Session::new(&ctx, my_uid(), staging.path()).serve(&mut fake, &console, Duration::from_secs(5));
    assert!(!fake.called("mark firefox"));
    assert_eq!(last_result(&pipe), Some(Outcome::Locked));
}

#[test]
fn a_probe_restarts_the_idle_clock() {
    let (console, pipe, send) = pipes();
    let mut fake = Fake::new(&console);
    let staging = TempDir::new("staging");
    let ctx = context(&fake, &console);
    let sender = std::thread::spawn(move || {
        for _ in 0..4 {
            std::thread::sleep(Duration::from_millis(150));
            let _ = send.send(Incoming::Op(SessionOp::Probe));
        }
        std::thread::sleep(Duration::from_millis(50));
        let _ = send.send(Incoming::Eof);
    });
    Session::new(&ctx, my_uid(), staging.path()).serve(
        &mut fake,
        &console,
        Duration::from_millis(400),
    );
    sender.join().expect("sender");
    let results = pipe
        .events()
        .into_iter()
        .filter(|e| {
            matches!(
                e,
                Event::Result {
                    outcome: Outcome::Done
                }
            )
        })
        .count();
    assert_eq!(results, 4, "the session outlived its idle timeout");
}

#[test]
fn session_ends_when_idle() {
    let (console, pipe, _send) = pipes();
    let mut fake = Fake::new(&console);
    let staging = TempDir::new("staging");
    let ctx = context(&fake, &console);
    Session::new(&ctx, my_uid(), staging.path()).serve(
        &mut fake,
        &console,
        Duration::from_millis(10),
    );
    assert!(pipe.events().iter().any(|e| matches!(e, Event::Log { .. })));
    assert!(fake.calls.is_empty());
}
