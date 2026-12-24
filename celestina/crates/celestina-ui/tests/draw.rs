//! A drawing: a node that paints the shapes its view lists and nothing of
//! the tree's own. It is as large as the view makes it, takes the pointer and
//! the keyboard like any node, is never lifted under the pointer, and a
//! change of its shapes neither moves the layout nor animates.

use std::time::Instant;

use celestina_paint::{Rect, Role, ShapePath, TextStyle, Theme};
use celestina_ui::{
    view, DrawPart, DrawShape, Ink, Interaction, Key, NodeId, Tree, UiEvent, View, BTN_LEFT,
};
use celestina_wayland::{InputEvent, Modifiers};

const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_RETURN: u32 = 0xff0d;

fn measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * s.chars().count() as f32, 16.0)
}

fn key() -> Key {
    Key::named("drawing")
}

fn line(to: f32) -> DrawPart {
    let mut path = ShapePath::new();
    path.move_to(2.0, 2.0);
    path.line_to(to, to);
    DrawPart {
        shape: DrawShape::Line { path, width: 2.0 },
        ink: Ink::of(Role::TextHi),
    }
}

fn plate() -> DrawPart {
    DrawPart {
        shape: DrawShape::Fill {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 34.0,
                h: 34.0,
            },
            radius: 10.0,
        },
        ink: Ink::of(Role::ControlFill),
    }
}

fn scene(parts: Vec<DrawPart>) -> View {
    view::col(Key::named("root")).child(
        view::draw(key(), parts)
            .size(34.0, 34.0)
            .radius(10.0)
            .interactive()
            .focusable(),
    )
}

fn tree_of(parts: Vec<DrawPart>, now: Instant) -> Tree {
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(scene(parts), now);
    tree.layout_measured((200.0, 100.0), measure);
    tree
}

fn node(tree: &Tree) -> NodeId {
    tree.node_by_key(key()).expect("the drawing")
}

#[test]
fn a_drawing_is_as_large_as_its_view_makes_it() {
    let tree = tree_of(vec![plate(), line(18.0)], Instant::now());
    let rect = tree.rect(node(&tree));
    assert_eq!((rect.w, rect.h), (34.0, 34.0));
    // With no size it takes none of its own: its shapes are not measured.
    let mut bare = Tree::new(false, &Theme::dark());
    bare.apply(
        view::row(Key::named("root")).child(view::draw(key(), vec![plate()])),
        Instant::now(),
    );
    bare.layout_measured((200.0, 100.0), measure);
    assert_eq!(bare.rect(node(&bare)).w, 0.0);
}

#[test]
fn new_shapes_keep_the_node_and_start_no_animation() {
    let t0 = Instant::now();
    let mut tree = tree_of(vec![line(10.0)], t0);
    let before = node(&tree);
    let rect = tree.rect(before);
    tree.apply(scene(vec![plate(), line(30.0)]), t0);
    tree.layout_measured((200.0, 100.0), measure);
    assert_eq!(node(&tree), before);
    assert_eq!(tree.rect(before), rect);
    assert!(!tree.is_animating(t0));
}

#[test]
fn an_interactive_drawing_is_clicked_and_activated_but_never_lifted() {
    let t0 = Instant::now();
    let mut tree = tree_of(vec![plate()], t0);
    let mut hands = Interaction::new();
    let rect = tree.rect(node(&tree));
    let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let hover = hands.pointer(&mut tree, &InputEvent::PointerMotion { x, y }, t0);
    assert_eq!(hover, vec![UiEvent::HoverChanged(key(), true)]);
    assert_eq!(tree.highlight().hovered, Some(node(&tree)));
    // The tree adds no fill, wash or hairline of its own under the pointer.
    assert_eq!(tree.box_roles(node(&tree)), (None, None));
    assert_eq!(tree.box_hairline(node(&tree)), None);
    hands.pointer(
        &mut tree,
        &InputEvent::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 1,
        },
        t0,
    );
    assert_eq!(tree.highlight().pressed, Some(node(&tree)));
    let released = hands.pointer(
        &mut tree,
        &InputEvent::PointerRelease {
            x,
            y,
            button: BTN_LEFT,
            serial: 2,
        },
        t0,
    );
    assert!(released.contains(&UiEvent::Click(key())), "{released:?}");
    let press = |keysym| InputEvent::Key {
        keysym,
        code: 0,
        utf8: None,
        modifiers: Modifiers::default(),
        pressed: true,
        serial: 3,
    };
    hands.key(&mut tree, &press(XKB_KEY_TAB));
    assert_eq!(tree.highlight().focused, Some(node(&tree)));
    assert_eq!(
        hands.key(&mut tree, &press(XKB_KEY_RETURN)),
        vec![UiEvent::Activate(key())]
    );
}
