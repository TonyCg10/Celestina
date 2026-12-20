//! The registry values a launch needs in its prefix, the record kept in
//! `pirita.toml` (`applied_registry`) to import them only when they change,
//! and the `.reg` file `wine reg import` reads.

use std::collections::BTreeMap;

pub const DLL_OVERRIDES: &str = r"HKEY_CURRENT_USER\Software\Wine\DllOverrides";
pub const DRIVERS: &str = r"HKEY_CURRENT_USER\Software\Wine\Drivers";
pub const EXPLORER: &str = r"HKEY_CURRENT_USER\Software\Wine\Explorer";
pub const EXPLORER_DESKTOPS: &str = r"HKEY_CURRENT_USER\Software\Wine\Explorer\Desktops";

/// One value set, or deleted when `value` is `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegEdit {
    pub key: &'static str,
    pub name: String,
    pub value: Option<String>,
}

impl RegEdit {
    pub fn set(key: &'static str, name: &str, value: &str) -> RegEdit {
        RegEdit {
            key,
            name: name.to_owned(),
            value: Some(value.to_owned()),
        }
    }

    pub fn delete(key: &'static str, name: &str) -> RegEdit {
        RegEdit {
            key,
            name: name.to_owned(),
            value: None,
        }
    }
}

/// The marker a deleted value is recorded with.
const DELETED: &str = "-";

/// What `edits` leave in the registry, as `applied_registry` records it:
/// `<key>\<name>` → value, or `-` for a deleted value.
pub fn record(edits: &[RegEdit]) -> BTreeMap<String, String> {
    edits
        .iter()
        .map(|edit| {
            (
                format!(r"{}\{}", edit.key, edit.name),
                edit.value.clone().unwrap_or_else(|| DELETED.to_owned()),
            )
        })
        .collect()
}

/// The edits must be imported: what was applied last differs.
pub fn needs_import(applied: &BTreeMap<String, String>, edits: &[RegEdit]) -> bool {
    !edits.is_empty() && record(edits) != *applied
}

fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            // A line break would end the value early; no setting needs one.
            '\n' | '\r' => {}
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// The `.reg` text of `edits`, grouped by key in order of appearance.
pub fn reg_file(edits: &[RegEdit]) -> String {
    let mut text = String::from("Windows Registry Editor Version 5.00\n");
    let mut keys: Vec<&str> = Vec::new();
    for edit in edits {
        if !keys.contains(&edit.key) {
            keys.push(edit.key);
        }
    }
    for key in keys {
        text.push_str(&format!("\n[{key}]\n"));
        for edit in edits.iter().filter(|edit| edit.key == key) {
            let value = edit.value.as_deref().map_or_else(|| "-".to_owned(), quoted);
            text.push_str(&format!("{}={value}\n", quoted(&edit.name)));
        }
    }
    text
}
