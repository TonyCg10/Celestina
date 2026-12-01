//! The keymap dot (CEL-D-033): while a niri binding mode is active, what its
//! shortcuts do.
//!
//! [`Keymaps`] is the app's one handle on it: one layer surface per output
//! while a mode is active or its dot is leaving, and none otherwise. It turns
//! the app's news (the mode, the configuration's binds, an output, a pointer
//! event) into one [`Outcome`] the app carries out, and draws a surface's
//! frame.
//!
//! [`describe`] is the one owner of what a binding's row says: the overview's
//! Shortcuts tab reads it too. [`model`] is what a card shows, [`state`] a
//! dot's movement, [`view`] its look and [`surface`] one output's surface.
//!
//! A mode's name may be logged; no log line and no `Debug` here holds a
//! bind's title or command.
#![forbid(unsafe_code)]

pub mod describe;
pub mod model;
pub mod state;
pub mod surface;
pub mod view;

use std::{fmt, time::Instant};

use celestina_paint::Painter;
use celestina_wayland::{FrameCx, InputEvent, OutputId, SurfaceId};

use crate::providers::keybinds::Keybinds;
use describe::AppNames;
use surface::{Content, Face};

/// The keymap's layer-shell namespace.
pub const NAMESPACE: &str = "celestina-keymap";

/// What the app must do after a call.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Every output without a surface needs one.
    pub create: bool,
    /// The surfaces to destroy.
    pub destroy: Vec<SurfaceId>,
    /// The configuration to read, tagged with this generation; the answer is
    /// for [`Keymaps::loaded`].
    pub load: Option<u64>,
    /// The surfaces to draw again.
    pub redraw: Vec<SurfaceId>,
}

/// The keymap surfaces by output, and what they show.
#[derive(Default)]
pub struct Keymaps {
    live: Vec<Face>,
    /// The active binding mode.
    mode: Option<String>,
    /// The mode the cards draw: the active one, kept while they leave.
    drawn: String,
    /// The read asked for last; an older one's answer is dropped.
    generation: u64,
    /// Bumped when what the cards show changes.
    revision: u64,
    /// The binds as last read, kept while there are surfaces.
    keybinds: Option<Keybinds>,
    apps: AppNames,
    /// The outputs there are, with a surface or without: one that lacks it
    /// (none arrived yet, it could not be made, or it was closed) is asked for
    /// at the next mode change.
    outputs: Vec<OutputId>,
}

impl fmt::Debug for Keymaps {
    /// Counts and the mode's name: no title and no command.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Keymaps")
            .field("surfaces", &self.live.len())
            .field("mode", &self.mode)
            .field("generation", &self.generation)
            .field("read", &self.keybinds.is_some())
            .finish_non_exhaustive()
    }
}

impl Keymaps {
    /// Whether `surface` is a keymap surface.
    #[must_use]
    pub fn owns(&self, surface: SurfaceId) -> bool {
        self.live.iter().any(|face| face.surface == surface)
    }

    /// Whether `output` has a keymap surface.
    #[must_use]
    pub fn has_output(&self, output: OutputId) -> bool {
        self.surface_on(output).is_some()
    }

    /// The keymap surface of `output`.
    #[must_use]
    pub fn surface_on(&self, output: OutputId) -> Option<SurfaceId> {
        self.live
            .iter()
            .find(|face| face.output == output)
            .map(|face| face.surface)
    }

    /// Every keymap surface, in the order they were added.
    #[must_use]
    pub fn surfaces(&self) -> Vec<SurfaceId> {
        self.live.iter().map(|face| face.surface).collect()
    }

    /// Records `surface`, created on `output`. Its dot appears with its first
    /// frame.
    pub fn add(&mut self, output: OutputId, surface: SurfaceId) {
        self.know(output);
        self.live.push(Face::new(output, surface));
        // The smoke reads this line from stderr.
        tracing::info!("keymap surface created");
    }

    /// An output appeared: whether it needs a surface now. With no mode, or
    /// while the dots leave, it gets none, and the next mode makes it.
    pub fn output_added(&mut self, output: OutputId) -> bool {
        self.know(output);
        self.mode.is_some() && !self.has_output(output)
    }

