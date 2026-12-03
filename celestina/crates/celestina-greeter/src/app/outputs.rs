//! Which output holds the card (greeter design §5.2): the one with the most
//! pixels, ties broken by connector name. Pure: the outputs as the runtime
//! reports them in, the primary and whether it moved out.
#![forbid(unsafe_code)]

use celestina_wayland::{OutputId, OutputInfo};

/// What the choice needs of an output.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub id: OutputId,
    /// The connector name (`DP-1`).
    pub name: String,
    /// Logical size.
    pub logical: (u32, u32),
    pub scale: f64,
}

impl From<&OutputInfo> for Screen {
    fn from(info: &OutputInfo) -> Self {
        Screen {
            id: info.id,
            name: info.name.clone(),
            logical: info.logical_size,
            scale: info.scale,
        }
    }
}

impl Screen {
    /// The output's device pixels: its logical area times the square of its
    /// scale. A scale that is not a positive number counts as 1.
    fn pixels(&self) -> f64 {
        let scale = if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        };
        f64::from(self.logical.0) * f64::from(self.logical.1) * scale * scale
    }
}

/// The output that holds the card: the largest by pixels, and among equals
/// the one whose name sorts first. `None` with no output.
#[must_use]
pub fn primary(screens: &[Screen]) -> Option<OutputId> {
    screens
        .iter()
        .min_by(|a, b| {
            b.pixels()
                .total_cmp(&a.pixels())
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.id.cmp(&b.id))
        })
        .map(|screen| screen.id)
}

/// The primary output before and after a change of the outputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub was: Option<OutputId>,
    pub now: Option<OutputId>,
}

impl Change {
    /// Whether the card is on another output than before (or on none).
    #[must_use]
    pub fn moved(self) -> bool {
        self.was != self.now
    }

    /// Whether the card left an output it was on: the moment the field is
    /// wiped. The first output of all takes the card from nowhere, which
    /// loses nothing.
    #[must_use]
    pub fn left(self) -> bool {
        self.was.is_some() && self.moved()
    }
}

/// The outputs the compositor has now, and the one with the card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outputs {
    screens: Vec<Screen>,
    primary: Option<OutputId>,
}

impl Outputs {
    /// The output with the card.
    #[must_use]
    pub fn primary(&self) -> Option<OutputId> {
        self.primary
    }

    /// An output appeared or changed its size or scale.
    pub fn upsert(&mut self, screen: Screen) -> Change {
        match self.screens.iter_mut().find(|known| known.id == screen.id) {
            Some(known) => *known = screen,
            None => self.screens.push(screen),
        }
        self.choose()
    }

    /// An output went away.
    pub fn remove(&mut self, id: OutputId) -> Change {
        self.screens.retain(|known| known.id != id);
        self.choose()
    }

    fn choose(&mut self) -> Change {
        let was = self.primary;
        self.primary = primary(&self.screens);
        Change {
            was,
            now: self.primary,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn screen(id: u32, name: &str, logical: (u32, u32), scale: f64) -> Screen {
        Screen {
            id: OutputId(id),
            name: name.to_owned(),
            logical,
            scale,
        }
    }

    #[test]
    fn the_largest_output_is_primary_and_ties_break_by_name() {
        let hdmi = screen(1, "HDMI-A-1", (1920, 1080), 1.0);
        let dp1 = screen(2, "DP-1", (2560, 1440), 1.5);
        let dp2 = screen(3, "DP-2", (1920, 1080), 1.0);
        let all = [hdmi.clone(), dp1.clone(), dp2.clone()];
        assert_eq!(primary(&all), Some(dp1.id));
        // The order the compositor announces them in changes nothing.
        assert_eq!(
            primary(&[dp1.clone(), dp2.clone(), hdmi.clone()]),
            Some(dp1.id)
        );
        assert_eq!(
            primary(&[dp2.clone(), hdmi.clone(), dp1]),
            Some(OutputId(2))
        );
        // Two equals: the name decides, whichever came first.
        assert_eq!(primary(&[hdmi.clone(), dp2.clone()]), Some(dp2.id));
        assert_eq!(primary(&[dp2.clone(), hdmi.clone()]), Some(dp2.id));
        // The scale counts squared: a small output at 2 beats a larger at 1.
        let dense = screen(4, "eDP-1", (1280, 800), 2.0);
        assert_eq!(primary(&[hdmi.clone(), dense.clone()]), Some(dense.id));
        // A scale that is no number counts as 1 and loses to a real one.
        let broken = screen(5, "A-1", (1920, 1080), f64::NAN);
        assert_eq!(primary(&[broken.clone(), dense]), Some(OutputId(4)));
        assert_eq!(primary(&[broken, hdmi]), Some(OutputId(5)), "a tie by name");
        assert_eq!(primary(&[]), None);
    }

    #[test]
    fn the_first_output_takes_the_card_and_a_larger_one_takes_it_over() {
        let mut outputs = Outputs::default();
        assert_eq!(outputs.primary(), None);
        let first = outputs.upsert(screen(1, "HDMI-A-1", (1920, 1080), 1.0));
        assert_eq!(
            first,
            Change {
                was: None,
                now: Some(OutputId(1))
            }
        );
        assert!(first.moved() && !first.left(), "nothing to wipe yet");
        let larger = outputs.upsert(screen(2, "DP-1", (2560, 1440), 1.0));
        assert!(larger.left());
        assert_eq!(larger.now, Some(OutputId(2)));
        // The same output announced again, unchanged: nothing moves.
        let again = outputs.upsert(screen(2, "DP-1", (2560, 1440), 1.0));
        assert!(!again.moved() && !again.left());
        // It shrinks below the other: the card goes back.
        let shrunk = outputs.upsert(screen(2, "DP-1", (1280, 720), 1.0));
        assert_eq!(shrunk.now, Some(OutputId(1)));
        // A secondary output going away moves nothing.
        assert!(!outputs.remove(OutputId(2)).moved());
        // The last one going away leaves the card nowhere.
        let gone = outputs.remove(OutputId(1));
        assert!(gone.left());
        assert_eq!(gone.now, None);
    }
}
