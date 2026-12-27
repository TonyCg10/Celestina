//! Permisos: the dialogs of isolation profiles (create from the menu, the X11 and shell refusals,
//! confirm, find folders, remove) and what their buttons lead to.

use std::collections::BTreeSet;

use calisto_client::{
    AppimageItem, CandidateItem, Effect, FoundFolder, ProfileItem, ReviewKind, X11Rule, X11Support,
};
use celestina_app::{
    controls::{button, check_capsule, text_field, ButtonKind},
    modal::{sized, DialogSize},
    FieldId, ViewCx,
};
use celestina_app_pieces::{self as pieces, Actions};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, LengthPercentageAuto};

use crate::{
    copy, copy_profiles as words,
    source::Env,
    widgets::{id_of, shorten, style, tilde, tilde_under, visible, Scroller},
};

use super::{
    dialogs, list,
    profile::{banner, Note},
};

pub const SEARCH_FIELD: FieldId = FieldId(0x700A);
/// Where the person types the name that accepts a new key.
pub const KEY_FIELD: FieldId = FieldId(0x700B);
/// The lines of the reason a found folder shows at most.
const WHY_LINES: u16 = 2;
/// The most the list of candidates shows before it scrolls.
const LIST_HEIGHT: f32 = 300.0;
/// The room of the window the dialog needs around its list.
const AROUND_LIST: f32 = 280.0;
/// The room a dialog's title, buttons and padding take, around a body that scrolls.
const AROUND_BODY: f32 = 200.0;
/// The most characters of an application's name and of a version in a title.
const NAME_SHOWN: usize = 40;
const VERSION_SHOWN: usize = 24;

/// What the search for an application's folders has answered.
#[derive(Debug)]
pub enum Found {
    /// The call numbered so is on its way.
    Searching(u64),
    Done(Vec<FoundFolder>),
    /// Every folder found is one the profile already has.
    Granted,
    Failed(String),
}

#[derive(Debug)]
pub enum Modal {
    Create {
        query: String,
        picked: Option<String>,
    },
    /// An application that cannot be isolated, and why.
    Refuse {
        title: String,
        paragraphs: Vec<String>,
    },
    /// The dry run of a new profile is on its way.
    Checking(Box<CandidateItem>),
    Confirm(Box<Planned>),
    Find {
        /// The profile's name.
        key: String,
        /// How the person calls it.
        name: String,
        found: Found,
        picked: BTreeSet<String>,
        /// The paths it already has, written whole.
        granted: BTreeSet<String>,
        /// The person's home, when the profile's says it.
        home: Option<String>,
    },
    Remove(Box<ProfileItem>),
    /// An AppImage's profile is removed as an AppImage, in Malaquita.
    Managed {
        name: String,
        key: String,
    },
    /// The review of a download signed with another key, or unsigned.
    Key {
        item: Box<AppimageItem>,
        typed: String,
    },
}

/// What Calisto says a new profile of `candidate` would write, under the name `name`.
#[derive(Debug)]
pub struct Planned {
    pub candidate: CandidateItem,
    pub name: String,
    pub effects: Vec<Effect>,
}

/// `path` with `~` written out, and no slash at its end.
pub fn expanded(path: &str, home: Option<&str>) -> String {
    let path = match (path.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            format!("{home}{rest}")
        }
        _ => path.to_owned(),
    };
    path.trim_end_matches('/').to_owned()
}

/// The node whose height the scrolled dialogs fit.
pub fn body_key() -> Key {
    Key::named("barita-iso-dialog-body")
}

pub fn list_key() -> Key {
    Key::named("barita-iso-candidates")
}

pub fn candidate_key(entry: &str) -> Key {
    Key::indexed("barita-iso-candidate", id_of(entry))
}

pub fn key_field_key() -> Key {
    Key::named("barita-iso-key-field")
}

pub fn search_key() -> Key {
    Key::named("barita-iso-search")
}

pub fn pick_key(path: &str) -> Key {
    Key::indexed("barita-iso-pick", id_of(path))
}

/// X11 blocks only when Calisto cannot give the application a server of its own.
fn blocked(candidate: &CandidateItem, x11: X11Support) -> bool {
    (candidate.x11.is_some() && x11 != X11Support::Ready) || candidate.shell_exec
}