    /// `output` went, its surface with it.
    pub fn remove_output(&mut self, output: OutputId) {
        self.outputs.retain(|known| *known != output);
        self.forget(|face| face.output == output);
    }

    /// Forgets the surfaces `alive` denies: the compositor closed them and
    /// the runtime destroyed them without a word.
    pub fn prune(&mut self, mut alive: impl FnMut(SurfaceId) -> bool) {
        self.forget(|face| !alive(face.surface));
    }

    /// niri's binding mode is `mode` now. From none, the surfaces and the
    /// configuration's binds are asked for; between modes the surfaces stay,
    /// any that is lacking is asked for and the binds are read again; with no
    /// mode the dots fade out.
    pub fn set_mode(&mut self, mode: Option<String>, now: Instant) -> Outcome {
        let mut out = Outcome::default();
        if mode == self.mode {
            return out;
        }
        match &mode {
            Some(name) => {
                out.create =
                    self.live.is_empty() || self.outputs.iter().any(|o| !self.has_output(*o));
                if self.mode.is_none() {
                    if self.live.is_empty() {
                        self.keybinds = None;
                    }
                    for face in &mut self.live {
                        face.enter_mode(now);
                    }
                }
                self.drawn.clone_from(name);
                self.generation = self.generation.wrapping_add(1);
                self.revision = self.revision.wrapping_add(1);
                out.load = Some(self.generation);
            }
            None => {
                for face in &mut self.live {
                    face.leave_mode(now);
                }
            }
        }
        self.mode = mode;
        out.redraw = self.surfaces();
        out
    }

    /// The binds read for `generation` arrived, with the applications' names.
    /// An older read, or one whose mode ended, is dropped.
    pub fn loaded(&mut self, generation: u64, keybinds: Keybinds, apps: &AppNames) -> Outcome {
        if generation != self.generation || self.mode.is_none() {
            return Outcome::default();
        }
        let rows = model::menu(&self.drawn, Some(&keybinds), apps, usize::MAX)
            .rows
            .len();
        // The smoke reads this line from stderr.
        tracing::info!("keymap menu loaded rows={rows}");
        self.keybinds = Some(keybinds);
        self.apps = apps.clone();
        self.revision = self.revision.wrapping_add(1);
        Outcome {
            redraw: self.surfaces(),
            ..Outcome::default()
        }
    }

    /// The applications' names changed, as when the desktop index arrives
    /// after the read: the cards say them from their next frame.
    pub fn set_app_names(&mut self, apps: &AppNames) -> Outcome {
        if self.apps == *apps {
            return Outcome::default();
        }
        self.apps = apps.clone();
        self.revision = self.revision.wrapping_add(1);
        Outcome {
            redraw: self.surfaces(),
            ..Outcome::default()
        }
    }

    /// A pointer event on the keymap surface `surface`.
    pub fn input(&mut self, surface: SurfaceId, ev: &InputEvent, now: Instant) -> Outcome {
        let moved = self
            .live
            .iter_mut()
            .find(|face| face.surface == surface)
            .is_some_and(|face| face.pointer(ev, now));
        Outcome {
            redraw: moved.then_some(surface).into_iter().collect(),
            ..Outcome::default()
        }
    }

    /// Draws the frame of `cx.surface`. A surface that has faded out is
    /// listed in [`Outcome::destroy`]; a frame cannot destroy its own
    /// surface, so the app posts it back to [`Keymaps::gone`].
    pub fn frame(&mut self, cx: &mut FrameCx<'_>, painter: &mut Painter, reduced: bool) -> Outcome {
        let content = Content {
            mode: &self.drawn,
            keybinds: self.keybinds.as_ref(),
            apps: &self.apps,
            revision: self.revision,
            active: self.mode.is_some(),
        };
        let Some(face) = self.live.iter_mut().find(|f| f.surface == cx.surface) else {
            return Outcome::default();
        };
        let faded = face.frame(cx, painter, content, reduced);
        Outcome {
            destroy: faded.then_some(cx.surface).into_iter().collect(),
            ..Outcome::default()
        }
    }

