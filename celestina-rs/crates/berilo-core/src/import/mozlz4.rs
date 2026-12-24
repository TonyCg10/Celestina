//! mozLz4 files (`mozLz40\0`, u32 LE size, lz4 block): bounded decode of hostile input.

use std::path::Path;

use serde::de::DeserializeOwned;

use crate::store::{read_bounded, StoreError};

/// Largest compressed file read and largest decompressed size accepted (threat model 8.2).
pub const MAX_DECOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;

const MAGIC: &[u8; 8] = b"mozLz40\0";
const HEADER_BYTES: usize = 12;

#[derive(Debug, thiserror::Error)]
pub enum MozLz4Error {
    #[error("not a mozLz4 file")]
    BadMagic,
    #[error("mozLz4 header is cut short")]
    Truncated,
    #[error("mozLz4 declares {declared} bytes, over the {cap} byte cap")]
    TooLarge { declared: u64, cap: u64 },
    #[error("mozLz4 block is corrupt: {0}")]
    Corrupt(String),
    #[error("mozLz4 block gave {actual} bytes, header said {declared}")]
    SizeMismatch { declared: usize, actual: usize },
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("cannot parse {path}: {source}")]
    Json {
        path: std::path::PathBuf,
        #[source]
        source: serde_json::Error,
    },
}

/// Decodes one mozLz4 file. The declared size is checked against the cap before
/// any allocation, and the decoder cannot write past that buffer.
pub fn decompress(data: &[u8]) -> Result<Vec<u8>, MozLz4Error> {
    if data.len() < MAGIC.len() || &data[..MAGIC.len()] != MAGIC {
        return Err(MozLz4Error::BadMagic);
    }
    let size_bytes: [u8; 4] = data
        .get(MAGIC.len()..HEADER_BYTES)
        .and_then(|b| b.try_into().ok())
        .ok_or(MozLz4Error::Truncated)?;
    let declared = u64::from(u32::from_le_bytes(size_bytes));
    if declared > MAX_DECOMPRESSED_BYTES {
        return Err(MozLz4Error::TooLarge {
            declared,
            cap: MAX_DECOMPRESSED_BYTES,
        });
    }
    let declared = declared as usize;
    let mut out = vec![0u8; declared];
    let actual = lz4_flex::block::decompress_into(&data[HEADER_BYTES..], &mut out)
        .map_err(|e| MozLz4Error::Corrupt(e.to_string()))?;
    if actual != declared {
        return Err(MozLz4Error::SizeMismatch { declared, actual });
    }
    Ok(out)
}

/// Reads, decodes and parses a mozLz4 JSON file into `T`.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, MozLz4Error> {
    let raw = read_bounded(path, MAX_DECOMPRESSED_BYTES)?;
    let json = decompress(&raw)?;
    serde_json::from_slice(&json).map_err(|source| MozLz4Error::Json {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
pub(crate) fn encode(data: &[u8]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&lz4_flex::block::compress(data));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mozlz4_rejects_bad_magic() {
        assert!(matches!(
            decompress(b"mozLz41\0\x01\0\0\0\x10a"),
            Err(MozLz4Error::BadMagic)
        ));
        assert!(matches!(decompress(b"moz"), Err(MozLz4Error::BadMagic)));
        assert!(matches!(
            decompress(b"mozLz40\0\x01"),
            Err(MozLz4Error::Truncated)
        ));
    }

    #[test]
    fn mozlz4_rejects_oversize() {
        let mut huge = MAGIC.to_vec();
        huge.extend_from_slice(&(300u32 * 1024 * 1024).to_le_bytes());
        huge.extend_from_slice(&[0x10, b'a']);
        assert!(matches!(
            decompress(&huge),
            Err(MozLz4Error::TooLarge { .. })
        ));
        // A small header over a block that would expand to 1 MiB must fail, not grow.
        let big = lz4_flex::block::compress(&vec![b'a'; 1 << 20]);
        let mut lying = MAGIC.to_vec();
        lying.extend_from_slice(&16u32.to_le_bytes());
        lying.extend_from_slice(&big);
        assert!(matches!(
            decompress(&lying),
            Err(MozLz4Error::Corrupt(_) | MozLz4Error::SizeMismatch { .. })
        ));
        // A header larger than the real output fails the size check.
        let mut short = MAGIC.to_vec();
        short.extend_from_slice(&100u32.to_le_bytes());
        short.extend_from_slice(&lz4_flex::block::compress(b"hello"));
        assert!(decompress(&short).is_err());
    }

    #[test]
    fn mozlz4_roundtrip_small() {
        let data = br#"{"a":[1,2,3],"b":"text text text text"}"#;
        assert_eq!(decompress(&encode(data)).expect("decode"), data);
        assert_eq!(decompress(&encode(b"")).expect("empty"), b"");
    }
}
