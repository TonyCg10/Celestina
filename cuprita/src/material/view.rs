//! The Material page as the approved preview (§0e, option A) draws it: seven cards, each with
//! its reset button, and a reset-all button at the foot.

use celestina_app::{
    controls::{
        button_with_icon, card, check_capsule, icon_button, section as section_of, segmented,
        slider, ButtonKind, Label, SliderSpec,
    },
    Key, View, ViewCx,
};
use celestina_paint::{Color, Role};
use celestina_settings::material::{range, Material};
use celestina_tokens::generated::{border, control, spacing};
use celestina_ui::{view, DrawPart, DrawShape, Ink};
use taffy::{AlignItems, Dimension, JustifyContent, LengthPercentageAuto};

use super::{
    blur_key, danger_key, knee_key, link_key, nearest_blur_step, reset_all_key, reset_key,
    retry_key, swatch_key, swatches, target_key, weight_key, Group, Knob, Page, Target,
};
use crate::{
    cards::{failure_card, line, plain_row, section, text_style, title_style},
    copy,
};

/// The share of a slider row its name takes. Token candidate: none names it.
const TITLE_SHARE: f32 = 0.34;
/// The room the value takes, right-aligned. Token candidate: none names it.
const VALUE_WIDTH: f32 = 56.0;
/// An accent swatch's side and the ring of the chosen one.
const SWATCH_SIDE: f32 = 22.0;
const SWATCH_RING: f32 = 2.0;

fn key_of(prefix: &'static str, group: Group, at: u64) -> Key {
    Key::indexed(prefix, group.index() * 100 + at)
}

fn row_title(key: Key, text: &str, cx: &ViewCx<'_>) -> View {
    let mut node = view::text(key, text, title_style(cx));
    node.style.size.width = Dimension::percent(TITLE_SHARE);
    node.style.flex_shrink = 0.0;
    node
}

fn grown_title(key: Key, text: &str, cx: &ViewCx<'_>) -> View {
    view::text(key, text, title_style(cx)).grow()
}

fn value_box(key: Key, text: &str, cx: &ViewCx<'_>) -> View {
    let mut node = view::row(key).width(VALUE_WIDTH);
    node.style.justify_content = JustifyContent::FLEX_END;
    node.style.flex_shrink = 0.0;
    node.child(view::text(
        Key::indexed("cuprita-material-value-text", hash(key)),
        text,
        text_style(cx.theme.type_scale.row_secondary, Role::TextLo, true),
    ))
}

fn hash(key: Key) -> u64 {
    crate::cards::hash_of(key)
}

fn slider_row(
    group: Group,
    knob: Knob,
    material: &Material,
    target: Target,
    separated: bool,
    cx: &ViewCx<'_>,
) -> View {
    let value = knob.get(material, target);
    let spec = SliderSpec {
        level: knob.level_of(value),
        max: knob.levels(),
        mark: None,
        glyph: None,
        muted: None,
    };
    let at = Knob::ALL.iter().position(|k| *k == knob).unwrap_or(0) as u64;
    plain_row(
        key_of("cuprita-material-row", group, at),
        separated,
        vec![
            row_title(
                key_of("cuprita-material-title", group, at),
                copy::knob_title(knob),
                cx,
            ),
            slider(knob.key(), &spec, true, cx),
            value_box(
                key_of("cuprita-material-value", group, at),
                &copy::knob_value(knob.unit(), value),
                cx,
            ),
        ],
        cx,
    )
}

fn switch_row(
    group: Group,
    at: u64,
    title: &str,
    control: View,
    separated: bool,
    cx: &ViewCx<'_>,
) -> View {
    plain_row(
        key_of("cuprita-material-row", group, 50 + at),
        separated,
        vec![
            grown_title(key_of("cuprita-material-title", group, 50 + at), title, cx),
            control,
        ],
        cx,
    )
}

fn knobs(
    group: Group,
    list: &[Knob],
    material: &Material,
    target: Target,
    first: bool,
    cx: &ViewCx<'_>,
) -> Vec<View> {
    list.iter()
        .enumerate()
        .map(|(index, knob)| slider_row(group, *knob, material, target, !first || index > 0, cx))
        .collect()
}

