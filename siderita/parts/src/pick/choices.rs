//! The extra controls a portal caller asks the file chooser for (`choices`):
//! a check box or a drop-down each, their state and their rows.

use celestina_app::{
    controls::{check_capsule, select},
    scroll_area, wheel_key, Key, MenuItem, MenuItemKind, Rect, ScrollState, TickCx, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::view;

use super::Choice;

/// Rows on screen before the list scrolls.
const ROWS_SHOWN: usize = 3;

/// The key of choice `i`'s control.
pub fn choice_key(i: usize) -> Key {
    Key::indexed("sidp-choice", i as u64)
}

fn scroll_key() -> Key {
    Key::named("sidp-choices")
}

/// What a press on a choice asks of the window.
#[derive(Debug)]
pub enum Press {
    Toggled,
    /// The drop-down of choice `.0`: its rows.
    Menu(usize, Vec<MenuItem>),
}

#[derive(Debug)]
pub struct Choosing {
    choices: Vec<Choice>,
    scroll: ScrollState,
}

impl Choosing {
    pub fn new(choices: Vec<Choice>) -> Choosing {
        Choosing {
            choices,
            scroll: ScrollState::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.choices.is_empty()
    }

    /// The answer's `a(ss)`.
    pub fn picked(&self) -> Vec<(String, String)> {
        self.choices
            .iter()
            .map(|c| (c.id.clone(), c.selected.clone()))
            .collect()
    }

    /// A click or an activation on `key`, if it is a choice's.
    pub fn press(&mut self, key: Key) -> Option<Press> {
        let i = (0..self.choices.len()).find(|i| choice_key(*i) == key)?;
        let choice = &mut self.choices[i];
        if choice.options.is_empty() {
            choice.selected = (choice.selected != "true").to_string();
            return Some(Press::Toggled);
        }
        let items = choice
            .options
            .iter()
            .map(|(id, label)| MenuItem {
                label: label.clone(),
                kind: MenuItemKind::Choice {
                    current: *id == choice.selected,
                },
                ..MenuItem::default()
            })
            .collect();
        Some(Press::Menu(i, items))
    }

    /// Row `option` of the drop-down of choice `i` was picked.
    pub fn picked_option(&mut self, i: usize, option: usize) {
        if let Some(choice) = self.choices.get_mut(i) {
            if let Some((id, _)) = choice.options.get(option) {
                choice.selected = id.clone();
            }
        }
    }

    /// A wheel over the list: whether it moved; `None` when it was elsewhere.
    pub fn wheel(&mut self, key: Key, dy: f32) -> Option<bool> {
        let mine = key == scroll_key()
            || key == wheel_key(scroll_key())
            || (0..self.choices.len()).any(|i| choice_key(i) == key);
        mine.then(|| self.scroll.wheel(dy))
    }

    pub fn follow(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.follow(scroll_key(), cx);
    }

    /// The height the rows take, at most `room`.
    pub fn height(&self, row: f32, room: f32) -> f32 {
        (self.choices.len().min(ROWS_SHOWN) as f32 * row).min(room.max(0.0))
    }

    /// The rows in `rect`, each `row` tall.
    pub fn view(&self, rect: Rect, row: f32, cx: &ViewCx<'_>) -> View {
        let style = TextStyle {
            size: cx.theme.type_scale.row_secondary,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        };
        let mut column = view::col(Key::named("sidp-choices-rows")).width(rect.w);
        for (i, choice) in self.choices.iter().enumerate() {
            let control = if choice.options.is_empty() {
                check_capsule(choice_key(i), choice.selected == "true", true, cx)
                    .label(choice.label.clone())
            } else {
                let value = choice.options.iter().find(|(id, _)| *id == choice.selected);
                let value = value.map_or("", |(_, label)| label);
                let mut trigger = select(choice_key(i), value, true, cx);
                if let Some(text) = trigger.children.first_mut() {
                    let taken = std::mem::replace(text, view::col(Key::named("sidp-choice-taken")));
                    *text = taken.max_width(rect.w / 2.0).elide();
                }
                trigger
            };
            let name = view::text(
                Key::indexed("sidp-choice-name", i as u64),
                &choice.label,
                style,
            )
            .grow()
            .min_width(0.0)
            .elide();
            let mut line = view::row(Key::indexed("sidp-choice-row", i as u64))
                .size(rect.w, row)
                .gap(cx.theme.spacing.md)
                .padding_xy(cx.theme.spacing.md, 0.0);
            line.style.align_items = taffy::AlignItems::CENTER;
            column = column.child(line.child(name).child(control));
        }
        view::col(Key::named("sidp-choices-box"))
            .size(rect.w, rect.h)
            .absolute(rect.x, rect.y)
            .child(scroll_area(scroll_key(), &self.scroll, rect.h, column))
    }
}
