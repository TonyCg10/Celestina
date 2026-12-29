//! The suite rbw's own password against the local Vaultwarden: setting it,
//! unlocking with it, and everything that must delete it.

use std::{fs, os::unix::fs::PermissionsExt, path::Path, path::PathBuf};

use serde_json::Value;

use super::{account_with, check, fixture, items::Vault, login, vault, Vaultwarden, PASSWORD};

const EMAIL: &str = "own@test.invalid";
/// Eight characters, nine bytes.
const OWN: &str = "ownkeyß8";
const WRONG: &str = "not-this-one";
const ITEMS: &str = r#"[
 {"name":"Simple","user":"ana","password":"s3cr3t-uno","uris":["https://simple.example"]},
 {"name":"Guarded","user":"ana","password":"s3cr3t-dos","reprompt":1},
 {"name":"Team","user":"org","password":"s3cr3t-org","org":true}
]"#;

const ASK_MASTER: &str = "Master Password|";
const ASK_OWN: &str = "Own Password|";
const ASK_NEW: &str = "New Own Password|";
const ASK_AGAIN: &str = "Repeat Own Password|";

fn wrong(attempt: u32) -> String {
    format!("Own Password|Own password is incorrect. Try again. (attempt {attempt}/5)")
}

impl Vault<'_> {
    fn blob(&self) -> PathBuf {
        self.account.home.join("cache/rbw-berilo/own.json")
    }

    /// Runs `args` with the pinentry answering `answers`: whether it worked,
    /// its standard error and the prompts it caused.
    fn ask(&self, args: &[&str], answers: &[&str]) -> Result<Asked, String> {
        let home = &self.account.home;
        let lines: String = answers.iter().map(|a| format!("{a}\n")).collect();
        fs::write(home.join("answers"), lines).map_err(|e| e.to_string())?;
        fs::write(home.join("prompts"), "").map_err(|e| e.to_string())?;
        let out = self.run(args, None)?;
        let prompts = fs::read_to_string(home.join("prompts")).map_err(|e| e.to_string())?;
        Ok(Asked {
            ok: out.status.success() && out.stdout.is_empty(),
            told: String::from_utf8_lossy(&out.stderr).into_owned(),
            prompts: prompts.lines().map(str::to_owned).collect(),
        })
    }

    /// Opens the vault with the master password and sets the own one.
    fn set(&self, args: &[&str]) -> Result<(), String> {
        let opened = self.ask(&["unlock"], &[PASSWORD])?;
        let set = self.ask(args, &[PASSWORD, OWN, OWN])?;
        if opened.ok && set.ok && set.prompts == [ASK_MASTER, ASK_NEW, ASK_AGAIN] {
            Ok(())
        } else {
            Err(format!("{args:?}: {} {:?}", set.told, set.prompts))
        }
    }

    fn unlock_own(&self, answers: &[&str]) -> Result<Asked, String> {
        self.text(&["lock"])?;
        self.ask(&["unlock", "--own"], answers)
    }

    fn state(&self) -> Result<String, String> {
        self.text(&["own", "status"])
    }

    /// The count of tries on disk.
    fn attempts(&self) -> Result<Value, String> {
        let text = fs::read(self.blob()).map_err(|e| e.to_string())?;
        let json: Value = serde_json::from_slice(&text).map_err(|e| e.to_string())?;
        Ok(json["attempts"].clone())
    }

    fn open(&self) -> Result<bool, String> {
        Ok(self.run(&["unlocked"], None)?.status.success())
    }

    fn password(&self, name: &str) -> Result<String, String> {
        self.text(&["item", "get", &self.id(name)?, "password"])
    }
}

struct Asked {
    ok: bool,
    told: String,
    prompts: Vec<String>,
}

type Case = fn(&Vault) -> Result<bool, String>;

