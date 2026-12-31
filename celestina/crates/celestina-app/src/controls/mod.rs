//! The controls of an app window (app base, unit A2): each one a function
//! that returns a [`View`](celestina_ui::View) built from the app's state
//! and the frame's [`ViewCx`]. Their look is the identity direction's §5.5;
//! sizes come from the generated tokens and colours from the theme's roles.
//!
//! A control whose states differ from the tree's own highlight draws its
//! plate itself (`celestina_ui::view::draw`) with the inks its state gives
//! it ([`state_amounts`]), so a gallery can pose it; its node stays interactive
//! and focusable, so the tree still recoils it under a press, rings it
//! under the keyboard and reports its click and activation.
#![forbid(unsafe_code)]

use celestina_paint::Role;
use celestina_ui::{Ink, Key, Motion};

use crate::{Glide, Lit, ViewCx};

#[cfg(test)]
mod bench;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;

#[cfg(test)]
mod animated_tests;
mod button;
mod drop_capsule;
mod editor;
pub(crate) mod field;
mod field_states;
pub use field_states::field_states;
pub(crate) mod label;
/// The tests of the contract's `layout`, which need this crate's bench.
#[cfg(test)]
mod layout {
    use celestina_ui::View;

    use super::{card, first_section, row, section, section_label, RowState};

    mod tests;
}
mod pointer_area;
mod segmented;
mod slider;
mod spinner;
mod switch;
mod thumbnail;
mod toggle;
mod treemap;
mod usage_list;

pub use button::{
    button, button_with_icon, button_within, icon_button, tool_button, ButtonKind, CAPSULE_ICON,
};
pub use celestina_app_contract::layout::{
    card, first_section, row, section, section_label, tall_row, RowState,
};
pub use celestina_app_kit::animated::{
    equalizer, pulsing_dot, ringing_bell, ringing_phone, EQUALIZER_SIZE,
};
pub use drop_capsule::drop_capsule;
pub use editor::{
    editor_menu, editor_menu_picked, text_editor, EditorAction, EDITOR_ACTIONS, EDITOR_LINE_HEIGHT,
};
pub use field::{secret_text_field, secret_text_field_of, select, text_field};
pub use field::{secret_text_field_of_enabled, text_field_of};
pub use label::{icon_labels, IconLabels, Label};
pub use pointer_area::{pointer_area, ButtonMask, CursorShape, PointerSpec};
pub use segmented::{segment_key, segmented, segmented_icons};
pub use slider::{slider, slider_mute_key, SliderGlyph, SliderSpec};
pub use spinner::{spinner, spinner_of};
pub use switch::{icon_switch, tool_switch};
pub use thumbnail::{thumbnail, thumbnail_height, ImageHandle, ThumbState};
pub use toggle::{
    check_capsule, check_capsule_mark, icon_toggle, icon_toggle_glyph, icon_toggle_glyph_in,
    ToggleGlyph,
};
pub use treemap::{treemap, Tile, Tone};
pub use usage_list::{usage_list, UsageRow};

/// The slots of a control's gliding values that [`state_amounts`] takes; a
/// control's own values start at [`SLOT_OWN`].
const SLOT_HOVER: u8 = 0;
const SLOT_PRESS: u8 = 1;
/// The first slot free for a control's own gliding values.
pub(crate) const SLOT_OWN: u8 = 8;

/// The roles a part of a control takes at rest, under the pointer and held
/// down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StateRoles {
    pub rest: Role,
    pub hover: Role,
    pub pressed: Role,
}

impl StateRoles {
    /// The ink `hover` of the way (0..=1) under the pointer and `press` of
    /// the way held down.
    pub(crate) fn ink(self, (hover, press): (f32, f32)) -> Ink {
        if press > 0.0 {
            Ink::mixed(self.hover, self.pressed, press)
        } else {
            Ink::mixed(self.rest, self.hover, hover)
        }
    }
}

/// How far the control keyed `key` in state `lit` is under the pointer and
/// held down, each 0..=1: its state reached from the one before over the
/// style's fast step at constant speed, as the reference changes a
/// control's colours. `part` tells apart the parts of one control that
/// travel on their own.
pub(crate) fn state_amounts(cx: &ViewCx<'_>, key: Key, part: u8, lit: Lit) -> (f32, f32) {
    let fast = Glide::linear(Motion::Fast.duration(&cx.theme.motion));
    let slot = |of: u8| of + part.saturating_mul(2);
    (
        cx.glide(key, slot(SLOT_HOVER), amount(lit.hovered), fast),
        cx.glide(key, slot(SLOT_PRESS), amount(lit.pressed), fast),
    )
}

