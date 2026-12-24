//! Galaxy Buds frame decoder (resyncing, bounded) and encoder.
//!
//! Layout, from the recorded frames and GalaxyBudsClient `Message/SppMessage.cs`:
//! `0xFD`, length low byte, flags byte (low 2 bits = length bits 8–9), id, payload,
//! CRC-16 low byte first, `0xDD`. The length counts id + payload + 2 CRC bytes, so a whole
//! frame is length + 4 bytes.
//! The reference also names an alternative framing, `0xFC` … `0xCC`, with the same header and
//! CRC; the recording holds two such frames (id 0x01, which wraps the real id in payload byte 0).
//! The decoder accepts it and marks the frame `alt`.
//! Flag bits: the reference knows 0x20 (fragment) and 0x10 (type); the recording also shows
//! 0x40, 0x80 and 0x88, whose meaning no source gives. They are passed through untouched.

use crate::crc::crc16;

const SOM: u8 = 0xFD;
const EOM: u8 = 0xDD;
const ALT_SOM: u8 = 0xFC;
const ALT_EOM: u8 = 0xCC;

/// Largest value of the length field a frame may carry; a whole frame is then 1024 bytes.
pub const MAX_LEN: usize = 1020;
/// Largest payload `encode` writes.
pub const MAX_PAYLOAD: usize = MAX_LEN - 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub id: u8,
    /// Second header byte with the two length bits cleared.
    pub flags: u8,
    pub payload: Vec<u8>,
    /// Framed with `0xFC` … `0xCC`.
    pub alt: bool,
}

/// Incremental decoder: feed it whatever the socket returned, in any chunking.
#[derive(Debug, Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the frames completed by `bytes`. A frame with a wrong end byte or CRC, or with an
    /// out-of-range length, is dropped and scanning resumes at the next start byte. The internal
    /// buffer never holds more than one frame (1024 bytes) after a call.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(bytes);
        let mut frames = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|&b| b == SOM || b == ALT_SOM) else {
                self.buf.clear();
                break;
            };
            self.buf.drain(..start);
            if self.buf.len() < 3 {
                break;
            }
            let alt = self.buf[0] == ALT_SOM;
            let len = usize::from(self.buf[1]) | (usize::from(self.buf[2] & 0x03) << 8);
            if !(3..=MAX_LEN).contains(&len) {
                self.buf.drain(..1);
                continue;
            }
            let total = len + 4;
            if self.buf.len() < total {
                break;
            }
            let end = if alt { ALT_EOM } else { EOM };
            let body = &self.buf[3..3 + len - 2];
            let crc = u16::from_le_bytes([self.buf[len + 1], self.buf[len + 2]]);
            if self.buf[total - 1] != end || crc16(body) != crc {
                self.buf.drain(..1);
                continue;
            }
            frames.push(Frame {
                id: body[0],
                flags: self.buf[2] & !0x03,
                payload: body[1..].to_vec(),
                alt,
            });
            self.buf.drain(..total);
        }
        frames
    }
}

/// A request frame (flags 0, as the reference sends). The payload is cut at `MAX_PAYLOAD`.
pub fn encode(id: u8, payload: &[u8]) -> Vec<u8> {
    encode_with_flags(0, id, payload)
}

/// `flags` keeps only its upper six bits; the low two carry the length.
pub fn encode_with_flags(flags: u8, id: u8, payload: &[u8]) -> Vec<u8> {
    let payload = &payload[..payload.len().min(MAX_PAYLOAD)];
    let len = payload.len() + 3;
    let mut out = Vec::with_capacity(len + 4);
    out.push(SOM);
    out.push((len & 0xFF) as u8);
    out.push((flags & !0x03) | ((len >> 8) & 0x03) as u8);
    out.push(id);
    out.extend_from_slice(payload);
    let crc = crc16(&out[3..]);
    out.extend_from_slice(&crc.to_le_bytes());
    out.push(EOM);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_crc_drops_the_frame() {
        let good = encode(0x61, &[1, 2, 3]);
        let mut bad = good.clone();
        bad[4] ^= 0xFF;
        let mut stream = bad;
        stream.extend_from_slice(&good);
        let frames = Decoder::new().push(&stream);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].payload, vec![1, 2, 3]);

        let mut wrong_end = good.clone();
        let last = wrong_end.len() - 1;
        wrong_end[last] = 0x00;
        assert!(Decoder::new().push(&wrong_end).is_empty());
    }

    #[test]
    fn oversized_length_is_dropped() {
        let good = encode(0x77, &[9]);
        let mut stream = vec![SOM, 0xFF, 0x03, 0xAA, 0xBB];
        stream.extend_from_slice(&good);
        let mut decoder = Decoder::new();
        let frames = decoder.push(&stream);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].id, 0x77);

        let mut junk = vec![SOM, 0xFF, 0x03];
        junk.extend(std::iter::repeat_n(0x55u8, 5000));
        assert!(decoder.push(&junk).is_empty());
        assert!(decoder.buf.len() <= MAX_LEN + 4);
    }

    #[test]
    fn encode_then_decode_round_trips() {
        let payload: Vec<u8> = (0..=255u8).collect();
        let bytes = encode_with_flags(0x88, 0xCD, &payload);
        let mut decoder = Decoder::new();
        let mut frames = Vec::new();
        for chunk in bytes.chunks(7) {
            frames.extend(decoder.push(chunk));
        }
        assert_eq!(
            frames,
            vec![Frame {
                id: 0xCD,
                flags: 0x88,
                payload,
                alt: false
            }]
        );
        let empty = Decoder::new().push(&encode(0x60, &[]));
        assert_eq!(empty.len(), 1);
        assert!(empty[0].payload.is_empty());
    }
}