const CASES: &[(&str, Case)] = &[
    ("own_password_needs_an_open_vault_and_the_master", guarded),
    ("short_password_is_refused", short),
    ("own_unlock_opens_the_vault", opens),
    ("blob_is_0600_and_has_no_plain_key", blob),
    ("reprompt_item_still_asks_master", reprompt),
    ("organisation_joined_later_opens_too", joined),
    ("try_is_refused_when_the_count_cannot_be_written", counted),
    ("use_master_ends_the_call_and_counts_no_try", use_master),
    ("fifth_wrong_try_deletes_the_blob", fifth),
    ("own_remove_deletes_both_kinds", removed),
    ("memory_blob_dies_with_the_agent", memory),
    ("disconnect_deletes_the_blob", disconnect),
    ("master_change_deletes_the_blob", master_change),
];

pub fn run(
    dir: &Path,
    server: &Vaultwarden,
    rbw_dir: &Path,
    failures: &mut Vec<String>,
) -> Result<(), String> {
    fixture(server, EMAIL, "argon2id", ITEMS)?;
    let account = account_with(dir, server, rbw_dir, EMAIL, "pinentry_own.py")?;
    let vault = Vault {
        account: &account,
        server,
    };
    for (name, case) in CASES {
        // Every case starts logged in; one of them disconnects.
        fs::write(account.home.join("answers"), PASSWORD).map_err(|e| e.to_string())?;
        login(&account).map_err(|e| format!("own login: {e:?}"))?;
        let passed = case(&vault).unwrap_or_else(|e| {
            println!("     {name}: {e}");
            false
        });
        check(name, passed, failures);
    }
    Ok(())
}

fn guarded(v: &Vault) -> Result<bool, String> {
    v.text(&["lock"])?;
    let locked = v.ask(&["own", "set"], &[PASSWORD, OWN, OWN])?;
    let none = v.unlock_own(&[OWN])?;
    let opened = v.ask(&["unlock"], &[PASSWORD])?;
    let other = v.ask(&["own", "set"], &[WRONG, WRONG, WRONG, OWN, OWN])?;
    let cancelled = v.ask(&["own", "set"], &[PASSWORD, OWN, "-"])?;
    Ok(!locked.ok
        && locked.told.contains("agent is locked")
        && locked.prompts.is_empty()
        && !none.ok
        && none.told.contains("no own password is set")
        && none.prompts.is_empty()
        && opened.ok
        && !other.ok
        && other.prompts.len() == 3
        && !cancelled.ok
        && cancelled.told.contains("pinentry cancelled")
        && v.state()? == "none"
        && !v.blob().exists())
}

fn short(v: &Vault) -> Result<bool, String> {
    // Seven characters, eight bytes.
    let short = v.ask(&["own", "set"], &[PASSWORD, "ownkeyß", "", "1234567"])?;
    let too_short = "New Own Password|own password too short";
    let other = v.ask(
        &["own", "set"],
        &[PASSWORD, OWN, WRONG, OWN, WRONG, OWN, WRONG],
    )?;
    let again = v.ask(&["own", "set"], &[PASSWORD, "1234567", OWN, OWN])?;
    let kept = v.blob().exists();
    v.text(&["own", "remove"])?;
    Ok(!short.ok
        && short.told.contains("own password too short")
        && short.prompts == [ASK_MASTER, ASK_NEW, too_short, too_short]
        && !other.ok
        && other.told.contains("own passwords do not match")
        && other.prompts[3] == "New Own Password|own passwords do not match"
        && again.ok
        && again.prompts == [ASK_MASTER, ASK_NEW, too_short, ASK_AGAIN]
        && kept)
}

fn opens(v: &Vault) -> Result<bool, String> {
    v.set(&["own", "set"])?;
    let missed = v.unlock_own(&[WRONG, OWN])?;
    let read = v.password("Simple")? == "s3cr3t-uno" && v.password("Team")? == "s3cr3t-org";
    // The right one started the count again.
    let next = v.unlock_own(&[OWN])?;
    // The agent is another one after this, as after a restart.
    v.text(&["stop-agent"])?;
    let restarted = v.ask(&["unlock", "--own"], &[OWN])?;
    let master = v.text(&["lock"]).and(v.ask(&["unlock"], &[PASSWORD]))?;
    Ok(missed.ok
        && missed.prompts == [ASK_OWN.to_owned(), wrong(2)]
        && read
        && next.ok
        && next.prompts == [ASK_OWN]
        && restarted.ok
        && v.open()?
        && master.prompts == [ASK_MASTER]
        && v.state()? == "disk")
}