fn swatch(index: usize, rgb: [u8; 3], chosen: bool) -> View {
    let radius = SWATCH_SIDE / 2.0;
    let mut parts = vec![DrawPart {
        shape: DrawShape::Plate { radius },
        ink: Ink::literal(Color(rgb[0], rgb[1], rgb[2], 1.0)),
    }];
    if chosen {
        parts.push(DrawPart {
            shape: DrawShape::Rim {
                radius,
                width: SWATCH_RING,
            },
            ink: Ink::of(Role::TextHi),
        });
    }
    view::draw(swatch_key(index), parts)
        .size(SWATCH_SIDE, SWATCH_SIDE)
        .radius(radius)
        .ring_outside(border::FOCUS)
        .interactive()
        .focusable()
}

fn note(group: Group, text: &str, cx: &ViewCx<'_>) -> View {
    view::text(
        key_of("cuprita-material-note", group, 0),
        text,
        text_style(cx.theme.type_scale.row_secondary, Role::TextLo, false),
    )
    .padding_xy(spacing::SM, spacing::XS)
}

fn rows(
    group: Group,
    material: &Material,
    target: Target,
    linked: bool,
    cx: &ViewCx<'_>,
) -> Vec<View> {
    match group {
        Group::Glass => {
            let liquid = target.read(material);
            let step = nearest_blur_step(liquid.passes, liquid.offset);
            let mut rows = vec![switch_row(
                group,
                0,
                copy::BLUR,
                segmented(blur_key(), &copy::BLUR_OPTIONS, step, cx),
                false,
                cx,
            )];
            rows.extend(knobs(
                group,
                &[Knob::Saturation, Knob::Brightness, Knob::Rim],
                material,
                target,
                false,
                cx,
            ));
            rows
        }
        Group::Refraction => knobs(
            group,
            &[Knob::Reach, Knob::Band, Knob::Thin],
            material,
            target,
            true,
            cx,
        ),
        Group::Contrast => {
            let mut rows = vec![switch_row(
                group,
                0,
                copy::KNEE,
                check_capsule(
                    knee_key(),
                    target.read(material).contrast.knee_enabled,
                    true,
                    cx,
                ),
                false,
                cx,
            )];
            rows.extend(knobs(
                group,
                &[Knob::KneeStart, Knob::KneeCeiling],
                material,
                target,
                false,
                cx,
            ));
            rows
        }
        Group::Plates => knobs(
            group,
            &[
                Knob::PlateBlur,
                Knob::PlateSaturation,
                Knob::PlateBrightness,
                Knob::PlateRadius,
            ],
            material,
            target,
            true,
            cx,
        ),
        Group::Text => {
            let current = range::WEIGHTS
                .iter()
                .position(|w| *w == material.text.weight)
                .unwrap_or(1);
            let mut rows = vec![switch_row(
                group,
                0,
                copy::WEIGHT,
                segmented(weight_key(), &copy::WEIGHT_OPTIONS, current, cx),
                false,
                cx,
            )];
            rows.extend(knobs(group, &[Knob::Ink], material, target, false, cx));
            rows
        }
        Group::Shapes => {
            let mut rows = knobs(
                group,
                &[
                    Knob::WindowRadius,
                    Knob::Inset,
                    Knob::PlatePadding,
                    Knob::RowRadius,
                ],
                material,
                target,
                true,
                cx,
            );
            let (glyph, name) = if linked {
                ("link", copy::labels::RADII_LINKED)
            } else {
                ("unlink", copy::labels::RADII_FREE)
            };
            rows.push(switch_row(
                group,
                1,
                name,
                icon_button(link_key(), glyph, Label::new(name), true, cx),
                true,
                cx,
            ));
            rows
        }
        Group::Colors => {
            let chosen = material.colors.accent;
            let mut chips =
                view::row(key_of("cuprita-material-swatches", group, 0)).gap(spacing::SM);
            chips.style.align_items = AlignItems::CENTER;
            for (index, rgb) in swatches().into_iter().enumerate() {
                chips = chips.child(swatch(index, rgb, rgb == chosen));
            }
            let mut rows = vec![switch_row(group, 0, copy::ACCENT, chips, false, cx)];
            rows.extend(knobs(
                group,
                &[Knob::Selected, Knob::Hover],
                material,
                target,
                false,
                cx,
            ));
            rows.push(switch_row(
                group,
                2,
                copy::DANGER_GLYPH,
                check_capsule(danger_key(), material.colors.danger_glyph_only, true, cx),
                true,
                cx,
            ));
            rows
        }
    }
}