    /// `surface` said it faded out: it goes, unless a mode revived it
    /// meanwhile.
    pub fn gone(&mut self, surface: SurfaceId) -> Outcome {
        let now = Instant::now();
        let due = self.mode.is_none()
            && self
                .live
                .iter()
                .any(|face| face.surface == surface && face.faded(now));
        if !due {
            return Outcome::default();
        }
        self.forget(|face| face.surface == surface);
        Outcome {
            destroy: vec![surface],
            ..Outcome::default()
        }
    }

    /// Drops the surfaces `gone` picks, saying so for each.
    fn forget(&mut self, mut gone: impl FnMut(&Face) -> bool) {
        self.live.retain(|face| {
            let goes = gone(face);
            if goes {
                // The smoke reads this line from stderr.
                tracing::info!("keymap surface destroyed");
            }
            !goes
        });
    }

    /// Records that `output` is there.
    fn know(&mut self, output: OutputId) {
        if !self.outputs.contains(&output) {
            self.outputs.push(output);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use celestina_core::desktop_entry::DesktopEntry;
    use celestina_shell::keybinds::parse;

    use super::*;
    use crate::copy;

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn surface(id: u32) -> SurfaceId {
        SurfaceId(100 + id)
    }

    fn mode(name: &str) -> Option<String> {
        Some(name.to_owned())
    }

    fn read(text: &str) -> Keybinds {
        Keybinds::Groups(parse(text).expect("kdl"))
    }

    /// Two outputs with their surfaces, in the mode `tools`.
    fn shown(now: Instant) -> Keymaps {
        let mut keymaps = Keymaps::default();
        assert!(keymaps.set_mode(mode("tools"), now).create);
        for id in [1, 2] {
            keymaps.add(OutputId(id), surface(id));
        }
        keymaps
    }

    fn both() -> Vec<SurfaceId> {
        vec![surface(1), surface(2)]
    }

    #[test]
    fn a_mode_from_none_asks_for_the_surfaces_and_the_configuration() {
        let mut keymaps = Keymaps::default();
        let out = keymaps.set_mode(mode("tools"), Instant::now());
        assert_eq!(
            out,
            Outcome {
                create: true,
                load: Some(1),
                ..Outcome::default()
            }
        );
    }

    #[test]
    fn no_mode_with_no_mode_and_the_same_mode_again_do_nothing() {
        let t0 = Instant::now();
        let mut keymaps = Keymaps::default();
        assert_eq!(keymaps.set_mode(None, t0), Outcome::default());
        let mut keymaps = shown(t0);
        assert_eq!(keymaps.set_mode(mode("tools"), t0), Outcome::default());
    }

    #[test]
    fn another_mode_reads_again_on_the_same_surfaces_and_drops_the_old_read() {
        let t0 = Instant::now();
        let mut keymaps = shown(t0);
        let out = keymaps.set_mode(mode("zoom"), ms(t0, 10));
        assert_eq!(
            out,
            Outcome {
                load: Some(2),
                redraw: both(),
                ..Outcome::default()
            }
        );
        let old = read(r#"binding-mode "zoom" { A { old; } }"#);
        assert_eq!(
            keymaps.loaded(1, old, &AppNames::default()),
            Outcome::default()
        );
        assert!(keymaps.keybinds.is_none());
        let new = read(r#"binding-mode "zoom" { B { new; } }"#);
        let out = keymaps.loaded(2, new.clone(), &AppNames::default());
        assert_eq!(
            out,
            Outcome {
                redraw: both(),
                ..Outcome::default()
            }
        );
        assert_eq!(keymaps.keybinds, Some(new.clone()));
        // The next mode shows from what was read until its own read arrives.
        keymaps.set_mode(mode("tools"), ms(t0, 20));
        assert_eq!(keymaps.keybinds, Some(new));
    }

    #[test]
    fn the_end_of_the_mode_redraws_and_the_surfaces_go_once_faded() {
        let t0 = Instant::now();
        let mut keymaps = shown(t0);
        let out = keymaps.set_mode(None, ms(t0, 10));
        assert_eq!(
            out,
            Outcome {
                redraw: both(),
                ..Outcome::default()
            }
        );
        for id in [1, 2] {
            let out = keymaps.gone(surface(id));
            assert_eq!(out.destroy, [surface(id)]);
            assert!(!keymaps.owns(surface(id)));
            assert_eq!(keymaps.gone(surface(id)), Outcome::default(), "once");
        }
        let again = keymaps.set_mode(mode("tools"), ms(t0, 400));
        assert!(again.create);
        assert_eq!(again.load, Some(2));
    }

    #[test]
    fn a_read_that_arrives_after_the_mode_ended_is_dropped() {
        let t0 = Instant::now();
        let mut keymaps = shown(t0);
        keymaps.set_mode(None, ms(t0, 10));
        let late = read(r#"binding-mode "tools" { A { a; } }"#);
        assert_eq!(
            keymaps.loaded(1, late, &AppNames::default()),
            Outcome::default()
        );
    }

    #[test]
    fn a_mode_entered_while_leaving_keeps_the_surfaces() {
        let t0 = Instant::now();
        let mut keymaps = shown(t0);
        keymaps.set_mode(None, ms(t0, 10));
        let out = keymaps.set_mode(mode("zoom"), ms(t0, 50));
        assert_eq!(
            out,
            Outcome {
                load: Some(2),
                redraw: both(),
                ..Outcome::default()
            }
        );
        // The post that said a surface had faded comes too late.
        assert_eq!(keymaps.gone(surface(1)), Outcome::default());
        assert!(keymaps.owns(surface(1)));
    }

    #[test]
    fn a_surface_that_went_while_the_others_faded_is_made_again() {
        let t0 = Instant::now();
        let mut keymaps = shown(t0);
        keymaps.set_mode(None, ms(t0, 10));
        keymaps.gone(surface(1));
        assert!(keymaps.set_mode(mode("zoom"), ms(t0, 50)).create);
        assert!(!keymaps.has_output(OutputId(1)));
        assert!(keymaps.has_output(OutputId(2)));
    }

    #[test]
    fn an_output_that_arrives_gets_a_surface_while_a_mode_is_active() {
        let t0 = Instant::now();
        let mut keymaps = Keymaps::default();
        assert!(!keymaps.output_added(OutputId(1)), "no mode");
        // A mode active before any output is known.
        assert!(keymaps.set_mode(mode("tools"), t0).create);
        assert!(keymaps.output_added(OutputId(1)));
        keymaps.add(OutputId(1), surface(1));
        assert!(!keymaps.output_added(OutputId(1)), "it has one");
        assert!(keymaps.output_added(OutputId(2)));
        // While the dots leave, none is made; the next mode makes it.
        keymaps.set_mode(None, ms(t0, 10));
        assert!(!keymaps.output_added(OutputId(2)));
        assert!(keymaps.set_mode(mode("zoom"), ms(t0, 50)).create);
    }

    #[test]
    fn a_removed_output_takes_its_surface_with_it() {
        let mut keymaps = shown(Instant::now());
        assert_eq!(keymaps.surface_on(OutputId(1)), Some(surface(1)));
        keymaps.remove_output(OutputId(1));
        assert!(!keymaps.owns(surface(1)) && !keymaps.has_output(OutputId(1)));
        assert_eq!(keymaps.surfaces(), [surface(2)]);
        assert_eq!(keymaps.surface_on(OutputId(1)), None);
        keymaps.remove_output(OutputId(9));
        assert_eq!(keymaps.surfaces(), [surface(2)]);
    }

    #[test]
    fn a_surface_the_compositor_closed_is_forgotten_and_made_again() {
        let t0 = Instant::now();
        let mut keymaps = shown(t0);
        keymaps.set_mode(None, ms(t0, 10));
        keymaps.prune(|id| id != surface(2));
        assert_eq!(keymaps.surfaces(), [surface(1)]);
        assert!(keymaps.set_mode(mode("zoom"), ms(t0, 50)).create);
    }

    #[test]
    fn a_surface_closed_during_a_mode_is_made_again_at_the_next_one() {
        let t0 = Instant::now();
        let mut keymaps = shown(t0);
        keymaps.prune(|id| id != surface(2));
        assert!(keymaps.set_mode(mode("zoom"), ms(t0, 50)).create);
        keymaps.add(OutputId(2), surface(3));
        assert!(!keymaps.set_mode(mode("tools"), ms(t0, 60)).create);
    }

    #[test]
    fn the_only_surface_closed_during_a_mode_is_made_again_at_the_next_one() {
        let t0 = Instant::now();
        let mut keymaps = Keymaps::default();
        keymaps.output_added(OutputId(1));
        keymaps.set_mode(mode("tools"), t0);
        keymaps.add(OutputId(1), surface(1));
        keymaps.prune(|_| false);
        assert!(keymaps.set_mode(mode("zoom"), ms(t0, 50)).create);
    }

    #[test]
    fn a_surface_that_could_not_be_made_is_asked_for_at_every_mode_change() {
        let t0 = Instant::now();
        let mut keymaps = Keymaps::default();
        for id in [1, 2] {
            keymaps.output_added(OutputId(id));
        }
        keymaps.set_mode(mode("tools"), t0);
        // The second output's surface cannot be created: nothing is added.
        keymaps.add(OutputId(1), surface(1));
        assert!(keymaps.set_mode(mode("zoom"), ms(t0, 50)).create);
        assert!(keymaps.set_mode(mode("tools"), ms(t0, 60)).create);
        // An output that is gone is asked for no more.
        keymaps.remove_output(OutputId(2));
        assert!(!keymaps.set_mode(mode("zoom"), ms(t0, 70)).create);
    }

    #[test]
    fn a_surface_that_could_not_be_made_for_a_new_output_is_asked_for_again() {
        let t0 = Instant::now();
        let mut keymaps = shown(t0);
        assert!(keymaps.output_added(OutputId(3)));
        assert!(keymaps.set_mode(mode("zoom"), ms(t0, 50)).create);
    }

    #[test]
    fn names_that_arrive_after_the_read_redraw_the_cards() {
        let t0 = Instant::now();
        let mut keymaps = shown(t0);
        let bound = read(r#"binding-mode "tools" { A { spawn "grafita"; } }"#);
        keymaps.loaded(1, bound, &AppNames::default());
        let says = |keymaps: &Keymaps| {
            let menu = model::menu("tools", keymaps.keybinds.as_ref(), &keymaps.apps, 10);
            menu.rows[0].label.clone()
        };
        assert_eq!(says(&keymaps), copy::shortcuts_open_program("grafita"));
        let revision = keymaps.revision;
        let names = AppNames::from_entries(&[DesktopEntry {
            id: "org.celestina.Grafita.desktop".to_owned(),
            name: "Grafita".to_owned(),
            exec: "grafita %u".to_owned(),
            ..DesktopEntry::default()
        }]);
        assert_eq!(
            keymaps.set_app_names(&names),
            Outcome {
                redraw: both(),
                ..Outcome::default()
            }
        );
        assert_ne!(keymaps.revision, revision);
        assert_eq!(says(&keymaps), copy::shortcuts_open_program("Grafita"));
        // The same names again change nothing.
        let revision = keymaps.revision;
        assert_eq!(keymaps.set_app_names(&names), Outcome::default());
        assert_eq!(keymaps.revision, revision);
    }

    #[test]
    fn a_surface_of_nobody_does_nothing() {
        let t0 = Instant::now();
        let mut keymaps = shown(t0);
        let stray = SurfaceId(7);
        assert!(!keymaps.owns(stray));
        let motion = InputEvent::PointerMotion { x: 1.0, y: 1.0 };
        assert_eq!(keymaps.input(stray, &motion, t0), Outcome::default());
        assert_eq!(keymaps.gone(stray), Outcome::default());
    }

    #[test]
    fn debug_prints_no_title_and_no_command() {
        let t0 = Instant::now();
        let mut keymaps = shown(t0);
        let read = read(
            r#"binding-mode "tools" { A hotkey-overlay-title="private-title" { spawn "private-command"; } }"#,
        );
        keymaps.loaded(1, read, &AppNames::default());
        let said = format!("{keymaps:?}");
        assert!(!said.contains("private"), "{said}");
    }
}
