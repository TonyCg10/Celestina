//! CRC-32 (reflected, poly 0xEDB88320) used to sign DualSense Bluetooth reports.

const POLY: u32 = 0xEDB8_8320;

/// Raw running state: start from `!0`, finish with `!`.
pub fn update(mut state: u32, data: &[u8]) -> u32 {
    for &byte in data {
        state ^= u32::from(byte);
        for _ in 0..8 {
            state = if state & 1 != 0 {
                (state >> 1) ^ POLY
            } else {
                state >> 1
            };
        }
    }
    state
}

pub fn crc32(data: &[u8]) -> u32 {
    !update(!0, data)
}
