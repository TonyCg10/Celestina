//! Tests of the menu rows: focus rules, hints, swatches, submenu geometry.
use celestina_paint::{Rect, Role, Theme};
use celestina_ui::{Ink, ViewKind};

use super::*;

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn build(items: &[MenuItem]) -> View {
    menu_view(items, &Theme::dark(), &mut |_, _| {
        Ink::of(Role::SurfaceHover)
    })
}

#[test]
fn the_menu_is_the_liquid_with_no_fill_of_its_own() {
    let theme = Theme::dark();
    let tree = build(&[named("a")]);
    match tree.kind {
        ViewKind::Box {
            fill,
            stroke,
            haze,
            radius,
            ..
        } => {
            assert_eq!((fill, stroke, haze), (None, None, true));
            assert_eq!(radius, theme.radius_lg);
        }
        other => panic!("not a box: {other:?}"),
    }
}

fn named(label: &str) -> MenuItem {
    MenuItem {
        label: label.to_owned(),
        ..MenuItem::default()
    }
}

#[test]
fn separators_and_sections_take_no_focus() {
    let items = [
        named("a"),
        MenuItem::separator(),
        MenuItem::section("Group"),
        named("b"),
    ];
    assert!(!items[1].selectable() && !items[2].selectable());
    assert!(items[0].selectable());
    let tree = build(&items);
    for index in [1, 2] {
        let row = find(&tree, item_key(index)).expect("row");
        assert!(!row.focusable && !row.interactive, "row {index}");
    }
    let row = find(&tree, item_key(0)).expect("row");
    assert!(row.focusable && row.interactive);
    assert_eq!(
        menu_size(&items, &Theme::dark()).1,
        36.0 * 2.0 + 9.0 + 26.0 + 16.0
    );
}

#[test]
fn key_hints_end_the_row() {
    let mut item = named("Pegar");
    item.key = Some("Ctrl+V".to_owned());
    let tree = build(&[item]);
    let row = find(&tree, item_key(0)).expect("row");
    assert_eq!(
        row.children.last().map(|c| c.key),
        Some(hint_key(item_key(0)))
    );
    let hint = find(&tree, hint_key(item_key(0))).expect("hint");
    match &hint.kind {
        ViewKind::Text { text, style, .. } => {
            assert_eq!(text, "Ctrl+V");
            assert_eq!(style.role, Role::TextLo);
        }
        other => panic!("not text: {other:?}"),
    }
}

#[test]
fn swatch_draws_its_colour() {
    let mut item = named("Rojo");
    item.kind = MenuItemKind::Choice { current: true };
    item.swatch = Some(Rgba {
        r: 200,
        g: 30,
        b: 30,
        a: 1.0,
    });
    let tree = build(&[item]);
    let key = item_key(0);
    let swatch = find(&tree, swatch_key(key)).expect("swatch");
    assert_eq!(swatch.style.size.width.value(), control::MENU_SWATCH_SIZE);
    let ViewKind::Draw { parts, .. } = &swatch.kind else {
        panic!("swatch is not drawn: {:?}", swatch.kind);
    };
    assert_eq!(
        parts[0].ink.literal,
        Some(celestina_paint::Color(200, 30, 30, 1.0)),
        "the chip is its own colour"
    );
    assert!(
        find(&tree, check_key(key)).is_some(),
        "check on the current"
    );
}

#[test]
fn submenu_opens_beside_and_flips() {
    let parent = Rect {
        x: 100.0,
        y: 50.0,
        w: 232.0,
        h: 200.0,
    };
    let row = Rect {
        x: 106.0,
        y: 90.0,
        w: 220.0,
        h: 38.0,
    };
    let ((x, y), flipped) = submenu_origin(row, parent, 232.0, 800.0, &Theme::dark());
    assert!(!flipped);
    assert_eq!((x, y), (332.0, 82.0));
    let ((x, _), flipped) = submenu_origin(row, parent, 232.0, 500.0, &Theme::dark());
    assert!(flipped);
    assert_eq!(x, 100.0 - 232.0);
    let mut item = named("Color");
    item.submenu = vec![named("x")];
    let tree = build(&[item]);
    assert!(find(&tree, chevron_key(item_key(0))).is_some());
}

#[test]
fn old_item_lists_still_open() {
    let items = [named("a"), named("b")];
    assert_eq!(
        menu_size(&items, &Theme::dark()),
        (control::MENU_WIDTH, 2.0 * 36.0 + 16.0)
    );
    let tree = build(&items);
    let row = find(&tree, item_key(0)).expect("row");
    assert_eq!(row.children.len(), 1, "label only: no lead slot");
}

