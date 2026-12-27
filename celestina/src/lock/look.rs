//! The look the lock is started with (text size, weight, accent, density,
//! roundness): the last appearance the shell read, kept in memory so a spawn
//! never waits for the settings file.
#![forbid(unsafe_code)]

use std::sync::{Arc, Mutex, PoisonError};

use celestina_settings::{Appearance, Material};
use celestina_tokens::LockLook;

/// The last look, shared between the loop, which writes it when the
/// appearance changes, and the lock worker, which reads it at each spawn.
/// Until something is written it is the lock's defaults.
#[derive(Clone, Debug, Default)]
pub struct LookStore(Arc<Mutex<LockLook>>);

impl LookStore {
    /// Remembers the look of `appearance` and `material`.
    pub fn set(&self, appearance: &Appearance, material: &Material) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = look_of(appearance, material);
    }

    #[must_use]
    pub fn get(&self) -> LockLook {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn look_of(appearance: &Appearance, material: &Material) -> LockLook {
    LockLook {
        text: appearance.text_scale.factor() as f32,
        weight: material.text.weight,
        accent: material.colors.accent,
        density: appearance.density,
        roundness: appearance.roundness,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_settings::{Density, Roundness, TextScale};
    use celestina_tokens::TEXT_STEPS;

    #[test]
    fn the_text_steps_are_the_settings_names_and_factors() {
        let steps = [
            TextScale::Compact,
            TextScale::Normal,
            TextScale::Large,
            TextScale::Larger,
        ];
        assert_eq!(
            TEXT_STEPS,
            steps.map(|step| (step.as_str(), step.factor() as f32))
        );
    }

    #[test]
    fn every_setting_reaches_the_value_the_lock_reads() {
        let store = LookStore::default();
        assert_eq!(store.get(), LockLook::DEFAULT);
        let mut material = Material::default();
        material.text.weight = 600;
        material.colors.accent = [0xf7, 0xf8, 0xfc];
        let appearance = Appearance {
            text_scale: TextScale::Larger,
            density: Density::Roomy,
            roundness: Roundness::Soft,
            ..Appearance::default()
        };
        // Any clone writes the one value.
        store.clone().set(&appearance, &material);
        assert_eq!(
            store.get().encode(),
            "1;text=larger;weight=600;accent=f7f8fc;density=roomy;roundness=soft"
        );
        assert_eq!(LockLook::decode(store.get().encode().as_ref()), store.get());
    }
}
