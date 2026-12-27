//! The current entry's mark (wash and bar) and the static row Berilo's pages show state with.

use celestina_app::ViewCx;
use celestina_app_kit::selection;
use celestina_app_pieces::{row, Cut, Lead, RowSpec};
use celestina_paint::Role;
use celestina_ui::{view, Key, View};
use taffy::{LengthPercentageAuto, Position};

/// `node` as the current entry of a list: the accent wash and the leading bar.
pub fn current(mut node: View, radius: f32) -> View {
    let key = Key::named(&format!("{:?}/current", node.key));
    let mut mark = selection::mark(key, radius).absolute(0.0, 0.0);
    mark.style.inset.right = LengthPercentageAuto::length(0.0);
    mark.style.inset.bottom = LengthPercentageAuto::length(0.0);
    // Else the mark spans the window, not the entry.
    if node.style.position != Position::Absolute {
        node.style.position = Position::Relative;
    }
    node.fill(Role::SelectedWash).child(mark)
}

/// A row that shows state and takes no focus: icon, title, line under it, then
/// `end`. In `Role::Danger` the icon and an outline say so.
pub fn info_row(
    name: &str,
    icon: Option<&'static str>,
    title: &str,
    detail: Option<&str>,
    role: Role,
    end: Vec<View>,
    cx: &ViewCx<'_>,
) -> View {
    let lead = icon.map_or(Lead::None, |icon| {
        let key = Key::named(&format!("{name}-icon"));
        Lead::View(view::icon(key, icon, 20.0).tint(role))
    });
    let spec = RowSpec {
        lead,
        title,
        detail,
        detail_cut: Cut::Wrap,
        selected: false,
        enabled: true,
        trailing: end,
    };
    let mut node = row(Key::named(name), spec, cx);
    node.interactive = false;
    node.focusable = false;
    if role == Role::Danger {
        node = node.stroke(Role::DangerBorder);
    }
    node
}
