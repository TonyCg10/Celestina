//! The rows of a leftover list: the checkbox, the folder, why it is there, its chip and size.

use celestina_app::{controls::check_capsule, ViewCx};
use celestina_app_pieces::{chip, row as list_row, Cut, Lead, RowSpec, Tone};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, View};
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
    let lines = rows
        .iter()
        .enumerate()
        .map(|(at, row)| {
            let found = &row.found;
            let path = shown(home, &found.path);
            let seed = id_of(&format!("leftover{at}{path}"));
            let evidence = &found.evidence;
            let selectable = evidence.selectable();
            let lead = match check {
                Some(check) => Lead::View(
                    check_capsule(check(at), selectable && row.marked, selectable, cx)
                        .label(path.clone()),
                ),
                None => Lead::None,
            };
            let reason = words::reason(evidence);
            let size = found
                .bytes
                .map_or_else(|| crate::copy::card::UNKNOWN.to_owned(), words::size);
            let spec = RowSpec {
                lead,
                title: &path,
                detail: Some(&reason),
                detail_cut: Cut::Wrap,
                selected: false,
                enabled: true,
                trailing: vec![
                    chip(
                        Key::indexed("malaquita-leftover-chip", seed),
                        words::chip(evidence.chip()),
                        tone(evidence.chip()),
                        cx,
                    ),
                    view::text(
                        Key::indexed("malaquita-leftover-size", seed),
                        &size,
                        size_style,
                    )
                    .shrink(0.0),
                ],
            };
            let mut line =
                list_row(Key::indexed("malaquita-leftover", seed), spec, cx).width(inner);
            // Only its checkbox takes input.
            line.interactive = false;
            line.focusable = false;
            line
        })
        .collect();
    plate(key, lines, width, cx)
}
