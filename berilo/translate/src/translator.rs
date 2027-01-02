//! Firefox's translation engine as Berilo ships it (`third-party/bergamot`, `bergamot-translator` v0.6.0,
//! MPL-2.0): the exact bytes that run in the translator view (threat model 6.15), and nowhere else.

/// The engine's JavaScript, which defines `loadBergamot`.
pub const GLUE: &[u8] = include_bytes!("../third-party/bergamot/bergamot-translator.js");
pub const WASM: &[u8] = include_bytes!("../third-party/bergamot/bergamot-translator.wasm");

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;

    #[test]
    fn the_engine_is_the_pinned_one() {
        let hash = |bytes: &[u8]| {
            let digest = Sha256::digest(bytes);
            digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        };
        assert_eq!(
            hash(GLUE),
            "faff1ef6285b0d26f01787776fd49299dfb756ecb9688aa990c250e66797b47d"
        );
        assert_eq!(
            hash(WASM),
            "a3a89d9ad0a4ed8f27bf3e403701b23f5709816f6376438503f2fa5b0182c2dc"
        );
    }
}
