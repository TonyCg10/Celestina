//! The page of Almacenamiento as a whole: the bar (crumbs, the two filters,
//! the actions on the marks, refresh), the line of what the page has to say,
//! the zone of the mode, the status line of the analysed folder, and the
//! dialog of a trash or permanent deletion (the approved preview's storage
//! boards and dialog).

use celestina_app::{
    controls::{button, icon_button, icon_switch, ButtonKind, Label},
    Key, View, ViewCx,
};
use celestina_app_kit::size::corner_inset;
use celestina_app_pieces::{self as pieces, Actions as Buttons, Confirm};
use celestina_paint::{Role, Theme, Weight};
use celestina_tokens::generated::{control, radius};
use celestina_ui::view;
use hematita_engine::storage_actions::ActionKind;
use taffy::{AlignItems, LengthPercentageAuto};

use super::{
    cancel_action_key, cancel_key, confirm_key, delete_key, details_key, duplicates_filter_key,
    empty_filter_key, open_key, refresh_key, scan_key, trash_key, Mode, Storage, DIALOG,
};
use crate::{
    copy::{self, storage as words},
    processes::table::{page_area, size_text, text_style},
};

/// The line under the bar and the status line under the body. Token
/// candidate.
const LINE_HEIGHT: f32 = 20.0;

impl Storage {
    /// The bar's height: an icon button in a capsule's inset.
    fn bar_height(theme: &Theme) -> f32 {
        control::ICON_BUTTON_SIZE + 2.0 * theme.spacing.xs
    }

    /// What the line under the bar says, and whether it is a failure.
    pub fn note(&self) -> Option<(String, bool)> {
        if self.start_failed {
            return Some((words::START_FAILED.to_owned(), true));
        }
        if self.mode == Mode::Browsing && self.scan_failed {
            return Some((words::SCAN_FAILED.to_owned(), true));
        }
        if self.mode != Mode::Analysed {
            return None;
        }
        let outcome = self.outcome.as_ref()?;
        let verb = match outcome.kind {
            ActionKind::Open => words::OPEN_VERB,
            ActionKind::Trash => words::TRASH_VERB,
            ActionKind::Delete => words::DELETE_VERB,
        };
        let text = words::outcome(
            verb,
            outcome.token,
            outcome.done,
            outcome.total,
            &size_text(outcome.bytes as f64),
        );
        (!text.is_empty()).then(|| (text, outcome.token != "done"))
    }

    /// The status line of the analysed folder: the keys, or how many
    /// entries are marked.
    pub fn status_line(&self) -> Option<String> {
        if self.mode != Mode::Analysed {
            return None;
        }
        let (count, _) = self.session.selected_totals();
        Some(if count > 0 {
            words::marked_hint(count)
        } else {
            words::KEYS_HINT.to_owned()
        })
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = page_area(theme, cx.size);
        let part = |n: u64| Key::indexed("hematita-storage-page", n);
        let caption = |role| text_style(theme.type_scale.caption, Weight::Regular, false, role);

        let bar = self.bar_view(width, cx);
        self.row_heights.set(super::RowHeights {
            location: theme.metrics.large_row,
            window: theme.metrics.window_row,
            duplicate: crate::marks::two_line_row(theme),
        });
        let gap = theme.spacing.sm;
        let mut used = Storage::bar_height(theme) + gap;
        let note = self.note().map(|(text, error)| {
            used += LINE_HEIGHT + gap;
            let style = caption(if error { Role::Danger } else { Role::TextLo });
            let words = view::text(part(2), &text, style);
            let mut line = view::row(part(1))
                .height(LINE_HEIGHT)
                .child(words.elide().max_width(width).min_width(0.0));
            line.style.align_items = AlignItems::CENTER;
            line
        });
        let status = self.status_line().map(|text| {
            used += LINE_HEIGHT + gap;
            let style = caption(Role::TextLo);
            let words = view::text(part(4), &text, style);
            // The page's last line: it stops short of the window's corner.
            let corner = corner_inset(theme.metrics.radius.window) - theme.metrics.window_margin;
            let room = (width - corner.max(0.0)).max(0.0);
            let mut line = view::row(part(3))
                .height(LINE_HEIGHT)
                .child(words.elide().max_width(room).min_width(0.0));
            line.style.align_items = AlignItems::CENTER;
            line
        });
        let body_size = (width, (height - used).max(0.0));
        let body = match self.mode {
            Mode::Locations => self.locations_view(body_size, cx),
            Mode::Browsing => self.folder_view(body_size, cx),
            Mode::Scanning => self.scanning_view(body_size, cx),
            Mode::Analysed => self.analysed_view(body_size, cx),
        };
        let mut page = view::col(Key::named("hematita-storage-page"))
            .size(width, height)
            .gap(gap)
            .child(bar);
        if let Some(note) = note {
            page = page.child(note);
        }
        page = page.child(body);
        if let Some(status) = status {
            page = page.child(status);
        }
        page
    }

