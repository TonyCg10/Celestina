//! One output's keymap surface: its layer-shell spec, its dot, the card laid
//! out for the content in force and the frame that draws them.
//!
//! [`Face`] is that surface's state. The holder ([`super::Keymaps`]) gives it
//! the content; it keeps the dot's movement, the tree of the card and the
//! regions last sent. At rest it asks for no frame.
#![forbid(unsafe_code)]

use std::time::Instant;

use celestina_paint::{Painter, Theme};
use celestina_ui::Tree;
use celestina_wayland::{
    Anchoring, FrameCx, InputEvent, KeyboardInteractivity, Layer, LayerSpec, OutputId, SurfaceId,
};

use super::{
    describe::AppNames,
    model,
    state::Dot,
    view::{self, Measure, Regions, SURFACE_MAX_H, SURFACE_TRIM, SURFACE_W},
    NAMESPACE,
};
use crate::providers::keybinds::Keybinds;

/// The spec of the keymap surface on `output`, `output_h` tall: in the bottom
/// right corner, above every window and over every exclusive zone, with no
/// keyboard.
#[must_use]
pub fn spec(output: OutputId, output_h: f32) -> LayerSpec {
    // At least one px: a side of 0 would stretch between the anchors. A
    // height that is not a number takes that too.
    let height = if output_h.is_finite() {
        (output_h - SURFACE_TRIM).clamp(1.0, SURFACE_MAX_H)
    } else {
        1.0
    };
    LayerSpec {
        output: Some(output),
        namespace: NAMESPACE,
        layer: Layer::Overlay,
        anchor: Anchoring::BottomRight,
        size: (SURFACE_W as u32, height as u32),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::None,
    }
}

/// What every surface shows.
#[derive(Clone, Copy)]
pub(super) struct Content<'a> {
    /// The mode the cards draw: the active one, or the one that just ended.
    pub mode: &'a str,
    pub keybinds: Option<&'a Keybinds>,
    pub apps: &'a AppNames,
    /// Bumped when any of the above changes.
    pub revision: u64,
    /// Whether the mode is still active.
    pub active: bool,
}

/// The card as laid out, and what it was laid out for.
#[derive(Debug)]
struct Built {
    revision: u64,
    theme: Theme,
    size: (f32, f32),
    dpr: f32,
    card: (f32, f32),
    tree: Tree,
}

/// One output's surface and what it shows.
#[derive(Debug)]
pub(super) struct Face {
    pub output: OutputId,
    pub surface: SurfaceId,
    /// Made by the first frame, which starts its appearance.
    dot: Option<Dot>,
    built: Option<Built>,
    /// The regions last sent; `None` before the first frame.
    sent: Option<Regions>,
    /// Whether the journal last said the card is open.
    said_open: bool,
}

impl Face {
    pub fn new(output: OutputId, surface: SurfaceId) -> Face {
        Face {
            output,
            surface,
            dot: None,
            built: None,
            sent: None,
            said_open: false,
        }
    }

    pub fn enter_mode(&mut self, now: Instant) {
        if let Some(dot) = &mut self.dot {
            dot.enter_mode(now);
        }
    }

    pub fn leave_mode(&mut self, now: Instant) {
        if let Some(dot) = &mut self.dot {
            dot.leave_mode(now);
        }
    }

    /// Whether a surface whose mode ended has nothing left to show at `now`.
    pub fn faded(&self, now: Instant) -> bool {
        self.dot.is_none_or(|dot| dot.gone(now))
    }

    /// The card's size, once laid out.
    #[cfg(test)]
    fn card(&self) -> Option<(f32, f32)> {
        self.built.as_ref().map(|built| built.card)
    }

