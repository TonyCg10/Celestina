//! Ajustes > Paquetes: the installed packages, the install sheet and the update notice. Draws what the window's package state gives it.

use celestina_app::{
    controls::{button, button_with_icon, card, icon_button, ButtonKind, Label},
    modal::{sized, DialogSize},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{group, info_row};
use crate::prefs::Section;
use crate::{
    copy,
    ui::{centred, glyph, text_style, Effect, Ui},
};

/// The install sheet's card: 592 wide, up to 640 tall, 64 and 80 px less than the window.
pub(crate) const SHEET_MAX: (f32, f32) = (592.0, 640.0);
pub(crate) const SHEET_INSET: (f32, f32) = (64.0, 80.0);

fn sheet() -> DialogSize {
    DialogSize::Sheet {
        max: SHEET_MAX,
        inset: SHEET_INSET,
    }
}

/// The room inside the sheet's card, for the lines that wrap.
fn sheet_inner(cx: &ViewCx<'_>) -> f32 {
    (sheet().width(cx.size.0, cx.theme) - 2.0 * cx.theme.spacing.lg).max(0.0)
}
/// The preview's section title; token candidate.
const TITLE_SIZE: f32 = 19.0;
/// Most rows listed per section.
const MAX_ROWS: usize = 60;

/// One installed package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageRow {
    pub id: String,
    pub name: String,
    /// The line under the name (author, sites, profile).
    pub detail: String,
}

/// A line of the install sheet's "puede" list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermLine {
    pub icon: &'static str,
    pub title: String,
    pub detail: String,
    /// Marked for attention (it talks to another server).
    pub risky: bool,
}

/// The sheet that asks before a package is installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallShown {
    pub name: String,
    pub version: String,
    /// Where it comes from, as a line under the title.
    pub source: String,
    pub from_house: bool,
    /// The package only changes how pages look.
    pub styles_only: bool,
    pub sites: Vec<String>,
    pub can: Vec<PermLine>,
    /// What it cannot do, as one sentence.
    pub cannot: String,
    /// The profile it installs into.
    pub profile: String,
}

/// A permission an update adds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddedLine {
    pub text: String,
    pub risky: bool,
}

/// The notice over the list when an update asks for more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateShown {
    pub name: String,
    pub old: String,
    pub new: String,
    pub added: Vec<AddedLine>,
}

/// What the packages page draws.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackagesShown {
    pub house: Vec<PackageRow>,
    pub user: Vec<PackageRow>,
    pub install: Option<InstallShown>,
    pub update: Option<UpdateShown>,
}

fn k_file() -> Key {
    Key::named("settings-pkg-file")
}
fn k_folder() -> Key {
    Key::named("settings-pkg-folder")
}
fn k_remove(i: usize) -> Key {
    Key::indexed("settings-pkg-remove", i as u64)
}
fn k_confirm() -> Key {
    Key::named("settings-pkg-confirm")
}
fn k_cancel() -> Key {
    Key::named("settings-pkg-cancel")
}
fn k_keep() -> Key {
    Key::named("settings-pkg-keep")
}
fn k_update() -> Key {
    Key::named("settings-pkg-update")
}

fn package_row(name: &str, p: &PackageRow, remove: Option<usize>, cx: &ViewCx<'_>) -> View {
    let end = remove
        .map(|i| {
            icon_button(
                k_remove(i),
                "user-trash",
                Label::new(copy::PKG_REMOVE),
                true,
                cx,
            )
            .size(28.0, 28.0)
        })
        .into_iter()
        .collect();
    info_row(
        name,
        Some("package"),
        &p.name,
        Some(&p.detail),
        Role::TextHi,
        end,
        cx,
    )
}

