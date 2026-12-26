//! The nonces allowed to make `berilo-pinentry` prompt, each with the vault's email (threat model 7.3).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

/// Nonces allowed to prompt, each with the vault's email. A nonce answers
/// yes for as long as its [`Allowed`] lives (the `rbw` child's run, which may
/// show several prompts: a retry, two-factor, a registration's two fields),
/// and never after.
#[derive(Clone, Default)]
pub struct Nonces(Arc<Mutex<HashMap<String, String>>>);

/// Allows its nonce while held (the `rbw` child's lifetime).
pub struct Allowed {
    nonces: Nonces,
    nonce: String,
}

impl Drop for Allowed {
    fn drop(&mut self) {
        if let Ok(mut map) = self.nonces.0.lock() {
            map.remove(&self.nonce);
        }
    }
}

impl Nonces {
    pub fn allow(&self, nonce: &str, email: &str) -> Allowed {
        if let Ok(mut map) = self.0.lock() {
            map.insert(nonce.to_owned(), email.to_owned());
        }
        Allowed {
            nonces: self.clone(),
            nonce: nonce.to_owned(),
        }
    }

    /// The email when the nonce is allowed now.
    pub fn allowed(&self, nonce: &str) -> Option<String> {
        self.0.lock().ok().and_then(|map| map.get(nonce).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonce_answers_only_while_its_call_runs() {
        let nonces = Nonces::default();
        let held = nonces.allow("n1", "a@b.c");
        assert_eq!(nonces.allowed("n1").as_deref(), Some("a@b.c"));
        assert_eq!(
            nonces.allowed("n1").as_deref(),
            Some("a@b.c"),
            "a second prompt of the same call"
        );
        assert_eq!(nonces.allowed("n2"), None, "never allowed");
        drop(held);
        assert_eq!(nonces.allowed("n1"), None, "the call ended");
    }
}