    /// A pointer event: only where the pointer is matters. True when it went
    /// onto the dot or the card, or off both, which asks for a frame.
    pub fn pointer(&mut self, ev: &InputEvent, now: Instant) -> bool {
        let at = match *ev {
            InputEvent::PointerMotion { x, y } => Some((x, y)),
            InputEvent::PointerLeave => None,
            _ => return false,
        };
        let (Some(dot), Some(built)) = (&mut self.dot, &self.built) else {
            return false;
        };
        let inside = at.is_some_and(|(x, y)| {
            view::regions(
                dot.look(now),
                built.size,
                built.card,
                true,
                built.theme.radius_lg,
            )
            .input
            .iter()
            .any(|rect| rect.contains(x, y))
        });
        let before = (dot.is_open(), dot.due(now).is_some());
        dot.pointer(inside, now);
        before != (dot.is_open(), dot.due(now).is_some())
    }

    /// Brings the dot to `now` and lays the card out when the content, the
    /// theme or the surface changed. False when there is nothing to draw: the
    /// mode ended and the fade is over, or it ended before the first frame.
    pub fn step(
        &mut self,
        content: Content<'_>,
        theme: &Theme,
        (size, dpr): ((f32, f32), f32),
        now: Instant,
        reduced: bool,
        measure: impl Measure,
    ) -> bool {
        if self.dot.is_none() && !content.active {
            return false;
        }
        let dot = self.dot.get_or_insert_with(|| Dot::new(now, reduced));
        dot.set_reduced(reduced);
        dot.tick(now);
        if dot.gone(now) {
            return false;
        }
        let laid_out = self.built.as_ref().is_some_and(|b| {
            b.revision == content.revision && b.size == size && b.dpr == dpr && b.theme == *theme
        });
        if !laid_out {
            let menu = model::menu(
                content.mode,
                content.keybinds,
                content.apps,
                view::rows_that_fit(size.1, theme),
            );
            let card = view::card(&menu, theme, size, measure);
            // A new tree each time: what replaces a card's content appears at
            // once, with nothing of the old one sliding or fading over it.
            let mut tree = Tree::new(reduced, theme);
            tree.apply(card.view, now);
            self.built = Some(Built {
                revision: content.revision,
                theme: theme.clone(),
                size,
                dpr,
                card: card.size,
                tree,
            });
        }
        true
    }

    /// Whether `regions` differ from the ones last sent (and are taken as
    /// sent).
    fn take_due(&mut self, regions: &Regions) -> bool {
        if self.sent.as_ref() == Some(regions) {
            return false;
        }
        self.sent = Some(regions.clone());
        true
    }

    /// Says in the journal that the card opened or closed, once per change.
    fn journal(&mut self) {
        let Some(dot) = self.dot.filter(|dot| !dot.leaving()) else {
            return;
        };
        if dot.is_open() == self.said_open {
            return;
        }
        self.said_open = dot.is_open();
        // The smoke reads these lines from stderr.
        if self.said_open {
            tracing::info!("keymap open");
        } else {
            tracing::info!("keymap closed");
        }
    }

