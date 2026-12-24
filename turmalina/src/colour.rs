//! The colour dialog (the 360 modal): a hue slider and a hex field for the
//! gamepad's light.

use celestina_app::{
    controls::{slider, text_field, SliderSpec},
    modal::{sized, DialogSize},
    ViewCx,
};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, FieldId, Key, View};
use turmalina_core::Rgb;

use crate::{copy, dialogs, look};

/// The hex field of the dialog.
pub const HEX_FIELD: FieldId = FieldId(0x7475_0002);

/// The hue slider runs 0 to this; a step is `360 / 256` degrees.
const HUE_STEPS: u8 = u8::MAX;
const DEGREES: f32 = 360.0;

pub fn hex_key() -> Key {
    Key::named("turmalina-colour-hex")
}

pub fn hue_key() -> Key {
    Key::named("turmalina-colour-hue")
}

/// The colour `text` spells: `#rrggbb` or `rrggbb`, nothing around it.
pub fn parse_hex(text: &str) -> Option<Rgb> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    Some(Rgb {
        r: channel(0)?,
        g: channel(2)?,
        b: channel(4)?,
    })
}

/// `rgb` as the field shows it.
pub fn hex_text(rgb: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb.r, rgb.g, rgb.b)
}

/// The fully saturated colour at hue step `level`.
pub fn hue_rgb(level: u8) -> Rgb {
    let hue = f32::from(level) * DEGREES / (f32::from(HUE_STEPS) + 1.0);
    let sector = hue / 60.0;
    let rise = 1.0 - (sector % 2.0 - 1.0).abs();
    let (r, g, b) = match sector as u8 {
        0 => (1.0, rise, 0.0),
        1 => (rise, 1.0, 0.0),
        2 => (0.0, 1.0, rise),
        3 => (0.0, rise, 1.0),
        4 => (rise, 0.0, 1.0),
        _ => (1.0, 0.0, rise),
    };
    let byte = |unit: f32| (unit * 255.0).round() as u8;
    Rgb {
        r: byte(r),
        g: byte(g),
        b: byte(b),
    }
}

/// The hue step nearest to `rgb`'s hue; grey sits at the first.
pub fn rgb_hue(rgb: Rgb) -> u8 {
    let (r, g, b) = (f32::from(rgb.r), f32::from(rgb.g), f32::from(rgb.b));
    let top = r.max(g).max(b);
    let spread = top - r.min(g).min(b);
    if spread <= 0.0 {
        return 0;
    }
    let degrees = if top == r {
        ((g - b) / spread).rem_euclid(6.0)
    } else if top == g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    } * 60.0;
    let step = (degrees * (f32::from(HUE_STEPS) + 1.0) / DEGREES).round();
    step.clamp(0.0, f32::from(HUE_STEPS)) as u8
}

/// What the dialog holds: the last colour that parsed, the text as typed
/// and the slider's step (kept, so the slider does not jump by the rounding
/// of the colour it made).
#[derive(Clone, Debug, PartialEq)]
pub struct ColourDialog {
    pub rgb: Rgb,
    pub text: String,
    pub hue: u8,
}

impl ColourDialog {
    pub fn new(rgb: Rgb) -> ColourDialog {
        ColourDialog {
            rgb,
            text: hex_text(rgb),
            hue: rgb_hue(rgb),
        }
    }

    /// The field's text changed; true when it spells a colour, which then
    /// replaces the last one.
    pub fn typed(&mut self, text: &str) -> bool {
        text.clone_into(&mut self.text);
        match parse_hex(text) {
            Some(rgb) => {
                self.rgb = rgb;
                self.hue = rgb_hue(rgb);
                true
            }
            None => false,
        }
    }

    /// The slider moved to hue step `level`; the field's text follows.
    pub fn slid(&mut self, level: u8) {
        self.hue = level;
        self.rgb = hue_rgb(level);
        self.text = hex_text(self.rgb);
    }

    /// What "Aceptar" keeps; `None` while the text is not a colour.
    pub fn colour(&self) -> Option<Rgb> {
        parse_hex(&self.text)
    }
}

/// The dialog: the colour, its hue slider, its hex field and the buttons.
pub fn view(dialog: &ColourDialog, cx: &ViewCx<'_>) -> View {
    let spec = SliderSpec {
        level: dialog.hue,
        max: HUE_STEPS,
        mark: None,
        glyph: None,
        muted: None,
    };
    let mut track = view::row(Key::named("turmalina-colour-track")).grow();
    track = track.child(slider(hue_key(), &spec, true, cx));
    let hue = look::middle(
        view::row(Key::named("turmalina-colour-hue-row"))
            .gap(spacing::MD)
            .child(look::swatch(
                Key::named("turmalina-colour-swatch"),
                dialog.rgb,
                false,
            ))
            .child(track),
    );
    let error =
        (dialog.colour().is_none() && !dialog.text.is_empty()).then_some(copy::COLOUR_HEX_BAD);
    let body = view::col(Key::named("turmalina-colour-body"))
        .gap(spacing::MD)
        .child(dialogs::heading(copy::COLOUR_TITLE, cx))
        .child(hue)
        .child(text_field(
            hex_key(),
            HEX_FIELD,
            copy::COLOUR_HEX_PLACEHOLDER,
            error,
            true,
            cx,
        ))
        .child(dialogs::buttons(dialog.colour().is_some(), cx));
    sized(DialogSize::Base, body)
}
