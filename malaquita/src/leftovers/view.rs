//! The rows of a leftover list: the checkbox, the folder, why it is there, its chip and size.

use celestina_app::{controls::check_capsule, ViewCx};
use celestina_app_pieces::{chip, Tone};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::control;
use celestina_ui::{view, Align, Justify, Key, Track, View};
use malaquita_core::leftovers::{shown, Chip};

use crate::{
    copy::leftovers as words,
    widgets::{id_of, plate, style},
};

use super::Listed;

fn tone(chip: Chip) -> Tone {
    match chip {
        Chip::Observed | Chip::Home | Chip::Sandbox => Tone::Info,
        Chip::ByName => Tone::Plain,
        Chip::Doubtful | Chip::Shared | Chip::Documents => Tone::Warn,
    }
}

/// A card of rows. `check` keys the checkbox of row `index`; `None` lists without checkboxes.
pub fn rows_card(
    key: Key,
    rows: &[Listed],
    home: &std::path::Path,
    check: Option<&dyn Fn(usize) -> Key>,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let inner = width - 2.0 * theme.metrics.plate_padding;
    let size_style = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        true,
        Role::TextLo,
    );
    // One grid, so the chips and the sizes line up across rows.
    let mut columns = vec![Track::Share(1.0), Track::Auto, Track::Auto];
    if check.is_some() {
        columns.insert(0, Track::Auto);
    }
    let mut grid = view::grid(Key::named("malaquita-leftover-grid"))
        .width(inner)
        .padding_xy(theme.spacing.sm, 0.0)
        .columns(&columns);
    grid.style.gap.width = taffy::LengthPercentage::length(theme.spacing.md);
    let title = style(
        theme.type_scale.row_title,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let detail = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    for (at, row) in rows.iter().enumerate() {
        let found = &row.found;
        let path = shown(home, &found.path);
        let seed = id_of(&format!("leftover{at}{path}"));
        let evidence = &found.evidence;
        let selectable = evidence.selectable();
        let cell = |part: &'static str| {
            let mut cell = view::row(Key::indexed(part, seed))
                .padding_xy(0.0, control::TWO_LINE_ROW_PADDING)
                .align(Align::Center);
            cell.style.min_size.height =
                taffy::LengthPercentageAuto::length(theme.metrics.large_row);
            cell
        };
        if let Some(check) = check {
            grid = grid.child(
                cell("malaquita-leftover-lead").child(
                    check_capsule(check(at), selectable && row.marked, selectable, cx)
                        .label(path.clone()),
                ),
            );
        }
        let size = found
            .bytes
            .map_or_else(|| crate::copy::card::UNKNOWN.to_owned(), words::size);
        let text = view::col(Key::indexed("malaquita-leftover-words", seed))
            .grow()
            .min_width(0.0)
            .child(view::text(Key::indexed("malaquita-leftover-path", seed), &path, title).elide())
            .child(
                view::text(
                    Key::indexed("malaquita-leftover-reason", seed),
                    &words::reason(evidence),
                    detail,
                )
                .wrap(),
            );
        grid = grid
            .child(cell("malaquita-leftover").min_width(0.0).child(text))
            .child(cell("malaquita-leftover-mark").child(chip(
                Key::indexed("malaquita-leftover-chip", seed),
                words::chip(evidence.chip()),
                tone(evidence.chip()),
                cx,
            )))
            .child(
                cell("malaquita-leftover-end").justify(Justify::End).child(
                    view::text(
                        Key::indexed("malaquita-leftover-size", seed),
                        &size,
                        size_style,
                    )
                    .shrink(0.0),
                ),
            );
    }
    let lines = vec![grid];
    plate(key, lines, width, cx)
}
