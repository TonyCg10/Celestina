//! The suite rbw's `item` commands against the local Vaultwarden: edits that
//! keep what they do not change, trash, history, creation. The calls run
//! `rbw` directly, with the environment Berilo gives it.

use std::{
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

use serde_json::{json, Value};

use super::{account, check, fixture, login, Account, Vaultwarden, PASSWORD};

const EMAIL: &str = "items@test.invalid";
const SEED: &str = "JBSWY3DPEHPK3PXP";
const ITEMS: &str = r#"[
 {"name":"Completo","user":"toni","password":"s3cr3t-viejo","uris":["https://banco.example/login","https://otro.example"],
  "totp":"JBSWY3DPEHPK3PXP","notes":"nota","folder":"Casa","favorite":true,"reprompt":1,"own_key":true,
  "passkey":true,"attachment":true,
  "fields":[{"type":0,"name":"pin","value":"1234"},{"type":1,"name":"clave","value":"oculta"},
            {"type":2,"name":"activo","value":"true"},{"type":3,"name":"enlace","linkedId":100}]},
 {"name":"Simple","user":"ana","password":"s3cr3t-uno","uris":["https://simple.example"],"totp":"JBSWY3DPEHPK3PXP"},
 {"name":"Equipo","user":"org","password":"s3cr3t-org","uris":["https://org.example"],"org":true}
]"#;

pub(super) struct Vault<'a> {
    pub account: &'a Account,
    pub server: &'a Vaultwarden,
}

impl Vault<'_> {
    pub fn run(&self, args: &[&str], input: Option<&str>) -> Result<Output, String> {
        let home = &self.account.home;
        let paths = self.account.rbw.paths();
        let mut child = Command::new(&paths.rbw)
            .args(args)
            .env_clear()
            .env("HOME", home)
            .env("XDG_RUNTIME_DIR", home.join("run"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("RBW_PROFILE", "berilo")
            .env("RBW_AGENT", &paths.agent)
            .env("PATH", "/usr/bin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            // A command that reads nothing may be gone already.
            let _ = stdin.write_all(input.unwrap_or_default().as_bytes());
        }
        child.wait_with_output().map_err(|e| e.to_string())
    }

    /// Standard output of a call that must succeed, without its line end.
    pub fn text(&self, args: &[&str]) -> Result<String, String> {
        text(args, &self.run(args, None)?)
    }

    fn json(&self, args: &[&str]) -> Result<Value, String> {
        serde_json::from_str(&self.text(args)?).map_err(|e| format!("{args:?}: {e}"))
    }

    fn try_save(&self, request: &Value) -> Result<Output, String> {
        self.run(&["item", "save"], Some(&request.to_string()))
    }

    /// Saves and returns the item's id.
    fn save(&self, request: &Value) -> Result<String, String> {
        let out = text(&["item", "save"], &self.try_save(request)?)?;
        serde_json::from_str::<Value>(&out)
            .ok()
            .and_then(|v| Some(v.get("id")?.as_str()?.to_owned()))
            .ok_or_else(|| "item save: no id".into())
    }

    /// Saves `changes` over the item's present revision.
    fn edit(&self, id: &str, kind: &str, changes: &Value) -> Result<String, String> {
        let revision = self.json(&["item", "meta", id])?["revision"].clone();
        self.save(&json!({"id": id, "type": kind, "revision": revision, "changes": changes}))
    }

    fn list(&self) -> Result<Vec<Value>, String> {
        let list = self.json(&["item", "list"])?;
        list.as_array().cloned().ok_or_else(|| "no list".into())
    }

    fn find(&self, name: &str) -> Result<Value, String> {
        let list = self.list()?;
        list.into_iter()
            .find(|i| i["name"] == name)
            .ok_or_else(|| format!("{name} is not listed"))
    }

    pub fn id(&self, name: &str) -> Result<String, String> {
        let item = self.find(name)?;
        Ok(item["id"].as_str().unwrap_or_default().to_owned())
    }

    /// One of the fixture's modes on this account; what it printed.
    pub fn server(&self, what: &str, arg: &str) -> Result<Vec<u8>, String> {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/vault/fixture.py");
        let out = Command::new("python3")
            .arg("-I")
            .arg(script)
            .args([self.server.url.as_str(), &self.account.expected.email])
            .args([PASSWORD, "argon2id", what, arg])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(format!("fixture {what} failed"))
        }
    }

    /// The item as the server answers it, encrypted, without the download
    /// links that change with every answer.
    fn raw(&self, id: &str) -> Result<Value, String> {
        let mut raw: Value =
            serde_json::from_slice(&self.server("get", id)?).map_err(|e| e.to_string())?;
        for a in raw["attachments"].as_array_mut().into_iter().flatten() {
            a["url"] = Value::Null;
        }
        Ok(raw)
    }
}

