//! Rumble: the effects a game uploads to the virtual pad, played on the real one
//! at the stored vibration strength. Every request is answered: a game blocks
//! on one that is not.

use std::collections::BTreeMap;
use std::io;

use evdev::{FFEffectData, FFEffectKind};

use crate::log::log;

/// How many effects a game may hold at once on the virtual pad.
pub(crate) const EFFECTS_MAX: u32 = 16;

/// An effect living on the real pad; dropping it erases it.
pub(crate) trait Effect: Send {
    fn update(&mut self, data: FFEffectData) -> io::Result<()>;
    /// Plays it `count` times; 0 stops it.
    fn play(&mut self, count: i32) -> io::Result<()>;
}

pub(crate) trait Motor {
    fn upload(&mut self, data: FFEffectData) -> io::Result<Box<dyn Effect>>;
}

/// The motor while the real pad is away: effects are only remembered.
pub(crate) struct Unplugged;

impl Motor for Unplugged {
    fn upload(&mut self, _: FFEffectData) -> io::Result<Box<dyn Effect>> {
        Err(io::ErrorKind::NotConnected.into())
    }
}

pub(crate) fn scale(magnitude: u16, percent: u8) -> u16 {
    let scaled = u32::from(magnitude) * u32::from(percent.min(100)) / 100;
    u16::try_from(scaled).unwrap_or(magnitude)
}

struct Slot {
    data: FFEffectData,
    live: Option<Box<dyn Effect>>,
}

#[derive(Default)]
pub(crate) struct Effects {
    slots: BTreeMap<i16, Slot>,
}

impl Effects {
    /// Takes a new or changed effect; the value to answer the game with.
    pub(crate) fn upload(
        &mut self,
        id: i16,
        mut data: FFEffectData,
        motor: &mut dyn Motor,
        percent: u8,
    ) -> i32 {
        if let FFEffectKind::Rumble {
            strong_magnitude,
            weak_magnitude,
        } = &mut data.kind
        {
            *strong_magnitude = scale(*strong_magnitude, percent);
            *weak_magnitude = scale(*weak_magnitude, percent);
        }
        let live = match self.slots.remove(&id).and_then(|slot| slot.live) {
            Some(mut effect) => effect.update(data).ok().map(|()| effect),
            None => motor.upload(data).ok(),
        };
        self.slots.insert(id, Slot { data, live });
        0
    }

    pub(crate) fn erase(&mut self, id: i16) {
        self.slots.remove(&id);
    }

    pub(crate) fn play(&mut self, id: i16, count: i32, motor: &mut dyn Motor) {
        let Some(slot) = self.slots.get_mut(&id) else {
            return;
        };
        // Uploaded while the pad was away: it goes to the pad on first play.
        if slot.live.is_none() && count > 0 {
            slot.live = motor.upload(slot.data).ok();
        }
        if let Some(effect) = slot.live.as_mut() {
            if let Err(error) = effect.play(count) {
                log("xbox", &format!("rumble: {error}"));
                slot.live = None;
            }
        }
    }

    /// The real pad is going: its handles with it, the game's effects stay.
    pub(crate) fn detach(&mut self) {
        for slot in self.slots.values_mut() {
            slot.live = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock::LockOk;
    use evdev::{FFReplay, FFTrigger};
    use std::sync::{Arc, Mutex};

    type Calls = Arc<Mutex<Vec<String>>>;

    struct Recorded(Calls);

    impl Effect for Recorded {
        fn update(&mut self, data: FFEffectData) -> io::Result<()> {
            self.0.lock_ok().push(format!("update {:?}", data.kind));
            Ok(())
        }
        fn play(&mut self, count: i32) -> io::Result<()> {
            self.0.lock_ok().push(format!("play {count}"));
            Ok(())
        }
    }

    struct Recording(Calls);

    impl Motor for Recording {
        fn upload(&mut self, data: FFEffectData) -> io::Result<Box<dyn Effect>> {
            self.0.lock_ok().push(format!("upload {:?}", data.kind));
            Ok(Box::new(Recorded(Arc::clone(&self.0))))
        }
    }

    fn rumble(magnitude: u16) -> FFEffectData {
        FFEffectData {
            direction: 0,
            trigger: FFTrigger::default(),
            replay: FFReplay::default(),
            kind: FFEffectKind::Rumble {
                strong_magnitude: magnitude,
                weak_magnitude: 0,
            },
        }
    }

    #[test]
    fn rumble_is_scaled_by_strength() {
        assert_eq!(scale(u16::MAX, 70), 45874);
        assert_eq!(scale(u16::MAX, 100), u16::MAX);
        assert_eq!(scale(1234, 0), 0);
    }

    #[test]
    fn upload_without_a_pad_is_answered() {
        let mut effects = Effects::default();
        assert_eq!(effects.upload(0, rumble(100), &mut Unplugged, 70), 0);
        effects.play(0, 1, &mut Unplugged);
        effects.erase(0);
        effects.erase(7);
        // Once a pad is there, a remembered effect reaches it on play.
        assert_eq!(effects.upload(1, rumble(1000), &mut Unplugged, 50), 0);
        let calls = Calls::default();
        effects.play(1, 1, &mut Recording(Arc::clone(&calls)));
        let calls = calls.lock_ok();
        assert!(calls[0].contains("strong_magnitude: 500"), "{calls:?}");
        assert_eq!(calls[1], "play 1");
    }
}