/// A card with its title over it, its note and a row that resets it at its foot.
fn group_card(
    group: Group,
    material: &Material,
    target: Target,
    linked: bool,
    cx: &ViewCx<'_>,
) -> View {
    let mut body = rows(group, material, target, linked, cx);
    if let Some(text) = copy::group_note(group) {
        body.push(note(group, text, cx));
    }
    body.push(plain_row(
        key_of("cuprita-material-reset-row", group, 0),
        true,
        vec![
            grown_title(
                key_of("cuprita-material-reset-title", group, 0),
                copy::labels::RESET,
                cx,
            ),
            icon_button(
                reset_key(group),
                "rotate-ccw",
                Label::new(copy::labels::RESET),
                true,
                cx,
            ),
        ],
        cx,
    ));
    section_of(
        key_of("cuprita-material-group", group, 0),
        copy::group_title(group),
        card(key_of("cuprita-material-card", group, 0), body, cx),
        cx,
    )
}

/// The first card: whose liquid the glass, refraction and contrast cards edit.
fn liquid_card(target: Target, cx: &ViewCx<'_>) -> View {
    let chosen = Target::ALL.iter().position(|t| *t == target).unwrap_or(0);
    let body = vec![
        plain_row(
            Key::named("cuprita-material-row-target"),
            false,
            vec![
                grown_title(
                    Key::named("cuprita-material-title-target"),
                    copy::LIQUID_TARGET,
                    cx,
                ),
                segmented(target_key(), &copy::TARGET_OPTIONS, chosen, cx),
            ],
            cx,
        ),
        view::text(
            Key::named("cuprita-material-note-target"),
            copy::LIQUID_NOTE,
            text_style(cx.theme.type_scale.row_secondary, Role::TextLo, false),
        )
        .padding_xy(spacing::SM, spacing::XS),
    ];
    section_of(
        Key::named("cuprita-material-group-target"),
        copy::LIQUID_TITLE,
        card(Key::named("cuprita-material-card-target"), body, cx),
        cx,
    )
}

fn foot(cx: &ViewCx<'_>) -> View {
    let mut node = view::row(Key::named("cuprita-material-foot"));
    node.style.justify_content = JustifyContent::FLEX_END;
    // Under the first column, on the page's left line.
    node.style.size.width =
        Dimension::length(crate::cards::content_width(cx.size.0).min(control::CONTENT_COLUMN_MAX));
    node.style.margin.left = LengthPercentageAuto::length(spacing::LG);
    node.style.margin.top = LengthPercentageAuto::length(control::SECTION_GAP);
    node.child(button_with_icon(
        reset_all_key(),
        "rotate-ccw",
        copy::RESET_ALL,
        ButtonKind::Normal,
        true,
        cx,
    ))
}

/// The whole page for `page`.
pub fn page(page: &Page, cx: &ViewCx<'_>) -> View {
    if let Some(failure) = page.state.error() {
        let (title, detail) = copy::material_page_failure(failure);
        return crate::cards::page(
            vec![failure_card(
                title,
                detail,
                copy::section_title(crate::section::Section::Material),
                (retry_key(), copy::RETRY),
                cx,
            )],
            cx,
        );
    }
    let Some(material) = page.state.material() else {
        return crate::cards::page(
            vec![section(
                0,
                copy::section_title(crate::section::Section::Material),
                vec![line(
                    Key::named("cuprita-material-loading"),
                    true,
                    copy::READING_MATERIAL,
                    cx,
                )],
                cx,
            )],
            cx,
        );
    };
    let mut sections = vec![liquid_card(page.target, cx)];
    for group in Group::ALL {
        sections.push(group_card(group, &material, page.target, page.linked, cx));
    }
    view::col(Key::named("cuprita-material"))
        .child(crate::cards::page(sections, cx))
        .child(foot(cx))
}
