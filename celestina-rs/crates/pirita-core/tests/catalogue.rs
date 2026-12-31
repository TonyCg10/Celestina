//! Catalogue tests: forge sources, release parsing, runner detection, usage and update offers.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use pirita_core::{
    catalogue::{
        defaults, detect, merge, parse_releases, unused, update_offer, usage, Roots, Runner,
        RunnerSource, Source, MAX_JSON_BYTES,
    },
    BaseSettings, Home, Program, ProgramId, ProgramSettings, RunnerId, Setting,
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("pirita-catalogue-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fake_runner(root: &Path, name: &str, wine_rel: &str) {
    let wine = root.join(name).join(wine_rel);
    fs::create_dir_all(wine.parent().expect("parent")).expect("dirs");
    fs::write(wine, b"").expect("wine");
}

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/releases")
        .join(name);
    fs::read(path).expect("fixture")
}

fn source(name: &str) -> Source {
    defaults()
        .into_iter()
        .find(|s| s.name == name)
        .expect("default source")
}

fn program(id: &str, runner: Setting<RunnerId>) -> Program {
    Program {
        id: ProgramId(id.into()),
        name: id.into(),
        exe: PathBuf::from("/x.exe"),
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home: Home::Loose,
        settings: ProgramSettings {
            runner,
            ..Default::default()
        },
        broken: false,
        native: false,
        hidden_in: Default::default(),
    }
}

fn base(runner: &str) -> BaseSettings {
    BaseSettings {
        runner: RunnerId(runner.into()),
        ..BaseSettings::default()
    }
}

fn runner(id: &str, source: RunnerSource) -> Runner {
    Runner {
        id: RunnerId(id.into()),
        family: pirita_core::catalogue::Family::Proton,
        dir: PathBuf::from("/r"),
        wine: PathBuf::from("/r/wine"),
        source,
        tag: None,
    }
}

#[test]
fn detect_marks_steam_read_only() {
    let t = Temp::new();
    let own = t.0.join("runners");
    let steam = t.0.join("steam");
    let bin = t.0.join("bin");
    fake_runner(&own, "wine-10", "bin/wine");
    fake_runner(&own, "from-bottles", "dist/bin/wine");
    fs::write(own.join("from-bottles/source"), "Bottles\n").expect("marker");
    fake_runner(&steam, "GE-Proton11-19", "files/bin/wine");
    fs::create_dir_all(&bin).expect("bin");
    fs::write(bin.join("wine"), b"").expect("wine");
    let found = detect(&Roots {
        pirita_runners: own,
        steam_dirs: vec![steam, t.0.join("missing")],
        path_dirs: vec![t.0.join("nope"), bin],
    });
    let by = |id: &str| found.iter().find(|r| r.id.0 == id).expect(id);
    assert_eq!(found.len(), 4);
    assert_eq!(by("wine-10").source, RunnerSource::Pirita);
    assert!(!by("wine-10").read_only());
    assert_eq!(by("from-bottles").source, RunnerSource::Bottles);
    assert!(by("GE-Proton11-19").read_only());
    assert_eq!(
        by("GE-Proton11-19").family,
        pirita_core::catalogue::Family::Proton
    );
    assert_eq!(by("system").source, RunnerSource::System);
    assert!(by("system").read_only());
}

#[test]
fn detect_skips_folder_without_wine() {
    let t = Temp::new();
    let own = t.0.join("runners");
    fs::create_dir_all(own.join("empty/files")).expect("dirs");
    fs::write(own.join("stray-file"), b"x").expect("file");
    fake_runner(&own, "ok", "bin/wine");
    let found = detect(&Roots {
        pirita_runners: own,
        ..Roots::default()
    });
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id.0, "ok");
}

