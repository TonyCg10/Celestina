//! The script of Berilo's isolated world that answers cookie notices: the vendored engine and rules joined with the house guard and adapter.

use std::sync::LazyLock;

use berilo_world::{Feature, Frames};
use serde_json::Value;
use url::Url;

use crate::platforms::{runs_in, Frame, PLATFORMS};

/// The engine's modules, a class before those that extend it.
const ENGINE: [&str; 7] = [
    include_str!("../third-party/consent-o-matic/Extension/Tools.js"),
    include_str!("../third-party/consent-o-matic/Extension/Matcher.js"),
    include_str!("../third-party/consent-o-matic/Extension/Detector.js"),
    include_str!("../third-party/consent-o-matic/Extension/Consent.js"),
    include_str!("../third-party/consent-o-matic/Extension/Action.js"),
    include_str!("../third-party/consent-o-matic/Extension/CMP.js"),
    include_str!("../third-party/consent-o-matic/Extension/ConsentEngine.js"),
];
const RULES: &str = include_str!("../third-party/consent-o-matic/rules.js");
const ORDER: &str = include_str!("../third-party/consent-o-matic/rules-list.json");
const GUARD: &str = include_str!("../script/guard.js");
const ADAPTER: &str = include_str!("../script/adapter.js");

/// The first lines of the script: no frame but the tab's page and a
/// platform's goes further, whatever registered it there.
const GATE: &str = r#"
const inner = window !== window.top;
if (!(inner ? location.protocol === "https:" : /^https?:$/.test(location.protocol))) return;
const host = location.hostname.replace(/\.$/, "");
if (inner && !PLATFORMS.some((name) => host === name || host.endsWith("." + name))) return;
const chrome = {};
const console = new Proxy({}, {get: () => () => {}});
"#;

/// The source to run at document start, in a world of Berilo's own.
///
/// `report` is a JavaScript expression for a function that takes one word
/// ([`crate::READY`], then those of [`crate::Hint::parse`]), `hear` for one
/// that takes the function to call with [`crate::GO`] or [`crate::STOP`].
/// Both are code: `'static` keeps them Berilo's own constants, never text of
/// a page.
pub fn script(report: &'static str, hear: &'static str) -> String {
    format!(
        "(() => {{\n\"use strict\";\nconst report = {report};\nconst hear = {hear};\n{}",
        *BODY
    )
}

/// [`script`] over Berilo's channel, for the tab's page and the platforms'
/// frames. Make it once: it is some 600 KB.
pub fn in_world() -> berilo_world::Script {
    let feature = Feature::Cookies;
    let frames = Frames::Inner(|url| Url::parse(url).is_ok_and(|url| runs_in(Frame::Inner(&url))));
    berilo_world::Script::new(feature, frames, script(feature.report(), feature.hear()))
}

static BODY: LazyLock<String> = LazyLock::new(|| {
    let platforms = Value::from(PLATFORMS);
    let rules = Value::from(joined().to_string());
    let engine: String = ENGINE.into_iter().map(module).collect();
    format!(
        "const PLATFORMS = {platforms};{GATE}const RULES = {rules};\n\
         {engine}\n{GUARD}\n{ADAPTER}\nstart();\n}})();\n"
    )
});

