//! The QR code control: a code's modules on a light plate, drawn as one
//! filled rectangle per run of dark modules in a row.
#![forbid(unsafe_code)]

use celestina_paint::{Rect, Role};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};

/// The empty border around the modules, in modules: the quiet zone scanners
/// need (the QR specification asks for four).
const QUIET_MODULES: usize = 4;
/// The plate's corner radius, logical px. Token candidate: none names it.
const PLATE_RADIUS: f32 = 8.0;

/// The code of `modules` (row-major, `side` per row, `true` is dark) on a
/// light plate `px` logical px square; `modules` shorter than `side * side`
/// leaves the rest light. The plate takes the brightest text ink, the dark
/// modules the canvas.
pub fn qr(key: Key, modules: &[bool], side: usize, px: f32) -> View {
    let cell = px / (side + 2 * QUIET_MODULES).max(1) as f32;
    let mut parts = vec![DrawPart {
        shape: DrawShape::Fill {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: px,
                h: px,
            },
            radius: PLATE_RADIUS,
        },
        ink: Ink::of(Role::TextHi),
    }];
    for (y, row) in modules.chunks(side.max(1)).take(side).enumerate() {
        let mut x = 0;
        while x < row.len() {
            if !row[x] {
                x += 1;
                continue;
            }
            let start = x;
            while x < row.len() && row[x] {
                x += 1;
            }
            parts.push(DrawPart {
                shape: DrawShape::Fill {
                    rect: Rect {
                        x: (QUIET_MODULES + start) as f32 * cell,
                        y: (QUIET_MODULES + y) as f32 * cell,
                        w: (x - start) as f32 * cell,
                        h: cell,
                    },
                    radius: 0.0,
                },
                ink: Ink::of(Role::Canvas),
            });
        }
    }
    view::draw(key, parts).size(px, px).radius(PLATE_RADIUS)
}

#[cfg(test)]
mod tests {
    use celestina_ui::ViewKind;

    use super::*;

    /// A 3 by 3 code: dark corners and centre.
    const MODULES: [bool; 9] = [true, false, true, false, true, false, true, false, true];

    fn parts_of(view: &View) -> Vec<DrawPart> {
        match &view.kind {
            ViewKind::Draw { parts, .. } => parts.clone(),
            _ => Vec::new(),
        }
    }

    fn fills(parts: &[DrawPart]) -> Vec<(f32, f32, f32, Role)> {
        parts
            .iter()
            .skip(1)
            .filter_map(|part| match &part.shape {
                DrawShape::Fill { rect, .. } => Some((rect.x, rect.y, rect.w, part.ink.role)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_qr_has_the_modules_given() {
        let parts = parts_of(&qr(Key::named("code"), &MODULES, 3, 110.0));
        let dark = fills(&parts);
        assert_eq!(dark.len(), MODULES.iter().filter(|m| **m).count());
        assert!(dark
            .iter()
            .all(|(_, _, w, role)| *w > 0.0 && *role == Role::Canvas));
        // 3 modules and a 4-module quiet zone each side: 11 cells of 10 px.
        assert_eq!((dark[0].0, dark[0].1), (40.0, 40.0));
        assert_eq!(dark[1].0, 60.0);
        assert_eq!(parts[0].ink.role, Role::TextHi);
    }

    #[test]
    fn a_run_of_dark_modules_is_one_rectangle() {
        let view = qr(Key::named("code"), &[true, true, true, false], 2, 80.0);
        // The plate, the row of two, and the second row's first module.
        assert_eq!(parts_of(&view).len(), 3);
    }
}