#[test]
fn user_catalogue_overrides_by_name() {
    let toml = r#"
[[source]]
name = "DXVK"
kind = "dxvk"
forge = "github"
repo = "me/dxvk-fork"
asset = "dxvk-fork-*.tar.gz"

[[source]]
name = "Wine-TKG"
kind = "wine"
forge = "gitlab"
repo = "me/wine"
asset = "wine-*.tar.xz"
checksum = "*.sha256"
checksum_kind = "sha256"
"#;
    let merged = merge(defaults(), toml).expect("merge");
    assert_eq!(merged.len(), defaults().len() + 1);
    let dxvk = merged.iter().find(|s| s.name == "DXVK").expect("dxvk");
    assert_eq!(dxvk.repo, "me/dxvk-fork");
    assert_eq!(merged.iter().filter(|s| s.name == "DXVK").count(), 1);
    assert!(merged.last().expect("last").checksum.is_some());
    assert!(merge(defaults(), &"#".repeat(70 * 1024)).is_err());
    assert!(merge(defaults(), "[[source]]\nname = 1").is_err());
}

#[test]
fn ge_release_picks_tarball_and_sha512() {
    let json = fixture("GloriousEggroll_proton-ge-custom.json");
    let releases = parse_releases(&json, &source("GE-Proton")).expect("parse");
    let first = &releases[0];
    assert_eq!(first.tag, "GE-Proton11-19");
    assert!(first.asset_url.ends_with("GE-Proton11-19-x86_64.tar.gz"));
    assert!(first
        .checksum_url
        .as_deref()
        .is_some_and(|u| u.ends_with("GE-Proton11-19-x86_64.sha512sum")));
    assert_eq!(first.size, 599_002_993);
}

#[test]
fn every_default_matches_its_real_release() {
    for (name, file) in [
        ("Proton-CachyOS", "CachyOS_proton-cachyos.json"),
        ("DXVK", "doitsujin_dxvk.json"),
        ("VKD3D-Proton", "HansKristian-Work_vkd3d-proton.json"),
        ("dxvk-nvapi", "jp7677_dxvk-nvapi.json"),
        ("LatencyFleX", "ishitatsuyuki_LatencyFleX.json"),
        ("winetricks", "Winetricks_winetricks.json"),
    ] {
        let releases = parse_releases(&fixture(file), &source(name)).expect(name);
        assert!(!releases.is_empty(), "{name} lost every release");
    }
    let cachy = parse_releases(
        &fixture("CachyOS_proton-cachyos.json"),
        &source("Proton-CachyOS"),
    )
    .expect("cachyos");
    assert!(cachy.iter().all(|r| !r.tag.ends_with("nightly")));
    assert!(cachy[0].asset_url.ends_with("-x86_64.tar.xz"));
    assert!(cachy[0].checksum_url.is_some());
    let tricks = parse_releases(
        &fixture("Winetricks_winetricks.json"),
        &source("winetricks"),
    )
    .expect("winetricks");
    assert_eq!(
        tricks[0].asset_url,
        "https://github.com/Winetricks/winetricks/archive/refs/tags/20260125.tar.gz"
    );
}

#[test]
fn oversized_json_rejected() {
    let big = vec![b' '; MAX_JSON_BYTES + 1];
    assert!(parse_releases(&big, &source("DXVK")).is_err());
    assert!(parse_releases(b"{}", &source("DXVK")).is_err());
}

#[test]
fn draft_and_prerelease_and_assetless_dropped_and_capped() {
    let mut items = vec![
        r#"{"tag_name":"d","draft":true,"prerelease":false,"assets":[{"name":"dxvk-1.tar.gz","browser_download_url":"u","size":1}]}"#.to_owned(),
        r#"{"tag_name":"p","draft":false,"prerelease":true,"assets":[{"name":"dxvk-1.tar.gz","browser_download_url":"u","size":1}]}"#.to_owned(),
        r#"{"tag_name":"n","draft":false,"prerelease":false,"assets":[{"name":"other.zip","browser_download_url":"u","size":1}]}"#.to_owned(),
    ];
    for i in 0..60 {
        items.push(format!(
            r#"{{"tag_name":"v{i}","draft":false,"prerelease":false,"assets":[{{"name":"dxvk-{i}.tar.gz","browser_download_url":"u{i}","size":1}}]}}"#
        ));
    }
    let json = format!("[{}]", items.join(","));
    let releases = parse_releases(json.as_bytes(), &source("DXVK")).expect("parse");
    assert_eq!(releases.len(), 50);
    assert_eq!(releases[0].tag, "v0");
}

