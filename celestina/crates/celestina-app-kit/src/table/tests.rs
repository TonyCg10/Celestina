//! Tests of the table's column widths, title row and cut cell.

use super::*;
use celestina_paint::Theme;

const fn column(id: u64, width: Width) -> Column {
    Column {
        id,
        title: "T",
        width,
        align: Align::Start,
        sortable: true,
    }
}

fn three() -> [Column; 3] {
    [
        column(0, Width::Flex(160.0)),
        column(1, Width::Fixed(90.0)),
        column(2, Width::Fixed(110.0)),
    ]
}

#[test]
fn the_flexible_column_takes_what_the_fixed_ones_leave() {
    assert_eq!(widths(&three(), 960.0), vec![760.0, 90.0, 110.0]);
    assert_eq!(widths(&three(), 640.0), vec![440.0, 90.0, 110.0]);
}

#[test]
fn a_flexible_column_never_goes_under_its_floor() {
    assert_eq!(widths(&three(), 300.0), vec![160.0, 90.0, 110.0]);
}

#[test]
fn flexible_columns_share_the_rest() {
    let columns = [
        column(0, Width::Flex(100.0)),
        column(1, Width::Flex(100.0)),
        column(2, Width::Fixed(100.0)),
    ];
    assert_eq!(widths(&columns, 500.0), vec![200.0, 200.0, 100.0]);
}

#[test]
fn a_click_on_the_sorted_column_turns_it_round_and_on_another_starts_it() {
    let first = Sort::toggled(None, 2, true);
    assert_eq!(
        first,
        Sort {
            column: 2,
            ascending: true
        }
    );
    let turned = Sort::toggled(Some(first), 2, true);
    assert!(!turned.ascending);
    let other = Sort::toggled(Some(turned), 1, false);
    assert_eq!(
        other,
        Sort {
            column: 1,
            ascending: false
        }
    );
}

#[test]
fn the_head_has_a_button_per_sortable_column_and_the_arrow_on_the_sorted_one() {
    let theme = Theme::dark();
    let keys = HeadKeys {
        row: Key::named("head-row"),
        header: "head",
        cell: "head-cell",
    };
    let mut columns = three();
    columns[2].sortable = false;
    let sort = Some(Sort {
        column: 1,
        ascending: false,
    });
    let row = head(keys, &columns, &widths(&columns, 400.0), sort, 28.0, &theme);
    assert_eq!(row.children.len(), 3);
    assert!(row.children[0].interactive && row.children[0].focusable);
    assert!(row.children[1].interactive);
    assert!(!row.children[2].interactive && !row.children[2].focusable);
    // The arrow is shown on the sorted column only.
    let arrow = |at: usize| {
        row.children[at]
            .children
            .iter()
            .find(|c| c.key == Key::indexed("head-cell", 1_000_000 + at as u64))
    };
    assert_eq!(arrow(0).map(|a| a.opacity), Some(0.0));
    assert_eq!(arrow(1).map(|a| a.opacity), Some(1.0));
    assert!(
        arrow(2).is_none(),
        "a column that does not sort has no arrow"
    );
}

#[test]
fn a_cell_is_cut_to_its_width() {
    let style = TextStyle {
        size: 13.0,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    let long = "x".repeat(200);
    let cell = cell(
        &Theme::dark(),
        Key::named("c"),
        Key::named("t"),
        &long,
        100.0,
        28.0,
        Align::End,
        style,
    );
    let text = cell.children.first().expect("the text");
    assert!(matches!(
        &text.kind,
        celestina_ui::ViewKind::Text {
            fit: celestina_ui::TextFit::End,
            ..
        }
    ));
}