/// The section's title with the install buttons beside it.
pub fn head(cx: &ViewCx<'_>) -> View {
    centred(view::row(Key::named("settings-pkg-head")))
        .gap(8.0)
        .child(
            view::text(
                Key::named("settings-title"),
                copy::SETTINGS_PACKAGES,
                text_style(TITLE_SIZE, Weight::Regular, Role::TextHi),
            )
            .grow(),
        )
        .child(button_with_icon(
            k_file(),
            "folder-open",
            copy::PKG_INSTALL_FILE,
            ButtonKind::Normal,
            true,
            cx,
        ))
        .child(button_with_icon(
            k_folder(),
            "folder-code",
            copy::PKG_LOAD_FOLDER,
            ButtonKind::Normal,
            true,
            cx,
        ))
}

/// The update notice and the installed packages.
pub fn view(ui: &Ui, cx: &ViewCx<'_>) -> View {
    let shown = &ui.settings.packages;
    let mut page = view::col(Key::named("settings-packages")).gap(12.0);
    if let Some(update) = &shown.update {
        page = page.child(update_notice(update, cx));
    }
    let house: Vec<View> = shown
        .house
        .iter()
        .take(MAX_ROWS)
        .enumerate()
        .map(|(i, p)| package_row(&format!("settings-pkg-house-{i}"), p, None, cx))
        .collect();
    page = page.child(group(
        "settings-group-house",
        copy::PKG_HOUSE_GROUP,
        house,
        cx,
    ));
    let mut user: Vec<View> = shown
        .user
        .iter()
        .take(MAX_ROWS)
        .enumerate()
        .map(|(i, p)| package_row(&format!("settings-pkg-user-{i}"), p, Some(i), cx))
        .collect();
    if user.is_empty() {
        user.push(info_row(
            "settings-pkg-empty",
            None,
            copy::PKG_EMPTY,
            None,
            Role::TextLo,
            Vec::new(),
            cx,
        ));
    }
    page.child(group("settings-group-user", copy::PKG_USER_GROUP, user, cx))
}

fn chip(key: &str, text: &str, risky: bool, cx: &ViewCx<'_>) -> View {
    let (fill, ink) = if risky {
        (Role::DangerFill, Role::DangerFillInk)
    } else {
        (Role::ControlHover, Role::TextHi)
    };
    centred(view::row(Key::named(key)))
        .height(24.0)
        .radius(12.0)
        .padding_xy(10.0, 0.0)
        .fill(fill)
        .child(view::text(
            Key::named(&format!("{key}-text")),
            text,
            text_style(cx.theme.type_scale.caption, Weight::Regular, ink),
        ))
}

fn update_notice(update: &UpdateShown, cx: &ViewCx<'_>) -> View {
    let mut added = view::col(Key::named("settings-pkg-added"))
        .gap(6.0)
        .padding_xy(12.0, 4.0);
    for (i, line) in update.added.iter().enumerate() {
        let wrap = view::row(Key::indexed("settings-pkg-added-row", i as u64));
        added = added.child(wrap.child(chip(
            &format!("settings-pkg-added-{i}"),
            &line.text,
            line.risky,
            cx,
        )));
    }
    let actions = centred(view::row(Key::named("settings-pkg-update-actions")))
        .gap(8.0)
        .child(view::row(Key::named("settings-pkg-update-fill")).grow())
        .child(button(
            k_keep(),
            &copy::pkg_keep_old(&update.old),
            ButtonKind::Cancel,
            true,
            cx,
        ))
        .child(button(
            k_update(),
            &copy::pkg_update_to(&update.new),
            ButtonKind::Main,
            true,
            cx,
        ));
    view::col(Key::named("settings-pkg-update-box"))
        .gap(8.0)
        .child(card(
            Key::named("settings-pkg-update-card"),
            vec![info_row(
                "settings-pkg-update-row",
                Some("package"),
                &copy::pkg_update_title(&update.name, &update.new),
                Some(&copy::pkg_update_still(&update.old)),
                Role::TextHi,
                Vec::new(),
                cx,
            )],
            cx,
        ))
        .child(added)
        .child(actions)
}

fn perm(
    name: &str,
    icon: &'static str,
    title: &str,
    detail: &str,
    risky: bool,
    cx: &ViewCx<'_>,
) -> View {
    let role = if risky { Role::Danger } else { Role::TextHi };
    info_row(name, Some(icon), title, Some(detail), role, Vec::new(), cx)
}

