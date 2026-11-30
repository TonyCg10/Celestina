//! Pure mapping from the niri model to the workspaces one Island shows and to
//! the windows on them. Ported from the spike's `src/island/workspaces.rs`;
//! the labels live in [`crate::copy`].

use crate::{
    copy,
    providers::niri::{NiriModel, Window},
};

/// The most window tiles [`mission_rows`] keeps over all of its rows.
pub const MAX_TILES: usize = 64;

/// One workspace of the Island's output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// niri's workspace id: the target of a focus request.
    pub id: u64,
    /// The workspace's name, or its numbered label.
    pub text: String,
    /// niri's 1-based index of the workspace on its output.
    pub idx: u8,
    /// Whether the workspace has a name of its own (`text` is then the name,
    /// not the numbered label).
    pub named: bool,
    /// The workspace shown on the output.
    pub active: bool,
    /// How many columns of the scrolling layout hold its tiled windows.
    pub columns: u16,
}

/// The workspaces of `output`, in niri's order (by index).
#[must_use]
pub fn rows_for(model: &NiriModel, output: &str) -> Vec<Row> {
    model
        .workspaces
        .iter()
        .filter(|w| w.output.as_deref() == Some(output))
        .map(|w| Row {
            id: w.id,
            text: w
                .name
                .clone()
                .unwrap_or_else(|| copy::workspace_number(w.idx)),
            idx: w.idx,
            named: w.name.is_some(),
            active: w.is_active,
            columns: w.columns,
        })
        .collect()
}

/// The windows of `workspace` in the order they show: tiled ones by column
/// then row, floating ones last, then by id.
#[must_use]
pub fn window_order(windows: &[Window], workspace: u64) -> Vec<&Window> {
    let mut on: Vec<&Window> = windows
        .iter()
        .filter(|w| w.workspace_id == Some(workspace))
        .collect();
    on.sort_by_key(|w| {
        (
            w.column.is_none(),
            w.column.unwrap_or(0),
            w.row.unwrap_or(0),
            w.id,
        )
    });
    on
}

/// What names a window: its title, else its application id, else the
/// untitled label; an empty string counts as none.
#[must_use]
pub fn window_title(window: &Window) -> &str {
    [&window.title, &window.app_id]
        .into_iter()
        .filter_map(Option::as_deref)
        .find(|text| !text.is_empty())
        .unwrap_or(copy::WINDOW_UNTITLED)
}

/// One window of a [`MissionRow`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionWindow {
    /// niri's window id: the target of a focus request.
    pub id: u64,
    /// The window's [`window_title`], whole.
    pub title: String,
    /// The icon name of the window's `.desktop` entry.
    pub icon: Option<String>,
    /// Whether the window is the one marked as focused (see
    /// [`mission_rows`]).
    pub focused: bool,
    /// The tile's size as the compositor reports it, logical px.
    pub size: (i32, i32),
}

/// One workspace that holds windows, as the mission control shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionRow {
    /// niri's workspace id.
    pub id: u64,
    /// niri's 1-based index of the workspace on its output.
    pub idx: u8,
    /// The workspace shown on the output.
    pub active: bool,
    /// Its windows, in [`window_order`].
    pub windows: Vec<MissionWindow>,
}

/// The workspaces of `output` that hold a window, in [`rows_for`]'s order,
/// with at most [`MAX_TILES`] windows over all of them: the first ones in
/// that order.
///
/// At most one window is marked focused: the one niri counts as focused, else
/// [`NiriModel::focused_workspace_window`]. The mission control holds the
/// keyboard while it is open, so niri then counts none.
#[must_use]
pub fn mission_rows(model: &NiriModel, output: &str) -> Vec<MissionRow> {
    let focused = focused_window(model);
    let mut left = MAX_TILES;
    let mut rows = Vec::new();
    for row in rows_for(model, output) {
        let windows: Vec<MissionWindow> = window_order(&model.windows, row.id)
            .into_iter()
            .take(left)
            .map(|window| mission_window(window, focused))
            .collect();
        if windows.is_empty() {
            continue;
        }
        left -= windows.len();
        rows.push(MissionRow {
            id: row.id,
            idx: row.idx,
            active: row.active,
            windows,
        });
    }
    rows
}

/// The window marked as focused: the one niri counts as focused, else
/// [`NiriModel::focused_workspace_window`].
fn focused_window(model: &NiriModel) -> Option<u64> {
    model
        .windows
        .iter()
        .find(|window| window.is_focused)
        .map(|window| window.id)
        .or(model.focused_workspace_window)
}

fn mission_window(window: &Window, focused: Option<u64>) -> MissionWindow {
    MissionWindow {
        id: window.id,
        title: window_title(window).to_owned(),
        icon: window.icon.clone(),
        focused: focused == Some(window.id),
        size: window.tile_size,
    }
}

