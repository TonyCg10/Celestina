//! Package tests: manifest rules, folder checks, pinning, updates, storage.

use std::path::PathBuf;

use super::*;

fn manifest(sites: &str, extra: &str) -> String {
    format!(
        "id = \"zoom\"\nname = \"Zoom\"\nversion = \"1.0\"\nauthor = \"A\"\nsites = [{sites}]\nscripts = [\"main.js\"]\n{extra}"
    )
}

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("berilo-pkg-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn manifest_rejects_path_escape() {
    for bad in ["../x.js", "/etc/passwd", "a/../../b.js", "./a.js", ""] {
        let text = format!(
            "id = \"p\"\nname = \"P\"\nversion = \"1\"\nauthor = \"A\"\nsites = [\"https://a.example/*\"]\nscripts = [\"{bad}\"]\n"
        );
        assert!(
            matches!(
                Package::from_manifest(&text, Origin::User),
                Err(PackageError::BadPath(_))
            ),
            "{bad}"
        );
    }
    let unknown = manifest("\"https://a.example/*\"", "evil = 1\n");
    assert!(matches!(
        Package::from_manifest(&unknown, Origin::User),
        Err(PackageError::Manifest(_))
    ));
    let perm = manifest("\"https://a.example/*\"", "permissions = [\"cookies\"]\n");
    assert!(Package::from_manifest(&perm, Origin::User).is_err());
}

#[test]
fn user_package_rejects_all_sites() {
    let all = manifest("\"*://*/*\"", "");
    assert_eq!(
        Package::from_manifest(&all, Origin::User),
        Err(PackageError::AllSites)
    );
    assert!(Package::from_manifest(&all, Origin::House).is_ok());
    let many: Vec<String> = (0..=MAX_USER_HOSTS)
        .map(|i| format!("\"https://h{i}.example/*\""))
        .collect();
    assert_eq!(
        Package::from_manifest(&manifest(&many.join(","), ""), Origin::User),
        Err(PackageError::TooManySites)
    );
    assert!(
        parse_site("http://a.example/*").is_err(),
        "http only for localhost"
    );
    assert!(parse_site("http://localhost/*").is_ok());
    assert!(parse_site("https://*.co.uk/*").is_err(), "public suffix");
}

#[test]
fn package_never_runs_on_vault_site() {
    let p = Package::from_manifest(&manifest("\"*://*/*\"", ""), Origin::House).unwrap();
    let url = |u: &str| Url::parse(u).unwrap();
    assert!(p.runs_on(&url("https://example.org/")));
    assert!(!p.runs_on(&url("https://vault.bitwarden.com/")));
    assert!(!p.runs_on(&url("https://bitwarden.eu/")));
    assert!(!p.runs_on(&url("https://bitwarden.com./")));
    assert!(!p.runs_on(&url("https://vault.bitwarden.com./")));
    assert!(!p.runs_on(&url("file:///home/a.html")));
    let sub =
        Package::from_manifest(&manifest("\"https://*.example.org/*\"", ""), Origin::User).unwrap();
    assert!(sub.runs_on(&url("https://docs.example.org/")));
    assert!(!sub.runs_on(&url("https://example.org.evil.net/")));
}

#[test]
fn package_update_waits_for_new_permission() {
    let old =
        Package::from_manifest(&manifest("\"https://a.example/*\"", ""), Origin::User).unwrap();
    let same = Package::from_manifest(
        &manifest("\"https://a.example/*\"", "version2 = 0\n").replace("version2 = 0\n", ""),
        Origin::User,
    )
    .unwrap();
    assert!(update_additions(&old, &same).is_empty());
    let more = Package::from_manifest(
        &manifest(
            "\"https://a.example/*\", \"https://b.example/*\"",
            "permissions = [\"storage\"]\n",
        ),
        Origin::User,
    )
    .unwrap();
    let added = update_additions(&old, &more);
    assert_eq!(added.sites.len(), 1);
    assert_eq!(added.permissions, vec!["Storage".to_owned()]);
    let styles = "id = \"s\"\nname = \"S\"\nversion = \"1\"\nauthor = \"A\"\nsites = [\"https://a.example/*\"]\nstyles = [\"a.css\"]\n";
    let styled = Package::from_manifest(styles, Origin::User).unwrap();
    let scripted = Package::from_manifest(
        &styles.replace(
            "styles = [\"a.css\"]",
            "styles = [\"a.css\"]\nscripts = [\"a.js\"]",
        ),
        Origin::User,
    )
    .unwrap();
    assert!(update_additions(&styled, &scripted).scripts);
}

