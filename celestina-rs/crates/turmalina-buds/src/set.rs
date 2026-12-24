//! Request frames that change a setting. Every id and payload is a fact from GalaxyBudsClient and
//! is *unconfirmed on device* until the author's hardware check (Buds4 Pro = newest model it lists).
//!
//! | fn | id | payload | source |
//! |---|---|---|---|
//! | `noise` | 0x78 (120, NOISE_CONTROLS) | mode: 0 off, 1 ANC, 2 ambient, 3 adaptive | `Interface/ViewModels/Pages/NoiseControlPageViewModel.cs`, `Model/Constants.cs` |
//! | `ambient_level` | 0x84 (132, AMBIENT_VOLUME) | level 0..=4 | `AmbientCustomizePageViewModel.cs`, `Buds4ProDeviceSpec.cs` (max 4) |
//! | `equaliser` | 0x86 (134, EQUALIZER) | 0 off, else preset + 1 | `Message/Encoder/SetEqualizerEncoder.cs` |
//! | `touch`, `pinch`, `volume_swipe` | 0x90 (144, LOCK_TOUCHPAD) | 10 bytes: 1, single, double, triple, hold, double in calls, hold in calls, swipe, quick launch, 1 | `Message/Encoder/LockTouchpadEncoder.cs` (Buds4 branch) |
//! | `wear_pause` | 0x6C (108, PAUSE_MEDIA_WHEN_ONE_BUD_REMOVED) | 1 or 0 | `NoiseControlPageViewModel.cs`, `AdvancedPageViewModel.cs` |
//! | `find` | 0xA0 (160, FIND_MY_EARBUDS_START) / 0xA1 (161, STOP) | empty | `FindMyBudsPageViewModel.cs` |
//!
//! Message ids: `Message/SppMessageEnums.cs`. All requests go out with flags 0 (`frame::encode`).

use crate::frame::encode;
use crate::status::{NoiseMode, Touch};

pub const NOISE_CONTROLS: u8 = 120;
pub const AMBIENT_VOLUME: u8 = 132;
pub const EQUALIZER: u8 = 134;
pub const LOCK_TOUCHPAD: u8 = 144;
pub const PAUSE_ON_BUD_REMOVED: u8 = 108;
pub const FIND_START: u8 = 160;
pub const FIND_STOP: u8 = 161;

/// Highest ambient level the Buds4 Pro accepts; larger values are clamped.
pub const MAX_AMBIENT_LEVEL: u8 = 4;

pub fn noise(mode: NoiseMode) -> Vec<u8> {
    encode(NOISE_CONTROLS, &[mode.to_byte()])
}

pub fn ambient_level(level: u8) -> Vec<u8> {
    encode(AMBIENT_VOLUME, &[level.min(MAX_AMBIENT_LEVEL)])
}

/// `None` turns the equaliser off; `Some(n)` picks preset `n` (zero-based).
pub fn equaliser(preset: Option<u8>) -> Vec<u8> {
    encode(EQUALIZER, &[preset.map_or(0, |p| p.saturating_add(1))])
}

/// The request carries every gesture at once, so callers pass the last state they read.
pub fn touch(state: &Touch) -> Vec<u8> {
    let b = u8::from;
    encode(
        LOCK_TOUCHPAD,
        &[
            1,
            b(state.single),
            b(state.double),
            b(state.triple),
            b(state.hold),
            b(state.double_in_calls),
            b(state.hold_in_calls),
            b(state.volume_swipe),
            state.quick_launch,
            1,
        ],
    )
}

pub fn pinch(current: &Touch, on: bool) -> Vec<u8> {
    touch(&Touch {
        hold: on,
        ..*current
    })
}

pub fn volume_swipe(current: &Touch, on: bool) -> Vec<u8> {
    touch(&Touch {
        volume_swipe: on,
        ..*current
    })
}

pub fn wear_pause(on: bool) -> Vec<u8> {
    encode(PAUSE_ON_BUD_REMOVED, &[u8::from(on)])
}

pub fn find(on: bool) -> Vec<u8> {
    encode(if on { FIND_START } else { FIND_STOP }, &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Decoder;

    fn one(bytes: Vec<u8>) -> (u8, Vec<u8>) {
        let frames = Decoder::new().push(&bytes);
        assert_eq!(frames.len(), 1);
        (frames[0].id, frames[0].payload.clone())
    }

    #[test]
    fn set_frames_carry_the_reference_ids_and_payloads() {
        assert_eq!(one(noise(NoiseMode::Anc)), (120, vec![1]));
        assert_eq!(one(ambient_level(9)), (132, vec![4]));
        assert_eq!(one(equaliser(None)), (134, vec![0]));
        assert_eq!(one(equaliser(Some(2))), (134, vec![3]));
        assert_eq!(one(wear_pause(true)), (108, vec![1]));
        assert_eq!(one(find(true)), (160, vec![]));
        assert_eq!(one(find(false)), (161, vec![]));
        let t = Touch {
            single: true,
            quick_launch: 7,
            ..Touch::default()
        };
        assert_eq!(one(pinch(&t, true)).1, vec![1, 1, 0, 0, 1, 0, 0, 0, 7, 1]);
        assert_eq!(
            one(volume_swipe(&t, true)).1,
            vec![1, 1, 0, 0, 0, 0, 0, 1, 7, 1]
        );
    }
}
