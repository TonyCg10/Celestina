//! Berilo's vault against a local Vaultwarden (threat model 7): its own
//! accounts, the suite's rbw build and a test pinentry. Run on demand:
//!   BERILO_TEST_RBW_DIR=<dir with rbw, rbw-agent> \
//!   cargo test -p berilo --features vault-harness --test vault_harness

use std::{
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use berilo::{
    instance::Nonces,
    vault::{
        self,
        fill::{Seen, Target},
        panel::{Panel, Pick, Status},
        rbw::{Call, Env, Expected, Failure, Paths, Rbw},
    },
};
use berilo_engine::ViewId;

const PASSWORD: &str = "pw-correct-horse";

struct Vaultwarden {
    child: Child,
    url: String,
    database: PathBuf,
}

impl Drop for Vaultwarden {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> Result<u16, String> {
    let socket = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    socket
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| e.to_string())
}

fn start_vaultwarden(dir: &Path) -> Result<Vaultwarden, String> {
    let port = free_port()?;
    let data = dir.join("vw");
    std::fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let url = format!("http://127.0.0.1:{port}");
    let child = Command::new("vaultwarden")
        .env_clear()
        .env("DATA_FOLDER", &data)
        .env("ROCKET_ADDRESS", "127.0.0.1")
        .env("ROCKET_PORT", port.to_string())
        .env("SIGNUPS_ALLOWED", "true")
        // Every case logs in; the default burst (10 a minute) refuses the
        // later ones with a 429.
        .env("LOGIN_RATELIMIT_MAX_BURST", "100")
        .env("WEB_VAULT_ENABLED", "false")
        .env("DOMAIN", &url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("vaultwarden: {e}"))?;
    let vw = Vaultwarden {
        child,
        url,
        database: data.join("db.sqlite3"),
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            std::thread::sleep(Duration::from_millis(300));
            return Ok(vw);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("vaultwarden did not listen".into())
}

fn fixture(vw: &Vaultwarden, email: &str, kdf: &str, items: &str) -> Result<(), String> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/vault/fixture.py");
    let out = Command::new("python3")
        .arg("-I")
        .arg(script)
        .args([vw.url.as_str(), email, PASSWORD, kdf, items])
        .arg(&vw.database)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let told = String::from_utf8_lossy(&out.stderr);
        let last = told.trim_end().lines().last().unwrap_or_default();
        Err(format!("fixture failed for {email}: {last}"))
    }
}

/// One account's rbw profile in its own home.
struct Account {
    rbw: Rbw,
    expected: Expected,
    home: PathBuf,
}

impl Drop for Account {
    fn drop(&mut self) {
        // The agent this account started.
        let _ = self.rbw.run(&berilo::vault::rbw::Call::StopAgent, "");
    }
}

fn account(dir: &Path, vw: &Vaultwarden, rbw_dir: &Path, email: &str) -> Result<Account, String> {
    account_with(dir, vw, rbw_dir, email, "pinentry.py")
}

fn account_with(
    dir: &Path,
    vw: &Vaultwarden,
    rbw_dir: &Path,
    email: &str,
    pinentry: &str,
) -> Result<Account, String> {
    let home = dir.join(email);
    let run = home.join("run");
    std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700))
        .map_err(|e| e.to_string())?;
    std::fs::write(home.join("pin"), PASSWORD).map_err(|e| e.to_string())?;
    let pinentry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/vault")
        .join(pinentry);
    let paths = Paths {
        rbw: rbw_dir.join("rbw"),
        agent: rbw_dir.join("rbw-agent"),
        pinentry: pinentry.clone(),
    };
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let env = Env {
        vars: vec![
            ("HOME".into(), s(&home)),
            ("XDG_RUNTIME_DIR".into(), s(&run)),
            ("XDG_CONFIG_HOME".into(), s(&home.join("config"))),
            ("XDG_CACHE_HOME".into(), s(&home.join("cache"))),
            ("XDG_DATA_HOME".into(), s(&home.join("data"))),
        ],
    };
    let expected = Expected {
        email: email.into(),
        pinentry: s(&pinentry),
        base_url: Some(vw.url.clone()),
    };
    let rbw = Rbw::new(paths, env);
    vault::configure(&rbw, &expected, 900).map_err(|e| format!("configure: {e:?}"))?;
    Ok(Account {
        rbw,
        expected,
        home,
    })
}

fn login(a: &Account) -> Result<(), Failure> {
    a.rbw.run(&berilo::vault::rbw::Call::Login, "n").map(|_| ())
}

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

const ITEMS: &str = r#"[
 {"name":"Banco","user":"toni","password":"s3cr3t-banco","uris":["https://banco.example/login"],"totp":"JBSWY3DPEHPK3PXP"},
 {"name":"Paypal","user":"toni","password":"s3cr3t-pp","uris":["https://paypal.com"]},
 {"name":"Falso","user":"toni","password":"s3cr3t-falso","uris":["https://p\u0430ypal.com"]}
]"#;