fn blob(v: &Vault) -> Result<bool, String> {
    let bytes = fs::read(v.blob()).map_err(|e| e.to_string())?;
    let mode = fs::metadata(v.blob()).map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let hex = String::from_utf8(v.server("key", "-")?).map_err(|e| e.to_string())?;
    let key: Vec<u8> = (0..128)
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect();
    if key.len() != 64 {
        return Err("the fixture told no key".into());
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let encoded = json["keys"].as_str().unwrap_or_default();
    let holds = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    // In base64 only a start at a multiple of three bytes looks the same.
    let plain = holds(&key[..16])
        || holds(&key[32..48])
        || text.contains(&hex[..32])
        || text.contains(&hex[64..96])
        || (0..3).any(|skip| text.contains(&base64(&key[skip..skip + 24])));
    Ok(mode.permissions().mode() & 0o777 == 0o600
        && !plain
        && !text.contains(OWN)
        && !text.contains(PASSWORD)
        && encoded.starts_with("2.")
        && encoded.matches('|').count() == 2
        && json["kdf"] == serde_json::json!({"memory": 65536, "iterations": 3, "parallelism": 4})
        && json["attempts"] == 0
        && json["email"] == EMAIL)
}

/// Enough of base64 for whole groups of three bytes.
fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let group = |c: &[u8]| c.iter().fold(0, |n, b| n << 8 | usize::from(*b));
    bytes
        .chunks_exact(3)
        .map(group)
        .flat_map(|n| [18, 12, 6, 0].map(|shift| char::from(DIGITS[n >> shift & 63])))
        .collect()
}

fn reprompt(v: &Vault) -> Result<bool, String> {
    let opened = v.unlock_own(&[OWN])?;
    let id = v.id("Guarded")?;
    let read = ["item", "get", &id, "password"];
    // The own password does not answer for the master one.
    let refused = v.ask(&read, &[OWN, OWN, OWN])?;
    fs::write(v.account.home.join("answers"), PASSWORD).map_err(|e| e.to_string())?;
    Ok(opened.ok
        && !refused.ok
        && refused.prompts.len() == 3
        && refused.prompts[0] == ASK_MASTER
        && v.text(&read)? == "s3cr3t-dos")
}

fn joined(v: &Vault) -> Result<bool, String> {
    v.server("join", "Late team")?;
    v.text(&["sync"])?;
    let opened = v.unlock_own(&[OWN])?;
    Ok(opened.ok && v.password("Late team")? == "s3cr3t-join" && v.state()? == "disk")
}

fn counted(v: &Vault) -> Result<bool, String> {
    let blob = v.blob();
    let dir = blob.parent().ok_or("no directory")?;
    let mode = |m| fs::set_permissions(dir, fs::Permissions::from_mode(m));
    v.text(&["lock"])?;
    mode(0o500).map_err(|e| e.to_string())?;
    let tried = v.ask(&["unlock", "--own"], &[OWN]);
    mode(0o700).map_err(|e| e.to_string())?;
    Ok(!tried?.ok && !v.open()? && v.unlock_own(&[OWN])?.ok)
}

fn use_master(v: &Vault) -> Result<bool, String> {
    let left = v.unlock_own(&[WRONG, "!", OWN])?;
    let counted = v.attempts()? == 1 && !v.open()?;
    // The same answer to a prompt that has no such button is just an error.
    let master = v.ask(&["unlock"], &["!"])?;
    let opened = v.ask(&["unlock"], &[PASSWORD])?;
    let set = v.ask(&["own", "set"], &[PASSWORD, "!"])?;
    let kept = v.attempts()? == 1;
    let own = v.unlock_own(&[OWN])?;
    Ok(!left.ok
        && left.told.contains("use-master")
        && left.prompts == [ASK_OWN.to_owned(), wrong(2)]
        && counted
        && !master.ok
        && !master.told.contains("use-master")
        && opened.ok
        && !set.ok
        && !set.told.contains("use-master")
        && kept
        && own.ok
        && v.attempts()? == 0)
}

