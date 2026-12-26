//! Tests of the portal access request model: app ids, the trusted name,
//! kinds, choices, replies and the gate.

use super::*;
use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::time::{Duration, Instant};

fn id(text: &str) -> AppId {
    match AppId::parse(text) {
        Ok(Some(id)) => id,
        other => panic!("{text} should be a valid app id, got {other:?}"),
    }
}

fn es() -> Locale {
    Locale::parse("es_ES.UTF-8").expect("a locale")
}

/// Serves fixed contents as trusted and records every path asked.
struct FakeFiles {
    served: Vec<(PathBuf, String)>,
    asked: RefCell<Vec<PathBuf>>,
}

impl FakeFiles {
    fn new(served: &[(&str, &str)]) -> Self {
        Self {
            served: served
                .iter()
                .map(|(path, body)| (PathBuf::from(path), (*body).to_owned()))
                .collect(),
            asked: RefCell::new(Vec::new()),
        }
    }
}

impl TrustedFiles for FakeFiles {
    fn read_trusted(&self, path: &Path) -> Option<String> {
        self.asked.borrow_mut().push(path.to_path_buf());
        self.served
            .iter()
            .find(|(own, _)| own == path)
            .map(|(_, body)| body.clone())
    }
}

/// A directory under the system temp dir, removed when dropped.
struct TempTree(PathBuf);

impl TempTree {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("celestina-access-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp dir");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
        Self(path)
    }

    fn file(&self, relative: &str, body: &str) -> PathBuf {
        let path = self.0.join(relative);
        fs::write(&path, body).expect("write");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("chmod");
        path
    }

    fn uid(&self) -> u32 {
        fs::metadata(&self.0).expect("metadata").uid()
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const FIREFOX: &str = "[Desktop Entry]\nType=Application\nName=Firefox\nName[es]=Firefox\n";

#[test]
fn app_ids() {
    assert_eq!(AppId::parse(""), Ok(None));
    for good in [
        "org.calisto.Spike",
        "org.mozilla.firefox",
        "io.github.a_b.C-d",
        "firefox",
        "1password",
        "org.1x",
    ] {
        assert_eq!(id(good).as_str(), good);
    }
    let long = format!("org.{}", "a".repeat(252));
    assert_eq!(long.len(), 256);
    for bad in [
        ".org.x",
        "org..x",
        "org.x.",
        "org.x/y",
        "org x",
        "..",
        long.as_str(),
    ] {
        assert_eq!(AppId::parse(bad), Err(Refusal::BadAppId), "{bad}");
    }
}

#[test]
fn a_root_owned_desktop_file_gives_its_name() {
    let files = FakeFiles::new(&[(
        "/usr/share/applications/org.mozilla.firefox.desktop",
        FIREFOX,
    )]);
    let identity = identity(Some(id("org.mozilla.firefox")), &files, &es());
    assert_eq!(
        identity,
        Identity::Verified {
            name: "Firefox".to_owned(),
            app_id: id("org.mozilla.firefox"),
        }
    );
}

#[test]
fn the_localized_name_is_sanitised_and_preferred() {
    let body = "[Desktop Entry]\nName=Files\nName[es]=Localized\u{202e}\u{200b}\n";
    let files = FakeFiles::new(&[(
        "/var/lib/flatpak/exports/share/applications/org.x.Files.desktop",
        body,
    )]);
    match identity(Some(id("org.x.Files")), &files, &es()) {
        Identity::Verified { name, .. } => assert_eq!(name, "Localized"),
        other => panic!("expected a verified name, got {other:?}"),
    }
}

#[test]
fn no_id_is_the_host_and_no_file_is_unverified() {
    let files = FakeFiles::new(&[]);
    assert_eq!(identity(None, &files, &es()), Identity::Host);
    assert_eq!(
        identity(Some(id("org.x.Y")), &files, &es()),
        Identity::Unverified(id("org.x.Y"))
    );
    let blank = FakeFiles::new(&[(
        "/usr/share/applications/org.x.Y.desktop",
        "[Desktop Entry]\nName=\u{200b}\n",
    )]);
    assert_eq!(
        identity(Some(id("org.x.Y")), &blank, &es()),
        Identity::Unverified(id("org.x.Y"))
    );
}

#[test]
fn a_user_owned_desktop_file_gives_no_name() {
    let tree = TempTree::new("user-owned");
    let path = tree.file("org.x.Y.desktop", FIREFOX);
    assert_ne!(tree.uid(), 0, "the test must not run as root");
    assert_eq!(SystemFiles.read_trusted(&path), None);
    // The same tree passes when its own owner is the one trusted: only the
    // owner refuses it.
    assert_eq!(
        read_checked(&path, tree.uid(), &tree.0).as_deref(),
        Some(FIREFOX)
    );
}

#[test]
fn a_symlink_into_home_gives_no_name() {
    let tree = TempTree::new("symlink");
    let outside = TempTree::new("symlink-outside");
    let target = outside.file("org.x.Y.desktop", FIREFOX);
    let link = tree.0.join("org.x.Y.desktop");
    symlink(&target, &link).expect("symlink");
    assert_eq!(SystemFiles.read_trusted(&link), None);
    assert_eq!(read_checked(&link, tree.uid(), &tree.0), None);
}

#[test]
fn a_group_writable_directory_gives_no_name() {
    let tree = TempTree::new("group-writable");
    let sub = tree.0.join("applications");
    fs::create_dir(&sub).expect("mkdir");
    fs::set_permissions(&sub, fs::Permissions::from_mode(0o775)).expect("chmod");
    let path = tree.file("applications/org.x.Y.desktop", FIREFOX);
    assert_eq!(SystemFiles.read_trusted(&path), None);
    assert_eq!(read_checked(&path, tree.uid(), &tree.0), None);
    fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).expect("chmod");
    assert!(read_checked(&path, tree.uid(), &tree.0).is_some());
}