/// 1 while `on`, else 0: the end a glide travels to for a state.
pub(crate) fn amount(on: bool) -> f32 {
    if on {
        1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use celestina_ui::{view, DrawPart, DrawShape, UiEvent, ViewKind};

    use super::testing::{Bench, Stage};
    use super::*;
    use crate::{Pose, Rect};

    const ROLES: StateRoles = StateRoles {
        rest: Role::ControlFill,
        hover: Role::ControlHover,
        pressed: Role::ControlPressed,
    };

    fn plate() -> Key {
        Key::named("plate")
    }

    fn stage(pose: Option<Pose>) -> Stage {
        Stage::new(move |cx| {
            if let Some(pose) = pose {
                cx.pose(plate(), pose);
            }
            let ink = ROLES.ink(state_amounts(cx, plate(), 0, cx.lit(plate())));
            let rect = Rect {
                x: 0.0,
                y: 0.0,
                w: 80.0,
                h: 32.0,
            };
            view::draw(
                plate(),
                vec![DrawPart {
                    shape: DrawShape::Fill { rect, radius: 16.0 },
                    ink,
                }],
            )
            .size(80.0, 32.0)
            .interactive()
            .focusable()
        })
    }

    fn ink(bench: &Bench<Stage>) -> Ink {
        match &bench.view().kind {
            ViewKind::Draw { parts, .. } => parts[0].ink,
            other => panic!("not a drawing: {other:?}"),
        }
    }

    #[test]
    fn a_state_ink_travels_to_the_hover_and_the_pressed_role() {
        let mut bench = Bench::new(stage(None));
        assert_eq!(ink(&bench), Ink::mixed(ROLES.rest, ROLES.hover, 0.0));
        bench.hover(plate());
        assert!(bench.is_animating());
        bench.advance(35);
        let half = ink(&bench);
        assert_eq!((half.role, half.toward), (ROLES.rest, ROLES.hover));
        assert!((half.mix - 0.5).abs() < 0.05, "{half:?}");
        bench.advance(42);
        assert_eq!(ink(&bench), Ink::mixed(ROLES.rest, ROLES.hover, 1.0));
        assert!(!bench.is_animating());
        bench.press(plate());
        bench.advance(84);
        assert_eq!(ink(&bench), Ink::mixed(ROLES.hover, ROLES.pressed, 1.0));
    }

    /// Linux `BTN_RIGHT`.
    const BTN_RIGHT: u32 = 0x111;

    /// An app that is one bare slider 200 px wide at the window's left
    /// edge and keeps the level it is asked for, as an app does.
    struct Fader {
        level: u8,
        asked: Vec<UiEvent>,
    }

    impl crate::App for Fader {
        type Message = ();

        fn view(&self, cx: &ViewCx<'_>) -> celestina_ui::View {
            cx.slides(plate(), self.level, 150);
            view::draw(plate(), Vec::new())
                .size(200.0, 32.0)
                .interactive()
                .focusable()
        }

        fn event(&mut self, ev: UiEvent, _cx: &mut crate::AppCx<'_>) {
            match ev {
                UiEvent::SliderChanged(_, level) => self.level = level,
                UiEvent::HoverChanged(..) => return,
                _ => {}
            }
            self.asked.push(ev);
        }

        fn message(&mut self, _msg: (), _cx: &mut crate::AppCx<'_>) {}

        fn shortcut(&mut self, _id: u16, _cx: &mut crate::AppCx<'_>) {}
    }

    fn fader(level: u8) -> Bench<Fader> {
        Bench::new(Fader {
            level,
            asked: Vec::new(),
        })
    }

    #[test]
    fn a_slider_follows_a_press_and_a_drag_past_its_ends_and_reports_no_click() {
        let mut bench = fader(30);
        bench.press_at(100.0, 16.0);
        bench.move_to(160.0, 16.0);
        // The same level again asks for nothing.
        bench.move_to(160.2, 16.0);
        bench.move_to(900.0, 300.0);
        bench.release_at(900.0, 300.0);
        // Released, the pointer moves nothing.
        bench.move_to(20.0, 16.0);
        bench.click(plate());
        // Another button let go does not end a drag.
        bench.press_at(20.0, 16.0);
        bench.input(celestina_wayland::InputEvent::PointerRelease {
            x: 20.0,
            y: 16.0,
            button: BTN_RIGHT,
            serial: 0,
        });
        bench.move_to(40.0, 16.0);
        bench.release_at(40.0, 16.0);
        let changed = |level| UiEvent::SliderChanged(plate(), level);
        assert_eq!(
            bench.app().asked,
            vec![
                changed(75),
                changed(120),
                changed(150),
                changed(75),
                changed(15),
                changed(30)
            ]
        );
    }

    #[test]
    fn a_focused_slider_steps_with_the_keys_and_stops_at_its_ends() {
        use super::testing::{XKB_KEY_END, XKB_KEY_HOME, XKB_KEY_LEFT, XKB_KEY_RIGHT};
        let mut bench = fader(149);
        bench.tab();
        for keysym in [
            XKB_KEY_RIGHT,
            XKB_KEY_RIGHT,
            XKB_KEY_HOME,
            XKB_KEY_LEFT,
            XKB_KEY_RIGHT,
            // Enter and Space are taken: a slider reports no activation.
            super::testing::XKB_KEY_RETURN,
            super::testing::XKB_KEY_SPACE,
            XKB_KEY_END,
        ] {
            bench.key(keysym);
        }
        let changed = |level| UiEvent::SliderChanged(plate(), level);
        assert_eq!(
            bench.app().asked,
            vec![changed(150), changed(0), changed(1), changed(150)]
        );
    }

    #[test]
    fn a_pose_shows_the_state_without_the_pointer_and_without_a_travel() {
        let bench = Bench::new(stage(Some(Pose::Pressed)));
        assert_eq!(ink(&bench), Ink::mixed(ROLES.hover, ROLES.pressed, 1.0));
        assert!(!bench.is_animating());
    }

    #[test]
    fn reduced_motion_changes_the_ink_at_once() {
        let mut bench = Bench::reduced(stage(None));
        bench.hover(plate());
        assert_eq!(ink(&bench), Ink::mixed(ROLES.rest, ROLES.hover, 1.0));
        assert!(!bench.is_animating());
    }
}
