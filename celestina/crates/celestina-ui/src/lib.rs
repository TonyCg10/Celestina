//! The UI tree of the shell: nodes laid out by taffy, keyed reconciliation,
//! `Animated` values on the One UI curve, hit-test and focus, as the design
//! specifies in §5.4
//! (`docs/superpowers/specs/2026-10-14-celestina-rust-shell-design.md`).
//!
//! A product describes its surface as a [`View`] of keyed nodes, a pure
//! function of its state, and hands it to [`Tree::apply`] every time the
//! state changes. The tree matches the new view against the nodes it holds
//! by key, so a node whose key survives keeps its hover, press, focus and
//! running animations; inserted nodes fade in, removed ones fade out, moved
//! ones slide from where they were. [`Interaction`] turns pointer and key
//! events into [`UiEvent`]s naming keys. The text field (`Field`) comes with
//! CEL-1-E, the slider ([`Slider`]) with CEL-2-C; [`Secret`] and [`SecretField`]
//! are the password buffer and the field that fills it, for the polkit prompt and
//! the lock screen (CEL-2-I). Waves and the title marquee move on their own
//! clock ([`Clock`]) and ask for a slow frame of their own
//! ([`Tree::ambient_wait`]).
#![forbid(unsafe_code)]

mod ambient;
mod anim;
mod editor;
mod editor_input;
mod editor_paint;
mod ellipsis;
mod field;
mod highlight;
mod input;
mod key;
mod layout;
mod outside;
mod own_surface;
mod paint;
mod pieces;
mod pointer;
mod reconcile;
mod scroll;
pub mod scrolling;
mod secret;
pub mod slider;
#[cfg(test)]
mod testing;
mod tree;
pub mod view;

pub use ambient::{Clock, AMBIENT_FRAME};
pub use anim::{Animated, Reduced};
use celestina_paint::curve;
pub use celestina_paint::MotionMs;
/// The cursor a [`PointerSpec`] asks for, re-exported so a product needs no
/// Wayland dependency to build one.
pub use celestina_wayland::CursorShape;
pub use curve::{
    CubicBezier, Easing, Motion, EXIT, LINEAR, ONE_UI, SINE_IN_OUT_80, SINE_IN_OUT_90,
};
pub use editor::{
    EditChange, EditorId, EditorStyle, Mark, MarkKind, Pos, TextEditor, VisibleRow, GUTTER_PAD,
};
pub use ellipsis::{fit_end, fit_middle, ELLIPSIS};
pub use field::{EditOp, Field, FieldId, MAX_CHARS};
pub use highlight::{focus_ring, Highlight, Plate, FOCUS_WIDTH};
pub use input::{Interaction, KeyMods, ListKey, UiEvent, BTN_LEFT};
pub use key::Key;
pub use outside::OutsideClick;
pub use own_surface::OwnSurface;
pub use paint::blur_reach;
pub use pieces::{PieceOut, BUBBLE_NAME, BUBBLE_WRAP};
pub use pointer::{
    ButtonMask, ClickPair, PointerButton, PointerEvent, PointerPhase, PointerSpec, DOUBLE_CLICK,
    DOUBLE_CLICK_SLOP,
};
pub use reconcile::{SWAP_BLUR, SWAP_IN, SWAP_SHARPEN};
pub use scroll::{Glide, Scroll, Velocity, GLIDE_MS};
pub use secret::{
    is_paste_chord, Secret, SecretField, SecretFieldState, SecretKey, SecretRefused,
    MAX_SECRET_BYTES, MAX_SECRET_DOTS,
};
pub use slider::Slider;
pub use tree::{Held, HeldPlate, NodeId, Tree, TreeError};
pub use view::{
    Align, DrawPart, DrawShape, Ink, Justify, LabelText, ShadeAxis, TextFit, Tile, Track, View,
    ViewKind, WaveShape,
};
