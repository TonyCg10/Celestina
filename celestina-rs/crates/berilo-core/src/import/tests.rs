//! Import tests over hand-built profiles in a temp folder.

use std::fs;
use std::path::{Path, PathBuf};

use super::mozlz4::encode;
use super::*;

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("berilo-core-import-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("test dir");
        Self(dir)
    }

    /// A browser root whose default profile is `p.default`.
    fn profile(&self) -> PathBuf {
        fs::write(
            self.0.join("profiles.ini"),
            "[Profile0]\nName=default\nIsRelative=1\nPath=p.default\nDefault=1\n",
        )
        .expect("ini");
        let dir = self.0.join("p.default");
        fs::create_dir_all(&dir).expect("profile dir");
        dir
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn put(path: &Path, json: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("parent");
    }
    fs::write(path, encode(json.as_bytes())).expect("write");
}

fn tab(url: &str, title: &str, extra: &str) -> String {
    format!(
        r#"{{"index":2,"entries":[{{"url":"https://old.example/","title":"old"}},{{"url":"{url}","title":"{title}"}}]{extra}}}"#
    )
}

const BOOKMARKS: &str = r#"{"title":"","type":"text/x-moz-place-container","children":[
  {"title":"toolbar","type":"text/x-moz-place-container","children":[
    {"title":"Rust","type":"text/x-moz-place","uri":"https://rust-lang.example/"},
    {"title":"bad","type":"text/x-moz-place","uri":"javascript:alert(1)"},
    {"title":"smart","type":"text/x-moz-place","uri":"place:sort=8"},
    {"type":"text/x-moz-place-separator"}]}]}"#;

fn urls(imported: &Imported) -> Vec<String> {
    imported
        .spaces
        .iter()
        .flat_map(|s| &s.tabs)
        .chain(&imported.pinned)
        .map(|t| t.url.clone())
        .collect()
}

