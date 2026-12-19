//! The file icon as a view: [`parts`] drawn in their own colours, a folder's emblem over them.

use celestina_paint::{Color, Role};
use celestina_tokens::generated::{icon, Rgba};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};

use super::{parts, Fill, Glyph, IconPart};

fn colour(c: Rgba) -> Color {
    Color(c.r, c.g, c.b, c.a)
}

fn draw_part(piece: IconPart, even_odd: bool) -> DrawPart {
    match piece.fill {
        Fill::Flat(c) if even_odd => DrawPart {
            shape: DrawShape::EvenOdd { path: piece.path },
            ink: Ink::literal(colour(c)),
        },
        Fill::Flat(c) => DrawPart {
            shape: DrawShape::Area { path: piece.path },
            ink: Ink::literal(colour(c)),
        },
        Fill::Vertical {
            top,
            bottom,
            y0,
            y1,
        } => DrawPart {
            shape: DrawShape::Gradient {
                path: piece.path,
                y0,
                y1,
                bottom: Ink::literal(colour(bottom)),
                even_odd,
            },
            ink: Ink::literal(colour(top)),
        },
    }
}

/// The emblem's tint: icons take a theme role, not a colour, so the light
/// ink (the sheet's) becomes the media ink and the dark one the media scrim.
fn emblem_role(ink: Rgba) -> Role {
    if ink == icon::SHEET {
        Role::MediaScrimInk
    } else {
        Role::MediaScrim
    }
}

/// The icon of `glyph`, `size` px square: folder tile with its gradient
/// pocket, or a file shape filled even-odd. It paints only; the caller makes
/// it interactive if it needs to be.
pub fn file_icon(key: Key, glyph: &Glyph, size: f32) -> View {
    let (pieces, emblem) = parts(glyph, size);
    let even_odd = matches!(glyph, Glyph::File { .. });
    let draw = pieces
        .into_iter()
        .map(|piece| draw_part(piece, even_odd))
        .collect();
    let mut node = view::draw(key, draw).size(size, size);
    if let Some((name, square, ink)) = emblem {
        node = node.child(
            view::icon(Key::named(&format!("{key:?}/emblem")), name, square.w)
                .tint(emblem_role(ink))
                .absolute(square.x, square.y),
        );
    }
    node
}
