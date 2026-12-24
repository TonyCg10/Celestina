//! CRC-16/XMODEM (poly 0x1021, init 0, no reflection) that closes every Galaxy Buds frame.
//!
//! Fact: GalaxyBudsClient, `Utils/Crc16.cs` (table is CCITT/XMODEM, run over id + payload) and
//! `Message/SppMessage.cs` (written low byte first). Checked against the three recorded
//! frames of `buds.txt` (`bc ea`, `c8 74`, `8b a1`): XMODEM over id + payload, low byte first.

const POLY: u16 = 0x1021;

pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ POLY
            } else {
                crc << 1
            };
        }
    }
    crc
}