    /// Draws one frame and sends the regions when they changed; asks for the
    /// next frame only while something moves, and for one when a close is
    /// due. True when the surface has faded out and can go: it was painted
    /// empty.
    pub fn frame(
        &mut self,
        cx: &mut FrameCx<'_>,
        painter: &mut Painter,
        content: Content<'_>,
        reduced: bool,
    ) -> bool {
        let now = cx.now;
        let dpr = cx.scale as f32;
        let theme = painter.theme().clone();
        let seen = self.step(
            content,
            &theme,
            (cx.size, dpr),
            now,
            reduced,
            |text, style, max| painter.text().measure(text, style, max, dpr),
        );
        painter.begin(cx.size, dpr, cx.blur_available);
        let mut regions = Regions::default();
        if let (true, Some(dot), Some(built)) = (seen, self.dot, self.built.as_mut()) {
            built.tree.layout(cx.size, painter.text(), dpr);
            if let Some(fault) = built.tree.take_fault() {
                tracing::warn!(%fault, "keymap: layout fault");
            }
            let look = dot.look(now);
            view::paint(
                painter,
                cx.size,
                built.card,
                look,
                dot.scale(now),
                &mut built.tree,
                now,
            );
            regions = view::regions(look, cx.size, built.card, !dot.leaving(), theme.radius_lg);
            if view::blur_waits(look.open, dot.scale(now)) {
                regions.blur.clear();
            }
        }
        painter.end();
        if self.take_due(&regions) {
            cx.ctl.set_blur_region(&regions.blur);
            cx.ctl.set_input_region(&regions.input);
        }
        let Some(dot) = self.dot.filter(|_| seen) else {
            cx.ctl.withdraw_redraw();
            return true;
        };
        self.journal();
        if dot.animating(now) {
            cx.ctl.request_redraw();
        }
        // Nothing moves while a close waits: one frame at its deadline.
        match dot.due(now) {
            Some(wait) => cx.ctl.redraw_after_withdrawable(wait),
            None => cx.ctl.withdraw_redraw(),
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use celestina_paint::TextStyle;
    use celestina_shell::keybinds::parse;
    use celestina_wayland::Rect;

    use super::*;
    use crate::keymap::state::Look;

    const SIZE: (f32, f32) = (504.0, 720.0);

    fn fake_measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
        (7.0 * s.chars().count() as f32, 16.0)
    }

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn motion(x: f32, y: f32) -> InputEvent {
        InputEvent::PointerMotion { x, y }
    }

    fn keybinds(rows: usize) -> Keybinds {
        let binds: String = (0..rows)
            .map(|n| format!("F{n} {{ action-{n}; }}\n"))
            .collect();
        Keybinds::Groups(parse(&format!("binding-mode \"m\" {{ {binds} }}")).expect("kdl"))
    }

    struct World {
        keybinds: Keybinds,
        apps: AppNames,
    }

    impl World {
        fn content(&self, revision: u64, active: bool) -> Content<'_> {
            Content {
                mode: "m",
                keybinds: Some(&self.keybinds),
                apps: &self.apps,
                revision,
                active,
            }
        }
    }

    fn world(rows: usize) -> World {
        World {
            keybinds: keybinds(rows),
            apps: AppNames::default(),
        }
    }

    fn step(face: &mut Face, content: Content<'_>, now: Instant) -> bool {
        face.step(
            content,
            &Theme::dark(),
            (SIZE, 1.0),
            now,
            false,
            fake_measure,
        )
    }

    fn shown() -> (Face, World, Instant) {
        let mut face = Face::new(OutputId(1), SurfaceId(7));
        let world = world(3);
        let t0 = Instant::now();
        assert!(step(&mut face, world.content(1, true), t0));
        (face, world, t0)
    }

    fn look(face: &Face, now: Instant) -> Look {
        face.dot.expect("a dot").look(now)
    }

    #[test]
    fn the_spec_is_the_designs() {
        let spec = spec(OutputId(3), 1440.0);
        assert_eq!(spec.output, Some(OutputId(3)));
        assert_eq!(spec.namespace, "celestina-keymap");
        assert_eq!(spec.layer, Layer::Overlay);
        assert_eq!(spec.anchor, Anchoring::BottomRight);
        assert_eq!(spec.size, (504, 720));
        assert_eq!(spec.exclusive_zone, -1);
        assert_eq!(spec.keyboard, KeyboardInteractivity::None);
        assert_eq!(super::spec(OutputId(3), 600.0).size, (504, 552));
        // A zero side would stretch the surface between its anchors.
        for tiny in [0.0, 48.0, f32::NAN] {
            assert_eq!(super::spec(OutputId(3), tiny).size, (504, 1), "{tiny}");
        }
    }

    #[test]
    fn only_the_corner_opens_a_closed_dot() {
        let (mut face, _world, t0) = shown();
        assert!(!face.pointer(&motion(400.0, 600.0), ms(t0, 300)));
        assert!(face.pointer(&motion(457.0, 673.0), ms(t0, 300)));
        assert!(look(&face, ms(t0, 700)).open == 1.0);
        // Moving within it asks for nothing more.
        assert!(!face.pointer(&motion(460.0, 700.0), ms(t0, 720)));
    }