fn label(key: &str, text: &str, cx: &ViewCx<'_>) -> View {
    celestina_app::controls::section_label(Key::named(key), text, cx)
}

/// The install sheet's content; the window puts it in the modal's card.
pub fn install_sheet(i: &InstallShown, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let inner = sheet_inner(cx);
    let mut col = view::col(Key::named("settings-install")).gap(10.0);
    col = col.child(
        centred(view::row(Key::named("settings-install-head")))
            .gap(12.0)
            .child(glyph(
                Key::named("settings-install-icon"),
                "package",
                28.0,
                Role::TextHi,
            ))
            .child(
                view::col(Key::named("settings-install-title-col"))
                    .grow()
                    .child(view::text(
                        Key::named("settings-install-title"),
                        &copy::pkg_install_title(&i.name, &i.version),
                        text_style(scale.row_title, Weight::Semibold, Role::TextHi),
                    ))
                    .child(
                        view::text(
                            Key::named("settings-install-source"),
                            &i.source,
                            text_style(scale.caption, Weight::Regular, Role::TextLo),
                        )
                        .max_width(inner - 40.0),
                    ),
            ),
    );
    if !i.from_house {
        col = col.child(chip("settings-install-chip", copy::PKG_NOT_HOUSE, true, cx));
    }
    if i.styles_only {
        col = col.child(chip(
            "settings-install-styles",
            copy::PKG_STYLES_ONLY,
            false,
            cx,
        ));
    }
    col = col
        .child(label(
            "settings-install-sites-label",
            copy::PKG_SITES_GROUP,
            cx,
        ))
        .child(perm(
            "settings-install-sites",
            "globe",
            &copy::pkg_runs_on(i.sites.len()),
            &i.sites.join(", "),
            false,
            cx,
        ))
        .child(label("settings-install-can-label", copy::PKG_CAN_GROUP, cx));
    for (n, line) in i.can.iter().enumerate() {
        col = col.child(perm(
            &format!("settings-install-can-{n}"),
            line.icon,
            &line.title,
            &line.detail,
            line.risky,
            cx,
        ));
    }
    col = col
        .child(label(
            "settings-install-cannot-label",
            copy::PKG_CANNOT_GROUP,
            cx,
        ))
        .child(
            view::text(
                Key::named("settings-install-cannot"),
                &i.cannot,
                text_style(scale.row_secondary, Weight::Regular, Role::TextLo),
            )
            .max_width(inner),
        );
    sized(
        sheet(),
        col.child(
            centred(view::row(Key::named("settings-install-actions")))
                .gap(8.0)
                .child(view::row(Key::named("settings-install-fill")).grow())
                .child(button(
                    k_cancel(),
                    copy::PKG_CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ))
                .child(button(
                    k_confirm(),
                    &copy::pkg_install_in(&i.profile),
                    ButtonKind::Main,
                    true,
                    cx,
                )),
        ),
    )
}

/// Clicks on the sheet and the page's package buttons.
pub(super) fn click(ui: &mut Ui, key: Key) -> Option<Vec<Effect>> {
    if ui.settings.packages.install.is_some() {
        if key == k_confirm() {
            return Some(vec![Effect::PackageConfirm]);
        }
        if key == k_cancel() {
            return Some(vec![Effect::PackageCancel]);
        }
    }
    if ui.settings_page() != Some(Section::Packages) || ui.settings.page.over() {
        return None;
    }
    if key == k_file() {
        return Some(vec![Effect::PackageInstallFile]);
    }
    if key == k_folder() {
        return Some(vec![Effect::PackageInstallFolder]);
    }
    if ui.settings.packages.update.is_some() {
        if key == k_keep() {
            return Some(vec![Effect::PackageKeepOld]);
        }
        if key == k_update() {
            return Some(vec![Effect::PackageUpdate]);
        }
    }
    let at = (0..ui.settings.packages.user.len().min(MAX_ROWS)).find(|i| key == k_remove(*i))?;
    Some(vec![Effect::PackageRemove(
        ui.settings.packages.user[at].id.clone(),
    )])
}
