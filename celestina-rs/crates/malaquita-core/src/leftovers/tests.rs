//! One test per row of the design's table and per protected path, over temporary trees.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use calisto_client::footprint::{FootprintItem, Writer, WriterKind};

use super::*;

struct Tree(PathBuf);

impl Tree {
    fn new(label: &str) -> Tree {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "malaquita-leftovers-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("tree");
        Tree(path)
    }

    fn dir(&self, rel: &str) -> PathBuf {
        let path = self.0.join(rel);
        fs::create_dir_all(&path).expect("dir");
        path
    }

    fn world(&self, apps: Vec<App>) -> World {
        World {
            home: self.0.clone(),
            apps,
            packages_known: true,
            flatpaks_known: true,
            boxes: Some(BTreeSet::new()),
            commands: Vec::new(),
            desktop_dirs: Vec::new(),
            leaving: BTreeSet::new(),
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn zen() -> App {
    let mut app = App::package("zen-browser-bin", "zen-browser-bin");
    app.display = "Zen Browser".to_owned();
    app.desktops = vec![parse_desktop(
        "zen",
        "[Desktop Entry]\nName=Zen Browser\nStartupWMClass=ZenWin\nExec=/opt/zen/zen\n",
    )];
    app
}

fn seen(path: &Path, package: Option<&str>, created: bool) -> FootprintItem {
    FootprintItem {
        path: path.display().to_string(),
        writer: Writer {
            kind: WriterKind::Exe,
            id: "/nowhere/exe".to_owned(),
        },
        package: package.map(str::to_owned),
        created,
        documents: false,
        first_seen: "2026-06-07T10:00:00Z".to_owned(),
        last_seen: "2026-06-07T10:00:00Z".to_owned(),
    }
}

fn evidence<'a>(found: &'a [Found], path: &Path) -> Option<&'a Evidence> {
    found.iter().find(|f| f.path == path).map(|f| &f.evidence)
}

fn marked(found: &[Found], path: &Path) -> bool {
    found.iter().any(|f| f.path == path && f.marked)
}

#[test]
fn what_the_application_created_comes_marked() {
    let tree = Tree::new("created");
    let dir = tree.dir(".config/zen");
    let world = tree.world(vec![zen()]);
    let inventory = [seen(&dir, Some("zen-browser-bin"), true)];
    let found = removal(&world, &RealDisk, &inventory, &[zen()]);
    let row = evidence(&found, &dir).expect("listed");
    assert_eq!(row.chip(), Chip::Observed);
    assert!(marked(&found, &dir) && row.selectable());
}

#[test]
fn what_it_only_wrote_comes_unmarked() {
    let tree = Tree::new("wrote");
    let dir = tree.dir(".config/whatever");
    let world = tree.world(vec![zen()]);
    let inventory = [seen(&dir, Some("zen-browser-bin"), false)];
    let found = removal(&world, &RealDisk, &inventory, &[zen()]);
    let row = evidence(&found, &dir).expect("listed");
    assert_eq!(row.chip(), Chip::Observed);
    assert!(!marked(&found, &dir) && row.selectable());
}

#[test]
fn a_sandbox_and_an_isolated_home_come_marked() {
    let tree = Tree::new("sandbox");
    let sandbox = tree.dir(".var/app/org.x.Y");
    let own = tree.dir(".local/share/calisto/homes/org.calisto.run.audacity");
    let flatpak = App::flatpak("org.x.Y", "Y");
    let image = App::appimage("audacity", "Audacity");
    let world = tree.world(vec![flatpak.clone(), image.clone()]);
    let found = removal(&world, &RealDisk, &[], &[flatpak, image]);
    assert_eq!(evidence(&found, &sandbox), Some(&Evidence::Sandbox));
    assert_eq!(evidence(&found, &own), Some(&Evidence::Home));
    assert!(found.iter().all(|f| f.marked));
}

#[test]
fn the_exact_package_name_without_bin_or_git_comes_marked() {
    let tree = Tree::new("exact");
    let dir = tree.dir(".config/Ryujinx");
    let app = App::package("ryujinx-git", "ryujinx-git");
    let world = tree.world(vec![app.clone()]);
    let found = removal(&world, &RealDisk, &[], &[app]);
    let row = evidence(&found, &dir).expect("listed");
    assert_eq!(row.chip(), Chip::ByName);
    assert!(marked(&found, &dir));
}

#[test]
fn a_desktop_word_is_doubtful_and_unmarked() {
    let tree = Tree::new("doubtful");
    let dir = tree.dir(".config/ZenWin");
    let loose = tree.dir(".cache/zenwin");
    let world = tree.world(vec![zen()]);
    let found = removal(&world, &RealDisk, &[], &[zen()]);
    let row = evidence(&found, &dir).expect("listed");
    assert_eq!(row.chip(), Chip::Doubtful);
    assert!(!marked(&found, &dir) && row.selectable());
    assert!(matches!(
        evidence(&found, &loose),
        Some(Evidence::Similar { exact: false, .. })
    ));
}

#[test]
fn what_another_installed_app_writes_or_claims_is_shared() {
    let tree = Tree::new("shared");
    let written = tree.dir(".config/common");
    let claimed = tree.dir(".config/zen");
    let zen_cli = App::package("zen", "zen");
    let other = App::package("claude-code", "claude-code");
    let world = tree.world(vec![zen(), zen_cli, other]);
    let inventory = [
        seen(&written, Some("zen-browser-bin"), true),
        seen(&written, Some("claude-code"), false),
    ];
    let found = removal(&world, &RealDisk, &inventory, &[zen()]);
    for path in [&written, &claimed] {
        let row = evidence(&found, path).expect("listed");
        assert_eq!(row.chip(), Chip::Shared);
        assert!(!marked(&found, path) && !row.selectable());
    }
}

#[test]
fn an_unpackaged_program_still_there_shares_too() {
    let tree = Tree::new("exe");
    let dir = tree.dir(".config/common");
    let exe = tree.dir("bin-claude");
    let world = tree.world(vec![zen()]);
    let mut other = seen(&dir, None, false);
    other.writer.id = exe.display().to_string();
    let inventory = [seen(&dir, Some("zen-browser-bin"), true), other];
    let found = removal(&world, &RealDisk, &inventory, &[zen()]);
    assert_eq!(
        evidence(&found, &dir),
        Some(&Evidence::Shared("bin-claude".to_owned()))
    );
}

#[test]
fn a_split_sibling_that_stays_shares_the_folder() {
    let tree = Tree::new("base");
    let written = tree.dir(".config/common");
    let by_base = tree.dir(".config/foo");
    let world = tree.world(vec![
        App::package("foo-cli", "foo"),
        App::package("foo-docs", "foo"),
    ]);
    let inventory = [
        seen(&written, Some("foo-cli"), true),
        seen(&written, Some("foo-docs"), false),
    ];
    let one = [App::package("foo-cli", "foo")];
    let found = removal(&world, &RealDisk, &inventory, &one);
    assert_eq!(
        evidence(&found, &written).map(Evidence::chip),
        Some(Chip::Shared)
    );
    // The base name is not this package's while a sibling stays.
    assert_eq!(evidence(&found, &by_base), None);
    let both = [
        App::package("foo-cli", "foo"),
        App::package("foo-docs", "foo"),
    ];
    let found = removal(&world, &RealDisk, &inventory, &both);
    assert_eq!(
        evidence(&found, &written).map(Evidence::chip),
        Some(Chip::Observed)
    );
    assert!(marked(&found, &by_base));
}

#[test]
fn documents_are_listed_and_never_offered() {
    let tree = Tree::new("documents");
    let dir = tree.dir("Descargas");
    let world = tree.world(vec![zen()]);
    let inventory = [seen(&dir, Some("zen-browser-bin"), true)];
    let found = removal(&world, &RealDisk, &inventory, &[zen()]);
    let row = found.iter().find(|f| f.path == dir).expect("listed");
    assert_eq!(row.evidence, Evidence::Documents);
    assert!(!row.evidence.selectable() && row.bytes.is_none());
    assert_eq!(
        recheck(&tree.world(Vec::new()), &RealDisk, &[], &dir),
        Err(Refusal::Documents)
    );
}

#[test]
fn what_is_no_longer_on_disk_is_not_listed() {
    let tree = Tree::new("stale");
    let world = tree.world(vec![zen()]);
    let ghost = tree.0.join(".config/ghost");
    let inventory = [seen(&ghost, Some("zen-browser-bin"), true)];
    assert!(removal(&world, &RealDisk, &inventory, &[zen()]).is_empty());
}

#[test]
fn every_protected_path_is_refused() {
    let home = Path::new("/home/u");
    for rel in [
        "",
        ".config",
        ".local",
        ".local/share",
        ".local/state",
        ".cache",
        ".var",
        ".var/app",
        ".config/autostart",
        ".config/systemd",
        ".config/systemd/user",
        ".local/share/applications",
        ".local/bin",
        ".ssh",
        ".gnupg",
        ".pki",
        ".password-store",
        ".local/share/keyrings",
        ".local/share/Trash",
        ".config/dconf",
        ".config/gtk-3.0",
        ".gtkrc-2.0",
        ".config/fontconfig",
        ".config/mimeapps.list",
        ".config/user-dirs.dirs",
        ".config/niri",
        ".config/celestina",
        ".config/melibea",
        ".config/calisto",
        ".local/share/calisto",
        ".local/share/calisto/homes/org.calisto.run.x",
        ".local/state/calisto",
        ".config/siderita",
        ".config/malaquita",
        ".local/share/applications/org.celestina.Malaquita.desktop",
    ] {
        assert!(is_protected(home, &home.join(rel), None), "{rel}");
    }
    assert!(is_protected(home, Path::new("/etc/x"), None));
    assert!(is_protected(home, &home.join(".config/../.ssh"), None));
    assert!(!is_protected(home, &home.join(".config/zen"), None));
    let own = home.join(".local/share/calisto/homes/org.calisto.run.x");
    assert!(!is_protected(home, &own, Some("x")));
    assert!(is_protected(home, &own, Some("y")));
}

#[test]
fn a_protected_folder_is_not_listed_even_when_the_app_created_it() {
    let tree = Tree::new("never");
    let dir = tree.dir(".config/dconf");
    let world = tree.world(vec![zen()]);
    let inventory = [seen(&dir, Some("zen-browser-bin"), true)];
    assert!(removal(&world, &RealDisk, &inventory, &[zen()]).is_empty());
    assert_eq!(
        recheck(&tree.world(Vec::new()), &RealDisk, &inventory, &dir),
        Err(Refusal::Protected)
    );
}

#[test]
fn the_recheck_refuses_what_changed() {
    let tree = Tree::new("recheck");
    let dir = tree.dir(".config/zen");
    let deep = tree.dir(".config/zen/inside");
    let gone = world_without(&tree);
    assert_eq!(recheck(&gone, &RealDisk, &[], &dir), Ok(()));
    assert_eq!(
        recheck(&gone, &RealDisk, &[], &deep),
        Err(Refusal::NotAnElement)
    );
    assert_eq!(
        recheck(&tree.world(vec![zen()]), &RealDisk, &[], &dir),
        Err(Refusal::Shared)
    );
    let mut blind = world_without(&tree);
    blind.packages_known = false;
    assert_eq!(recheck(&blind, &RealDisk, &[], &dir), Err(Refusal::Unknown));
    assert_eq!(
        recheck(&gone, &RealDisk, &[], &tree.0.join(".config/none")),
        Err(Refusal::Gone)
    );
}

fn world_without(tree: &Tree) -> World {
    tree.world(Vec::new())
}

#[test]
fn leftovers_need_a_known_owner_that_is_gone() {
    let tree = Tree::new("leftovers");
    let observed = tree.dir(".config/claude-data");
    let sandbox = tree.dir(".var/app/org.gone.App");
    let own = tree.dir(".local/share/calisto/homes/org.calisto.run.old");
    let kept = tree.dir(".local/share/calisto/homes/org.calisto.run.profiled");
    let named = tree.dir(".cache/ryujinx");
    let unknown = tree.dir(".config/mystery");
    let mut world = tree.world(vec![zen()]);
    world.boxes = Some(BTreeSet::from(["profiled".to_owned()]));
    let inventory = [seen(&observed, Some("claude-desktop"), true)];
    let found = leftovers(&world, &RealDisk, &inventory, &["ryujinx-bin".to_owned()]);
    assert_eq!(
        evidence(&found, &observed).map(Evidence::chip),
        Some(Chip::Observed)
    );
    assert_eq!(evidence(&found, &sandbox), Some(&Evidence::Sandbox));
    assert_eq!(evidence(&found, &own), Some(&Evidence::Home));
    assert_eq!(
        evidence(&found, &named).map(Evidence::chip),
        Some(Chip::Doubtful)
    );
    assert!(!marked(&found, &named));
    assert_eq!(evidence(&found, &kept), None);
    assert_eq!(evidence(&found, &unknown), None);
}

#[test]
fn leftovers_judge_nothing_gone_from_what_could_not_be_read() {
    let tree = Tree::new("blind");
    tree.dir(".var/app/org.gone.App");
    tree.dir(".local/share/calisto/homes/org.calisto.run.old");
    let mut world = tree.world(Vec::new());
    world.flatpaks_known = false;
    world.boxes = None;
    assert!(leftovers(&world, &RealDisk, &[], &[]).is_empty());
    world.packages_known = false;
    assert!(leftovers(&world, &RealDisk, &[], &["x".to_owned()]).is_empty());
}

#[test]
fn a_reinstalled_package_is_not_removed() {
    let tree = Tree::new("log");
    let world = tree.world(vec![zen()]);
    let log = "[2026-12-01T10:00:00+0100] [ALPM] transaction started\n[2026-12-01T10:00:00+0100] [ALPM] removed zen-browser-bin (1-1)\n[2026-12-01T10:00:00+0100] [ALPM] removed ryujinx (1-1)\n[2026-12-01T10:00:00+0100] [ALPM] transaction completed\n";
    assert_eq!(removed_packages(log, &world), vec!["ryujinx".to_owned()]);
}

#[test]
fn a_link_is_an_element_and_is_never_followed() {
    let tree = Tree::new("link");
    let target = tree.dir("Documentos");
    tree.dir(".config");
    let link = tree.0.join(".config/zen");
    std::os::unix::fs::symlink(&target, &link).expect("link");
    let found = removal(&tree.world(vec![zen()]), &RealDisk, &[], &[zen()]);
    let row = found.iter().find(|f| f.path == link).expect("listed");
    assert!(row.bytes.unwrap_or(u64::MAX) < 4096);
}

#[test]
fn the_state_file_is_private_and_comes_back() {
    let tree = Tree::new("state");
    let path = tree.0.join("state/leftovers.json");
    let state = store::State {
        withdrawals: vec!["audacity".to_owned()],
        ..store::State::default()
    };
    store::save(&path, &state).expect("save");
    assert_eq!(store::load(&path), state);
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(&path).expect("meta").permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(store::load(&tree.0.join("none")), store::State::default());
}

#[test]
fn a_flatpak_id_ending_in_desktop_is_the_whole_name() {
    let tree = Tree::new("telegram");
    let dir = tree.dir(".var/app/org.telegram.desktop");
    let app = App::flatpak("org.telegram.desktop", "Telegram");
    let world = tree.world(vec![app]);
    assert!(leftovers(&world, &RealDisk, &[], &[]).is_empty());
    assert_eq!(recheck(&world, &RealDisk, &[], &dir), Err(Refusal::Shared));
}

#[test]
fn a_list_that_was_not_read_marks_and_moves_nothing() {
    let tree = Tree::new("unread");
    let dir = tree.dir(".config/zen");
    let mut world = tree.world(vec![zen()]);
    world.flatpaks_known = false;
    let found = removal(&world, &RealDisk, &[], &[zen()]);
    assert!(evidence(&found, &dir).is_some());
    assert!(found.iter().all(|f| !f.marked));
    let mut gone = world_without(&tree);
    gone.flatpaks_known = false;
    assert_eq!(recheck(&gone, &RealDisk, &[], &dir), Err(Refusal::Unknown));
}

#[test]
fn a_name_in_a_root_of_loose_files_is_never_marked() {
    let tree = Tree::new("loose");
    tree.dir(".local/bin");
    let script = tree.0.join(".local/bin/ryujinx");
    fs::write(&script, "x").expect("script");
    let app = App::package("ryujinx", "ryujinx");
    let found = removal(&tree.world(vec![app.clone()]), &RealDisk, &[], &[app]);
    let row = evidence(&found, &script).expect("listed");
    assert_eq!(row.chip(), Chip::Doubtful);
    assert!(!marked(&found, &script));
}

#[test]
fn a_folder_holding_a_program_on_the_path_is_not_offered() {
    let tree = Tree::new("path");
    let dir = tree.dir(".local/share/zen");
    let bin = tree.dir(".local/share/zen/bin");
    fs::write(bin.join("tool"), "x").expect("tool");
    let links = tree.dir("links");
    std::os::unix::fs::symlink(bin.join("tool"), links.join("tool")).expect("link");
    let mut world = tree.world(vec![zen()]);
    world.commands = path_commands(links.as_os_str());
    assert!(removal(&world, &RealDisk, &[], &[zen()]).is_empty());
    let mut gone = world_without(&tree);
    gone.commands = world.commands.clone();
    assert_eq!(recheck(&gone, &RealDisk, &[], &dir), Err(Refusal::Command));
}

#[test]
fn what_it_created_comes_marked_only_as_a_folder_of_its_name() {
    let tree = Tree::new("creations");
    let other = tree.dir(".config/whatever");
    let file = tree.0.join(".config/zen");
    fs::write(&file, "x").expect("file");
    let inventory = [
        seen(&other, Some("zen-browser-bin"), true),
        seen(&file, Some("zen-browser-bin"), true),
    ];
    let found = removal(&tree.world(vec![zen()]), &RealDisk, &inventory, &[zen()]);
    for path in [&other, &file] {
        assert!(evidence(&found, path).is_some_and(Evidence::selectable));
        assert!(!marked(&found, path));
    }
}

#[test]
fn the_suite_its_daemons_and_what_all_applications_share_are_protected() {
    let home = Path::new("/home/u");
    for rel in [
        ".local/share/gnupg",
        ".config/pki",
        ".local/share/password-store",
        ".config/calisto-session",
        ".local/share/org.calisto.Calisto",
        ".config/niri-session",
        ".config/systemd/user/calisto.service",
        ".config/systemd/user/turmalinad.service",
        ".config/systemd/user/magnetitad.service.d",
        ".config/autostart/barita.desktop",
        ".local/share/icons",
        ".icons",
        ".themes",
        ".local/share/fonts",
        ".local/share/mime",
        ".local/share/flatpak",
        ".local/share/containers",
        ".config/menus",
        ".local/share/desktop-directories",
        ".config/environment.d",
        ".config/systemd/user/default.target.wants",
        ".config/systemd/user/x.requires",
        ".local/share/systemd",
        ".config/pulse",
        ".config/pipewire",
        ".local/state/wireplumber",
        ".bashrc",
        ".bash_profile",
        ".profile",
        ".zshrc",
        ".zshenv",
        ".config/git",
        ".gitconfig",
    ] {
        assert!(is_protected(home, &home.join(rel), None), "{rel}");
    }
    assert!(!is_protected(
        home,
        &home.join(".config/autostart/zen.desktop"),
        None
    ));
}

#[test]
fn a_writer_that_cannot_be_told_shares_the_folder() {
    let tree = Tree::new("unresolved");
    let dir = tree.dir(".config/zen");
    let mut unit = seen(&dir, None, false);
    unit.writer = Writer {
        kind: WriterKind::Unit,
        id: "sync.service".to_owned(),
    };
    let inventory = [seen(&dir, Some("zen-browser-bin"), true), unit];
    let found = removal(&tree.world(vec![zen()]), &RealDisk, &inventory, &[zen()]);
    assert_eq!(
        evidence(&found, &dir),
        Some(&Evidence::Shared("sync.service".to_owned()))
    );
}

#[test]
fn another_box_is_judged_by_what_calisto_says_now() {
    let tree = Tree::new("boxes");
    let own = tree.dir(".local/share/calisto/homes/org.calisto.run.audacity");
    let mut world = world_without(&tree);
    world.boxes = None;
    assert_eq!(recheck(&world, &RealDisk, &[], &own), Err(Refusal::Unknown));
    world.boxes = Some(BTreeSet::from(["audacity".to_owned()]));
    assert_eq!(recheck(&world, &RealDisk, &[], &own), Err(Refusal::Shared));
}

#[test]
fn a_replaced_or_provided_package_is_still_installed() {
    let tree = Tree::new("alias");
    let dir = tree.dir(".config/old-name");
    let mut new = App::package("new-name", "new-name");
    new.aliases = vec!["old-name".to_owned()];
    let world = tree.world(vec![new]);
    let log = "[2026-12-01T10:00:00+0100] [ALPM] transaction started\n[2026-12-01T10:00:00+0100] [ALPM] removed old-name (1-1)\n[2026-12-01T10:00:00+0100] [ALPM] transaction completed\n";
    assert!(removed_packages(log, &world).is_empty());
    let inventory = [seen(&dir, Some("old-name"), true)];
    assert!(leftovers(&world, &RealDisk, &inventory, &[]).is_empty());
}

#[test]
fn documents_seen_by_any_writer_keep_the_folder() {
    let tree = Tree::new("any-documents");
    let dir = tree.dir(".config/zen");
    let mut other = seen(&dir, Some("gone"), false);
    other.documents = true;
    let inventory = [seen(&dir, Some("zen-browser-bin"), true), other];
    let found = removal(&tree.world(vec![zen()]), &RealDisk, &inventory, &[zen()]);
    assert_eq!(evidence(&found, &dir), Some(&Evidence::Documents));
    assert_eq!(
        recheck(&world_without(&tree), &RealDisk, &inventory, &dir),
        Err(Refusal::Documents)
    );
}

#[test]
fn an_empty_or_relative_home_gives_nothing() {
    for home in ["", "relative/home"] {
        let world = World {
            home: PathBuf::from(home),
            apps: vec![zen()],
            packages_known: true,
            flatpaks_known: true,
            ..World::default()
        };
        assert!(removal(&world, &RealDisk, &[], &[zen()]).is_empty());
        assert!(leftovers(&world, &RealDisk, &[], &["x".to_owned()]).is_empty());
        assert_eq!(
            recheck(&world, &RealDisk, &[], &world.home.join(".config/x")),
            Err(Refusal::Unknown)
        );
    }
}

#[test]
fn two_writers_of_the_state_lose_nothing() {
    let tree = Tree::new("update");
    let path = tree.0.join("leftovers.json");
    std::thread::scope(|scope| {
        for name in ["a", "b", "c", "d"] {
            let path = &path;
            scope.spawn(move || {
                store::update(path, &|state| state.withdrawals.push(name.to_owned()))
                    .expect("saved");
            });
        }
    });
    assert_eq!(store::load(&path).withdrawals.len(), 4);
}

#[test]
fn a_desktop_writer_is_looked_for_in_every_data_folder() {
    let tree = Tree::new("data-dirs");
    let dir = tree.dir(".config/zen");
    let data = tree.dir("opt-share/applications");
    fs::write(data.join("other.desktop"), "x").expect("entry");
    let mut other = seen(&dir, None, false);
    other.writer = Writer {
        kind: WriterKind::Desktop,
        id: "other".to_owned(),
    };
    let inventory = [other];
    let mut world = world_without(&tree);
    assert_eq!(recheck(&world, &RealDisk, &inventory, &dir), Ok(()));
    let data_dirs = tree.0.join("opt-share");
    world.desktop_dirs = application_dirs(&tree.0, None, Some(data_dirs.as_os_str()));
    assert_eq!(
        recheck(&world, &RealDisk, &inventory, &dir),
        Err(Refusal::Shared)
    );
    let dirs = application_dirs(
        Path::new("/home/u"),
        Some(std::ffi::OsStr::new("/data/home")),
        None,
    );
    for dir in [
        "/home/u/.local/share/applications",
        "/home/u/.local/share/flatpak/exports/share/applications",
        "/data/home/applications",
        "/data/home/flatpak/exports/share/applications",
        "/usr/local/share/applications",
        "/usr/share/applications",
        "/var/lib/flatpak/exports/share/applications",
    ] {
        assert!(dirs.contains(&PathBuf::from(dir)), "{dir}");
    }
}

fn kitty() -> [App; 3] {
    [
        App::package("kitty", "kitty"),
        App::package("kitty-terminfo", "kitty"),
        App::package("kitty-shell-integration", "kitty"),
    ]
}

#[test]
fn the_main_package_of_a_split_one_keeps_its_folder() {
    let tree = Tree::new("kitty");
    let dir = tree.dir(".config/kitty");
    let [main, terminfo, integration] = kitty();
    let targets = [main.clone()];
    // Both siblings stay.
    let world = tree.world(kitty().to_vec());
    let found = removal(&world, &RealDisk, &[], &targets);
    assert!(marked(&found, &dir), "{found:?}");
    // One goes with it, one stays; what the one that goes wrote does not hold the folder.
    let mut world = tree.world(kitty().to_vec());
    world.leaving = BTreeSet::from(["kitty".to_owned(), "kitty-shell-integration".to_owned()]);
    let inventory = [seen(&dir, Some("kitty-shell-integration"), false)];
    let found = removal(&world, &RealDisk, &inventory, &targets);
    assert!(marked(&found, &dir), "{found:?}");
    // After the uninstall the sibling that stayed does not claim it by the base.
    let mut after = tree.world(vec![terminfo.clone()]);
    after.leaving = world.leaving.clone();
    assert_eq!(recheck(&after, &RealDisk, &inventory, &dir), Ok(()));
    after.leaving.clear();
    assert_eq!(
        recheck(&after, &RealDisk, &inventory, &dir),
        Err(Refusal::Shared)
    );
    // A sibling that stays and writes it keeps it shared.
    let inventory = [seen(&dir, Some("kitty-terminfo"), false)];
    let world = tree.world(vec![main, terminfo, integration]);
    let found = removal(&world, &RealDisk, &inventory, &targets);
    assert_eq!(
        evidence(&found, &dir).map(Evidence::chip),
        Some(Chip::Shared)
    );
    after.leaving = BTreeSet::from(["kitty".to_owned()]);
    assert_eq!(
        recheck(&after, &RealDisk, &inventory, &dir),
        Err(Refusal::Shared)
    );
}