/// The candidates matching `query`: the ones that cannot be isolated last.
pub fn candidates(env: &Env, query: &str) -> Vec<CandidateItem> {
    let query = query.trim().to_lowercase();
    let mut out: Vec<CandidateItem> = env
        .source
        .profile_candidates()
        .into_iter()
        .filter(|c| {
            query.is_empty()
                || c.name.to_lowercase().contains(&query)
                || c.entry.to_lowercase().contains(&query)
        })
        .collect();
    let ready = env.source.x11_support();
    out.sort_by_key(|c| (blocked(c, ready), c.name.to_lowercase()));
    out
}

/// What «Siguiente» leads to: the refusal of an application that cannot be isolated, or the check
/// that the confirm is built from.
pub fn after_pick(candidate: CandidateItem, x11: X11Support) -> Modal {
    if candidate.x11.is_some() && x11 != X11Support::Ready {
        let paragraphs = match x11 {
            X11Support::BridgeMissing | X11Support::Ready => vec![
                words::BRIDGE_REFUSAL.to_owned(),
                words::SESSION_X11_NEVER.to_owned(),
            ],
            X11Support::Older => vec![words::OLDER_X11.to_owned()],
            X11Support::Unknown => vec![words::UNKNOWN_X11.to_owned()],
        };
        return Modal::Refuse {
            title: words::not_yet_title(&candidate.name),
            paragraphs,
        };
    }
    if candidate.shell_exec {
        return Modal::Refuse {
            title: words::shell_title(&candidate.name),
            paragraphs: vec![words::SHELL_TEXT.to_owned()],
        };
    }
    Modal::Checking(Box::new(candidate))
}

impl Modal {
    /// The name and label of the button that agrees, if there is one, and whether it can be pressed.
    fn ok(&self) -> Option<(&'static str, ButtonKind, bool)> {
        match self {
            Modal::Create { picked, .. } => Some((words::NEXT, ButtonKind::Main, picked.is_some())),
            Modal::Refuse { .. } | Modal::Checking(_) => None,
            Modal::Confirm(_) => Some((words::ISOLATE, ButtonKind::Main, true)),
            Modal::Find {
                found: Found::Done(folders),
                picked,
                ..
            } if !folders.is_empty() => {
                Some((words::ADD_BUTTON, ButtonKind::Main, !picked.is_empty()))
            }
            Modal::Find { .. } => None,
            Modal::Remove(_) => Some((words::REMOVE_PROFILE, ButtonKind::Destructive, true)),
            Modal::Managed { .. } => Some((words::OPEN_MALAQUITA, ButtonKind::Main, true)),
            Modal::Key { item, typed } => item.review.as_ref().map(|review| {
                let label = if review.kind == ReviewKind::UnsignedAfterSigned {
                    words::ACCEPT_UNSIGNED
                } else {
                    words::ACCEPT_KEY
                };
                (label, ButtonKind::Destructive, *typed == item.key)
            }),
        }
    }

    fn title(&self) -> String {
        // Names and versions come from images and servers: a long one is shortened.
        let short = |name: &str| shorten(&visible(name), NAME_SHOWN);
        let version = |v: Option<&str>| v.map(|v| shorten(&visible(v), VERSION_SHOWN));
        match self {
            Modal::Create { .. } => words::CREATE_TITLE.to_owned(),
            Modal::Refuse { title, .. } => shorten(&visible(title), 2 * NAME_SHOWN),
            Modal::Checking(candidate) => words::confirm_title(&short(&candidate.name)),
            Modal::Confirm(plan) => words::confirm_title(&short(&plan.candidate.name)),
            Modal::Find {
                found: Found::Failed(_),
                ..
            } => words::FIND_FAILED_TITLE.to_owned(),
            Modal::Find { name, .. } => words::find_title(&short(name)),
            Modal::Remove(item) => words::remove_title(&short(&item.name)),
            Modal::Managed { name, .. } => words::managed_title(&short(name)),
            Modal::Key { item, .. } => item.review.as_ref().map_or_else(
                || short(&item.name),
                |review| {
                    words::key_title(
                        &short(&item.name),
                        version(review.version.as_deref()).as_deref(),
                        review.kind == ReviewKind::UnsignedAfterSigned,
                    )
                },
            ),
        }
    }
}

