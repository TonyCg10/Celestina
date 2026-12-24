//! Adjustable DPI (0x2201): the list of supported values, the current value, setting it.
use crate::error::HidppError;
use crate::link::Link;
use crate::root::FeatureTable;
use crate::transport::Transport;

pub const ADJUSTABLE_DPI: u16 = 0x2201;
/// Pages of the DPI list read at most.
const MAX_PAGES: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DpiRange {
    pub min: u16,
    pub max: u16,
    pub step: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dpi {
    pub current: u16,
    pub default: u16,
}

/// List words are big-endian u16 ending at `0`; a word with the top three bits set is a step and
/// the next word is the last value of the run. Fact: Solaar,
/// lib/logitech_receiver/settings_templates.py produce_dpi_list.
pub fn parse_list(bytes: &[u8]) -> Option<DpiRange> {
    let words: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    let mut values: Vec<u16> = Vec::new();
    let mut run_step = None;
    let mut i = 0;
    while i < words.len() && words[i] != 0 {
        if words[i] >> 13 == 0b111 {
            let step = words[i] & 0x1fff;
            let last = *words.get(i + 1)?;
            let from = *values.last()?;
            if step == 0 || last <= from {
                return None;
            }
            run_step = Some(step);
            values.push(last);
            i += 2;
        } else {
            values.push(words[i]);
            i += 1;
        }
    }
    let (min, max) = (*values.first()?, *values.last()?);
    let step = run_step.or_else(|| {
        values
            .windows(2)
            .filter_map(|w| w[1].checked_sub(w[0]))
            .filter(|d| *d > 0)
            .min()
    });
    Some(DpiRange {
        min,
        max,
        step: step.unwrap_or(1),
    })
}

/// Fn 1 list for sensor 0: `[sensor, 0, page]` in, `[sensor, words..]` out; pages are read until
/// the words end with `0000`.
pub fn range<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<DpiRange, HidppError> {
    let index = table.require(ADJUSTABLE_DPI)?;
    let mut bytes = Vec::new();
    for page in 0..MAX_PAGES {
        let r = link.call(slot, index, 1, &[0, 0, page])?;
        bytes.extend_from_slice(&r[1..]);
        if bytes.ends_with(&[0, 0]) {
            break;
        }
    }
    parse_list(&bytes).ok_or(HidppError::Malformed)
}

/// Fn 2 current for sensor 0: `[sensor, dpi, default]`; a current of 0 means the default.
/// Fact: Solaar, settings_templates.py AdjustableDpi (read fn 2, `validate_read`).
pub fn get<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<Dpi, HidppError> {
    let index = table.require(ADJUSTABLE_DPI)?;
    let r = link.call(slot, index, 2, &[0])?;
    let default = u16::from_be_bytes([r[3], r[4]]);
    let current = u16::from_be_bytes([r[1], r[2]]);
    Ok(Dpi {
        current: if current == 0 { default } else { current },
        default,
    })
}

/// Fn 3 set: `[sensor 0, dpi]`.
pub fn set<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    dpi: u16,
) -> Result<(), HidppError> {
    let index = table.require(ADJUSTABLE_DPI)?;
    let d = dpi.to_be_bytes();
    link.call(slot, index, 3, &[0, d[0], d[1]])?;
    Ok(())
}