#[test]
fn usage_counts_inherited_programs() {
    let (a, b, c) = (
        program("a", Setting::Inherit),
        program("b", Setting::Inherit),
        program("c", Setting::Own(RunnerId("proton-9".into()))),
    );
    let (bottle, loose) = (base("wine-10"), base("proton-9"));
    let counts = usage(&[(&a, &bottle), (&b, &bottle), (&c, &bottle), (&a, &loose)]);
    assert_eq!(counts[&RunnerId("wine-10".into())], 2);
    assert_eq!(counts[&RunnerId("proton-9".into())], 2);
}

#[test]
fn steam_runner_never_unused() {
    let installed = [
        runner("steam-one", RunnerSource::Steam),
        runner("system", RunnerSource::System),
        runner("mine-idle", RunnerSource::Pirita),
        runner("mine-used", RunnerSource::Bottles),
    ];
    let a = program("a", Setting::Inherit);
    let bottle = base("mine-used");
    let counts = usage(&[(&a, &bottle)]);
    assert_eq!(
        unused(&installed, &counts),
        vec![RunnerId("mine-idle".into())]
    );
}

#[test]
fn update_offer_lists_affected_programs() {
    let releases = parse_releases(
        &fixture("GloriousEggroll_proton-ge-custom.json"),
        &source("GE-Proton"),
    )
    .expect("parse");
    assert!(releases.len() >= 2);
    let old = releases[1].tag.clone();
    let installed = runner(&old, RunnerSource::Pirita);
    let (a, b, c) = (
        program("a", Setting::Inherit),
        program("b", Setting::Own(RunnerId("other".into()))),
        program("c", Setting::Inherit),
    );
    let bottle = base(&old);
    let entries = [(&a, &bottle), (&b, &bottle), (&c, &bottle)];
    let offer = update_offer(&installed, &releases, &entries).expect("offer");
    assert_eq!(offer.to, releases[0].tag);
    assert_eq!(offer.from.0, old);
    assert_eq!(offer.programs, vec![a.id.clone(), c.id.clone()]);
    let latest = runner(&releases[0].tag, RunnerSource::Pirita);
    assert!(update_offer(&latest, &releases, &entries).is_none());
}

mod user_sources {
    use pirita_core::catalogue::{
        append_source, defaults, merge, merge_checked, validate_source, ChecksumKind, Forge, Glob,
        Kind, Source, SourceError,
    };

    fn source(name: &str, repo: &str, asset: &str, checksum: Option<&str>) -> Source {
        Source {
            name: name.to_owned(),
            kind: Kind::Dxvk,
            forge: Forge::Github,
            repo: repo.to_owned(),
            asset: Glob::new(asset),
            checksum: checksum.map(Glob::new),
            checksum_kind: ChecksumKind::Sha512,
            source_tarball: false,
        }
    }

    #[test]
    fn validation_refuses_each_bad_field() {
        let good = source("Mine", "me/dxvk-fork", "dxvk-*.tar.gz", None);
        assert!(validate_source(&good).is_ok());
        let cases = [
            source(" ", "a/b", "x", None),
            source("n", "a", "x", None),
            source("n", "a/b/c", "x", None),
            source("n", "a/b c", "x", None),
            source("n", "../b", "x", None),
            source("n", "a/b", "", None),
            source("n", "a/b", "a/b", None),
            source("n", "a/b", "x", Some("")),
            source("n", "a/b", "x", Some("d/e")),
        ];
        for case in cases {
            assert!(validate_source(&case).is_err(), "{case:?}");
        }
        let gitlab = Source {
            forge: Forge::Gitlab,
            ..good
        };
        assert!(matches!(
            validate_source(&gitlab),
            Err(SourceError::UnsupportedForge)
        ));
    }

    #[test]
    fn appending_keeps_the_old_text_and_reads_back() -> Result<(), Box<dyn std::error::Error>> {
        let first = source("Mine", "me/fork", "fork-*.tar.xz", Some("fork-*.sha512sum"));
        let text = append_source("# mine\n", &first)?;
        assert!(text.starts_with("# mine\n"));
        let second = source("Other", "me/other", "o-*.tar.gz", None);
        let text = append_source(&text, &second)?;
        let merged = merge(defaults(), &text)?;
        assert!(merged.contains(&first) && merged.contains(&second));
        assert_eq!(merged.len(), defaults().len() + 2);
        Ok(())
    }