/// Every window of `workspace` in [`window_order`], marked as
/// [`mission_rows`] marks them, with no bound: the workspaces list's unfolded
/// row counts them all (CEL-D-027).
#[must_use]
pub fn workspace_windows(model: &NiriModel, workspace: u64) -> Vec<MissionWindow> {
    let focused = focused_window(model);
    window_order(&model.windows, workspace)
        .into_iter()
        .map(|window| mission_window(window, focused))
        .collect()
}

/// How many windows the workspaces of `output` hold, the ones past
/// [`MAX_TILES`] included.
#[must_use]
pub fn window_count(model: &NiriModel, output: &str) -> usize {
    let rows = rows_for(model, output);
    model
        .windows
        .iter()
        .filter(|window| rows.iter().any(|row| window.workspace_id == Some(row.id)))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::niri::Workspace;

    fn win(
        id: u64,
        ws: Option<u64>,
        pos: Option<(u16, u16)>,
        title: Option<&str>,
        app_id: Option<&str>,
        size: (i32, i32),
    ) -> Window {
        Window {
            id,
            workspace_id: ws,
            title: title.map(str::to_owned),
            app_id: app_id.map(str::to_owned),
            column: pos.map(|p| p.0),
            row: pos.map(|p| p.1),
            tile_size: size,
            ..Default::default()
        }
    }

    /// A window on `ws` at `pos` with nothing else to say.
    fn bare(id: u64, ws: u64, pos: Option<(u16, u16)>) -> Window {
        win(id, Some(ws), pos, None, None, (0, 0))
    }

    #[test]
    fn window_order_is_columns_then_rows_then_floating() {
        let windows = [
            bare(5, 1, None),
            bare(4, 1, Some((2, 1))),
            bare(3, 1, Some((1, 2))),
            bare(2, 1, Some((1, 1))),
            bare(1, 1, None),
            bare(9, 2, Some((1, 1))),
        ];
        let order: Vec<u64> = window_order(&windows, 1).iter().map(|w| w.id).collect();
        assert_eq!(order, [2, 3, 4, 1, 5]);
    }

    #[test]
    fn mission_rows_keep_this_outputs_workspaces_with_windows_in_niris_order() {
        let mut focused = win(
            12,
            Some(1),
            Some((1, 1)),
            Some("Claude"),
            Some("claude"),
            (1240, 1000),
        );
        focused.is_focused = true;
        focused.icon = Some("claude-desktop".to_owned());
        let model = NiriModel {
            workspaces: vec![
                w(1, 1, None, "DP-1", false),
                w(2, 2, None, "DP-1", true),
                w(3, 3, Some("web"), "DP-1", false),
                w(4, 1, None, "HDMI-A-1", true),
            ],
            windows: vec![
                win(10, Some(1), None, Some("float"), None, (600, 1000)),
                focused,
                win(30, Some(3), Some((1, 1)), None, Some("kitty"), (-5, 10)),
                bare(40, 4, Some((1, 1))),
                win(50, None, Some((1, 1)), None, None, (1, 1)),
            ],
            ..NiriModel::default()
        };
        let rows = mission_rows(&model, "DP-1");
        assert_eq!(
            rows,
            [
                MissionRow {
                    id: 1,
                    idx: 1,
                    active: false,
                    windows: vec![
                        MissionWindow {
                            id: 12,
                            title: "Claude".to_owned(),
                            icon: Some("claude-desktop".to_owned()),
                            focused: true,
                            size: (1240, 1000),
                        },
                        MissionWindow {
                            id: 10,
                            title: "float".to_owned(),
                            icon: None,
                            focused: false,
                            size: (600, 1000),
                        },
                    ],
                },
                MissionRow {
                    id: 3,
                    idx: 3,
                    active: false,
                    windows: vec![MissionWindow {
                        id: 30,
                        title: "kitty".to_owned(),
                        icon: None,
                        focused: false,
                        size: (-5, 10),
                    }],
                },
            ]
        );
        // The active flag is the workspace's.
        let other = mission_rows(&model, "HDMI-A-1");
        assert_eq!(
            other.iter().map(|r| (r.id, r.active)).collect::<Vec<_>>(),
            [(4, true)]
        );
        assert!(mission_rows(&model, "eDP-1").is_empty());
    }

    #[test]
    fn mission_rows_are_bounded() {
        let workspaces = vec![w(1, 1, None, "DP-1", true), w(2, 2, None, "DP-1", false)];
        let windows: Vec<Window> = (1..=70)
            .rev()
            .map(|i| bare(i, 1, Some((i as u16, 1))))
            .chain([bare(100, 2, Some((1, 1)))])
            .collect();
        let model = NiriModel {
            workspaces,
            windows,
            ..NiriModel::default()
        };
        let rows = mission_rows(&model, "DP-1");
        assert_eq!(rows.len(), 1, "no tile is left for the second row");
        let ids: Vec<u64> = rows[0].windows.iter().map(|w| w.id).collect();
        assert_eq!(ids, (1..=64).collect::<Vec<u64>>());
    }

    #[test]
    fn a_workspaces_windows_follow_the_list_order_unbounded() {
        let windows: Vec<Window> = (1..=70)
            .rev()
            .map(|i| bare(i, 1, Some((i as u16, 1))))
            .chain([bare(100, 2, Some((1, 1)))])
            .collect();
        let model = NiriModel {
            workspaces: vec![w(1, 1, None, "DP-1", true), w(2, 2, None, "DP-1", false)],
            windows,
            focused_workspace_window: Some(33),
            ..NiriModel::default()
        };
        let on = workspace_windows(&model, 1);
        let ids: Vec<u64> = on.iter().map(|w| w.id).collect();
        assert_eq!(ids, (1..=70).collect::<Vec<u64>>());
        let marked: Vec<u64> = on.iter().filter(|w| w.focused).map(|w| w.id).collect();
        assert_eq!(marked, [33]);
        assert!(workspace_windows(&model, 9).is_empty());
    }

    #[test]
    fn the_tile_cap_counts_over_all_rows() {
        let windows: Vec<Window> = (1..=80)
            .map(|i| bare(i, 1 + (i - 1) / 40, Some((i as u16, 1))))
            .collect();
        let model = NiriModel {
            workspaces: vec![w(1, 1, None, "DP-1", true), w(2, 2, None, "DP-1", false)],
            windows,
            ..NiriModel::default()
        };
        let counts: Vec<usize> = mission_rows(&model, "DP-1")
            .iter()
            .map(|r| r.windows.len())
            .collect();
        assert_eq!(counts, [40, MAX_TILES - 40]);
    }

    /// The ids [`mission_rows`] marks as focused on `output`.
    fn outlined(model: &NiriModel, output: &str) -> Vec<u64> {
        mission_rows(model, output)
            .iter()
            .flat_map(|row| &row.windows)
            .filter(|window| window.focused)
            .map(|window| window.id)
            .collect()
    }

    #[test]
    fn with_no_window_focused_the_focused_workspaces_active_one_is_marked() {
        let mut model = NiriModel {
            workspaces: vec![w(1, 1, None, "DP-1", true), w(2, 1, None, "HDMI-A-1", true)],
            windows: vec![
                bare(10, 1, Some((1, 1))),
                bare(11, 1, Some((2, 1))),
                bare(20, 2, Some((1, 1))),
            ],
            focused_workspace_window: Some(11),
            ..NiriModel::default()
        };
        assert_eq!(outlined(&model, "DP-1"), [11]);
        // The other output's workspaces are not the session's focused one.
        assert!(outlined(&model, "HDMI-A-1").is_empty());

        // A focused window comes first, and it is the only one marked.
        model.windows[0].is_focused = true;
        assert_eq!(outlined(&model, "DP-1"), [10]);
        model.windows[1].is_focused = true;
        assert_eq!(outlined(&model, "DP-1"), [10]);

        // An empty focused workspace marks nothing.
        for window in &mut model.windows {
            window.is_focused = false;
        }
        model.focused_workspace_window = None;
        assert!(outlined(&model, "DP-1").is_empty());
    }

    #[test]
    fn the_title_falls_back_to_the_app_id_then_untitled() {
        let title =
            |title, app_id| window_title(&win(1, Some(1), None, title, app_id, (0, 0))).to_owned();
        assert_eq!(title(Some("Claude"), Some("claude")), "Claude");
        assert_eq!(title(Some(""), Some("kitty")), "kitty");
        assert_eq!(title(None, Some("kitty")), "kitty");
        assert_eq!(title(None, None), copy::WINDOW_UNTITLED);
        assert_eq!(title(Some(""), None), copy::WINDOW_UNTITLED);
        assert_eq!(title(None, Some("")), copy::WINDOW_UNTITLED);
        assert_eq!(title(Some(""), Some("")), copy::WINDOW_UNTITLED);
    }

    fn w(id: u64, idx: u8, name: Option<&str>, out: &str, active: bool) -> Workspace {
        Workspace {
            id,
            idx,
            name: name.map(str::to_owned),
            output: Some(out.into()),
            is_active: active,
            is_focused: false,
            columns: 0,
        }
    }

    #[test]
    fn rows_keep_only_the_islands_output_and_name_or_number_them() {
        let model = NiriModel {
            workspaces: vec![
                w(1, 1, None, "DP-1", false),
                w(2, 2, Some("web"), "DP-1", true),
                w(3, 1, None, "HDMI-A-1", true),
            ],
            ..NiriModel::default()
        };
        let rows = rows_for(&model, "DP-1");
        let shown: Vec<(&str, bool)> = rows.iter().map(|r| (r.text.as_str(), r.active)).collect();
        let first = copy::workspace_number(1);
        assert_eq!(shown, [(first.as_str(), false), ("web", true)]);
        assert_eq!(rows[1].id, 2);
        assert!(rows_for(&model, "DP-9").is_empty());
        assert!(rows_for(&NiriModel::default(), "DP-1").is_empty());
    }
}
