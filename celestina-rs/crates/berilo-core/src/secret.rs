//! The vault's and the pinentry's secret buffer (threat model 7.7): fixed capacity, never
//! reallocated, zeroized on drop, no Debug, Display or Clone.

use zeroize::Zeroize;

/// Capacity of one secret: a password, a code or the pinentry field.
pub const SECRET_CAP: usize = 4096;

pub struct Secret {
    bytes: Box<[u8; SECRET_CAP]>,
    len: usize,
}

impl Secret {
    pub fn new() -> Self {
        Self {
            bytes: Box::new([0; SECRET_CAP]),
            len: 0,
        }
    }

    /// Appends `more`; `false`, and nothing kept, when it would not fit.
    pub fn push(&mut self, more: &[u8]) -> bool {
        let Some(end) = self
            .len
            .checked_add(more.len())
            .filter(|e| *e <= SECRET_CAP)
        else {
            return false;
        };
        self.bytes[self.len..end].copy_from_slice(more);
        self.len = end;
        true
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The bytes without trailing line ends, as `rbw` prints one field.
    pub fn trim_line_end(&mut self) {
        while self.len > 0 && matches!(self.bytes[self.len - 1], b'\n' | b'\r') {
            self.len -= 1;
            self.bytes[self.len] = 0;
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(self.as_bytes()).ok()
    }
}

impl Default for Secret {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.bytes.zeroize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_refuses_past_capacity_and_trims_line_ends() {
        let mut s = Secret::new();
        assert!(s.push(b"abc\n"));
        s.trim_line_end();
        assert_eq!(s.as_str(), Some("abc"));
        assert!(!s.push(&[0; SECRET_CAP]));
        assert_eq!(s.as_bytes(), b"abc");
    }
}
