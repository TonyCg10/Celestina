//! SteamGridDB IO tests: key handling, term encoding, fixtures and a fake curl.
//! language-contract: allow-non-english (term clean-up and encoding of international input)

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

const SEARCH: &str = include_str!("../../tests/fixtures/steamgriddb/search.json");
const GRIDS: &str = include_str!("../../tests/fixtures/steamgriddb/grids.json");

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "pirita-sgdb-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("mkdir");
        Self(dir)
    }

    /// A curl that prints `body`, a newline and `status`, or exits `code`.
    fn curl(&self, body: &str, status: &str, code: i32) -> PathBuf {
        let path = self.0.join("curl");
        let tmp = self.0.join("curl.tmp");
        let script = format!(
            "#!/bin/sh\ncat >/dev/null\nprintf '%s\\n%s' '{}' '{status}'\nexit {code}\n",
            body.replace('\'', "")
        );
        fs::write(&tmp, script).expect("write");
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755)).expect("chmod");
        fs::rename(&tmp, &path).expect("rename");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn key() -> ApiKey {
    ApiKey("test-key".into())
}

fn text(args: &[std::ffi::OsString]) -> String {
    args.iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn key_is_never_in_argv() {
    let argv = text(&curl_args("https://www.steamgriddb.com/api/v2/x"));
    assert!(!argv.contains("test-key"));
    assert!(curl_config(&key()).contains("Authorization: Bearer test-key"));
    assert_eq!(format!("{:?}", key()), "ApiKey(…)");
    assert!(!SgdbError::Rejected.to_string().contains("test-key"));
}

#[test]
fn read_key_caps_and_trims() {
    let s = Scratch::new();
    let file = s.0.join("k.toml");
    fs::write(
        &file,
        format!("# {}\napi_key = \"abc\"\n", "x".repeat(5 * 1024)),
    )
    .expect("write");
    assert!(read_key(&file).is_none());
    fs::write(&file, "api_key = \"\"\n").expect("write");
    assert!(read_key(&file).is_none());
    fs::write(&file, "api_key = \"  \"\n").expect("write");
    assert!(read_key(&file).is_none());
    fs::write(&file, "other = 1\n# api_key = \"no\"\n").expect("write");
    assert!(read_key(&file).is_none());
    fs::write(&file, "api_key = \" abc123 \" # mine\n").expect("write");
    assert_eq!(read_key(&file).expect("key").0, "abc123");
    fs::write(&file, "api_key = \"a\\\"b\"\n").expect("write");
    assert!(read_key(&file).is_none());
    assert!(read_key(&s.0.join("missing.toml")).is_none());
}

#[test]
fn search_term_is_one_segment() {
    let encoded = encode_segment("Half-Life 2: Episode One / Two");
    assert_eq!(encoded, "Half-Life%202%3A%20Episode%20One%20%2F%20Two");
    assert!(!encoded.contains('/'));
    assert_eq!(encode_segment("a?b#c"), "a%3Fb%23c");
    assert_eq!(encode_segment("ñ"), "%C3%B1");
}

#[test]
fn search_term_is_cleaned() {
    assert_eq!(search_term("Victoria 3 Launcher"), "Victoria 3");
    assert_eq!(search_term("Foo (x64)™"), "Foo");
    assert_eq!(search_term("  Foo®   Bar  "), "Foo Bar");
    assert_eq!(search_term("Launcher"), "Launcher");
}

#[test]
fn parses_search_fixture() {
    let hits = parse_search(SEARCH.as_bytes()).expect("parse");
    assert_eq!(
        hits,
        vec![
            GameHit {
                id: 5254,
                name: "Half-Life 2".into()
            },
            GameHit {
                id: 9001,
                name: "Half-Life 2: Episode One".into()
            },
        ]
    );
}

#[test]
fn parses_grids_fixture_sorted_by_score() {
    let grids = parse_grids(GRIDS.as_bytes()).expect("parse");
    let ids: Vec<u64> = grids.iter().map(|grid| grid.id).collect();
    assert_eq!(ids, vec![12, 11, 13]);
    assert_eq!(grids[0].url, "https://cdn2.steamgriddb.com/grid/b.webp");
    assert_eq!(grids[0].score, 9);
}

#[test]
fn malformed_json_is_typed() {
    assert!(matches!(
        parse_search(b"nope"),
        Err(SgdbError::Malformed(_))
    ));
    assert!(matches!(
        parse_search(br#"{"success":false,"errors":["bad"]}"#),
        Err(SgdbError::Malformed(_))
    ));
}

#[test]
fn rejects_non_steamgriddb_image_hosts() {
    let s = Scratch::new();
    let dest = s.0.join("out.png");
    let cancel = celestina_core::CancellationToken::new();
    // The fake curl would write a marker if it were ever called.
    let curl = s.0.join("must-not-run");
    for url in [
        "http://cdn2.steamgriddb.com/grid/a.png",
        "https://evil.example/a.png",
        "https://steamgriddb.com.evil.example/a.png",
        "https://x.steamgriddb.com@evil.example/a.png",
        "https://evilsteamgriddb.com/a.png",
        "https://cdn2.steamgriddb.com:8443/a.png",
    ] {
        let result = fetch_image(&curl, url, &dest, &cancel);
        assert!(matches!(result, Err(SgdbError::Malformed(_))), "{url}");
    }
    assert!(allowed_image_url("https://cdn2.steamgriddb.com/grid/a.png"));
}

#[test]
fn search_reads_the_body_and_status() {
    let s = Scratch::new();
    let curl = s.curl(&SEARCH.replace('\n', ""), "200", 0);
    let hits = search(&curl, &key(), "Half-Life 2").expect("search");
    assert_eq!(hits.len(), 2);
    let curl = s.curl(&GRIDS.replace('\n', ""), "200", 0);
    assert_eq!(grids(&curl, &key(), 5254).expect("grids").len(), 3);
}

#[test]
fn status_401_is_rejected() {
    let s = Scratch::new();
    for status in ["401", "403"] {
        let curl = s.curl("{}", status, 0);
        assert!(matches!(
            search(&curl, &key(), "x"),
            Err(SgdbError::Rejected)
        ));
    }
    let curl = s.curl("{}", "404", 0);
    assert!(matches!(grids(&curl, &key(), 1), Err(SgdbError::NotFound)));
}

#[test]
fn resolve_failure_is_offline() {
    let s = Scratch::new();
    for code in [6, 7, 28] {
        let curl = s.curl("", "000", code);
        assert!(
            matches!(search(&curl, &key(), "x"), Err(SgdbError::Offline)),
            "{code}"
        );
    }
    let curl = s.curl("", "000", 63);
    assert!(matches!(
        search(&curl, &key(), "x"),
        Err(SgdbError::TooLarge)
    ));
}

#[test]
fn missing_curl_is_io() {
    let missing = Path::new("/nonexistent/curl");
    assert!(matches!(
        search(missing, &key(), "x"),
        Err(SgdbError::Io(_))
    ));
}

/// A curl that writes its argv, one word a line, to `args.txt`, then acts as
/// a successful API call and image download.
fn argv_curl(s: &Scratch) -> PathBuf {
    let path = s.0.join("curl");
    let script = format!(
        "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > '{}'\n\
         while [ $# -gt 0 ]; do [ \"$1\" = --output ] && out=\"$2\"; shift; done\n\
         [ -n \"$out\" ] && printf x > \"$out\"\ncat >/dev/null\nprintf '{{\"success\":true}}\\n200'\n",
        s.0.join("args.txt").display()
    );
    fs::write(&path, script).expect("write");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
    path
}

fn recorded(s: &Scratch) -> Vec<String> {
    fs::read_to_string(s.0.join("args.txt"))
        .expect("args")
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn api_call_starts_with_q_so_curlrc_is_not_read() {
    let s = Scratch::new();
    let curl = argv_curl(&s);
    let _ = search(&curl, &key(), "x");
    assert_eq!(recorded(&s).first().map(String::as_str), Some("-q"));
}

#[test]
fn image_fetch_starts_with_q_and_follows_no_redirect() {
    let s = Scratch::new();
    let curl = argv_curl(&s);
    let dest = s.0.join("out.png");
    let cancel = celestina_core::CancellationToken::new();
    fetch_image(&curl, "https://cdn2.steamgriddb.com/a.png", &dest, &cancel).expect("fetch");
    let args = recorded(&s);
    assert_eq!(args.first().map(String::as_str), Some("-q"));
    let at = args
        .iter()
        .position(|a| a == "--max-redirs")
        .expect("max-redirs");
    assert_eq!(args[at + 1], "0");
}