/// The pieces of a dialog's body.
struct Body<'a, 'b> {
    cx: &'a ViewCx<'b>,
    room: f32,
    views: Vec<View>,
    zone: &'a crate::clock::Zone,
}

impl Body<'_, '_> {
    /// The local day and time of one of Calisto's stamps.
    fn day_time(&self, at: &str) -> Option<String> {
        crate::clock::parse_iso(at).map(|at| self.zone.day_time(at))
    }

    fn key(&self) -> Key {
        Key::indexed("barita-iso-dialog-part", self.views.len() as u64)
    }

    fn push(&mut self, view: View) {
        self.views.push(view);
    }

    fn paragraph(&mut self, text: &str, role: Role) {
        let ink = style(self.cx.theme.type_scale.body, Weight::Regular, false, role);
        let node = view::text(self.key(), &visible(text), ink).wrap();
        self.push(node);
    }

    /// A box of the files that change, one line each.
    fn code(&mut self, lines: &[(String, Role)]) {
        let theme = self.cx.theme;
        let mut code = view::col(self.key())
            .radius(theme.radius_md)
            .fill(Role::ControlFill)
            .padding(theme.spacing.md);
        for (at, (text, role)) in lines.iter().enumerate() {
            let ink: TextStyle = style(theme.type_scale.caption, Weight::Regular, true, *role);
            code = code.child(
                view::text(
                    Key::indexed("barita-iso-dialog-line", at as u64),
                    &visible(text),
                    ink,
                )
                .elide_middle(),
            );
        }
        self.push(code);
    }
}

fn create_body(
    body: &mut Body<'_, '_>,
    env: &Env,
    query: &str,
    picked: Option<&str>,
    scroll: &Scroller,
) {
    let cx = body.cx;
    body.paragraph(words::CREATE_TEXT, Role::TextLo);
    body.push(
        text_field(search_key(), SEARCH_FIELD, words::SEARCH, None, true, cx).width(body.room),
    );
    let all = candidates(env, query);
    let ready = env.source.x11_support();
    if all.is_empty() {
        body.paragraph(words::NO_CANDIDATES, Role::TextLo);
        return;
    }
    let rows: Vec<View> = all
        .iter()
        .map(|candidate| {
            let sub = if candidate.x11.is_some() {
                match ready {
                    X11Support::Ready => words::HAS_OWN_X11,
                    X11Support::BridgeMissing => words::NEEDS_BRIDGE,
                    X11Support::Older | X11Support::Unknown => words::NEEDS_X11,
                }
            } else if candidate.shell_exec {
                words::IS_SHELL
            } else {
                &candidate.entry
            };
            let row = list::row_of(
                candidate_key(&candidate.entry),
                &list::Entry {
                    target: list::Target::Global,
                    name: visible(&candidate.name),
                    sub: visible(sub),
                    warn: blocked(candidate, ready),
                    group: list::Group::Profile,
                    icon: None,
                },
                "app-window",
                candidate.icon.as_deref(),
                picked == Some(candidate.entry.as_str()),
                body.room,
                cx,
            );
            if blocked(candidate, ready) {
                row.opacity(celestina_tokens::generated::opacity::DISABLED_CONTENT)
            } else {
                row
            }
        })
        .collect();
    let row_height = cx.theme.metrics.large_row;
    let height = rows.len() as f32 * row_height;
    let viewport = (cx.size.1 - AROUND_LIST)
        .clamp(row_height, LIST_HEIGHT)
        .min(height);
    let content = view::col(Key::named("barita-iso-candidate-rows"))
        .width(body.room)
        .children(rows);
    body.push(scroll.view(list_key(), content, viewport));
}