fn check(name: &str, ok: bool, failures: &mut Vec<String>) {
    println!("{} {name}", if ok { "ok  " } else { "FAIL" });
    if !ok {
        failures.push(name.to_owned());
    }
}

fn run(dir: &Path, rbw_dir: &Path) -> Result<Vec<String>, String> {
    let vw = start_vaultwarden(dir)?;
    let mut failures = Vec::new();

    fixture(&vw, "argon@test.invalid", "argon2id", ITEMS)?;
    let a = account(dir, &vw, rbw_dir, "argon@test.invalid")?;
    check(
        "status_before_login_is_locked",
        vault::status(&a.rbw, Some(&a.expected)) == Status::Locked,
        &mut failures,
    );
    check(
        "argon2id_login_and_unlock",
        login(&a).is_ok()
            && vault::unlock(&a.rbw, &a.expected, &|c: &Call| a.rbw.run(c, "n")).is_ok(),
        &mut failures,
    );

    let items = vault::list(&a.rbw).unwrap_or_default();
    let mut panel = Panel::new(ViewId(1), Some(target("https://clientes.banco.example/")));
    panel.set_items(items.clone());
    let rows: Vec<String> = panel.rows().iter().map(|i| i.name.clone()).collect();
    check(
        "fill_matches_frame_origin_only",
        rows == ["Banco"],
        &mut failures,
    );
    let mut seen = Seen::default();
    seen.record(
        &items
            .iter()
            .find(|i| i.name == "Banco")
            .map(|i| i.id.clone())
            .unwrap_or_default(),
        "clientes.banco.example",
        "x",
    );
    let filled = match panel.choose(0, &seen) {
        Some(Pick::Fill { item, .. }) => {
            vault::password(&a.rbw, &item, &|c: &Call| a.rbw.run(c, "n")).ok()
        }
        _ => None,
    };
    check(
        "password_read_for_one_fill",
        filled.as_ref().and_then(|s| s.as_str()) == Some("s3cr3t-banco"),
        &mut failures,
    );
    let code = items
        .iter()
        .find(|i| i.name == "Banco")
        .and_then(|i| vault::code(&a.rbw, &i.id, &|c: &Call| a.rbw.run(c, "n")).ok());
    check(
        "one_time_code",
        code.as_ref()
            .and_then(|c| c.as_str())
            .is_some_and(|c| c.len() == 6),
        &mut failures,
    );

    let mut pp = Panel::new(ViewId(1), Some(target("https://paypal.com/")));
    pp.set_items(items.clone());
    let names: Vec<String> = pp.rows().iter().map(|i| i.name.clone()).collect();
    let mut fake = Panel::new(ViewId(1), Some(target("https://xn--pypal-4ve.com/")));
    fake.set_items(items.clone());
    let fake_names: Vec<String> = fake.rows().iter().map(|i| i.name.clone()).collect();
    check(
        "idn_lookalike_never_matches",
        names == ["Paypal"] && fake_names == ["Falso"],
        &mut failures,
    );

    check(
        "stale_item_id_refused",
        vault::password(
            &a.rbw,
            "00000000-0000-0000-0000-000000000000",
            &|c: &Call| a.rbw.run(c, "n"),
        )
        .err()
            == Some(Failure::BadData),
        &mut failures,
    );
    let wrong = vault::password(&a.rbw, "not-an-id", &|c: &Call| a.rbw.run(c, "n")).err();
    check(
        "no_secret_in_logs",
        wrong.is_some_and(|f| !format!("{f:?}").contains("s3cr3t")),
        &mut failures,
    );

    check(
        "session_lock_locks_vault",
        vault::lock(&a.rbw, None),
        &mut failures,
    );
    check(
        "locked_vault_offers_unlock_only",
        vault::status(&a.rbw, Some(&a.expected)) == Status::Locked
            && vault::list(&a.rbw).err() == Some(Failure::Locked),
        &mut failures,
    );

    let mut other = a.expected.clone();
    other.pinentry = "/tmp/elsewhere".into();
    check(
        "config_tampering_refused",
        vault::unlock(&a.rbw, &other, &|c: &Call| a.rbw.run(c, "n")).err()
            == Some(Failure::BadData),
        &mut failures,
    );

    std::fs::remove_file(a.home.join("pin")).map_err(|e| e.to_string())?;
    check(
        "cancelled_pinentry_keeps_locked",
        vault::unlock(&a.rbw, &a.expected, &|c: &Call| a.rbw.run(c, "n")).err()
            == Some(Failure::Cancelled),
        &mut failures,
    );

    fixture(
        &vw,
        "setup@test.invalid",
        "argon2id",
        r#"[{"name":"S","user":"u","password":"p","uris":["https://s.example"]}]"#,
    )?;
    let s = account(dir, &vw, rbw_dir, "setup@test.invalid")?;
    check(
        "settings_connect_logs_in",
        vault::connect(&s.rbw, &s.expected, 300, &|call| s.rbw.run(call, "n")).is_ok()
            && vault::list(&s.rbw).map(|l| l.len()) == Ok(1),
        &mut failures,
    );
    let cache = s.home.join("cache/rbw-berilo");
    let copies = || {
        cache.read_dir().map_or(0, |d| {
            d.filter_map(Result::ok)
                .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                .count()
        })
    };
    let had_copy = copies() > 0;
    let gone = vault::disconnect(&s.rbw, None);
    check(
        "disconnect_purges_local_copy",
        had_copy && gone && vault::list(&s.rbw).is_err() && copies() == 0,
        &mut failures,
    );

    fixture(
        &vw,
        "pbkdf@test.invalid",
        "pbkdf2",
        r#"[{"name":"X","user":"u","password":"p","uris":["https://x.example"]}]"#,
    )?;
    let p = account(dir, &vw, rbw_dir, "pbkdf@test.invalid")?;
    check(
        "pbkdf2_login_and_list",
        login(&p).is_ok() && vault::list(&p.rbw).map(|l| l.len()) == Ok(1),
        &mut failures,
    );

    fixture(&vw, "weak@test.invalid", "pbkdf2-weak", "[]")?;
    let w = account(dir, &vw, rbw_dir, "weak@test.invalid")?;
    check(
        "weak_kdf_refused_at_login",
        login(&w).err() == Some(Failure::WeakKdf),
        &mut failures,
    );

    fixture(
        &vw,
        "macless@test.invalid",
        "argon2id",
        r#"[{"name":"M","user":"u","password":"p","uris":["https://m.example"],"macless":true}]"#,
    )?;
    let m = account(dir, &vw, rbw_dir, "macless@test.invalid")?;
    let listed = login(&m).and_then(|()| vault::list(&m.rbw));
    check(
        "macless_cipherstring_rejected",
        !listed
            .as_ref()
            .is_ok_and(|l| l.iter().any(|i| i.name == "M")),
        &mut failures,
    );
    nonce_case(dir, &vw, rbw_dir, &mut failures)?;
    Ok(failures)
}

