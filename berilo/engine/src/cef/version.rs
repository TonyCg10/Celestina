//! The start gate's version check: the CEF this binary was built against must
//! be the one installed, by API hash and commit (spec "CEF updates").

/// `CEF_API_HASH_15800` for Linux in the headers the crate was built with.
pub const EXPECTED_API_HASH: &str = "8897ebe542a667ae7611766e9f5be0d6d3d4d471";
/// The CEF build the crate's bindings match.
pub const EXPECTED_VERSION: &str = "158.0.7+g8900448+chromium-158.0.8127.108";

/// What the installed library reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub api_hash: String,
    pub commit: String,
}

/// The expected version's commit (`g8900448` → `8900448`).
fn expected_commit() -> &'static str {
    EXPECTED_VERSION
        .split('+')
        .nth(1)
        .and_then(|part| part.strip_prefix('g'))
        .unwrap_or("")
}

/// `Ok` when `installed` is the build Berilo was made for; otherwise the
/// installed description for the mismatch window.
pub fn check(installed: &Installed) -> Result<(), String> {
    let commit = expected_commit();
    let same_commit = !commit.is_empty() && installed.commit.starts_with(commit);
    if installed.api_hash == EXPECTED_API_HASH && same_commit {
        Ok(())
    } else {
        Err(format!(
            "API {} commit {}",
            short(&installed.api_hash),
            short(&installed.commit)
        ))
    }
}

fn short(text: &str) -> &str {
    text.get(..12).unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cef_mismatch_refuses_start() {
        let good = Installed {
            api_hash: EXPECTED_API_HASH.to_owned(),
            commit: "8900448f0e1c2b".to_owned(),
        };
        assert_eq!(check(&good), Ok(()));
        let other_hash = Installed {
            api_hash: "30117326d4dc19db39e31a890ef52c85b8680e76".to_owned(),
            ..good.clone()
        };
        assert!(check(&other_hash).is_err());
        let other_commit = Installed {
            commit: "1234567".to_owned(),
            ..good
        };
        assert!(check(&other_commit).is_err());
        let empty = Installed {
            api_hash: String::new(),
            commit: String::new(),
        };
        assert!(check(&empty).is_err());
    }
}
