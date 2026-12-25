//! uBlock Origin's scriptlets bundled at a pinned version (threat model 5.7): the adblock resources the page engine injects.

use adblock::resources::Resource;

const JSON: &str = include_str!("../scriptlets/ubo-1.78.2.json");

/// SHA-256 of `scriptlets/ubo-1.78.2.json`; the test fails when the file drifts from this pin.
pub const SHA256: &str = "aaa42c146c09d5dd3e80caaab0660a2804f2a8c732a8f559a6674a3d97ae1e58";

/// uBO 1.78.2's untrusted scriptlets as adblock resources. A parse failure
/// gives no resources, so `+js(...)` rules inject nothing rather than crash.
pub fn bundled() -> Vec<Resource> {
    serde_json::from_str(JSON).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use adblock::{lists::ParseOptions, Engine, FilterSet};
    use sha2::{Digest, Sha256};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn injected(rules: &[&str], url: &str) -> String {
        crate::ensure_resolver();
        let mut set = FilterSet::new(false);
        let _ = set.add_filter_list(rules.join("\n"), ParseOptions::default());
        let mut engine = Engine::new_with_filter_set(set);
        engine.use_resources(bundled());
        engine.url_cosmetic_resources(url).injected_script
    }

    #[test]
    fn scriptlets_pinned() -> TestResult {
        let digest = Sha256::digest(JSON.as_bytes());
        assert_eq!(format!("{digest:x}"), SHA256);
        assert!(!bundled().is_empty());
        Ok(())
    }

    #[test]
    fn no_trusted_scriptlet() -> TestResult {
        for r in bundled() {
            assert!(!r.name.starts_with("trusted-"), "{}", r.name);
            assert!(r.permission.to_bits() == 0, "{}", r.name);
        }
        Ok(())
    }

    #[test]
    fn youtube_scriptlet_assembles() -> TestResult {
        let rules = [
            "youtube.com##+js(json-prune, playerResponse.adPlacements)",
            "example.com##+js(set-constant, ads, false)",
            "example.com##+js(trusted-set-cookie, a, b)",
        ];
        let yt = injected(&rules, "https://www.youtube.com/watch?v=x");
        assert!(yt.contains("function jsonPrune("), "{yt}");
        assert!(yt.contains("function safeSelf("));
        assert!(yt.contains("jsonPrune("));
        let ex = injected(&rules, "https://example.com/");
        assert!(ex.contains("function setConstant("));
        assert!(!ex.contains("trustedSetCookie"));
        assert!(!ex.contains("function jsonPrune("));
        Ok(())
    }
}