/// One `rbw unlock` that prompts twice (a wrong password, then the retry)
/// under one nonce, asked over Berilo's own channel as `berilo-pinentry`
/// asks: both prompts pass while the call runs, none after it.
fn nonce_case(
    dir: &Path,
    vw: &Vaultwarden,
    rbw_dir: &Path,
    failures: &mut Vec<String>,
) -> Result<(), String> {
    let email = "nonce@test.invalid";
    fixture(
        vw,
        email,
        "argon2id",
        r#"[{"name":"N","user":"u","password":"p","uris":["https://n.example"]}]"#,
    )?;
    let n = account_with(dir, vw, rbw_dir, email, "pinentry_nonce.py")?;
    let nonces = Nonces::default();
    berilo::instance::listen(&n.home.join("run"), nonces.clone(), |_| true)
        .map_err(|e| format!("listen: {e}"))?;
    let login = vault::nonce().ok_or("no nonce")?;
    let logged_in = {
        let _allowed = nonces.allow(&login, email);
        n.rbw.run(&Call::Login, &login).is_ok()
    };
    let locked = vault::lock(&n.rbw, None);
    std::fs::write(n.home.join("wrong-first"), "").map_err(|e| e.to_string())?;
    let nonce = vault::nonce().ok_or("no nonce")?;
    let unlocked = {
        let _allowed = nonces.allow(&nonce, email);
        vault::unlock(&n.rbw, &n.expected, &|c: &Call| n.rbw.run(c, &nonce)).is_ok()
    };
    let asks = || std::fs::read_to_string(n.home.join("asks")).unwrap_or_default();
    check(
        "nonce_answers_every_prompt_of_its_call",
        logged_in && locked && unlocked && asks() == "yes\nyes\nyes\n",
        failures,
    );
    let locked = vault::lock(&n.rbw, None);
    let late = vault::unlock(&n.rbw, &n.expected, &|c: &Call| n.rbw.run(c, &nonce)).err();
    check(
        "nonce_refused_after_its_call",
        locked && late == Some(Failure::Cancelled) && asks().ends_with("no\n"),
        failures,
    );
    Ok(())
}

fn main() -> std::process::ExitCode {
    let Some(rbw_dir) = std::env::var_os("BERILO_TEST_RBW_DIR").map(PathBuf::from) else {
        eprintln!("BERILO_TEST_RBW_DIR is not set: build berilo/rbw/build.sh first");
        return std::process::ExitCode::FAILURE;
    };
    let dir = std::env::temp_dir().join(format!("berilo-vault-{}", std::process::id()));
    let result = run(&dir, &rbw_dir);
    let _ = std::fs::remove_dir_all(&dir);
    match result {
        Ok(f) if f.is_empty() => std::process::ExitCode::SUCCESS,
        Ok(f) => {
            eprintln!("failed: {}", f.join(", "));
            std::process::ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("harness error: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