#[test]
fn zen_spaces_map_to_trabajo() {
    let dir = Dir::new("zen");
    let profile = dir.profile();
    let tabs = [
        tab("https://a.example/", "A", r#","zenWorkspace":"u-1""#),
        tab("https://b.example/", "B", r#","zenWorkspace":"u-2""#),
        tab(
            "https://pin.example/",
            "Pin",
            r#","pinned":true,"zenWorkspace":"u-1""#,
        ),
        tab("https://stray.example/", "Stray", ""),
    ]
    .join(",");
    put(
        &profile.join("zen-sessions.jsonlz4"),
        &format!(
            r#"{{"spaces":[{{"uuid":"u-1","name":"Work","icon":"x"}},{{"uuid":"u-2","name":"Docs"}}],"tabs":[{tabs}],"other":1}}"#
        ),
    );
    put(
        &profile.join("bookmarkbackups/bookmarks-2026-01-01_1_x.jsonlz4"),
        r#"{"children":[]}"#,
    );
    put(
        &profile.join("bookmarkbackups/bookmarks-2026-12-01_9_y.jsonlz4"),
        BOOKMARKS,
    );
    let imported = import(Browser::Zen, &dir.0, 100).expect("import");
    assert_eq!(imported.profile, ProfileId("trabajo".into()));
    let names: Vec<&str> = imported.spaces.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Work", "Docs"]);
    let work: Vec<&str> = imported.spaces[0]
        .tabs
        .iter()
        .map(|t| t.url.as_str())
        .collect();
    assert_eq!(work, ["https://a.example/", "https://stray.example/"]);
    assert_eq!(imported.spaces[0].tabs[0].title, "A");
    assert_eq!(imported.spaces[1].tabs.len(), 1);
    assert_eq!(imported.pinned[0].url, "https://pin.example/");
    assert_eq!(imported.next_id, 100 + 2 + 4);
    let marks = imported.bookmarks.matches("", 10);
    assert_eq!(marks, [("Rust", "https://rust-lang.example/")]);
}

#[test]
fn floorp_spaces_flatten_containers() {
    let dir = Dir::new("floorp");
    let profile = dir.profile();
    put(
        &profile.join("workspaces/a.jsonlz4"),
        r#"{"id":"w-a","name":"Alpha"}"#,
    );
    put(
        &profile.join("workspaces/b.jsonlz4"),
        r#"{"id":"w-b","name":"Beta"}"#,
    );
    fs::write(
        profile.join("floorp-workspace-container-bindings.json"),
        r#"{"w-a":1,"w-b":2}"#,
    )
    .expect("bindings");
    let tabs = [
        tab(
            "https://a.example/",
            "A",
            r#","floorpWorkspaceId":"w-a","userContextId":2"#,
        ),
        tab("https://c2.example/", "C2", r#","userContextId":2"#),
        tab("https://c1.example/", "C1", r#","userContextId":1"#),
        tab("https://none.example/", "None", ""),
        tab("https://pin.example/", "Pin", r#","pinned":true"#),
    ]
    .join(",");
    put(
        &profile.join("sessionstore-backups/recovery.jsonlz4"),
        &format!(r#"{{"windows":[{{"tabs":[{tabs}]}}]}}"#),
    );
    let imported = import(Browser::Floorp, &dir.0, 1).expect("import");
    assert_eq!(imported.profile, ProfileId("personal".into()));
    let of = |i: usize| -> Vec<&str> {
        imported.spaces[i]
            .tabs
            .iter()
            .map(|t| t.url.as_str())
            .collect()
    };
    assert_eq!(
        of(0),
        [
            "https://a.example/",
            "https://c1.example/",
            "https://none.example/"
        ]
    );
    assert_eq!(of(1), ["https://c2.example/"]);
    assert_eq!(imported.pinned.len(), 1);
}

/// BER-9: Floorp 12 keeps its workspaces in `prefs.js` and writes a bindings
/// file of another shape, which failed the whole import.
#[test]
fn floorp_12_reads_workspaces_from_prefs() {
    let dir = Dir::new("floorp12");
    let profile = dir.profile();
    let store = r#"{"defaultID":"w-a","data":[["w-b",{"name":"Beta","userContextId":0}],["w-a",{"name":"Alpha","userContextId":0}]],"order":["w-a","w-b"]}"#;
    let literal = serde_json::to_string(store).expect("literal");
    fs::write(
        profile.join("prefs.js"),
        format!(
            "user_pref(\"browser.startup.page\", 3);\nuser_pref(\"floorp.workspaces.v4.store\", {literal});\n"
        ),
    )
    .expect("prefs");
    fs::write(
        profile.join("floorp-workspace-container-bindings.json"),
        r#"{"version":1,"accountUid":null,"deviceId":"d","instances":{},"bindings":{}}"#,
    )
    .expect("bindings");
    let tabs = [
        tab("https://a.example/", "A", r#","floorpWorkspaceId":"w-a""#),
        tab("https://b.example/", "B", r#","floorpWorkspaceId":"w-b""#),
    ]
    .join(",");
    put(
        &profile.join("sessionstore-backups/recovery.jsonlz4"),
        &format!(r#"{{"windows":[{{"tabs":[{tabs}]}}]}}"#),
    );
    let imported = import(Browser::Floorp, &dir.0, 1).expect("import");
    let names: Vec<&str> = imported.spaces.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "Beta"]);
    assert_eq!(imported.spaces[0].tabs[0].url, "https://a.example/");
    assert_eq!(imported.spaces[1].tabs[0].url, "https://b.example/");
}

#[test]
fn import_drops_non_http() {
    let dir = Dir::new("drops");
    let profile = dir.profile();
    let tabs = [
        tab("javascript:alert(1)", "js", ""),
        tab("file:///etc/passwd", "file", ""),
        tab("data:text/html,x", "data", r#","pinned":true"#),
        tab("https://ok.example/", &"\u{e9}".repeat(1000), ""),
        tab("about:blank", "blank", ""),
    ]
    .join(",");
    put(
        &profile.join("zen-sessions.jsonlz4"),
        &format!(r#"{{"spaces":[{{"uuid":"u","name":"S"}}],"tabs":[{tabs}]}}"#),
    );
    put(
        &profile.join("bookmarkbackups/bookmarks-2026-12-01_9_y.jsonlz4"),
        BOOKMARKS,
    );
    let imported = import(Browser::Zen, &dir.0, 1).expect("import");
    assert_eq!(urls(&imported), ["https://ok.example/", "about:blank"]);
    assert!(imported.spaces[0].tabs[0].title.len() <= 1024);
    assert!(imported.pinned.is_empty());
    assert_eq!(imported.bookmarks.matches("", 10).len(), 1);
}

#[test]
fn profiles_ini_prefers_install_default() {
    let dir = Dir::new("ini");
    fs::write(
        dir.0.join("profiles.ini"),
        "[Profile0]\nPath=old\nIsRelative=1\nDefault=1\n[Install4F]\nDefault=new.profile\nLocked=1\n",
    )
    .expect("ini");
    assert_eq!(
        default_profile_dir(&dir.0).expect("dir"),
        dir.0.join("new.profile")
    );
    fs::write(
        dir.0.join("profiles.ini"),
        "[Profile0]\nPath=../escape\nIsRelative=1\n",
    )
    .expect("ini");
    assert!(matches!(
        default_profile_dir(&dir.0),
        Err(ImportError::UnsafePath(_))
    ));
}