fn text(args: &[&str], out: &Output) -> Result<String, String> {
    if !out.status.success() {
        let told = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{args:?} failed: {}", told.trim_end()));
    }
    let mut text = String::from_utf8(out.stdout.clone()).map_err(|e| e.to_string())?;
    if text.ends_with('\n') {
        text.pop();
    }
    Ok(text)
}

fn refused(out: &Output, with: &str) -> bool {
    !out.status.success()
        && out.stdout.is_empty()
        && String::from_utf8_lossy(&out.stderr).contains(with)
}

/// Whether two raw items are equal but for the revision and the keys at the
/// JSON pointers in `except`, there or not.
fn same_but(before: &Value, after: &Value, except: &[&str]) -> bool {
    let (mut before, mut after) = (before.clone(), after.clone());
    for path in except.iter().chain(&["/revisionDate"]) {
        let (parent, key) = path.rsplit_once('/').unwrap_or_default();
        for side in [&mut before, &mut after] {
            if let Some(object) = side.pointer_mut(parent).and_then(Value::as_object_mut) {
                object.remove(key);
            }
        }
    }
    before == after
}

type Case = fn(&Vault) -> Result<bool, String>;

const CASES: &[(&str, Case)] = &[
    ("suite_level_is_told", suite),
    ("item_list_and_meta_tell_every_item", list_and_meta),
    (
        "edit_keeps_passkey_attachment_favorite_reprompt_and_key",
        edit_keeps,
    ),
    ("custom_fields_not_sent_survive", custom_fields),
    ("reprompt_guards_reads_and_never_a_save", reprompt),
    ("stale_revision_writes_nothing", stale),
    ("history_moves_only_with_password", history),
    ("organisation_item_keeps_its_key", organisation),
    ("trash_then_restore", trash_then_restore),
    ("stock_list_hides_trash", stock_hides_trash),
    ("create_each_type_roundtrips", create_each),
    ("one_time_seed_never_printed", seed_kept),
    ("bad_request_tells_no_secret", bad_request),
    ("locked_vault_refuses_items_unasked", locked),
];

pub fn run(
    dir: &Path,
    server: &Vaultwarden,
    rbw_dir: &Path,
    failures: &mut Vec<String>,
) -> Result<(), String> {
    fixture(server, EMAIL, "argon2id", ITEMS)?;
    let account = account(dir, server, rbw_dir, EMAIL)?;
    login(&account).map_err(|e| format!("items login: {e:?}"))?;
    let vault = Vault {
        account: &account,
        server,
    };
    vault.text(&["unlock"])?;
    for (name, case) in CASES {
        let passed = case(&vault).unwrap_or_else(|e| {
            println!("     {name}: {e}");
            false
        });
        check(name, passed, failures);
    }
    Ok(())
}

fn suite(v: &Vault) -> Result<bool, String> {
    Ok(v.text(&["suite"])? == "berilo-2")
}

fn list_and_meta(v: &Vault) -> Result<bool, String> {
    let item = v.find("Completo")?;
    let id = v.id("Completo")?;
    let listed = item
        == json!({"id": id, "type": "Login", "name": "Completo", "user": "toni",
            "uris": ["https://banco.example/login", "https://otro.example"],
            "folder": "Casa", "favorite": true, "deleted": null});
    let meta = v.json(&["item", "meta", &id])?;
    let raw = v.raw(&id)?;
    Ok(listed
        && v.list()?.len() == 3
        && meta["revision"] == raw["revisionDate"]
        && meta["edited"] == raw["revisionDate"]
        && meta["fields"] == json!(["name", "notes", "username", "password", "totp", "uris"])
        && meta["history"] == 0
        && meta["custom"]
            == json!([{"name": "pin", "hidden": false}, {"name": "clave", "hidden": true},
                {"name": "activo", "hidden": false}, {"name": "enlace", "hidden": false}])
        && v.json(&["item", "folders"])? == json!(["Casa"])
        && v.text(&["item", "get", &id, "uris"])?
            == "https://banco.example/login\nhttps://otro.example"
        && v.text(&["item", "get", &id, "custom:1"])? == "oculta")
}