/// A module's text without its imports and exports, which one scope needs
/// none of.
fn module(source: &str) -> String {
    let mut out = String::with_capacity(source.len() + 1);
    for line in source.lines().filter(|line| !line.starts_with("import ")) {
        let line = line
            .strip_prefix("export default ")
            .or_else(|| line.strip_prefix("export "))
            .unwrap_or(line);
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The upstream files of `rules.js`: name and exact bytes, as `join.py`
/// wrote them.
fn files() -> impl Iterator<Item = (&'static str, &'static str)> {
    RULES.split("// >>> ").skip(1).filter_map(|part| {
        let (name, rest) = part.split_once('\n')?;
        Some((name, rest.split_once("\n,// <<<\n")?.0))
    })
}

/// The rules the extension loads, in its list's order; a later file's rule
/// replaces an earlier one of the same name, as the extension's own join does.
struct Joined(Vec<(String, Value)>);

fn joined() -> Joined {
    let order: Value = serde_json::from_str(ORDER).unwrap_or_default();
    let listed = order["references"].as_array().into_iter().flatten();
    let mut rules: Vec<(String, Value)> = Vec::new();
    for name in listed.filter_map(|url| url.as_str()?.rsplit('/').next()) {
        let file = files().find(|(path, _)| path.strip_prefix("rules/") == Some(name));
        let Some(Ok(Value::Object(file))) = file.map(|(_, text)| serde_json::from_str(text)) else {
            continue;
        };
        for (key, rule) in file.into_iter().filter(|(key, _)| key != "$schema") {
            match rules.iter_mut().find(|(known, _)| *known == key) {
                Some((_, known)) => *known = rule,
                None => rules.push((key, rule)),
            }
        }
    }
    Joined(rules)
}

/// Compact JSON that keeps the order: the engine takes the first rule that
/// recognises a notice.
impl std::fmt::Display for Joined {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (index, (key, rule)) in self.0.iter().enumerate() {
            let open = if index == 0 { '{' } else { ',' };
            write!(f, "{open}{}:{rule}", Value::from(key.as_str()))?;
        }
        f.write_str("}")
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use sha2::{Digest, Sha256};

    use super::*;

    const SUMS: &str = include_str!("../third-party/consent-o-matic/SHA256SUMS");

    #[test]
    fn the_vendored_files_are_upstreams_bytes() {
        let sums: BTreeMap<&str, &str> = SUMS
            .lines()
            .filter_map(|line| line.split_once("  "))
            .map(|(sum, name)| (name, sum))
            .collect();
        let engine = [
            "Tools",
            "Matcher",
            "Detector",
            "Consent",
            "Action",
            "CMP",
            "ConsentEngine",
        ]
        .map(|name| format!("Extension/{name}.js"));
        let mut here: BTreeMap<&str, &str> = files().collect();
        assert_eq!(here.len(), 204);
        here.extend(engine.iter().map(String::as_str).zip(ENGINE));
        here.insert("rules-list.json", ORDER);
        here.insert(
            "LICENSE",
            include_str!("../third-party/consent-o-matic/LICENSE"),
        );
        assert_eq!(here.len(), sums.len());
        for (name, text) in here {
            let sum: String = Sha256::digest(text)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(sums.get(name), Some(&sum.as_str()), "{name}");
        }
    }

    /// The join holds every listed rule whole, and nothing else.
    #[test]
    fn the_joined_rules_are_the_listed_ones() -> Result<(), serde_json::Error> {
        let out: BTreeMap<String, Value> = serde_json::from_str(&joined().to_string())?;
        let mut expected = BTreeMap::new();
        for (name, text) in files() {
            if !ORDER.contains(&format!("/{name}\"")) {
                assert_eq!(name, "rules/onetrust_hidden.json");
                continue;
            }
            let file: BTreeMap<String, Value> = serde_json::from_str(text)?;
            // Two files hold `trustarcframe`; the one listed last stands.
            expected.extend(file.into_iter().filter(|(key, _)| key != "$schema"));
        }
        assert_eq!(out.len(), 202);
        assert!(out == expected);
        Ok(())
    }

    /// Where the pinned engine acts on a page. An update that changes a count
    /// has a click the adapter may not judge: read it before this number.
    #[test]
    fn the_engine_clicks_only_where_the_adapter_judges() {
        let engine = ENGINE.concat();
        let count = |what: &str| engine.matches(what).count();
        assert_eq!(count(".click()"), 2);
        assert_eq!(count(".dispatchEvent("), 4);
        assert_eq!(count("window.close("), 1);
        for never in [
            ".submit(",
            ".requestSubmit(",
            "location.href =",
            "fetch(",
            "eval(",
        ] {
            assert_eq!(count(never), 0, "{never}");
        }
        assert_eq!(ADAPTER.matches(".click()").count(), 1);
        assert_eq!(GUARD.matches(".click()").count(), 0);
    }
}