    #[test]
    fn appending_refuses_a_taken_name_and_a_broken_file() {
        let taken = source("DXVK", "me/fork", "x", None);
        assert!(matches!(
            append_source("", &taken),
            Err(SourceError::DuplicateName(_))
        ));
        let fresh = source("Mine", "me/fork", "x", None);
        assert!(append_source("[[source", &fresh).is_err());
        let again = append_source("", &fresh).and_then(|t| append_source(&t, &fresh));
        assert!(matches!(again, Err(SourceError::DuplicateName(_))));
    }

    #[test]
    fn a_hand_written_source_that_fails_validation_is_left_out(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let file = "[[source]]\nname = \"Bad\"\nkind = \"dxvk\"\nforge = \"github\"\nrepo = \"a/b/../../users/x\"\nasset = \"x-*.tar.gz\"\n\n[[source]]\nname = \"Good\"\nkind = \"dxvk\"\nforge = \"github\"\nrepo = \"a/b\"\nasset = \"x-*.tar.gz\"\n";
        assert!(merge(defaults(), file)?.iter().any(|s| s.name == "Bad"));
        let (checked, left_out) = merge_checked(defaults(), file)?;
        assert_eq!(left_out, 1);
        assert!(!checked.iter().any(|s| s.name == "Bad"));
        assert!(checked.iter().any(|s| s.name == "Good"));
        Ok(())
    }
}

#[test]
fn a_bottles_copy_is_offered_the_newer_release_of_its_tag() {
    let t = Temp::new();
    let own = t.0.join("runners");
    fake_runner(&own, "ge-proton-10", "files/bin/wine");
    fs::write(own.join("ge-proton-10/source"), "Bottles\n").expect("marker");
    fs::write(own.join("ge-proton-10/version"), "1719 GE-Proton10-1\n").expect("version");
    let found = detect(&Roots {
        pirita_runners: own,
        ..Roots::default()
    });
    assert_eq!(found[0].tag.as_deref(), Some("GE-Proton10-1"));
    let release = |tag: &str| pirita_core::catalogue::Release {
        tag: tag.to_owned(),
        asset_url: String::new(),
        checksum_url: None,
        size: 0,
    };
    let releases = [release("GE-Proton11-17"), release("GE-Proton10-1")];
    let offer = update_offer(&found[0], &releases, &[]).expect("offer");
    assert_eq!(offer.from.0, "ge-proton-10");
    assert_eq!(offer.to, "GE-Proton11-17");
}

#[test]
fn two_runners_never_share_an_id() {
    let t = Temp::new();
    let own = t.0.join("runners");
    let steam = t.0.join("steam");
    let system = t.0.join("system");
    for root in [&own, &steam, &system] {
        fake_runner(root, "GE-Proton11-19", "files/bin/wine");
    }
    let found = detect(&Roots {
        pirita_runners: own,
        steam_dirs: vec![steam, system],
        path_dirs: Vec::new(),
    });
    let ids: Vec<&str> = found.iter().map(|r| r.id.0.as_str()).collect();
    assert_eq!(
        ids,
        [
            "GE-Proton11-19",
            "GE-Proton11-19 (Steam)",
            "GE-Proton11-19 (Steam) (Steam)"
        ]
    );
    assert_eq!(found[0].source, RunnerSource::Pirita);
}

#[test]
fn a_steam_suffix_still_finds_steams_runner() {
    use pirita_core::catalogue::{find_runner, RunnerSource};
    let list = [(RunnerId("GE-1".to_owned()), RunnerSource::Steam)];
    let found =
        |wanted: &str| find_runner(&list, &RunnerId(wanted.to_owned()), |r| (&r.0, r.1)).is_some();
    assert!(found("GE-1") && found("GE-1 (Steam)"));
    assert!(!found("GE-2 (Steam)"));
}
