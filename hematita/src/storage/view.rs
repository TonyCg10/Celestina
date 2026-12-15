//! The page of Almacenamiento as a whole: the bar (crumbs, the two filters,
//! the actions on the marks, refresh), the line of what the page has to say,
//! the zone of the mode, the status line of the analysed folder, and the
//! dialog of a trash or permanent deletion (the approved preview's storage
//! boards and dialog).

use celestina_app::{
    controls::{button, icon_button, icon_switch, ButtonKind, Label},
    Key, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, radius, spacing};
use celestina_ui::view;
use hematita_engine::storage_actions::ActionKind;
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto};

use super::{
    cancel_action_key, cancel_key, confirm_key, delete_key, details_key, duplicates_filter_key,
    empty_filter_key, open_key, refresh_key, scan_key, trash_key, Mode, Storage,
};
use crate::{
    copy::{self, storage as words},
    processes::table::{cut_to_width, page_area, size_text, text_style},
};

/// The line under the bar and the status line under the body. Token
/// candidate.
const LINE_HEIGHT: f32 = 20.0;

impl Storage {
    /// The bar's height: an icon button in a capsule's inset.
    fn bar_height() -> f32 {
        control::ICON_BUTTON_SIZE + 2.0 * spacing::XS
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
        let (width, height) = page_area(cx.size);
        let part = |n: u64| Key::indexed("hematita-storage-page", n);
        let caption = |role| text_style(theme.type_scale.caption, Weight::Regular, false, role);

        let bar = self.bar_view(width, cx);
        let mut used = Storage::bar_height() + spacing::SM;
        let note = self.note().map(|(text, error)| {
            used += LINE_HEIGHT + spacing::SM;
            let style = caption(if error { Role::Danger } else { Role::TextLo });
            let mut line = view::row(part(1)).height(LINE_HEIGHT).child(view::text(
                part(2),
                &cut_to_width(&text, style.size, width),
                style,
            ));
            line.style.align_items = AlignItems::CENTER;
            line
        });
        let status = self.status_line().map(|text| {
            used += LINE_HEIGHT + spacing::SM;
            let style = caption(Role::TextLo);
            let mut line = view::row(part(3)).height(LINE_HEIGHT).child(view::text(
                part(4),
                &cut_to_width(&text, style.size, width),
                style,
            ));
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
            .gap(spacing::SM)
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
        let capsule = |n: u64, children: Vec<View>| {
            let mut group = view::row(part(n))
                .fill(Role::ControlFill)
                .radius(radius::PILL)
                .padding(spacing::XS)
                .gap(spacing::XS)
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
        let tail_width = 2.0 * spacing::XS
            + 2.0 * control::ICON_BUTTON_SIZE
            + spacing::XS
            + 2.0 * spacing::XS
            + 6.0 * control::ICON_BUTTON_SIZE
            + 5.0 * spacing::XS
            + control::ICON_BUTTON_SIZE
            + 3.0 * spacing::SM;
        let crumbs = self.crumbs_view((width - tail_width).max(0.0), cx);
        let mut spacer = view::row(part(3)).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        let mut bar = view::row(part(0))
            .width(width)
            .height(Storage::bar_height())
            .gap(spacing::SM)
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
        let (question, verb, kind) = match dialog.kind {
            ActionKind::Delete => (
                words::delete_question(dialog.count, &size),
                words::DELETE,
                ButtonKind::Destructive,
            ),
            _ => (
                words::trash_question(dialog.count, &size),
                words::TRASH,
                ButtonKind::Main,
            ),
        };
        let room =
            control::DIALOG_WIDTH.min((cx.size.0 - 2.0 * spacing::LG).max(0.0)) - 2.0 * spacing::LG;
        let text = view::text(
            Key::named("hematita-storage-question"),
            &question,
            text_style(
                cx.theme.type_scale.body,
                Weight::Regular,
                false,
                Role::TextHi,
            ),
        )
        .max_width(room.max(0.0));
        let mut buttons = view::row(Key::named("hematita-storage-buttons"))
            .gap(spacing::SM)
            .children([
                button(cancel_key(), copy::CANCEL, ButtonKind::Cancel, true, cx),
                button(confirm_key(), verb, kind, true, cx),
            ]);
        buttons.style.justify_content = JustifyContent::FLEX_END;
        Some(
            view::col(Key::named("hematita-storage-dialog"))
                .gap(spacing::MD)
                .children([text, buttons]),
        )
    }
}