#[test]
fn a_group_writable_or_oversized_file_gives_no_name() {
    let tree = TempTree::new("file-checks");
    let path = tree.file("org.x.Y.desktop", FIREFOX);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o664)).expect("chmod");
    assert_eq!(read_checked(&path, tree.uid(), &tree.0), None);
    let big = tree.file(
        "org.x.Big.desktop",
        &"x".repeat(usize::try_from(MAX_DESKTOP_BYTES).unwrap_or(usize::MAX) + 1),
    );
    assert_eq!(read_checked(&big, tree.uid(), &tree.0), None);
    let dir = tree.0.join("org.x.Dir.desktop");
    fs::create_dir(&dir).expect("mkdir");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).expect("chmod");
    assert_eq!(read_checked(&dir, tree.uid(), &tree.0), None);
}

#[test]
fn xdg_data_home_is_never_read() {
    let files = FakeFiles::new(&[]);
    let _ = identity(Some(id("org.x.Y")), &files, &es());
    let allowed: Vec<PathBuf> = TRUSTED_DIRS
        .iter()
        .map(|dir| Path::new(dir).join("org.x.Y.desktop"))
        .collect();
    let asked = files.asked.borrow();
    assert!(!asked.is_empty());
    for path in asked.iter() {
        assert!(allowed.contains(path), "asked {}", path.display());
    }
}

#[test]
fn kinds() {
    assert_eq!(
        kind(Some("camera-web-symbolic"), "t", "s", "b"),
        Kind::Camera
    );
    assert_eq!(
        kind(Some("applets-screenshooter-symbolic"), "t", "s", "x"),
        Kind::ScreenshotAlways
    );
    assert_eq!(
        kind(Some("applets-screenshooter-symbolic"), "t", "s", ""),
        Kind::ScreenshotOnce
    );
    assert_eq!(
        kind(Some("find-location-symbolic"), "t", "s", "b"),
        Kind::Location
    );
    assert_eq!(
        kind(
            Some("preferences-desktop-wallpaper-symbolic"),
            "t",
            "s",
            "b"
        ),
        Kind::Wallpaper
    );
    let generic = Kind::Generic {
        quote: "T — S".to_owned(),
    };
    assert_eq!(kind(None, "T", "S", "b"), generic);
    assert_eq!(kind(Some("camera"), "T", "S", "b"), generic);
    assert_eq!(
        kind(None, "T", "", "b"),
        Kind::Generic {
            quote: "T".to_owned()
        }
    );
    assert_eq!(
        kind(None, "T\u{7}\u{202e}", "S\u{0}", ""),
        Kind::Generic {
            quote: "T — S".to_owned()
        }
    );
    match kind(None, &"\u{e9}".repeat(2_000), "", "") {
        Kind::Generic { quote } => {
            assert_eq!(quote.chars().count(), 300);
            assert!(quote.ends_with('\u{2026}'));
        }
        other => panic!("expected generic, got {other:?}"),
    }
}

#[test]
fn the_title_never_carries_the_incoming_text() {
    let (title, subtitle, body) = ("TITLEXYZ", "SUBTITLEXYZ", "BODYXYZ");
    for icon in [
        "camera-web-symbolic",
        "applets-screenshooter-symbolic",
        "find-location-symbolic",
        "preferences-desktop-wallpaper-symbolic",
    ] {
        let request = Request {
            identity: Identity::Unverified(id("org.x.Y")),
            kind: kind(Some(icon), title, subtitle, body),
            modal: true,
            choices: Vec::new(),
        };
        let stored = format!("{request:?}");
        for text in ["TITLE", "SUBTITLE", "BODY"] {
            assert!(!stored.contains(text), "{icon}: {stored}");
        }
    }
}