fn confirm_body(body: &mut Body<'_, '_>, plan: &Planned) {
    let candidate = &plan.candidate;
    let id = format!("org.calisto.run.{}", plan.name);
    let menu = format!("/{id}.desktop");
    body.paragraph(words::CONFIRM_TEXT, Role::TextLo);
    if let Some(rule) = &candidate.x11 {
        let why = match rule {
            X11Rule::ExecForces(_) => words::X11_WHY_ENTRY,
            _ => words::X11_WHY_NO_WAYLAND,
        };
        let note = Note {
            at: 8,
            icon: "app-window",
            ink: Role::TextLo,
            title: None,
            text: &words::own_x11_note(why),
            action: None,
        };
        let note = banner(note, body.room, body.cx);
        body.push(note);
    }
    let mut lines: Vec<(String, Role)> = plan
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Profile { path, .. } => Some((format!("+ {}", tilde(path)), Role::Success)),
            Effect::DesktopEntry { path, .. } if path.ends_with(&menu) => {
                Some((format!("+ {}", tilde(path)), Role::Success))
            }
            Effect::DesktopEntry { path, before, .. } => {
                let (sign, role, what) = if before.is_some() {
                    ('~', Role::Warning, words::OWN_ENTRY_SAVED)
                } else {
                    ('+', Role::Success, words::HIDES_SYSTEM)
                };
                Some((format!("{sign} {}   {what}", tilde(path)), role))
            }
            _ => None,
        })
        .collect();
    lines.push((
        format!("+ ~/.local/share/calisto/homes/{id}/"),
        Role::Success,
    ));
    body.code(&lines);
    if candidate.own_entry {
        body.paragraph(&words::own_entry_warning(&candidate.entry), Role::Warning);
    }
    if let Some(evidence) = &candidate.chromium {
        body.paragraph(&words::chromium_warning(evidence), Role::Warning);
    }
}

fn find_body(
    body: &mut Body<'_, '_>,
    found: &Found,
    picked: &BTreeSet<String>,
    home: Option<&str>,
) {
    let folders = match found {
        Found::Searching(_) => return body.paragraph(words::FIND_SEARCHING, Role::TextLo),
        Found::Failed(why) => return body.paragraph(why, Role::TextLo),
        Found::Granted => return body.paragraph(words::FIND_ALL_GRANTED, Role::TextLo),
        Found::Done(folders) => folders,
    };
    if folders.is_empty() {
        return body.paragraph(words::FIND_NOTHING, Role::TextLo);
    }
    body.paragraph(words::FIND_FOUND, Role::TextLo);
    let cx = body.cx;
    let theme = cx.theme;
    for (at, folder) in folders.iter().enumerate() {
        let shown = visible(&tilde_under(&folder.path, home));
        let why = words::folder_why(&shown).unwrap_or_else(|| visible(&folder.why));
        let k = |n: u64| Key::indexed("barita-iso-found", at as u64 * 8 + n);
        let title = style(
            theme.type_scale.row_title,
            Weight::Regular,
            false,
            Role::TextHi,
        );
        let sub = style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        let text = view::col(k(1))
            .grow()
            .min_width(0.0)
            .child(view::text(k(2), &shown, title).elide_middle())
            .child(view::text(k(3), &why, sub).wrap_lines(WHY_LINES));
        let mut row = view::row(k(0))
            .width(body.room)
            .gap(theme.spacing.md)
            .child(text)
            .child(
                check_capsule(
                    pick_key(&folder.path),
                    picked.contains(&folder.path),
                    true,
                    cx,
                )
                .label(shown.clone())
                .shrink(0.0),
            );
        row.style.min_size.height = LengthPercentageAuto::length(theme.metrics.large_row);
        row.style.align_items = AlignItems::CENTER;
        body.push(row);
    }
    body.paragraph(words::FIND_AFTER, Role::TextLo);
}

fn remove_body(body: &mut Body<'_, '_>, item: &ProfileItem) {
    body.paragraph(words::REMOVE_TEXT, Role::TextLo);
    let launcher = &item.launcher;
    let mut lines = vec![
        (
            format!("− ~/.config/calisto/profiles/{}.toml", item.key),
            Role::Danger,
        ),
        (format!("− {}", tilde(&launcher.menu)), Role::Danger),
    ];
    // A file that could not be read may hide nothing Calisto knows of.
    if !launcher.hides.is_empty() {
        lines.push(if launcher.prior {
            (
                format!("~ {}   {}", tilde(&launcher.hides), words::OWN_ENTRY_BACK),
                Role::Warning,
            )
        } else {
            (format!("− {}", tilde(&launcher.hides)), Role::Danger)
        });
    }
    lines.push((
        format!(
            "  ~/.local/share/calisto/homes/{}/   {}",
            item.id,
            words::STAYS
        ),
        Role::TextLo,
    ));
    body.code(&lines);
}