fn edit_keeps(v: &Vault) -> Result<bool, String> {
    let id = v.id("Completo")?;
    let before = v.raw(&id)?;
    let seeded = before["favorite"] == true
        && before["reprompt"] == 1
        && before["key"].is_string()
        && before["attachments"]
            .as_array()
            .is_some_and(|a| a.len() == 1)
        && before["login"]["fido2Credentials"]
            .as_array()
            .is_some_and(|a| a.len() == 1);
    v.edit(&id, "Login", &json!({"name": "Completo 2"}))?;
    let renamed = v.raw(&id)?;
    let name_only = same_but(&before, &renamed, &["/name"]) && renamed["name"] != before["name"];
    v.edit(
        &id,
        "Login",
        &json!({"name": "Completo", "password": "s3cr3t-nuevo", "notes": "one\ntwo\n",
            "uris": ["https://nuevo.example", "https://otro.example"]}),
    )?;
    let after = v.raw(&id)?;
    let rest = same_but(
        &before,
        &after,
        &[
            "/name",
            "/notes",
            "/passwordHistory",
            "/login/password",
            "/login/passwordRevisionDate",
            "/login/uri",
            "/login/uris/0/uri",
            "/login/uris/0/uriChecksum",
        ],
    );
    let uri = &after["login"]["uris"][0];
    Ok(seeded
        && name_only
        && rest
        && uri["match"] == 1
        && uri["uriChecksum"].is_string()
        && uri["uriChecksum"] != before["login"]["uris"][0]["uriChecksum"]
        && v.text(&["item", "get", &id, "password"])? == "s3cr3t-nuevo"
        && v.text(&["item", "get", &id, "notes"])? == "one\ntwo\n"
        && v.text(&["item", "history", &id, "0"])? == "s3cr3t-viejo")
}

fn custom_fields(v: &Vault) -> Result<bool, String> {
    let id = v.id("Completo")?;
    let before = v.raw(&id)?;
    v.edit(
        &id,
        "Login",
        &json!({"custom": [{"from": 3}, {"from": 1, "name": "clave 2"}, {"from": 2},
            {"name": "nuevo", "value": "v", "hidden": true}]}),
    )?;
    let after = v.raw(&id)?;
    let (old, new) = (&before["fields"], &after["fields"]);
    Ok(new.as_array().is_some_and(|f| f.len() == 4)
        && new[0] == old[3]
        && new[1]["value"] == old[1]["value"]
        && new[1]["type"] == 1
        && new[2] == old[2]
        && new[3]["type"] == 1
        && v.text(&["item", "get", &id, "custom:1"])? == "oculta"
        && v.text(&["item", "get", &id, "custom:3"])? == "v"
        && v.json(&["item", "meta", &id])?["custom"][1]
            == json!({"name": "clave 2", "hidden": true}))
}

/// Without its `pin` file the test pinentry cancels: what prompts, fails.
fn reprompt(v: &Vault) -> Result<bool, String> {
    let id = v.id("Completo")?;
    let pin = v.account.home.join("pin");
    let cancelled = |args: &[&str]| -> Result<bool, String> {
        Ok(refused(&v.run(args, None)?, "pinentry cancelled"))
    };
    let guarded = || -> Result<bool, String> {
        Ok(cancelled(&["item", "get", &id, "password"])?
            && cancelled(&["item", "get", &id, "totp"])?
            && cancelled(&["item", "get", &id, "custom:1"])?
            && cancelled(&["item", "history", &id, "0"])?
            && v.text(&["item", "get", &id, "username"])? == "toni")
    };
    std::fs::remove_file(&pin).map_err(|e| e.to_string())?;
    let outcome = (|| {
        let listed = v.list().is_ok() && guarded()?;
        v.edit(&id, "Login", &json!({"password": "s3cr3t-nuevo"}))?;
        v.text(&["item", "trash", &id])?;
        let trashed = guarded()?;
        v.text(&["item", "restore", &id])?;
        Ok(listed && trashed)
    })();
    std::fs::write(&pin, PASSWORD).map_err(|e| e.to_string())?;
    outcome
}