fn fifth(v: &Vault) -> Result<bool, String> {
    let two = v.unlock_own(&[WRONG, WRONG, "-"])?;
    let counted = v.attempts()? == 2;
    // Neither a new call nor a new agent starts the count again.
    v.text(&["stop-agent"])?;
    let more = v.ask(&["unlock", "--own"], &[WRONG, WRONG, WRONG, OWN])?;
    let gone = !v.blob().exists() && v.state()? == "none" && !v.open()?;
    let after = v.ask(&["unlock", "--own"], &[OWN])?;
    let master = v.ask(&["unlock"], &[PASSWORD])?;
    Ok(!two.ok
        && two.told.contains("pinentry cancelled")
        && counted
        && !more.ok
        && more.told.contains("own-gone")
        && more.prompts == [wrong(3), wrong(4), wrong(5)]
        && gone
        && !after.ok
        && after.told.contains("no own password is set")
        && after.prompts.is_empty()
        && master.ok)
}

fn removed(v: &Vault) -> Result<bool, String> {
    v.set(&["own", "set"])?;
    let disk = v.state()?;
    v.text(&["own", "remove"])?;
    let gone = !v.blob().exists() && v.state()? == "none";
    v.set(&["own", "set", "--memory"])?;
    let memory = v.state()?;
    v.text(&["own", "remove"])?;
    let twice = v.ask(&["own", "remove"], &[])?;
    Ok(disk == "disk" && gone && memory == "memory" && twice.ok && v.state()? == "none")
}

fn memory(v: &Vault) -> Result<bool, String> {
    v.set(&["own", "set"])?;
    // Asking for the memory kind leaves nothing on disk.
    v.set(&["own", "set", "--memory"])?;
    let file = v.blob().exists();
    let opened = v.unlock_own(&[WRONG, OWN])?;
    let kept = v.state()? == "memory" && v.password("Simple")? == "s3cr3t-uno";
    v.text(&["stop-agent"])?;
    let after = v.ask(&["unlock", "--own"], &[OWN])?;
    let none = v.state()? == "none";
    // The five tries count here too.
    v.set(&["own", "set", "--memory"])?;
    let spent = v.unlock_own(&[WRONG; 5])?;
    Ok(!file
        && opened.ok
        && opened.prompts == [ASK_OWN.to_owned(), wrong(2)]
        && kept
        && !after.ok
        && none
        && spent.told.contains("own-gone")
        && spent.prompts.len() == 5
        && v.state()? == "none")
}

fn disconnect(v: &Vault) -> Result<bool, String> {
    v.set(&["own", "set"])?;
    let had = v.blob().exists();
    Ok(had && vault::disconnect(&v.account.rbw, None) && !v.blob().exists())
}

fn master_change(v: &Vault) -> Result<bool, String> {
    let database = v.server.database.to_string_lossy().into_owned();
    v.set(&["own", "set"])?;
    // A sync that brings no other key keeps it.
    v.text(&["sync"])?;
    let kept = v.state()? == "disk";
    v.server("rekey", &database)?;
    v.text(&["sync"])?;
    let gone = !v.blob().exists() && v.state()? == "none";
    let after = v.unlock_own(&[OWN])?;
    let new = format!("{PASSWORD}-nueva");
    let opened = v.ask(&["unlock"], &[&new])?;
    let set = v.ask(&["own", "set", "--memory"], &[&new, OWN, OWN])?;
    let memory = v.state()? == "memory";
    v.server("rekey", &database)?;
    v.text(&["sync"])?;
    Ok(kept
        && gone
        && after.told.contains("no own password is set")
        && opened.ok
        && set.ok
        && memory
        && v.state()? == "none")
}