    fn bar_view(&self, width: f32, cx: &ViewCx<'_>) -> View {
        let part = |n: u64| Key::indexed("hematita-storage-bar", n);
        let analysed = self.mode == Mode::Analysed;
        let can = self.can_act();
        let (xs, sm) = (cx.theme.spacing.xs, cx.theme.spacing.sm);
        let capsule = |n: u64, children: Vec<View>| {
            let mut group = view::row(part(n))
                .fill(Role::ControlFill)
                .radius(radius::PILL)
                .padding(xs)
                .gap(xs)
                .children(children);
            group.style.align_items = AlignItems::CENTER;
            group
        };
        // The two list filters mean nothing before an analysis: off, they stay
        // hover-only (a click was ignored then too) so their names still show.
        let filter =
            |key: Key, glyph: &'static str, name: &'static str, on: bool, enabled: bool| {
                icon_switch(key, glyph, Label::new(name), on, enabled, cx)
            };
        let filters = capsule(
            1,
            vec![
                filter(
                    duplicates_filter_key(),
                    "copy",
                    copy::labels::DUPLICATES,
                    self.show_duplicates,
                    analysed,
                ),
                filter(
                    empty_filter_key(),
                    "folder",
                    copy::labels::EMPTY_FOLDERS,
                    self.show_empty,
                    analysed,
                ),
            ],
        );
        let (scan_glyph, scan_name) = if analysed {
            ("view-refresh", copy::labels::ANALYSE_AGAIN)
        } else {
            ("gauge", copy::labels::ANALYSE)
        };
        let marked = |name: &'static str| Label::new(name).off_because(copy::labels::MARK_FIRST);
        let mut actions = vec![
            icon_button(
                scan_key(),
                scan_glyph,
                Label::new(scan_name).off_because(copy::labels::WAIT_FOR_IT),
                matches!(self.mode, Mode::Browsing | Mode::Analysed),
                cx,
            ),
            icon_button(
                open_key(),
                "folder-open",
                marked(copy::labels::OPEN),
                can,
                cx,
            ),
            icon_button(
                trash_key(),
                "user-trash",
                marked(copy::labels::TRASH),
                can,
                cx,
            ),
            icon_button(delete_key(), "x", marked(copy::labels::DELETE), can, cx),
        ];
        if self.session.action.is_some() {
            actions.push(icon_button(
                cancel_action_key(),
                "x",
                Label::new(copy::labels::CANCEL),
                true,
                cx,
            ));
        }
        actions.push(filter(
            details_key(),
            "info",
            copy::labels::DETAILS,
            self.details_shown,
            analysed,
        ));
        let actions = capsule(2, actions);
        let tail_width = 2.0 * xs
            + 2.0 * control::ICON_BUTTON_SIZE
            + xs
            + 2.0 * xs
            + 6.0 * control::ICON_BUTTON_SIZE
            + 5.0 * xs
            + control::ICON_BUTTON_SIZE
            + 3.0 * sm;
        let crumbs = self.crumbs_view((width - tail_width).max(0.0), cx);
        let mut spacer = view::row(part(3)).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        let mut bar = view::row(part(0))
            .width(width)
            .height(Storage::bar_height(cx.theme))
            .gap(sm)
            .children([crumbs, spacer, filters, actions]);
        if !matches!(self.mode, Mode::Analysed | Mode::Scanning) {
            bar = bar.child(icon_button(
                refresh_key(),
                "view-refresh",
                Label::new(copy::labels::RELOAD),
                true,
                cx,
            ));
        }
        bar.style.align_items = AlignItems::CENTER;
        bar
    }

    /// The dialog of a trash or a permanent deletion, the focus on
    /// «Cancelar»; none while nothing is asked.
    pub fn dialog_view(&self, cx: &ViewCx<'_>) -> Option<View> {
        let dialog = self.dialog.as_ref()?;
        let size = size_text(dialog.bytes);
        if dialog.kind == ActionKind::Delete {
            let title = words::delete_question(dialog.count, &size);
            let spec = Confirm {
                title: &title,
                body: Some(words::DELETE_BODY),
                verb: words::DELETE,
                busy: false,
            };
            return Some(pieces::confirm(DIALOG, spec, cx));
        }
        let title = words::trash_question(dialog.count, &size);
        let style = text_style(
            cx.theme.type_scale.body,
            Weight::Regular,
            false,
            Role::TextHi,
        );
        let body = view::text(
            Key::named("hematita-storage-trash-body"),
            words::TRASH_BODY,
            style,
        )
        .wrap();
        let buttons = Buttons {
            apart: None,
            end: vec![
                button(cancel_key(), copy::CANCEL, ButtonKind::Cancel, true, cx),
                button(confirm_key(), words::TRASH, ButtonKind::Main, true, cx),
            ],
        };
        Some(pieces::dialog(DIALOG, &title, body, buttons, cx))
    }
}