fn stale(v: &Vault) -> Result<bool, String> {
    let id = v.id("Simple")?;
    let revision = v.json(&["item", "meta", &id])?["revision"].clone();
    v.server("touch", &id)?;
    let before = v.raw(&id)?;
    let request = json!({"id": id, "type": "Login", "revision": revision,
        "changes": {"name": "Perdido", "folder": "Tampoco"}});
    let out = v.try_save(&request)?;
    let mut unsaid = request;
    unsaid["revision"] = Value::Null;
    let blind = v.try_save(&unsaid)?;
    v.text(&["sync"])?;
    Ok(refused(&out, "changed")
        && refused(&blind, "revision")
        && v.raw(&id)? == before
        && v.json(&["item", "folders"])? == json!(["Casa"]))
}

fn history(v: &Vault) -> Result<bool, String> {
    let id = v.id("Simple")?;
    let count =
        || -> Result<Value, String> { Ok(v.json(&["item", "meta", &id])?["history"].clone()) };
    v.edit(&id, "Login", &json!({"name": "Simple", "username": "eva"}))?;
    let after_name = count()?;
    v.edit(&id, "Login", &json!({"password": "s3cr3t-uno"}))?;
    let after_same = count()?;
    let unmoved = v.raw(&id)?["login"]["passwordRevisionDate"].is_null();
    v.edit(&id, "Login", &json!({"password": "s3cr3t-dos"}))?;
    let first = count()?;
    v.edit(&id, "Login", &json!({"password": "s3cr3t-tres"}))?;
    Ok(after_name == 0
        && after_same == 0
        && unmoved
        && first == 1
        && count()? == 2
        && v.raw(&id)?["login"]["passwordRevisionDate"].is_string()
        && v.text(&["item", "history", &id, "0"])? == "s3cr3t-dos"
        && v.text(&["item", "history", &id, "1"])? == "s3cr3t-uno"
        && !v
            .run(&["item", "history", &id, "2"], None)?
            .status
            .success())
}

fn organisation(v: &Vault) -> Result<bool, String> {
    let id = v.id("Equipo")?;
    let before = v.raw(&id)?;
    v.edit(
        &id,
        "Login",
        &json!({"username": "otra", "password": "s3cr3t-org2"}),
    )?;
    let after = v.raw(&id)?;
    Ok(before["organizationId"].is_string()
        && after["organizationId"] == before["organizationId"]
        && after["collectionIds"] == before["collectionIds"]
        && v.text(&["item", "get", &id, "username"])? == "otra"
        && v.text(&["item", "get", &id, "password"])? == "s3cr3t-org2")
}

fn trash_then_restore(v: &Vault) -> Result<bool, String> {
    let id = v.id("Simple")?;
    let before = v.raw(&id)?;
    v.text(&["item", "trash", &id])?;
    let trashed = v.raw(&id)?;
    let flagged = v.find("Simple")?["deleted"] == trashed["deletedDate"];
    v.text(&["item", "restore", &id])?;
    let after = v.raw(&id)?;
    Ok(trashed["deletedDate"].is_string()
        && flagged
        && v.find("Simple")?["deleted"].is_null()
        && same_but(&before, &after, &[]))
}

fn stock_hides_trash(v: &Vault) -> Result<bool, String> {
    let id = v.id("Simple")?;
    let listed = || -> Result<bool, String> { Ok(v.text(&["list", "--raw"])?.contains(&id)) };
    let before = listed()?;
    v.text(&["item", "trash", &id])?;
    let hidden = !listed()?
        && !v
            .run(&["get", "--field", "password", "--", &id], None)?
            .status
            .success()
        && !v.run(&["code", "--", &id], None)?.status.success();
    let ours = v.list()?.iter().any(|i| i["id"] == id.as_str());
    let readable = v.text(&["item", "get", &id, "password"])? == "s3cr3t-tres";
    v.text(&["item", "restore", &id])?;
    Ok(before && hidden && ours && readable && listed()?)
}