fn key_body(body: &mut Body<'_, '_>, item: &AppimageItem) {
    let Some(review) = &item.review else {
        return;
    };
    let unsigned = review.kind == ReviewKind::UnsignedAfterSigned;
    body.paragraph(
        if unsigned {
            words::KEY_UNSIGNED_TEXT
        } else {
            words::KEY_CHANGED_TEXT
        },
        Role::TextLo,
    );
    let pinned = &item.signature;
    let mut lines: Vec<(String, Role)> = words::key_pinned(
        pinned.fingerprint.as_deref(),
        pinned.uid.as_deref(),
        pinned.pinned_at.as_deref().and_then(|at| body.day_time(at)),
    )
    .into_iter()
    .map(|line| (line, Role::Danger))
    .collect();
    let offered = if unsigned {
        vec![words::KEY_NEW_UNSIGNED.to_owned()]
    } else {
        words::key_new(review.fingerprint.as_deref(), review.uid.as_deref())
    };
    lines.extend(offered.into_iter().map(|line| (line, Role::Success)));
    body.code(&lines);
    body.paragraph(
        if unsigned {
            words::KEY_UNSIGNED_CHECK_TEXT
        } else {
            words::KEY_CHECK_TEXT
        },
        Role::TextLo,
    );
    let label = words::type_name(&item.key);
    body.paragraph(&label, Role::TextHi);
    let cx = body.cx;
    let field = text_field(key_field_key(), KEY_FIELD, "", None, true, cx)
        .label(label)
        .width(body.room);
    body.push(field);
    body.paragraph(words::KEY_CAVEAT, Role::TextFaint);
}

/// The dialog's card: title, body and the buttons, which are the other dialogs' keys.
pub fn view(modal: &Modal, env: &Env, scroll: &Scroller, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let size = DialogSize::Wide;
    let room = (size.width(cx.size.0, theme) - 2.0 * theme.spacing.lg).max(0.0);
    let mut body = Body {
        cx,
        room,
        views: Vec::new(),
        zone: &env.zone,
    };
    match modal {
        Modal::Create { query, picked } => {
            create_body(&mut body, env, query, picked.as_deref(), scroll);
        }
        Modal::Refuse { paragraphs, .. } => {
            for paragraph in paragraphs {
                body.paragraph(paragraph, Role::TextLo);
            }
        }
        Modal::Checking(_) => body.paragraph(words::CHECKING, Role::TextLo),
        Modal::Confirm(plan) => confirm_body(&mut body, plan),
        Modal::Find {
            found,
            picked,
            home,
            ..
        } => find_body(&mut body, found, picked, home.as_deref()),
        Modal::Remove(item) => remove_body(&mut body, item),
        Modal::Managed { key, .. } => body.paragraph(&words::managed_text(key), Role::TextLo),
        Modal::Key { item, .. } => key_body(&mut body, item),
    }
    let mut end = vec![button(
        dialogs::cancel_key(),
        if matches!(modal, Modal::Key { .. }) {
            words::KEEP_OLD
        } else {
            copy::permissions::CANCEL
        },
        ButtonKind::Cancel,
        true,
        cx,
    )];
    if let Some((label, kind, enabled)) = modal.ok() {
        end.push(button(dialogs::ok_key(), label, kind, enabled, cx));
    }
    let content = view::col(body_key())
        .width(room)
        .gap(theme.spacing.md)
        .children(body.views);
    // The long dialogs scroll their body so the buttons stay inside the smallest window.
    let content = if matches!(
        modal,
        Modal::Key { .. } | Modal::Find { .. } | Modal::Confirm(_)
    ) {
        let most = (cx.size.1 - AROUND_BODY).max(theme.metrics.large_row);
        scroll.view(list_key(), content, scroll.fitting(most))
    } else {
        content
    };
    sized(
        size,
        pieces::dialog(
            "barita-iso",
            &modal.title(),
            content,
            Actions { apart: None, end },
            cx,
        ),
    )
}

/// Whether the dialog's button can be pressed.
pub fn can_agree(modal: &Modal) -> bool {
    modal.ok().is_some_and(|(_, _, enabled)| enabled)
}