#[test]
fn a_menu_at_the_pointer_clears_it_by_the_small_spacing() {
    let placement = placement_at((120.0, 80.0), &Theme::dark());
    assert_eq!(placement.offset, (8, 8));
    assert_eq!((placement.anchor.x, placement.anchor.y), (120.0, 80.0));
    assert_eq!(placement.anchor_edge, AnchorEdge::TopLeft);
    assert_eq!(placement.gravity, Gravity::BottomRight);
}

#[test]
fn a_destructive_item_has_a_red_glyph_and_a_normal_label_unless_the_material_says_otherwise() {
    let mut item = named("Forget");
    item.kind = MenuItemKind::Destructive;
    item.icon = Some(MenuIcon::Semantic("trash"));
    let roles = |theme: &Theme| {
        let tree = menu_view(&[item.clone()], theme, &mut |_, _| {
            Ink::of(Role::SurfaceHover)
        });
        let row = item_key(0);
        let label = match &find(&tree, label_key(row)).expect("label").kind {
            ViewKind::Text { style, .. } => style.role,
            other => panic!("not text: {other:?}"),
        };
        let glyph = match &find(&tree, part(row, "icon")).expect("icon").kind {
            ViewKind::Icon { tint, .. } => *tint,
            other => panic!("not an icon: {other:?}"),
        };
        (label, glyph)
    };
    assert_eq!(roles(&Theme::dark()), (Role::TextHi, Some(Role::Danger)));
    let style = celestina_paint::MaterialStyle {
        danger_glyph_only: false,
        ..celestina_paint::MaterialStyle::default()
    };
    assert_eq!(
        roles(&Theme::with_material(&style)),
        (Role::Danger, Some(Role::Danger))
    );
}

#[test]
fn a_destructive_item_without_a_glyph_keeps_its_red_label() {
    let mut item = named("Forget");
    item.kind = MenuItemKind::Destructive;
    let tree = menu_view(&[item], &Theme::dark(), &mut |_, _| {
        Ink::of(Role::SurfaceHover)
    });
    let label = match &find(&tree, label_key(item_key(0))).expect("label").kind {
        ViewKind::Text { style, .. } => style.role,
        other => panic!("not text: {other:?}"),
    };
    assert_eq!(label, Role::Danger);
}

#[test]
fn menu_rows_follow_roundness() {
    use celestina_tokens::{Density, Roundness};
    let items = [MenuItem::default()];
    for (roundness, want) in [
        (Roundness::Straight, 3.0),
        (Roundness::Soft, 5.0),
        (Roundness::Current, 12.0),
    ] {
        let theme = Theme::with_look(&Default::default(), Density::Normal, roundness);
        let view = menu_view(&items, &theme, &mut |_, _| Ink::of(Role::SurfaceHover));
        let radius = match &view.children[0].kind {
            celestina_ui::ViewKind::Draw { parts, .. } => match parts[0].shape {
                DrawShape::Plate { radius } => radius,
                _ => -1.0,
            },
            _ => -1.0,
        };
        assert_eq!(radius, want, "{roundness:?}");
    }
}

#[test]
fn the_current_choice_is_marked_as_tall_as_its_row() {
    let theme = Theme::dark();
    let items: Vec<MenuItem> = (0..4)
        .map(|i| {
            let mut item = MenuItem::section("x");
            item.kind = MenuItemKind::Choice { current: i == 2 };
            item
        })
        .collect();
    let view = menu_view(&items, &theme, &mut |_, _| Ink::of(Role::SurfaceHover));
    let mut tree = celestina_ui::Tree::new(false, &theme);
    tree.apply(view, std::time::Instant::now());
    tree.layout_measured((300.0, 300.0), |_, _, _| (10.0, 16.0));
    let height = |key| tree.rect(tree.node_by_key(key).unwrap()).h;
    let mark = part(item_key(2), "selected");
    assert_eq!(height(mark), height(item_key(2)));
}

#[test]
fn an_item_with_a_detail_is_a_tall_row_with_both_lines() {
    let theme = Theme::dark();
    let plain = MenuItem {
        label: "Xbox".to_owned(),
        ..MenuItem::default()
    };
    let detailed = MenuItem {
        detail: Some("Second line".to_owned()),
        ..plain.clone()
    };
    let (narrow, one) = menu_size(std::slice::from_ref(&plain), &theme);
    let (wide, two) = menu_size(std::slice::from_ref(&detailed), &theme);
    assert_eq!((narrow, wide), (control::MENU_WIDTH, control::DIALOG_WIDTH));
    assert_eq!(
        two - one,
        theme.metrics.large_row - theme.metrics.floating_row
    );
    let tree = build(&[detailed]);
    assert!(find(&tree, detail_key(item_key(0))).is_some());
    assert!(find(&tree, label_key(item_key(0))).is_some());
}