fn raw(
    id: &str,
    options: &[(&str, &str)],
    initial: &str,
) -> (String, String, Vec<(String, String)>, String) {
    (
        id.to_owned(),
        format!("label {id}"),
        options
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect(),
        initial.to_owned(),
    )
}

#[test]
fn oversized_or_malformed_choices_are_refused() {
    let five: Vec<_> = (0..5).map(|n| raw(&format!("c{n}"), &[], "")).collect();
    assert_eq!(choices(&five), Err(Refusal::BadChoices));
    let nine: Vec<(String, String)> = (0..9).map(|n| (format!("o{n}"), format!("O{n}"))).collect();
    let mut many = raw("c", &[], "");
    many.2 = nine;
    assert_eq!(choices(&[many]), Err(Refusal::BadChoices));
    assert_eq!(
        choices(&[raw(&"i".repeat(65), &[], "")]),
        Err(Refusal::BadChoices)
    );
    assert_eq!(
        choices(&[raw("c", &[(&"o".repeat(65), "O")], "")]),
        Err(Refusal::BadChoices)
    );

    let picked = choices(&[raw("quality", &[("hd", "HD"), ("sd", "SD")], "nope")]);
    match picked.as_deref() {
        Ok(
            [Choice::Pick {
                id,
                options,
                selected,
                ..
            }],
        ) => {
            assert_eq!(id, "quality");
            assert_eq!(options.len(), 2);
            assert_eq!(*selected, 0);
        }
        other => panic!("expected one pick, got {other:?}"),
    }
    let known = choices(&[raw("quality", &[("hd", "HD"), ("sd", "SD")], "sd")]);
    assert!(matches!(
        known.as_deref(),
        Ok([Choice::Pick { selected: 1, .. }])
    ));

    let toggle = choices(&[raw("remember", &[], "true")]);
    assert_eq!(
        toggle,
        Ok(vec![Choice::Toggle {
            id: "remember".to_owned(),
            label: "label remember".to_owned(),
            on: true,
        }])
    );
    assert!(matches!(
        choices(&[raw("remember", &[], "yes")]).as_deref(),
        Ok([Choice::Toggle { on: false, .. }])
    ));
}

#[test]
fn choice_labels_are_sanitised() {
    let mut entry = raw("c", &[("o", &"\u{fc}".repeat(300))], "o");
    entry.1 = "Re\u{202e}member\n".to_owned();
    match choices(&[entry]).as_deref() {
        Ok([Choice::Pick { label, options, .. }]) => {
            assert_eq!(label, "Remember");
            assert_eq!(options[0].1.chars().count(), 64);
        }
        other => panic!("expected a pick, got {other:?}"),
    }
}

#[test]
fn only_a_person_answers_with_a_response_code() {
    let granted_choices = vec![
        Choice::Toggle {
            id: "remember".to_owned(),
            label: "R".to_owned(),
            on: true,
        },
        Choice::Pick {
            id: "quality".to_owned(),
            label: "Q".to_owned(),
            options: vec![
                ("hd".to_owned(), "HD".to_owned()),
                ("sd".to_owned(), "SD".to_owned()),
            ],
            selected: 1,
        },
    ];
    assert_eq!(
        reply(Ending::Granted, &granted_choices),
        Reply::Response {
            code: 0,
            choices: Some(vec![
                ("remember".to_owned(), "true".to_owned()),
                ("quality".to_owned(), "sd".to_owned()),
            ]),
        }
    );
    assert_eq!(
        reply(Ending::Granted, &[]),
        Reply::Response {
            code: 0,
            choices: None
        }
    );
    assert_eq!(
        reply(Ending::Denied, &granted_choices),
        Reply::Response {
            code: 1,
            choices: None
        }
    );
    for ending in [
        Ending::Unshown,
        Ending::Idle,
        Ending::Locked,
        Ending::Closed,
        Ending::Retired,
    ] {
        assert_eq!(reply(ending, &granted_choices), Reply::Error, "{ending:?}");
    }
}

// ---- the gate ----

const GAP: Duration = Duration::from_secs(4);