#[test]
fn archive_rejects_escape_and_links() {
    let dir = temp("links");
    std::fs::write(dir.join(MANIFEST), manifest("\"https://a.example/*\"", "")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", dir.join("main.js")).unwrap();
    assert_eq!(
        check_folder(&dir, Origin::User).map(|_| ()),
        Err(PackageError::NotRegular("main.js".to_owned()))
    );
    std::fs::remove_file(dir.join("main.js")).unwrap();
    std::fs::create_dir(dir.join("real")).unwrap();
    std::os::unix::fs::symlink(dir.join("real"), dir.join("lib")).unwrap();
    std::fs::write(dir.join("real/x.js"), "1").unwrap();
    std::fs::write(
        dir.join(MANIFEST),
        manifest("\"https://a.example/*\"", "").replace("main.js", "lib/x.js"),
    )
    .unwrap();
    assert!(
        matches!(
            check_folder(&dir, Origin::User),
            Err(PackageError::NotRegular(_))
        ),
        "linked directory"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn tampered_package_file_disables_it() {
    let dir = temp("pin");
    std::fs::write(dir.join(MANIFEST), manifest("\"https://a.example/*\"", "")).unwrap();
    std::fs::write(dir.join("main.js"), "console.log(1)").unwrap();
    let (_, pinned) = check_folder(&dir, Origin::User).unwrap();
    assert_eq!(verify_pinned(&dir, &pinned), Ok(()));
    std::fs::write(dir.join("main.js"), "fetch('https://evil.example')").unwrap();
    assert_eq!(
        verify_pinned(&dir, &pinned),
        Err(PackageError::Tampered("main.js".to_owned()))
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn style_loading_outside_refused() {
    let dir = temp("css");
    let text = "id = \"s\"\nname = \"S\"\nversion = \"1\"\nauthor = \"A\"\nsites = [\"https://a.example/*\"]\nstyles = [\"a.css\"]\n";
    std::fs::write(dir.join(MANIFEST), text).unwrap();
    std::fs::write(
        dir.join("a.css"),
        "body { background: URL(https://t.example/p.png) }",
    )
    .unwrap();
    assert_eq!(
        check_folder(&dir, Origin::User).map(|_| ()),
        Err(PackageError::UnsafeStyle("a.css".to_owned()))
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn package_storage_partitioned_by_site() {
    let mut s = Storage::default();
    assert!(s.set("https://a.example", "k", "secret-a"));
    assert_eq!(s.get("https://a.example", "k"), Some("secret-a"));
    assert_eq!(s.get("https://b.example", "k"), None);
    let big = "x".repeat(MAX_STORAGE_PER_SITE);
    assert!(!s.set("https://a.example", "big", &big));
    assert!(s.set("https://b.example", "k", "v"), "the cap is per site");
    s.remove("https://a.example", "k");
    assert_eq!(s.get("https://a.example", "k"), None);
}

#[test]
fn load_folder_hands_back_the_bytes_it_checked() {
    let dir = temp("load");
    std::fs::write(dir.join(MANIFEST), manifest("\"https://a.example/*\"", "")).unwrap();
    std::fs::write(dir.join("main.js"), "console.log(1)").unwrap();
    let (_, pinned) = check_folder(&dir, Origin::User).unwrap();
    let (_, files) = load_folder(&dir, Origin::User, Some(&pinned)).unwrap();
    assert_eq!(
        files.get("main.js").map(Vec::as_slice),
        Some(&b"console.log(1)"[..])
    );
    std::fs::write(dir.join("main.js"), "fetch('https://evil.example')").unwrap();
    assert_eq!(
        load_folder(&dir, Origin::User, Some(&pinned)).map(|_| ()),
        Err(PackageError::Tampered("main.js".to_owned()))
    );
    assert!(
        load_folder(&dir, Origin::Development, None).is_ok(),
        "development packages are not pinned"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

fn zip_of(entries: &[(&str, &[u8], Option<u32>)]) -> Vec<u8> {
    use std::io::Write;
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes, mode) in entries {
        let mut options = zip::write::SimpleFileOptions::default();
        if let Some(mode) = mode {
            options = options.unix_permissions(*mode);
        }
        if name.ends_with('/') {
            out.add_directory(*name, options).unwrap();
        } else if mode.is_some_and(|m| m & 0o170_000 == 0o120_000) {
            out.add_symlink(*name, std::str::from_utf8(bytes).unwrap(), options)
                .unwrap();
        } else {
            out.start_file(*name, options).unwrap();
            out.write_all(bytes).unwrap();
        }
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn archive_unpacks_and_checks() {
    let dir = temp("zip-ok");
    let dest = dir.join("p");
    let text = manifest("\"https://a.example/*\"", "");
    let archive = zip_of(&[
        ("manifest.toml", text.as_bytes(), None),
        ("main.js", b"1", None),
    ]);
    unpack(&archive, &dest).unwrap();
    assert!(check_folder(&dest, Origin::User).is_ok());
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(dest.join("main.js"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn archive_unpack_rejects_escape_links_and_size() {
    let dir = temp("zip-bad");
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("escape", zip_of(&[("../x.js", b"1", None)])),
        ("absolute", zip_of(&[("/tmp/x.js", b"1", None)])),
        (
            "link",
            zip_of(&[("main.js", b"/etc/passwd", Some(0o120_777))]),
        ),
        (
            "big",
            zip_of(&[(
                "big.js",
                &vec![b' '; (MAX_PACKAGE_BYTES + 1) as usize],
                None,
            )]),
        ),
    ];
    for (tag, archive) in cases {
        let dest = dir.join(tag);
        assert!(unpack(&archive, &dest).is_err(), "{tag}");
    }
    let many: Vec<String> = (0..=MAX_FILES + 1).map(|i| format!("f{i}.js")).collect();
    let entries: Vec<(&str, &[u8], Option<u32>)> =
        many.iter().map(|n| (n.as_str(), &b"1"[..], None)).collect();
    assert_eq!(
        unpack(&zip_of(&entries), &dir.join("many")),
        Err(PackageError::TooLarge)
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn manifest_edit_after_install_is_tampering() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("pin-manifest");
    std::fs::write(dir.join(MANIFEST), manifest("\"https://a.example/*\"", ""))?;
    std::fs::write(dir.join("main.js"), "console.log(1)")?;
    let (_, pinned) = check_folder(&dir, Origin::User)?;
    assert!(pinned.contains_key(MANIFEST));
    assert!(load_folder(&dir, Origin::User, Some(&pinned)).is_ok());
    std::fs::write(
        dir.join(MANIFEST),
        manifest("\"https://*.bank.example/*\"", ""),
    )?;
    assert_eq!(
        load_folder(&dir, Origin::User, Some(&pinned)).map(|_| ()),
        Err(PackageError::Tampered(MANIFEST.to_owned()))
    );
    assert_eq!(
        verify_pinned(&dir, &pinned),
        Err(PackageError::Tampered(MANIFEST.to_owned()))
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn style_escapes_refused() -> Result<(), Box<dyn std::error::Error>> {
    let text = "id = \"s\"\nname = \"S\"\nversion = \"1\"\nauthor = \"A\"\nsites = [\"https://a.example/*\"]\nstyles = [\"a.css\"]\n";
    for (tag, css) in [
        (
            "url",
            "body { background: u\\72l(https://t.example/p.png) }",
        ),
        ("import", "@\\69mport 'https://t.example/a.css';"),
    ] {
        let dir = temp(&format!("css-esc-{tag}"));
        std::fs::write(dir.join(MANIFEST), text)?;
        std::fs::write(dir.join("a.css"), css)?;
        assert_eq!(
            check_folder(&dir, Origin::User).map(|_| ()),
            Err(PackageError::UnsafeStyle("a.css".to_owned())),
            "{tag}"
        );
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}