    #[test]
    fn the_open_card_holds_the_pointer_and_leaving_both_closes_it() {
        let (mut face, world, t0) = shown();
        face.pointer(&motion(480.0, 700.0), ms(t0, 300));
        assert!(step(&mut face, world.content(1, true), ms(t0, 700)));
        let (w, h) = face.card().expect("a card");
        // The card's far corner, well outside the corner square.
        let inside = motion(504.0 - 12.0 - w + 30.0, 720.0 - 12.0 - h + 30.0);
        assert!(!face.pointer(&inside, ms(t0, 800)), "still on it");
        assert!(look(&face, ms(t0, 1300)).open == 1.0);
        assert!(face.pointer(&InputEvent::PointerLeave, ms(t0, 1300)));
        assert!(step(&mut face, world.content(1, true), ms(t0, 1450)));
        assert_eq!(look(&face, ms(t0, 1800)).open, 0.0);
    }

    #[test]
    fn a_motion_outside_the_card_counts_as_leaving() {
        let (mut face, _world, t0) = shown();
        face.pointer(&motion(480.0, 700.0), ms(t0, 300));
        assert!(face.pointer(&motion(5.0, 5.0), ms(t0, 800)));
        assert!(face.dot.expect("a dot").due(ms(t0, 800)).is_some());
        let press = InputEvent::PointerPress {
            x: 480.0,
            y: 700.0,
            button: 0x110,
            serial: 1,
        };
        assert!(!face.pointer(&press, ms(t0, 810)), "a click does nothing");
    }

    #[test]
    fn a_pointer_before_the_first_frame_is_nothing() {
        let mut face = Face::new(OutputId(1), SurfaceId(7));
        assert!(!face.pointer(&motion(480.0, 700.0), Instant::now()));
    }

    #[test]
    fn a_surface_whose_mode_ended_before_its_first_frame_has_nothing_to_draw() {
        let mut face = Face::new(OutputId(1), SurfaceId(7));
        let world = world(1);
        assert!(!step(&mut face, world.content(1, false), Instant::now()));
        assert!(face.dot.is_none());
    }

    #[test]
    fn the_card_follows_the_content_and_the_theme() {
        let (mut face, mut world, t0) = shown();
        let three = face.card().expect("a card");
        world.keybinds = keybinds(40);
        // The same revision: nothing is read again.
        assert!(step(&mut face, world.content(1, true), ms(t0, 10)));
        assert_eq!(face.card(), Some(three));
        assert!(step(&mut face, world.content(2, true), ms(t0, 20)));
        let full = face.card().expect("a card");
        assert!(full.1 > three.1 && full.1 <= 708.0, "{full:?}");
        let large = Theme::dark().scaled(1.3);
        assert!(face.step(
            world.content(2, true),
            &large,
            ((504.0, 400.0), 1.0),
            ms(t0, 30),
            false,
            fake_measure,
        ));
        assert!(face.card().expect("a card").1 <= 388.0);
    }

    #[test]
    fn an_open_card_stays_open_through_a_change_of_content() {
        let (mut face, mut world, t0) = shown();
        face.pointer(&motion(480.0, 700.0), ms(t0, 300));
        world.keybinds = keybinds(8);
        assert!(step(&mut face, world.content(2, true), ms(t0, 700)));
        assert_eq!(look(&face, ms(t0, 700)).open, 1.0);
        assert_eq!(look(&face, ms(t0, 700)).content, 1.0);
    }

    #[test]
    fn the_fade_ends_with_nothing_to_draw() {
        let (mut face, world, t0) = shown();
        face.leave_mode(ms(t0, 500));
        assert!(step(&mut face, world.content(1, false), ms(t0, 560)));
        assert!(!face.faded(ms(t0, 619)));
        assert!(!step(&mut face, world.content(1, false), ms(t0, 620)));
        assert!(face.faded(ms(t0, 620)));
    }

    #[test]
    fn regions_are_sent_only_when_they_change() {
        let mut face = Face::new(OutputId(1), SurfaceId(7));
        let rest = Regions {
            blur: Vec::new(),
            input: vec![Rect {
                x: 448.0,
                y: 664.0,
                w: 56.0,
                h: 56.0,
            }],
        };
        assert!(face.take_due(&rest));
        assert!(!face.take_due(&rest));
        assert!(face.take_due(&Regions::default()));
    }
}