#[test]
fn the_seventh_in_a_minute_is_refused() {
    let start = Instant::now();
    let mut gate = Gate::new();
    let mut now = start;
    for _ in 0..MAX_SHOWN_PER_MINUTE {
        assert_eq!(gate.admit(now), Admission::Show);
        gate.ended(Ending::Denied.outcome(), now);
        now += GAP;
    }
    assert_eq!(gate.admit(now), Admission::Refuse { notice: false });
    assert_eq!(gate.admit(start + Duration::from_secs(61)), Admission::Show);
}

#[test]
fn three_unanswered_start_a_cooldown_with_one_notice() {
    let start = Instant::now();
    let mut gate = Gate::new();
    let mut now = start;
    for ending in [Ending::Unshown, Ending::Idle, Ending::Unshown] {
        assert_eq!(gate.admit(now), Admission::Show);
        gate.ended(ending.outcome(), now);
        now += GAP;
    }
    assert_eq!(gate.admit(now), Admission::Refuse { notice: true });
    assert_eq!(gate.admit(now), Admission::Refuse { notice: false });
    let ended_at = now - GAP;
    assert_eq!(
        gate.admit(ended_at + BACKOFF_COOLDOWN - Duration::from_millis(1)),
        Admission::Refuse { notice: false }
    );
    assert_eq!(gate.admit(ended_at + BACKOFF_COOLDOWN), Admission::Show);
}

#[test]
fn an_answer_resets_the_count() {
    let mut gate = Gate::new();
    let mut now = Instant::now();
    for ending in [
        Ending::Unshown,
        Ending::Idle,
        Ending::Denied,
        Ending::Unshown,
        Ending::Idle,
    ] {
        assert_eq!(gate.admit(now), Admission::Show);
        gate.ended(ending.outcome(), now);
        now += GAP;
    }
    assert_eq!(gate.admit(now), Admission::Show);
}

#[test]
fn endings_that_are_not_the_cards_neither_count_nor_reset() {
    let mut gate = Gate::new();
    let mut now = Instant::now();
    for ending in [
        Ending::Unshown,
        Ending::Closed,
        Ending::Idle,
        Ending::Locked,
        Ending::Retired,
        Ending::Unshown,
    ] {
        assert_eq!(gate.admit(now), Admission::Show);
        gate.ended(ending.outcome(), now);
        now += GAP;
    }
    assert_eq!(gate.admit(now), Admission::Refuse { notice: true });
}

#[test]
fn no_grab_within_three_seconds() {
    let start = Instant::now();
    let mut gate = Gate::new();
    assert!(gate.may_grab(start));
    assert_eq!(gate.admit(start), Admission::Show);
    gate.ended(Ending::Denied.outcome(), start);
    let early = start + REGRAB_GAP - Duration::from_millis(1);
    assert!(!gate.may_grab(early));
    assert_eq!(gate.admit(early), Admission::Queue);
    assert_eq!(gate.next(early), Next::Later(start + REGRAB_GAP));
    assert!(gate.may_grab(start + REGRAB_GAP));
    assert_eq!(gate.next(start + REGRAB_GAP), Next::Show);
    assert_eq!(gate.next(start + REGRAB_GAP), Next::Idle);
}

#[test]
fn a_fifth_waiting_is_refused() {
    let now = Instant::now();
    let mut gate = Gate::new();
    assert_eq!(gate.admit(now), Admission::Show);
    for _ in 0..MAX_QUEUED {
        assert_eq!(gate.admit(now), Admission::Queue);
    }
    assert_eq!(gate.admit(now), Admission::Refuse { notice: false });
    gate.dropped();
    assert_eq!(gate.admit(now), Admission::Queue);
}

#[test]
fn a_held_card_waits_and_follows() {
    let now = Instant::now();
    let mut gate = Gate::new();
    assert_eq!(gate.admit(now), Admission::Show);
    gate.hold();
    assert_eq!(gate.next(now), Next::Show);
    gate.ended(Ending::Granted.outcome(), now);
    assert_eq!(gate.next(now + GAP), Next::Idle);
}

#[test]
fn waiting_requests_are_refused_once_the_cooldown_starts() {
    let mut gate = Gate::new();
    let mut now = Instant::now();
    for _ in 0..BACKOFF_ENDINGS - 1 {
        assert_eq!(gate.admit(now), Admission::Show);
        gate.ended(Ending::Idle.outcome(), now);
        now += GAP;
    }
    assert_eq!(gate.admit(now), Admission::Show);
    assert_eq!(gate.admit(now), Admission::Queue);
    assert_eq!(gate.admit(now), Admission::Queue);
    gate.ended(Ending::Idle.outcome(), now);
    assert_eq!(gate.next(now + GAP), Next::Refuse { notice: true });
    assert_eq!(gate.next(now + GAP), Next::Refuse { notice: false });
    assert_eq!(gate.next(now + GAP), Next::Idle);
}
