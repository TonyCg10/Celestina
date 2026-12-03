//! Human accounts, read from the text of `/etc/passwd`, `/etc/login.defs` and `/etc/shells`.

use crate::text::sanitize;

/// Most text, in bytes, that is looked at in each input.
const MAX_INPUT_BYTES: usize = 1024 * 1024;
/// Most accounts that are returned.
const MAX_ACCOUNTS: usize = 256;
/// Lowest human uid when `login.defs` does not say.
const DEFAULT_UID_MIN: u32 = 1000;
/// Highest human uid when `login.defs` does not say.
const DEFAULT_UID_MAX: u32 = 60000;

/// A person who may log in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub display: String,
    pub uid: u32,
}

/// The human accounts of the three texts, sorted by uid, at most 256.
pub fn accounts(passwd: &str, login_defs: &str, shells: &str) -> Vec<Account> {
    let login_defs = bounded(login_defs);
    let uid_min = login_def(login_defs, "UID_MIN").unwrap_or(DEFAULT_UID_MIN);
    let uid_max = login_def(login_defs, "UID_MAX").unwrap_or(DEFAULT_UID_MAX);
    let listed: Vec<&str> = bounded(shells)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();

    let mut found: Vec<Account> = bounded(passwd)
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            if fields.len() < 7 {
                return None;
            }
            let (raw_name, gecos, shell) = (fields[0], fields[4], fields[6]);
            let uid: u32 = fields[2].parse().ok()?;
            if raw_name.is_empty()
                || raw_name.chars().any(char::is_control)
                || !(uid_min..=uid_max).contains(&uid)
                || !listed.contains(&shell)
                || shell.ends_with("nologin")
                || shell.ends_with("false")
            {
                return None;
            }
            let name = sanitize(raw_name);
            let first = sanitize(gecos.split(',').next().unwrap_or(""));
            let display = if first.is_empty() {
                name.clone()
            } else {
                first
            };
            Some(Account { name, display, uid })
        })
        .collect();
    found.sort_by_key(|a| a.uid);
    found.truncate(MAX_ACCOUNTS);
    found
}

/// At most the first [`MAX_INPUT_BYTES`] bytes of `text`, cut on a character boundary.
fn bounded(text: &str) -> &str {
    if text.len() <= MAX_INPUT_BYTES {
        return text;
    }
    let mut end = MAX_INPUT_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The numeric value of a `login.defs` key, when present and valid.
fn login_def(login_defs: &str, key: &str) -> Option<u32> {
    login_defs.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        if words.next()? != key {
            return None;
        }
        words.next()?.parse().ok()
    })
}

/// The first character of the display name (else the account name), upper-cased.
pub fn initial(account: &Account) -> String {
    [account.display.as_str(), account.name.as_str()]
        .into_iter()
        .find_map(|text| text.chars().next())
        .map_or_else(|| "?".to_string(), |c| c.to_uppercase().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: &str = "root:x:0:0::/root:/usr/bin/bash\n\
toni:x:1000:1000:Toni:/home/toni:/usr/bin/zsh\n\
greeter:x:948:948:greetd greeter user:/:/bin/bash\n";
    const LOGIN_DEFS: &str = "UID_MIN\t\t\t 1000\nUID_MAX\t\t\t60000\n";
    const SHELLS: &str = "\n/bin/sh\n/bin/bash\n/bin/rbash\n/usr/bin/sh\n/usr/bin/bash\n/usr/bin/rbash\n/usr/bin/systemd-home-fallback-shell\n/usr/bin/git-shell\n/bin/zsh\n/usr/bin/zsh\n";

    fn account(name: &str, display: &str, uid: u32) -> Account {
        Account {
            name: name.to_string(),
            display: display.to_string(),
            uid,
        }
    }

    #[test]
    fn this_machine_yields_toni() {
        let found = accounts(PASSWD, LOGIN_DEFS, SHELLS);
        assert_eq!(found, vec![account("toni", "Toni", 1000)]);
        assert_eq!(initial(&found[0]), "T");
    }

    #[test]
    fn system_and_nologin_accounts_are_left_out() {
        let passwd = "daemon:x:1:1::/:/usr/bin/nologin\n\
ana:x:1001:1001:Ana,,,:/home/ana:/usr/bin/nologin\n\
bob:x:1002:1002:Bob:/home/bob:/usr/bin/false\n\
cy:x:1003:1003:Cy:/home/cy:/bin/unlisted\n\
nobody:x:65534:65534:Nobody:/:/bin/bash\n\
low:x:999:999:Low:/:/bin/bash\n\
dee:x:1005:1005:Dee Ray,Room 1:/home/dee:/bin/bash\n\
eve:x:1004:1004:Eve:/home/eve:/bin/zsh\n\
short:x:1006:1006:Short\n\
bad:x:notanumber:1:Bad:/:/bin/bash\n";
        let found = accounts(passwd, LOGIN_DEFS, SHELLS);
        let names: Vec<&str> = found.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["eve", "dee"]);
        assert_eq!(found[1].display, "Dee Ray");
    }

    #[test]
    fn no_human_account_yields_an_empty_list() {
        assert!(accounts("root:x:0:0::/root:/bin/bash\n", LOGIN_DEFS, SHELLS).is_empty());
        assert!(accounts("", "", "").is_empty());
    }

    #[test]
    fn gecos_falls_back_to_the_account_name() {
        let passwd =
            "ana:x:1001:1001::/home/ana:/bin/bash\nbo:x:1002:1002:,Room:/home/bo:/bin/bash\n";
        let found = accounts(passwd, "", SHELLS);
        assert_eq!(found[0].display, "ana");
        assert_eq!(found[1].display, "bo");
        assert_eq!(initial(&found[0]), "A");
        assert_eq!(initial(&account("x", "", 1)), "X");
        assert_eq!(initial(&account("", "", 1)), "?");
        assert_eq!(initial(&account("x", "\u{f1}u", 1)), "\u{d1}");
    }

    #[test]
    fn defaults_apply_without_login_defs_and_bounds_hold() {
        let found = accounts(
            "a:x:60001:1:A:/:/bin/bash\nb:x:60000:1:B:/:/bin/bash\n",
            "# UID_MAX 5\n",
            SHELLS,
        );
        assert_eq!(found, vec![account("b", "B", 60000)]);
        let custom = accounts(
            "a:x:500:1:A:/:/bin/bash\n",
            "UID_MIN 500\nUID_MAX 600\n",
            SHELLS,
        );
        assert_eq!(custom.len(), 1);
        let mut many = String::new();
        for uid in (1000..1400).rev() {
            many.push_str(&format!("u{uid}:x:{uid}:1:U:/:/bin/bash\n"));
        }
        let found = accounts(&many, "", SHELLS);
        assert_eq!(found.len(), 256);
        assert_eq!(found[0].uid, 1000);
        let ctl = "a\u{1b}b:x:1001:1:A:/:/bin/bash\n:x:1002:1:E:/:/bin/bash\n";
        assert!(accounts(ctl, "", SHELLS).is_empty());
        let huge = format!("{}ok:x:1001:1:O:/:/bin/bash\n", "#".repeat(2 * 1024 * 1024));
        assert!(accounts(&huge, "", SHELLS).is_empty());
    }
}