fn create_each(v: &Vault) -> Result<bool, String> {
    let new = |kind: &str, changes: &Value| {
        v.save(&json!({"id": null, "type": kind, "revision": null, "changes": changes}))
    };
    let reads = |id: &str, fields: &Value| -> Result<bool, String> {
        for (name, value) in fields.as_object().into_iter().flatten() {
            let got = v.text(&["item", "get", id, name])?;
            if Some(got.as_str()) != value.as_str() {
                return Err(format!("{name} came back different"));
            }
        }
        Ok(true)
    };
    let account = json!({"username": "u", "password": "--p\"w", "notes": "n"});
    let mut changes = account.clone();
    changes["name"] = "Cuenta nueva".into();
    changes["uris"] = json!(["https://c.example"]);
    changes["folder"] = "Trabajo".into();
    changes["favorite"] = true.into();
    changes["totp"] = SEED.into();
    let login = new("Login", &changes)?;
    let raw = v.raw(&login)?;
    let row = v.find("Cuenta nueva")?;
    // The same folder name again finds the folder it made.
    let note = new(
        "Note",
        &json!({"name": "Nota nueva", "notes": "texto", "folder": "Trabajo"}),
    )?;
    let card = json!({"cardholder_name": "T", "number": "4111111111114242", "brand": "Visa",
        "exp_month": "1", "exp_year": "2030", "code": "123"});
    let card_id = new("Card", &json!({"name": "Tarjeta nueva", "card": card}))?;
    let person = json!({"title": "Sr", "first_name": "A", "middle_name": "B", "last_name": "C",
        "address1": "1", "address2": "2", "address3": "3", "city": "Ci", "state": "St",
        "postal_code": "28001", "country": "ES", "company": "Co", "phone": "6", "email": "a@b.c",
        "ssn": "s", "username": "u", "passport_number": "p", "license_number": "l"});
    let person_id = new(
        "Identity",
        &json!({"name": "Identidad nueva", "identity": person}),
    )?;
    let kinds = [
        ("Nota nueva", "Note"),
        ("Tarjeta nueva", "Card"),
        ("Identidad nueva", "Identity"),
    ];
    for (name, kind) in kinds {
        if v.find(name)?["type"] != kind {
            return Err(format!("{name} is not a {kind}"));
        }
    }
    let ssh = v.try_save(&json!({"id": null, "type": "SSH Key", "changes": {"name": "k"}}))?;
    let nameless = v.try_save(&json!({"id": null, "type": "Note", "changes": {"notes": "n"}}))?;
    Ok(reads(&login, &account)?
        && raw["key"].is_null()
        && raw["favorite"] == true
        && row["folder"] == "Trabajo"
        && row["uris"] == json!(["https://c.example"])
        && reads(&note, &json!({"notes": "texto", "name": "Nota nueva"}))?
        && v.json(&["item", "folders"])? == json!(["Casa", "Trabajo"])
        && reads(&card_id, &card)?
        && v.find("Tarjeta nueva")?["user"] == "Visa, *4242"
        && reads(&person_id, &person)?
        && refused(&ssh, "bad request")
        && refused(&nameless, "bad request"))
}

fn seed_kept(v: &Vault) -> Result<bool, String> {
    let code = v.text(&["item", "get", &v.id("Cuenta nueva")?, "totp"])?;
    Ok(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()))
}

fn bad_request(v: &Vault) -> Result<bool, String> {
    let id = v.id("Simple")?;
    let revision = v.json(&["item", "meta", &id])?["revision"].clone();
    let before = v.raw(&id)?;
    let secret = "s3cr3t-tecleado";
    for changes in [
        json!({"password": [secret]}),
        json!({secret: "x"}),
        json!({"card": {"number": secret}}),
        json!({"favorite": secret}),
        json!({"custom": [{"from": 9, "value": secret}]}),
    ] {
        let out = v.try_save(
            &json!({"id": id, "type": "Login", "revision": revision, "changes": changes}),
        )?;
        if !refused(&out, "bad request") || refused(&out, secret) {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
    }
    let cut = v.run(
        &["item", "save"],
        Some(&format!("{{\"changes\":\"{secret}")),
    )?;
    let other = v.run(&["item", "get", "../folders", "name"], None)?;
    Ok(refused(&cut, "bad request")
        && !refused(&cut, secret)
        && !other.status.success()
        && v.raw(&id)? == before)
}

fn locked(v: &Vault) -> Result<bool, String> {
    let id = v.id("Simple")?;
    v.text(&["lock"])?;
    let request = json!({"id": null, "type": "Note", "changes": {"name": "n"}}).to_string();
    let all = [
        (vec!["item", "list"], None),
        (vec!["item", "get", &id, "password"], None),
        (vec!["item", "trash", &id], None),
        (vec!["item", "save"], Some(request.as_str())),
    ];
    for (args, input) in all {
        if !refused(&v.run(&args, input)?, "locked") {
            return Err(format!("{args:?} was not refused"));
        }
    }
    // The pinentry would have answered: nothing asked it.
    Ok(!v.run(&["unlocked"], None)?.status.success())
}
